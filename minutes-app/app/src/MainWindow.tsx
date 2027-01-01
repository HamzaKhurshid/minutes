import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { api, fmtClock, groupTurns, languageName, LIST_SEPARATORS, nameRegex, fmtBytes, speakerName, useEvent, type AppState, type MeetingData, type Meta, type Person, type Progress, type Segment, type Settings } from "./api";
import { Onboarding } from "./Onboarding";
import { VoiceSample } from "./VoiceSample";

function dayLabel(iso: string) {
  const d = new Date(iso);
  const today = new Date();
  const y = new Date(); y.setDate(today.getDate() - 1);
  if (d.toDateString() === today.toDateString()) return "Today";
  if (d.toDateString() === y.toDateString()) return "Yesterday";
  return d.toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short" });
}
const timeLabel = (iso: string) => new Date(iso).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
const speakerClass = (name: string) => {
  const n = /^Speaker (\d+)$/.exec(name);
  if (n) return ` s${((Number(n[1]) - 1) % 6) + 1}`;
  if (["Others", "Other speaker", "Speaker", "You"].includes(name)) return "";
  // A named person keeps the same colour in every meeting.
  let h = 0;
  for (const c of name.toLowerCase()) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return ` s${(h % 6) + 1}`;
};
const isPlaceholder = (name: string) => /^Speaker( \d+)?$/.test(name) || name === "Others" || name === "Other speaker";

/** Rename a speaker in this meeting, or say they are the same person as another speaker. */
function SpeakerEditor({ meetingId, speaker, others, onClose }: { meetingId: string; speaker: string; others: string[]; onClose: (msg?: string) => void }) {
  const [value, setValue] = useState(isPlaceholder(speaker) ? "" : speaker);
  const [people, setPeople] = useState<Person[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => { api.listPeople().then(setPeople).catch(() => setPeople([])); }, []);
  const save = async (to: string) => {
    const name = to.trim();
    if (!name) return;
    setBusy(true); setError(null);
    try {
      const remembered = await api.renameSpeaker(meetingId, speaker, name);
      const merged = others.includes(name);
      onClose(merged ? `${speaker} is now part of ${name}.` + (remembered ? ` Minutes will recognise ${name} in future meetings.` : "")
        : remembered ? `Renamed to ${name}. Minutes will recognise ${name} in future meetings.` : `Renamed to ${name}.`);
    } catch (e) { setError(String(e)); setBusy(false); }
  };
  const known = people.map((p) => p.name).filter((n) => n !== speaker && !others.includes(n));
  return (
    <div className="spedit" role="dialog" aria-label={`Rename ${speaker}`}>
      <form onSubmit={(e) => { e.preventDefault(); save(value); }}>
        <label className="fld" style={{ marginBottom: 8 }}><span>Who is {speaker}?</span>
          <input className="input" autoFocus value={value} placeholder="Type their name" list="spedit-people"
            onChange={(e) => setValue(e.target.value)} onKeyDown={(e) => { if (e.key === "Escape") onClose(); }} />
          <datalist id="spedit-people">{known.map((n) => <option key={n} value={n} />)}</datalist></label>
        <div className="btnrow" style={{ gap: 8, alignItems: "center" }}>
          <button className="btn" style={{ marginTop: 0 }} disabled={busy || !value.trim()} type="submit">{busy ? "Saving…" : "Save"}</button>
          <button className="btn ghostb" style={{ marginTop: 0 }} type="button" onClick={() => onClose()}>Cancel</button>
        </div>
      </form>
      {others.length > 0 && <div style={{ marginTop: 10 }}><small className="hint">Same person as another speaker? Pick them to join the two:</small>
        <div className="chips">{others.map((o) => <button key={o} className="chip" disabled={busy} onClick={() => save(o)}>{o}</button>)}</div></div>}
      <p className="hint" style={{ marginTop: 8 }}>Changes every line of {speaker} in this meeting. A real name is remembered by voice for later meetings.</p>
      {error && <div className="err" role="alert">{error}</div>}
    </div>);
}

function Highlight({ text, names }: { text: string; names: string[] }) {
  const re = nameRegex(names);
  if (!re) return <>{text}</>;
  // Splitting on a pattern with one group puts the names at the odd places.
  return <>{text.split(re).map((p, i) => (i % 2 ? <mark key={i}>{p}</mark> : <span key={i}>{p}</span>))}</>;
}

