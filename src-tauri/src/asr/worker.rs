//! Dedicated inference thread: owns the model, turns the audio stream into
//! stable partials and a final transcript.
//!
//! The capture thread never waits for inference. Audio is appended to a
//! window; while recording, the window is re-decoded every `step` (adaptive
//! to how long decoding takes) and fed to the [`Stabilizer`]. Committed
//! segments are trimmed from the window so a long dictation is never
//! reprocessed from the start. On finish only the remaining window is
//! decoded once more with a more thorough search.

use super::engine::{DecodeOptions, Recognizer, Segment};
use crate::audio::levels::has_speech;
use crate::core::session::{ErrorKind, SessionId};
use crate::core::stabilizer::{norm, words, Stabilizer};
use crate::core::text::{apply_glossary, sanitize_general, GlossaryEntry};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const RATE: usize = 16_000;
const MIN_STEP: Duration = Duration::from_millis(700);
const MAX_STEP: Duration = Duration::from_millis(3000);
/// Start trimming once the window is longer than this.
const TRIM_AFTER_S: usize = 12;
/// Never let the window grow past this (whisper's context is 30 s).
const HARD_LIMIT_S: usize = 27;

#[derive(Debug, Clone)]
pub struct SessionOptions {
    pub language: Option<String>,
    pub glossary: Vec<GlossaryEntry>,
    pub glossary_prompt: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelState {
    Unloaded,
    Loading,
    Ready,
    Failed,
}

pub trait AsrSink: Send + Sync + 'static {
    fn partial(&self, id: SessionId, committed: &str, tentative: &str);
    fn final_text(&self, id: SessionId, text: String, stats: FinalStats);
    fn failed(&self, id: SessionId, kind: ErrorKind);
    fn model_state(&self, state: ModelState, backend: Option<&'static str>);
}

#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinalStats {
    pub audio_ms: u64,
    pub final_decode_ms: u64,
    pub first_partial_ms: Option<u64>,
    pub partial_passes: u32,
}

pub type Loader = Box<dyn Fn() -> Result<Box<dyn Recognizer>, String> + Send>;

enum Msg {
    Load(Loader),
    Unload,
    Start(SessionId, SessionOptions),
    Audio(SessionId, Vec<f32>),
    Finalize(SessionId),
    Cancel(SessionId),
    Shutdown,
}

#[derive(Clone)]
pub struct AsrHandle {
    tx: Sender<Msg>,
    abort: Arc<AtomicBool>,
    current: Arc<AtomicU64>,
}

impl AsrHandle {
    pub fn load(&self, loader: Loader) {
        let _ = self.tx.send(Msg::Load(loader));
    }
    pub fn unload(&self) {
        let _ = self.tx.send(Msg::Unload);
    }
    pub fn start(&self, id: SessionId, opts: SessionOptions) {
        let _ = self.tx.send(Msg::Start(id, opts));
    }
    pub fn audio(&self, id: SessionId, samples: Vec<f32>) {
        let _ = self.tx.send(Msg::Audio(id, samples));
    }
    pub fn finalize(&self, id: SessionId) {
        let _ = self.tx.send(Msg::Finalize(id));
    }
    /// Abort any in-flight decode of this session immediately.
    pub fn cancel(&self, id: SessionId) {
        if self.current.load(Ordering::Acquire) == id {
            self.abort.store(true, Ordering::Release);
        }
        let _ = self.tx.send(Msg::Cancel(id));
    }
    pub fn shutdown(&self) {
        self.abort.store(true, Ordering::Release);
        let _ = self.tx.send(Msg::Shutdown);
    }
}

struct Live {
    id: SessionId,
    opts: SessionOptions,
    window: Vec<f32>,
    total_samples: usize,
    decoded_len: usize,
    step: Duration,
    stab: Stabilizer,
    locked_language: Option<String>,
    finalize: bool,
    started: Instant,
    first_partial: Option<Duration>,
    passes: u32,
}

