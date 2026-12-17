//! Recogniser abstraction and the whisper.cpp implementation.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub text: String,
    /// Milliseconds from the start of the decoded window.
    pub t0_ms: i64,
    pub t1_ms: i64,
    pub no_speech: f32,
}

#[derive(Debug, Clone)]
pub struct DecodeOptions {
    /// ISO code (`es`, `en`) or `None` for automatic detection.
    pub language: Option<String>,
    pub prompt: String,
    /// Final pass: allow temperature fallback and beam search.
    pub thorough: bool,
}

#[derive(Debug, Clone)]
pub struct Decoded {
    pub segments: Vec<Segment>,
    /// Language detected or used.
    pub language: Option<String>,
}

pub trait Recognizer: Send {
    fn decode(&mut self, audio: &[f32], opts: &DecodeOptions, abort: Arc<AtomicBool>) -> Result<Decoded, String>;
    fn backend(&self) -> &'static str;
}

pub struct Whisper {
    // `state` borrows from the context internally; keep both alive together.
    state: whisper_rs::WhisperState,
    _ctx: whisper_rs::WhisperContext,
    threads: i32,
    gpu: bool,
}

static LOG_HOOK: std::sync::Once = std::sync::Once::new();

impl Whisper {
    pub fn load(path: &Path, use_gpu: bool) -> Result<Self, String> {
        LOG_HOOK.call_once(|| {
            // Route whisper.cpp/ggml output through `log` instead of stderr.
            whisper_rs::install_logging_hooks();
        });
        let mut params = whisper_rs::WhisperContextParameters::default();
        params.use_gpu(use_gpu);
        params.flash_attn(use_gpu);
        let path_str = path.to_str().ok_or("invalid model path")?;
        let ctx = whisper_rs::WhisperContext::new_with_params(path_str, params).map_err(|e| format!("load: {e:?}"))?;
        if !ctx.is_multilingual() {
            return Err("english-only model rejected: Hush needs a multilingual model".into());
        }
        let state = ctx.create_state().map_err(|e| format!("state: {e:?}"))?;
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
        Ok(Self { state, _ctx: ctx, threads: cores.clamp(2, 8) as i32, gpu: use_gpu })
    }
}

impl Recognizer for Whisper {
    fn backend(&self) -> &'static str {
        if self.gpu {
            "metal"
        } else {
            "cpu"
        }
    }

    fn decode(&mut self, audio: &[f32], opts: &DecodeOptions, abort: Arc<AtomicBool>) -> Result<Decoded, String> {
        use whisper_rs::{FullParams, SamplingStrategy};
        let strategy = if opts.thorough {
            SamplingStrategy::BeamSearch { beam_size: 4, patience: -1.0 }
        } else {
            SamplingStrategy::Greedy { best_of: 1 }
        };
        let mut p = FullParams::new(strategy);
        p.set_n_threads(self.threads);
        p.set_translate(false);
        p.set_no_context(true);
        p.set_print_special(false);
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_timestamps(false);
        p.set_suppress_blank(true);
        p.set_suppress_nst(true);
        p.set_no_speech_thold(0.6);
        p.set_temperature(0.0);
        p.set_temperature_inc(if opts.thorough { 0.2 } else { 0.0 });
        match opts.language.as_deref() {
            Some(l) => p.set_language(Some(l)),
            None => p.set_language(Some("auto")),
        }
        if !opts.prompt.is_empty() {
            p.set_initial_prompt(&opts.prompt);
        }
        // whisper-rs 0.16's `set_abort_callback_safe` reads its boxed closure
        // with the wrong type and aborts every encode; use the raw hook with
        // a pointer to the flag, which outlives this call.
        unsafe extern "C" fn should_abort(user_data: *mut std::ffi::c_void) -> bool {
            // SAFETY: points to the AtomicBool kept alive by `abort` below.
            unsafe { (*(user_data as *const AtomicBool)).load(Ordering::Relaxed) }
        }
        unsafe {
            p.set_abort_callback(Some(should_abort));
            p.set_abort_callback_user_data(Arc::as_ptr(&abort) as *mut std::ffi::c_void);
        }

        // whisper.cpp needs at least one second of audio.
        let mut padded;
        let data = if audio.len() < 16_000 + 1_600 {
            padded = audio.to_vec();
            padded.resize(16_000 + 1_600, 0.0);
            &padded[..]
        } else {
            audio
        };
        self.state.full(p, data).map_err(|e| format!("decode: {e:?}"))?;
        let mut segments = Vec::new();
        for seg in self.state.as_iter() {
            let text = seg.to_str_lossy().map(|s| s.to_string()).unwrap_or_default();
            segments.push(Segment {
                text,
                t0_ms: seg.start_timestamp() * 10,
                t1_ms: seg.end_timestamp() * 10,
                no_speech: seg.no_speech_probability(),
            });
        }
        drop(abort);
        let language = whisper_rs::get_lang_str(self.state.full_lang_id_from_state()).map(str::to_string);
        Ok(Decoded { segments, language })
    }
}
