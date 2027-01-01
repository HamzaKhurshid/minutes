mod echo;
mod lines;
mod models;
mod people;
mod pipeline;
mod recorder;
mod rescue;
mod settings;
mod store;
mod util;
mod voice;
mod windows;

use recorder::AppState;
use serde_json::{json, Value};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Listener, Manager, State, WindowEvent};

#[tauri::command]
fn get_state(app: AppHandle, st: State<AppState>) -> Value {
    let s = settings::load(&app);
    let rec = st.recording.lock().unwrap();
    json!({
        "settings": s,
        "models": models::status(&app, &s.profile),
        "voice": voice::status(&app),
        "recording": rec.is_some(),
        "starting": st.starting.load(Ordering::SeqCst),
        "recordingId": rec.as_ref().map(|r| r.id.clone()),
        "transcriptsDir": store::transcripts_dir(&app).to_string_lossy(),
        "version": env!("CARGO_PKG_VERSION"),
    })
}

#[tauri::command]
fn save_settings(app: AppHandle, new_settings: settings::Settings) -> Result<(), String> {
    settings::save(&app, &new_settings)?;
    allow_audio_folder(&app);
    apply_protection(&app);
    sync_autostart(&app, new_settings.launch_at_login);
    let _ = app.emit("settings:changed", json!({}));
    Ok(())
}

#[tauri::command]
fn model_status(app: AppHandle, profile: String) -> Value {
    models::status(&app, &profile)
}

#[tauri::command]
fn download_profile(app: AppHandle, st: State<AppState>, profile: String) {
    // A newer choice replaces a download that is still running.
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    std::mem::replace(&mut *st.cancel_download.lock().unwrap(), cancel.clone()).store(true, Ordering::SeqCst);
    let busy = st.downloading.clone();
    std::thread::spawn(move || {
        let _one_at_a_time = busy.lock().unwrap();
        if let Err(e) = models::download_profile(&app, &profile, cancel.clone()) {
            if !cancel.load(Ordering::SeqCst) { let _ = app.emit("models:progress", json!({"error": e})); }
        }
    });
}

#[tauri::command]
fn cancel_download(st: State<AppState>) {
    st.cancel_download.lock().unwrap().store(true, Ordering::SeqCst);
}

/// Runs the recorder helper in a permission mode and waits at most `limit` seconds, so the setup screen can never hang.
fn run_permission(arg: &str, limit: u64) -> Value {
    let child = Command::new(util::resolve_bin("minutes-capture")).arg(arg).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else { return json!({"mic": "undetermined", "screen": false, "error": "Could not start the helper"}) };
    let t0 = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if t0.elapsed().as_secs() > limit => { let _ = child.kill(); let _ = child.wait(); return json!({"mic": "undetermined", "screen": false, "timedOut": true}); }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(150)),
            Err(_) => break,
        }
    }
    let mut out = String::new();
    if let Some(mut so) = child.stdout.take() { use std::io::Read; let _ = so.read_to_string(&mut out); }
    out.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).last().unwrap_or(json!({"mic": "undetermined", "screen": false}))
}

/// Current microphone and system-audio permission state. Safe to poll.
#[tauri::command]
async fn permission_status() -> Value {
    tauri::async_runtime::spawn_blocking(|| run_permission("--status", 8)).await.unwrap_or(json!({}))
}

/// Triggers the macOS permission prompt for one source ("mic" or "system") and returns the new state.
#[tauri::command]
async fn request_permission(kind: String) -> Value {
    tauri::async_runtime::spawn_blocking(move || {
        if kind == "mic" { run_permission("--request-mic", 65) } else { run_permission("--request-screen", 12) }
    })
    .await
    .unwrap_or(json!({}))
}

#[tauri::command]
fn restart_app(app: AppHandle) {
    recorder::kill_helpers(&app);
    app.restart();
}

#[tauri::command]
fn open_privacy_settings(kind: String) {
    let url = if kind == "mic" {
        "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"
    } else {
        "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"
    };
    let _ = Command::new("open").arg(url).spawn();
}

