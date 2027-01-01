# Minutes: handoff

Saved 2026-11-21. Pick up from here.

## Where things are
- Product plan: `minutes-plan.md`
- Product facts for the design tool: `PRODUCT.md`
- Chosen design theme: Painted Panel (direction contract in `.impeccable/surfaces/design-index-html.md`)
- 16 design screens: open `design/index.html`; pages in `design/screens/`; screenshots in `design/shots/<screen>/1440x900.png`
- Rebuild screens after editing: `python3 design/build.py` (styles in `design/styles.css`)
- Earlier theme options and the decision page payloads: `.impeccable/mocks/decision/`

## Decisions so far
- macOS first, personal tool with a few testers, live transcription later, many languages later.
- Small installer, models download after install, profile picked in onboarding with the recommended one pre-selected.
- No dated roadmap.

## Not done yet
1. Impeccable finish review of the screens, then DESIGN.md.
2. Re-check screenshots 01, 02, 04, 05, 06, 07, 11, 15 and 16 by eye (not all were viewed).
3. Week-one Urdu accuracy test: run real Urdu, English and mixed recordings through whisper.cpp large-v3, large-v3-turbo and a fine-tuned Urdu checkpoint.
4. Then scaffold the Tauri app (capture, detection, popover).

## Minutes app (built 2026-11-22)
- Source: `minutes-app/` (Tauri 2 + React in `app/`, Swift helpers in `helpers/`, whisper.cpp in `vendor/`)
- Build an installer: `./scripts/package.sh` (output `dist-installer/Minutes-<version>-arm64.dmg`)
- Setup, use and removal: `README.md` (from source), `minutes-app/INSTALL.md` (from the .dmg)
- Install from source: `./setup.sh`. Remove: `./uninstall.sh`
- v1 scope: detection, recording (system audio + mic), transcript in original text + English, mentions, no summaries or action items, no pause, Apple Silicon only.
- Models: downloaded on first launch to `~/Library/Application Support/com.minutes.app/models`.
- Not yet verified by me: real call capture, permission flow, popovers. Needs a hands-on run.
