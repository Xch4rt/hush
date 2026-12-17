//! The controller actor. Every input — shortcuts, panel buttons, tray menu,
//! audio and recogniser events, sleep/lock — becomes a [`Cmd`] on one
//! channel and is handled on one thread, so finish/cancel/deliver are
//! serialised by construction. The pure [`Session`] decides; this module
//! executes the effects.

use crate::asr::engine::{Recognizer, Whisper};
use crate::asr::worker::{self, AsrHandle, AsrSink, FinalStats, ModelState, SessionOptions};
use crate::audio::capture::{AudioSink, Capture};
use crate::core::session::{Effect, ErrorKind, Input, Phase, Session, SessionId};
use crate::core::text::glossary_prompt;
use crate::ipc::{
    actions_for, ErrorInfo, SettingsEvent, WidgetAction, WidgetEvent, WidgetState, SETTINGS_EVENT, WIDGET_EVENT,
};
use crate::platform::{self, MainRunner, Permission, Target};
use crate::settings::{self, Settings};
use crossbeam_channel::{Receiver, Sender};
use parking_lot::{Mutex, RwLock};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::GlobalShortcutExt;

#[derive(Debug)]
pub enum Cmd {
    Input(Input),
    Action(WidgetAction),
    AudioReady(SessionId),
    AudioError(SessionId, ErrorKind),
    Partial(SessionId, String, String),
    Final(SessionId, String, FinalStats),
    AsrFailed(SessionId, ErrorKind),
    MicPermission(SessionId, bool),
    Settled(SessionId),
    SettingsChanged,
    PanelDragged,
}

pub struct Shared {
    pub settings: RwLock<Settings>,
    pub config_dir: PathBuf,
    pub models_dir: PathBuf,
    pub model_state: Mutex<(ModelState, Option<&'static str>)>,
    pub tx: Sender<Cmd>,
    pub asr: AsrHandle,
    pub mic_test: Mutex<Option<Capture>>,
    pub downloads: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// Start shortcut could not be registered (conflict).
    pub start_conflict: AtomicBool,
}

impl Shared {
    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    pub fn save_settings(&self) {
        let s = self.settings.read().clone();
        if let Err(e) = settings::save(&self.config_dir, &s) {
            log::error!("saving settings failed: {e}");
        }
    }

    /// Path of the active model. If none is selected (or the selected file
    /// is gone) but intact models are installed — e.g. imported or copied
    /// into the folder — the best one is selected and saved.
    pub fn model_path(&self) -> Option<PathBuf> {
        {
            let s = self.settings.read();
            if let Some(file) = s.model.as_ref() {
                let p = self.models_dir.join(file);
                if p.exists() {
                    return Some(p);
                }
            }
        }
        let installed = crate::asr::models::list_installed(&self.models_dir);
        let file = crate::asr::models::pick_default(&installed)?;
        log::info!("selecting installed model {file}");
        self.settings.write().model = Some(file.clone());
        self.save_settings();
        Some(self.models_dir.join(file))
    }

