//! Executes a delivery plan on Windows. Same policy as macOS; the only
//! method is the restored clipboard + Ctrl+V (direct UIA insertion is a
//! later step).

use super::access::{self, Target};
use super::clipboard;
use crate::core::delivery::{plan, PolicyInput, Sanitize};
use crate::core::session::{DeliveryOutcome, ErrorKind};
use crate::core::text::{adapt_to_context, sanitize_for_terminal, sanitize_general, GlossaryEntry};
use std::sync::Arc;
use std::time::Duration;

pub type MainRunner = Arc<dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync>;

/// A clipboard snapshot waiting to be restored, with the sequence number of
/// the transient text that replaced it.
static PENDING: parking_lot::Mutex<Option<(clipboard::Snapshot, u32)>> = parking_lot::Mutex::new(None);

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
    /// Runs a closure on the main thread (clipboard ownership).
    pub run_main: MainRunner,
}

/// How long the destination gets to read the clipboard before restoring.
/// Windows Terminal and Chromium read asynchronously, so be generous.
const RESTORE_AFTER: Duration = Duration::from_millis(800);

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
    if access::target_elevated(current.info.pid as u32) {
        // UIPI silently drops our keystrokes into an elevated window.
        log::warn!("destination runs as administrator; synthetic input would be dropped");
        return Err(ErrorKind::DeliveryFailed);
    }
    let mut text = match p.sanitize {
        Sanitize::Terminal => sanitize_for_terminal(req.text),
        Sanitize::General => sanitize_general(req.text),
    };
    if p.sanitize == Sanitize::General {
        text = adapt_to_context(&text, current.info.text_before.as_deref(), req.glossary);
    } else if !text.is_empty() {
        text = text.trim_start().to_string();
    }
    if text.trim().is_empty() {
        return Err(ErrorKind::NoSpeech);
    }

    clipboard::wait_modifiers_released(Duration::from_millis(800));
    let owned = text.clone();
    let ours = run_sync(&req.run_main, move || {
        // A previous paste still waiting to restore: restore it first so the
        // user's real clipboard is the one we snapshot.
        if let Some((snap, ours)) = PENDING.lock().take() {
            clipboard::restore(snap, ours);
        }
        let snap = clipboard::snapshot();
        let ours = clipboard::write_text(&owned, true)?;
        *PENDING.lock() = Some((snap, ours));
        Some(ours)
    })
    .flatten()
    .ok_or(ErrorKind::DeliveryFailed)?;
    if !clipboard::post_paste() {
        return Err(ErrorKind::DeliveryFailed);
    }
    let mut outcome = DeliveryOutcome::Pasted;
    if p.send {
        std::thread::sleep(Duration::from_millis(180));
        clipboard::post_return();
        outcome = DeliveryOutcome::Sent;
    }
    let run_main = req.run_main.clone();
    std::thread::spawn(move || {
        std::thread::sleep(RESTORE_AFTER);
        run_main(Box::new(move || {
            let mut pending = PENDING.lock();
            if pending.as_ref().is_some_and(|(_, c)| *c == ours) {
                if let Some((snap, c)) = pending.take() {
                    let restored = clipboard::restore(snap, c);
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
        PENDING.lock().take();
        clipboard::write_text(&owned, false).is_some()
    })
    .unwrap_or(false)
}
