#!/bin/bash
# Builds Minutes from this folder and installs it. Run it again after `git pull` to update.
set -e
usage() {
  cat <<'U'
Usage: ./setup.sh [options]
  --clean       delete the build files afterwards (several GB; the next update then takes longer)
  --no-open     do not open Minutes at the end
  --build-only  build Minutes but do not install it
  --help        show this text
U
}
CLEAN=0; OPEN=1; INSTALL=1
for a in "$@"; do
  case "$a" in
    --clean) CLEAN=1 ;; --no-open) OPEN=0 ;; --build-only) INSTALL=0 ;;
    --help|-h) usage; exit 0 ;;
    *) echo "Unknown option: $a" >&2; usage >&2; exit 2 ;;
  esac
done
# In a Terminal that runs in Intel mode, start again in the Mac's own mode.
if [ -z "$MINUTES_ARM" ] && [ "$(uname -m)" != arm64 ] && [ "$(sysctl -in hw.optional.arm64)" = 1 ]; then MINUTES_ARM=1 exec arch -arm64 /bin/bash "$0" "$@"; fi
cd "$(dirname "$0")/minutes-app"
. scripts/common.sh

step "1. Checking this Mac"
[ "$(uname -s)" = Darwin ] || fail "Minutes only works on a Mac."
[ "$(id -u)" != 0 ] || fail "Run this without sudo."
[ "$(uname -m)" = arm64 ] || fail "Minutes needs a Mac with Apple Silicon (M1 or newer). This one has an Intel processor."
OS=$(sw_vers -productVersion)
at_least "$OS" 14.2 || fail "Minutes needs macOS 14.2 or later. This Mac has $OS."
if ! xcode-select -p >/dev/null 2>&1; then
  xcode-select --install >/dev/null 2>&1 || true
  fail "Apple's Command Line Tools are needed to build Minutes. macOS just offered to install them: click Install, wait until it finishes, then run ./setup.sh again. (If no window appeared, run: xcode-select --install)"
fi
SWIFT=$(xcrun swift --version 2>&1) || fail "Apple's build tools do not work yet. They said:
$SWIFT"
SWIFT=$(printf '%s' "$SWIFT" | sed -n 's/.*Swift version \([0-9.]*\).*/\1/p' | head -1)
at_least "${SWIFT:-0}" 5.9 && at_least "$(xcrun --sdk macosx --show-sdk-version 2>/dev/null)" 14.2 \
  || fail "Apple's build tools are too old. Update them in System Settings, General, Software Update (or update Xcode), then run this again."
FREE=$(df -g . | awk 'NR==2 {print $4}')
NEED=8; [ -d app/src-tauri/target/release ] && NEED=3
[ "$FREE" -ge "$NEED" ] || fail "Building Minutes needs about $NEED GB of free disk space. There are $FREE GB."
say "macOS $OS, Apple Silicon, $FREE GB free: OK"

if [ $INSTALL = 1 ]; then
  DEST=/Applications
  # Without administrator rights, install for this user only.
  [ -w "$DEST" ] || { DEST="$HOME/Applications"; mkdir -p "$DEST"; }
  DEST="${MINUTES_INSTALL_DIR:-$DEST}"
  TARGET="$DEST/Minutes.app"
  if [ -e "$TARGET" ] && [ "$(bundle_id_of "$TARGET")" != "$BUNDLE_ID" ]; then
    fail "$TARGET is a different app that is also called Minutes. Move or rename it first."
  fi
fi

step "2. Building Minutes (several minutes the first time)"
LOG="$PWD/build.log"
# A short line per part on the screen; everything else goes to the log. Its last line says whether it worked.
./scripts/build-app.sh 2>&1 | tee "$LOG" | grep --line-buffered -E '^(Building the|Downloading) ' || true
BUILT="$PWD/app/src-tauri/target/release/bundle/macos/Minutes.app"
if ! grep -q '^MINUTES BUILD OK$' "$LOG"; then
  tail -25 "$LOG" >&2
  fail "Minutes could not be built. Nothing on this Mac was changed. The full log is in $LOG"
fi
say "Built"
if [ $INSTALL = 0 ]; then say "Minutes is at $BUILT"; exit 0; fi

step "3. Installing Minutes"
OLD=""; [ -d "$TARGET" ] && OLD=$(fingerprint_of "$TARGET")
quit_minutes
# Copied next to the old one first, so a failed copy never leaves you without the app.
NEWCOPY="$DEST/.Minutes-new.app"
rm -rf "$NEWCOPY"; ditto "$BUILT" "$NEWCOPY" || fail "Could not copy Minutes to $DEST."
rm -rf "$TARGET" && mv "$NEWCOPY" "$TARGET"
# A second copy in the build folder would show up in Spotlight.
rm -rf "$BUILT"
# An "open at login" entry of a copy that was installed elsewhere. Minutes makes a new one.
if [ -f "$LOGIN_ITEM" ] && ! grep -qF "<string>$TARGET/" "$LOGIN_ITEM"; then rm -f "$LOGIN_ITEM"; fi
say "Installed in $DEST"
if [ "$OLD" != "$(fingerprint_of "$TARGET")" ]; then
  # Otherwise System Settings shows the permissions as on, while macOS refuses them to the new version.
  # macOS must know the app first, or there is nothing it can reset.
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$TARGET" >/dev/null 2>&1 || true
  reset_permissions
  [ -z "$OLD" ] || say "This is a new version, so macOS will ask for the microphone and system audio permissions again."
fi
if [ $CLEAN = 1 ]; then
  rm -rf app/src-tauri/target app/node_modules app/dist helpers/.build vendor
  say "Deleted the build files"
fi

step "Minutes is ready"
if [ $OPEN = 1 ]; then open "$TARGET"; say "Follow the setup screens. Minutes downloads its speech model there (0.5 to 3.1 GB)."; fi
say "Afterwards, find Minutes under the M in the menu bar. It has no Dock icon."
say "To remove it: ./uninstall.sh"
