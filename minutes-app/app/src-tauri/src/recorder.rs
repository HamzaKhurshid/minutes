use crate::{pipeline, rescue, settings, store, util, windows};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct Recording {
    pub child: Child,
    pub id: String,
    pub dir: PathBuf,
    pub auto: bool,
    pub started: Instant,
    pub title: String,
    pub _awake: util::KeepAwake,
}

#[derive(Default)]
pub struct AppState {
    pub recording: std::sync::Mutex<Option<Recording>>,
    /// Stops the model download that is running. Every download gets a new one.
    pub cancel_download: std::sync::Mutex<Arc<AtomicBool>>,
    /// Held while models are downloaded, so two downloads never write the same file.
    pub downloading: Arc<std::sync::Mutex<()>>,
    pub detect_child: std::sync::Mutex<Option<Child>>,
    pub prompt_app: std::sync::Mutex<Option<String>>,
    pub warm: std::sync::Mutex<Option<Helper>>,
    /// True while a recording is getting ready (between pressing Record and the first audio).
    pub starting: AtomicBool,
    /// How many transcripts are being written right now.
    pub processing: std::sync::atomic::AtomicUsize,
}

fn write_meta(dir: &PathBuf, v: Value) {
    let _ = std::fs::write(dir.join("meta.json"), serde_json::to_string_pretty(&v).unwrap_or_default());
}

pub fn is_recording(app: &AppHandle) -> bool {
    let st: State<AppState> = app.state();
    let r = st.recording.lock().unwrap().is_some();
    r
}

enum Ev { Ready, Started }

/// A running recorder helper. It starts in standby (prepared, recording nothing) and records only after "go".
pub struct Helper {
    child: Child,
    rx: mpsc::Receiver<Result<Ev, String>>,
    spawned: Instant,
    live: Arc<AtomicBool>,
}

fn spawn_helper(app: &AppHandle) -> Result<Helper, String> {
    let mut cmd = Command::new(util::resolve_bin("minutes-capture"));
    cmd.arg("--standby");
    if !settings::load(app).echo_cancellation { cmd.arg("--no-echo-cancel"); }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not start the recorder: {e}"))?;
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel::<Result<Ev, String>>();
    let live = Arc::new(AtomicBool::new(false));
    let (app2, live2, pid) = (app.clone(), live.clone(), child.id());
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().flatten() {
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            match v["event"].as_str() {
                Some("ready") => { let _ = tx.send(Ok(Ev::Ready)); }
                Some("started") => { let _ = tx.send(Ok(Ev::Started)); }
                Some("error") => {
                    let msg = v["message"].as_str().unwrap_or("Recording failed").to_string();
                    let _ = tx.send(Err(msg.clone()));
                    if live2.load(Ordering::SeqCst) { let _ = app2.emit("recording:error", json!({"message": msg})); }
                }
                Some("warning") => { util::log(&app2, &format!("recorder: {}", v["message"].as_str().unwrap_or(""))); }
                // Part of the sound is gone and could not be brought back, or has come back after that.
                Some("lost") => {
                    let msg = v["message"].as_str().unwrap_or("Part of the sound is no longer being recorded.");
                    util::log(&app2, &format!("recorder: lost: {msg}"));
                    let _ = app2.emit("recording:problem", json!({"message": msg}));
                    windows::alert(&app2, msg, false);
                }
                Some("restored") => {
                    util::log(&app2, "recorder: sound restored");
                    let _ = app2.emit("recording:problem", json!({"message": null}));
                    windows::close(&app2, "alert");
                }
                Some("level") => { let _ = app2.emit("recording:level", json!({"system": v["system"], "mic": v["mic"], "elapsed": v["elapsed"]})); }
                _ => {}
            }
        }
        let _ = tx.send(Err("The recorder closed unexpectedly.".into()));
        if live2.load(Ordering::SeqCst) { recorder_died(&app2, pid); }
    });
    Ok(Helper { child, rx, spawned: Instant::now(), live })
}

