import { useRef, useState } from "react";
import { api, useEvent, type VoiceProgress, type VoiceStatus } from "./api";

const PASSAGE = "Good morning, thanks for joining. Today I want to walk you through where the project stands, what we finished last week, and what still needs a decision from your side. If anything is unclear, stop me and ask. After that we can agree on the next steps and a date for the follow-up call.";

/** Records a 25-second voice sample so Minutes can tell your voice apart from the others on your microphone. */
export function VoiceSample({ status, onSaved, compact }: { status: VoiceStatus; onSaved: () => void; compact?: boolean }) {
  const [prog, setProg] = useState<VoiceProgress | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // The event listener is set up once, so it reads "busy" through a ref (a plain variable would stay false
  // forever and the screen would never leave "Getting ready").
  const busyRef = useRef(false);
  useEvent<VoiceProgress>("voice:progress", (p) => { if (busyRef.current) setProg(p); });

  const start = async () => {
    setError(null); setBusy(true); busyRef.current = true; setProg({ stage: "preparing" });
    try { await api.recordVoiceSample(); onSaved(); }
    catch (e) { setError(String(e)); }
    finally { busyRef.current = false; setBusy(false); setProg(null); }
  };

  const left = prog?.stage === "recording" && prog.total ? Math.max(0, Math.round(prog.total - (prog.elapsed ?? 0))) : null;
  const pct = prog?.stage === "recording" && prog.total ? Math.min(100, Math.round(((prog.elapsed ?? 0) / prog.total) * 100)) : prog?.stage === "saving" ? 100 : 0;

  return (
    <div>
      {!compact && <p className="hint" style={{ marginBottom: 10 }}>
        Minutes uses this to put your words under your name, even when the other people come through your Mac's speakers.
        Only a voice fingerprint is kept, not the recording.</p>}
      {busy ? (<>
        {prog?.stage !== "saving" && <div className="voicepassage" lang="en">{PASSAGE}</div>}
        <div className="dl" style={{ marginTop: 10 }}>
          <div className="dlh"><b>{prog?.stage === "preparing" ? "Getting ready… start reading when the bar starts moving" : prog?.stage === "saving" ? "Saving your voice…" : "Read the text above out loud, at your normal meeting volume"}</b>
            <span>{left !== null ? `${left} s left` : ""}</span></div>
          <div className="pb"><i style={{ width: `${pct}%` }} /></div>
        </div>
        <p className="hint" style={{ marginTop: 6 }}>Use the microphone you use in meetings (AirPods, headset or the Mac's own). You can also just talk about your work, in any language.</p>
      </>) : (
        <div className="btnrow" style={{ alignItems: "center", gap: 12 }}>
          <button className="btn" style={{ marginTop: 0 }} onClick={start}>{status.enrolled ? "Record again" : "Record my voice (25 s)"}</button>
          {status.enrolled && <span className="status ok">Voice saved{status.createdAt ? ` · ${new Date(status.createdAt).toLocaleDateString()}` : ""}</span>}
          {status.enrolled && !compact && <button className="btn ghostb" style={{ marginTop: 0 }} onClick={async () => { await api.forgetVoice(); onSaved(); }}>Forget my voice</button>}
        </div>
      )}
      {error && <div className="err" role="alert">{error}</div>}
    </div>
  );
}