function metaLine(m: Meta) {
  const bits = [m.app ?? "Meeting"];
  if (m.durationSeconds) bits.push(`${Math.max(1, Math.round(m.durationSeconds / 60))} min`);
  const langs = m.languages ? Array.from(new Set(Object.values(m.languages))).map((l) => languageName(l)) : [];
  if (langs.length) bits.push(langs.join(" + "));
  return bits.join(" · ");
}

export function Main() {
  const [state, setState] = useState<AppState | null>(null);
  const [meetings, setMeetings] = useState<Meta[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [view, setView] = useState<"meetings" | "settings">("meetings");
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<Record<string, string> | null>(null);
  const [progress, setProgress] = useState<Record<string, { stage: string; percent: number }>>({});
  const [recError, setRecError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setState(await api.getState());
    setMeetings(await api.listMeetings());
  }, []);
  useEffect(() => { refresh(); }, [refresh]);
  useEvent("meetings:changed", () => refresh());
  useEvent("settings:changed", () => refresh());
  // Show the new recording as soon as it starts, wherever it was started from (menu bar, prompt or here).
  useEvent<{ recording: boolean; id?: string }>("recording:state", (e) => { if (e.recording && e.id) { setView("meetings"); setSelected(e.id); } refresh(); });
  useEvent<{ message: string }>("recording:error", (e) => setRecError(e.message));
  useEvent<{ message: string | null }>("recording:problem", (e) => setRecError(e.message));
  useEvent<{ id: string; stage: string; percent: number }>("pipeline:progress", (p) => setProgress((x) => ({ ...x, [p.id]: { stage: p.stage, percent: p.percent } })));
  useEvent<{ id: string }>("open:meeting", (e) => { setView("meetings"); setSelected(e.id); });

  useEffect(() => {
    if (!query.trim()) { setHits(null); return; }
    const t = setTimeout(async () => {
      const r = await api.searchMeetings(query);
      setHits(Object.fromEntries(r.map((x) => [x.id, x.snippet])));
    }, 200);
    return () => clearTimeout(t);
  }, [query]);

  useEffect(() => { if (!selected && meetings.length) setSelected(meetings[0].id); }, [meetings, selected]);

  if (!state) return <div className="empty"><p>Loading…</p></div>;
  if (!state.settings.onboarded) return <><div className="dragbar" data-tauri-drag-region /><Onboarding state={state} onDone={refresh} /></>;

  const shown = hits ? meetings.filter((m) => m.id in hits) : meetings;
  const groups: [string, Meta[]][] = [];
  for (const m of shown) {
    const l = dayLabel(m.startedAt);
    const g = groups.find((x) => x[0] === l);
    if (g) g[1].push(m); else groups.push([l, [m]]);
  }
  const current = meetings.find((m) => m.id === selected) ?? null;

  return (
    <>
      <div className="dragbar" data-tauri-drag-region />
      <div className={`app${view === "settings" || !current ? " two" : ""}`}>
        <aside className="side">
          <div className="sidehead">
            <div className="brand">MINUTES</div>
            <button className={`recbtn${state.recording ? " on" : ""}`} disabled={state.starting} aria-busy={state.starting}
              onClick={() => (state.recording ? api.stopRecording() : api.startRecording().catch((e) => setRecError(String(e))))}>
              <i />{state.starting ? "Starting…" : state.recording ? "Stop" : "Record"}
            </button>
          </div>
          <label className="search"><svg className="ic" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round"><circle cx="11" cy="11" r="6" /><path d="M20 20l-4-4" /></svg>
            <input placeholder="Search all meetings" value={query} onChange={(e) => setQuery(e.target.value)} aria-label="Search all meetings" /></label>
          <div className="scroll">
            {groups.map(([label, ms]) => (
              <div key={label}>
                <h2 className="grp">{label}</h2>
                {ms.map((m) => (
                  <button key={m.id} className={`m${m.id === selected && view === "meetings" ? " on" : ""}`} onClick={() => { setSelected(m.id); setView("meetings"); }}>
                    <b>{m.title}{m.status === "recording" && <span className="recdot" aria-label="Recording" />}</b>
                    <small>{timeLabel(m.startedAt)} · {m.status === "ready" ? metaLine(m) : m.status === "processing" ? "Transcribing…" : m.status === "failed" ? "Failed" : "Recording"}</small>
                    {hits && hits[m.id] && <small style={{ display: "block", marginTop: 2 }}>“{hits[m.id].slice(0, 60)}”</small>}
                  </button>
                ))}
              </div>
            ))}
            {!groups.length && <p className="hint" style={{ margin: "16px 8px", color: "var(--shell-muted)" }}>{query ? "No meetings match your search." : "No meetings yet."}</p>}
          </div>
          <div className="sidefoot"><button className={`m ghost${view === "settings" ? " on" : ""}`} onClick={() => setView("settings")}>
            <svg className="ic" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round"><circle cx="12" cy="12" r="3" /><path d="M12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M19 5l-2 2M7 17l-2 2" /></svg><span>Settings</span></button></div>
        </aside>
        {recError && <div className="err" style={{ position: "fixed", top: 46, right: 24, zIndex: 20, maxWidth: 420 }} role="alert">{recError} <button className="btn ghostb" style={{ marginTop: 8 }} onClick={() => setRecError(null)}>Dismiss</button></div>}
        {view === "settings" ? <SettingsPane state={state} refresh={refresh} />
          : !current ? <main className="centre"><div className="empty big"><h2>Your meetings will show up here</h2><p>Join a Zoom, Teams, Meet or Slack call. Minutes asks once, then writes the transcript when it ends. You can also press Record to start one yourself.</p>
              {state.recording
                ? <button className="btn" onClick={() => api.stopRecording()}>Stop the recording</button>
                : <button className="btn" disabled={state.starting} onClick={() => api.startRecording().catch((e) => setRecError(String(e)))}>{state.starting ? "Starting…" : "Start a recording"}</button>}</div></main>
          : <MeetingPane key={current.id} meta={current} settings={state.settings} progress={progress[current.id]} onDeleted={() => { setSelected(null); refresh(); }} />}
      </div>
    </>
  );
}

