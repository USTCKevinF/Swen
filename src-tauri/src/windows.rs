use crate::config::get_config_value as get;
use crate::ocr::system_ocr;
use crate::screenshot::system_screenshot;

use crate::APP;
use log::{info, warn};
use mouse_position::mouse_position::{Mouse, Position};
use serde_json::json;

use tauri::Manager;
use tauri::Monitor;
// use tauri::Runtime;
use tauri::WebviewWindow;
use tauri::{AppHandle, Emitter};
use tauri_plugin_global_shortcut::{Shortcut, ShortcutEvent, ShortcutState};

// Get monitor where the mouse is currently located
// Get daemon window instance
fn get_daemon_window() -> WebviewWindow {
    let app_handle = APP.get().unwrap();
    match app_handle.get_webview_window("daemon") {
        Some(v) => v,
        None => {
            warn!("Daemon window not found, create new daemon window!");
            tauri::WebviewWindowBuilder::new(
                app_handle,
                "daemon",
                tauri::WebviewUrl::App("daemon.html".into()),
            )
            .title("Daemon")
            .visible(false)
            .build()
            .unwrap()
        }
    }
}

fn get_current_monitor(x: i32, y: i32) -> Monitor {
    info!("Mouse position: {}, {}", x, y);
    let daemon_window = get_daemon_window();
    let monitors = daemon_window.available_monitors().unwrap();

    for m in monitors {
        let size = m.size();
        let position = m.position();

        if x >= position.x
            && x <= (position.x + size.width as i32)
            && y >= position.y
            && y <= (position.y + size.height as i32)
        {
            info!("Current Monitor: {:?}", m);
            return m;
        }
    }
    warn!("Current Monitor not found, using primary monitor");
    daemon_window.primary_monitor().unwrap().unwrap()
}

// Creating a window on the mouse monitor
pub fn build_window(label: &str, title: &str) -> (WebviewWindow, bool) {
    let mouse_position = match Mouse::get_mouse_position() {
        Mouse::Position { x, y } => Position { x, y },
        Mouse::Error => {
            warn!("Mouse position not found, using (0, 0) as default");
            Position { x: 0, y: 0 }
        }
    };
    let current_monitor = get_current_monitor(mouse_position.x, mouse_position.y);
    let position = current_monitor.position();

    let app_handle = APP.get().unwrap();
    match app_handle.get_webview_window(label) {
        Some(v) => {
            info!("Window existence: {}", label);

            // 确保窗口在所有工作区可见
            v.set_visible_on_all_workspaces(true).unwrap();

            // 将窗口移动到当前鼠标所在的显示器位置
            // v.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(
            //     position.x,
            //     position.y,
            // ))).unwrap();

            // 确保窗口在当前桌面上显示
            #[cfg(target_os = "macos")]
            {
                // macOS 特定处理：先隐藏再显示可以强制窗口在当前桌面显示
                if label != "home" && v.is_visible().unwrap_or(false) {
                    v.hide().unwrap();
                }
                v.show().unwrap();
            }

            // 设置窗口焦点
            v.set_focus().unwrap();

            (v, true)
        }
        None => {
            info!("Window not existence, Creating new window: {}", label);
            let mut builder = tauri::WebviewWindowBuilder::new(
                app_handle,
                label,
                tauri::WebviewUrl::App("index.html".into()),
            )
            .position(position.x.into(), position.y.into())
            .focused(true)
            .title(title)
            .visible(false);

            // Let WebKit deliver drag/drop events to the selected-model list.
            if label == "settings" {
                builder = builder.disable_drag_drop_handler();
            }
            #[cfg(target_os = "macos")]
            {
                builder = builder
                    .title_bar_style(tauri::TitleBarStyle::Overlay)
                    .hidden_title(true);
            }
            #[cfg(not(target_os = "macos"))]
            {
                builder = builder.transparent(true).decorations(false);
            }
            let window = builder.build().unwrap();
            let _ = window.current_monitor();
            (window, false)
        }
    }
}

