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

### 2026-12-17 — Windows adapter (first pass, untested on hardware)
- `src/platform/windows/`: foreground window/pid/exe (exe name lowercased = "bundle id"), focused HWND + caret via `GetGUIThreadInfo`, password detection (Edit `ES_PASSWORD` + UIA `IsPassword`, 300 ms timeouts), clipboard snapshot/transient write/restore by sequence number (excluded from clipboard history/cloud), Ctrl+V/Return via `SendInput` (layout-aware), elevated-target refusal (UIPI), non-activating topmost tool window shown with `SWP_NOACTIVATE`, per-monitor DPI placement, mic privacy registry check, sleep/lock watcher window, launch at login (HKCU Run), transparency setting, locale.
- Windows terminals added to `TERMINAL_BUNDLES` (never auto-Return there).
- CI (`.github/workflows/ci.yml`): frontend checks, macOS tests, Windows clippy + tests + unsigned NSIS installer as artifact.
- Not done yet: direct UIA insertion (always paste), reading text before caret, frontend copy/shortcut glyphs still Mac-specific (⌥, "Mac"), Vulkan/CUDA whisper (CPU only), WebView2 focus behaviour on click unverified, mixed-DPI move may resize twice.

### 2026-12-17 — stable local signing
- Added `scripts/build-local.sh`: signs with `$APPLE_SIGNING_IDENTITY`, else the first "Developer ID Application", else "Apple Development" identity in the keychain, else ad-hoc (warns). Identity is never written to the repo; `tauri.conf.json` keeps `"-"` as the fallback.
- Verified: built with the user's Apple Development cert, `codesign --verify --deep --strict` OK, hardened runtime, `audio-input` entitlement present, DMG produced.
- Effect: Accessibility/Microphone grants survive rebuilds (one last `tccutil reset` needed when switching from ad-hoc).
- Distribution still blocked: needs paid Apple Developer Program → Developer ID Application cert + notarization (`APPLE_ID`/`APPLE_PASSWORD`/`APPLE_TEAM_ID` or API key). An Apple Development-signed app will be rejected by Gatekeeper on other Macs.

### 2026-12-17 — first real-hardware test (user)
- PASS: end-to-end dictation on the user's Mac: model "small" auto-selected, Spanish recognised, text inserted directly into the focused field after Accessibility was re-granted.
- Found & fixed: models copied into the folder (not downloaded by the app) were listed as installed but never activated → `Shared::model_path` now auto-selects the best intact installed model (`models::pick_default`, tested).
- Known issue: ad-hoc signing changes the code identity on every build, so macOS TCC keeps a stale Accessibility grant after updating (toggle shows ON, `AXIsProcessTrusted` false). Workaround: `tccutil reset Accessibility dev.hush.dictation.dev`, re-grant, relaunch. Fix proposed: stable local signing identity (awaiting user OK).
- Still pending: full manual matrix (Terminal/iTerm/Codex/Claude Code/browser/editor, clipboard restore, Esc/Return leakage, monitors, sleep), docs, CI, native blur.

### 2026-12-17 — session 1 (end)
- Frontend (Svelte 5): widget, onboarding + preferences, dev gallery (dev-only). `pnpm check` 0/0, `pnpm lint` clean, `pnpm test` 28/28, `pnpm build` OK, Playwright WebKit 5/5 screenshots (docs/screenshots/).
- Fixed: whisper-rs 0.16 `set_abort_callback_safe` reads its closure with the wrong type → every encode aborted (-6). Now raw callback + AtomicBool pointer.
- Fixed: duplicated text in finals. The final pass is now authoritative over the window; only trimmed audio is frozen; decoder prompt uses frozen text only.
- Bench (docs/benchmarks.md): small/Metal first partial p50 ≈270 ms, final ≈280–325 ms after stop; silence → "" always. Recommended default: small.
- `cargo test --lib`: 76 passed. Packaged: `pnpm tauri build` (.app, ad-hoc signed) + `scripts/make-dmg.sh` (Tauri's DMG step needs Finder AppleScript, timed out headless).
- Smoke: packaged app launches, idle RSS ≈106 MB without model, CPU 0.1%.

**Blocked / pending (needs a human at the Mac):**
- Grant Microphone + Accessibility to Hush.app, then run the manual matrix (spec §7): ⌥Space in Terminal/iTerm/Codex/Claude Code, TextEdit, browser; verify the panel does not steal focus, inserts once, clipboard is restored, Esc/Return are not leaked.
- Verify transparent margins pass clicks through; native blur (NSVisualEffectView) not added yet (CSS .86 bg only).
- Not measured: panel-visible latency, waveform reaction on a real mic, cold start, memory with model, 5-min dictation, two monitors, sleep/lock.
- Docs still to write: README (EN), guía (ES), architecture, privacy, contributing, licences, changelog, release checklist, CI workflow.
- Signing/notarization requires an Apple Developer ID (not available): builds are ad-hoc signed only.

**Next action:** install Hush.app to /Applications, run onboarding, download "small", run the manual matrix and record results here; then docs + CI.

### 2026-12-17 — session 1
- Toolchain: macOS 27.2.1, M4 Pro 24 GB, Rust 1.100.1, Node 24, pnpm 11, Xcode 27.2. Installed cmake 4.5.1 (Homebrew) for whisper.cpp.
- Pinned: tauri 2.13.1, tauri-nspanel 2.1.1, global-shortcut 2.4.1, dialog 2.9, cpal 0.18.2, whisper-rs 0.16.0 (metal), rtrb 0.3. Frontend: Svelte 5.61, Vite 8.4, TS 6.0.3 (typescript-eslint caps <6.1).
- Rust backend implemented: core (session FSM, stabilizer, delivery policy, placement, text), audio (CPAL + lock-free ring + own windowed-sinc resampler + envelope/VAD), asr (whisper engine, streaming worker, pinned+SHA-256 model manifest), macOS adapters (NSPanel non-activating, AX capture/insert/verify, clipboard paste+restore, permissions, sleep/lock, SMAppService), controller actor, IPC contract, tray.
- `cargo test --lib`: 75 passed.
- Decision: own resampler instead of rubato (dependency-free, chunk-invariant, tested).
- Decision: terminals never get Return (cannot distinguish agent vs shell) — documented limitation.
- Next: Svelte views (widget/settings/dev gallery), whisper benchmark with synthetic `say` audio, end-to-end run.
