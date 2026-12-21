#!/usr/bin/env bash
# Build the Sotto student edition (the public product) for macOS: a .app and a
# .dmg. The Windows twin is scripts/build-student.ps1.
#
#   scripts/build-student.sh                 # this Mac's own CPU
#   scripts/build-student.sh aarch64-apple-darwin | x86_64-apple-darwin
#
# Needs: bun, cargo (Rust stable), cmake, Xcode command line tools.
#
# Signing: with no Apple Developer ID the app is ad-hoc signed (signingIdentity
# "-" in tauri.student.macos.conf.json). macOS then asks the user to approve the
# first open (see docs/mac-install.md). With a Developer ID, set
#   APPLE_SIGNING_IDENTITY="Developer ID Application: Name (TEAMID)"
# (plus APPLE_ID / APPLE_PASSWORD / APPLE_TEAM_ID for notarization) before
# running; this script then also signs llama-server and its libraries with it
# (hardened runtime, timestamp), which notarization requires. docs/mac-install.md
# lists everything that changes.
#
# What it does, in order:
#   1. checks the tools and that it runs on a Mac
#   2. turns on the student edition for this run only (SOTTO_STUDENT_EDITION for
#      Rust, VITE_STUDENT_EDITION for the frontend) and hides the build
#      machine's folder names inside the program (--remap-path-prefix)
#   3. fetches llama-server (pinned, SHA-256 checked) if it is missing
#   4. runs `tauri build` with the student configs
#   5. checks the finished app (name, identifier, llama-server and its
#      libraries present and starting, right CPU type, microphone text, no
#      Handy branding, signature valid) and prints the .dmg path, size, SHA-256
#
# Output: $CARGO_TARGET_DIR (default src-tauri/target)/[<target>/]release/bundle/{macos,dmg}
set -euo pipefail

if [ "$(uname -s)" != "Darwin" ]; then
  echo "build-student.sh builds the macOS app and must run on a Mac." >&2
  echo "On Windows use scripts/build-student.ps1." >&2
  exit 1
fi

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET="${1:-}"
case "$TARGET" in
  "") ;;
  aarch64-apple-darwin | x86_64-apple-darwin) ;;
  *) echo "Usage: $0 [aarch64-apple-darwin|x86_64-apple-darwin]" >&2; exit 1 ;;
esac

fail() { echo "BUILD STOPPED: $*" >&2; exit 1; }

# ---- 1. tools ---------------------------------------------------------------
for tool in bun cargo cmake codesign hdiutil lipo; do
  command -v "$tool" >/dev/null 2>&1 || fail "'$tool' is not on PATH. See BUILD.md."
done

HOST_ARCH="$(uname -m)"
if [ -z "$TARGET" ]; then
  [ "$HOST_ARCH" = "arm64" ] && WANT_ARCH=arm64 || WANT_ARCH=x86_64
else
  [ "$TARGET" = "aarch64-apple-darwin" ] && WANT_ARCH=arm64 || WANT_ARCH=x86_64
fi
[ "$WANT_ARCH" = "arm64" ] && LLAMA_ARCH=arm64 || LLAMA_ARCH=x64

# ---- 2. student edition (this process only; nothing leaks to your terminal) --
export SOTTO_STUDENT_EDITION=1
export VITE_STUDENT_EDITION=1
CARGO_HOME_DIR="${CARGO_HOME:-$HOME/.cargo}"
RUSTUP_HOME_DIR="${RUSTUP_HOME:-$HOME/.rustup}"
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=user --remap-path-prefix=$CARGO_HOME_DIR=cargo --remap-path-prefix=$RUSTUP_HOME_DIR=rustup --remap-path-prefix=$ROOT=src"

SIGN_ID="${APPLE_SIGNING_IDENTITY:--}"
cd "$ROOT"

# ---- 3. llama-server --------------------------------------------------------
LLAMA_DIR="$ROOT/src-tauri/resources/llama"
SOTTO_MAC_SIGN_IDENTITY="$SIGN_ID" bash "$ROOT/scripts/fetch-llama-server.sh" "$LLAMA_ARCH"
[ -x "$LLAMA_DIR/llama-server" ] || fail "llama-server is missing after the fetch."

