use crate::lines::{self, Line};
use crate::{echo, models, settings, util, voice};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::{AppHandle, Emitter};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub start: f64,
    pub end: f64,
    pub speaker: String,
    pub text: String,
    pub mention: bool,
    /// True for your own lines (shown under your name).
    #[serde(default)]
    pub me: bool,
}

fn progress(app: &AppHandle, id: &str, stage: &str, percent: u32) {
    let _ = app.emit("pipeline:progress", json!({"id": id, "stage": stage, "percent": percent}));
}

/// Loudness of every tenth of a second.
fn levels(samples: &[i16]) -> Vec<f32> {
    samples.chunks(1600).map(|w| (w.iter().map(|&x| (x as f32 / 32768.0).powi(2)).sum::<f32>() / w.len() as f32).sqrt()).collect()
}

/// The loudness of the parts that stand out from the background. Some microphones record very quietly, so
/// what counts as speech depends on how quiet the background is.
fn loud_parts(samples: &[i16]) -> Vec<f32> {
    let l = levels(samples);
    if l.is_empty() { return l; }
    let mut sorted = l.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let background = sorted[l.len() / 5];
    let limit = (background * 4.0).clamp(0.0008, 0.004);
    sorted.into_iter().filter(|x| *x > limit).collect()
}

/// True when the wav has at least half a second of speech-level sound in total. This is an amount, not a share
/// of the recording, so someone who says little in a long meeting still counts.
pub fn wav_has_sound(path: &Path) -> bool {
    let samples = wav_samples(path);
    samples.len() >= 16000 && loud_parts(&samples).len() >= 5
}

/// Makes a track with very quiet speech louder, because the speech engine misses most words in it.
/// Returns how many times louder, or None when it was loud enough (or only noise).
pub fn boost_quiet(samples: &mut [i16]) -> Option<f32> {
    let loud = loud_parts(samples);
    if loud.len() < 5 { return None; }
    let typical = loud[loud.len() / 2];
    if typical >= 0.008 { return None; }
    let gain = (0.02 / typical).min(25.0);
    for s in samples.iter_mut() { *s = (*s as f32 * gain).clamp(-32768.0, 32767.0) as i16; }
    Some(gain)
}

fn threads() -> String {
    std::thread::available_parallelism().map(|n| n.get().min(8)).unwrap_or(4).to_string()
}

fn detect_language(app: &AppHandle, model: &Path, wav: &Path) -> Option<String> {
    let out = Command::new(util::resolve_bin("whisper-cli"))
        .args(["-m", &model.to_string_lossy(), "-f", &wav.to_string_lossy(), "-dl", "-t", &threads()])
        .output()
        .ok()?;
    let _ = app;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let key = "auto-detected language: ";
    let i = text.find(key)? + key.len();
    let code: String = text[i..].chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    if code.len() >= 2 { Some(code) } else { None }
}

/// Who spoke when on a track, plus an average voice fingerprint per speaker (used to recognise people
/// you named in earlier meetings).
pub struct Diarization {
    pub turns: Vec<(f64, f64, u32)>,
    pub voices: std::collections::HashMap<u32, Vec<f32>>,
}

/// Runs the speaker separation tool on a track. Returns None if it is unavailable.
fn diarize(app: &AppHandle, wav: &Path) -> Option<Diarization> {
    let (seg, emb) = models::speaker_models(app)?;
    let bin = util::resolve_resource("sherpa/bin/sherpa-onnx-offline-speaker-diarization");
    if !bin.exists() { return None; }
    let out = Command::new(bin)
        .arg(format!("--segmentation.pyannote-model={}", seg.to_string_lossy()))
        .arg("--segmentation.num-threads=4")
        .arg(format!("--embedding.model={}", emb.to_string_lossy()))
        .arg("--embedding.num-threads=4")
        // Higher is looser (fewer speakers). 0.45 split one person into many on real calls; 0.75 matched real calls while still separating distinct voices in tests.
        .arg("--clustering.cluster-threshold=0.75")
        .arg("--clustering.num-clusters=-1")
        .arg(wav)
        .output()
        .ok()?;
    let text = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let mut turns = vec![];
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() == 4 && parts[1] == "--" && parts[3].starts_with("speaker_") {
            if let (Ok(a), Ok(b), Ok(id)) = (parts[0].parse::<f64>(), parts[2].parse::<f64>(), parts[3][8..].parse::<u32>()) {
                turns.push((a, b, id));
            }
        }
    }
    if turns.is_empty() { return None; }
    let (turns, voices) = fold_small_speakers(app, wav, turns);
    Some(Diarization { turns, voices })
}

