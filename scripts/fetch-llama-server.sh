#!/usr/bin/env bash
# Puts llama.cpp's llama-server into src-tauri/resources/llama/ so the macOS
# build ships it inside the app (local AI cleanup, see managers/llm_server.rs).
# The Windows twin is scripts/fetch-llama-server.ps1.
#
# Usage (from anywhere):   scripts/fetch-llama-server.sh [arm64|x64]
#   no argument = this Mac's own architecture. Pass one to cross-fetch
#   (for example x64 while building the Intel app on an Apple Silicon Mac).
#
# Pinned releases and checksums. Nothing from a download is unpacked or run
# until its SHA-256 matches. Official files from ggml-org/llama.cpp only:
#   Apple Silicon: b13492, Metal GPU backend built in.
#   Intel:         b13171, the last release that still shipped a macOS x64
#                  build (newer ones are Apple Silicon only). CPU only.
# Only llama-server, its libraries and the licence files are kept.
#
# Needs: bash, curl, tar, shasum (all standard on macOS). Exit code 0 = ready.
# A build without this folder still works; AI cleanup then says it is not
# included in this copy.
set -euo pipefail

ARCH="${1:-}"
if [ -z "$ARCH" ]; then
  case "$(uname -m)" in
    arm64 | aarch64) ARCH=arm64 ;;
    x86_64 | amd64) ARCH=x64 ;;
    *) echo "Unknown CPU: $(uname -m)" >&2; exit 1 ;;
  esac
fi

case "$ARCH" in
  arm64)
    TAG=b13492
    SHA256=e62d9049b071db63939ec24db75417f8165da8f932fcc8b97d5eeeb88ca78b2e
    ;;
  x64)
    TAG=b13171
    SHA256=bae9cd399cb4d676a85c736edbc7c0ef4e186a5be615efd0b8d17bdaaff04b86
    ;;
  *) echo "Usage: $0 [arm64|x64]" >&2; exit 1 ;;
esac
ASSET="llama-$TAG-bin-macos-$ARCH.tar.gz"
URL="https://github.com/ggml-org/llama.cpp/releases/download/$TAG/$ASSET"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="$ROOT/src-tauri/resources/llama"
WORK="${TMPDIR:-/tmp}/sotto-llama-$TAG-$ARCH"
ARCHIVE="$WORK/$ASSET"

sha_of() { shasum -a 256 "$1" | awk '{print $1}'; }

# Already in place for this exact pin: nothing to do.
if [ -f "$DEST/VERSION.txt" ] && [ -x "$DEST/llama-server" ] \
  && grep -q "sha256 $SHA256" "$DEST/VERSION.txt"; then
  echo "llama-server $TAG ($ARCH) is already in $DEST"
  exit 0
fi

mkdir -p "$WORK"
if [ ! -f "$ARCHIVE" ] || [ "$(sha_of "$ARCHIVE")" != "$SHA256" ]; then
  echo "Downloading $URL"
  curl --fail --location --silent --show-error --retry 3 -o "$ARCHIVE" "$URL"
fi
ACTUAL="$(sha_of "$ARCHIVE")"
if [ "$ACTUAL" != "$SHA256" ]; then
  rm -f "$ARCHIVE"
  echo "Checksum mismatch for $ASSET (got $ACTUAL). Nothing was installed." >&2
  exit 1
fi

UNPACKED="$WORK/unpacked"
rm -rf "$UNPACKED"
mkdir -p "$UNPACKED"
tar -xzf "$ARCHIVE" -C "$UNPACKED"

# The archive holds one folder (llama-<tag>/); find llama-server inside it.
SERVER="$(find "$UNPACKED" -type f -name llama-server | head -n 1)"
if [ -z "$SERVER" ]; then
  echo "llama-server is not in $ASSET" >&2
  exit 1
fi
SRC="$(dirname "$SERVER")"

rm -rf "$DEST"
mkdir -p "$DEST"
# -L copies what a library symlink points at, so the app bundle holds real
# files only (the bundler and code signing both prefer that).
cp -L "$SERVER" "$DEST/llama-server"
chmod 755 "$DEST/llama-server"
COUNT=1
# Keep only the libraries llama-server really loads: follow every @rpath/...
# name from llama-server (then from each library) with otool. The release also
# holds the libraries of llama-bench, llama-cli and others, plus three names for
# each library; that is over 100 MB nobody needs. Without otool, keep everything.
if command -v otool >/dev/null 2>&1; then
  DONE="|"
  while :; do
    NEW=0
    for f in "$DEST/llama-server" "$DEST"/*.dylib; do
      [ -e "$f" ] || continue
      case "$DONE" in *"|$f|"*) continue ;; esac
      DONE="$DONE$f|"
      NEW=1
      for name in $(otool -L "$f" | awk '/@rpath\//{sub(".*@rpath/", ""); print $1}'); do
        [ -e "$DEST/$name" ] && continue
        [ -e "$SRC/$name" ] || { echo "llama-server needs $name but the release has no such file" >&2; exit 1; }
        cp -L "$SRC/$name" "$DEST/$name"
        COUNT=$((COUNT + 1))
      done
    done
    [ "$NEW" = 0 ] && break
  done
else
  for lib in "$SRC"/*.dylib "$SRC"/*.metal "$SRC"/*.metallib; do
    [ -e "$lib" ] || continue
    cp -L "$lib" "$DEST/$(basename "$lib")"
    COUNT=$((COUNT + 1))
  done
fi
for doc in "$SRC"/LICENSE*; do
  [ -e "$doc" ] || continue
  cp -L "$doc" "$DEST/$(basename "$doc")"
done
echo "llama.cpp $TAG ($ASSET, sha256 $SHA256)" > "$DEST/VERSION.txt"

# Sign what we ship. Ad-hoc ("-") by default, which is enough to run. With a
# Developer ID (SOTTO_MAC_SIGN_IDENTITY, set by build-student.sh from
# APPLE_SIGNING_IDENTITY) it is signed with hardened runtime and a timestamp,
# which Apple's notarization requires for every program inside the app.
if command -v codesign >/dev/null 2>&1; then
  SIGN_ID="${SOTTO_MAC_SIGN_IDENTITY:--}"
  SIGN_OPTS=(--force --sign "$SIGN_ID")
  if [ "$SIGN_ID" != "-" ]; then SIGN_OPTS+=(--options runtime --timestamp); fi
  for f in "$DEST"/*.dylib "$DEST/llama-server"; do
    if [ -e "$f" ]; then codesign "${SIGN_OPTS[@]}" "$f"; fi
  done
fi

# Prove it starts here when the CPU matches: --version loads every library.
HOST="$(uname -m)"
if { [ "$ARCH" = arm64 ] && [ "$HOST" = arm64 ]; } || { [ "$ARCH" = x64 ] && [ "$HOST" = x86_64 ]; }; then
  "$DEST/llama-server" --version >/dev/null 2>&1 \
    && echo "llama-server starts on this Mac" \
    || { echo "llama-server was copied but does not start (see otool -L)" >&2; exit 1; }
fi
echo "llama-server $TAG ($ARCH) ready in $DEST ($COUNT files)"
