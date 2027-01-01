use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

/// Small always-on-top window in the top right corner that never takes keyboard focus.
pub fn popover(app: &AppHandle, label: &str, query: &str, w: f64, h: f64) {
    popover_at(app, label, query, w, h, 46.0);
}

fn popover_at(app: &AppHandle, label: &str, query: &str, w: f64, h: f64, y: f64) {
    if let Some(win) = app.get_webview_window(label) {
        let _ = win.close();
    }
    let url = WebviewUrl::App(format!("index.html?view={}", query).into());
    let mut x = 100.0;
    if let Ok(Some(mon)) = app.primary_monitor() {
        let scale = mon.scale_factor();
        x = mon.size().width as f64 / scale - w - 20.0;
    }
    let hide = crate::settings::load(app).hide_from_screen_share;
    let built = WebviewWindowBuilder::new(app, label, url)
        .content_protected(hide)
        .title("Minutes")
        .inner_size(w, h)
        .position(x, y)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .resizable(false)
        .skip_taskbar(true)
        .focused(false)
        .visible_on_all_workspaces(true)
        .build();
    if let Err(e) = built {
        eprintln!("could not open {label}: {e}");
    }
}

/// A message under the recording timer about the recording that is running. `stop` adds a Stop button.
pub fn alert(app: &AppHandle, message: &str, stop: bool) {
    if app.get_webview_window("alert").is_some() {
        let _ = app.emit("alert:message", json!({"message": message, "stop": stop}));
        return;
    }
    popover_at(app, "alert", &format!("alert&stop={}&message={}", stop as u8, crate::recorder::urlenc(message)), 300.0, 150.0, 106.0);
}

pub fn close(app: &AppHandle, label: &str) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.close();
    }
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}