/// The speaker tool sometimes splits one person into extra "speakers" that only have a few seconds each
/// (a cough, a laugh, a bad line). Fold every such small speaker into the main speaker it sounds closest to.
/// A speaker is small when it has under 15 seconds, or under 3% of all speech, whichever is larger.
/// Also returns the voice fingerprint of every speaker that is left.
fn fold_small_speakers(app: &AppHandle, wav: &Path, mut turns: Vec<(f64, f64, u32)>) -> (Vec<(f64, f64, u32)>, std::collections::HashMap<u32, Vec<f32>>) {
    use std::collections::HashMap;
    let mut total: HashMap<u32, f64> = HashMap::new();
    for (a, b, id) in &turns { *total.entry(*id).or_default() += b - a; }
    let all: f64 = total.values().sum();
    let limit = (all * 0.03).max(15.0);
    let (mut big, mut small): (Vec<u32>, Vec<u32>) = total.keys().partition(|id| total[id] >= limit);
    if big.is_empty() { big = std::mem::take(&mut small); }

    // A voice fingerprint per speaker: the average of its longest turns (up to 12, at most 10 s each).
    let mut picks: Vec<(u32, f64, f64)> = vec![];
    for id in total.keys() {
        let mut ts: Vec<&(f64, f64, u32)> = turns.iter().filter(|t| t.2 == *id).collect();
        ts.sort_by(|x, y| (y.1 - y.0).partial_cmp(&(x.1 - x.0)).unwrap_or(std::cmp::Ordering::Equal));
        for t in ts.into_iter().take(12) { picks.push((*id, t.0, t.1.min(t.0 + 10.0))); }
    }
    let Some(embs) = crate::voice::embed(app, wav, &picks.iter().map(|p| (p.1, p.2)).collect::<Vec<_>>()) else { return (turns, HashMap::new()) };
    let mut centre: HashMap<u32, (Vec<f32>, u32)> = HashMap::new();
    for (p, e) in picks.iter().zip(embs) {
        let Some(e) = e else { continue };
        let c = centre.entry(p.0).or_insert_with(|| (vec![0.0; e.len()], 0));
        if c.0.len() != e.len() { continue; }
        // Normalise each fingerprint so long and short turns count the same.
        let n = e.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
        for (a, b) in c.0.iter_mut().zip(&e) { *a += b / n; }
        c.1 += 1;
    }
    let mut moved: HashMap<u32, u32> = HashMap::new();
    for id in &small {
        let Some((c, _)) = centre.get(id) else { continue };
        let best = big.iter().filter_map(|b| centre.get(b).map(|(cb, _)| (*b, crate::voice::cosine(c, cb))))
            .max_by(|x, y| x.1.partial_cmp(&y.1).unwrap_or(std::cmp::Ordering::Equal));
        if let Some((b, _)) = best { moved.insert(*id, b); }
    }
    for t in turns.iter_mut() { if let Some(b) = moved.get(&t.2) { t.2 = *b; } }
    util::log(app, &format!("speakers: {} found, {} small ones folded into the main {}", total.len(), moved.len(), big.len()));
    let voices = centre.into_iter().filter(|(id, (_, n))| *n > 0 && !moved.contains_key(id)).map(|(id, (v, _))| (id, crate::people::normalise(v))).collect();
    (turns, voices)
}

/// Names the speakers of a track: people you named in earlier meetings get their name back, everyone else
/// is "Speaker 1", "Speaker 2"… in the order they first speak. With only one unknown voice, `fallback`.
/// Returns the label per line and the voice fingerprint per label.
fn label_speakers(app: &AppHandle, ids: &[Option<u32>], voices: &std::collections::HashMap<u32, Vec<f32>>, fallback: &str)
    -> (Vec<String>, Vec<(String, Vec<f32>)>) {
    let mut order: Vec<u32> = vec![];
    for id in ids.iter().flatten() { if !order.contains(id) { order.push(*id); } }
    let known = crate::people::recognise(app, &order.iter().filter_map(|id| voices.get(id).map(|v| (*id, v.clone()))).collect::<Vec<_>>());
    let unknown: Vec<u32> = order.iter().filter(|id| !known.contains_key(id)).copied().collect();
    let name_of = |id: &u32| -> String {
        if let Some(n) = known.get(id) { return n.clone(); }
        if order.len() < 2 { return fallback.to_string(); }
        format!("Speaker {}", unknown.iter().position(|x| x == id).unwrap_or(0) + 1)
    };
    let labels = ids.iter().map(|id| id.as_ref().map(&name_of).unwrap_or_else(|| fallback.to_string())).collect();
    let fps = order.iter().filter_map(|id| voices.get(id).map(|v| (name_of(id), v.clone()))).collect();
    (labels, fps)
}