function MeetingPane({ meta, settings, progress, onDeleted }: { meta: Meta; settings: Settings; progress?: { stage: string; percent: number }; onDeleted: () => void }) {
  const [data, setData] = useState<MeetingData | null>(null);
  const [tab, setTab] = useState<"transcript" | "mentions">("transcript");
  const [confirm, setConfirm] = useState(false);
  const [copied, setCopied] = useState(false);
  const [retryError, setRetryError] = useState<string | null>(null);
  // The speaker being renamed, and which line its editor opens under.
  const [editing, setEditing] = useState<{ speaker: string; block: number } | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [title, setTitle] = useState(meta.title);
  const lineRefs = useRef<Record<number, HTMLDivElement | null>>({});
  const audioRef = useRef<HTMLAudioElement>(null);
  const [playing, setPlaying] = useState(false);
  const [now, setNow] = useState(0);
  const [duration, setDuration] = useState(0);
  const [rate, setRate] = useState(1);
  const [audioError, setAudioError] = useState(false);
  const names = useMemo(() => [...settings.aliases, settings.name].filter(Boolean), [settings]);

  useEffect(() => { setTitle(meta.title); }, [meta.title]);
  // Load the transcript again whenever this meeting changes, for example after a speaker was renamed.
  const [version, setVersion] = useState(0);
  useEvent<{ id?: string }>("meetings:changed", (e) => { if (!e.id || e.id === meta.id) setVersion((v) => v + 1); });
  useEffect(() => {
    let live = true;
    if (meta.status === "ready" || meta.status === "failed") api.getMeeting(meta.id).then((d) => { if (live) setData(d); }).catch(() => {});
    return () => { live = false; };
  }, [meta.id, meta.status, version]);

  const hasOriginal = !!data?.segmentsOrig?.length;
  const [original, setOriginal] = useState(false);
  const segs: Segment[] = useMemo(() => (original && hasOriginal ? data?.segmentsOrig : data?.segmentsEn) ?? [], [data, original, hasOriginal]);
  // Each speaker's consecutive lines shown together as one turn.
  const blocks = useMemo(() => groupTurns(segs), [segs]);
  const speakers = useMemo(() => Array.from(new Set(segs.filter((x) => !x.me).map((x) => x.speaker))), [segs]);
  const blockOf = useMemo(() => { const m: Record<number, number> = {}; blocks.forEach((b, bi) => b.parts.forEach((p) => { m[p.i] = bi; })); return m; }, [blocks]);
  // Mentions always come from the English text: names are often spelled differently in the original.
  const mentions = useMemo(() => groupTurns(data?.segmentsEn ?? []).map((b, bi) => ({ b, bi })).filter((x) => x.b.mention), [data]);
  const audioSrc = data?.audioPath ? convertFileSrc(data.audioPath) : null;
  // The line being played right now.
  const activeIdx = playing || now > 0 ? segs.reduce((acc, s, i) => (s.start <= now + 0.15 ? i : acc), -1) : -1;

  useEffect(() => {
    if (!playing || activeIdx < 0) return;
    const el = lineRefs.current[blockOf[activeIdx] ?? -1];
    if (el) {
      const r = el.getBoundingClientRect();
      if (r.top < 150 || r.bottom > window.innerHeight - 110) el.scrollIntoView({ behavior: "smooth", block: "center" });
    }
  }, [activeIdx, playing, blockOf]);

  const playFrom = (t: number) => {
    const a = audioRef.current;
    if (!a) return;
    a.currentTime = Math.max(0, t - 0.2);
    a.play().catch(() => setAudioError(true));
  };
  const toggle = () => { const a = audioRef.current; if (!a) return; if (a.paused) a.play().catch(() => setAudioError(true)); else a.pause(); };
  const copyText = async () => {
    const t = blocks.map((b) => `${speakerName(b.parts[0].seg, settings.name)} (${fmtClock(b.start)}): ${b.parts.map((p) => p.seg.text.trim()).join(" ")}`).join("\n\n");
    try { await navigator.clipboard.writeText(t); setCopied(true); setTimeout(() => setCopied(false), 1500); } catch { /* ignore */ }
  };
  const jump = (i: number) => { setTab("transcript"); setTimeout(() => lineRefs.current[i]?.scrollIntoView({ behavior: "smooth", block: "center" }), 50); };
  const stamp = (t: number) => audioSrc
    ? <button className="t tbtn" title="Play from here" aria-label={`Play from ${fmtClock(t)}`} onClick={() => playFrom(t)}>{fmtClock(t)}</button>
    : <span className="t">{fmtClock(t)}</span>;

  return (
    <>
      <main className="centre">
        <div className="head">
          <div style={{ minWidth: 0 }}>
            <h1 className="sel"><input className="titleinput" value={title} aria-label="Meeting title" onChange={(e) => setTitle(e.target.value)} onBlur={() => title.trim() && title !== meta.title && api.renameMeeting(meta.id, title.trim())} />
              {meta.status === "recording" && <span className="rec"><i />Recording</span>}</h1>
            <p className="sub">{new Date(meta.startedAt).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })} · {metaLine(meta)}</p>
          </div>
        </div>
        <nav className="tabs" role="tablist">
          <button className={`tab${tab === "transcript" ? " on" : ""}`} onClick={() => setTab("transcript")}>Transcript</button>
          {hasOriginal && <div className="seg" role="group" aria-label="Transcript language" style={{ order: 1, marginLeft: "auto" }}>
            <button className={original ? "" : "on"} aria-pressed={!original} onClick={() => setOriginal(false)}>English</button>
            <button className={original ? "on" : ""} aria-pressed={original} onClick={() => setOriginal(true)}>Original</button></div>}
          <button className={`tab${tab === "mentions" ? " on" : ""}`} onClick={() => setTab("mentions")}>For you{mentions.length ? ` · ${mentions.length}` : ""}</button>
        </nav>
        {meta.status === "recording" && <div className="band" aria-hidden="true" />}
        <div className="scroll">
          {meta.status === "recording" && <div className="empty"><h2>Listening</h2><p>Your mic and the meeting audio are being captured on this Mac. The transcript appears when the meeting ends.</p><div className="btnrow"><button className="btn ghostb" onClick={() => api.stopRecording()}>Stop and transcribe</button></div></div>}
          {meta.status === "processing" && <div className="empty"><h2>Writing your transcript</h2><p>{progress?.stage ?? "Starting"}. You can keep using your Mac. This takes a few minutes for a long meeting.</p><div className="pb" style={{ maxWidth: 320 }}><i style={{ width: `${progress?.percent ?? 4}%` }} /></div></div>}
          {meta.status === "failed" && <div className="empty"><h2>This transcript could not be written</h2><div className="err">{retryError ?? meta.error ?? "Something went wrong."}</div>
            <div className="btnrow"><button className="btn" onClick={() => { setRetryError(null); api.retryMeeting(meta.id).catch((e) => setRetryError(String(e))); }}>Try again</button></div></div>}
          {meta.status === "ready" && tab === "transcript" && (
            <div className="read sel">
              {notice && <div className="notice" role="status">{notice}<button className="x" aria-label="Close" onClick={() => setNotice(null)}>×</button></div>}
              {blocks.map((b, bi) => (
                <div className="line" key={bi} ref={(el) => { lineRefs.current[bi] = el; }}>
                  {stamp(b.start)}
                  {b.me ? <span className="who me" title={speakerName(b.parts[0].seg, settings.name)}>{speakerName(b.parts[0].seg, settings.name)}</span>
                    : <button className={`who whobtn${speakerClass(b.speaker)}`} title={`${b.speaker}: click to rename`} aria-label={`Rename ${b.speaker}`}
                        onClick={() => { setNotice(null); setEditing(editing?.block === bi ? null : { speaker: b.speaker, block: bi }); }}>{b.speaker}</button>}
                  <p dir="auto">{b.mention && <span className="med" title="You were mentioned" />}
                    {b.parts.map((p, k) => (
                      <span key={p.i}>{k > 0 ? " " : ""}{audioSrc
                        ? <span role="button" tabIndex={0} className={`part play${p.i === activeIdx ? " now" : ""}`} title={`Play from ${fmtClock(p.seg.start)}`}
                            onClick={() => playFrom(p.seg.start)} onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); playFrom(p.seg.start); } }}>
                            <Highlight text={p.seg.text.trim()} names={names} /></span>
                        : <span className={`part${p.i === activeIdx ? " now" : ""}`}><Highlight text={p.seg.text.trim()} names={names} /></span>}</span>))}</p>
                  {editing?.block === bi && <SpeakerEditor meetingId={meta.id} speaker={editing.speaker} others={speakers.filter((x) => x !== editing.speaker)}
                    onClose={(msg) => { setEditing(null); if (msg) setNotice(msg); }} />}
                </div>))}
              {!segs.length && <p className="hint">No speech was found in this recording.</p>}
              {segs.length > 0 && meta.micSilent && <p className="hint">Nothing was heard from your microphone in this meeting. If you did speak, check which microphone is selected in System Settings, Sound.</p>}
            </div>)}
          {meta.status === "ready" && tab === "mentions" && (
            <div className="read sel">
              <h2>Where you were mentioned</h2>
              {mentions.length ? mentions.map(({ b, bi }) => (
                <div className="mentionrow" key={bi} onClick={() => { setOriginal(false); jump(bi); }}><b>{speakerName(b.parts[0].seg, settings.name)} · {fmtClock(b.start)}</b><small>{b.parts.filter((p) => p.seg.mention).map((p) => p.seg.text.trim()).join(" … ")}</small></div>))
                : <p className="hint">No one said {names.length ? names.join(", ") : "your name"} in this meeting. Add more spellings in Settings if people pronounce it differently.</p>}
              <p className="note2" style={{ marginTop: 20 }}>Action items and summaries are planned for a later version.</p>
            </div>)}
        </div>
        {audioSrc && meta.status === "ready" && (
          <div className="player" role="region" aria-label="Meeting audio">
            <audio ref={audioRef} src={audioSrc} preload="metadata"
              onPlay={() => setPlaying(true)} onPause={() => setPlaying(false)} onEnded={() => setPlaying(false)}
              onTimeUpdate={(e) => setNow(e.currentTarget.currentTime)} onLoadedMetadata={(e) => setDuration(e.currentTarget.duration)}
              onError={() => setAudioError(true)} />
            <button className="pbtn" onClick={toggle} aria-label={playing ? "Pause" : "Play"}>
              {playing ? <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><rect x="6" y="5" width="4" height="14" rx="1" /><rect x="14" y="5" width="4" height="14" rx="1" /></svg>
                : <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M8 5v14l11-7z" /></svg>}
            </button>
            <span className="ptime">{fmtClock(now)}</span>
            <input className="pseek" type="range" min={0} max={Math.max(1, duration)} step={0.1} value={Math.min(now, duration || now)} aria-label="Seek"
              onChange={(e) => { const a = audioRef.current; if (a) { a.currentTime = Number(e.target.value); setNow(a.currentTime); } }} />
            <span className="ptime">{fmtClock(duration)}</span>
            <button className="prate" onClick={() => { const r = rate === 1 ? 1.5 : rate === 1.5 ? 2 : 1; setRate(r); if (audioRef.current) audioRef.current.playbackRate = r; }} aria-label="Playback speed">{rate}x</button>
            {audioError && <span className="hint" role="alert">Could not play the audio.</span>}
          </div>)}
      </main>
      <aside className="right">
        <h2 className="grp">Mentions</h2>
        {mentions.length ? mentions.slice(0, 6).map(({ b, bi }) => (<div className="mentionrow" key={bi} onClick={() => { setOriginal(false); jump(bi); }}><b>{fmtClock(b.start)} {speakerName(b.parts[0].seg, settings.name)}</b><small>{b.parts.filter((p) => p.seg.mention).map((p) => p.seg.text.trim()).join(" … ").slice(0, 90)}</small></div>)) : <p className="hint">{meta.status === "ready" ? "None in this meeting." : "Shown after the meeting."}</p>}
        <h2 className="grp" style={{ marginTop: 18 }}>Details</h2>
        <div className="kvrow"><span>Spoken</span><b>{meta.languages ? Array.from(new Set(Object.values(meta.languages))).map((l) => languageName(l)).join(", ") : "–"}</b></div>
        <div className="kvrow"><span>Length</span><b>{meta.durationSeconds ? fmtClock(meta.durationSeconds) : "–"}</b></div>
        <div className="kvrow"><span>Stored</span><b>On this Mac</b></div>
        {meta.status === "ready" && <div className="btnrow" style={{ flexWrap: "wrap" }}>
          <button className="btn ghostb" onClick={copyText}>{copied ? "Copied" : "Copy text"}</button>
          {data && <button className="btn ghostb" onClick={() => api.revealFolder(data.folder)}>Show in Finder</button>}
        </div>}
        <div className="danger">
          {confirm ? <div><p className="hint" style={{ marginBottom: 8 }}>Delete this transcript and its audio from your Mac? This cannot be undone.</p>
            <div className="btnrow"><button className="btn danger-b" style={{ marginTop: 0 }} onClick={async () => { await api.deleteMeeting(meta.id); onDeleted(); }}>Delete</button><button className="btn ghostb" style={{ marginTop: 0 }} onClick={() => setConfirm(false)}>Keep</button></div></div>
            : <button className="del" onClick={() => setConfirm(true)}>Delete meeting</button>}
        </div>
      </aside>
    </>
  );
}

