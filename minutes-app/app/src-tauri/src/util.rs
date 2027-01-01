use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub fn app_dir(app: &AppHandle) -> PathBuf {
    // Developer builds can use a separate data folder so tests never touch real settings.
    #[cfg(debug_assertions)]
    if let Ok(d) = std::env::var("MINUTES_DATA_DIR") {
        let p = PathBuf::from(d);
        let _ = std::fs::create_dir_all(&p);
        return p;
    }
    let p = app.path().app_data_dir().expect("app data dir");
    let _ = std::fs::create_dir_all(&p);
    p
}

pub fn models_dir(app: &AppHandle) -> PathBuf {
    let p = app_dir(app).join("models");
    let _ = std::fs::create_dir_all(&p);
    p
}

/// Finds a helper program: next to the app binary when bundled, or in src-tauri/binaries during development.
pub fn resolve_bin(name: &str) -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let a = dir.join(name);
            if a.exists() {
                return a;
            }
            let b = dir.join("../Resources").join(name);
            if b.exists() {
                return b;
            }
        }
    }
    PathBuf::from(format!("{}/binaries/{}-aarch64-apple-darwin", env!("CARGO_MANIFEST_DIR"), name))
}

pub fn now_id() -> String {
    chrono::Local::now().format("%Y-%m-%d_%H%M%S").to_string()
}

pub fn now_iso() -> String {
    chrono::Local::now().to_rfc3339()
}

/// Appends a line to ~/Library/Application Support/com.minutes.app/minutes.log (for troubleshooting).
pub fn log(app: &AppHandle, msg: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(app_dir(app).join("minutes.log")) {
        let _ = writeln!(f, "{} {}", chrono::Local::now().format("%F %T"), msg);
    }
}

/// Finds a bundled resource file (inside the app's Resources folder, or src-tauri/resources during development).
pub fn resolve_resource(rel: &str) -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let a = dir.join("../Resources").join(rel);
            if a.exists() { return a; }
        }
    }
    PathBuf::from(format!("{}/resources/{}", env!("CARGO_MANIFEST_DIR"), rel))
}

/// Stops the Mac from falling asleep by itself while this exists. (Closing the lid still works as usual.)
pub struct KeepAwake(Option<std::process::Child>);

impl KeepAwake {
    pub fn new() -> Self {
        // -w: macOS also ends it when Minutes closes for any reason.
        KeepAwake(std::process::Command::new("/usr/bin/caffeinate").args(["-i", "-w", &std::process::id().to_string()]).spawn().ok())
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        if let Some(c) = self.0.as_mut() { let _ = c.kill(); let _ = c.wait(); }
    }
}