fn run_whisper(app: &AppHandle, model: &Path, wav: &Path, pass: &Pass, out_base: &Path) -> Result<Vec<Line>, String> {
    let mut cmd = Command::new(util::resolve_bin("whisper-cli"));
    // -ojf: full JSON, which includes the time of every word (used to split lines where the speaker changes)
    cmd.args(["-m", &model.to_string_lossy(), "-f", &wav.to_string_lossy(), "-l", &pass.lang, "-mc", "0", "-ojf", "-of", &out_base.to_string_lossy(), "-t", &threads()]);
    if let Some(v) = models::vad_model(app) {
        cmd.args(["--vad", "-vm", &v.to_string_lossy()]);
        if pass.short_pieces { cmd.args(["--vad-max-speech-duration-s", "12"]); }
    }
    if pass.translate { cmd.arg("-tr"); }
    let out = cmd.output().map_err(|e| format!("Could not start the speech engine: {e}"))?;
    if !out.status.success() {
        return Err(format!("The speech engine stopped unexpectedly. {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("")));
    }
    let json_path = PathBuf::from(format!("{}.json", out_base.to_string_lossy()));
    let raw = std::fs::read_to_string(&json_path).map_err(|e| format!("No transcript was produced: {e}"))?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let mut segs = vec![];
    for item in v["transcription"].as_array().cloned().unwrap_or_default() {
        let text = item["text"].as_str().unwrap_or("").trim().to_string();
        if text.is_empty() || is_noise_tag(&text) { continue; }
        let from = item["offsets"]["from"].as_f64().unwrap_or(0.0) / 1000.0;
        let to = item["offsets"]["to"].as_f64().unwrap_or(from * 1000.0) / 1000.0;
        let tokens: Vec<(f64, f64, String)> = item["tokens"].as_array().cloned().unwrap_or_default().iter().filter_map(|t| {
            Some((t["offsets"]["from"].as_f64()? / 1000.0, t["offsets"]["to"].as_f64()? / 1000.0, t["text"].as_str()?.to_string()))
        }).collect();
        let words = lines::words_from_tokens(&tokens, from, to);
        segs.push(Line { a: from, b: to, text, words });
    }
    let _ = std::fs::remove_file(json_path);
    Ok(segs)
}

fn is_noise_tag(t: &str) -> bool {
    let l = t.to_lowercase();
    (l.starts_with('[') && l.ends_with(']')) || (l.starts_with('(') && l.ends_with(')')) || l == "music"
}

/// True when one of the names is said. Only whole words count: "Ali" is not in "quality".
pub fn mentioned(text: &str, names: &[String]) -> bool {
    let t = text.to_lowercase();
    names.iter().map(|n| n.trim().to_lowercase()).filter(|n| n.chars().count() >= 2).any(|n| {
        t.match_indices(&n).any(|(i, _)| {
            let before = t[..i].chars().next_back().map(|c| c.is_alphanumeric()).unwrap_or(false);
            let after = t[i + n.len()..].chars().next().map(|c| c.is_alphanumeric()).unwrap_or(false);
            !before && !after
        })
    })
}

/// How to run the speech engine on a track.
#[derive(Debug, PartialEq, Clone)]
pub struct Pass { pub lang: String, pub translate: bool, pub short_pieces: bool }

/// The English transcript. Other languages are translated, in short pieces: in tests on Urdu this kept
/// sentences and names that were lost otherwise. English keeps its punctuation better in long pieces.
pub fn english_pass(detected: Option<&str>, model: &str) -> Pass {
    match detected {
        // The turbo model was not trained to translate; asking it for English works better.
        Some(l) if l != "en" && !model.contains("turbo") => Pass { lang: l.into(), translate: true, short_pieces: true },
        _ => Pass { lang: "en".into(), translate: false, short_pieces: false },
    }
}

/// Who was speaking during a stretch, from lines whose speaker is known (None for a dropped echo): the one
/// that overlaps it most. Returns None when no line overlaps.
pub fn speaker_for(a: f64, b: f64, known: &[(f64, f64, Option<(String, bool)>)]) -> Option<Option<(String, bool)>> {
    known.iter().map(|(x, y, who)| (b.min(*y) - a.max(*x), who)).filter(|(o, _)| *o > 0.0)
        .max_by(|p, q| p.0.total_cmp(&q.0)).map(|(_, who)| who.clone())
}

/// Changes the title at the top of a transcript file.
pub fn retitle(markdown: &str, title: &str) -> String {
    match markdown.split_once('\n') {
        Some((first, rest)) if first.starts_with("# ") => format!("# {title}\n{rest}"),
        _ => markdown.to_string(),
    }
}

/// Converts any recording macOS can read (m4a, mp3, wav, …) to the 16 kHz mono wav everything here works with.
pub fn convert_audio(src: &Path, dst: &Path) -> Result<(), String> {
    let ran = Command::new("/usr/bin/afconvert").args(["-f", "WAVE", "-d", "LEI16@16000", "-c", "1", "--mix"]).arg(src).arg(dst).output();
    // afconvert writes a header the speaker tools can't read; rewrite it as a plain one.
    let samples = if ran.map(|o| o.status.success()).unwrap_or(false) { wav_samples(dst) } else { vec![] };
    if samples.is_empty() {
        let _ = std::fs::remove_file(dst);
        return Err("Minutes could not read this file. Use an audio file such as .m4a, .mp3 or .wav.".into());
    }
    write_wav(dst, &samples).map_err(|e| e.to_string())
}

fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) }
}

