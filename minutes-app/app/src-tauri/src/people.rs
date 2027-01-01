//! People you have named in your meetings. When you rename "Speaker 2" to "Ahmed", Minutes keeps Ahmed's
//! voice fingerprint (never a recording) and puts his name on his lines in later meetings.
//! Stored in `<app data>/people.json`.

use crate::{pipeline, settings, store, util, voice};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tauri::AppHandle;

/// How alike a speaker's voice must be to a known person's to get their name. In tests the same voice
/// in different recordings scored about 0.9, different people 0.15 to 0.35, but two similar voices up to
/// 0.68. A wrong name is worse than "Speaker 2", so the bar is high and the best match must also be
/// clearly ahead of the next person.
const MATCH: f32 = 0.7;
const LEAD: f32 = 0.08;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub id: String,
    pub name: String,
    pub embedding: Vec<f32>,
    /// How many meetings taught this voice.
    pub count: u32,
    pub updated_at: String,
}

fn path(app: &AppHandle) -> PathBuf { util::app_dir(app).join("people.json") }

pub fn load(app: &AppHandle) -> Vec<Person> {
    std::fs::read_to_string(path(app)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save(app: &AppHandle, people: &[Person]) -> Result<(), String> {
    std::fs::write(path(app), serde_json::to_string(people).map_err(|e| e.to_string())?).map_err(|e| format!("Could not save people: {e}"))
}

pub fn normalise(mut v: Vec<f32>) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 { for x in v.iter_mut() { *x /= n; } }
    v
}

/// The list for Settings, without fingerprints.
pub fn list(app: &AppHandle) -> Vec<Value> {
    let mut p = load(app);
    p.sort_by_key(|x| x.name.to_lowercase());
    p.iter().map(|x| json!({"id": x.id, "name": x.name, "count": x.count, "updatedAt": x.updated_at})).collect()
}

pub fn rename(app: &AppHandle, id: &str, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() { return Err("Type a name.".into()); }
    let mut people = load(app);
    if people.iter().any(|p| p.id != id && p.name.eq_ignore_ascii_case(name)) { return Err(format!("{name} is already in the list.")); }
    let p = people.iter_mut().find(|p| p.id == id).ok_or("This person is no longer in the list.")?;
    p.name = name.to_string();
    save(app, &people)
}

pub fn forget(app: &AppHandle, id: &str) -> Result<(), String> {
    let mut people = load(app);
    people.retain(|p| p.id != id);
    save(app, &people)
}

/// Finds known people among a track's speakers. Each person is given to at most one speaker, best
/// matches first. Returns speaker id → name.
pub fn recognise(app: &AppHandle, speakers: &[(u32, Vec<f32>)]) -> HashMap<u32, String> {
    let people = load(app);
    let mut pairs: Vec<(f32, u32, usize)> = vec![];
    for (id, v) in speakers {
        let scores: Vec<f32> = people.iter().map(|p| voice::cosine(v, &p.embedding)).collect();
        for (k, c) in scores.iter().enumerate() {
            let next = scores.iter().enumerate().filter(|(j, _)| *j != k).map(|(_, x)| *x).fold(f32::MIN, f32::max);
            if *c >= MATCH && *c - next >= LEAD { pairs.push((*c, *id, k)); }
        }
    }
    pairs.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = HashMap::new();
    let mut used = vec![false; people.len()];
    for (c, id, k) in pairs {
        if out.contains_key(&id) || used[k] { continue; }
        used[k] = true;
        util::log(app, &format!("recognised {} (match {:.2})", people[k].name, c));
        out.insert(id, people[k].name.clone());
    }
    for (id, v) in speakers {
        if !out.contains_key(id) {
            let best = people.iter().map(|p| voice::cosine(v, &p.embedding)).fold(f32::MIN, f32::max);
            if best > f32::MIN { util::log(app, &format!("speaker not recognised (closest match {best:.2})")); }
        }
    }
    out
}

/// Labels that stand for "someone we don't know", never saved as a person.
fn is_placeholder(name: &str, me: &str) -> bool {
    let l = name.trim().to_lowercase();
    l.is_empty() || l == "others" || l == "other speaker" || l == "speaker" || l == me.to_lowercase() || l == "you"
        || (l.starts_with("speaker ") && l[8..].trim().chars().all(|c| c.is_ascii_digit()))
}

pub fn meeting_dir(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    if id.is_empty() || id.contains('/') || id.contains("..") { return Err("Invalid meeting".into()); }
    let d = store::transcripts_dir(app).join(id);
    if d.is_dir() { Ok(d) } else { Err("Meeting not found".into()) }
}

/// Voice fingerprint of a speaker taken from the meeting's playback audio, for meetings made before
/// Minutes saved fingerprints. Uses that speaker's longest lines.
fn fingerprint_from_audio(app: &AppHandle, dir: &Path, segs: &[pipeline::Segment], label: &str) -> Option<Vec<f32>> {
    let meta: Value = std::fs::read_to_string(dir.join("meta.json")).ok().and_then(|s| serde_json::from_str(&s).ok())?;
    let audio = dir.join(meta["audioFile"].as_str()?);
    if !audio.exists() { return None; }
    let tmp = std::env::temp_dir().join(format!("minutes-voice-{}.wav", std::process::id()));
    pipeline::convert_audio(&audio, &tmp).ok()?;
    let mut lines: Vec<&pipeline::Segment> = segs.iter().filter(|s| s.speaker == label && !s.me && s.end - s.start >= 1.5).collect();
    lines.sort_by(|a, b| (b.end - b.start).partial_cmp(&(a.end - a.start)).unwrap_or(std::cmp::Ordering::Equal));
    let ranges: Vec<(f64, f64)> = lines.iter().take(12).map(|s| (s.start, s.end.min(s.start + 10.0))).collect();
    let embs = voice::embed(app, &tmp, &ranges);
    let _ = std::fs::remove_file(&tmp);
    let mut sum: Vec<f32> = vec![];
    for e in embs?.into_iter().flatten() {
        let e = normalise(e);
        if sum.is_empty() { sum = vec![0.0; e.len()]; }
        if sum.len() == e.len() { for (a, b) in sum.iter_mut().zip(&e) { *a += b; } }
    }
    if sum.is_empty() { None } else { Some(normalise(sum)) }
}

/// Adds a person's voice to the list, or blends it into what is already known about them.
fn learn(app: &AppHandle, name: &str, v: &[f32]) -> Result<(), String> {
    let mut people = load(app);
    let v = normalise(v.to_vec());
    match people.iter_mut().find(|p| p.name.eq_ignore_ascii_case(name)) {
        Some(p) if p.embedding.len() == v.len() => {
            let w = p.count.min(10) as f32;
            p.embedding = normalise(p.embedding.iter().zip(&v).map(|(a, b)| a * w + b).collect());
            p.count += 1;
            p.updated_at = util::now_iso();
        }
        Some(p) => { p.embedding = v; p.count = 1; p.updated_at = util::now_iso(); }
        None => people.push(Person { id: util::now_id(), name: name.to_string(), embedding: v, count: 1, updated_at: util::now_iso() }),
    }
    save(app, &people)
}

/// Renames a speaker in one meeting: "Speaker 2" → "Ahmed". When the new name is another speaker of the
/// same meeting, the two are merged ("Speaker 5 is really Speaker 1"). A real name is remembered, so the
/// person is recognised in later meetings. Returns whether the voice was remembered.
pub fn rename_speaker(app: &AppHandle, id: &str, from: &str, to: &str) -> Result<bool, String> {
    let to = to.trim();
    if to.is_empty() { return Err("Type a name.".into()); }
    if from == to { return Ok(false); }
    let s = settings::load(app);
    let me = settings::display_name(&s);
    let dir = meeting_dir(app, id)?;
    let seg_path = dir.join("segments_en.json");
    let mut segs: Vec<pipeline::Segment> = std::fs::read_to_string(&seg_path).ok().and_then(|t| serde_json::from_str(&t).ok())
        .ok_or("This meeting has no transcript yet.")?;
    if !segs.iter().any(|x| x.speaker == from && !x.me) {
        return Err(if segs.iter().any(|x| x.speaker == from && x.me) { "These are your own lines. Change your name in Settings.".into() } else { format!("{from} is not in this meeting.") });
    }
    if to.eq_ignore_ascii_case(&me) { return Err("That is your own name. Your lines are already found by your voice.".into()); }

    // Fingerprints: merge the two speakers' voices when they are combined.
    let sp_path = dir.join("speakers.json");
    let mut voices: serde_json::Map<String, Value> = std::fs::read_to_string(&sp_path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let get = |m: &serde_json::Map<String, Value>, k: &str| -> Option<(Vec<f32>, f64)> {
        let v = m.get(k)?;
        let e: Vec<f32> = v["embedding"].as_array()?.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).collect();
        if e.is_empty() { None } else { Some((e, v["seconds"].as_f64().unwrap_or(1.0))) }
    };
    let merged = match (get(&voices, from), get(&voices, to)) {
        (Some((a, sa)), Some((b, sb))) => {
            let (na, nb) = (normalise(a), normalise(b));
            Some((normalise(na.iter().zip(&nb).map(|(x, y)| x * sa as f32 + y * sb as f32).collect()), sa + sb))
        }
        (Some(x), None) | (None, Some(x)) => Some(x),
        (None, None) => None,
    };
    voices.remove(from);
    if let Some((e, secs)) = &merged { voices.insert(to.to_string(), json!({"embedding": e, "seconds": secs})); }

    for x in segs.iter_mut() { if x.speaker == from && !x.me { x.speaker = to.to_string(); } }
    let meta_path = dir.join("meta.json");
    let mut meta: Value = std::fs::read_to_string(&meta_path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    let title = meta["title"].as_str().unwrap_or("Meeting").to_string();
    std::fs::write(&seg_path, serde_json::to_string(&segs).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let _ = std::fs::write(dir.join("transcript.md"), pipeline::markdown(&title, &segs));
    let orig_path = dir.join("segments_orig.json");
    if let Some(mut orig) = std::fs::read_to_string(&orig_path).ok().and_then(|t| serde_json::from_str::<Vec<pipeline::Segment>>(&t).ok()) {
        for x in orig.iter_mut() { if x.speaker == from && !x.me { x.speaker = to.to_string(); } }
        std::fs::write(&orig_path, serde_json::to_string(&orig).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let _ = std::fs::write(dir.join("transcript_original.md"), pipeline::markdown(&title, &orig));
    }
    if !voices.is_empty() { let _ = std::fs::write(&sp_path, serde_json::to_string(&voices).unwrap_or_default()); }
    meta["speakers"] = json!(pipeline::speaker_count(&segs));
    let _ = std::fs::write(&meta_path, serde_json::to_string_pretty(&meta).unwrap_or_default());

    if is_placeholder(to, &me) { return Ok(false); }
    let fp = merged.map(|m| m.0).or_else(|| fingerprint_from_audio(app, &dir, &segs, to));
    match fp {
        Some(v) => { learn(app, to, &v)?; util::log(app, &format!("remembered the voice of {to}")); Ok(true) }
        None => { util::log(app, &format!("renamed to {to}, but no voice could be taken from this meeting")); Ok(false) }
    }
}
