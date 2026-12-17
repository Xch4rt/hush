# Hush — development status

This file is the hand-off log between sessions. Keep it short and factual.

## Plan (acceptance criteria)

| # | Milestone | Accepted when |
|---|-----------|---------------|
| 1 | Vertical slice | ⌥Space shows the non-activating panel without stealing focus; ⌥Return inserts a fixed phrase into the original field; dev gallery renders every state |
| 2 | Audio | Real mic levels drive the waveform (attack 35 ms / decay 160 ms); pause/cancel stop capture; nothing captured while idle |
| 3 | ASR | Local whisper (Metal) produces stable partials, final text, and delivery works offline |
| 4 | Product | Onboarding, preferences, a11y, recovery, automated tests, signed-or-unsigned .app/.dmg installed and smoke-tested |
| 5 | Open source | README (EN), guía (ES), architecture, privacy, contributing, licences, changelog, release checklist |

## Log

_(newest first)_

### 2026-12-17 — session 1
- Toolchain: macOS 27.2.1, M4 Pro 24 GB, Rust 1.100.1, Node 24, pnpm 11, Xcode 27.2. Installed cmake 4.5.1 (Homebrew) for whisper.cpp.
- Pinned: tauri 2.13.1, tauri-nspanel 2.1.1, global-shortcut 2.4.1, dialog 2.9, cpal 0.18.2, whisper-rs 0.16.0 (metal), rtrb 0.3. Frontend: Svelte 5.61, Vite 8.4, TS 6.0.3 (typescript-eslint caps <6.1).
- Rust backend implemented: core (session FSM, stabilizer, delivery policy, placement, text), audio (CPAL + lock-free ring + own windowed-sinc resampler + envelope/VAD), asr (whisper engine, streaming worker, pinned+SHA-256 model manifest), macOS adapters (NSPanel non-activating, AX capture/insert/verify, clipboard paste+restore, permissions, sleep/lock, SMAppService), controller actor, IPC contract, tray.
- `cargo test --lib`: 75 passed.
- Decision: own resampler instead of rubato (dependency-free, chunk-invariant, tested).
- Decision: terminals never get Return (cannot distinguish agent vs shell) — documented limitation.
- Next: Svelte views (widget/settings/dev gallery), whisper benchmark with synthetic `say` audio, end-to-end run.
