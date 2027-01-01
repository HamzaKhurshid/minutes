# Minutes

Minutes turns your meetings into written transcripts on your Mac. It notices when you join a call, asks whether to transcribe it, and gives you an English transcript afterwards, whatever language was spoken. No bot joins the call, and your audio never leaves your Mac.

- Works with Zoom, Microsoft Teams, Slack, Google Meet, Webex, Discord, FaceTime and calls in the browser.
- Understands many languages. For meetings that are not in English you get both the English text and the original words.
- Tells speakers apart, and recognises people by voice once you have named them.
- Marks every place where someone says your name.
- Plays the recording from any line of the transcript.
- Transcribes audio files you already have (.m4a, .mp3, .wav and others).

It does not write summaries or action items.

## See it in action

<p align="center"><a href="docs/demo.mp4"><img src="docs/demo.gif" width="100%" alt="Demo: Minutes is installed from Terminal, notices a Zoom call, shows a small timer while recording, and opens the finished transcript"></a></p>

[Watch the 40-second demo with sound](docs/demo.mp4). The meetings and names in it are made up.

## How it works

<p align="center"><img src="docs/pipeline.svg" width="100%" alt="Animation: your microphone and the meeting audio pass through Silero VAD, Whisper, and pyannote with CAM++, and come out as a transcript"></p>

The models and frameworks behind this are listed under [AI models and tech stack](#ai-models-and-tech-stack).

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
docs/                       pictures used in this README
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

## AI models and tech stack

All AI in Minutes runs on your Mac. It uses speech and voice models only: there is no chat model (LLM) such as GPT, Claude or Llama, and no cloud AI service.

### Models

Minutes downloads these from <img src="docs/logos/huggingface.png" width="20" height="20" alt=""> [Hugging Face](https://huggingface.co) during setup and checks each file against a fixed SHA-256 checksum.

| | Model | Job | Download |
|:-:|---|---|---|
| <img src="docs/logos/openai.png" width="40" height="40" alt="OpenAI"> | [Whisper large-v3](https://huggingface.co/openai/whisper-large-v3) | Speech to text and translation to English, **Quality** profile | 3.1 GB |
| <img src="docs/logos/openai.png" width="40" height="40" alt="OpenAI"> | [Whisper large-v3-turbo](https://huggingface.co/openai/whisper-large-v3-turbo) | Speech to text, **Balanced** profile | 1.6 GB |
| <img src="docs/logos/openai.png" width="40" height="40" alt="OpenAI"> | [Whisper small](https://huggingface.co/openai/whisper-small) | Speech to text and translation to English, **Lite** profile | 0.5 GB |
| <img src="docs/logos/silero.svg" width="40" height="40" alt="Waveform"> | [Silero VAD 5.1.2](https://github.com/snakers4/silero-vad) | Finds speech and skips silence | 0.9 MB |
| <img src="docs/logos/pyannote.png" width="40" height="40" alt="pyannote"> | [pyannote segmentation 3.0](https://huggingface.co/pyannote/segmentation-3.0) | Finds where the speaker changes | 6 MB |
| <img src="docs/logos/wespeaker.png" width="40" height="40" alt="WeNet, the community behind WeSpeaker"> | [WeSpeaker CAM++](https://github.com/wenet-e2e/wespeaker) | Turns a voice into a fingerprint | 29 MB |

Each profile uses one Whisper model plus the three small models.

### AI engines

| | Engine | Job |
|:-:|---|---|
| <img src="docs/logos/whisper-cpp.png" width="40" height="40" alt="ggml"> | [whisper.cpp](https://github.com/ggml-org/whisper.cpp) | Runs Whisper and Silero VAD, using the Mac's GPU through Metal |
| <img src="docs/logos/sherpa-onnx.png" width="40" height="40" alt="k2-fsa"> | [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) | Tells speakers apart and makes voice fingerprints |
| <img src="docs/logos/onnx.svg" width="40" height="40" alt="ONNX"> | [ONNX Runtime](https://onnxruntime.ai) | Runs the pyannote and CAM++ models for sherpa-onnx |

### App

| | Technology | Job |
|:-:|---|---|
| <img src="docs/logos/tauri.svg" width="40" height="40" alt="Tauri"> | [Tauri 2](https://tauri.app) | App shell, windows and menu bar |
| <img src="docs/logos/rust.svg" width="40" height="40" alt="Rust"> | [Rust](https://www.rust-lang.org) | Recording control, transcription pipeline, storage |
| <img src="docs/logos/react.svg" width="40" height="40" alt="React"> | [React 19](https://react.dev) | User interface |
| <img src="docs/logos/typescript.svg" width="40" height="40" alt="TypeScript"> | [TypeScript 6](https://www.typescriptlang.org) | Language of the interface |
| <img src="docs/logos/swift.svg" width="40" height="40" alt="Swift"> | [Swift](https://www.swift.org) | Helpers that record sound and detect calls |
| <img src="docs/logos/apple.svg" width="40" height="40" alt="Apple"> | [ScreenCaptureKit](https://developer.apple.com/documentation/screencapturekit), [AVFoundation](https://developer.apple.com/documentation/avfoundation), [Core Audio](https://developer.apple.com/documentation/coreaudio) | Meeting audio, microphone, and call detection |
| <img src="docs/logos/c.svg" width="40" height="40" alt="C"> | C | Small voice fingerprint program built on sherpa-onnx |
| <img src="docs/logos/vite.svg" width="40" height="40" alt="Vite"> | [Vite 8](https://vite.dev) | Builds the interface |
| <img src="docs/logos/nodedotjs.svg" width="40" height="40" alt="Node.js"> | [Node.js](https://nodejs.org) | Runs the build tools, not part of the app |
| <img src="docs/logos/cmake.svg" width="40" height="40" alt="CMake"> | [CMake](https://cmake.org) | Builds whisper.cpp |

### AI terms, and where Minutes uses them

| Term | In Minutes |
|---|---|
| **Speech recognition (ASR)** | Whisper turns the recording into text with a time for every word. |
| **Language detection** | Whisper works out which language each track is in. |
| **Speech translation** | For other languages, Whisper large-v3 and small write English directly from the sound, and a second pass writes the original words. The turbo model was not trained to translate, so its English is less reliable for those meetings. |
| **Voice activity detection (VAD)** | Silero passes only speech to Whisper, which can otherwise invent text during silence. |
| **Acoustic echo cancellation (AEC)** | After the call, an adaptive filter removes the other speakers' voices that reached your microphone through the Mac's speakers. It runs on the recording, so the sound you hear during a call is not touched. |
| **Speaker diarization** | pyannote, CAM++ and clustering work out who spoke when. |
| **Speaker embedding** | The voice fingerprint: a list of numbers that describes how a voice sounds. |
| **Cosine similarity** | How two fingerprints are compared, to recognise you and the people you have named. |
| **On-device inference** | The models run on your Mac, so your audio is never uploaded. |

Each project has its own licence. Names and logos belong to their owners and do not mean they endorse Minutes. Silero's picture is a plain waveform, not a logo.

## Licence

Minutes is free to use, change and share under the [MIT License](LICENSE).
