//! Recognising your own voice.
//!
//! You record a short voice sample once. Minutes keeps only a voice fingerprint made from it (a list of
//! numbers, not the audio). After each meeting every line on the microphone track is checked against it:
//! lines in your voice stay yours, lines that are just the other speakers leaking from your Mac's
//! speakers into the microphone are dropped (the meeting-audio track already has them), and lines from
//! someone else in the room are handed to the other speakers.
use crate::{models, recorder, settings, util};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

/// How long the voice sample is.
pub const SAMPLE_SECONDS: u64 = 25;
/// A microphone line at least this close to your fingerprint is yours (cosine similarity, -1 to 1).
const ME: f32 = 0.45;
/// Below this a microphone line is clearly someone else.
const NOT_ME: f32 = 0.30;
/// A line whose words mostly match what the meeting audio had at the same moment is an echo.
const SAME_TEXT: f32 = 0.6;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Who {
    Me,
    /// The other speakers coming out of your speakers into your microphone: a duplicate, dropped.
    Echo,
    /// Someone else speaking near your microphone (for example in the same room).
    Other,
}

fn print_path(app: &AppHandle) -> PathBuf {
    util::app_dir(app).join("voiceprint.json")
}

pub fn load(app: &AppHandle) -> Option<Vec<f32>> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(print_path(app)).ok()?).ok()?;
    let e: Vec<f32> = v["embedding"].as_array()?.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).collect();
    if e.is_empty() { None } else { Some(e) }
}

pub fn status(app: &AppHandle) -> Value {
    let saved = std::fs::read_to_string(print_path(app)).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
    json!({"enrolled": load(app).is_some(), "createdAt": saved.as_ref().and_then(|v| v["createdAt"].as_str().map(String::from))})
}

pub fn forget(app: &AppHandle) -> Result<(), String> {
    match std::fs::remove_file(print_path(app)) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn tool() -> PathBuf {
    util::resolve_resource("sherpa/bin/minutes-voiceprint")
}

/// Voice fingerprints for stretches (start, end in seconds) of a wav. None for stretches too short to judge.
/// Returns None if the tool or the model is not available.
pub fn embed(app: &AppHandle, wav: &Path, ranges: &[(f64, f64)]) -> Option<Vec<Option<Vec<f32>>>> {
    let model = models::speaker_embedding(app)?;
    let bin = tool();
    if !bin.exists() || ranges.is_empty() { return None; }
    let mut out = Vec::with_capacity(ranges.len());
    // Keep each call's argument list a sensible size for long meetings.
    for chunk in ranges.chunks(400) {
        let mut cmd = Command::new(&bin);
        cmd.arg(&model).arg(wav);
        for (a, b) in chunk { cmd.arg(format!("{a:.3}")).arg(format!("{b:.3}")); }
        let res = match cmd.output() {
            Ok(r) => r,
            Err(e) => { util::log(app, &format!("voiceprint tool could not start: {e}")); return None; }
        };
        if !res.status.success() {
            util::log(app, &format!("voiceprint tool failed: {}", String::from_utf8_lossy(&res.stderr).lines().last().unwrap_or("")));
            return None;
        }
        let text = String::from_utf8_lossy(&res.stdout);
        let lines: Vec<&str> = text.lines().collect();
        if lines.len() != chunk.len() { util::log(app, "voiceprint tool gave an unexpected answer"); return None; }
        for l in lines {
            out.push(l.strip_prefix("ok ").map(|v| v.split(',').filter_map(|x| x.parse::<f32>().ok()).collect::<Vec<f32>>()).filter(|v| !v.is_empty()));
        }
    }
    Some(out)
}

pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() { return 0.0; }
    let (mut d, mut na, mut nb) = (0f32, 0f32, 0f32);
    for (x, y) in a.iter().zip(b) { d += x * y; na += x * x; nb += y * y; }
    if na <= 0.0 || nb <= 0.0 { 0.0 } else { d / (na.sqrt() * nb.sqrt()) }
}

fn words(t: &str) -> Vec<String> {
    t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// Share of the microphone line's words that also appear in the meeting-audio text.
fn text_overlap(mic: &str, other: &str) -> f32 {
    let m = words(mic);
    if m.len() < 3 { return 0.0; }
    let o = words(other);
    let hit = m.iter().filter(|w| o.contains(w)).count();
    hit as f32 / m.len() as f32
}

/// A line of one track: (start, end, text). Times are in the track's own seconds; `off` moves them onto
/// the meeting's shared clock.
pub struct TrackLines<'a> {
    pub wav: &'a Path,
    pub lines: &'a [(f64, f64, String)],
    pub off: f64,
}

