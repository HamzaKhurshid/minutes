use serde_json::json;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::process::{Command, Stdio};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tauri::{AppHandle, Emitter};

pub struct ModelFile {
    pub id: &'static str,
    pub file: &'static str,
    pub label: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

pub const SILERO: ModelFile = ModelFile {
    id: "silero",
    file: "ggml-silero-v5.1.2.bin",
    label: "Silence detector",
    url: "https://huggingface.co/ggml-org/whisper-vad/resolve/main/ggml-silero-v5.1.2.bin",
    size: 885_098,
    sha256: "29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf",
};
pub const TURBO: ModelFile = ModelFile {
    id: "turbo",
    file: "ggml-large-v3-turbo.bin",
    label: "Speech model",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo.bin",
    size: 1_624_555_275,
    sha256: "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69",
};
pub const LARGE_V3: ModelFile = ModelFile {
    id: "large",
    file: "ggml-large-v3.bin",
    label: "Speech model",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3.bin",
    size: 3_095_033_483,
    sha256: "64d182b440b98d5203c4f9bd541544d84c605196c4f7b845dfa11fb23594d1e2",
};
pub const SMALL: ModelFile = ModelFile {
    id: "small",
    file: "ggml-small.bin",
    label: "Speech model",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin",
    size: 487_601_967,
    sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
};

pub const SPEAKER_SEG: ModelFile = ModelFile {
    id: "speaker-seg",
    file: "speaker-segmentation-pyannote-3.onnx",
    label: "Speaker separation",
    url: "https://huggingface.co/csukuangfj/sherpa-onnx-pyannote-segmentation-3-0/resolve/main/model.onnx",
    size: 5_992_913,
    sha256: "220ad67ca923bef2fa91f2390c786097bf305bceb5e261d4af67b38e938e1079",
};
pub const SPEAKER_EMB: ModelFile = ModelFile {
    id: "speaker-emb",
    file: "speaker-embedding-wespeaker-campplus.onnx",
    label: "Speaker voices",
    url: "https://huggingface.co/csukuangfj/speaker-embedding-models/resolve/main/wespeaker_en_voxceleb_CAM++.onnx",
    size: 29_281_675,
    sha256: "00eddc01af58afef93d870df1138e41711619b4b7c1c505b48106ee003daa833",
};

pub fn profile_files(profile: &str) -> Vec<&'static ModelFile> {
    match profile {
        "balanced" => vec![&SILERO, &TURBO, &SPEAKER_SEG, &SPEAKER_EMB],
        "lite" => vec![&SILERO, &SMALL, &SPEAKER_SEG, &SPEAKER_EMB],
        _ => vec![&SILERO, &LARGE_V3, &SPEAKER_SEG, &SPEAKER_EMB],
    }
}

pub fn path_of(app: &AppHandle, m: &ModelFile) -> PathBuf {
    crate::util::models_dir(app).join(m.file)
}

pub fn is_installed(app: &AppHandle, m: &ModelFile) -> bool {
    std::fs::metadata(path_of(app, m)).map(|md| md.len() == m.size).unwrap_or(false)
}

pub fn status(app: &AppHandle, profile: &str) -> serde_json::Value {
    let files: Vec<_> = profile_files(profile)
        .iter()
        .map(|m| json!({"id": m.id, "file": m.file, "label": m.label, "size": m.size, "installed": is_installed(app, m)}))
        .collect();
    let ready = profile_files(profile).iter().all(|m| is_installed(app, m));
    json!({"profile": profile, "files": files, "ready": ready})
}

/// The speech model to use: the one of the chosen profile, or the best one installed until that is downloaded.
pub fn speech_model(app: &AppHandle) -> Option<PathBuf> {
    let all = [&LARGE_V3, &TURBO, &SMALL];
    let installed: Vec<&str> = all.iter().filter(|m| is_installed(app, m)).map(|m| m.id).collect();
    let id = pick_model(&crate::settings::load(app).profile, &installed)?;
    all.iter().find(|m| m.id == id).map(|m| path_of(app, m))
}

/// Which of the installed speech models (by id) to use for a profile.
pub fn pick_model(profile: &str, installed: &[&str]) -> Option<&'static str> {
    let wanted = match profile { "balanced" => "turbo", "lite" => "small", _ => "large" };
    [wanted, "large", "turbo", "small"].into_iter().find(|m| installed.contains(m))
}

pub fn vad_model(app: &AppHandle) -> Option<PathBuf> {
    if is_installed(app, &SILERO) { Some(path_of(app, &SILERO)) } else { None }
}

fn sha256_of(path: &PathBuf) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 { break; }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