/// Groups consecutive lines of the same speaker into turns (pause under 2 s, turns split at a sentence
/// end after about 25 seconds). Same rule as the app's transcript view. Returns (first index, last index).
pub fn turns(segs: &[Segment]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = vec![];
    for (i, s) in segs.iter().enumerate() {
        if let Some(last) = out.last_mut() {
            let (first, prev) = (&segs[last.0], &segs[last.1]);
            let same = first.me == s.me && (s.me || first.speaker == s.speaker);
            let t = prev.text.trim().trim_end_matches(|c| c == '"' || c == '\'' || c == ')');
            let sentence_end = t.ends_with(crate::lines::SENTENCE_END);
            let len = s.end - first.start;
            // Split at a sentence end after 25 s, and always after 50 s (some speech comes without full stops).
            let too_long = (len > 25.0 && sentence_end) || len > 50.0;
            if same && s.start - prev.end < 2.0 && !too_long { last.1 = i; continue; }
        }
        out.push((i, i));
    }
    out
}

/// How many different people besides you speak in the transcript.
pub fn speaker_count(segs: &[Segment]) -> usize {
    segs.iter().filter(|x| !x.me).map(|x| x.speaker.as_str()).collect::<std::collections::BTreeSet<_>>().len()
}

pub fn markdown(title: &str, segs: &[Segment]) -> String {
    let mut out = format!("# {}\n\n", title);
    for (a, b) in turns(segs) {
        let text: Vec<&str> = segs[a..=b].iter().map(|s| s.text.trim()).collect();
        out.push_str(&format!("**{}** ({}): {}\n\n", segs[a].speaker, clock(segs[a].start), text.join(" ")));
    }
    out
}

pub fn update_meta(dir: &Path, patch: Value) {
    let p = dir.join("meta.json");
    let mut m: Value = std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(json!({}));
    if let (Some(mo), Some(po)) = (m.as_object_mut(), patch.as_object()) {
        for (k, v) in po { mo.insert(k.clone(), v.clone()); }
    }
    let _ = std::fs::write(p, serde_json::to_string_pretty(&m).unwrap_or_default());
}

pub fn process(app: &AppHandle, dir: &Path) -> Result<(), String> {
    let id = dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    use tauri::Manager;
    let st = app.state::<crate::recorder::AppState>();
    st.processing.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let _ = app.emit("meetings:changed", json!({"id": id}));
    // An idle Mac would fall asleep and leave the transcript waiting.
    let awake = util::KeepAwake::new();
    let t0 = std::time::Instant::now();
    let result = process_inner(app, dir, &id);
    drop(awake);
    util::log(app, &format!("processing took {} s", t0.elapsed().as_secs()));
    st.processing.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    if let Err(e) = &result {
        update_meta(dir, json!({"status": "failed", "error": e}));
        progress(app, &id, "Failed", 100);
        util::log(app, &format!("processing failed: {e}"));
    }
    let _ = app.emit("meetings:changed", json!({"id": id}));
    result
}

pub fn wav_samples(path: &Path) -> Vec<i16> {
    let Ok(bytes) = std::fs::read(path) else { return vec![] };
    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]) as usize;
        if id == b"data" {
            let end = (pos + 8 + size).min(bytes.len());
            return bytes[pos + 8..end].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
        }
        pos += 8 + size + (size & 1);
    }
    vec![]
}

pub fn write_wav(path: &Path, samples: &[i16]) -> std::io::Result<()> {
    use std::io::Write;
    let data_len = (samples.len() * 2) as u32;
    let mut f = std::fs::File::create(path)?;
    f.write_all(b"RIFF")?; f.write_all(&(36 + data_len).to_le_bytes())?; f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?; f.write_all(&1u16.to_le_bytes())?; f.write_all(&1u16.to_le_bytes())?;
    f.write_all(&16000u32.to_le_bytes())?; f.write_all(&32000u32.to_le_bytes())?; f.write_all(&2u16.to_le_bytes())?; f.write_all(&16u16.to_le_bytes())?;
    f.write_all(b"data")?; f.write_all(&data_len.to_le_bytes())?;
    let mut buf = Vec::with_capacity(samples.len() * 2);
    for s in samples { buf.extend_from_slice(&s.to_le_bytes()); }
    f.write_all(&buf)
}

/// Puts new sound in place of a recording. Written next to it first, so the recording is never half written.
fn replace_wav(path: &Path, samples: &[i16]) -> std::io::Result<()> {
    let tmp = path.with_extension("new");
    write_wav(&tmp, samples)?;
    std::fs::rename(&tmp, path)
}

