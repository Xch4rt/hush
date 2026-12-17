//! Streaming benchmark: feeds a 16 kHz mono WAV to the ASR worker in real
//! time (100 ms chunks), like the microphone would, and reports latencies.
//!
//! cargo run --release --example bench -- <model.bin> <audio.wav> [runs] [cpu]

use hush_lib::asr::engine::{Recognizer, Whisper};
use hush_lib::asr::worker::{self, AsrSink, FinalStats, ModelState, SessionOptions};
use hush_lib::core::session::{ErrorKind, SessionId};
use hush_lib::core::text::{default_glossary, glossary_prompt};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

enum Ev {
    Partial(Instant),
    Final(String, FinalStats, Instant),
    Ready,
}
struct Sink(mpsc::Sender<Ev>);
impl AsrSink for Sink {
    fn partial(&self, _: SessionId, _: &str, _: &str) {
        let _ = self.0.send(Ev::Partial(Instant::now()));
    }
    fn final_text(&self, _: SessionId, t: String, s: FinalStats) {
        let _ = self.0.send(Ev::Final(t, s, Instant::now()));
    }
    fn failed(&self, id: SessionId, k: ErrorKind) {
        eprintln!("session {id} failed: {k:?}");
        std::process::exit(2);
    }
    fn model_state(&self, s: ModelState, _: Option<&'static str>) {
        if s == ModelState::Ready {
            let _ = self.0.send(Ev::Ready);
        }
    }
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() as f64 - 1.0) * p).round() as usize]
}

fn main() {
    env_logger::init();
    let args: Vec<String> = std::env::args().collect();
    let model = args.get(1).expect("model path").clone();
    let wav = args.get(2).expect("wav path");
    let runs: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(5);
    let gpu = args.get(4).map(|s| s != "cpu").unwrap_or(true);
    let mut r = hound::WavReader::open(wav).unwrap();
    assert_eq!(r.spec().sample_rate, 16_000);
    let audio: Vec<f32> = r.samples::<i16>().map(|s| s.unwrap() as f32 / 32768.0).collect();
    let (tx, rx) = mpsc::channel();
    let h = worker::spawn(Arc::new(Sink(tx)));
    let t = Instant::now();
    h.load(Box::new(move || Whisper::load(std::path::Path::new(&model), gpu).map(|w| Box::new(w) as Box<dyn Recognizer>)));
    while !matches!(rx.recv().unwrap(), Ev::Ready) {}
    println!("load_ms={}", t.elapsed().as_millis());
    let g = default_glossary();
    let (mut first, mut fin) = (Vec::new(), Vec::new());
    for run in 1..=runs {
        let id = run as u64;
        h.start(id, SessionOptions { language: Some("es".into()), glossary_prompt: glossary_prompt(&g), glossary: g.clone() });
        let start = Instant::now();
        let mut first_partial = None;
        for chunk in audio.chunks(1600) {
            h.audio(id, chunk.to_vec());
            std::thread::sleep(Duration::from_millis(100));
            while let Ok(ev) = rx.try_recv() {
                if let Ev::Partial(at) = ev {
                    first_partial.get_or_insert(at - start);
                }
            }
        }
        let stop = Instant::now();
        h.finalize(id);
        loop {
            match rx.recv().unwrap() {
                Ev::Partial(at) => {
                    first_partial.get_or_insert(at - start);
                }
                Ev::Final(text, stats, at) => {
                    let f = (at - stop).as_secs_f64() * 1000.0;
                    let p = first_partial.map(|d| d.as_secs_f64() * 1000.0).unwrap_or(f64::NAN);
                    println!("run={run} first_partial_ms={p:.0} final_after_stop_ms={f:.0} passes={} text={text:?}", stats.partial_passes);
                    first.push(p);
                    fin.push(f);
                    break;
                }
                Ev::Ready => {}
            }
        }
    }
    // Silence must never produce text.
    h.start(999, SessionOptions { language: Some("es".into()), glossary_prompt: String::new(), glossary: vec![] });
    h.audio(999, vec![0.0; 16_000 * 4]);
    h.finalize(999);
    loop {
        if let Ev::Final(text, ..) = rx.recv().unwrap() {
            println!("silence_text={text:?}");
            break;
        }
    }
    let audio_s = audio.len() as f64 / 16_000.0;
    println!(
        "summary backend={} audio_s={audio_s:.1} runs={runs} first_partial_p50={:.0} p95={:.0} final_p50={:.0} p95={:.0}",
        if gpu { "metal" } else { "cpu" },
        pct(&mut first.clone(), 0.5),
        pct(&mut first, 0.95),
        pct(&mut fin.clone(), 0.5),
        pct(&mut fin, 0.95)
    );
}