    /// Queue a model load on the inference thread.
    pub fn load_model(&self) {
        let Some(path) = self.model_path() else { return };
        let gpu = self.settings.read().use_gpu;
        *self.model_state.lock() = (ModelState::Loading, None);
        self.asr.load(Box::new(move || {
            let t = Instant::now();
            let r = Whisper::load(&path, gpu).map(|w| Box::new(w) as Box<dyn Recognizer>);
            log::info!("model load took {} ms", t.elapsed().as_millis());
            r
        }));
    }
}

struct AsrBridge {
    tx: Sender<Cmd>,
    app: AppHandle,
}

impl AsrSink for AsrBridge {
    fn partial(&self, id: SessionId, committed: &str, tentative: &str) {
        let _ = self.tx.send(Cmd::Partial(id, committed.into(), tentative.into()));
    }
    fn final_text(&self, id: SessionId, text: String, stats: FinalStats) {
        let _ = self.tx.send(Cmd::Final(id, text, stats));
    }
    fn failed(&self, id: SessionId, kind: ErrorKind) {
        let _ = self.tx.send(Cmd::AsrFailed(id, kind));
    }
    fn model_state(&self, state: ModelState, backend: Option<&'static str>) {
        if let Some(shared) = self.app.try_state::<Arc<Shared>>() {
            *shared.model_state.lock() = (state, backend);
        }
        let _ = self.app.emit_to(
            "settings",
            SETTINGS_EVENT,
            SettingsEvent::ModelState { state, backend: backend.map(str::to_string) },
        );
    }
}

struct SessionAudio {
    id: SessionId,
    tx: Sender<Cmd>,
    asr: AsrHandle,
    app: AppHandle,
}

impl AudioSink for SessionAudio {
    fn ready(&self) {
        let _ = self.tx.send(Cmd::AudioReady(self.id));
    }
    fn samples(&self, samples: Vec<f32>) {
        self.asr.audio(self.id, samples);
    }
    fn level(&self, level: f32) {
        let _ = self.app.emit_to("widget", WIDGET_EVENT, WidgetEvent::Level { session_id: self.id, level });
    }
    fn error(&self, kind: ErrorKind) {
        let _ = self.tx.send(Cmd::AudioError(self.id, kind));
    }
}

/// Audio sink for the microphone test in onboarding/preferences.
pub struct MicTestSink(pub AppHandle);

impl AudioSink for MicTestSink {
    fn ready(&self) {}
    fn samples(&self, _s: Vec<f32>) {}
    fn level(&self, level: f32) {
        let _ = self.0.emit_to("settings", SETTINGS_EVENT, SettingsEvent::MicLevel { level });
    }
    fn error(&self, kind: ErrorKind) {
        log::warn!("mic test error {kind:?}");
    }
}

pub fn create(app: &AppHandle, config_dir: PathBuf, models_dir: PathBuf, s: Settings) -> (Arc<Shared>, Receiver<Cmd>) {
    let (tx, rx) = crossbeam_channel::unbounded();
    let asr = worker::spawn(Arc::new(AsrBridge { tx: tx.clone(), app: app.clone() }));
    let shared = Arc::new(Shared {
        settings: RwLock::new(s),
        config_dir,
        models_dir,
        model_state: Mutex::new((ModelState::Unloaded, None)),
        tx,
        asr,
        mic_test: Mutex::new(None),
        downloads: Mutex::new(HashMap::new()),
        start_conflict: AtomicBool::new(false),
    });
    (shared, rx)
}

pub fn run(app: AppHandle, shared: Arc<Shared>, rx: Receiver<Cmd>) {
    std::thread::Builder::new()
        .name("hush-controller".into())
        .spawn(move || Controller::new(app, shared).run(rx))
        .expect("spawn controller");
}

#[derive(PartialEq, Eq, Hash, Clone, Copy, PartialOrd, Ord, Debug)]
enum Key {
    Finish,
    FinishSend,
    Pause,
    Cancel,
}

struct Controller {
    app: AppHandle,
    shared: Arc<Shared>,
    session: Session,
    t0: Instant,
    capture: Option<Capture>,
    target: Option<Target>,
    committed: String,
    tentative: String,
    keys: BTreeSet<Key>,
    registered: HashMap<Key, String>,
    send_refused: bool,
    hide_deadline: Option<Instant>,
    retry_target: Option<String>,
    run_main: MainRunner,
    last_phase: Phase,
}

impl Controller {
    fn new(app: AppHandle, shared: Arc<Shared>) -> Self {
        let main_app = app.clone();
        let run_main: MainRunner = Arc::new(move |f| {
            let _ = main_app.run_on_main_thread(f);
        });
        Self {
            app,
            shared,
            session: Session::new(),
            t0: Instant::now(),
            capture: None,
            target: None,
            committed: String::new(),
            tentative: String::new(),
            keys: BTreeSet::new(),
            registered: HashMap::new(),
            send_refused: false,
            hide_deadline: None,
            retry_target: None,
            run_main,
            last_phase: Phase::Idle,
        }
    }

    fn now(&self) -> Duration {
        self.t0.elapsed()
    }

