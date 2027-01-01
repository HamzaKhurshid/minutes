import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { LogicalSize } from "@tauri-apps/api/dpi";
import { api, fmtClock, useEvent } from "./api";

const q = new URLSearchParams(location.search);

/** Sizes the popover window to exactly fit its card, so nothing is ever clipped or floating in empty space. */
function useFitWindow(width: number) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const fit = () => { getCurrentWindow().setSize(new LogicalSize(width, Math.ceil(el.getBoundingClientRect().height))).catch(() => {}); };
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    return () => ro.disconnect();
  }, [width]);
  return ref;
}

const MicIcon = () => (
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="M12 3a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3z" /><path d="M19 11a7 7 0 0 1-14 0M12 18v3" />
  </svg>
);
const CheckIcon = () => (
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="M5 12l5 5L20 7" /></svg>
);

export function Prompt() {
  const app = q.get("app") ?? "Meeting";
  const [remember, setRemember] = useState(false);
  const done = useRef(false);
  const card = useFitWindow(300);
  const answer = (accept: boolean) => {
    if (done.current) return;
    done.current = true;
    api.promptAnswer(accept, remember && true).catch(() => getCurrentWindow().close());
  };
  useEffect(() => {
    const t = setTimeout(() => answer(false), 15000);
    return () => clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  return (
    <div className="pop">
      <div className="prompt" ref={card} role="dialog" aria-label="Transcribe this meeting?" data-tauri-drag-region>
        <div className="ph"><MicIcon /><span>{app} meeting detected</span></div>
        <p><b>Transcribe this one?</b></p>
        <div className="btnrow">
          <button className="btn" onClick={() => answer(true)}>Transcribe</button>
          <button className="btn ghostb" onClick={() => answer(false)}>Skip</button>
        </div>
        <label className="remember"><input type="checkbox" checked={remember} onChange={(e) => setRemember(e.target.checked)} /> Remember for {app.split(" (")[0]}</label>
      </div>
    </div>
  );
}

/** Height of a level bar. Speech is far from linear in loudness, so the root makes quiet speech visible too. */
const bar = (v: number) => `${Math.round(Math.min(1, Math.sqrt(Math.max(0, v - 0.0003)) * 4) * 100)}%`;

export function Pill() {
  const [secs, setSecs] = useState(0);
  const [busy, setBusy] = useState(false);
  const [level, setLevel] = useState({ mic: 0, system: 0 });
  useEvent<{ mic: number; system: number }>("recording:level", setLevel);
  useEffect(() => {
    const t0 = Date.now();
    const t = setInterval(() => setSecs((Date.now() - t0) / 1000), 500);
    return () => clearInterval(t);
  }, []);
  return (
    <div className="pillwrap" data-tauri-drag-region>
      <div className="pill" data-tauri-drag-region>
        <span className="pd" aria-hidden="true" />
        <span className="pt" data-tauri-drag-region>{fmtClock(secs)}</span>
        <span className="lv" role="img" aria-label="Sound levels" data-tauri-drag-region><i title="Your microphone" style={{ height: bar(level.mic) }} /><i title="The meeting" style={{ height: bar(level.system) }} /></span>
        <button className="stopb" disabled={busy} onClick={() => { setBusy(true); api.stopRecording(); }} aria-label="Stop recording">Stop</button>
      </div>
    </div>
  );
}

export function Notice() {
  const id = q.get("id") ?? "";
  const title = q.get("title") ?? "Meeting";
  const kind = q.get("kind") ?? "ready";
  const mentions = Number(q.get("mentions") ?? 0);
  const card = useFitWindow(300);
  useEffect(() => {
    // A failure stays a little longer, so it is not missed.
    const t = setTimeout(() => getCurrentWindow().close(), kind === "failed" ? 30000 : 12000);
    return () => clearTimeout(t);
  }, [kind]);
  const head = kind === "failed" ? "Transcript failed" : kind === "empty" ? "No speech found" : "Transcript ready";
  const detail = kind === "failed" ? q.get("message") || "Something went wrong."
    : kind === "empty" ? "Nothing was said in this recording, or it was too quiet to hear."
    : mentions > 0 ? `You were mentioned ${mentions} ${mentions === 1 ? "time" : "times"}` : "No mentions of you";
  return (
    <div className="pop">
      <div className="notice" ref={card} role={kind === "failed" ? "alert" : "status"}>
        <div className={`ph${kind === "ready" ? " ok" : ""}`}>{kind === "ready" ? <CheckIcon /> : <MicIcon />}<span>{head}</span></div>
        <p><b>{title}</b></p>
        <small>{detail}</small>
        <div className="btnrow"><button className="btn" onClick={() => api.openMain(id)}>Open</button></div>
      </div>
    </div>
  );
}

/** Something about the running recording that needs your attention. Stays until you close it. */
export function Alert() {
  const [msg, setMsg] = useState({ message: q.get("message") ?? "", stop: q.get("stop") === "1" });
  const card = useFitWindow(300);
  useEvent<{ message: string; stop: boolean }>("alert:message", setMsg);
  const close = () => { getCurrentWindow().close(); };
  return (
    <div className="pop">
      <div className="prompt" ref={card} role="alert">
        <div className="ph"><MicIcon /><span>Recording</span></div>
        <p>{msg.message}</p>
        <div className="btnrow">
          {msg.stop && <button className="btn" onClick={() => api.stopRecording().finally(close)}>Stop</button>}
          <button className="btn ghostb" onClick={close}>{msg.stop ? "Keep recording" : "OK"}</button>
        </div>
      </div>
    </div>
  );
}