/// Keeps one recorder standing by (prepared, recording nothing) so that starting a recording is instant.
/// It is replaced after each recording, when it dies, and every 20 minutes so it never goes stale
/// (for example after a monitor or microphone is plugged in).
pub fn start_supervisor(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let mut last_spawn: Option<Instant> = None;
        let mut failures = 0u32;
        loop {
            std::thread::sleep(Duration::from_secs(3));
            let st: State<AppState> = app.state();
            // No microphone or screen prompts before setup has finished.
            if !settings::load(&app).onboarded || st.recording.lock().unwrap().is_some() { continue; }
            let mut w = st.warm.lock().unwrap();
            let replace = match w.as_mut() {
                Some(h) => !matches!(h.child.try_wait(), Ok(None)) || h.spawned.elapsed() > Duration::from_secs(20 * 60),
                None => true,
            };
            if !replace { failures = 0; continue; }
            if let Some(mut old) = w.take() { let _ = old.child.kill(); let _ = old.child.wait(); }
            let wait = if failures == 0 { 2 } else { 30 };
            if last_spawn.map(|t| t.elapsed() < Duration::from_secs(wait)).unwrap_or(false) { continue; }
            last_spawn = Some(Instant::now());
            match spawn_helper(&app) {
                Ok(h) => { if failures == 0 { util::log(&app, "recorder standing by"); } *w = Some(h); failures = failures.saturating_add(0); }
                Err(e) => { failures += 1; if failures == 1 { util::log(&app, &format!("standby failed: {e}")); } }
            }
            drop(w);
            // If the new recorder exits at once (for example permissions are missing), back off.
            std::thread::sleep(Duration::from_secs(2));
            let mut w = st.warm.lock().unwrap();
            if let Some(h) = w.as_mut() {
                if !matches!(h.child.try_wait(), Ok(None)) { failures += 1; *w = None; }
            }
        }
    });
}

pub fn start(app: &AppHandle, app_name: &str, auto: bool) -> Result<String, String> {
    let st: State<AppState> = app.state();
    if st.recording.lock().unwrap().is_some() {
        return Err("A recording is already running.".into());
    }
    if st.starting.swap(true, Ordering::SeqCst) {
        return Err("A recording is already starting.".into());
    }
    let _ = app.emit("recording:state", json!({"recording": false, "starting": true}));
    let result = start_inner(app, app_name, auto);
    st.starting.store(false, Ordering::SeqCst);
    match &result {
        Ok(id) => {
            // A "Transcribe this one?" prompt still on screen is answered by this recording.
            windows::close(app, "prompt");
            let _ = app.emit("recording:state", json!({"recording": true, "id": id, "app": app_name}));
        }
        Err(msg) => {
            let _ = app.emit("recording:state", json!({"recording": false}));
            let _ = app.emit("recording:error", json!({"message": msg}));
            util::log(app, &format!("recording failed to start: {msg}"));
        }
    }
    result
}

fn start_inner(app: &AppHandle, app_name: &str, auto: bool) -> Result<String, String> {
    let st: State<AppState> = app.state();
    let id = util::now_id();
    let dir = store::transcripts_dir(app).join(&id);
    let audio = dir.join("audio");
    std::fs::create_dir_all(&audio).map_err(|e| e.to_string())?;
    let title = if app_name.is_empty() { "Meeting".to_string() } else { format!("{} meeting", app_name.split(" (").next().unwrap_or(app_name)) };
    write_meta(&dir, json!({"title": title, "app": app_name, "startedAt": util::now_iso(), "status": "recording"}));
    util::log(app, &format!("recording starting: app={app_name} auto={auto}"));
    let cleanup = |dir: &PathBuf| { let _ = std::fs::remove_dir_all(dir); };

    // Use the recorder that was warmed up when the meeting was detected, or start a fresh one.
    let warm = st.warm.lock().unwrap().take();
    let warm_alive = match warm {
        Some(mut h) => if matches!(h.child.try_wait(), Ok(None)) { Some(h) } else { None },
        None => None,
    };
    let mut helper = match warm_alive {
        Some(h) => h,
        None => match spawn_helper(app) { Ok(h) => h, Err(e) => { cleanup(&dir); return Err(e); } },
    };
    // 1. wait until it reports ready
    loop {
        match helper.rx.recv_timeout(Duration::from_secs(15)) {
            Ok(Ok(Ev::Ready)) => break,
            Ok(Ok(Ev::Started)) => break,
            Ok(Err(msg)) => { let _ = helper.child.kill(); cleanup(&dir); return Err(msg); }
            Err(_) => { let _ = helper.child.kill(); cleanup(&dir); return Err("The recorder did not get ready. Check Microphone and Screen and System Audio Recording permissions.".into()); }
        }
    }
    // 2. tell it to start recording
    let cmd = format!("go {}\n", audio.to_string_lossy());
    let wrote = helper.child.stdin.as_mut().map(|si| si.write_all(cmd.as_bytes()).and_then(|_| si.flush()).is_ok()).unwrap_or(false);
    if !wrote { let _ = helper.child.kill(); cleanup(&dir); return Err("Could not reach the recorder.".into()); }
    // 3. wait for the first audio
    loop {
        match helper.rx.recv_timeout(Duration::from_secs(15)) {
            Ok(Ok(Ev::Started)) => break,
            Ok(Ok(Ev::Ready)) => continue,
            Ok(Err(msg)) => { let _ = helper.child.kill(); cleanup(&dir); return Err(msg); }
            Err(_) => { let _ = helper.child.kill(); cleanup(&dir); return Err("The recorder did not start. Check Microphone and Screen and System Audio Recording permissions.".into()); }
        }
    }
    windows::popover(app, "pill", "pill", 190.0, 52.0);
    let pid = helper.child.id();
    *st.recording.lock().unwrap() = Some(Recording { child: helper.child, id: id.clone(), dir, auto, started: Instant::now(), title: title.clone(), _awake: util::KeepAwake::new() });
    helper.live.store(true, Ordering::SeqCst);
    // It may have closed in the moment before it was marked as live.
    let gone = st.recording.lock().unwrap().as_mut().map(|r| !matches!(r.child.try_wait(), Ok(None))).unwrap_or(false);
    if gone { let a = app.clone(); std::thread::spawn(move || recorder_died(&a, pid)); }
    let _ = app.emit("meetings:changed", json!({"id": id}));
    Ok(id)
}

