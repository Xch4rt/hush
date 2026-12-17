//! Executes a delivery plan on macOS.

use super::access::{self, AxInsert, Target};
use super::paste;
use crate::core::delivery::{plan, Method, PolicyInput, Sanitize};
use crate::core::session::{DeliveryOutcome, ErrorKind};
use crate::core::text::{adapt_to_context, sanitize_for_terminal, sanitize_general, GlossaryEntry};
use std::sync::Arc;
use std::time::Duration;

pub type MainRunner = Arc<dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync>;

/// A clipboard snapshot waiting to be restored, with the change count of
/// the transient text that replaced it.
static PENDING: parking_lot::Mutex<Option<(paste::Snapshot, isize)>> = parking_lot::Mutex::new(None);

fn run_sync<T: Send + 'static>(run_main: &MainRunner, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    run_main(Box::new(move || {
        let _ = tx.send(f());
    }));
    rx.recv_timeout(Duration::from_secs(2)).ok()
}

pub struct Request<'a> {
    pub text: &'a str,
    pub send: bool,
    pub confirmed: bool,
    pub send_allowed: &'a [String],
    pub glossary: &'a [GlossaryEntry],
    /// Runs a closure on the main thread (used to restore the clipboard).
    pub run_main: MainRunner,
}

/// How long the destination gets to read the pasteboard before restoring.
const RESTORE_AFTER: Duration = Duration::from_millis(650);

pub fn deliver(initial: Option<&Target>, current: Option<&Target>, req: &Request) -> Result<DeliveryOutcome, ErrorKind> {
    let p = plan(&PolicyInput {
        own_pid: std::process::id() as i32,
        ax_trusted: access::is_trusted(),
        initial: initial.map(|t| &t.info),
        current: current.map(|t| &t.info),
        confirmed: req.confirmed,
        send_requested: req.send,
        send_allowed: req.send_allowed,
        secure_input_active: access::secure_input_active(),
    })?;
    let current = current.ok_or(ErrorKind::TargetUnknown)?;
    let mut text = match p.sanitize {
        Sanitize::Terminal => sanitize_for_terminal(req.text),
        Sanitize::General => sanitize_general(req.text),
    };
    if p.sanitize == Sanitize::General {
        text = adapt_to_context(&text, current.info.text_before.as_deref(), req.glossary);
    } else if !text.is_empty() {
        // Terminals: we cannot read the prompt line; just keep words apart
        // from a preceding character.
        text = text.trim_start().to_string();
    }
    if text.trim().is_empty() {
        return Err(ErrorKind::NoSpeech);
    }

    if p.method == Method::AxInsert {
        if let Some(el) = &current.element {
            match access::insert(el, &text) {
                AxInsert::Verified => {
                    if p.send {
                        paste::wait_modifiers_released(Duration::from_millis(800));
                        std::thread::sleep(Duration::from_millis(60));
                        paste::post_return();
                        return Ok(DeliveryOutcome::Sent);
                    }
                    return Ok(DeliveryOutcome::Inserted);
                }
                AxInsert::Ambiguous => return Err(ErrorKind::DeliveryAmbiguous),
                AxInsert::NoEffect => log::info!("AX insert had no effect; using paste"),
            }
        }
    }

    // Paste path.
    paste::wait_modifiers_released(Duration::from_millis(800));
    let owned = text.clone();
    let ours = run_sync(&req.run_main, move || {
        // A previous paste still waiting to restore: restore it first so the
        // user's real clipboard is the one we snapshot.
        if let Some((snap, ours)) = PENDING.lock().take() {
            paste::restore(snap, ours);
        }
        let snap = paste::snapshot();
        let ours = paste::write_text(&owned, true)?;
        *PENDING.lock() = Some((snap, ours));
        Some(ours)
    })
    .flatten()
    .ok_or(ErrorKind::DeliveryFailed)?;
    if !paste::post_paste() {
        return Err(ErrorKind::DeliveryFailed);
    }
    let mut outcome = DeliveryOutcome::Pasted;
    if p.send {
        std::thread::sleep(Duration::from_millis(180));
        paste::post_return();
        outcome = DeliveryOutcome::Sent;
    }
    let run_main = req.run_main.clone();
    std::thread::spawn(move || {
        std::thread::sleep(RESTORE_AFTER);
        run_main(Box::new(move || {
            let mut pending = PENDING.lock();
            if pending.as_ref().is_some_and(|(_, c)| *c == ours) {
                if let Some((snap, c)) = pending.take() {
                    let restored = paste::restore(snap, c);
                    log::debug!("clipboard restored: {restored}");
                }
            }
        }));
    });
    Ok(outcome)
}

/// Explicit "Copy" from the error panel: a normal clipboard write.
pub fn copy(text: &str, run_main: &MainRunner) -> bool {
    let owned = text.to_string();
    run_sync(run_main, move || {
        // Never restore over an explicit copy.
        PENDING.lock().take();
        paste::write_text(&owned, false).is_some()
    })
    .unwrap_or(false)
}
