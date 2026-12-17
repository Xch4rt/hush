#!/usr/bin/env bash
# Build Hush.app (and the DMG) signed with a *stable* local identity.
#
# Why: macOS ties Accessibility/Microphone grants to the code signature. Ad-hoc
# signing ("-") produces a new identity on every build, so grants go stale after
# each update. Signing with the same certificate every time keeps them valid.
#
# Identity resolution (first match wins):
#   1. $APPLE_SIGNING_IDENTITY, if set (name or SHA-1 hash).
#   2. The first valid "Developer ID Application" identity in the keychain.
#   3. The first valid "Apple Development" identity in the keychain
#      (free Apple ID is enough; good for local use, NOT for distribution).
#   4. Ad-hoc ("-"), with a warning.
#
# Usage: scripts/build-local.sh [--no-dmg]
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP="$ROOT/src-tauri/target/release/bundle/macos/Hush.app"

find_identity() {
  security find-identity -v -p codesigning 2>/dev/null \
    | { grep -F "\"$1" || true; } | head -n1 | awk '{print $2}'
}

if [[ -z "${APPLE_SIGNING_IDENTITY:-}" ]]; then
  APPLE_SIGNING_IDENTITY="$(find_identity 'Developer ID Application')"
  [[ -z "$APPLE_SIGNING_IDENTITY" ]] && APPLE_SIGNING_IDENTITY="$(find_identity 'Apple Development')"
fi
if [[ -z "${APPLE_SIGNING_IDENTITY:-}" ]]; then
  echo "warning: no signing identity found; building ad-hoc." >&2
  echo "         Accessibility must be re-granted after every update." >&2
  APPLE_SIGNING_IDENTITY="-"
fi
export APPLE_SIGNING_IDENTITY
echo "Signing identity: $APPLE_SIGNING_IDENTITY"

cd "$ROOT"
pnpm tauri build --bundles app

codesign --verify --deep --strict "$APP"
codesign -dvv "$APP" 2>&1 | grep -E '^(Identifier|Authority|TeamIdentifier|Runtime)' || true

if [[ "${1:-}" != "--no-dmg" ]]; then
  "$ROOT/scripts/make-dmg.sh"
fi
