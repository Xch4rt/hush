//! Dictation session state machine.
//!
//! Pure and deterministic: it receives [`Input`]s together with a monotonic
//! timestamp and returns the [`Effect`]s the controller must execute. It never
//! touches audio, windows or the clipboard itself, which keeps every
//! transition and race testable without hardware.

use serde::Serialize;
use std::time::Duration;

pub type SessionId = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Idle,
    Preparing,
    Recording,
    Paused,
    Finalizing,
    Delivering,
    Success,
    Error,
    Cancelled,
}

/// How the text reached its destination. Only `Inserted` claims verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DeliveryOutcome {
    /// Inserted and read back from the field.
    Inserted,
    /// Pasted with a simulated ⌘V; the target gives no confirmation.
    Pasted,
    /// Pasted and Return was sent (authorised destinations only).
    Sent,
    /// Placed on the clipboard at the user's request.
    Copied,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    ModelMissing,
    ModelFailed,
    MicPermission,
    MicUnavailable,
    MicLost,
    Overflow,
    AccessibilityMissing,
    TargetChanged,
    TargetUnknown,
    SecureField,
    DeliveryFailed,
    DeliveryAmbiguous,
    Interrupted,
    NoSpeech,
    ShortcutConflict,
}

impl ErrorKind {
    /// Whether the session holds text the user may still want.
    pub fn keeps_result(self) -> bool {
        !matches!(
            self,
            ErrorKind::ModelMissing
                | ErrorKind::ModelFailed
                | ErrorKind::MicPermission
                | ErrorKind::MicUnavailable
                | ErrorKind::NoSpeech
                | ErrorKind::ShortcutConflict
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Start,
    AudioReady(SessionId),
    TogglePause,
    Finish { send: bool },
    Cancel,
    /// Final transcript computed by the ASR worker.
    Transcript(SessionId, String),
    Delivered(SessionId, Result<DeliveryOutcome, ErrorKind>),
    Failure(SessionId, ErrorKind),
    /// Sleep, screen lock or session switch.
    Interrupt,
    /// From the error panel: copy the held result.
    Copy,
    /// From the error panel: insert the held result into the destination the
    /// user has just confirmed.
    Retry,
    /// Leave a terminal state (after its exit animation) or discard an error.
    Dismiss,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Remember the focused app/window/field for later verification.
    CaptureTarget(SessionId),
    ShowPanel,
    /// Hide after the phase's exit animation.
    HidePanel,
    RegisterSessionKeys,
    UnregisterSessionKeys,
    StartAudio(SessionId),
    StopAudio,
    StartAsr(SessionId),
    FinalizeAsr(SessionId),
    CancelAsr(SessionId),
    Deliver { id: SessionId, text: String, send: bool, confirmed: bool },
    CopyToClipboard(String),
    /// Drop the held result from memory.
    ForgetResult,
}

#[derive(Debug, Default)]
struct Timer {
    accumulated: Duration,
    running_since: Option<Duration>,
}

impl Timer {
    fn start(&mut self, now: Duration) {
        if self.running_since.is_none() {
            self.running_since = Some(now);
        }
    }
    fn stop(&mut self, now: Duration) {
        if let Some(since) = self.running_since.take() {
            self.accumulated += now.saturating_sub(since);
        }
    }
    fn elapsed(&self, now: Duration) -> Duration {
        self.accumulated + self.running_since.map_or(Duration::ZERO, |s| now.saturating_sub(s))
    }
}

#[derive(Debug)]
pub struct Session {
    phase: Phase,
    id: SessionId,
    timer: Timer,
    send_requested: bool,
    /// When set, the final transcript must not be delivered automatically.
    hold_reason: Option<ErrorKind>,
    result: Option<String>,
    error: Option<ErrorKind>,
    outcome: Option<DeliveryOutcome>,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        Self {
            phase: Phase::Idle,
            id: 0,
            timer: Timer::default(),
            send_requested: false,
            hold_reason: None,
            result: None,
            error: None,
            outcome: None,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn id(&self) -> SessionId {
        self.id
    }
    pub fn elapsed(&self, now: Duration) -> Duration {
        self.timer.elapsed(now)
    }
    pub fn error(&self) -> Option<ErrorKind> {
        self.error
    }
    pub fn outcome(&self) -> Option<DeliveryOutcome> {
        self.outcome
    }
    pub fn result(&self) -> Option<&str> {
        self.result.as_deref()
    }
    pub fn send_requested(&self) -> bool {
        self.send_requested
    }
    pub fn is_active(&self) -> bool {
        matches!(
            self.phase,
            Phase::Preparing | Phase::Recording | Phase::Paused | Phase::Finalizing | Phase::Delivering
        )
    }

    fn accepts(&self, id: SessionId) -> bool {
        id == self.id
    }

    fn fail(&mut self, now: Duration, kind: ErrorKind, fx: &mut Vec<Effect>) {
        self.timer.stop(now);
        self.phase = Phase::Error;
        self.error = Some(kind);
        if !kind.keeps_result() {
            self.result = None;
            fx.push(Effect::ForgetResult);
        }
    }

    /// Apply an input. Inputs that make no sense in the current phase, and
    /// events from an earlier session, are ignored (empty effect list).
    pub fn handle(&mut self, now: Duration, input: Input) -> Vec<Effect> {
        use Phase::*;
        let mut fx = Vec::new();
        match (self.phase, input) {
            // ---- start -------------------------------------------------
            (Idle | Success | Cancelled | Error, Input::Start) => {
                if self.phase == Error {
                    fx.push(Effect::ForgetResult);
                }
                self.id += 1;
                self.phase = Preparing;
                self.timer = Timer::default();
                self.send_requested = false;
                self.hold_reason = None;
                self.result = None;
                self.error = None;
                self.outcome = None;
                let id = self.id;
                fx.extend([
                    Effect::CaptureTarget(id),
                    Effect::ShowPanel,
                    Effect::RegisterSessionKeys,
                    Effect::StartAsr(id),
                    Effect::StartAudio(id),
                ]);
            }
            // Repeated start while a session runs: ignore.
            (_, Input::Start) => {}

            (Preparing, Input::AudioReady(id)) if self.accepts(id) => {
                self.phase = Recording;
                self.timer.start(now);
            }

            // ---- pause -------------------------------------------------
            (Recording, Input::TogglePause) => {
                self.timer.stop(now);
                self.phase = Paused;
                fx.push(Effect::StopAudio);
            }
            (Paused, Input::TogglePause) => {
                // Capture restarts; the clock resumes once audio is live.
                self.phase = Preparing;
                fx.push(Effect::StartAudio(self.id));
            }

            // ---- finish ------------------------------------------------
            (Preparing | Recording | Paused, Input::Finish { send }) => {
                self.timer.stop(now);
                self.send_requested = send;
                self.phase = Finalizing;
                fx.extend([Effect::StopAudio, Effect::FinalizeAsr(self.id)]);
            }

            (Finalizing, Input::Transcript(id, text)) if self.accepts(id) => {
                let text = text.trim().to_string();
                if text.is_empty() {
                    self.fail(now, ErrorKind::NoSpeech, &mut fx);
                    fx.push(Effect::UnregisterSessionKeys);
                    // Esc still dismisses.
                    fx.push(Effect::RegisterSessionKeys);
                } else if let Some(reason) = self.hold_reason {
                    self.result = Some(text);
                    self.fail(now, reason, &mut fx);
                } else {
                    self.result = Some(text.clone());
                    self.phase = Delivering;
                    fx.push(Effect::Deliver { id, text, send: self.send_requested, confirmed: false });
                }
            }

            (Delivering, Input::Delivered(id, outcome)) if self.accepts(id) => match outcome {
                Ok(o) => {
                    self.phase = Success;
                    self.outcome = Some(o);
                    self.result = None;
                    fx.extend([Effect::UnregisterSessionKeys, Effect::ForgetResult, Effect::HidePanel]);
                }
                Err(kind) => self.fail(now, kind, &mut fx),
            },

            // ---- failures ----------------------------------------------
            (Preparing | Recording | Paused, Input::Failure(id, kind)) if self.accepts(id) => {
                let has_audio = self.phase != Preparing || self.timer.elapsed(now) > Duration::ZERO;
                let audio_fault =
                    matches!(kind, ErrorKind::MicLost | ErrorKind::Overflow | ErrorKind::MicUnavailable);
                if audio_fault && has_audio {
                    // Keep what was captured: transcribe it, then hold it.
                    self.timer.stop(now);
                    self.hold_reason = Some(kind);
                    self.phase = Finalizing;
                    fx.extend([Effect::StopAudio, Effect::FinalizeAsr(id)]);
                } else {
                    fx.extend([Effect::StopAudio, Effect::CancelAsr(id)]);
                    self.fail(now, kind, &mut fx);
                }
            }
            (Finalizing, Input::Failure(id, kind)) if self.accepts(id) => {
                fx.push(Effect::CancelAsr(id));
                self.fail(now, kind, &mut fx);
            }

            // ---- interruption (sleep / lock) ---------------------------
            (Preparing, Input::Interrupt) => {
                self.phase = Cancelled;
                fx.extend([
                    Effect::StopAudio,
                    Effect::CancelAsr(self.id),
                    Effect::UnregisterSessionKeys,
                    Effect::HidePanel,
                ]);
            }
            (Recording, Input::Interrupt) => {
                self.timer.stop(now);
                self.phase = Paused;
                fx.push(Effect::StopAudio);
            }
            (Finalizing, Input::Interrupt) => {
                self.hold_reason = Some(ErrorKind::Interrupted);
            }

            // ---- cancel ------------------------------------------------
            (Preparing | Recording | Paused | Finalizing, Input::Cancel) => {
                self.timer.stop(now);
                self.phase = Cancelled;
                self.result = None;
                fx.extend([
                    Effect::StopAudio,
                    Effect::CancelAsr(self.id),
                    Effect::UnregisterSessionKeys,
                    Effect::ForgetResult,
                    Effect::HidePanel,
                ]);
            }
            // Delivery is atomic from the user's point of view.
            (Delivering, Input::Cancel) => {}

            // ---- error panel actions -----------------------------------
            (Error, Input::Copy) => {
                if let Some(text) = self.result.take() {
                    self.phase = Success;
                    self.outcome = Some(DeliveryOutcome::Copied);
                    self.error = None;
                    fx.extend([
                        Effect::CopyToClipboard(text),
                        Effect::UnregisterSessionKeys,
                        Effect::ForgetResult,
                        Effect::HidePanel,
                    ]);
                }
            }
            (Error, Input::Retry) => {
                if let Some(text) = self.result.clone() {
                    self.phase = Delivering;
                    self.error = None;
                    // Never send on retry: the user re-confirmed a destination,
                    // not an agent chat.
                    fx.push(Effect::Deliver { id: self.id, text, send: false, confirmed: true });
                }
            }
            (Error, Input::Dismiss | Input::Cancel) => {
                self.phase = Cancelled;
                self.result = None;
                fx.extend([Effect::UnregisterSessionKeys, Effect::ForgetResult, Effect::HidePanel]);
            }

            (Success | Cancelled, Input::Dismiss) => {
                self.phase = Idle;
            }

            _ => {}
        }
        fx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    fn started() -> Session {
        let mut s = Session::new();
        s.handle(ms(0), Input::Start);
        s.handle(ms(50), Input::AudioReady(1));
        s
    }

    #[test]
    fn start_captures_target_before_audio() {
        let mut s = Session::new();
        let fx = s.handle(ms(0), Input::Start);
        assert_eq!(s.phase(), Phase::Preparing);
        assert_eq!(fx[0], Effect::CaptureTarget(1));
        assert!(fx.contains(&Effect::StartAudio(1)));
    }

    #[test]
    fn repeated_start_is_ignored() {
        let mut s = started();
        assert!(s.handle(ms(100), Input::Start).is_empty());
        assert_eq!(s.id(), 1);
        assert_eq!(s.phase(), Phase::Recording);
    }

    #[test]
    fn timer_freezes_while_paused() {
        let mut s = started();
        s.handle(ms(1050), Input::TogglePause);
        assert_eq!(s.elapsed(ms(5000)), ms(1000));
        s.handle(ms(6000), Input::TogglePause);
        assert_eq!(s.phase(), Phase::Preparing);
        s.handle(ms(6100), Input::AudioReady(1));
        assert_eq!(s.elapsed(ms(7100)), ms(2000));
    }

    #[test]
    fn full_happy_path() {
        let mut s = started();
        let fx = s.handle(ms(3000), Input::Finish { send: false });
        assert_eq!(fx, vec![Effect::StopAudio, Effect::FinalizeAsr(1)]);
        let fx = s.handle(ms(3200), Input::Transcript(1, " hola ".into()));
        assert_eq!(
            fx,
            vec![Effect::Deliver { id: 1, text: "hola".into(), send: false, confirmed: false }]
        );
        let fx = s.handle(ms(3300), Input::Delivered(1, Ok(DeliveryOutcome::Pasted)));
        assert!(fx.contains(&Effect::HidePanel));
        assert_eq!(s.phase(), Phase::Success);
        s.handle(ms(4000), Input::Dismiss);
        assert_eq!(s.phase(), Phase::Idle);
    }

    #[test]
    fn empty_transcript_never_delivers() {
        let mut s = started();
        s.handle(ms(1000), Input::Finish { send: true });
        let fx = s.handle(ms(1100), Input::Transcript(1, "   ".into()));
        assert!(!fx.iter().any(|e| matches!(e, Effect::Deliver { .. })));
        assert_eq!(s.error(), Some(ErrorKind::NoSpeech));
    }

    #[test]
    fn cancel_while_finalizing_discards_late_transcript() {
        let mut s = started();
        s.handle(ms(1000), Input::Finish { send: false });
        let fx = s.handle(ms(1010), Input::Cancel);
        assert!(fx.contains(&Effect::CancelAsr(1)));
        assert!(s.handle(ms(1500), Input::Transcript(1, "tarde".into())).is_empty());
        assert_eq!(s.phase(), Phase::Cancelled);
    }

    #[test]
    fn finish_after_cancel_is_ignored() {
        let mut s = started();
        s.handle(ms(1000), Input::Cancel);
        assert!(s.handle(ms(1001), Input::Finish { send: false }).is_empty());
    }

    #[test]
    fn late_events_from_previous_session_are_dropped() {
        let mut s = started();
        s.handle(ms(100), Input::Cancel);
        s.handle(ms(200), Input::Dismiss);
        s.handle(ms(300), Input::Start); // session 2
        assert!(s.handle(ms(310), Input::AudioReady(1)).is_empty());
        assert_eq!(s.phase(), Phase::Preparing);
        s.handle(ms(320), Input::AudioReady(2));
        s.handle(ms(400), Input::Finish { send: false });
        assert!(s.handle(ms(500), Input::Transcript(1, "viejo".into())).is_empty());
        assert_eq!(s.phase(), Phase::Finalizing);
    }

    #[test]
    fn delivery_cannot_be_cancelled_or_doubled() {
        let mut s = started();
        s.handle(ms(100), Input::Finish { send: false });
        s.handle(ms(200), Input::Transcript(1, "x".into()));
        assert!(s.handle(ms(201), Input::Cancel).is_empty());
        assert!(s.handle(ms(202), Input::Finish { send: false }).is_empty());
        assert!(s.handle(ms(203), Input::Transcript(1, "x".into())).is_empty());
        s.handle(ms(300), Input::Delivered(1, Ok(DeliveryOutcome::Inserted)));
        assert!(s.handle(ms(301), Input::Delivered(1, Ok(DeliveryOutcome::Inserted))).is_empty());
    }

    #[test]
    fn failed_delivery_keeps_result_for_copy() {
        let mut s = started();
        s.handle(ms(100), Input::Finish { send: false });
        s.handle(ms(200), Input::Transcript(1, "texto".into()));
        s.handle(ms(300), Input::Delivered(1, Err(ErrorKind::TargetChanged)));
        assert_eq!(s.phase(), Phase::Error);
        assert_eq!(s.result(), Some("texto"));
        let fx = s.handle(ms(400), Input::Copy);
        assert_eq!(fx[0], Effect::CopyToClipboard("texto".into()));
        assert_eq!(s.outcome(), Some(DeliveryOutcome::Copied));
        assert_eq!(s.result(), None);
    }

    #[test]
    fn retry_is_confirmed_and_never_sends() {
        let mut s = started();
        s.handle(ms(100), Input::Finish { send: true });
        s.handle(ms(200), Input::Transcript(1, "t".into()));
        s.handle(ms(300), Input::Delivered(1, Err(ErrorKind::TargetChanged)));
        let fx = s.handle(ms(400), Input::Retry);
        assert_eq!(fx, vec![Effect::Deliver { id: 1, text: "t".into(), send: false, confirmed: true }]);
    }

    #[test]
    fn mic_lost_keeps_captured_audio_and_holds_result() {
        let mut s = started();
        let fx = s.handle(ms(2000), Input::Failure(1, ErrorKind::MicLost));
        assert!(fx.contains(&Effect::FinalizeAsr(1)));
        let fx = s.handle(ms(2100), Input::Transcript(1, "parcial".into()));
        assert!(!fx.iter().any(|e| matches!(e, Effect::Deliver { .. })));
        assert_eq!(s.error(), Some(ErrorKind::MicLost));
        assert_eq!(s.result(), Some("parcial"));
    }

    #[test]
    fn permission_failure_while_preparing_is_terminal() {
        let mut s = Session::new();
        s.handle(ms(0), Input::Start);
        let fx = s.handle(ms(10), Input::Failure(1, ErrorKind::MicPermission));
        assert!(fx.contains(&Effect::CancelAsr(1)));
        assert_eq!(s.phase(), Phase::Error);
        assert_eq!(s.result(), None);
    }

    #[test]
    fn interrupt_pauses_and_does_not_resume() {
        let mut s = started();
        let fx = s.handle(ms(500), Input::Interrupt);
        assert_eq!(fx, vec![Effect::StopAudio]);
        assert_eq!(s.phase(), Phase::Paused);
    }

    #[test]
    fn interrupt_during_finalize_holds_delivery() {
        let mut s = started();
        s.handle(ms(500), Input::Finish { send: false });
        s.handle(ms(510), Input::Interrupt);
        let fx = s.handle(ms(600), Input::Transcript(1, "hola".into()));
        assert!(!fx.iter().any(|e| matches!(e, Effect::Deliver { .. })));
        assert_eq!(s.error(), Some(ErrorKind::Interrupted));
    }

    #[test]
    fn new_start_from_error_forgets_previous_result() {
        let mut s = started();
        s.handle(ms(100), Input::Finish { send: false });
        s.handle(ms(200), Input::Transcript(1, "x".into()));
        s.handle(ms(300), Input::Delivered(1, Err(ErrorKind::DeliveryFailed)));
        let fx = s.handle(ms(400), Input::Start);
        assert_eq!(fx[0], Effect::ForgetResult);
        assert_eq!(s.id(), 2);
        assert_eq!(s.result(), None);
    }

    #[test]
    fn hundred_cycles_leave_no_residue() {
        let mut s = Session::new();
        for i in 1..=100u64 {
            let t = ms(i * 1000);
            s.handle(t, Input::Start);
            s.handle(t, Input::AudioReady(i));
            s.handle(t, Input::Finish { send: false });
            s.handle(t, Input::Transcript(i, format!("frase {i}")));
            s.handle(t, Input::Delivered(i, Ok(DeliveryOutcome::Pasted)));
            s.handle(t, Input::Dismiss);
            assert_eq!(s.phase(), Phase::Idle);
            assert_eq!(s.result(), None);
        }
        assert_eq!(s.id(), 100);
    }
}
