import { useEffect, useState } from "react";
import { api, fmtBytes, useEvent, type AppState, type Perm, type Progress, type SystemInfo, LIST_SEPARATORS } from "./api";
import { VoiceSample } from "./VoiceSample";

const Ic = ({ d }: { d: string }) => (
  <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={d} /></svg>
);
const MIC = "M12 3a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3zM19 11a7 7 0 0 1-14 0M12 18v3";
const SCREEN = "M3 6a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM8 20h8M12 16v4";
const LOCK = "M5 11h14v9H5zM8 11V8a4 4 0 0 1 8 0v3";

const STEPS = ["Permissions", "Your name", "Your voice", "Profile", "Setup"];
const PROFILES = [
  { id: "quality", name: "Quality", size: "about 3.1 GB", desc: "Best accuracy in every language and the cleanest English. Slower to process." },
  { id: "balanced", name: "Balanced", size: "about 1.6 GB", desc: "Good accuracy and faster. Names and rare words are a little rougher." },
  { id: "lite", name: "Lite", size: "about 0.5 GB", desc: "Smallest and quickest. Lower accuracy, mainly for Macs with little memory." },
];

function recommend(info: SystemInfo | null) {
  if (!info) return "quality";
  if (info.ramGb >= 16) return "quality";
  if (info.ramGb >= 8) return "balanced";
  return "lite";
}

