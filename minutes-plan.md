# Minutes: System Plan

Status: concept and plan, no code yet. Model names and sizes come from general knowledge and must be verified before building.

## 1. Vision

A desktop app that detects when you join a meeting in any app or browser (Zoom, Teams, Slack huddles, Google Meet, Skype and others), asks whether to transcribe it, and afterward produces a complete **English transcript**, even when the meeting was in Urdu, English, or a mix of both. It also highlights where you were mentioned and extracts action items for you. Everything runs and is stored locally.

## 2. Features

### MVP
1. Bot-free capture of system audio plus microphone, so it works with any meeting app or browser.
2. Meeting auto-detection and a minimal popover: Transcribe or Skip.
3. Recording pill with timer, pause and stop.
4. After the meeting: transcription, translation to English, and speaker labels (you versus others).
5. Local storage of transcripts as Markdown and JSON, with a searchable meeting list.

### Bonus
6. Highlight where the user was mentioned.
7. Action items assigned to the user, across all meetings ("For me" tab).
8. Summary per meeting.
9. Voice enrollment, so the user is identified reliably.
10. Calendar link for meeting titles and attendee names.

## 3. Market position

Competitors: Otter, Fireflies, Fathom, Read.ai, tl;dv, Granola, Krisp, Jamie, Notta, plus the built-in Zoom, Teams and Meet AI. Most features above already exist. The gap is **accurate Urdu and Urdu-English code-switched transcription, output as English**. This is the differentiator, and the same approach could extend to Hindi-English and Arabic-English.

## 4. User experience

### In meeting
- **Prompt:** small card, top-right, never takes focus, fades after 15 seconds and counts as "Not now". Shows the app name, "Transcribe this one?", [Transcribe] [Skip], and a "Remember for Zoom" checkbox.
- **Recording:** a draggable pill showing a red dot, elapsed time, pause and stop. Nothing else.
- **Ended:** a quiet notification, "Transcript ready, Weekly sync, 3 action items for you", with an [Open] button.
- Rules: at most two buttons per state, no focus stealing, and remembered choices mean most meetings need no click.

### Main app (opened from the menu bar icon)
- Left: searchable meeting list, grouped by day, with platform, duration and language.
- Right tabs: **Transcript** (speaker-labelled, timestamped, mentions highlighted), **For me** (action items and mentions), **Summary**.
- English / Original toggle for translated versus original text.
- Settings: name and aliases, output folder, retention, model profile, remembered apps.

### First run
1. Welcome and permissions (microphone, screen/system audio recording, accessibility for window titles).
2. Name and aliases (see section 7).
3. **Choose a profile** (customizable onboarding step): the app checks RAM and chip and pre-selects the recommended profile (Quality, Balanced or Lite), labelled "Recommended for this Mac". The user can accept it with one click or pick another, with a short note on the size and speed trade-off of each. The choice can be changed later in Settings.
4. Model setup with a single progress bar (see section 9). The app is usable while the larger models arrive.

## 5. Architecture

```
[Detector: mic-in-use + process + window title]
        │ triggers
[Popover UI] ── Transcribe ──► [Capture: system track + mic track]
                                       │ on meeting end
                              [VAD → per-segment language detect]
                                       │
                              [whisper.cpp large-v3 (sidecar)]
                                       │
                              [Local LLM: translate → English]
                                       │
                      [Diarization + LLM: summary / actions / mentions]
                                       │
                  [Markdown/JSON files + SQLite FTS index] → UI
```

Processing runs after the meeting ends, not live. This keeps the meeting machine responsive and allows bigger models.

## 6. Tech stack and reasons

