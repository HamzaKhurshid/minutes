---
name: reset-minutes
description: Build a fresh Minutes installer (.dmg), then uninstall and reset the Minutes app on this Mac (remove the app, its settings, voice sample, known people, caches and Microphone / Screen Recording / System Audio permissions) so the new install starts fresh from onboarding, keeping the downloaded models by default. Returns a clickable link to the new .dmg. Use when the user asks to rebuild and reinstall, delete, remove, uninstall or reset Minutes, start onboarding again, or clear its permissions.
---

# Reset Minutes

Builds a fresh installer from the current source, then resets the Minutes app so the new install
starts from onboarding. If the build fails, nothing is reset. The downloaded speech and speaker
models (about 3 GB) are kept unless the user asks for them to go too. Meeting transcripts in
`~/Documents/Minutes` are never touched.

## Steps

1. Decide on the models. Keep them unless the user explicitly says to delete them as well
   ("delete everything", "remove the models too"). If unclear, keep them and say so.
2. Run the script from the project root. It builds the installer first (several minutes), so run it
   with a long timeout (10 minutes):

   ```bash
   .claude/skills/reset-minutes/scripts/reset-minutes.sh                 # build, reset, keep models (default)
   .claude/skills/reset-minutes/scripts/reset-minutes.sh --with-models   # also delete models
   .claude/skills/reset-minutes/scripts/reset-minutes.sh --no-build      # reset only (only if the user asks)
   ```

   If it prints BUILD FAILED, nothing was reset: show the user the error lines, fix the cause if it
   is in the app code, and run it again.

3. Read the "Check:" section it prints and report back to the user:
   - what was removed (the app goes to the Bin, not permanently deleted),
   - that permissions were reset,
   - which models were kept (or that they were deleted and will download again, about 3 GB),
   - that a fresh installer was built, with its path as a clickable markdown link relative to the
     project root, e.g. [Minutes-0.3.0-arm64.dmg](minutes-app/dist-installer/Minutes-0.3.0-arm64.dmg),
     and the reinstall steps:
     open the `.dmg`, drag Minutes into Applications, right-click it and choose Open, then go
     through setup. Keep the **Quality** profile so nothing needs downloading.

If the script says Minutes is still running, ask the user to quit it from the **M** in the menu bar
and run it again.

## What it removes

| Item | Location |
|---|---|
| App | `/Applications/Minutes.app` (moved to the Bin) |
| Settings, voice sample, known people, log | `~/Library/Application Support/com.minutes.app/` (except `models/`) |
| Open at login | `~/Library/LaunchAgents/Minutes.plist` |
| Caches, preferences | `~/Library/Caches`, `~/Library/WebKit`, `~/Library/Preferences` entries for Minutes |
| Permissions | `tccutil reset` for Microphone, ScreenCapture and AudioCapture on `com.minutes.app` |