/// Decides, for every microphone line, whether it is you, an echo of the meeting audio, or someone else.
pub fn judge_mic(app: &AppHandle, mic: &TrackLines, sys: Option<&TrackLines>) -> Vec<Who> {
    let n = mic.lines.len();
    // Meeting-audio lines that overlap each microphone line in time (half a second of slack).
    let overlaps: Vec<Vec<usize>> = mic.lines.iter().map(|(a, b, _)| {
        let (a, b) = (a + mic.off - 0.5, b + mic.off + 0.5);
        sys.map(|s| s.lines.iter().enumerate().filter(|(_, (x, y, _))| x + s.off < b && y + s.off > a).map(|(j, _)| j).collect()).unwrap_or_default()
    }).collect();
    let overlap_frac = |i: usize| -> f64 {
        let (a, b, _) = &mic.lines[i];
        let (a, b) = (a + mic.off, b + mic.off);
        let Some(s) = sys else { return 0.0 };
        let covered: f64 = overlaps[i].iter().map(|&j| { let (x, y, _) = &s.lines[j]; ((y + s.off).min(b) - (x + s.off).max(a)).max(0.0) }).sum();
        (covered / (b - a).max(0.1)).min(1.0)
    };
    let same_text = |i: usize| -> bool {
        let Some(s) = sys else { return false };
        let other: String = overlaps[i].iter().map(|&j| s.lines[j].2.as_str()).collect::<Vec<_>>().join(" ");
        text_overlap(&mic.lines[i].2, &other) >= SAME_TEXT
    };

    let print = load(app);
    let mic_emb = print.as_ref().and_then(|_| embed(app, mic.wav, &mic.lines.iter().map(|(a, b, _)| (*a, *b)).collect::<Vec<_>>()));
    // Fingerprints of the meeting-audio lines that overlap any microphone line.
    let mut sys_emb: Vec<Option<Vec<f32>>> = vec![None; sys.map(|s| s.lines.len()).unwrap_or(0)];
    if let (Some(s), Some(_)) = (sys, &mic_emb) {
        let mut need: Vec<usize> = overlaps.iter().flatten().copied().collect();
        need.sort(); need.dedup();
        if let Some(es) = embed(app, s.wav, &need.iter().map(|&j| (s.lines[j].0, s.lines[j].1)).collect::<Vec<_>>()) {
            for (j, e) in need.into_iter().zip(es) { sys_emb[j] = e; }
        }
    }

    // How close each line is to your fingerprint (None when it could not be measured).
    let scores: Vec<Option<f32>> = (0..n).map(|i| {
        let (Some(p), Some(me)) = (&print, &mic_emb) else { return None };
        me[i].as_ref().map(|e| cosine(e, p))
    }).collect();
    let mut out: Vec<Option<Who>> = (0..n).map(|i| {
        if same_text(i) { return Some(Who::Echo); }
        if print.is_none() || mic_emb.is_none() { return Some(Who::Me); }   // no fingerprint: trust the track
        let you = scores[i]?;                                                 // too short: decide from neighbours
        let e = mic_emb.as_ref()?[i].as_ref()?;
        let other = overlaps[i].iter().filter_map(|&j| sys_emb[j].as_ref()).map(|x| cosine(e, x)).fold(f32::MIN, f32::max);
        Some(if you >= ME && you >= other - 0.05 { Who::Me }
            else if overlap_frac(i) >= 0.3 || other >= 0.5 { Who::Echo }
            else if you < NOT_ME { Who::Other }
            else { Who::Me })
    }).collect();
    // Compare with how you sounded in this meeting: once there are a few clear lines of yours, a longer
    // line that sounds clearly less like you than those (0.15 lower than your typical line) is someone else near your microphone.
    let dur = |i: usize| mic.lines[i].1 - mic.lines[i].0;
    let mut sure: Vec<f32> = (0..n).filter(|&i| out[i] == Some(Who::Me) && dur(i) >= 2.0).filter_map(|i| scores[i]).filter(|s| *s >= ME).collect();
    if sure.len() >= 3 {
        sure.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let typical = sure[sure.len() / 2];
        for i in 0..n {
            if out[i] == Some(Who::Me) && dur(i) >= 2.0 {
                if let Some(s) = scores[i] { if s < (typical - 0.15).min(0.75) { out[i] = Some(Who::Other); } }
            }
        }
    }
    // Short lines take the decision of the nearest decided line within 8 seconds.
    let decided: Vec<(f64, Who)> = out.iter().enumerate().filter_map(|(i, w)| w.map(|w| ((mic.lines[i].0 + mic.lines[i].1) / 2.0, w))).collect();
    for i in 0..n {
        if out[i].is_some() { continue; }
        let mid = (mic.lines[i].0 + mic.lines[i].1) / 2.0;
        let near = decided.iter().map(|(t, w)| ((t - mid).abs(), *w)).filter(|(d, _)| *d <= 8.0).min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        out[i] = Some(match near { Some((_, w)) => w, None => if overlap_frac(i) >= 0.5 { Who::Echo } else { Who::Me } });
    }
    let detail: Vec<String> = (0..n).map(|i| format!("{:.1}-{:.1}s {:?} {}", mic.lines[i].0 + mic.off, mic.lines[i].1 + mic.off,
        out[i], scores[i].map(|s| format!("{s:.2}")).unwrap_or("-".into()))).collect();
    util::log(app, &format!("mic line scores: {}", detail.join(" | ")));
    let res: Vec<Who> = out.into_iter().map(|w| w.unwrap_or(Who::Me)).collect();
    util::log(app, &format!("mic lines: {} yours, {} echoes dropped, {} someone else (fingerprint {})",
        res.iter().filter(|w| **w == Who::Me).count(), res.iter().filter(|w| **w == Who::Echo).count(),
        res.iter().filter(|w| **w == Who::Other).count(), if print.is_some() && mic_emb.is_some() { "used" } else { "not used" }));
    res
}

