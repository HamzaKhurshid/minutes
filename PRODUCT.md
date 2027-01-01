# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Desktop app for macOS first (Windows and Linux later). The interface is a web UI (React and TypeScript) hosted in a Tauri 2 shell, so it is designed as a web surface that must feel at home on macOS. Decided with the user in conversation.

## Users

Working professionals who spend hours each day in video meetings (Zoom, Teams, Slack huddles, Google Meet, Skype, in installed apps or in the browser), often speaking Urdu, English or a mix of both. Also managers and team leads who need to know what was decided and who owes what across many meetings. Initially the owner and a few testers.

## Product Purpose

Detects when the user joins a meeting, asks once whether to transcribe it, and after the meeting produces a complete English transcript, even from Urdu or mixed-language speech, with the original text kept alongside. It also highlights where the user was mentioned and lists action items assigned to them. Everything runs and is stored locally on the user's Mac. Success means the user never takes manual notes and can find what was said, and what they owe, without rewatching anything.

## Positioning

Local-first and bot-free: it captures system audio plus the microphone, so it works with any meeting app or browser, and no meeting audio leaves the machine. Strong support for Urdu and Urdu-English code-switching, output as English, which mainstream notetakers handle poorly.

## Operating Context

Used during and right after video calls, on a Mac that is often busy running the meeting app. The in-meeting UI appears on top of the call and must never steal focus or distract. Transcripts are read afterward in a main window, searched across meetings, and mined for the user's own mentions and tasks. Setup downloads speech and language models once, with a profile picker whose default is chosen from the Mac's memory and chip.

## Capabilities and Constraints

- Meeting auto-detection, then a small prompt: Transcribe or Skip, with an option to remember the choice per app.
- A recording pill with timer, pause and stop. Two buttons at most in any in-meeting state.
- After the meeting: transcript with speaker labels and timestamps, English and original-language views, summary, mentions of the user, action items for the user.
- Main window: searchable meeting list, Transcript, For me and Summary views.
- Onboarding: permissions, name and aliases, and a model profile picker (Quality, Balanced, Lite) with the recommended profile pre-selected from system specs; changeable later in Settings.
- Transcripts live as local Markdown and JSON files with a SQLite search index.
- Live transcription, more languages and Windows are planned later, not in the first version.
- Working name: Minutes (placeholder, the user may rename it).

## Brand Commitments

None confirmed yet. The name is a working placeholder.

## Evidence on Hand

No real transcripts, screenshots or user research yet. All example meetings, names and transcript text in designs are synthetic and must be labelled as examples. Do not invent customers, benchmarks or accuracy claims.

## Product Principles

- Stay out of the way during a call: small, quiet, never focus-stealing.
- Private by default: local processing and local files, stated plainly wherever it matters.
- Show what is yours first: mentions and action items are as prominent as the transcript.
- Original and English are always one toggle apart, and neither is hidden.
- Respect the Mac: native expectations for windows, menu bar, permissions and appearance.

## Accessibility & Inclusion

Must support light and dark mode following the macOS appearance setting. Accessible by default: keyboard operation, clear contrast, readable text sizes. Right-to-left Urdu script must display correctly in transcripts alongside English.