/// The recorder closed on its own while recording: say so, and transcribe what was captured.
fn recorder_died(app: &AppHandle, pid: u32) {
    let st: State<AppState> = app.state();
    let ours = st.recording.lock().unwrap().as_ref().map(|r| r.child.id() == pid).unwrap_or(false);
    if !ours { return; }   // a normal stop
    util::log(app, "the recorder closed during a recording");
    let _ = stop(app);
    let msg = "The recording stopped unexpectedly. Minutes is transcribing what it captured so far.";
    let _ = app.emit("recording:error", json!({"message": msg}));
    windows::alert(app, msg, false);
}

/// Lets the recorder finish its files and marks the meeting as waiting for its transcript.
fn close_recording(rec: &mut Recording, limit: Duration) {
    let secs = rec.started.elapsed().as_secs();
    rescue::finish_child(&mut rec.child, limit);
    pipeline::update_meta(&rec.dir, json!({"endedAt": util::now_iso(), "durationSeconds": secs, "status": "processing"}));
}

/// Transcribes a meeting in the background and shows a notice when it is ready.
fn process_and_notify(app: &AppHandle, dir: &Path) {
    let result = pipeline::process(app, dir);
    let id = dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let meta = read_meta(dir);
    let title = meta["title"].as_str().unwrap_or("Meeting");
    let kind = if result.is_err() { "failed" } else if meta["segmentCount"].as_u64() == Some(0) { "empty" } else { "ready" };
    let q = format!("notice&kind={}&id={}&title={}&mentions={}&message={}", kind, id, urlenc(title), meta["mentions"].as_u64().unwrap_or(0),
        urlenc(result.as_ref().err().map(|e| e.as_str()).unwrap_or("")));
    windows::popover(app, "notice", &q, 300.0, 150.0);
}

