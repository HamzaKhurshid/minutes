use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tauri::AppHandle;

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub name: String,
    pub aliases: Vec<String>,
    pub profile: String,
    pub onboarded: bool,
    pub ask_before: bool,
    pub remembered: HashMap<String, String>,
    pub transcripts_dir: Option<String>,
    pub detect_paused: bool,
    pub launch_at_login: bool,
    pub hide_from_screen_share: bool,
    /// After a call, remove the meeting sound that came out of the speakers from the microphone recording.
    pub echo_cancellation: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            name: String::new(),
            aliases: vec![],
            profile: "quality".into(),
            onboarded: false,
            ask_before: true,
            remembered: HashMap::new(),
            transcripts_dir: None,
            detect_paused: false,
            launch_at_login: true,
            hide_from_screen_share: true,
            echo_cancellation: true,
        }
    }
}

fn path(app: &AppHandle) -> std::path::PathBuf {
    crate::util::app_dir(app).join("settings.json")
}

pub fn load(app: &AppHandle) -> Settings {
    std::fs::read_to_string(path(app))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(app: &AppHandle, s: &Settings) -> Result<(), String> {
    let json = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    std::fs::write(path(app), json).map_err(|e| e.to_string())
}

/// The name shown on your own lines in transcripts.
pub fn display_name(s: &Settings) -> String {
    let n = s.name.trim();
    if n.is_empty() { "You".into() } else { n.to_string() }
}

/// Every name and spelling the user wants highlighted.
pub fn all_names(s: &Settings) -> Vec<String> {
    let mut v: Vec<String> = s.aliases.clone();
    if !s.name.trim().is_empty() {
        v.push(s.name.clone());
    }
    v.into_iter().map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()
}
