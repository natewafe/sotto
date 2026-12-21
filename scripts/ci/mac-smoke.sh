#!/usr/bin/env bash
# Smoke test for the macOS student build, run on a GitHub macOS runner.
#   scripts/ci/mac-smoke.sh <path-to.dmg> <output-folder>
# Installs the app the way a user does (open the dmg, copy to /Applications),
# launches it, checks it is still alive after 20 seconds, and saves a
# screenshot, the app's own logs and the code-signing facts to <output-folder>.
# Nothing here can click macOS permission prompts; that needs a real Mac.
set -uo pipefail

DMG="${1:?usage: mac-smoke.sh <dmg> <out-dir>}"
OUT="${2:?usage: mac-smoke.sh <dmg> <out-dir>}"
mkdir -p "$OUT"
STATUS=0
note() { echo "== $*" | tee -a "$OUT/smoke.txt"; }
bad() { echo "FAIL: $*" | tee -a "$OUT/smoke.txt"; STATUS=1; }

note "installing from $DMG"
MOUNT="$(hdiutil attach "$DMG" -nobrowse -readonly | awk -F'\t' '/\/Volumes\//{print $NF}' | head -n 1)"
[ -n "$MOUNT" ] || { bad "could not mount the dmg"; exit 1; }
rm -rf /Applications/Sotto.app
cp -R "$MOUNT"/Sotto.app /Applications/ || bad "copy to /Applications failed"
hdiutil detach "$MOUNT" -quiet || true

APP=/Applications/Sotto.app
{
  echo "--- codesign -dvv"; codesign -dvv "$APP" 2>&1
  echo "--- codesign --verify --deep --strict"; codesign --verify --deep --strict --verbose=2 "$APP" 2>&1 && echo "valid on disk"
  echo "--- spctl (Gatekeeper's opinion; 'rejected' is expected for an ad-hoc app)"; spctl -a -vv "$APP" 2>&1
  echo "--- entitlements"; codesign -d --entitlements - "$APP" 2>&1
  echo "--- Info.plist"; /usr/libexec/PlistBuddy -c "Print" "$APP/Contents/Info.plist" 2>&1
  echo "--- main binary"; file "$APP/Contents/MacOS/sotto"; lipo -archs "$APP/Contents/MacOS/sotto"
  echo "--- otool -L main"; otool -L "$APP/Contents/MacOS/sotto"
  echo "--- llama folder"; ls -la "$APP/Contents/Resources/resources/llama"
  echo "--- otool -L llama-server"; otool -L "$APP/Contents/Resources/resources/llama/llama-server"
  echo "--- llama-server --version"; "$APP/Contents/Resources/resources/llama/llama-server" --version 2>&1 | head -n 5
  echo "--- llama-server --list-devices"; "$APP/Contents/Resources/resources/llama/llama-server" --list-devices 2>&1 | head -n 10
  echo "--- bundle size"; du -sh "$APP"
} > "$OUT/app-facts.txt" 2>&1

note "launching"
LAUNCH_LOG="$OUT/launch-stdout-stderr.log"
"$APP/Contents/MacOS/sotto" --debug > "$LAUNCH_LOG" 2>&1 &
PID=$!
for i in 5 10 15 20; do
  sleep 5
  if kill -0 "$PID" 2>/dev/null; then note "alive after ${i}s (pid $PID)"; else bad "app exited before ${i}s"; break; fi
done
screencapture -x "$OUT/screen-after-20s.png" 2>&1 || bad "screencapture failed"
# Window list, so we know whether Sotto opened a window at all.
osascript -e 'tell application "System Events" to get name of every process whose background only is false' > "$OUT/visible-processes.txt" 2>&1 || true
ps -o pid,ppid,etime,command -p "$PID" >> "$OUT/smoke.txt" 2>&1 || true
pgrep -fl llama-server >> "$OUT/smoke.txt" 2>&1 || true

# Second launch must not start another copy (single-instance).
"$APP/Contents/MacOS/sotto" > "$OUT/second-launch.log" 2>&1 &
SECOND=$!
sleep 6
if kill -0 "$SECOND" 2>/dev/null; then bad "a second copy kept running"; kill "$SECOND" 2>/dev/null; else note "second launch handed over and exited"; fi

if kill -0 "$PID" 2>/dev/null; then
  kill "$PID"
  sleep 3
  kill -0 "$PID" 2>/dev/null && { bad "app ignored SIGTERM"; kill -9 "$PID"; } || note "app stopped on SIGTERM"
fi

# Copy the app's own files (logs, settings) for inspection.
for d in "$HOME/Library/Logs/com.nathan.sotto" "$HOME/Library/Application Support/com.nathan.sotto"; do
  [ -d "$d" ] && { mkdir -p "$OUT/appdata"; cp -R "$d" "$OUT/appdata/" 2>/dev/null; }
done
ls -R "$OUT/appdata" 2>/dev/null | head -n 50 > "$OUT/appdata-listing.txt"
exit "$STATUS"