#[tauri::command]
fn system_info() -> Value {
    let sysctl = |k: &str| -> String {
        Command::new("sysctl").args(["-n", k]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
    };
    let ram: u64 = sysctl("hw.memsize").parse().unwrap_or(0);
    json!({"ramGb": ram / (1024 * 1024 * 1024), "chip": sysctl("machdep.cpu.brand_string")})
}

#[tauri::command]
fn list_meetings(app: AppHandle) -> Vec<Value> {
    store::list(&app)
}

#[tauri::command]
fn get_meeting(app: AppHandle, id: String) -> Result<Value, String> {
    store::get(&app, &id)
}

#[tauri::command]
fn delete_meeting(app: AppHandle, id: String) -> Result<(), String> {
    let r = store::delete(&app, &id);
    let _ = app.emit("meetings:changed", json!({"id": id}));
    r
}

/// Writes a failed transcript again.
#[tauri::command]
fn retry_meeting(app: AppHandle, id: String) -> Result<(), String> {
    recorder::retry(&app, &id)
}

#[tauri::command]
fn rename_meeting(app: AppHandle, id: String, title: String) -> Result<(), String> {
    let r = store::rename(&app, &id, &title);
    let _ = app.emit("meetings:changed", json!({"id": id}));
    r
}

#[tauri::command]
fn search_meetings(app: AppHandle, query: String) -> Vec<Value> {
    store::search(&app, &query)
}

#[tauri::command]
async fn start_recording(app: AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || recorder::start(&app, "Manual recording", false))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn stop_recording(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || recorder::stop(&app)).await.map_err(|e| e.to_string())?
}

/// The popover asked the user "Transcribe this one?". accept starts recording; remember keeps the choice for that app.
#[tauri::command]
async fn prompt_answer(app: AppHandle, st: State<'_, AppState>, accept: bool, remember: bool) -> Result<(), String> {
    let name = st.prompt_app.lock().unwrap().take().unwrap_or_default();
    windows::close(&app, "prompt");
    if remember && !name.is_empty() {
        let mut s = settings::load(&app);
        s.remembered.insert(name.clone(), if accept { "always".into() } else { "never".into() });
        let _ = settings::save(&app, &s);
    }
    if accept {
        let app2 = app.clone();
        tauri::async_runtime::spawn_blocking(move || recorder::start(&app2, &name, true))
            .await
            .map_err(|e| e.to_string())??;
    }
    Ok(())
}

#[tauri::command]
fn open_main(app: AppHandle, meeting_id: Option<String>) {
    windows::show_main(&app);
    windows::close(&app, "notice");
    if let Some(id) = meeting_id {
        let _ = app.emit("open:meeting", json!({"id": id}));
    }
}