pub fn spawn(sink: Arc<dyn AsrSink>) -> AsrHandle {
    let (tx, rx) = crossbeam_channel::unbounded();
    let abort = Arc::new(AtomicBool::new(false));
    let current = Arc::new(AtomicU64::new(0));
    let handle = AsrHandle { tx, abort: abort.clone(), current: current.clone() };
    std::thread::Builder::new()
        .name("hush-asr".into())
        .spawn(move || Worker { rx, sink, abort, current, rec: None, live: None }.run())
        .expect("spawn asr thread");
    handle
}

struct Worker {
    rx: Receiver<Msg>,
    sink: Arc<dyn AsrSink>,
    abort: Arc<AtomicBool>,
    current: Arc<AtomicU64>,
    rec: Option<Box<dyn Recognizer>>,
    live: Option<Live>,
}

const HALLUCINATIONS: &[&str] = &[
    "subtítulos realizados por la comunidad de amaraorg",
    "subtitulos realizados por la comunidad de amaraorg",
    "gracias por ver el video",
    "gracias por ver",
    "suscríbete",
    "thank you for watching",
    "thanks for watching",
    "subtitles by the amaraorg community",
    "música",
    "music",
];

fn is_annotation(text: &str) -> bool {
    let t = text.trim();
    (t.starts_with('[') && t.ends_with(']')) || (t.starts_with('(') && t.ends_with(')')) || t.chars().all(|c| !c.is_alphanumeric())
}

/// Drop segments that are not backed by voice in the audio.
fn filter_segments(segments: Vec<Segment>, audio: &[f32]) -> Vec<Segment> {
    segments
        .into_iter()
        .filter(|s| {
            if is_annotation(&s.text) {
                return false;
            }
            let a = ((s.t0_ms.max(0) as usize) * RATE / 1000).min(audio.len());
            let b = ((s.t1_ms.max(0) as usize) * RATE / 1000).clamp(a, audio.len());
            let voiced = has_speech(&audio[a..b], 3);
            let phrase: String = norm(&s.text.replace(['.', ' '], "")).to_string();
            let known = HALLUCINATIONS.iter().any(|h| norm(&h.replace(' ', "")) == phrase);
            !(known && !has_speech(&audio[a..b], 15)) && !(s.no_speech > 0.6 && !voiced)
        })
        .collect()
}

/// Peak-normalise a copy of the window (quiet microphones decode better).
fn normalized(audio: &[f32]) -> Vec<f32> {
    let peak = audio.iter().fold(0f32, |m, v| m.max(v.abs()));
    let gain = if peak > 1e-4 { (0.9 / peak).min(8.0) } else { 1.0 };
    audio.iter().map(|v| v * gain).collect()
}

