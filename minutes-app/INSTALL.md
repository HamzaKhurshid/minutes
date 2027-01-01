# Installing Minutes from the .dmg

Minutes turns your meetings into transcripts. It runs on your Mac and nothing leaves it.

**You need:** a Mac with Apple Silicon (M1 or newer) running macOS 14.2 or later, about 6 GB of free disk space, and an internet connection for the first launch.

## Install

1. Open the `.dmg` file and drag **Minutes** into **Applications**.
2. This build is not signed by Apple, so macOS blocks it the first time. Open **Minutes** once and close the warning (choose **Done**, not Move to Bin). Then go to **System Settings, Privacy & Security**, scroll down, click **Open Anyway** next to Minutes, and confirm.
3. Follow the setup screens:
   - **Permissions.** Allow **Microphone**, then allow **System audio**. macOS calls the second one *Screen and System Audio Recording*. Minutes records sound only, never your screen. After you switch it on in System Settings, press Allow again.
   - **Your name.** Add your name and other spellings (for example a nickname or how it is written in another alphabet) so Minutes can mark when people mention you.
   - **Your voice.** Read a short passage out loud for 25 seconds, using the microphone you use in meetings. Minutes keeps only a voice fingerprint, not the recording. This is how it puts your words under your name even when the others come through your Mac's speakers. You can skip it and do it later in **Settings, Your voice**.
   - **Profile.** Keep the recommended one unless you have a reason to change it.
   - **Setup.** Minutes downloads its speech model once (between 0.5 and 3.1 GB). You can leave the window open and it resumes if your connection drops.

## Use

- Join a Zoom, Teams, Slack, Meet or other call. Minutes asks **Transcribe this one?** in the top right corner. Choose **Transcribe** or **Skip**. Tick *Remember* to stop being asked for that app.
- A small timer shows while it records. Press **Stop** to end early. It also stops by itself when the call ends.
- A few minutes later a notice says **Transcript ready**. Open it to read the English transcript, whatever language was spoken, and see where you were mentioned. Click any **timestamp** to play the meeting audio from that moment.
- Minutes lives in your menu bar (the **M** at the top of the screen) and has no Dock icon. Closing its window keeps it running in the background, so it can still notice your meetings. Click the **M** to open Minutes, start a recording by hand, pause meeting detection, or quit.
- Minutes opens by itself when you turn on your Mac. To turn that off, go to **Settings** and switch off **Open at login**.

## Where your files are

Each meeting is saved in **Documents, Minutes, Transcripts** as a text transcript plus a compressed audio recording (about 25 MB per hour) so the timestamps can play it back. Deleting a meeting in the app removes both, or you can delete its folder.

## Good to know

- Minutes keeps its windows out of screen shares by default (Settings, **Hide Minutes from screen sharing**). macOS decides whether this works, so test it before relying on it. The menu bar icon and macOS's own microphone indicator stay visible.
- Only record meetings where everyone knows it is being recorded. Local laws differ. Minutes keeps the audio of every transcribed meeting until you delete that meeting.
- This version does not write summaries or action items yet. It writes an English transcript, tells the other speakers apart as **Speaker 1, Speaker 2** and so on, and marks your name. Your own lines show under the name you saved in Settings. After the call, Minutes removes the echo of the other speakers from your microphone recording, and with a voice sample saved it also checks that each of your lines really is your voice; anyone else speaking near your microphone shows as **Other speaker**. Speaker separation works best when people take turns and can get confused when voices are similar or overlap. Click a speaker's name in a transcript to tell Minutes who it is (for example **Speaker 2** is Ahmed). Minutes then puts that name on their lines in later meetings, by voice. Pick another speaker in the same box to join two speakers that are really one person. The people Minutes knows are listed in **Settings, People**, where you can rename or forget them.
- A one-hour meeting takes a few minutes to process after it ends.
- If something goes wrong, tell the person who sent you the app and mention what you were doing.

## Remove Minutes

1. Click the **M** in the menu bar and quit Minutes.
2. Drag **Minutes** from Applications to the Bin.
3. In Finder, choose **Go, Go to Folder**, and delete these:
   - `~/Library/Application Support/com.minutes.app` (settings and speech models, up to several GB)
   - `~/Library/LaunchAgents/Minutes.plist` (opens Minutes at login)
   - `~/Library/Caches/com.minutes.app` and `~/Library/WebKit/com.minutes.app`
4. Your transcripts stay in **Documents, Minutes**. Delete that folder too if you no longer want them.
