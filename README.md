# Minutes

Minutes turns your meetings into written transcripts on your Mac. It notices when you join a call, asks whether to transcribe it, and gives you an English transcript afterwards, whatever language was spoken. No bot joins the call, and your audio never leaves your Mac.

- Works with Zoom, Microsoft Teams, Slack, Google Meet, Webex, Discord, FaceTime and calls in the browser.
- Understands many languages. For meetings that are not in English you get both the English text and the original words.
- Tells speakers apart, and recognises people by voice once you have named them.
- Marks every place where someone says your name.
- Plays the recording from any line of the transcript.
- Transcribes audio files you already have (.m4a, .mp3, .wav and others).

It does not write summaries or action items.

## What you need

| | |
|---|---|
| Mac | Apple Silicon (M1 or newer). Intel Macs do not work. |
| macOS | 14.2 or later |
| Memory | 8 GB, or 16 GB for the most accurate speech model |
| Free disk space | About 8 GB to build, plus 0.5 to 3.1 GB for the speech model |
| Apple's Command Line Tools | Free. Setup helps you install them if they are missing. |

You do not need an Apple developer account, Homebrew, or any API key. Setup uses Node.js, Rust and CMake if you have recent versions. Otherwise it downloads them into this folder only, and deleting the folder removes them.

## Install

Open **Terminal**, clone this repository, go into its folder and run setup:

```bash
git clone https://github.com/HamzaKhurshid/minutes.git
```

```bash
cd minutes
```

```bash
./setup.sh
```

Setup checks your Mac, builds Minutes, puts it in **Applications** and opens it. The first time takes several minutes, mostly downloads.

If Apple's Command Line Tools are missing, a window offers to install them. Click **Install**, wait for it to finish, and run `./setup.sh` again.

Once Minutes is installed, you can delete the cloned folder. Keep it if you want to update or uninstall with the scripts.

| Option | What it does |
|---|---|
| `--clean` | Deletes the build files afterwards, which frees several GB |
| `--no-open` | Does not open Minutes at the end |
| `--build-only` | Builds Minutes without installing it |

## First start

Minutes walks you through five steps:

1. **Permissions.** Allow the **microphone** (your voice) and **system audio** (everyone else). macOS calls the second one *Screen & System Audio Recording*. Minutes records sound only, never your screen. If macOS sends you to System Settings, switch Minutes on there, come back, and press **Allow** again.
2. **Your name.** Add nicknames and other spellings too, also in other alphabets, so mentions are found.
3. **Your voice.** Read a short text aloud so Minutes can recognise you. Only a voice fingerprint is kept, not the recording. You can skip this and do it later in Settings.
4. **Profile.** This picks the speech model. Minutes recommends one based on your Mac's memory.

   | Profile | Download | Good for |
   |---|---|---|
   | Quality | 3.1 GB | The best accuracy, above all in other languages than English |
   | Balanced | 1.6 GB | Faster, good accuracy |
   | Lite | 0.5 GB | Macs with little memory |

5. **Setup.** Minutes downloads the speech model. It continues where it stopped if your connection drops.

Then make a short test call while watching the small recording timer. It has two bars, one for your microphone and one for the meeting. Both should move.

## Using Minutes

- **Minutes lives in the menu bar.** Look for the **M** at the top of the screen. It has no Dock icon, and closing its window keeps it running.
- **When a call starts**, Minutes asks whether to transcribe it. Tick *Remember* to stop being asked for that app. In Settings you can also switch off **Ask before transcribing**, and then it records every call it detects.
- **When the call ends**, recording stops by itself. A notice appears when the transcript is ready. Your Mac stays awake while it works, but closing the lid still puts it to sleep.
- **To record something by hand**, click the **M** and start a recording.
- **Click a time** in a transcript to hear that moment. **Click a speaker's name** to say who it is.
- **To transcribe a file**, use the import field in Settings.

Tell everyone in the meeting that it is being recorded. In many places the law requires it.

## Update

In the cloned folder, get the new version and run setup again:

```bash
git pull
```

```bash
./setup.sh
```

Your settings, speech models and transcripts stay. macOS asks for the microphone and system audio permissions again after each update, because Minutes is not signed with an Apple certificate and macOS treats every build as a new app.

## Uninstall

In the cloned folder:

```bash
./uninstall.sh
```

