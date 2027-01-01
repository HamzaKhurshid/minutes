#!/bin/bash
# Removes Minutes and everything it stored on this Mac. Your transcripts stay unless you say otherwise.
usage() {
  cat <<'U'
Usage: ./uninstall.sh [options]
  --yes                 do not ask anything; transcripts are kept
  --delete-transcripts  also move your transcripts and recordings to the Bin
  --keep-models         keep the downloaded speech models (for installing again later)
  --help                show this text
U
}
YES=0; TRANSCRIPTS=ask; MODELS=delete
for a in "$@"; do
  case "$a" in
    --yes|-y) YES=1 ;; --delete-transcripts) TRANSCRIPTS=delete ;; --keep-models) MODELS=keep ;;
    --help|-h) usage; exit 0 ;;
    *) echo "Unknown option: $a" >&2; usage >&2; exit 2 ;;
  esac
done
cd "$(dirname "$0")/minutes-app" || exit 1
. scripts/common.sh
[ "$(id -u)" != 0 ] || fail "Run this without sudo."

MEETINGS="$HOME/Documents/Minutes"
# Another transcripts folder may hold other files too, so it is only mentioned, never deleted.
CUSTOM=$(plutil -extract transcriptsDir raw -o - "$DATA_DIR/settings.json" 2>/dev/null)
case "$CUSTOM" in /*) ;; *) CUSTOM="" ;; esac
case "$CUSTOM/" in "$MEETINGS"/*) CUSTOM="" ;; esac

if [ $YES = 0 ]; then
  say "This removes Minutes, its settings, your voice sample$([ $MODELS = delete ] && echo ", the downloaded speech models") and its permissions."
  printf 'Continue? [y/N] '; read -r r; case "$r" in y|Y|yes) ;; *) say "Nothing was removed."; exit 0 ;; esac
  if [ $TRANSCRIPTS = ask ] && [ -d "$MEETINGS" ]; then
    printf 'Also move your transcripts and recordings (%s) to the Bin? [y/N] ' "$MEETINGS"; read -r r
    case "$r" in y|Y|yes) TRANSCRIPTS=delete ;; esac
  fi
fi

quit_minutes

step "Removing Minutes"
reset_permissions   # first, while macOS still knows the app
for dir in "${MINUTES_INSTALL_DIR:-/Applications}" "$HOME/Applications"; do
  app="$dir/Minutes.app"
  [ -d "$app" ] && [ "$(bundle_id_of "$app")" = "$BUNDLE_ID" ] || continue
  rm -rf "$app" && say "Removed $app" || say "Could not remove $app. Drag it to the Bin yourself."
done

if [ -f "$LOGIN_ITEM" ] && grep -q 'Minutes.app/Contents/MacOS/minutes' "$LOGIN_ITEM"; then
  launchctl bootout "gui/$(id -u)/Minutes" >/dev/null 2>&1
  rm -f "$LOGIN_ITEM"
fi

L="$HOME/Library"
if [ $MODELS = keep ] && [ -d "$DATA_DIR/models" ]; then
  find "$DATA_DIR" -mindepth 1 -maxdepth 1 ! -name models -exec rm -rf {} +
  say "Kept the speech models in $DATA_DIR/models"
else
  rm -rf "$DATA_DIR"
fi
defaults delete "$BUNDLE_ID" >/dev/null 2>&1
rm -rf "$L/Caches/$BUNDLE_ID" "$L/WebKit/$BUNDLE_ID" "$L/HTTPStorages/$BUNDLE_ID" \
  "$L/Saved Application State/$BUNDLE_ID.savedState" "$L/Preferences/$BUNDLE_ID.plist"
say "Removed its settings, caches and permissions"

if [ -d "$MEETINGS" ]; then
  if [ $TRANSCRIPTS = delete ]; then
    mv "$MEETINGS" "$HOME/.Trash/Minutes transcripts $(date +%Y-%m-%d_%H.%M.%S)" && say "Moved your transcripts to the Bin" \
      || say "Could not move $MEETINGS to the Bin. Delete it yourself."
  else
    say "Kept your transcripts in $MEETINGS"
  fi
fi
[ -z "$CUSTOM" ] || say "Your transcripts folder $CUSTOM was not touched."

LEFT=""
for p in "${MINUTES_INSTALL_DIR:-/Applications}/Minutes.app" "$HOME/Applications/Minutes.app" "$LOGIN_ITEM" "$L/Caches/$BUNDLE_ID" "$L/WebKit/$BUNDLE_ID"; do
  [ -e "$p" ] || continue
  # Not ours: a different app that is also called Minutes.
  case "$p" in *.app) [ "$(bundle_id_of "$p")" = "$BUNDLE_ID" ] || continue ;; esac
  LEFT="$LEFT
  $p"
done
[ -z "$LEFT" ] || fail "These could not be removed:$LEFT"
step "Minutes is gone"
say "To remove the source code too, delete this folder: $(dirname "$PWD")"
