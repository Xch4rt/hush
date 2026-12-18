# Hush

Local voice dictation for your desktop. Press a shortcut, speak, and the text lands in whatever field your cursor is in — any app, including terminals running Codex or Claude Code. Speech recognition runs on your machine with [whisper.cpp](https://github.com/ggml-org/whisper.cpp): no accounts, no cloud, no telemetry.

**Full user guide:** [docs/guide.md](docs/guide.md)

| Platform | Status |
|---|---|
| macOS 13+ on Apple Silicon | Working; tested on real hardware |
| Windows 10/11 x64 | **Preview**: builds and packages in CI, not yet fully tested on hardware |

## Install

### macOS

1. Open `Hush_<version>_aarch64.dmg` and drag **Hush** to **Applications**.
2. Open Hush. Builds are **not notarized** yet: if macOS says it can't verify the developer, go to **System Settings → Privacy & Security**, find the Hush notice and choose **Open Anyway** (first launch only).
3. Follow the setup assistant. Hush then lives in the menu bar.

If Accessibility shows as enabled but Hush can't type after an update, reset the grant and allow it again:

```sh
tccutil reset Accessibility dev.hush.dictation.dev
```

### Windows (preview)

1. Download `Hush_<version>_x64-setup.exe` from the [latest release](https://github.com/Xch4rt/hush/releases). (Every push to `main` also builds an installer, available as the **hush-windows-x64-installer** artifact of the CI run.)
2. Run it. The installer is **not signed** yet, so SmartScreen may say "Windows protected your PC": choose **More info → Run anyway**. It installs per user; no admin rights needed.
3. Open **Hush** from the Start menu. It lives in the notification area.

Hush cannot type into windows running **as administrator** (Windows blocks synthetic input there). It detects this, doesn't insert, and offers **Copy** instead.

## First run

The setup assistant walks through:

1. **Microphone** — pick the input and test the level.
2. **Accessibility** (macOS only) — required to type into other apps.
3. **Speech model** — downloaded once, then everything works offline:

   | Model | Size | Notes |
   |---|---|---|
   | `small` | ~490 MB | **Recommended** |
   | `small-q5_1` | ~190 MB | Smaller, slightly less accurate |
   | `large-v3-turbo-q5_0` | ~575 MB | Most accurate, slower |
   | `base` | ~150 MB | Low-end machines |

4. **Rehearsal** — try a dictation in a test field.

## Usage

| Action | Default shortcut |
|---|---|
| Start dictation | Alt+Space (⌥ Space) |
| Finish and insert | Alt+Enter |
| Finish and send (presses Enter; authorised apps only) | Alt+Shift+Enter |
| Pause / resume | Alt+P |
| Cancel | Esc |

The panel never takes focus from your app. Only the start shortcut is registered while idle.

How text is delivered:

- **macOS:** direct insertion through Accessibility, verified; falls back to a paste that restores your clipboard.
- **Windows:** clipboard + Ctrl+V, then your clipboard is restored. The temporary text is excluded from clipboard history and cloud sync.
- If the focused window changed while you spoke, Hush won't type into the wrong place — it asks what to do.
- Never inserts into password fields.
- Never auto-presses Enter in terminals (it can't tell an agent prompt from a shell).

Settings (from the menu bar / tray icon): interface and dictation language, launch at login, audio input, models, shortcuts, panel position, glossary of terms that must always be spelled the same, apps allowed to receive "send", privacy.

Hush stores no audio, no history and no dictated text. Settings and models live in `~/Library/Application Support/dev.hush.dictation.dev/` (macOS) or `%APPDATA%\dev.hush.dictation.dev\` (Windows).

## Build from source

Common: Rust stable, Node 24, pnpm 11, CMake.

```sh
git clone https://github.com/Xch4rt/hush.git && cd hush
pnpm install
pnpm tauri dev
```

- **macOS** (Xcode or Command Line Tools): `scripts/build-local.sh` builds `Hush.app` and a `.dmg`, signed with `$APPLE_SIGNING_IDENTITY` or the first Developer ID / Apple Development identity in your keychain (ad-hoc otherwise).
- **Windows** (Visual Studio Build Tools with C++, LLVM): `pnpm tauri build --bundles nsis`.

Tests: `pnpm check && pnpm lint && pnpm test`, and `cargo test --lib` in `src-tauri/`.

## Licence

MIT.