if [ ! -d node_modules ]; then
  bun install --frozen-lockfile
fi

# ---- 4. build ---------------------------------------------------------------
BUILD_ARGS=(--config src-tauri/tauri.student.conf.json --config src-tauri/tauri.student.macos.conf.json)
if [ -n "$TARGET" ]; then
  rustup target add "$TARGET" >/dev/null 2>&1 || true
  BUILD_ARGS+=(--target "$TARGET")
fi
STARTED_MARK="$(mktemp)"
bun run tauri build "${BUILD_ARGS[@]}"

# ---- 5. checks and report ---------------------------------------------------
TARGET_ROOT="${CARGO_TARGET_DIR:-$ROOT/src-tauri/target}"
if [ -n "$TARGET" ]; then BUNDLE_ROOT="$TARGET_ROOT/$TARGET/release/bundle"; else BUNDLE_ROOT="$TARGET_ROOT/release/bundle"; fi
APP="$BUNDLE_ROOT/macos/Sotto.app"
[ -d "$APP" ] || fail "no Sotto.app at $APP"
DMG="$(find "$BUNDLE_ROOT/dmg" -name '*.dmg' -newer "$STARTED_MARK" 2>/dev/null | head -n 1 || true)"
[ -n "$DMG" ] || DMG="$(find "$BUNDLE_ROOT/dmg" -name '*.dmg' 2>/dev/null | head -n 1 || true)"
[ -n "$DMG" ] || fail "no .dmg in $BUNDLE_ROOT/dmg"

PROBLEMS=()
PLIST="$APP/Contents/Info.plist"
plist() { /usr/libexec/PlistBuddy -c "Print :$1" "$PLIST" 2>/dev/null || true; }
[ "$(plist CFBundleIdentifier)" = "com.nathan.sotto" ] || PROBLEMS+=("bundle identifier is '$(plist CFBundleIdentifier)', not com.nathan.sotto")
[ "$(plist CFBundleName)" = "Sotto" ] || PROBLEMS+=("bundle name is '$(plist CFBundleName)', not Sotto")
[ -n "$(plist NSMicrophoneUsageDescription)" ] || PROBLEMS+=("NSMicrophoneUsageDescription is missing (macOS would not ask for the microphone)")
grep -qi "handy" "$PLIST" && PROBLEMS+=("Info.plist mentions Handy")
MAIN="$APP/Contents/MacOS/sotto"
[ -x "$MAIN" ] || PROBLEMS+=("main program Contents/MacOS/sotto is missing")
lipo -archs "$MAIN" 2>/dev/null | grep -qw "$WANT_ARCH" || PROBLEMS+=("sotto is not built for $WANT_ARCH ($(lipo -archs "$MAIN" 2>/dev/null))")
RES="$APP/Contents/Resources/resources/llama"
[ -x "$RES/llama-server" ] || PROBLEMS+=("llama-server is not inside the app ($RES)")
lipo -archs "$RES/llama-server" 2>/dev/null | grep -qw "$WANT_ARCH" || PROBLEMS+=("llama-server is not built for $WANT_ARCH")
[ -f "$APP/Contents/Resources/resources/models/silero-vad-v6.2-F32.gguf" ] || PROBLEMS+=("voice detection model is missing")
[ -f "$APP/Contents/Resources/resources/student/tray_idle.png" ] || PROBLEMS+=("student tray icons are missing")
[ -f "$APP/Contents/Resources/LICENSE.txt" ] || PROBLEMS+=("LICENSE.txt is missing")
codesign --verify --deep --strict "$APP" 2>/dev/null || PROBLEMS+=("codesign --verify failed on the app")
if [ "${#PROBLEMS[@]}" -gt 0 ]; then
  printf 'The app would not be right:\n'
  printf '  - %s\n' "${PROBLEMS[@]}"
  exit 1
fi

HASH="$(shasum -a 256 "$DMG" | awk '{print $1}')"
echo
echo "App     : $APP"
echo "Installer: $DMG"
echo "Size    : $(du -h "$DMG" | awk '{print $1}')"
echo "SHA-256 : $HASH"
echo "Signed  : $([ "$SIGN_ID" = "-" ] && echo 'ad-hoc (no Apple Developer ID)' || echo "$SIGN_ID")"