pub fn open_settings_window() {
    let (window, _exists) = build_window("settings", "Settings");
    window
        .set_min_size(Some(tauri::LogicalSize::new(800, 600)))
        .unwrap();
    window.set_size(tauri::LogicalSize::new(800, 600)).unwrap();
    window.center().unwrap();
    let _ = window.show();
}

pub fn open_main_window() -> (WebviewWindow, bool) {
    let (window, exists) = build_window("home", "Home");
    window
        .set_min_size(Some(tauri::LogicalSize::new(400, 300)))
        .unwrap();
    window.set_focus().unwrap();

    let remember_window_size = get("rememberSize").unwrap_or(json!(false));
    if remember_window_size == false {
        window.set_size(tauri::LogicalSize::new(500, 400)).unwrap();
    }
    let binding = get("windowPosition").unwrap_or(json!("center"));
    let window_position = binding.as_str().unwrap_or("center");
    if window_position == "center" {
        window.center().unwrap();
    } else if window_position == "followMouse" {
        let mouse_position = match Mouse::get_mouse_position() {
            Mouse::Position { x, y } => Position { x, y },
            Mouse::Error => {
                warn!("Mouse position not found, using (0, 0) as default");
                Position { x: 0, y: 0 }
            }
        };
        window
            .set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(
                mouse_position.x,
                mouse_position.y,
            )))
            .unwrap();
    } else if window_position == "remember" {
        if !exists {
            window.center().unwrap();
        }
    }
    window.show().unwrap();
    // window.set_closable(false).unwrap();
    // window.set_transparent_titlebar(true, true);
    (window, exists)
}

// A single pending slot bridges both cold WebView creation and repeated shortcuts.
// A listener takes the value atomically; stale notifications cannot replay it.
static INPUT: std::sync::Mutex<Option<serde_json::Value>> = std::sync::Mutex::new(None);
static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
#[tauri::command]
pub fn take_input(window: tauri::WebviewWindow) -> Option<serde_json::Value> {
    if window.label() != "home" {
        return None;
    }
    INPUT.lock().unwrap().take()
}
pub fn preload_home(app: &AppHandle) -> tauri::Result<()> {
    if app.get_webview_window("home").is_none() {
        tauri::WebviewWindowBuilder::new(app, "home", tauri::WebviewUrl::App("index.html".into()))
            .title("Home")
            .inner_size(500., 400.)
            .center()
            .visible(false)
            .focused(false)
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true)
            .build()?;
    }
    Ok(())
}
fn submit_text(app: &AppHandle, text: String) {
    if text.trim().is_empty() {
        return;
    }
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    *INPUT.lock().unwrap() = Some(json!({"payload":text,"requestId":id}));
    if let Some(w) = app.get_webview_window("home") {
        let _ = w.emit("input-ready", ());
    }
    let (w, _) = open_main_window();
    let _ = w.emit("input-ready", ());
}
pub fn handle_text_selection_shortcut(app: &AppHandle, _: &Shortcut, event: ShortcutEvent) {
    if event.state() != ShortcutState::Pressed {
        return;
    }
    match get_selected_text::get_selected_text() {
        Ok(text) => submit_text(app, text),
        Err(_) => warn!("未取得选中文本"),
    }
}
pub fn handle_screenshot_ocr_shortcut(app: &AppHandle, _: &Shortcut, event: ShortcutEvent) {
    if event.state() != ShortcutState::Pressed {
        return;
    }
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if system_screenshot().is_err() {
            return;
        }
        if let Ok(text) = system_ocr(handle.clone(), "auto") {
            let h = handle.clone();
            let _ = handle.run_on_main_thread(move || submit_text(&h, text));
        }
    });
}
pub fn handle_app_activation_shortcut(_: &AppHandle, _: &Shortcut, event: ShortcutEvent) {
    if event.state() == ShortcutState::Pressed {
        open_main_window();
    }
}