/// Records the 25-second voice sample and saves your voice fingerprint.
#[tauri::command]
async fn record_voice_sample(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let r = voice::record_sample(&app);
        if let Err(e) = &r { util::log(&app, &format!("voice sample failed: {e}")); }
        let _ = app.emit("settings:changed", json!({}));
        r
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn forget_voice(app: AppHandle) -> Result<(), String> {
    let r = voice::forget(&app);
    let _ = app.emit("settings:changed", json!({}));
    r
}

#[tauri::command]
fn rename_speaker(app: AppHandle, id: String, from: String, to: String) -> Result<bool, String> {
    let r = people::rename_speaker(&app, &id, &from, &to);
    let _ = app.emit("meetings:changed", json!({"id": id}));
    let _ = app.emit("people:changed", json!({}));
    r
}

#[tauri::command]
fn list_people(app: AppHandle) -> Vec<Value> {
    people::list(&app)
}

#[tauri::command]
fn rename_person(app: AppHandle, id: String, name: String) -> Result<(), String> {
    let r = people::rename(&app, &id, &name);
    let _ = app.emit("people:changed", json!({}));
    r
}

#[tauri::command]
fn forget_person(app: AppHandle, id: String) -> Result<(), String> {
    let r = people::forget(&app, &id);
    let _ = app.emit("people:changed", json!({}));
    r
}

#[tauri::command]
fn reveal_folder(path: String) {
    let _ = Command::new("open").arg(path).spawn();
}

#[tauri::command]
async fn import_wav(app: AppHandle, path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let src = std::path::PathBuf::from(&path);
        if !src.exists() { return Err("File not found".to_string()); }
        let id = util::now_id();
        let dir = store::transcripts_dir(&app).join(&id);
        std::fs::create_dir_all(dir.join("audio")).map_err(|e| e.to_string())?;
        let wav = dir.join("audio").join("import.wav");
        if let Err(e) = pipeline::convert_audio(&src, &wav) {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(e);
        }
        let title = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or("Imported recording".into());
        let meta = json!({"title": title, "app": "Imported recording", "startedAt": util::now_iso(), "status": "processing", "durationSeconds": rescue::wav_seconds(&wav) as u64});
        std::fs::write(dir.join("meta.json"), serde_json::to_string_pretty(&meta).unwrap()).map_err(|e| e.to_string())?;
        let _ = app.emit("meetings:changed", json!({"id": id}));
        recorder::process_in_background(&app, dir);
        Ok(id)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Keeps Minutes' windows out of screen shares and screenshots (where macOS honours it).
fn apply_protection(app: &AppHandle) {
    let hide = settings::load(app).hide_from_screen_share;
    for (_, w) in app.webview_windows() {
        let _ = w.set_content_protected(hide);
    }
}

/// Lets the window play audio files from the transcripts folder.
fn allow_audio_folder(app: &AppHandle) {
    let _ = app.asset_protocol_scope().allow_directory(store::transcripts_dir(app), true);
}

/// Makes macOS open Minutes at login (or not), matching the setting.
fn sync_autostart(app: &AppHandle, want: bool) {
    let mgr = app.autolaunch();
    let on = mgr.is_enabled().unwrap_or(false);
    if want && !on { let _ = mgr.enable(); }
    if !want && on { let _ = mgr.disable(); }
}

/// The menu bar menu for the current moment: it changes while a recording starts, runs and is transcribed,
/// and when meeting detection is paused.
fn tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let st: State<AppState> = app.state();
    let starting = st.starting.load(Ordering::SeqCst);
    let rec = st.recording.lock().unwrap().as_ref().map(|r| (r.started.elapsed().as_secs(), r.title.clone()));
    let paused = settings::load(app).detect_paused;
    let processing = st.processing.load(Ordering::SeqCst);

    let menu = Menu::new(app)?;
    // A status line at the top, so the menu always says what Minutes is doing.
    let status = if starting { "Starting the recording…".to_string() }
        else if let Some((secs, title)) = &rec { format!("● Recording: {} ({} min)", title, secs / 60) }
        else if processing > 0 { format!("Writing {} transcript{}…", processing, if processing == 1 { "" } else { "s" }) }
        else if paused { "Meeting detection is paused".to_string() }
        else { "Waiting for a meeting".to_string() };
    menu.append(&MenuItem::with_id(app, "status", status, false, None::<&str>)?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "open", "Open Minutes", true, None::<&str>)?)?;
    if rec.is_some() {
        menu.append(&MenuItem::with_id(app, "stop", "Stop recording", true, None::<&str>)?)?;
    } else {
        menu.append(&MenuItem::with_id(app, "start", if starting { "Starting…" } else { "Start recording now" }, !starting, None::<&str>)?)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "pause", if paused { "Resume meeting detection" } else { "Pause meeting detection" }, true, None::<&str>)?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "quit", "Quit Minutes", true, Some("Cmd+Q"))?)?;
    Ok(menu)
}

