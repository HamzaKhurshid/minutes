import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { useEffect } from "react";

export type Settings = {
  name: string; aliases: string[]; profile: string; onboarded: boolean; askBefore: boolean;
  remembered: Record<string, string>; transcriptsDir: string | null; detectPaused: boolean; launchAtLogin: boolean; hideFromScreenShare: boolean; echoCancellation: boolean;
};
export type ModelFile = { id: string; file: string; label: string; size: number; installed: boolean };
export type ModelStatus = { profile: string; files: ModelFile[]; ready: boolean };
export type VoiceStatus = { enrolled: boolean; createdAt: string | null };
export type VoiceProgress = { stage: "preparing" | "recording" | "saving" | "done"; elapsed?: number; total?: number; level?: number };
export type AppState = { settings: Settings; models: ModelStatus; voice: VoiceStatus; recording: boolean; starting: boolean; recordingId: string | null; transcriptsDir: string; version: string };
export type Meta = {
  id: string; title: string; app?: string; startedAt: string; endedAt?: string; durationSeconds?: number;
  status: "recording" | "processing" | "ready" | "failed"; languages?: Record<string, string>; mentions?: number; error?: string; micSilent?: boolean;
};
export type Segment = { start: number; end: number; speaker: string; text: string; mention: boolean; me?: boolean };
/** Your own lines show your saved name (older transcripts stored them as "You"). */
export const isMe = (s: Segment) => !!s.me || s.speaker === "You";
export const speakerName = (s: Segment, name: string) => (isMe(s) ? (name.trim() || "You") : s.speaker);
export type MeetingData = { meta: Meta; segmentsEn: Segment[]; segmentsOrig: Segment[]; audioPath: string | null; folder: string };
export type Perm = { mic?: "granted" | "denied" | "undetermined"; screen?: boolean; timedOut?: boolean };
export type SystemInfo = { ramGb: number; chip: string };
export type Progress = { file?: string; downloaded?: number; total?: number; etaSeconds?: number; bytesPerSecond?: number; verifying?: boolean; done?: boolean; error?: string };

export const api = {
  getState: () => invoke<AppState>("get_state"),
  saveSettings: (newSettings: Settings) => invoke<void>("save_settings", { newSettings }),
  modelStatus: (profile: string) => invoke<ModelStatus>("model_status", { profile }),
  downloadProfile: (profile: string) => invoke<void>("download_profile", { profile }),
  cancelDownload: () => invoke<void>("cancel_download"),
  permissionStatus: () => invoke<Perm>("permission_status"),
  requestPermission: (kind: "mic" | "system") => invoke<Perm>("request_permission", { kind }),
  restartApp: () => invoke<void>("restart_app"),
  openPrivacy: (kind: "mic" | "system") => invoke<void>("open_privacy_settings", { kind }),
  systemInfo: () => invoke<SystemInfo>("system_info"),
  listMeetings: () => invoke<Meta[]>("list_meetings"),
  getMeeting: (id: string) => invoke<MeetingData>("get_meeting", { id }),
  deleteMeeting: (id: string) => invoke<void>("delete_meeting", { id }),
  retryMeeting: (id: string) => invoke<void>("retry_meeting", { id }),
  renameMeeting: (id: string, title: string) => invoke<void>("rename_meeting", { id, title }),
  searchMeetings: (query: string) => invoke<{ id: string; snippet: string }[]>("search_meetings", { query }),
  startRecording: () => invoke<string>("start_recording"),
  stopRecording: () => invoke<void>("stop_recording"),
  promptAnswer: (accept: boolean, remember: boolean) => invoke<void>("prompt_answer", { accept, remember }),
  openMain: (meetingId?: string) => invoke<void>("open_main", { meetingId: meetingId ?? null }),
  revealFolder: (path: string) => invoke<void>("reveal_folder", { path }),
  importWav: (path: string) => invoke<string>("import_wav", { path }),
  recordVoiceSample: () => invoke<void>("record_voice_sample"),
  forgetVoice: () => invoke<void>("forget_voice"),
  /** Renames a speaker in one meeting; naming them after another speaker merges the two. True when the voice was remembered. */
  renameSpeaker: (id: string, from: string, to: string) => invoke<boolean>("rename_speaker", { id, from, to }),
  listPeople: () => invoke<Person[]>("list_people"),
  renamePerson: (id: string, name: string) => invoke<void>("rename_person", { id, name }),
  forgetPerson: (id: string) => invoke<void>("forget_person", { id }),
};