/// Records the voice sample from the microphone and saves its fingerprint. Sends `voice:progress`
/// events with the seconds recorded so far.
pub fn record_sample(app: &AppHandle) -> Result<(), String> {
    if recorder::is_recording(app) { return Err("Stop the current recording first.".into()); }
    let s = settings::load(app);
    let dir = util::app_dir(app).join("voice-sample");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let cleanup = || { let _ = std::fs::remove_dir_all(&dir); };

    // Get the fingerprint model ready first (about 30 MB, downloaded once).
    let _ = app.emit("voice:progress", json!({"stage": "preparing"}));
    if let Err(e) = models::ensure(app, &models::SPEAKER_EMB) { cleanup(); return Err(e); }

    let mut cmd = Command::new(util::resolve_bin("minutes-capture"));
    cmd.arg("--out-dir").arg(&dir).args(["--no-system", "--seconds", &SAMPLE_SECONDS.to_string()]);
    if !s.echo_cancellation { cmd.arg("--no-echo-cancel"); }
    // stdin stays open while it records: the recorder stops when stdin closes.
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()
        .map_err(|e| { cleanup(); format!("Could not start the recorder: {e}") })?;
    let stdout = child.stdout.take().unwrap();
    let mut error: Option<String> = None;
    let t0 = Instant::now();
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        match v["event"].as_str() {
            Some("started") => { let _ = app.emit("voice:progress", json!({"stage": "recording", "elapsed": 0, "total": SAMPLE_SECONDS})); }
            Some("level") => { let _ = app.emit("voice:progress", json!({"stage": "recording", "elapsed": v["elapsed"], "level": v["mic"], "total": SAMPLE_SECONDS})); }
            Some("error") => { error = Some(v["message"].as_str().unwrap_or("Recording failed").to_string()); }
            Some("stopped") => break,
            _ => {}
        }
        if t0.elapsed() > Duration::from_secs(SAMPLE_SECONDS + 30) { break; }
    }
    drop(child.stdin.take());
    let _ = child.kill();
    let _ = child.wait();
    if let Some(e) = error { cleanup(); return Err(e); }

    let wav = dir.join("mic.wav");
    let _ = app.emit("voice:progress", json!({"stage": "saving"}));
    if !crate::pipeline::wav_has_sound(&wav) {
        cleanup();
        return Err("Minutes could not hear you. Check that the right microphone is selected and try again.".into());
    }
    let emb = embed(app, &wav, &[(0.0, SAMPLE_SECONDS as f64 + 5.0)]);
    let e = emb.and_then(|v| v.into_iter().next().flatten());
    cleanup();   // the audio itself is not kept
    let e = e.ok_or("Minutes could not make a voice fingerprint from the sample. Please try again, speaking a little longer.")?;
    let doc = json!({"embedding": e, "createdAt": util::now_iso(), "model": models::SPEAKER_EMB.file});
    std::fs::write(print_path(app), serde_json::to_string(&doc).unwrap_or_default()).map_err(|e| e.to_string())?;
    util::log(app, "voice sample saved");
    let _ = app.emit("voice:progress", json!({"stage": "done"}));
    Ok(())
}