/** People Minutes recognises by voice. Added by renaming a speaker in a transcript. */
function PeopleList() {
  const [people, setPeople] = useState<Person[] | null>(null);
  const [edit, setEdit] = useState<{ id: string; name: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(() => { api.listPeople().then(setPeople).catch(() => setPeople([])); }, []);
  useEffect(load, [load]);
  useEvent("people:changed", load);
  if (!people) return null;
  const rename = async () => {
    if (!edit) return;
    try { await api.renamePerson(edit.id, edit.name); setEdit(null); setError(null); } catch (e) { setError(String(e)); }
  };
  return (
    <div className="srow" style={{ display: "block" }}>
      <small style={{ display: "block", color: "var(--muted)", marginBottom: 8 }}>
        Click a speaker's name in a transcript to tell Minutes who it is. Their name then appears automatically in later meetings.
        Only a voice fingerprint is kept, not a recording. A new name only applies to future meetings.</small>
      {people.length === 0 && <p className="hint">No one yet.</p>}
      {people.map((p) => (
        <div className="person" key={p.id}>
          {edit?.id === p.id
            ? <form style={{ display: "flex", gap: 8, flex: 1 }} onSubmit={(e) => { e.preventDefault(); rename(); }}>
                <input className="input" autoFocus aria-label={`New name for ${p.name}`} value={edit.name} onChange={(e) => setEdit({ id: p.id, name: e.target.value })} onKeyDown={(e) => { if (e.key === "Escape") setEdit(null); }} />
                <button className="btn" style={{ marginTop: 0 }} type="submit" disabled={!edit.name.trim()}>Save</button>
                <button className="btn ghostb" style={{ marginTop: 0 }} type="button" onClick={() => setEdit(null)}>Cancel</button></form>
            : <><div style={{ flex: 1 }}><b>{p.name}</b><small> · learned from {p.count} {p.count === 1 ? "meeting" : "meetings"}</small></div>
                <button className="btn ghostb" style={{ marginTop: 0 }} onClick={() => { setError(null); setEdit({ id: p.id, name: p.name }); }}>Rename</button>
                <button className="btn ghostb" style={{ marginTop: 0 }} onClick={() => api.forgetPerson(p.id)}>Forget</button></>}
        </div>))}
      {error && <div className="err" role="alert">{error}</div>}
    </div>);
}

function SettingsPane({ state, refresh }: { state: AppState; refresh: () => void }) {
  const s = state.settings;
  const [name, setName] = useState(s.name);
  const [aliases, setAliases] = useState(s.aliases.join(", "));
  // Show the saved name again whenever the settings change.
  useEffect(() => { setName(s.name); setAliases(s.aliases.join(", ")); }, [s.name, s.aliases.join(",")]);
  const [nameSaved, setNameSaved] = useState(false);
  const [importPath, setImportPath] = useState("");
  const [msg, setMsg] = useState("");
  const [modelMsg, setModelMsg] = useState<{ text: string; error?: boolean } | null>(null);
  useEvent<Progress>("models:progress", (p) => {
    if (p.error) setModelMsg({ text: p.error, error: true });
    else if (p.done) { setModelMsg({ text: "Downloaded. Minutes uses this profile from now on." }); refresh(); }
    else if (p.verifying) setModelMsg({ text: "Checking the download…" });
    else if (p.total) setModelMsg({ text: `Downloading: ${fmtBytes(p.downloaded ?? 0)} of ${fmtBytes(p.total)}. Until it is ready, Minutes keeps using the model it has.` });
  });
  const getModels = (p: string) => { setModelMsg({ text: "Starting the download…" }); api.downloadProfile(p).catch((e) => setModelMsg({ text: String(e), error: true })); };
  const save = async (patch: Partial<Settings>) => { await api.saveSettings({ ...s, ...patch }); refresh(); };
  const sw = (on: boolean, onChange: (v: boolean) => void, label: string) => (
    <button role="switch" aria-checked={on} aria-label={label} className={`sw${on ? " on" : ""}`} onClick={() => onChange(!on)}><i /></button>);
  const remembered = Object.entries(s.remembered);

  return (
    <main className="centre">
      <div className="head"><div><h1>Settings</h1><p className="sub">Minutes {state.version} · everything stays on this Mac</p></div></div>
      <div className="scroll"><div className="read set sel">
        <h2>Meetings</h2>
        <div className="srow"><div><b>Ask before transcribing</b><small>{s.askBefore ? "Minutes asks when a meeting starts." : "Minutes records every meeting it detects without asking, except apps you set to never."}</small></div>{sw(s.askBefore, (v) => save({ askBefore: v }), "Ask before transcribing")}</div>
        <div className="srow"><div><b>Detect meetings</b><small>Watch for Zoom, Teams, Slack, Meet and other calls.</small></div>{sw(!s.detectPaused, (v) => save({ detectPaused: !v }), "Detect meetings")}</div>
        <div className="srow"><div><b>Open at login</b><small>Start Minutes in the menu bar when you turn on your Mac.</small></div>{sw(s.launchAtLogin, (v) => save({ launchAtLogin: v }), "Open at login")}</div>
        <div className="srow"><div><b>Hide Minutes from screen sharing</b><small>Keeps the Minutes window, prompts and recording pill out of screen shares and screenshots where macOS allows it. The menu bar icon and macOS's own microphone and recording indicators cannot be hidden.</small></div>{sw(s.hideFromScreenShare, (v) => save({ hideFromScreenShare: v }), "Hide Minutes from screen sharing")}</div>
        <div className="srow"><div><b>Remembered apps</b><small>{remembered.length ? remembered.map(([a, c]) => `${a}: ${c === "always" ? "always" : "never"}`).join(" · ") : "No apps remembered yet."}</small></div>
          {remembered.length > 0 && <button className="btn ghostb" style={{ marginTop: 0 }} onClick={() => save({ remembered: {} })}>Forget all</button>}</div>
        <h2>Your name</h2>
        <div className="srow" style={{ display: "block" }}>
          {!s.name.trim() && <div className="err" role="alert">No name is saved yet. Your own lines show as "You" and mentions are not marked until you add it.</div>}
          <label className="fld"><span>Name</span><input className="input" value={name} onChange={(e) => setName(e.target.value)} /></label>
          <label className="fld"><span>Other spellings, separated by commas</span><input className="input" value={aliases} onChange={(e) => setAliases(e.target.value)} /></label>
          <button className="btn" style={{ marginTop: 0 }} disabled={!name.trim()} onClick={async () => { await save({ name: name.trim(), aliases: aliases.split(LIST_SEPARATORS).map((a) => a.trim()).filter(Boolean) }); setNameSaved(true); setTimeout(() => setNameSaved(false), 2000); }}>{nameSaved ? "Saved" : "Save name"}</button>
        </div>
        <h2>Your voice</h2>
        <div className="srow" style={{ display: "block" }}>
          <VoiceSample status={state.voice} onSaved={refresh} />
        </div>
        <div className="srow"><div><b>Echo cancellation</b><small>Removes the other speakers' voices that come out of your Mac's speakers before they reach your microphone. Turn it off only if your meeting app's audio sounds wrong while Minutes is recording.</small></div>{sw(s.echoCancellation, (v) => save({ echoCancellation: v }), "Echo cancellation")}</div>
        <h2>People</h2>
        <PeopleList />
        <h2>Models</h2>
        <div className="srow"><div><b>Profile: {s.profile[0].toUpperCase() + s.profile.slice(1)}</b><small>{state.models.files.map((f) => `${f.label}${f.installed ? "" : " (not downloaded)"}`).join(" · ")}</small></div></div>
        <div className="btnrow" style={{ flexWrap: "wrap", gap: 8 }}>
          {["quality", "balanced", "lite"].map((p) => (<button key={p} className={`btn${p === s.profile ? "" : " ghostb"}`} style={{ marginTop: 6 }} onClick={async () => { await save({ profile: p }); const st = await api.modelStatus(p); if (!st.ready) getModels(p); else { api.cancelDownload(); setModelMsg(null); } }}>{p[0].toUpperCase() + p.slice(1)}</button>))}
        </div>
        {modelMsg && (modelMsg.error
          ? <div className="err" role="alert" style={{ marginTop: 8 }}>{modelMsg.text} <button className="btn ghostb" style={{ marginTop: 8 }} onClick={() => getModels(s.profile)}>Try again</button></div>
          : <p className="hint" role="status" style={{ marginTop: 8 }}>{modelMsg.text}</p>)}
        <h2>Storage</h2>
        <div className="srow"><div><b>Transcript folder</b><small className="sel">{state.transcriptsDir}</small></div><button className="btn ghostb" style={{ marginTop: 0 }} onClick={() => api.revealFolder(state.transcriptsDir)}>Show in Finder</button></div>
        <h2>Advanced</h2>
        <div className="srow" style={{ display: "block" }}>
          <b>Transcribe an existing recording</b><small style={{ display: "block", color: "var(--muted)", marginBottom: 8 }}>Paste the path of an audio file, such as .m4a, .mp3 or .wav.</small>
          <div style={{ display: "flex", gap: 8 }}><input className="input" value={importPath} onChange={(e) => setImportPath(e.target.value)} placeholder="/Users/you/Downloads/call.m4a" />
            <button className="btn ghostb" style={{ marginTop: 0 }} onClick={async () => { try { await api.importWav(importPath.trim()); setMsg("Transcribing the recording…"); setImportPath(""); } catch (e) { setMsg(String(e)); } }}>Transcribe</button></div>
          {msg && <p className="hint" role="status" style={{ marginTop: 8 }}>{msg}</p>}
        </div>
      </div></div>
    </main>
  );
}