/** Someone you named in a meeting; Minutes recognises their voice in later meetings. */
export type Person = { id: string; name: string; count: number; updatedAt: string };

export function useEvent<T>(name: string, handler: (payload: T) => void) {
  useEffect(() => {
    let un: UnlistenFn | undefined;
    let dead = false;
    listen<T>(name, (e) => handler(e.payload)).then((u) => { if (dead) u(); else un = u; });
    return () => { dead = true; un?.(); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [name]);
}

export const fmtClock = (s: number) => {
  const n = Math.max(0, Math.floor(s));
  const h = Math.floor(n / 3600), m = Math.floor((n % 3600) / 60), sec = n % 60;
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${String(sec).padStart(2, "0")}` : `${String(m).padStart(2, "0")}:${String(sec).padStart(2, "0")}`;
};
export const fmtBytes = (b: number) => (b >= 1e9 ? `${(b / 1e9).toFixed(1)} GB` : `${Math.round(b / 1e6)} MB`);
/** The name of a language code the speech engine reports ("de" → "German"), in English. */
export const languageName = (code: string) => {
  try { return new Intl.DisplayNames(["en"], { type: "language" }).of(code) ?? code; } catch { return code; }
};
/** Commas in the scripts people commonly type, for lists like name spellings. */
export const LIST_SEPARATORS = /[,،、，]/;
/** Marks that end a sentence in common scripts. */
export const SENTENCE_END = /[.?!۔؟。？！।]["')]?$/;

/** Finds names as whole words ("Ali" is not in "quality"). Same rule as the app's mention marks. */
export function nameRegex(names: string[]): RegExp | null {
  const ns = names.map((n) => n.trim()).filter((n) => [...n].length >= 2).map((n) => n.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  return ns.length ? new RegExp(`(?<![\\p{L}\\p{N}])(${ns.join("|")})(?![\\p{L}\\p{N}])`, "giu") : null;
}

/** One speaker's turn: consecutive lines from the same speaker, shown together like Zoom or Google Meet. */
export type Block = { speaker: string; me: boolean; start: number; end: number; mention: boolean; parts: { i: number; seg: Segment }[] };

/** Joins a line to the previous one when it is the same speaker and the pause between them is under 2 seconds.
 *  A turn longer than about 25 seconds is split at the end of a sentence so blocks stay easy to navigate. */
export function groupTurns(segs: Segment[], maxGap = 2, maxLen = 25): Block[] {
  const out: Block[] = [];
  segs.forEach((seg, i) => {
    const me = isMe(seg);
    const last = out[out.length - 1];
    const prev = last?.parts[last.parts.length - 1].seg;
    const sameSpeaker = last && last.me === me && (me || last.speaker === seg.speaker);
    const shortGap = prev && seg.start - prev.end < maxGap;
    const len = last ? seg.end - last.start : 0;
    // Split at a sentence end after maxLen, and always after twice that (some speech comes without full stops).
    const tooLong = last && ((len > maxLen && SENTENCE_END.test(prev!.text.trim())) || len > maxLen * 2);
    if (last && sameSpeaker && shortGap && !tooLong) {
      last.parts.push({ i, seg });
      last.end = Math.max(last.end, seg.end);
      last.mention = last.mention || seg.mention;
    } else {
      out.push({ speaker: seg.speaker, me, start: seg.start, end: seg.end, mention: seg.mention, parts: [{ i, seg }] });
    }
  });
  return out;
}