/// Mixes the tracks into one file (aligned by their real start times) and compresses it to AAC for playback.
/// Returns the file name inside `audio/`.
fn build_playback_audio(audio: &Path, tracks: &[(String, f64)]) -> Option<String> {
    let base = tracks.iter().map(|t| t.1).fold(f64::MAX, f64::min);
    let mut mix: Vec<i32> = vec![];
    for (name, start) in tracks {
        let samples = wav_samples(&audio.join(format!("{name}.wav")));
        let off = ((start - base).max(0.0) * 16000.0) as usize;
        if mix.len() < off + samples.len() { mix.resize(off + samples.len(), 0); }
        for (i, v) in samples.iter().enumerate() { mix[off + i] += *v as i32; }
    }
    if mix.is_empty() { return None; }
    let mixed: Vec<i16> = mix.into_iter().map(|v| v.clamp(-32768, 32767) as i16).collect();
    let wav = audio.join("meeting.wav");
    write_wav(&wav, &mixed).ok()?;
    let m4a = audio.join("meeting.m4a");
    let ok = Command::new("/usr/bin/afconvert").args(["-f", "m4af", "-d", "aac", "-b", "48000"]).arg(&wav).arg(&m4a)
        .output().map(|o| o.status.success()).unwrap_or(false) && m4a.exists();
    if ok {
        let _ = std::fs::remove_file(&wav);
        Some("meeting.m4a".into())
    } else {
        Some("meeting.wav".into())
    }
}

