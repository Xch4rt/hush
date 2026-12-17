# Benchmarks

Methodology: `cargo run --release --example bench -- <model> <wav> 10` feeds the
WAV to the real streaming ASR worker in **real time** (100 ms chunks, like the
microphone), then finalizes. *First partial* = time from first audio to first
preview; *final* = time from finish to final text. Warm model. Fixtures are
synthetic speech (`say`, voice "Eddy (Spanish (Mexico))"), see
`src-tauri/tests/fixtures/README.md`.

Hardware: MacBook Pro M4 Pro, 24 GB, macOS 27.2.1. whisper-rs 0.16.0 (whisper.cpp,
Metal backend, flash attention). Date: 2026-12-17. n = 10 per row.

| Model | Fixture (length) | First partial p50 / p95 | Final after stop p50 / p95 | Load |
|---|---|---|---|---|
| base (148 MB) | es_middleware (4.8 s) | 220 / 229 ms | 158 / 225 ms | ~0.1 s |
| base | es_glossary (8.7 s) | 203 / 223 ms | 179 / 210 ms | |
| small (488 MB) | es_middleware (4.8 s) | 269 / 289 ms | 279 / 313 ms | ~0.3–0.4 s |
| small | es_glossary (8.7 s) | 274 / 295 ms | 325 / 666 ms | |

Targets (spec): first partial ≤ 1.5 s, delivery ≤ 1 s after finishing — met for both.
Silence (4 s of zeros) produced empty text in every run (no hallucinated prompt).

Accuracy notes (10 runs each):
- **small**: «No borres la tabla de usuarios en PostgreSQL… NestJS con JWT y una cola de SQS en Bookeame.» correct in 10/10, negation preserved, voseo kept («Revisá», «agregá»). "middleware" heard as «midleguare» (Spanish TTS pronunciation) → now in the default glossary.
- **base**: negation degraded («No borrez/borris»), «Bookeame» missed in 4/10, voseo lost («Revisa»). → **small is the recommended default**; base is offered for low-memory machines.

Not yet measured (pending, see status.md): panel-visible latency, waveform reaction
on real mic, cold start, idle CPU, memory with/without model, 5-minute dictation.