fn download_one(app: &AppHandle, m: &ModelFile, cancel: &Arc<AtomicBool>, done_before: u64, total: u64, started: Instant) -> Result<(), String> {
    if is_installed(app, m) {
        return Ok(());
    }
    let dest = path_of(app, m);
    let part = dest.with_extension("bin.part");
    let mut have = std::fs::metadata(&part).map(|x| x.len()).unwrap_or(0);
    if have > m.size { let _ = std::fs::remove_file(&part); have = 0; }
    if have < m.size {
        // The macOS system curl is fast and resumes interrupted downloads; we only watch the file grow.
        let mut child = Command::new("/usr/bin/curl")
            .args(["-L", "--fail", "--silent", "--show-error", "-C", "-", "--retry", "6", "--retry-delay", "2", "--connect-timeout", "20", "-o"])
            .arg(&part)
            .arg(m.url)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Could not start the download: {e}"))?;
        let start_bytes = have;
        let t0 = Instant::now();
        loop {
            if cancel.load(Ordering::SeqCst) {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Download cancelled".into());
            }
            match child.try_wait() {
                Ok(Some(status)) => {
                    if !status.success() {
                        let mut err = String::new();
                        if let Some(mut e) = child.stderr.take() { let _ = e.read_to_string(&mut err); }
                        return Err(format!("Download failed: {}", err.trim()));
                    }
                    break;
                }
                Ok(None) => {
                    let cur = std::fs::metadata(&part).map(|x| x.len()).unwrap_or(0);
                    let overall = done_before + cur;
                    let rate = (cur.saturating_sub(start_bytes)) as f64 / t0.elapsed().as_secs_f64().max(0.5);
                    let eta = if rate > 1.0 { (total.saturating_sub(overall) as f64 / rate) as u64 } else { 0 };
                    let _ = started;
                    let _ = app.emit("models:progress", json!({"file": m.label, "downloaded": overall, "total": total, "etaSeconds": eta, "bytesPerSecond": rate as u64}));
                    std::thread::sleep(std::time::Duration::from_millis(400));
                }
                Err(e) => return Err(e.to_string()),
            }
        }
    }
    let _ = app.emit("models:progress", json!({"file": m.label, "verifying": true, "downloaded": done_before + m.size, "total": total}));
    let got = sha256_of(&part)?;
    if got != m.sha256 {
        let _ = std::fs::remove_file(&part);
        return Err(format!("The downloaded {} file failed its integrity check. Please try again.", m.label));
    }
    std::fs::rename(&part, &dest).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn download_profile(app: &AppHandle, profile: &str, cancel: Arc<AtomicBool>) -> Result<(), String> {
    let files = profile_files(profile);
    let total: u64 = files.iter().map(|m| m.size).sum();
    let mut done = 0u64;
    let started = Instant::now();
    for m in files {
        download_one(app, m, &cancel, done, total, started)?;
        done += m.size;
    }
    let _ = app.emit("models:progress", json!({"done": true, "downloaded": total, "total": total}));
    Ok(())
}

/// Downloads one model if it is missing and returns its path.
pub fn ensure(app: &AppHandle, m: &ModelFile) -> Result<PathBuf, String> {
    download_one(app, m, &Arc::new(AtomicBool::new(false)), 0, m.size, Instant::now())?;
    Ok(path_of(app, m))
}

/// The voice fingerprint model, if installed.
pub fn speaker_embedding(app: &AppHandle) -> Option<PathBuf> {
    if is_installed(app, &SPEAKER_EMB) { Some(path_of(app, &SPEAKER_EMB)) } else { None }
}

/// The two models used to tell speakers apart, if installed.
pub fn speaker_models(app: &AppHandle) -> Option<(PathBuf, PathBuf)> {
    if is_installed(app, &SPEAKER_SEG) && is_installed(app, &SPEAKER_EMB) {
        Some((path_of(app, &SPEAKER_SEG), path_of(app, &SPEAKER_EMB)))
    } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_chosen_profile_decides_the_model() {
        let all = ["large", "turbo", "small"];
        assert_eq!(pick_model("lite", &all), Some("small"));
        assert_eq!(pick_model("balanced", &all), Some("turbo"));
        assert_eq!(pick_model("quality", &all), Some("large"));
    }
    #[test]
    fn until_it_is_downloaded_the_best_installed_model_is_used() {
        assert_eq!(pick_model("lite", &["large", "turbo"]), Some("large"));
        assert_eq!(pick_model("quality", &["small"]), Some("small"));
        assert_eq!(pick_model("quality", &[]), None);
    }
}