fn process_inner(app: &AppHandle, dir: &Path, id: &str) -> Result<(), String> {
    let s = settings::load(app);
    let names = settings::all_names(&s);
    let model = models::speech_model(app).ok_or("The speech model is not installed yet. Open Settings and download a profile.")?;
    let audio = dir.join("audio");
    let timing: Value = std::fs::read_to_string(audio.join("timing.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    let all_tracks = [("mic", "You"), ("system", "Others"), ("import", "Speaker")];
    let existing: Vec<(&str, &str, PathBuf)> = all_tracks.iter().map(|(f, who)| (*f, *who, audio.join(format!("{f}.wav")))).filter(|(_, _, p)| p.exists()).collect();
    // A recording that was cut off has a header that says it is empty. Correct it before anything reads it.
    for (n, _, p) in &existing {
        if crate::rescue::repair_wav(p).unwrap_or(false) { util::log(app, &format!("{n}: repaired a recording that was cut off")); }
    }
    let starts: Vec<(String, f64)> = existing.iter().map(|(n, _, _)| (n.to_string(), timing[*n].as_f64().unwrap_or(0.0))).collect();
    let base = starts.iter().map(|t| t.1).filter(|t| *t > 0.0).fold(f64::MAX, f64::min);
    let offset_of = |name: &str| -> f64 {
        let t = timing[name].as_f64().unwrap_or(0.0);
        if t > 0.0 && base < f64::MAX { (t - base).max(0.0) } else { 0.0 }
    };
    let wav_of = |name: &str| existing.iter().find(|x| x.0 == name).map(|x| &x.2);
    if let (true, Some(mic), Some(sys)) = (s.echo_cancellation, wav_of("mic"), wav_of("system")) {
        progress(app, id, "Removing the echo", 3);
        let mut samples = wav_samples(mic);
        match echo::remove(&mut samples, &wav_samples(sys), ((offset_of("system") - offset_of("mic")) * 16000.0) as i64) {
            Some(r) => {
                util::log(app, &format!("mic: removed the echo of the meeting: {:.0} dB quieter, {} ms late, {} stretches", r.removed_db, r.delay_ms, r.pieces));
                if let Err(e) = replace_wav(mic, &samples) { util::log(app, &format!("mic: could not save the cleaned recording: {e}")); }
            }
            None => util::log(app, "mic: no echo of the meeting"),
        }
    }
    let present: Vec<&(&str, &str, PathBuf)> = existing.iter().filter(|(_, _, p)| wav_has_sound(p)).collect();
    if present.is_empty() {
        return Err("No speech was captured in this recording.".into());
    }
    for (n, _, p) in &present {
        let mut samples = wav_samples(p);
        if let Some(gain) = boost_quiet(&mut samples) {
            util::log(app, &format!("{n}: very quiet, made {gain:.0} times louder"));
            if let Err(e) = replace_wav(p, &samples) { util::log(app, &format!("{n}: could not save the louder recording: {e}")); }
        }
    }
    update_meta(dir, json!({"status": "processing"}));
    let me_label = settings::display_name(&s);
    let steps = (present.len() * 4 + 1) as u32;
    let mut step = 0u32;
    let mut eng: Vec<Segment> = vec![];
    let mut langs = serde_json::Map::new();
    // (track name, wav, lines, speaker labels, clock offset)
    let mut done: Vec<(&str, &PathBuf, Vec<(f64, f64, String)>, Vec<String>, f64)> = vec![];
    // Lines in the language that was spoken, for tracks that are not in English.
    let mut originals: Vec<(&str, Vec<Line>)> = vec![];
    let model_name = model.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    let mut fingerprints: Vec<(String, Vec<f32>)> = vec![];
    for (name, who, wav) in present.iter().map(|x| (x.0, x.1, &x.2)) {
        progress(app, id, "Finding the language", 5 + step * 85 / steps);
        let lang = detect_language(app, &model, wav);
        step += 1;
        progress(app, id, "Writing the English transcript", 5 + step * 85 / steps);
        let base_path = dir.join(format!("tmp_{name}_{}", std::process::id()));
        let raw = run_whisper(app, &model, wav, &english_pass(lang.as_deref(), &model_name), &base_path)?;
        let samples = wav_samples(wav);
        let (mut raw, cleaned) = lines::clean(&samples, raw);
        lines::fix_times(&samples, &mut raw);
        step += 1;
        if let Some(l) = lang.as_deref().filter(|l| *l != "en" && !raw.is_empty()) {
            progress(app, id, "Writing down the original words", 5 + step * 85 / steps);
            let pass = Pass { lang: l.to_string(), translate: false, short_pieces: true };
            match run_whisper(app, &model, wav, &pass, &base_path) {
                Ok(lines) => {
                    let (mut lines, _) = lines::clean(&samples, lines);
                    lines::fix_times(&samples, &mut lines);
                    originals.push((name, lines));
                }
                // The English transcript is still worth having.
                Err(e) => util::log(app, &format!("{name}: no original text: {e}")),
            }
        }
        drop(samples);
        // A track with no words (background noise) says nothing about the language.
        if let (Some(l), false) = (lang, raw.is_empty()) { langs.insert(name.to_string(), json!(l)); }
        if cleaned != lines::Cleaned::default() {
            util::log(app, &format!("{name}: removed invented text: {} name labels, {} repeats, {} duplicate lines, {} lines in silence",
                cleaned.labels, cleaned.repeats, cleaned.duplicates, cleaned.silent));
        }
        step += 1;
        // Tell the other participants apart (your own microphone is checked against your voice below).
        let (raw, labels): (Vec<Line>, Vec<String>) = if who != "You" {
            progress(app, id, "Telling the speakers apart", 5 + step * 85 / steps);
            match diarize(app, wav) {
                Some(d) => {
                    let before = raw.len();
                    let split = lines::split_by_speaker(raw, &d.turns);
                    if split.len() > before { util::log(app, &format!("{name}: {} lines split where the speaker changes", split.len() - before)); }
                    let (lines_only, ids): (Vec<Line>, Vec<Option<u32>>) = split.into_iter().unzip();
                    let (labels, fps) = label_speakers(app, &ids, &d.voices, who);
                    fingerprints.extend(fps);
                    (lines_only, labels)
                }
                None => { let n = raw.len(); (raw, vec![who.to_string(); n]) }
            }
        } else { let n = raw.len(); (raw, vec![who.to_string(); n]) };
        step += 1;
        let raw: Vec<(f64, f64, String)> = raw.into_iter().map(|l| (l.a, l.b, l.text)).collect();
        done.push((name, wav, raw, labels, offset_of(name)));
    }
    // Your microphone also hears the other speakers when they come out of your Mac's speakers.
    // Keep only the lines in your own voice; drop echoes of the meeting audio.
    progress(app, id, "Finding your voice", 5 + step * 85 / steps);
    let verdicts: Vec<voice::Who> = match done.iter().find(|t| t.0 == "mic") {
        Some(m) => {
            let sys = done.iter().find(|t| t.0 == "system");
            let mic_lines = voice::TrackLines { wav: m.1, lines: &m.2, off: m.4 };
            let sys_lines = sys.map(|t| voice::TrackLines { wav: t.1, lines: &t.2, off: t.4 });
            voice::judge_mic(app, &mic_lines, sys_lines.as_ref())
        }
        None => vec![],
    };
    let mut orig: Vec<Segment> = vec![];
    for (name, _, raw, labels, off) in done {
        let mut known: Vec<(f64, f64, Option<(String, bool)>)> = vec![];
        let first = eng.len();
        for (i, ((a, b, t), label)) in raw.into_iter().zip(labels).enumerate() {
            let (speaker, me) = if name != "mic" { (label, false) } else {
                match verdicts.get(i).copied().unwrap_or(voice::Who::Me) {
                    voice::Who::Me => (me_label.clone(), true),
                    voice::Who::Echo => { known.push((a, b, None)); continue; }
                    voice::Who::Other => ("Other speaker".to_string(), false),
                }
            };
            known.push((a, b, Some((speaker.clone(), me))));
            eng.push(Segment { start: a + off, end: b + off, mention: mentioned(&t, &names), speaker, text: t, me });
        }
        if originals.is_empty() { continue; }
        let Some((_, lines)) = originals.iter().find(|(n, _)| *n == name) else {
            // This track was in English already.
            orig.extend_from_slice(&eng[first..]);
            continue;
        };
        for l in lines {
            // The same speaker as the English line at that moment, else the closest one in time.
            let who = speaker_for(l.a, l.b, &known).unwrap_or_else(|| {
                let gap = |k: &(f64, f64, Option<(String, bool)>)| (k.0 - l.b).max(l.a - k.1);
                known.iter().min_by(|p, q| gap(p).total_cmp(&gap(q))).and_then(|k| k.2.clone())
            });
            let Some((speaker, me)) = who else { continue };   // an echo
            orig.push(Segment { start: l.a + off, end: l.b + off, mention: mentioned(&l.text, &names), speaker, text: l.text.clone(), me });
        }
    }
    eng.sort_by(|a, b| a.start.total_cmp(&b.start));
    orig.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mic_silent = existing.iter().any(|x| x.0 == "mic") && !eng.iter().any(|x| x.me);
    progress(app, id, "Saving the audio", 92);
    let norm: Vec<(String, f64)> = existing.iter().map(|(n, _, _)| (n.to_string(), offset_of(n))).collect();
    let audio_file = build_playback_audio(&audio, &norm.iter().map(|(n, o)| (n.clone(), *o)).collect::<Vec<_>>());
    let has_audio = audio_file.is_some();
    progress(app, id, "Saving", 97);
    let title = std::fs::read_to_string(dir.join("meta.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|m| m["title"].as_str().map(|x| x.to_string())).unwrap_or_else(|| "Meeting".into());
    std::fs::write(dir.join("segments_en.json"), serde_json::to_string(&eng).unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("transcript.md"), markdown(&title, &eng)).map_err(|e| e.to_string())?;
    for f in ["segments_orig.json", "transcript_original.md"] { let _ = std::fs::remove_file(dir.join(f)); }
    if !orig.is_empty() {
        std::fs::write(dir.join("segments_orig.json"), serde_json::to_string(&orig).unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("transcript_original.md"), markdown(&title, &orig)).map_err(|e| e.to_string())?;
    }
    // The voice of each speaker, so naming a speaker later can teach Minutes to recognise them.
    let seconds = |label: &str| eng.iter().filter(|x| !x.me && x.speaker == label).map(|x| x.end - x.start).sum::<f64>();
    let voices: serde_json::Map<String, Value> = fingerprints.iter()
        .map(|(l, v)| (l.clone(), json!({"embedding": v, "seconds": seconds(l)}))).collect();
    if !voices.is_empty() { let _ = std::fs::write(dir.join("speakers.json"), serde_json::to_string(&voices).unwrap_or_default()); }
    let mentions = eng.iter().filter(|x| x.mention).count();
    update_meta(dir, json!({"status": "ready", "error": null, "recoveries": 0, "languages": langs, "mentions": mentions, "segmentCount": eng.len(), "micSilent": mic_silent,
        "speakers": speaker_count(&eng),
        "audioFile": audio_file.map(|f| format!("audio/{f}")), "processedAt": util::now_iso()}));
    // Everything is saved. Keep only the playback file; the raw per-track recordings are no longer needed.
    // Without a playback file they are the only copy of the sound, so they stay.
    if has_audio {
        for (n, _, _) in &existing { let _ = std::fs::remove_file(audio.join(format!("{n}.wav"))); }
        let _ = std::fs::remove_file(audio.join("timing.json"));
    }
    progress(app, id, "Done", 100);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn seg(a: f64, b: f64, who: &str, me: bool, t: &str) -> Segment {
        Segment { start: a, end: b, speaker: who.into(), text: t.into(), mention: false, me }
    }
    #[test]
    fn groups_same_speaker_short_pauses() {
        let s = vec![seg(1.4, 2.6, "Alex", true, "Hi."), seg(3.1, 5.0, "Alex", true, "Testing"), seg(5.0, 6.6, "Alex", true, "the app.")];
        assert_eq!(turns(&s), vec![(0, 2)]);
    }
    #[test]
    fn splits_on_other_speaker_and_long_pause() {
        let s = vec![seg(0.0, 2.0, "Alex", true, "Hi."), seg(2.5, 4.0, "Speaker 1", false, "Hello."),
                     seg(4.2, 5.0, "Speaker 1", false, "Yes."), seg(8.0, 9.0, "Speaker 1", false, "Later.")];
        assert_eq!(turns(&s), vec![(0, 0), (1, 2), (3, 3)]);
    }
    #[test]
    fn splits_unpunctuated_turn_after_50_seconds() {
        let s: Vec<Segment> = (0..12).map(|k| seg(k as f64 * 5.0, k as f64 * 5.0 + 4.8, "Speaker 1", false, "and then we")).collect();
        let t = turns(&s);
        assert!(t.len() >= 2 && t.iter().all(|(a, b)| s[*b].end - s[*a].start <= 55.0), "{t:?}");
    }
    fn names(n: &[&str]) -> Vec<String> { n.iter().map(|x| x.to_string()).collect() }
    #[test]
    fn a_name_inside_another_word_is_not_a_mention() {
        assert!(!mentioned("We need better quality here", &names(&["Ali"])));
        assert!(!mentioned("It is the same thing", &names(&["Sam"])));
    }
    #[test]
    fn whole_names_are_mentions() {
        for t in ["Ali, can you send it?", "that is ALI's task", "quality matters, Ali", "ask Jo", "یہ عمر کا کام ہے"] {
            assert!(mentioned(t, &names(&["Ali", "Jo", "عمر"])), "{t}");
        }
    }
    #[test]
    fn urdu_is_translated_in_short_pieces() {
        let p = english_pass(Some("ur"), "ggml-large-v3.bin");
        assert_eq!(p, Pass { lang: "ur".into(), translate: true, short_pieces: true });
    }
    #[test]
    fn english_and_unknown_speech_is_written_as_is() {
        let plain = Pass { lang: "en".into(), translate: false, short_pieces: false };
        assert_eq!(english_pass(Some("en"), "ggml-large-v3.bin"), plain);
        assert_eq!(english_pass(None, "ggml-large-v3.bin"), plain);
        // the turbo model was never taught to translate
        assert_eq!(english_pass(Some("ur"), "ggml-large-v3-turbo.bin"), plain);
    }
    /// 1 s of near silence and 1 s of a tone, ten times over.
    fn talk(level: i16, noise: i16) -> Vec<i16> {
        (0..20 * 16000).map(|i| { let v = if (i / 16000) % 2 == 1 { level } else { noise }; if i % 2 == 0 { v } else { -v } }).collect()
    }
    #[test]
    fn quiet_speech_is_heard_and_made_louder() {
        let d = std::env::temp_dir().join(format!("minutes-quiet-{}.wav", std::process::id()));
        let mut s = talk(50, 3); // about 0.0015: the level at which most words were lost in tests
        write_wav(&d, &s).unwrap();
        assert!(wav_has_sound(&d));
        let _ = std::fs::remove_file(&d);
        assert!(boost_quiet(&mut s).unwrap() > 5.0);
        let peak = s.iter().map(|x| x.unsigned_abs()).max().unwrap();
        assert!(peak > 400 && peak < 3000, "{peak}");
    }
    #[test]
    fn normal_speech_and_steady_noise_are_not_boosted() {
        let normal = talk(1500, 20);
        let mut s = normal.clone();
        assert_eq!(boost_quiet(&mut s), None);
        assert_eq!(s, normal);
        assert_eq!(boost_quiet(&mut vec![30i16; 160000]), None);
    }
    #[test]
    fn original_lines_get_the_speaker_of_the_english_line_at_that_time() {
        let known = vec![(0.0, 5.0, Some(("Ahmed".to_string(), false))), (5.0, 9.0, None), (9.0, 12.0, Some(("Omar".to_string(), true)))];
        assert_eq!(speaker_for(0.5, 3.0, &known), Some(Some(("Ahmed".into(), false))));
        assert_eq!(speaker_for(4.5, 8.0, &known), Some(None), "an echo stays dropped");
        assert_eq!(speaker_for(9.5, 11.0, &known), Some(Some(("Omar".into(), true))));
        assert_eq!(speaker_for(30.0, 31.0, &known), None);
    }
    #[test]
    fn renaming_changes_only_the_heading() {
        assert_eq!(retitle("# Old\n\n**A** (00:00): # Old\n", "New"), "# New\n\n**A** (00:00): # Old\n");
    }
    #[test]
    fn stereo_recordings_are_converted_and_junk_is_refused() {
        let d = std::env::temp_dir().join(format!("minutes-conv-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        // 2 s of 48 kHz stereo with sound only on the right
        let mut data = vec![];
        for i in 0..96000 { data.extend_from_slice(&0i16.to_le_bytes()); data.extend_from_slice(&(if (i / 100) % 2 == 0 { 8000i16 } else { -8000 }).to_le_bytes()); }
        let mut b = b"RIFF".to_vec(); b.extend_from_slice(&(36 + data.len() as u32).to_le_bytes()); b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes()); b.extend_from_slice(&1u16.to_le_bytes()); b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&48000u32.to_le_bytes()); b.extend_from_slice(&192000u32.to_le_bytes()); b.extend_from_slice(&4u16.to_le_bytes()); b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data"); b.extend_from_slice(&(data.len() as u32).to_le_bytes()); b.extend_from_slice(&data);
        std::fs::write(d.join("in.wav"), b).unwrap();
        convert_audio(&d.join("in.wav"), &d.join("out.wav")).unwrap();
        assert!((crate::rescue::wav_seconds(&d.join("out.wav")) - 2.0).abs() < 0.1);
        assert!(wav_has_sound(&d.join("out.wav")));
        std::fs::write(d.join("junk.mp3"), b"not audio").unwrap();
        assert!(convert_audio(&d.join("junk.mp3"), &d.join("j.wav")).is_err());
        assert!(!d.join("j.wav").exists());
    }
    #[test]
    fn splits_long_turn_at_sentence_end() {
        let s = vec![seg(0.0, 12.0, "Alex", true, "One."), seg(12.5, 24.0, "Alex", true, "two"), seg(24.5, 30.0, "Alex", true, "three.")
            , seg(30.5, 35.0, "Alex", true, "four.")];
        assert_eq!(turns(&s), vec![(0, 2), (3, 3)]);
    }
}