| Piece | Choice | Why |
|---|---|---|
| App shell | **Tauri 2** (Rust core, React + TypeScript UI) | Installer about 10 MB versus about 100 MB for Electron. Rust suits audio capture, process monitoring and native sidecars. Built-in updater, tray and always-on-top windows. |
| Audio capture, macOS | **ScreenCaptureKit** (system audio) plus **CoreAudio** (mic) | Captures whatever the speakers play, so every app and browser works with no bot. Two separate tracks give free "me versus others" separation. |
| Audio capture, Windows (later) | **WASAPI loopback** via Rust `cpal` / `wasapi` | Same idea on Windows. |
| Meeting detection | Mic-in-use signal, known meeting processes (`sysinfo`), window titles via Accessibility API | Mic-in-use is the most universal signal. Process and title add the meeting name and cut false positives. |
| Popover UI | Tauri secondary window, React, Tailwind | Same codebase, no extra framework. |
| Voice activity detection | **Silero VAD** | Skips silence and reduces Whisper hallucinations. |
| Speech to text | **whisper.cpp**, Whisper **large-v3** quantized (`q5_0`), as a Tauri sidecar | Free, offline, best open model for Urdu. Metal acceleration on Apple Silicon, single binary, no Python. |
| Mixed-language handling | Per-segment language detection (10 to 30 s VAD chunks), transcribe each in its detected language | Whisper picks one language per window, so segment-level handling is the standard workaround for code-switching. |
| Translation to English | Local LLM, **Qwen2.5-7B-Instruct** Q4_K_M via Ollama or llama.cpp (3B for 8 GB machines) | Transcribe then translate beats Whisper's built-in translate. The LLM also handles Roman Urdu and mixed fragments. |
| Speaker labels | The two tracks, plus **sherpa-onnx** diarization (pyannote segmentation-3.0 plus an embedding model) for several remote speakers | ONNX runs in Rust or C++ without Python. |
| Summary, actions, mentions | Same local LLM plus fuzzy name matching | Name matching is cheap and reliable, and the LLM is used only where judgment is needed. Structured JSON output. |
| Storage | Markdown and JSON files, **SQLite with FTS5** (`rusqlite`) as the index | No lock-in, easy backup, and the index can be rebuilt from the files. |
| Updates and signing | Tauri updater, Apple Developer account ($99/year), Windows code-signing certificate | Needed once the app is shared. Skippable for personal use. |
| CI | GitHub Actions | Free for small use, builds macOS and Windows binaries. |

Alternatives to benchmark early: `faster-whisper`, Whisper large-v3-turbo, and fine-tuned Urdu Whisper checkpoints from Hugging Face.

## 7. How the app knows the user's name

1. **Onboarding:** the user types their name, with the macOS account name as the default.
2. **Aliases:** nicknames and spellings the user confirms (for example Omar, Omer, Omar bhai, and the Urdu script form), including Roman Urdu variants.
3. **Optional calendar link:** meeting title and attendee list from Google or Outlook Calendar.
4. **Optional voice enrollment:** a 10-second sample, stored as a voice fingerprint, so the user is labelled reliably even in a room or through speakers.

Matching has two steps: fuzzy matching of aliases finds candidates, then the LLM confirms whether the user was actually addressed or assigned something. Action items are extracted as structured JSON (task, owner, due date, source timestamp), and the user sees those assigned to them, or to everyone when they were present.

## 8. Models

| Job | Model | Size | Required |
|---|---|---|---|
| Speech versus silence | Silero VAD | about 2 MB | Yes |
| Transcription and language ID | Whisper large-v3, quantized | about 1.1 GB | Yes (Quality) |
| Faster alternative | Whisper large-v3-turbo (quantized) or small | 0.5 to 0.8 GB | Balanced / Lite |
| Translation, summary, actions, mentions | Qwen2.5-7B-Instruct Q4_K_M | about 4.7 GB | Yes (Quality) |
| Lighter LLM | Qwen2.5-3B-Instruct Q4 | about 2 GB | Balanced |
| Speaker labels | pyannote segmentation-3.0 plus embedding model via sherpa-onnx | 50 to 100 MB | Optional |

Profiles (recommended automatically from RAM and chip, and changeable by the user during onboarding or later in Settings):
- **Quality** (16 GB or more RAM): Silero + Whisper large-v3 + Qwen 7B, about 6 GB.
- **Balanced** (8 to 16 GB): Silero + Whisper large-v3-turbo + Qwen 3B, about 3 GB.
- **Lite** (weak machines): Whisper small, with the optional cloud mode for summaries.

## 9. Deployment (Option B: small installer, automatic download)

1. The user installs a signed installer of about 80 MB containing no models.
2. On first launch an onboarding step shows the three profiles. The app detects RAM and chip and **pre-selects the recommended one**, and the user can accept it or choose a different profile. A profile the machine is unlikely to run well (for example Quality on 8 GB) shows a warning but is not blocked. The profile can be switched later in Settings, which downloads or removes models as needed.
3. One progress bar reads "Setting things up" while models download in the background. Downloads are resumable and verified with checksums, and files are hosted on Hugging Face (free) or a CDN.
4. A "Starter" step downloads the small speech model first (about 500 MB) so the first meeting works within a minute, then upgrades to the larger model in the background.
5. The LLM and diarization model download only when summaries or speaker labels are enabled.
6. After setup everything runs offline.
7. Updates: the Tauri updater for the app, and separate versioned downloads for models.
8. Also offer a **full offline installer** with models bundled, for users who want it.
9. Optional paid **cloud mode** (Deepgram, Groq Whisper, or a hosted model) for weak machines. The privacy trade-off must be stated clearly.

## 10. Local storage

```
~/Documents/<AppName>/Transcripts/
  2026-11-20_1030_Weekly-Sync/
    transcript.md            English transcript, speaker-labelled, timestamps
    transcript.original.md   original Urdu or mixed text, if translated
    summary.md               summary, action items for you, mentions
    audio.opus               optional, deleted after transcription by default
    meta.json                app, start/end, participants, languages, consent record
```