    fn run(mut self, rx: Receiver<Cmd>) {
        loop {
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(cmd) => self.on_cmd(cmd),
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => self.on_tick(),
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    fn on_tick(&mut self) {
        if let Some(d) = self.hide_deadline {
            if Instant::now() >= d {
                // The view never confirmed its exit animation.
                self.settle(self.session.id());
            }
        }
        if self.session.phase() == Phase::Error {
            let name = platform::frontmost().filter(|(pid, ..)| *pid != std::process::id() as i32).map(|(_, _, n)| n);
            if name != self.retry_target {
                self.retry_target = name;
                self.emit_state();
            }
        }
    }

    fn on_cmd(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Input(i) => self.apply(i),
            Cmd::Action(a) => self.on_action(a),
            Cmd::AudioReady(id) => self.apply(Input::AudioReady(id)),
            Cmd::AudioError(id, k) => self.apply(Input::Failure(id, k)),
            Cmd::AsrFailed(id, k) => {
                if id == self.session.id() && self.session.is_active() {
                    self.apply(Input::Failure(id, k));
                }
            }
            Cmd::Partial(id, c, t) => {
                if id == self.session.id()
                    && matches!(self.session.phase(), Phase::Preparing | Phase::Recording | Phase::Paused | Phase::Finalizing)
                {
                    self.committed = c;
                    self.tentative = t;
                    self.emit(WidgetEvent::Transcript {
                        session_id: id,
                        committed: self.committed.clone(),
                        tentative: self.tentative.clone(),
                    });
                }
            }
            Cmd::Final(id, text, stats) => {
                log::info!("session {id}: final stats {stats:?}");
                if id == self.session.id() && self.session.phase() == Phase::Finalizing {
                    self.committed = text.clone();
                    self.tentative.clear();
                }
                self.apply(Input::Transcript(id, text));
            }
            Cmd::MicPermission(id, granted) => {
                if id == self.session.id() && self.session.phase() == Phase::Preparing {
                    if granted {
                        self.start_capture(id);
                    } else {
                        self.apply(Input::Failure(id, ErrorKind::MicPermission));
                    }
                }
                self.emit_permissions();
            }
            Cmd::Settled(id) => self.settle(id),
            Cmd::SettingsChanged => {
                self.registered.clear();
                let keys = std::mem::take(&mut self.keys);
                self.unregister_keys(&keys);
                self.sync_keys();
            }
            Cmd::PanelDragged => self.save_drag_position(),
        }
    }

    fn on_action(&mut self, a: WidgetAction) {
        match a {
            WidgetAction::TogglePause => self.apply(Input::TogglePause),
            WidgetAction::Finish => self.apply(Input::Finish { send: false }),
            WidgetAction::Cancel => self.apply(Input::Cancel),
            WidgetAction::Copy => self.apply(Input::Copy),
            WidgetAction::Retry => self.apply(Input::Retry),
            WidgetAction::Dismiss => self.apply(Input::Dismiss),
            WidgetAction::OpenSettings => {
                crate::open_settings(&self.app);
                self.apply(Input::Dismiss);
            }
            WidgetAction::OpenAccessibility => {
                platform::prompt_ax();
                platform::open_privacy_pane("accessibility");
            }
            WidgetAction::OpenMicrophone => platform::open_privacy_pane("microphone"),
        }
    }

    fn settle(&mut self, id: SessionId) {
        if id != self.session.id() {
            return;
        }
        if matches!(self.session.phase(), Phase::Success | Phase::Cancelled) {
            self.apply(Input::Dismiss);
        }
        if self.session.phase() == Phase::Idle {
            self.hide_deadline = None;
            let app = self.app.clone();
            let _ = self.app.run_on_main_thread(move || platform::panel::hide(&app));
            self.committed.clear();
            self.tentative.clear();
            if !self.shared.settings.read().keep_warm {
                self.shared.asr.unload();
            }
        }
    }

    fn apply(&mut self, input: Input) {
        let mut queue = std::collections::VecDeque::from([input]);
        while let Some(i) = queue.pop_front() {
            let fx = self.session.handle(self.now(), i);
            for e in fx {
                if let Some(next) = self.execute(e) {
                    queue.push_back(next);
                }
            }
        }
        self.after_transition();
    }

    fn after_transition(&mut self) {
        let phase = self.session.phase();
        self.sync_keys();
        if phase == Phase::Error {
            self.retry_target =
                platform::frontmost().filter(|(pid, ..)| *pid != std::process::id() as i32).map(|(_, _, n)| n);
        }
        if (phase == Phase::Idle) != (self.last_phase == Phase::Idle) || self.session.is_active() != is_active(self.last_phase) {
            crate::tray::set_recording(&self.app, self.session.is_active());
        }
        self.last_phase = phase;
        self.emit_state();
    }

    fn execute(&mut self, e: Effect) -> Option<Input> {
        match e {
            Effect::CaptureTarget(_) => {
                self.target = platform::capture_target(true);
                self.committed.clear();
                self.tentative.clear();
                self.send_refused = false;
                self.hide_deadline = None;
                None
            }
            Effect::ShowPanel => {
                self.show_panel();
                None
            }
            Effect::HidePanel => {
                self.hide_deadline = Some(Instant::now() + Duration::from_millis(2500));
                None
            }
            Effect::RegisterSessionKeys | Effect::UnregisterSessionKeys => None, // see sync_keys
            Effect::StartAsr(id) => {
                let s = self.shared.settings.read().clone();
                let state = self.shared.model_state.lock().0;
                if matches!(state, ModelState::Unloaded | ModelState::Failed) {
                    if self.shared.model_path().is_none() {
                        return Some(Input::Failure(id, ErrorKind::ModelMissing));
                    }
                    self.shared.load_model();
                }
                self.shared.asr.start(
                    id,
                    SessionOptions {
                        language: s.dictation_language(),
                        glossary_prompt: glossary_prompt(&s.glossary),
                        glossary: s.glossary,
                    },
                );
                None
            }
            Effect::StartAudio(id) => match platform::microphone_status() {
                Permission::Granted => self.start_capture(id),
                Permission::NotDetermined => {
                    let tx = self.shared.tx.clone();
                    platform::request_microphone(move |g| {
                        let _ = tx.send(Cmd::MicPermission(id, g));
                    });
                    None
                }
                _ => Some(Input::Failure(id, ErrorKind::MicPermission)),
            },
            Effect::StopAudio => {
                // Joins the pump: every captured sample reaches the
                // recogniser before a following FinalizeAsr.
                if let Some(c) = self.capture.take() {
                    c.stop();
                }
                None
            }
            Effect::FinalizeAsr(id) => {
                self.shared.asr.finalize(id);
                None
            }
            Effect::CancelAsr(id) => {
                self.shared.asr.cancel(id);
                None
            }
            Effect::Deliver { id, text, send, confirmed } => {
                let current = platform::capture_target(true);
                let result = if current.as_ref().is_some_and(|c| c.info.pid == std::process::id() as i32) {
                    self.rehearsal(&text)
                } else {
                    let s = self.shared.settings.read().clone();
                    platform::deliver(
                        self.target.as_ref(),
                        current.as_ref(),
                        &platform::Request {
                            text: &text,
                            send,
                            confirmed,
                            send_allowed: &s.send_allowed,
                            glossary: &s.glossary,
                            run_main: self.run_main.clone(),
                        },
                    )
                };
                self.send_refused = send && !matches!(result, Ok(crate::core::session::DeliveryOutcome::Sent));
                log::info!("session {id}: delivery {:?}", result.as_ref().map_err(|e| *e));
                Some(Input::Delivered(id, result))
            }
            Effect::CopyToClipboard(text) => {
                if !platform::copy_text(&text, &self.run_main) {
                    log::warn!("copy to clipboard failed");
                }
                None
            }
            Effect::ForgetResult => {
                self.committed.clear();
                self.tentative.clear();
                None
            }
        }
    }

    /// Delivery into Hush's own onboarding rehearsal field.
    fn rehearsal(&self, text: &str) -> Result<crate::core::session::DeliveryOutcome, ErrorKind> {
        let visible = self.app.get_webview_window("settings").is_some_and(|w| w.is_visible().unwrap_or(false));
        if !visible {
            return Err(ErrorKind::TargetUnknown);
        }
        let _ = self.app.emit_to("settings", SETTINGS_EVENT, SettingsEvent::Rehearsal { text: text.to_string() });
        Ok(crate::core::session::DeliveryOutcome::Inserted)
    }

    fn start_capture(&mut self, id: SessionId) -> Option<Input> {
        if let Some(c) = self.capture.take() {
            c.stop();
        }
        let device = self.shared.settings.read().input_device.clone();
        let sink = SessionAudio { id, tx: self.shared.tx.clone(), asr: self.shared.asr.clone(), app: self.app.clone() };
        match Capture::start(device.as_deref(), sink) {
            Ok(c) => {
                self.capture = Some(c);
                None
            }
            Err(k) => Some(Input::Failure(id, k)),
        }
    }

    fn show_panel(&mut self) {
        let app = self.app.clone();
        let settings = self.shared.settings.read().clone();
        let target_frame = self.target.as_ref().and_then(|t| t.window_frame);
        let caret = self.target.as_ref().and_then(|t| t.caret);
        let shared = self.shared.clone();
        let _ = self.app.run_on_main_thread(move || {
            let Some(w) = app.get_webview_window("widget") else { return };
            let layout = platform::panel::position(&w, target_frame, caret, |k| settings.anchor_for(k));
            let (grow, width) = layout.map(|l| (l.grow, l.width)).unwrap_or((crate::core::placement::Grow::Up, 384.0));
            let _ = app.emit_to(
                "widget",
                WIDGET_EVENT,
                WidgetEvent::Layout {
                    grow,
                    width,
                    show_preview: settings.show_preview,
                    reduce_transparency: platform::reduce_transparency(),
                },
            );
            platform::panel::show(&app);
            drop(shared);
        });
    }

    fn save_drag_position(&mut self) {
        let app = self.app.clone();
        let shared = self.shared.clone();
        let _ = self.app.run_on_main_thread(move || {
            let Some(w) = app.get_webview_window("widget") else { return };
            if let Some((key, visible, frame)) = platform::panel::current_frame(&w) {
                let anchor = crate::core::placement::anchor_from_frame(visible, frame);
                {
                    let mut s = shared.settings.write();
                    s.position = settings::PositionMode::Custom;
                    s.custom_positions.insert(key, anchor);
                }
                shared.save_settings();
            }
        });
    }

    fn desired_keys(&self) -> BTreeSet<Key> {
        match self.session.phase() {
            Phase::Preparing | Phase::Recording | Phase::Paused | Phase::Finalizing => {
                [Key::Finish, Key::FinishSend, Key::Pause, Key::Cancel].into()
            }
            Phase::Error => [Key::Cancel].into(),
            _ => BTreeSet::new(),
        }
    }

    fn key_string(&self, k: Key) -> String {
        let s = self.shared.settings.read();
        match k {
            Key::Finish => s.shortcuts.finish.clone(),
            Key::FinishSend => s.shortcuts.finish_send.clone(),
            Key::Pause => s.shortcuts.pause.clone(),
            Key::Cancel => s.shortcuts.cancel.clone(),
        }
    }

    fn unregister_keys(&mut self, keys: &BTreeSet<Key>) {
        let gs = self.app.global_shortcut();
        for k in keys {
            let s = self.registered.remove(k).unwrap_or_else(|| self.key_string(*k));
            let _ = gs.unregister(s.as_str());
        }
    }

    /// Session shortcuts exist only while a session needs them.
    fn sync_keys(&mut self) {
        let want = self.desired_keys();
        let remove: BTreeSet<Key> = self.keys.difference(&want).copied().collect();
        self.unregister_keys(&remove);
        for k in &remove {
            self.keys.remove(k);
        }
        let gs = self.app.global_shortcut();
        for k in want.difference(&self.keys.clone()).copied().collect::<Vec<_>>() {
            let s = self.key_string(k);
            match gs.register(s.as_str()) {
                Ok(()) => {
                    self.registered.insert(k, s);
                    self.keys.insert(k);
                }
                Err(e) => log::warn!("session shortcut {k:?} unavailable: {e}"),
            }
        }
    }

    fn emit(&self, ev: WidgetEvent) {
        let _ = self.app.emit_to("widget", WIDGET_EVENT, ev);
    }

    fn emit_state(&self) {
        let now = self.now();
        let phase = self.session.phase();
        let error = self.session.error().filter(|_| phase == Phase::Error).map(|kind| ErrorInfo {
            kind,
            actions: actions_for(kind, self.session.result().is_some()),
        });
        let (committed, tentative) = match (phase, self.session.result()) {
            (Phase::Error | Phase::Delivering, Some(r)) => (r.to_string(), String::new()),
            _ => (self.committed.clone(), self.tentative.clone()),
        };
        self.emit(WidgetEvent::State(WidgetState {
            session_id: self.session.id(),
            phase,
            elapsed_ms: self.session.elapsed(now).as_millis() as u64,
            running: phase == Phase::Recording,
            committed,
            tentative,
            error,
            outcome: self.session.outcome(),
            send_refused: self.send_refused,
            retry_target: self.retry_target.clone(),
        }));
    }

    fn emit_permissions(&self) {
        crate::commands::emit_permissions(&self.app);
    }
}

fn is_active(p: Phase) -> bool {
    matches!(p, Phase::Preparing | Phase::Recording | Phase::Paused | Phase::Finalizing | Phase::Delivering)
}

/// Map a pressed global shortcut to a command.
pub fn on_shortcut(app: &AppHandle, shortcut: &tauri_plugin_global_shortcut::Shortcut) {
    let Some(shared) = app.try_state::<Arc<Shared>>() else { return };
    let s = shared.settings.read().shortcuts.clone();
    let is = |text: &str| text.parse::<tauri_plugin_global_shortcut::Shortcut>().is_ok_and(|x| &x == shortcut);
    let cmd = if is(&s.start) {
        Cmd::Input(Input::Start)
    } else if is(&s.finish_send) {
        Cmd::Input(Input::Finish { send: true })
    } else if is(&s.finish) {
        Cmd::Input(Input::Finish { send: false })
    } else if is(&s.pause) {
        Cmd::Input(Input::TogglePause)
    } else if is(&s.cancel) {
        Cmd::Input(Input::Cancel)
    } else {
        return;
    };
    shared.send(cmd);
}
