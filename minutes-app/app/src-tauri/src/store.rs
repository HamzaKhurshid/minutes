use crate::settings;
use serde_json::{json, Value};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub fn transcripts_dir(app: &AppHandle) -> PathBuf {
    let s = settings::load(app);
    let p = match s.transcripts_dir {
        Some(d) if !d.trim().is_empty() => PathBuf::from(d),
        _ => app.path().document_dir().unwrap_or_else(|_| PathBuf::from(".")).join("Minutes").join("Transcripts"),
    };
    let _ = std::fs::create_dir_all(&p);
    p
}

fn read_json(p: &PathBuf) -> Option<Value> {
    std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok())
}

pub fn list(app: &AppHandle) -> Vec<Value> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(transcripts_dir(app)) {
        for e in rd.flatten() {
            let dir = e.path();
            if let Some(mut m) = read_json(&dir.join("meta.json")) {
                m["id"] = json!(dir.file_name().unwrap().to_string_lossy());
                out.push(m);
            }
        }
    }
    out.sort_by(|a, b| b["startedAt"].as_str().cmp(&a["startedAt"].as_str()));
    out
}

pub fn get(app: &AppHandle, id: &str) -> Result<Value, String> {
    let dir = transcripts_dir(app).join(id);
    let mut meta = read_json(&dir.join("meta.json")).ok_or("Meeting not found")?;
    meta["id"] = json!(id);
    let audio_path = meta["audioFile"].as_str().map(|f| dir.join(f)).filter(|p| p.exists()).map(|p| p.to_string_lossy().to_string());
    Ok(json!({
        "meta": meta,
        "segmentsEn": read_json(&dir.join("segments_en.json")).unwrap_or(json!([])),
        "segmentsOrig": read_json(&dir.join("segments_orig.json")).unwrap_or(json!([])),
        "audioPath": audio_path,
        "folder": dir.to_string_lossy(),
    }))
}

pub fn delete(app: &AppHandle, id: &str) -> Result<(), String> {
    if id.contains('/') || id.contains("..") { return Err("Invalid id".into()); }
    std::fs::remove_dir_all(transcripts_dir(app).join(id)).map_err(|e| e.to_string())
}

pub fn rename(app: &AppHandle, id: &str, title: &str) -> Result<(), String> {
    if id.contains('/') || id.contains("..") { return Err("Invalid id".into()); }
    let p = transcripts_dir(app).join(id).join("meta.json");
    let mut m = read_json(&p).ok_or("Meeting not found")?;
    m["title"] = json!(title);
    std::fs::write(&p, serde_json::to_string_pretty(&m).unwrap()).map_err(|e| e.to_string())?;
    // The transcript files carry the title too.
    for f in ["transcript.md", "transcript_original.md"] {
        let f = p.with_file_name(f);
        if let Ok(t) = std::fs::read_to_string(&f) { std::fs::write(&f, crate::pipeline::retitle(&t, title)).map_err(|e| e.to_string())?; }
    }
    Ok(())
}

pub fn search(app: &AppHandle, query: &str) -> Vec<Value> {
    let q = query.trim().to_lowercase();
    let mut hits = vec![];
    if q.is_empty() { return hits; }
    for m in list(app) {
        let id = m["id"].as_str().unwrap_or("").to_string();
        let title_hit = m["title"].as_str().unwrap_or("").to_lowercase().contains(&q);
        let dir = transcripts_dir(app).join(&id);
        let mut snippet = String::new();
        for file in ["segments_en.json", "segments_orig.json"] {
            if let Some(Value::Array(segs)) = read_json(&dir.join(file)) {
                if let Some(s) = segs.iter().find(|s| s["text"].as_str().unwrap_or("").to_lowercase().contains(&q)) {
                    snippet = s["text"].as_str().unwrap_or("").to_string();
                    break;
                }
            }
        }
        if title_hit || !snippet.is_empty() {
            hits.push(json!({"id": id, "snippet": snippet}));
        }
    }
    hits
}