impl Worker {
    fn run(mut self) {
        loop {
            let msg = if self.live.as_ref().is_some_and(|l| l.finalize || self.due(l)) {
                match self.rx.try_recv() {
                    Ok(m) => Some(m),
                    Err(_) => None,
                }
            } else if self.live.is_some() {
                match self.rx.recv_timeout(Duration::from_millis(30)) {
                    Ok(m) => Some(m),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                match self.rx.recv() {
                    Ok(m) => Some(m),
                    Err(_) => return,
                }
            };
            if let Some(m) = msg {
                if !self.handle(m) {
                    return;
                }
                continue; // drain the queue before decoding
            }
            self.tick();
        }
    }

    fn due(&self, l: &Live) -> bool {
        let new = l.window.len().saturating_sub(l.decoded_len);
        new as f64 >= l.step.as_secs_f64() * RATE as f64
    }

    fn handle(&mut self, m: Msg) -> bool {
        match m {
            Msg::Load(loader) => {
                self.rec = None;
                self.sink.model_state(ModelState::Loading, None);
                match loader() {
                    Ok(r) => {
                        let backend = r.backend();
                        self.rec = Some(r);
                        self.sink.model_state(ModelState::Ready, Some(backend));
                    }
                    Err(e) => {
                        log::error!("model load failed: {e}");
                        self.sink.model_state(ModelState::Failed, None);
                    }
                }
            }
            Msg::Unload => {
                self.rec = None;
                self.sink.model_state(ModelState::Unloaded, None);
            }
            Msg::Start(id, opts) => {
                self.abort.store(false, Ordering::Release);
                self.current.store(id, Ordering::Release);
                if self.rec.is_none() {
                    self.sink.failed(id, ErrorKind::ModelMissing);
                    return true;
                }
                self.live = Some(Live {
                    id,
                    locked_language: opts.language.clone(),
                    opts,
                    window: Vec::with_capacity(RATE * 30),
                    total_samples: 0,
                    decoded_len: 0,
                    step: MIN_STEP,
                    stab: Stabilizer::new(),
                    finalize: false,
                    started: Instant::now(),
                    first_partial: None,
                    passes: 0,
                });
            }
            Msg::Audio(id, samples) => {
                if let Some(l) = self.live.as_mut().filter(|l| l.id == id) {
                    l.total_samples += samples.len();
                    l.window.extend_from_slice(&samples);
                }
            }
            Msg::Finalize(id) => {
                if let Some(l) = self.live.as_mut().filter(|l| l.id == id) {
                    l.finalize = true;
                } else if self.current.load(Ordering::Acquire) == id && self.rec.is_some() {
                    // Session never started decoding (e.g. finished at once).
                    self.sink.final_text(id, String::new(), FinalStats::default());
                }
            }
            Msg::Cancel(id) => {
                if self.live.as_ref().is_some_and(|l| l.id == id) {
                    self.live = None;
                }
                let _ = self.current.compare_exchange(id, 0, Ordering::AcqRel, Ordering::Acquire);
            }
            Msg::Shutdown => return false,
        }
        true
    }

    fn prompt(l: &Live) -> String {
        let committed = l.stab.committed_text();
        let tail: Vec<&str> = committed.split_whitespace().rev().take(32).collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        let mut p = l.opts.glossary_prompt.clone();
        if !tail.is_empty() {
            if !p.is_empty() {
                p.push(' ');
            }
            p.push_str(&tail.join(" "));
        }
        p
    }

    fn tick(&mut self) {
        let Some(mut l) = self.live.take() else { return };
        let Some(rec) = self.rec.as_mut() else {
            self.sink.failed(l.id, ErrorKind::ModelMissing);
            return;
        };
        if l.finalize {
            let t = Instant::now();
            let text = if has_speech(&l.window, 3) {
                let opts = DecodeOptions {
                    language: l.locked_language.clone(),
                    prompt: Self::prompt(&l),
                    thorough: true,
                };
                match rec.decode(&normalized(&l.window), &opts, self.abort.clone()) {
                    Ok(d) => {
                        let segs = filter_segments(d.segments, &l.window);
                        let hyp: Vec<String> = segs.iter().flat_map(|s| words(&s.text)).collect();
                        l.stab.finish(&hyp)
                    }
                    Err(e) => {
                        if self.abort.load(Ordering::Acquire) {
                            return; // cancelled
                        }
                        log::error!("final decode failed: {e}");
                        self.sink.failed(l.id, ErrorKind::ModelFailed);
                        return;
                    }
                }
            } else {
                l.stab.finish(&[])
            };
            let text = sanitize_general(&apply_glossary(&text, &l.opts.glossary));
            let stats = FinalStats {
                audio_ms: (l.total_samples * 1000 / RATE) as u64,
                final_decode_ms: t.elapsed().as_millis() as u64,
                first_partial_ms: l.first_partial.map(|d| d.as_millis() as u64),
                partial_passes: l.passes,
            };
            log::info!(
                "final: audio {} ms, decode {} ms, partial passes {}",
                stats.audio_ms,
                stats.final_decode_ms,
                stats.partial_passes
            );
            if !self.abort.load(Ordering::Acquire) {
                self.sink.final_text(l.id, text, stats);
            }
            return;
        }

        // Partial pass.
        l.decoded_len = l.window.len();
        if !has_speech(&l.window, 5) {
            self.live = Some(l);
            return;
        }
        let opts = DecodeOptions { language: l.locked_language.clone(), prompt: Self::prompt(&l), thorough: false };
        let t = Instant::now();
        let audio = normalized(&l.window);
        let decoded = rec.decode(&audio, &opts, self.abort.clone());
        let dt = t.elapsed();
        // Slow machine: decode less often, never fall behind the speaker.
        l.step = (dt.mul_f32(1.5)).clamp(MIN_STEP, MAX_STEP);
        let d = match decoded {
            Ok(d) => d,
            Err(e) => {
                if !self.abort.load(Ordering::Acquire) {
                    log::warn!("partial decode failed: {e}");
                    self.live = Some(l);
                }
                return;
            }
        };
        l.passes += 1;
        if l.locked_language.is_none() && l.window.len() > RATE * 3 {
            l.locked_language = d.language.clone();
        }
        let segs = filter_segments(d.segments, &l.window);
        let hyp: Vec<String> = segs.iter().flat_map(|s| words(&s.text)).collect();
        if l.stab.push(&hyp) || l.first_partial.is_none() {
            if l.first_partial.is_none() && !hyp.is_empty() {
                l.first_partial = Some(l.started.elapsed());
            }
            let committed = apply_glossary(&l.stab.committed_text(), &l.opts.glossary);
            let tentative = apply_glossary(&l.stab.tentative_text(), &l.opts.glossary);
            self.sink.partial(l.id, &committed, &tentative);
        }
        Self::trim(&mut l, &segs);
        self.live = Some(l);
    }

    /// Drop committed audio from the start of the window at a segment end.
    fn trim(l: &mut Live, segs: &[Segment]) {
        if l.window.len() <= RATE * TRIM_AFTER_S {
            return;
        }
        let window_ms = (l.window.len() * 1000 / RATE) as i64;
        let mut cum = 0usize;
        let mut cut: Option<(usize, usize)> = None; // (samples, words)
        for s in segs {
            cum += words(&s.text).len();
            if cum > l.stab.window_committed() || s.t1_ms > window_ms - 1000 {
                break;
            }
            cut = Some(((s.t1_ms.max(0) as usize) * RATE / 1000, cum));
        }
        if let Some((samples, w)) = cut {
            let samples = samples.min(l.window.len());
            l.window.drain(..samples);
            l.decoded_len = l.decoded_len.saturating_sub(samples);
            l.stab.trim_window(w);
        } else if l.window.len() > RATE * HARD_LIMIT_S {
            // No usable boundary: keep the text, restart the window.
            log::warn!("window hard limit reached; committing tentative text");
            l.stab.finish_with_tentative();
            let n = l.window.len();
            l.window.clear();
            l.decoded_len = l.decoded_len.saturating_sub(n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use parking_lot::Mutex;

    /// Fake recogniser: "hears" one word per second of voiced audio.
    struct Fake {
        vocab: Vec<&'static str>,
    }
    impl Recognizer for Fake {
        fn decode(
            &mut self,
            audio: &[f32],
            _o: &DecodeOptions,
            _a: Arc<AtomicBool>,
        ) -> Result<super::super::engine::Decoded, String> {
            let secs = audio.len() / RATE;
            let mut segs = Vec::new();
            for i in 0..secs {
                let chunk = &audio[i * RATE..(i + 1) * RATE];
                if has_speech(chunk, 3) {
                    segs.push(Segment {
                        text: format!(" {}", self.vocab[i % self.vocab.len()]),
                        t0_ms: (i * 1000) as i64,
                        t1_ms: ((i + 1) * 1000) as i64,
                        no_speech: 0.0,
                    });
                }
            }
            Ok(super::super::engine::Decoded { segments: segs, language: Some("es".into()) })
        }
        fn backend(&self) -> &'static str {
            "fake"
        }
    }

    #[derive(Default)]
    struct Sink {
        partials: Mutex<Vec<(SessionId, String, String)>>,
        finals: Mutex<Vec<(SessionId, String)>>,
        failures: Mutex<Vec<(SessionId, ErrorKind)>>,
    }
    impl AsrSink for Sink {
        fn partial(&self, id: SessionId, c: &str, t: &str) {
            self.partials.lock().push((id, c.into(), t.into()));
        }
        fn final_text(&self, id: SessionId, text: String, _s: FinalStats) {
            self.finals.lock().push((id, text));
        }
        fn failed(&self, id: SessionId, k: ErrorKind) {
            self.failures.lock().push((id, k));
        }
        fn model_state(&self, _s: ModelState, _b: Option<&'static str>) {}
    }

    fn voice(secs: usize) -> Vec<f32> {
        (0..secs * RATE).map(|i| (i as f32 * 0.07).sin() * 0.3).collect()
    }

    fn opts() -> SessionOptions {
        SessionOptions { language: Some("es".into()), glossary: vec![], glossary_prompt: String::new() }
    }

    fn wait_for(cond: impl Fn() -> bool) {
        let t = Instant::now();
        while !cond() {
            assert!(t.elapsed() < Duration::from_secs(5), "timeout");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn worker(sink: Arc<Sink>) -> AsrHandle {
        let h = spawn(sink);
        h.load(Box::new(|| Ok(Box::new(Fake { vocab: vec!["uno", "dos", "tres", "cuatro", "cinco"] }) as Box<dyn Recognizer>)));
        h
    }

    #[test]
    fn silence_never_produces_text() {
        let sink = Arc::new(Sink::default());
        let h = worker(sink.clone());
        h.start(1, opts());
        h.audio(1, vec![0.0; RATE * 4]);
        h.finalize(1);
        wait_for(|| !sink.finals.lock().is_empty());
        assert_eq!(sink.finals.lock()[0], (1, String::new()));
        assert!(sink.partials.lock().is_empty());
    }

    #[test]
    fn streams_partials_then_final() {
        let sink = Arc::new(Sink::default());
        let h = worker(sink.clone());
        h.start(1, opts());
        for _ in 0..3 {
            h.audio(1, voice(1));
            std::thread::sleep(Duration::from_millis(60));
        }
        wait_for(|| !sink.partials.lock().is_empty());
        h.finalize(1);
        wait_for(|| !sink.finals.lock().is_empty());
        assert_eq!(sink.finals.lock()[0].1, "uno dos tres");
    }

    #[test]
    fn cancelled_session_emits_nothing_more() {
        let sink = Arc::new(Sink::default());
        let h = worker(sink.clone());
        h.start(1, opts());
        h.audio(1, voice(2));
        h.cancel(1);
        h.finalize(1);
        h.start(2, opts());
        h.audio(2, voice(1));
        h.finalize(2);
        wait_for(|| !sink.finals.lock().is_empty());
        std::thread::sleep(Duration::from_millis(50));
        let finals = sink.finals.lock();
        assert_eq!(finals.len(), 1);
        assert_eq!(finals[0].0, 2);
    }

    #[test]
    fn long_dictation_trims_window_without_losing_words() {
        let sink = Arc::new(Sink::default());
        let h = worker(sink.clone());
        h.start(1, opts());
        for _ in 0..40 {
            h.audio(1, voice(1));
            std::thread::sleep(Duration::from_millis(15));
        }
        h.finalize(1);
        wait_for(|| !sink.finals.lock().is_empty());
        let text = sink.finals.lock()[0].1.clone();
        assert_eq!(text.split_whitespace().count(), 40, "{text}");
    }

    #[test]
    fn missing_model_fails_fast() {
        let sink = Arc::new(Sink::default());
        let h = spawn(sink.clone());
        h.start(1, opts());
        wait_for(|| !sink.failures.lock().is_empty());
        assert_eq!(sink.failures.lock()[0], (1, ErrorKind::ModelMissing));
    }

    #[test]
    fn hallucinated_phrase_over_silence_is_dropped() {
        let audio = vec![0f32; RATE * 2];
        let segs = vec![Segment { text: " Gracias por ver el video.".into(), t0_ms: 0, t1_ms: 2000, no_speech: 0.2 }];
        assert!(filter_segments(segs, &audio).is_empty());
    }
}
