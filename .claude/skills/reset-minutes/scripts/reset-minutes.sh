#!/bin/bash
# Builds a fresh Minutes installer, then resets the app on this Mac so the next install starts from
# onboarding. If the build fails, nothing is reset (the installed app keeps working).
#
# Removes: the app (moved to the Bin, not deleted), settings, voice sample, log, open-at-login entry,
#          caches, preferences, and the Microphone / Screen Recording / System Audio permissions.
# Keeps:   the downloaded models (~3 GB) unless --with-models is given, and always keeps the
#          transcripts in ~/Documents/Minutes (the user's meetings are never touched).
#
# Usage: reset-minutes.sh [--with-models] [--no-build]
set -u
WITH_MODELS=0
BUILD=1
for a in "$@"; do
  case "$a" in
    --with-models) WITH_MODELS=1 ;;
    --no-build) BUILD=0 ;;
    *) echo "Unknown option: $a" >&2; exit 2 ;;
  esac
done
BUNDLE=com.minutes.app
DATA="$HOME/Library/Application Support/$BUNDLE"
APP_SRC="$(cd "$(dirname "$0")/../../../.." && pwd)/minutes-app"
INSTALLER="$APP_SRC/dist-installer"

if [ $BUILD = 1 ]; then
  echo "0. Building a fresh installer (a few minutes)"
  LOG="${TMPDIR:-/tmp}/minutes-build-$(date +%s).log"
  if ! "$APP_SRC/scripts/package.sh" >"$LOG" 2>&1; then
    echo "   BUILD FAILED. Nothing was reset. Last lines of $LOG:" >&2
    tail -20 "$LOG" >&2
    exit 1
  fi
  DMG=$(ls -t "$INSTALLER"/*.dmg 2>/dev/null | head -1)
  if [ -z "$DMG" ] || ! hdiutil verify "$DMG" >/dev/null 2>&1; then
    echo "   The installer is missing or damaged. Nothing was reset. See $LOG" >&2
    exit 1
  fi
  echo "   built $(basename "$DMG") at $(date -r "$DMG" '+%H:%M'), checked OK"
  rm -f "$LOG"
fi

echo "1. Quitting Minutes"
osascript -e 'quit app "Minutes"' >/dev/null 2>&1
sleep 2
pkill -f '/Applications/Minutes.app' >/dev/null 2>&1
sleep 1
if pgrep -f 'Minutes.app|minutes-capture|minutes-detect' >/dev/null; then
  echo "   Minutes is still running. Quit it from the menu bar and run this again." >&2
  exit 1
fi
echo "   not running"

echo "2. Moving the app to the Bin"
if [ -d /Applications/Minutes.app ]; then
  mv /Applications/Minutes.app "$HOME/.Trash/Minutes $(date +%Y-%m-%d_%H.%M.%S).app" && echo "   moved"
else
  echo "   not installed"
fi

echo "3. Deleting settings, voice sample, known people, log and login item"
rm -f "$DATA/settings.json" "$DATA/minutes.log" "$DATA/voiceprint.json" "$DATA/people.json"
rm -rf "$DATA/voice-sample"
launchctl bootout "gui/$(id -u)/Minutes" >/dev/null 2>&1
rm -f "$HOME/Library/LaunchAgents/Minutes.plist"

echo "4. Deleting caches and preferences"
rm -rf "$HOME/Library/Caches/$BUNDLE" "$HOME/Library/Caches/minutes" "$HOME/Library/WebKit/$BUNDLE" "$HOME/Library/WebKit/minutes"
defaults delete "$BUNDLE" >/dev/null 2>&1
rm -f "$HOME/Library/Preferences/$BUNDLE.plist"

echo "5. Resetting permissions"
for s in Microphone ScreenCapture AudioCapture; do
  tccutil reset "$s" "$BUNDLE" >/dev/null 2>&1 && echo "   $s reset" || echo "   $s: could not reset"
done

if [ $WITH_MODELS = 1 ]; then
  echo "6. Deleting the models (they download again during setup)"
  rm -rf "$DATA/models"
else
  echo "6. Keeping the models"
fi

echo
echo "Check:"
[ -d /Applications/Minutes.app ] && echo "   app: STILL INSTALLED" || echo "   app: removed"
left=$(ls "$HOME/Library/LaunchAgents" "$HOME/Library/Caches" "$HOME/Library/WebKit" "$HOME/Library/Preferences" 2>/dev/null | grep -ic minute)
[ "$left" = 0 ] && echo "   leftovers: none" || echo "   leftovers: $left item(s) still found"
if [ -d "$DATA/models" ]; then
  echo "   models kept: $(ls "$DATA/models" | grep -v '\.part$' | tr '\n' ' ')"
else
  echo "   models: none"
fi
if ls "$INSTALLER"/*.dmg >/dev/null 2>&1; then
  D=$(ls -t "$INSTALLER"/*.dmg | head -1)
  echo "   installer: $D (built $(date -r "$D" '+%Y-%m-%d %H:%M'))"
else
  echo "   installer: none found"
fi
exit 0