App data (database, models, settings): `~/Library/Application Support/<AppName>/` on macOS and `%APPDATA%\<AppName>\` on Windows. The user can change the output folder. In local mode the app makes no network calls. Optional retention setting, for example delete after 90 days.

## 11. Risks

| Risk | Mitigation |
|---|---|
| Urdu and mixed-language accuracy is unproven | Run the accuracy test first (see roadmap), compare stock large-v3 with fine-tuned Urdu checkpoints, tune chunking and prompting. |
| Slow on weak hardware | Process after the meeting, profile by hardware, offer the cloud fallback. |
| Large downloads on slow connections | Starter model first, resumable downloads, offline installer option. |
| Legal and consent (recording laws, participant notice) | Popover consent, consent record in `meta.json`, optional on-screen or chat notice, clear documentation per region. |
| Platform permission friction (screen recording, accessibility) | Guided first-run permission screen. |
| Competitors improve Urdu support | Focus on the underserved language niche and local-first privacy. |
| Local LLM quality for long meetings | Chunked summarization, JSON schemas, and the cloud option. |

## 12. Roadmap

Ordered steps, with no time estimates.

1. **Accuracy test (go or no-go):** run real Urdu, English and mixed recordings through whisper.cpp large-v3, large-v3-turbo and a fine-tuned Urdu checkpoint. Measure accuracy and speed on the target Mac.
2. **Capture:** record system audio plus mic on two tracks, then add meeting detection and the popover.
3. **Pipeline:** VAD, per-segment language detection, transcription, translation to English, speaker labels, summary, action items and mentions.
4. **App:** meeting list, transcript view, For me tab, search, settings, first-run setup and model downloader.
5. **Tester build:** .dmg, diagnostics export, install note, then signing and notarization if wider sharing is needed.
6. **Live transcription:** opt-in, live caption panel, final re-run with the larger model.
7. **More languages and platforms:** more languages (benchmark each, then label supported or experimental), Windows support, optional cloud tier, auto-update.

## 13. Decisions

| Question | Decision |
|---|---|
| Target OS | **macOS first** (Apple Silicon preferred). Windows and Linux later. |
| Audience | Personal tool first, shareable with a few testers. Not a commercial launch yet. |
| Live transcription | **Future phase**, not in the MVP. Post-meeting processing first. |
| Languages | Urdu and English at launch. Many more later. |

### What these decisions change

**macOS first**
- Build the capture layer on ScreenCaptureKit and CoreAudio only. Keep it behind a small `AudioCapture` interface so a Windows (WASAPI) implementation can slot in later without touching the rest.
- Use MLX-Whisper or whisper.cpp with Metal. Skip CUDA work for now.
- Keep the Rust core and React UI free of macOS-specific code outside the capture, detection and permission modules.

**Personal use, shareable with testers**
- No Apple Developer account is needed to start. Testers can open an unsigned build by right-clicking the app and choosing Open, or by allowing it in System Settings, Privacy and Security. Add a short install note for them.
- Share the build as a .dmg through a private link or GitHub release. Keep the model download on first launch (Option B), so the .dmg stays small.
- Add the $99/year Apple Developer account, signing and notarization only when you want a smooth install for non-technical testers.
- Add a simple "export diagnostics" button so testers can send you timing and error logs without sending meeting content.
- Show a consent reminder on first run, since testers will be recording other people.

**Live transcription later**
- Design for it now, build it later. Keep the pipeline in small stages (capture, VAD, STT, post-process) that already pass data as chunks, so a streaming mode only changes how often the stages run.
- Likely approach: run VAD on the incoming audio and transcribe each finished speech segment (about 3 to 10 seconds) with a faster model such as large-v3-turbo or small, then show text with a delay of a few seconds. After the meeting, re-run the full audio through large-v3 for the final, higher-quality transcript.
- Live mode costs battery and CPU during the meeting, so it should be opt-in per meeting, and the in-meeting UI would gain a small live-caption panel (collapsed by default).
- Translating live from Urdu to English adds more delay, so a live "original only" view may come first.

**Many languages later**
- Whisper already covers about 100 languages, so adding a language is mostly a quality question, not a new pipeline. Keep language handling configurable: a list of expected languages per user, passed to language detection to cut errors.
- Per language, benchmark Whisper accuracy on real samples before advertising support, and keep a "supported / experimental" label in the UI.
- The translation LLM must also handle the language well. Test Qwen first, and swap the model per language group if needed (for example, a different model for Arabic or Hindi).
- Store the original-language transcript for every meeting, so improved models can re-process old meetings later.
- Mixed-language meetings (code-switching) need testing per language pair, for example Hindi-English, Arabic-English, Punjabi-Urdu.