/// Rebuilds the menu bar menu (on the main thread, as macOS requires).
pub fn refresh_tray(app: &AppHandle) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let (Some(tray), Ok(menu)) = (a.tray_by_id("minutes"), tray_menu(&a)) {
            let _ = tray.set_menu(Some(menu));
            let rec = a.state::<AppState>().recording.lock().unwrap().is_some();
            let _ = tray.set_tooltip(Some(if rec { "Minutes · recording" } else { "Minutes" }));
        }
    });
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = tray_menu(app)?;
    let mut b = TrayIconBuilder::with_id("minutes").menu(&menu).tooltip("Minutes").icon_as_template(true);
    if let Ok(icon) = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png")) {
        b = b.icon(icon);
    } else if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.on_menu_event(|app, event| match event.id.as_ref() {
        "open" => windows::show_main(app),
        "start" => {
            let a = app.clone();
            std::thread::spawn(move || { let _ = recorder::start(&a, "Manual recording", false); });
        }
        "stop" => {
            let a = app.clone();
            std::thread::spawn(move || { let _ = recorder::stop(&a); });
        }
        "pause" => {
            let mut s = settings::load(app);
            s.detect_paused = !s.detect_paused;
            let _ = settings::save(app, &s);
            let _ = app.emit("settings:changed", json!({}));
        }
        "quit" => {
            recorder::kill_helpers(app);
            app.exit(0);
        }
        _ => {}
    })
    .build(app)?;
    // Keep the menu in step with everything that changes it.
    for ev in ["recording:state", "settings:changed", "meetings:changed"] {
        let a = app.clone();
        app.listen_any(ev, move |_| refresh_tray(&a));
    }
    // The "started N min ago" line ticks over once a minute while recording.
    let a = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
        if recorder::is_recording(&a) { refresh_tray(&a); }
    });
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            get_state, save_settings, model_status, download_profile, cancel_download, permission_status, request_permission, restart_app,
            open_privacy_settings, system_info, list_meetings, get_meeting, delete_meeting, retry_meeting, rename_meeting, search_meetings,
            start_recording, stop_recording, prompt_answer, open_main, reveal_folder, import_wav,
            record_voice_sample, forget_voice, rename_speaker, list_people, rename_person, forget_person
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    let _ = window.hide();
                    api.prevent_close();
                }
            }
        })
        .setup(|app| {
            // Two copies would record and transcribe the same meetings twice (macOS can open Minutes both as a
            // login item and when it reopens your apps). The copy that comes second closes.
            match rescue::single_instance(&util::app_dir(app.handle()).join("running.lock"), std::time::Duration::from_secs(12)) {
                Some(lock) => { app.manage(lock); }
                None => { util::log(app.handle(), "Minutes is already running; closing this copy"); std::process::exit(0); }
            }
            // Menu bar only: no Dock icon, and the app keeps running in the background.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            allow_audio_folder(app.handle());
            apply_protection(app.handle());
            build_tray(app.handle())?;
            recorder::recover_unfinished(app.handle());
            recorder::start_detector(app.handle());
            recorder::start_supervisor(app.handle());
            #[cfg(debug_assertions)]
            if let Ok(wav) = std::env::var("MINUTES_SELFTEST") {
                // Developer check: transcribe a wav file end to end, print the result and quit.
                let a = app.handle().clone();
                std::thread::spawn(move || {
                    let id = util::now_id();
                    let dir = store::transcripts_dir(&a).join(&id);
                    let _ = std::fs::create_dir_all(dir.join("audio"));
                    let src = std::path::PathBuf::from(&wav);
                    if src.is_dir() {
                        // A folder with mic.wav / system.wav (and optional timing.json): a simulated meeting.
                        for f in ["mic.wav", "system.wav", "timing.json"] { let _ = std::fs::copy(src.join(f), dir.join("audio").join(f)); }
                    } else {
                        let _ = std::fs::copy(&wav, dir.join("audio").join("import.wav"));
                    }
                    let _ = std::fs::write(dir.join("meta.json"), json!({"title": "selftest", "startedAt": util::now_iso(), "status": "processing"}).to_string());
                    let r = pipeline::process(&a, &dir);
                    println!("SELFTEST result={:?} dir={}", r, dir.display());
                    // Optional: MINUTES_SELFTEST_NAMES="Speaker 1=Ann;Speaker 2=Bob" names speakers afterwards.
                    if std::env::var("MINUTES_SELFTEST_OLD").is_ok() { let _ = std::fs::remove_file(dir.join("speakers.json")); }
                    if let Ok(names) = std::env::var("MINUTES_SELFTEST_NAMES") {
                        for pair in names.split(';').filter_map(|p| p.split_once('=')) {
                            println!("SELFTEST rename {} -> {}: {:?}", pair.0, pair.1, people::rename_speaker(&a, &id, pair.0, pair.1));
                        }
                    }
                    a.exit(0);
                });
            }
            let s = settings::load(app.handle());
            sync_autostart(app.handle(), s.launch_at_login);
            // Opened by macOS at login: stay in the menu bar without opening a window.
            let hidden = std::env::args().any(|a| a == "--hidden");
            if !hidden || !s.onboarded {
                windows::show_main(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Minutes")
        .run(|app, event| {
            if let tauri::RunEvent::Reopen { .. } = event {
                windows::show_main(app);
            }
            if let tauri::RunEvent::Exit = event {
                recorder::kill_helpers(app);
            }
        });
}