fn read_meta(dir: &Path) -> Value {
    std::fs::read_to_string(dir.join("meta.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(json!({}))
}

pub fn stop(app: &AppHandle) -> Result<(), String> {
    let st: State<AppState> = app.state();
    let Some(mut rec) = st.recording.lock().unwrap().take() else { return Ok(()) };
    util::log(app, "recording stopping");
    close_recording(&mut rec, Duration::from_secs(10));
    windows::close(app, "pill");
    windows::close(app, "alert");
    let _ = app.emit("recording:state", json!({"recording": false}));
    let _ = app.emit("meetings:changed", json!({"id": rec.id}));
    process_in_background(app, rec.dir.clone());
    Ok(())
}

/// Finishes meetings that were still recording or being transcribed when Minutes last closed.
/// Call it once at startup, before a new recording can begin.
pub fn recover_unfinished(app: &AppHandle) {
    let dirs = rescue::unfinished(&store::transcripts_dir(app));
    if dirs.is_empty() { return; }
    let app = app.clone();
    std::thread::spawn(move || {
        // After a crash the old recorder notices by itself and needs a moment to close its files.
        std::thread::sleep(Duration::from_secs(5));
        for dir in dirs {
            if !dir.is_dir() { continue; }   // deleted in the meantime
            let meta = read_meta(&dir);
            let tries = meta["recoveries"].as_u64().unwrap_or(0) + 1;
            if tries > 3 {
                // Do not get stuck on a meeting that keeps failing. It can still be retried by hand.
                pipeline::update_meta(&dir, json!({"status": "failed", "error": "Minutes closed several times while writing this transcript."}));
                let _ = app.emit("meetings:changed", json!({}));
                continue;
            }
            util::log(&app, &format!("finishing a meeting that was interrupted (try {tries})"));
            let mut patch = json!({"status": "processing", "recoveries": tries});
            if meta["durationSeconds"].is_null() {
                let secs = ["mic", "system"].iter().map(|n| dir.join("audio").join(format!("{n}.wav"))).filter(|p| p.exists())
                    .map(|p| { let _ = rescue::repair_wav(&p); rescue::wav_seconds(&p) }).fold(0.0, f64::max);
                patch["durationSeconds"] = json!(secs as u64);
            }
            pipeline::update_meta(&dir, patch);
            process_and_notify(&app, &dir);
        }
    });
}

/// Transcribes a meeting without waiting for it.
pub fn process_in_background(app: &AppHandle, dir: PathBuf) {
    let app = app.clone();
    std::thread::spawn(move || process_and_notify(&app, &dir));
}

/// Tries a failed transcript again from its original audio.
pub fn retry(app: &AppHandle, id: &str) -> Result<(), String> {
    let dir = crate::people::meeting_dir(app, id)?;
    if read_meta(&dir)["status"].as_str() != Some("failed") { return Err("This meeting is not waiting for a retry.".into()); }
    if !["mic", "system", "import"].iter().any(|n| dir.join("audio").join(format!("{n}.wav")).exists()) {
        return Err("The original audio of this meeting is no longer there.".into());
    }
    pipeline::update_meta(&dir, json!({"status": "processing", "error": null, "recoveries": 0}));
    let _ = app.emit("meetings:changed", json!({"id": id}));
    process_in_background(app, dir);
    Ok(())
}

pub fn urlenc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' { (b as char).to_string() } else { format!("%{:02X}", b) }).collect()
}

pub fn handle_detect_event(app: &AppHandle, v: &Value) {
    let s = settings::load(app);
    util::log(app, &format!("detector: {}", v));
    match v["event"].as_str() {
        Some("meeting_started") => {
            if s.detect_paused || is_recording(app) { return; }
            let name = v["app"].as_str().unwrap_or("Meeting").to_string();
            match rescue::on_call(s.remembered.get(&name).map(|x| x.as_str()), s.ask_before) {
                rescue::OnCall::Record => { let _ = start(app, &name, true); }
                rescue::OnCall::Ignore => {}
                rescue::OnCall::Ask => {
                    let st: State<AppState> = app.state();
                    *st.prompt_app.lock().unwrap() = Some(name.clone());
                    windows::popover(app, "prompt", &format!("prompt&app={}", urlenc(&name)), 300.0, 190.0);
                }
            }
        }
        Some("meeting_ended") => {
            let st: State<AppState> = app.state();
            let auto = st.recording.lock().unwrap().as_ref().map(|r| r.auto);
            windows::close(app, "prompt");
            match rescue::after_call(auto) {
                rescue::AfterCall::Stop => { let _ = stop(app); }
                rescue::AfterCall::Remind => {
                    let name = v["app"].as_str().unwrap_or("").split(" (").next().unwrap_or("").to_string();
                    windows::alert(app, &format!("Your {name} call ended. Minutes is still recording, because you started this recording yourself."), true);
                }
                rescue::AfterCall::Nothing => {}
            }
        }
        _ => {}
    }
}

pub fn start_detector(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || loop {
        let child = Command::new(util::resolve_bin("minutes-detect")).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
        if let Ok(mut c) = child {
            let out = c.stdout.take().unwrap();
            {
                let st: State<AppState> = app.state();
                *st.detect_child.lock().unwrap() = Some(c);
            }
            for line in BufReader::new(out).lines().flatten() {
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    handle_detect_event(&app, &v);
                }
            }
        }
        std::thread::sleep(Duration::from_secs(3));
    });
}

pub fn kill_helpers(app: &AppHandle) {
    let st: State<AppState> = app.state();
    if let Some(mut c) = st.detect_child.lock().unwrap().take() { let _ = c.kill(); }
    // A running recording is saved first; its transcript is written the next time Minutes opens.
    let rec = st.recording.lock().unwrap().take();
    if let Some(mut r) = rec { close_recording(&mut r, Duration::from_secs(8)); }
    if let Some(mut h) = st.warm.lock().unwrap().take() { let _ = h.child.kill(); };
}
