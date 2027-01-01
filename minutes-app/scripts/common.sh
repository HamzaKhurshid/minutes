# Shared by the other scripts. Sourced, not run.
APP_NAME=Minutes
BUNDLE_ID=com.minutes.app
DATA_DIR="$HOME/Library/Application Support/$BUNDLE_ID"
LOGIN_ITEM="$HOME/Library/LaunchAgents/Minutes.plist"

say()  { printf '%s\n' "$*"; }
step() { printf '\n\033[1m%s\033[0m\n' "$*"; }
fail() { printf '\n\033[31mStopped:\033[0m %s\n' "$*" >&2; exit 1; }

# fetch <url> <file> <sha256>: downloads a file unless a correct copy is already there. A damaged or
# changed download is never used.
fetch() {
  if [ -f "$2" ] && echo "$3  $2" | shasum -a 256 -c - >/dev/null 2>&1; then return 0; fi
  mkdir -p "$(dirname "$2")"
  curl -fL --retry 3 --progress-bar -o "$2.part" "$1" || fail "Could not download $1. Check your internet connection and run this again."
  echo "$3  $2.part" | shasum -a 256 -c - >/dev/null 2>&1 || { rm -f "$2.part"; fail "The download $1 is not the file that was expected, so it was not used."; }
  mv "$2.part" "$2"
}

# at_least <version> <wanted>
at_least() { [ "$(printf '%s\n%s\n' "$2" "$1" | sort -V | head -1)" = "$2" ]; }

# Programs of the installed app (or its helpers) that are running right now.
minutes_running() { pgrep -f '/Minutes\.app/Contents/MacOS/' >/dev/null 2>&1; }

# Asks Minutes to quit, which also saves a recording that is running.
quit_minutes() {
  minutes_running || return 0
  say "Quitting Minutes"
  # macOS may ask to let Terminal control Minutes. Without that, it is asked to stop in the plain way.
  osascript -e "quit app id \"$BUNDLE_ID\"" >/dev/null 2>&1 &
  for _ in 1 2 3 4 5 6 7 8 9 10 11 12; do minutes_running || return 0; sleep 1; done
  pkill -TERM -f '/Minutes\.app/Contents/MacOS/' >/dev/null 2>&1
  for _ in 1 2 3 4 5; do minutes_running || return 0; sleep 1; done
  fail "Minutes is still running. Quit it from the M in the menu bar, then run this again."
}

# The bundle id of an app, or nothing.
bundle_id_of() { /usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$1/Contents/Info.plist" 2>/dev/null; }

# Changes with every build. macOS ties permissions to it, because Minutes has no Apple signature.
fingerprint_of() { codesign -dvvv "$1" 2>&1 | sed -n 's/^CDHash=//p'; }

reset_permissions() {
  for s in Microphone ScreenCapture AudioCapture; do tccutil reset "$s" "$BUNDLE_ID" >/dev/null 2>&1; done
  return 0
}