This removes the app, its settings, your voice sample, the speech models, the login entry and its permissions. It asks whether to move your transcripts to the Bin as well, and keeps them unless you say yes.

| Option | What it does |
|---|---|
| `--keep-models` | Keeps the speech models, so installing again is quicker |
| `--delete-transcripts` | Moves your transcripts and recordings to the Bin too |
| `--yes` | Asks nothing and keeps your transcripts |

Then delete the cloned folder.

**Without the cloned folder:** click the **M** in the menu bar and quit Minutes, drag **Minutes** from Applications to the Bin, and delete these if they exist (in Finder, choose **Go, Go to Folder** and paste the path):

- `~/Library/Application Support/com.minutes.app` (settings and speech models)
- `~/Library/LaunchAgents/Minutes.plist` (opens Minutes at login)
- `~/Library/Caches/com.minutes.app` and `~/Library/WebKit/com.minutes.app`
- `~/Documents/Minutes` (**your transcripts and recordings**, only if you no longer want them)

## Your data and privacy

- Recording, transcription and speaker recognition all run on your Mac. There is no account and no tracking.
- Minutes only goes online to download speech models from Hugging Face.
- Each meeting is a folder in `~/Documents/Minutes/Transcripts` with the transcript as text and a compressed recording, about 25 MB per hour. Deleting a meeting in Minutes deletes both.
- If your Documents folder syncs with iCloud, the transcripts sync too.
- **Hide Minutes from screen sharing** is on by default. macOS decides whether it works, so test it before you rely on it.

## Troubleshooting

**Setup stopped.** The message says what to do. Running `./setup.sh` again is always safe and continues where it can. If the build itself failed, the details are in `minutes-app/build.log`.

**My own voice is missing.** Check that the microphone bar moves while you record, and which microphone is selected in **System Settings, Sound, Input**. Then check **System Settings, Privacy & Security, Microphone**.

**The other people are missing.** Check **System Settings, Privacy & Security, Screen & System Audio Recording**. Switch Minutes off and on there, then quit and reopen it.

**A permission is on, but Minutes says it is not.** This can happen after an update. Quit Minutes, run these two commands, then open Minutes and allow both again:

```bash
tccutil reset Microphone com.minutes.app
```

```bash
tccutil reset ScreenCapture com.minutes.app
```

**Minutes does not notice my call.** It reacts when a known calling app has used the microphone for a few seconds. Check that detection is not paused in the **M** menu, or start the recording by hand.

**A transcript failed.** Open the meeting and press **Try again**. The recording is kept until it works.

**Anything else.** The log is `~/Library/Application Support/com.minutes.app/minutes.log`. Read it before you share it, because it can contain file names and details of your meetings.

## For developers

```
setup.sh, uninstall.sh      install and remove
minutes-app/app/            the app: React and TypeScript in src/, Rust (Tauri 2) in src-tauri/
minutes-app/helpers/        Swift programs that record sound and detect calls
minutes-app/scripts/        build scripts
design/                     early design mockups, not the finished app
```

Run the development version (needs Node.js 22.12 and Rust 1.90 or newer on your PATH):

```bash
minutes-app/scripts/prepare-sidecars.sh
```

```bash
cd minutes-app/app && npm ci && MINUTES_DATA_DIR=/tmp/minutes-dev npm run tauri dev
```

`MINUTES_DATA_DIR` keeps the settings and models of the development version apart from your real ones. Installed versions ignore it. Transcripts still go to `~/Documents/Minutes`.

Run the tests, after `prepare-sidecars.sh` has run once:

```bash
cd minutes-app/app/src-tauri && cargo test --lib
```

Build a `.dmg` to share with someone else:

```bash
minutes-app/scripts/package.sh
```

It ends up in `minutes-app/dist-installer/`. It is not signed by Apple, so the other person has to allow it in System Settings. [INSTALL.md](minutes-app/INSTALL.md) explains that and is included in the `.dmg`.

## Built with

[Tauri](https://tauri.app), [whisper.cpp](https://github.com/ggml-org/whisper.cpp), [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) and [ONNX Runtime](https://onnxruntime.ai), with speech models from OpenAI Whisper, Silero, pyannote and WeSpeaker. Each has its own licence.

## Licence

Minutes is free to use, change and share under the [MIT License](LICENSE).
