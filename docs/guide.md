# Hush user guide

Hush is local voice dictation: press a shortcut, speak, and the text appears in the field your cursor is in, in any app. Speech recognition runs on your computer (whisper.cpp); there are no accounts, no cloud services and no telemetry.

| Platform | Status |
|---|---|
| macOS 13+ on Apple Silicon | Working; tested on real hardware |
| Windows 10/11 x64 | **Preview**: builds and packages in CI, not yet fully tested on hardware |

- [Installing on macOS](#installing-on-macos)
- [Installing on Windows](#installing-on-windows-preview)
- [First run](#first-run)
- [Dictating](#dictating)
- [Settings](#settings)
- [Troubleshooting](#troubleshooting)
- [Building from source](#building-from-source)

---

## Installing on macOS

1. Open the `.dmg` (`Hush_<version>_aarch64.dmg`) and drag **Hush** to **Applications**.
2. Open Hush from Applications.
   - Current builds are **not notarized** by Apple. If macOS says it can't verify the developer, go to **System Settings → Privacy & Security**, scroll to the Hush notice and choose **Open Anyway**. You only need to do this once.
3. Follow the setup assistant (see [First run](#first-run)).

Hush lives in the **menu bar** (top right). Once setup is done it doesn't appear in the Dock.

### Updating on macOS

Replace `Hush.app` in Applications with the new version. If the new build was signed with a different certificate than the old one, macOS may show Accessibility as enabled even though it no longer works. In that case run:

```sh
tccutil reset Accessibility dev.hush.dictation.dev
```

Then open Hush and grant the permission again.

## Installing on Windows (preview)

> The Windows version is new. It inserts text by pasting (clipboard + Ctrl+V) and has not been tested in every scenario yet. Please report what you find.

1. Download `Hush_<version>_x64-setup.exe` from the [latest release](https://github.com/Xch4rt/hush/releases).
   - Development builds: every push to `main` also builds an installer. Open **Actions → CI**, pick the latest successful run and download the **hush-windows-x64-installer** artifact (a `.zip`, requires being signed in to GitHub; kept for 90 days).
2. Run the installer. It is **not signed** yet, so Windows SmartScreen may show "Windows protected your PC": click **More info → Run anyway**.
3. The installer is per user (no administrator rights needed). When it finishes, open **Hush** from the Start menu.
4. Hush lives in the **notification area** next to the clock (it may be hidden behind the `^` arrow).

Requirements: Windows 10 (1809+) or 11, x64, with WebView2 (included in Windows 11; the installer downloads it if missing).

**Important on Windows:** Hush can't type into windows running **as administrator** (for example a terminal opened with "Run as administrator"). Windows blocks synthetic keystrokes there. Hush detects this, doesn't insert, and offers **Copy** so you can paste yourself.

## First run

The first launch opens a setup assistant:

1. **Welcome.** A privacy summary.
2. **Microphone.** Pick the input and use **Test level** to check that the meter moves.
   - macOS asks for microphone permission the first time.
   - Windows: if the microphone is blocked, turn on **Settings → Privacy & security → Microphone →** "Let desktop apps access your microphone".
3. **Accessibility** (macOS only). Hush needs this permission to type into the focused field. Click **Open Accessibility settings**, enable Hush, and come back with **I've allowed it**. On Windows this step shows as granted.
4. **Speech model.** Download a model once; after that Hush works offline:

   | Model | Size | When to use it |
   |---|---|---|
   | `small` | ~490 MB | **Recommended**: good balance, handles technical terms well |
   | `small-q5_1` | ~190 MB | Less disk and memory, slightly less accurate |
   | `large-v3-turbo-q5_0` | ~575 MB | Most accurate, slower (best with a GPU) |
   | `base` | ~150 MB | Low-end machines; limited accuracy |

   You can also use **Import file…** if you already have a `ggml-*.bin` model. If you copy models into the models folder by hand, Hush automatically picks the best one installed.
5. **Rehearsal.** Try a dictation in the test field.

## Dictating

1. Click the field you want to write in (editor, chat, browser, terminal…).
2. Press **Alt+Space** (on a Mac: ⌥ Space). The dictation panel appears without taking focus from your app.
3. Speak. The partial text shows in the panel as you go.
4. Finish:

| Action | Default shortcut | What it does |
|---|---|---|
| Start dictation | Alt+Space | Opens the panel and starts listening |
| Finish and insert | Alt+Enter | Inserts the text into the field |
| Finish and send | Alt+Shift+Enter | Inserts and presses Enter (authorised apps only) |
| Pause / resume | Alt+P | Stops the microphone without closing the panel |
| Cancel | Esc | Discards the dictation |

You can also use the panel buttons: **pause**, and the **square** (finish without sending).

While idle, only the start shortcut is registered; the others exist only during a dictation. On Windows the panel still shows Mac symbols for now (⌥ = Alt, ⇧ = Shift, Return = Enter).

### What happens when text is inserted

- **macOS:** Hush tries to write directly into the field and verifies the result. If that isn't possible, it pastes through the clipboard and then **restores your clipboard**.
- **Windows:** always pastes through the clipboard (Ctrl+V) and restores it. The temporary text is marked so it doesn't end up in clipboard history (Win+V) or cloud sync.
- If you switched windows while dictating, Hush **won't type into the wrong window**: it shows "The target window changed" with options to insert into the new one, copy, or dismiss.
- It never inserts into **password fields**.
- In **terminals** it never presses Enter automatically, even with "Finish and send": Hush can't tell whether you're talking to an agent (Codex, Claude Code) or to the shell.

## Settings

Open settings from the Hush icon in the menu bar / notification area → **Settings**.

- **General:** interface language, dictation language (automatic, Spanish, English), launch at login, keep the model loaded (faster response at the cost of memory), show text while dictating.
- **Audio:** microphone input and level test.
- **Model:** download, import, choose or delete models; use the GPU (Metal, macOS only).
- **Shortcuts:** change any shortcut with **Record**. If another app already uses the combination, Hush tells you and keeps the previous one.
- **Position:** bottom centre, top centre or custom (drag the panel while dictating; it's remembered per screen).
- **Glossary:** terms that must always be written the same way (for example `Kubernetes`, `middleware`), with aliases that sound similar. Up to 500 terms.
- **Send:** apps where "Finish and send" may press Enter. On macOS they're identified by bundle id (`com.example.Chat`); on Windows by the lowercase executable name (`slack.exe`).
- **Privacy:** summary and models folder.

### Where things are stored

| | macOS | Windows |
|---|---|---|
| Settings | `~/Library/Application Support/dev.hush.dictation.dev/` | `%APPDATA%\dev.hush.dictation.dev\` |
| Models | `…/dev.hush.dictation.dev/models/` | `%APPDATA%\dev.hush.dictation.dev\models\` |

Hush doesn't store audio, history or dictated text.

## Troubleshooting

**Hush listens but doesn't type anything (macOS).** The Accessibility grant is stale (typical after an update). Run `tccutil reset Accessibility dev.hush.dictation.dev`, open Hush and grant it again.

**"Couldn't insert the text" on Windows.** The target window probably runs as administrator. Open it without elevation, or use **Copy** and paste with Ctrl+V.

**"No model installed".** Settings → Model → download `small`.

**The shortcut does nothing.** Another app uses Alt+Space. Settings → Shortcuts → pick another combination.

**"No speech detected".** Check the input in Settings → Audio with **Test level**, and make sure the microphone isn't muted or blocked by the system.

**Text comes out in the wrong language.** Settings → General → Dictation language: choose your language instead of Automatic.

## Building from source

Common requirements: Rust stable, Node 24, pnpm 11, CMake.

```sh
git clone https://github.com/Xch4rt/hush.git
cd hush
pnpm install
pnpm tauri dev          # development mode
```

### macOS

Requires Xcode (or the Command Line Tools) and `brew install cmake`.

```sh
scripts/build-local.sh          # Hush.app + .dmg signed with a stable certificate
scripts/build-local.sh --no-dmg # Hush.app only
```

The script signs with `$APPLE_SIGNING_IDENTITY` if set; otherwise with the first "Developer ID Application" or "Apple Development" identity in your keychain; if there is none, ad-hoc (and you'll have to re-grant Accessibility after every update). Output goes to `src-tauri/target/release/bundle/`.

### Windows

Requires Visual Studio Build Tools with "Desktop development with C++", CMake and LLVM (for `libclang`).

```powershell
pnpm tauri build --bundles nsis
```

The installer ends up in `src-tauri\target\release\bundle\nsis\`.

### Tests

```sh
pnpm check && pnpm lint && pnpm test       # frontend
cd src-tauri && cargo test --lib           # Rust core
```