export function Onboarding({ state, onDone }: { state: AppState; onDone: () => void }) {
  const [step, setStep] = useState(0);
  const [perm, setPerm] = useState<Perm>({});
  const [micBusy, setMicBusy] = useState(false);
  const [sysBusy, setSysBusy] = useState(false);
  const [sysTried, setSysTried] = useState(false);
  const mic = perm.mic === "granted" ? "ok" : micBusy ? "busy" : perm.mic === "denied" ? "fail" : "idle";
  const sys = perm.screen ? "ok" : sysBusy ? "busy" : sysTried ? "fail" : "idle";
  const [name, setName] = useState(state.settings.name);
  const [aliases, setAliases] = useState<string[]>(state.settings.aliases);
  const [alias, setAlias] = useState("");
  const [info, setInfo] = useState<SystemInfo | null>(null);
  const [profile, setProfile] = useState(state.settings.profile || "quality");
  const [prog, setProg] = useState<Progress | null>(null);
  const [ready, setReady] = useState(false);
  const [voice, setVoice] = useState(state.voice);

  useEffect(() => { api.systemInfo().then((i) => { setInfo(i); setProfile(recommend(i)); }).catch(() => {}); }, []);
  useEvent<Progress>("models:progress", (p) => { setProg(p); if (p.done) setReady(true); });

  // Check the permissions when this screen opens and keep checking, so the buttons update as soon as you
  // switch something on in System Settings.
  useEffect(() => {
    if (step !== 0) return;
    let live = true;
    const poll = () => api.permissionStatus().then((p) => { if (live && p.mic) setPerm(p); }).catch(() => {});
    poll();
    const t = setInterval(poll, 2000);
    return () => { live = false; clearInterval(t); };
  }, [step]);

  const ask = async (kind: "mic" | "system") => {
    if (kind === "mic") setMicBusy(true); else setSysBusy(true);
    try {
      const r = await api.requestPermission(kind);
      if (r.mic) setPerm(r);
    } finally {
      if (kind === "mic") setMicBusy(false); else { setSysBusy(false); setSysTried(true); }
    }
  };

  const persist = async (patch: Partial<typeof state.settings>) => api.saveSettings({ ...state.settings, name: name.trim(), aliases, profile, ...patch });

  const startSetup = async () => {
    await persist({ profile });
    const st = await api.modelStatus(profile);
    if (st.ready) { setReady(true); setStep(4); return; }
    setStep(4);
    setProg({ downloaded: 0, total: st.files.reduce((a, f) => a + (f.installed ? 0 : f.size), 0) });
    api.downloadProfile(profile);
  };

  const finish = async () => { await persist({ onboarded: true, profile }); onDone(); };

  const recommended = recommend(info);
  const pct = prog?.total ? Math.min(100, Math.round(((prog.downloaded ?? 0) / prog.total) * 100)) : 0;
  const eta = prog?.etaSeconds ? (prog.etaSeconds > 90 ? `${Math.round(prog.etaSeconds / 60)} min left` : `${prog.etaSeconds} s left`) : "";

  return (
    <div className="ow2">
      <aside className="orail" style={{ paddingTop: 56 }}>
        <div className="brand" style={{ marginLeft: 0 }}>MINUTES</div>
        <ol>
          {STEPS.map((s, i) => (
            <li key={s} className={i === step ? "on" : i < step ? "past" : ""}><span>{i + 1}</span>{s}</li>
          ))}
        </ol>
        <p className="lock"><Ic d={LOCK} />Everything stays on this Mac.</p>
      </aside>
      <section className="obody" style={{ paddingTop: 56 }}>
        {step === 0 && (<>
          <h1>Let Minutes hear your meetings</h1>
          <p className="lede">Minutes records the meeting audio and your microphone on this Mac. No meeting bot joins your calls, and nothing leaves your computer.</p>
          <div className="perm"><span className="pi"><Ic d={MIC} /></span><div><b>Microphone</b><small>So your own voice is captured.</small></div>
            {mic === "ok" ? <span className="status ok">Allowed</span> : <button className="btn" disabled={mic === "busy"} onClick={() => ask("mic")}>{mic === "busy" ? "Waiting for macOS…" : "Allow"}</button>}</div>
          {mic === "fail" && <div className="err">Microphone access is turned off. Turn on Minutes under Microphone in System Settings. <div className="btnrow"><button className="btn ghostb" style={{ marginTop: 8 }} onClick={() => api.openPrivacy("mic")}>Open System Settings</button></div></div>}
          <div className="perm"><span className="pi"><Ic d={SCREEN} /></span><div><b>System audio</b><small>So everyone else in the meeting is captured. macOS calls this Screen and System Audio Recording. Minutes records sound only, not your screen.</small></div>
            {sys === "ok" ? <span className="status ok">Allowed</span> : <button className="btn" disabled={sys === "busy"} onClick={() => ask("system")}>{sys === "busy" ? "Waiting for macOS…" : "Allow"}</button>}</div>
          {sys === "busy" && <p className="hint" style={{ margin: "0 0 10px 58px" }}>Asking macOS…</p>}
          {sys === "fail" && <div className="err"><b>Turn on Minutes</b> under <b>Screen and System Audio Recording</b> in System Settings. This page updates by itself when macOS confirms it.
            <p style={{ marginTop: 6 }}>If Minutes is <b>already switched on</b> there and this still says Allow, macOS needs Minutes to restart before it counts. Press <b>Restart Minutes</b>. Your setup progress is kept.</p>
            <div className="btnrow"><button className="btn ghostb" style={{ marginTop: 8 }} onClick={() => api.openPrivacy("system")}>Open System Settings</button><button className="btn" style={{ marginTop: 8 }} onClick={() => api.restartApp()}>Restart Minutes</button></div></div>}
          <div className="foot"><span className="hint">You can skip this now and allow it later in System Settings.</span><button className="btn" onClick={() => setStep(1)}>Continue</button></div>
        </>)}

        {step === 1 && (<>
          <h1>What should Minutes listen for?</h1>
          <p className="lede">When someone says your name, Minutes marks the line. Add every way people say or write it, including nicknames and spellings in other alphabets.</p>
          <label className="fld"><span>Your name</span><input className="input" value={name} onChange={(e) => setName(e.target.value)} placeholder="Type your name" autoFocus /></label>
          <label className="fld"><span>Other names and spellings</span>
            <div className="chips">
              {aliases.map((a) => (<i key={a} dir="auto">{a}<button aria-label={`Remove ${a}`} onClick={() => setAliases(aliases.filter((x) => x !== a))}>×</button></i>))}
            </div>
            <div style={{ display: "flex", gap: 8, marginTop: 10 }}>
              <input className="input" value={alias} onChange={(e) => setAlias(e.target.value)} placeholder="A nickname or another spelling, then press Add"
                onKeyDown={(e) => { if (e.key === "Enter" && alias.trim()) { setAliases([...aliases, alias.trim()]); setAlias(""); } }} />
              <button className="btn ghostb" style={{ marginTop: 0 }} onClick={() => { if (alias.trim()) { setAliases([...aliases, alias.trim()]); setAlias(""); } }}>Add</button>
            </div>
          </label>
          <div className="foot"><button className="btn ghostb" onClick={() => setStep(0)}>Back</button>
            <span style={{ display: "flex", gap: 12, alignItems: "center" }}>{!name.trim() && <span className="hint">Type your name to continue.</span>}
              <button className="btn" disabled={!name.trim()} onClick={async () => {
                // Keep a spelling that was typed but not added yet.
                const extra = alias.split(LIST_SEPARATORS).map((a) => a.trim()).filter((a) => a && !aliases.includes(a));
                const all = [...aliases, ...extra];
                if (extra.length) { setAliases(all); setAlias(""); }
                await persist({ name: name.trim(), aliases: all }); setStep(2);
              }}>Continue</button></span></div>
        </>)}

        {step === 2 && (<>
          <h1>Teach Minutes your voice</h1>
          <p className="lede">Read a short passage for 25 seconds. Minutes then puts your words under {name.trim() || "your name"} and keeps everyone else separate, even when the others come through your Mac's speakers. Only a voice fingerprint is kept, not the recording.</p>
          <VoiceSample compact status={voice} onSaved={() => setVoice({ enrolled: true, createdAt: new Date().toISOString() })} />
          <div className="foot"><button className="btn ghostb" onClick={() => setStep(1)}>Back</button>
            <span style={{ display: "flex", gap: 8 }}>{!voice.enrolled && <button className="btn ghostb" onClick={() => setStep(3)}>Skip for now</button>}
              <button className="btn" disabled={!voice.enrolled} onClick={() => setStep(3)}>Continue</button></span></div>
        </>)}

        {step === 3 && (<>
          <h1>Pick how Minutes works on your Mac</h1>
          <p className="lede">{info ? `We checked this Mac: ${info.chip}, ${info.ramGb} GB memory. The recommended profile is selected.` : "Checking this Mac…"} You can change it later in Settings.</p>
          {PROFILES.map((p) => (
            <button key={p.id} className={`prof${profile === p.id ? " on" : ""}`} onClick={() => setProfile(p.id)}>
              <span className="radio" />
              <div><b>{p.name}{p.id === recommended && <em className="recm">Recommended for this Mac</em>}</b><small>{p.desc}</small></div>
              <span className="sz">{p.size}</span>
            </button>
          ))}
          <div className="foot"><button className="btn ghostb" onClick={() => setStep(2)}>Back</button><button className="btn" onClick={startSetup}>Download and continue</button></div>
        </>)}

        {step === 4 && (<>
          <h1>{ready ? "Minutes is ready" : "Setting things up"}</h1>
          <p className="lede">{ready ? "The speech models are installed. Minutes will ask before it transcribes a meeting." : "Downloading the speech models once. You can leave this window open, and the download resumes if the connection drops."}</p>
          <div className="dl">
            <div className="dlh"><b>{ready ? "All models installed" : prog?.verifying ? "Checking the download" : (prog?.file ?? "Speech models")}</b>
              <span>{prog?.total ? `${fmtBytes(prog.downloaded ?? 0)} of ${fmtBytes(prog.total)}${eta ? " · " + eta : ""}` : ""}</span></div>
            <div className="pb"><i style={{ width: `${ready ? 100 : pct}%` }} /></div>
          </div>
          {prog?.error && <div className="err">{prog.error} <button className="btn ghostb" style={{ marginTop: 8 }} onClick={() => { setProg({ downloaded: 0, total: 1 }); api.downloadProfile(profile); }}>Try again</button></div>}
          <div className="foot"><button className="btn ghostb" onClick={() => { api.cancelDownload(); setStep(3); }}>{ready ? "Back" : "Cancel"}</button><button className="btn" disabled={!ready} onClick={finish}>Open Minutes</button></div>
        </>)}
      </section>
    </div>
  );
}
