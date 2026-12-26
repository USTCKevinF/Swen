use crate::config::{get_config_value as get, StoreWrapper};
use crate::ocr::recognize;
use crate::screenshot::system_screenshot;
use crate::APP;
use log::warn;
use mouse_position::mouse_position::Mouse;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Mutex,
};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Monitor, WebviewWindow, WindowEvent,
};
use tauri_plugin_global_shortcut::{Shortcut, ShortcutEvent, ShortcutState};

type Point = [f64; 2];

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Geometry {
    position: Option<Point>,
    size: Option<Point>,
}

#[derive(Clone, Copy)]
struct Screen {
    origin: Point,
    size: Point,
}

impl Screen {
    // Quartz mouse locations are in points. Tauri reports physical pixels with
    // each display's own scale, including for negative display origins.
    fn from_monitor(m: &Monitor) -> Self {
        let origin = m.position().to_logical::<f64>(m.scale_factor());
        let size = m.size().to_logical::<f64>(m.scale_factor());
        Self {
            origin: [origin.x, origin.y],
            size: [size.width, size.height],
        }
    }

    fn contains(&self, [x, y]: Point) -> bool {
        let [left, top] = self.origin;
        x >= left && x < left + self.size[0] && y >= top && y < top + self.size[1]
    }
}

fn layout(
    screens: &[Screen],
    mouse: Point,
    desired: Geometry,
    minimum: Point,
) -> Option<(Point, Point)> {
    let at = |point| screens.iter().find(|s| s.contains(point));
    let remembered = desired.position.filter(|&p| at(p).is_some());
    let screen = remembered
        .and_then(at)
        .or_else(|| at(mouse))
        .or_else(|| screens.first())?;
    let [left, top] = screen.origin;
    let [width, height] = screen.size;
    let [w, h] = desired.size.unwrap_or([500., 400.]);
    let w = w.min(width).max(minimum[0]);
    let h = h.min(height).max(minimum[1]);
    let [x, y] = remembered.unwrap_or([left + (width - w) / 2., top + (height - h) / 2.]);
    let x = x.clamp(left, left + (width - w).max(0.));
    let y = y.clamp(top, top + (height - h).max(0.));
    Some(([x, y], [w, h]))
}

const GEOMETRY_KEY: &str = "homeGeometry";
static LAST_GEOMETRY: Mutex<Option<Geometry>> = Mutex::new(None);
static CHANGE: AtomicU64 = AtomicU64::new(0);

fn saved_geometry() -> Geometry {
    *LAST_GEOMETRY.lock().unwrap().get_or_insert_with(|| {
        get(GEOMETRY_KEY)
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default()
    })
}

fn track_geometry(window: &WebviewWindow) {
    let app = window.app_handle().clone();
    window.on_window_event(move |event| {
        if !matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_)) {
            return;
        }
        let Some(w) = app.get_webview_window("home") else {
            return;
        };
        if !w.is_visible().unwrap_or(false) || w.is_minimized().unwrap_or(false) {
            return;
        }
        let Ok(scale) = w.scale_factor() else {
            return;
        };
        let mut next = saved_geometry();
        match event {
            WindowEvent::Moved(p) if get("windowPosition") == Some(json!("remember")) => {
                let p = p.to_logical::<f64>(scale);
                next.position = Some([p.x, p.y]);
            }
            WindowEvent::Resized(s) if get("rememberSize") == Some(json!(true)) => {
                let s = s.to_logical::<f64>(scale);
                if s.width < 400. || s.height < 300. {
                    return;
                }
                next.size = Some([s.width, s.height]);
            }
            _ => return,
        }
        // Use the in-memory value immediately, coalesce disk writes during drags.
        if LAST_GEOMETRY.lock().unwrap().replace(next) == Some(next) {
            return;
        }
        let id = CHANGE.fetch_add(1, Ordering::Relaxed) + 1;
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(220)).await;
            if CHANGE.load(Ordering::Relaxed) != id {
                return;
            }
            let state = app.state::<StoreWrapper>();
            let Ok(store) = state.0.lock() else {
                return;
            };
            store.set(GEOMETRY_KEY, json!(next));
            if let Err(err) = store.save() {
                warn!("保存窗口位置失败 {err}");
            }
        });
    });
}

fn present(window: &WebviewWindow, home: bool) -> tauri::Result<()> {
    let mouse = match Mouse::get_mouse_position() {
        Mouse::Position { x, y } => [x as f64, y as f64],
        Mouse::Error => [0., 0.],
    };
    let screens: Vec<_> = window
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(Screen::from_monitor)
        .collect();
    let mut desired = Geometry::default();
    let minimum = if home {
        let saved = saved_geometry();
        if get("rememberSize") == Some(json!(true)) {
            desired.size = saved.size;
        }
        desired.position = match get("windowPosition").as_ref().and_then(|v| v.as_str()) {
            Some("followMouse") => Some(mouse),
            Some("remember") => saved.position,
            _ => None,
        };
        [400., 300.]
    } else {
        desired.size = Some([800., 600.]);
        [800., 600.]
    };
    let _ = window.set_visible_on_all_workspaces(true);
    window.set_min_size(Some(LogicalSize::new(minimum[0], minimum[1])))?;
    if let Some(([x, y], [w, h])) = layout(&screens, mouse, desired, minimum) {
        window.set_size(LogicalSize::new(w, h))?;
        window.set_position(LogicalPosition::new(x, y))?;
    } else {
        let _ = window.center();
    }
    if window.is_minimized().unwrap_or(false) {
        window.unminimize()?;
    }
    window.show()?;
    window.set_focus()
}

pub fn open_settings_window() {
    let app = APP.get().unwrap();
    let window = match app.get_webview_window("settings") {
        Some(w) => w,
        None => {
            let result = tauri::WebviewWindowBuilder::new(
                app,
                "settings",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .title("Settings")
            .visible(false)
            .disable_drag_drop_handler()
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true)
            .build();
            match result {
                Ok(w) => w,
                Err(err) => {
                    warn!("创建设置窗口失败 {err}");
                    return;
                }
            }
        }
    };
    if let Err(err) = present(&window, false) {
        warn!("显示设置窗口失败 {err}");
    }
}

pub fn preload_home(app: &AppHandle) -> tauri::Result<()> {
    if app.get_webview_window("home").is_none() {
        let window = tauri::WebviewWindowBuilder::new(
            app,
            "home",
            tauri::WebviewUrl::App("index.html".into()),
        )
        .title("Home")
        .inner_size(500., 400.)
        .center()
        .visible(false)
        .focused(false)
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
        .build()?;
        track_geometry(&window);
    }
    Ok(())
}

fn open_main_window(app: &AppHandle) {
    if let Err(err) = preload_home(app) {
        warn!("创建主窗口失败 {err}");
        return;
    }
    if let Some(window) = app.get_webview_window("home") {
        if let Err(err) = present(&window, true) {
            warn!("显示主窗口失败 {err}");
        }
        let _ = window.emit("input-ready", ());
    }
}

// Allocate the sequence before starting OCR. A late result must not overwrite
// either a newer selection or a blank window opened by the activation shortcut.
#[derive(Default)]
struct PendingInput {
    latest: u64,
    payload: Option<serde_json::Value>,
}

impl PendingInput {
    fn begin(&mut self) -> u64 {
        self.latest += 1;
        self.payload = None;
        self.latest
    }
    fn submit(&mut self, id: u64, text: String) -> bool {
        if id != self.latest || text.trim().is_empty() {
            return false;
        }
        self.payload = Some(json!({"payload":text,"requestId":id}));
        true
    }
}
static INPUT: Mutex<PendingInput> = Mutex::new(PendingInput {
    latest: 0,
    payload: None,
});

#[tauri::command]
pub fn take_input(window: WebviewWindow) -> Option<serde_json::Value> {
    if window.label() != "home" {
        return None;
    }
    INPUT.lock().unwrap().payload.take()
}

fn submit_text(app: &AppHandle, id: u64, text: String) {
    let ready = INPUT.lock().unwrap().submit(id, text);
    if ready {
        open_main_window(app);
    }
}

pub fn handle_text_selection_shortcut(app: &AppHandle, _: &Shortcut, event: ShortcutEvent) {
    if event.state() != ShortcutState::Pressed {
        return;
    }
    let id = INPUT.lock().unwrap().begin();
    match get_selected_text::get_selected_text() {
        Ok(text) => submit_text(app, id, text),
        Err(_) => warn!("未取得选中文本"),
    }
}

pub fn handle_screenshot_ocr_shortcut(app: &AppHandle, _: &Shortcut, event: ShortcutEvent) {
    if event.state() != ShortcutState::Pressed {
        return;
    }
    let id = INPUT.lock().unwrap().begin();
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Ok(capture) = system_screenshot() else {
            return;
        };
        if INPUT.lock().unwrap().latest != id {
            return;
        }
        if let Ok(text) = recognize(&handle, &capture.0, "auto") {
            let h = handle.clone();
            let _ = handle.run_on_main_thread(move || submit_text(&h, id, text));
        }
    });
}

pub fn handle_app_activation_shortcut(app: &AppHandle, _: &Shortcut, event: ShortcutEvent) {
    if event.state() == ShortcutState::Pressed {
        INPUT.lock().unwrap().begin();
        open_main_window(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_ocr_cannot_reopen_or_overwrite_new_input() {
        let mut pending = PendingInput::default();
        let ocr = pending.begin();
        let newer = pending.begin();
        assert!(pending.submit(newer, "new".into()));
        assert!(!pending.submit(ocr, "old".into()));
        assert_eq!(pending.payload.take().unwrap()["payload"], "new");
        pending.begin();
        assert!(!pending.submit(newer, "late".into()));
        assert!(pending.payload.is_none());
    }

    #[test]
    fn layout_uses_pointer_display_and_recovers_from_disconnect() {
        let screens = [
            Screen {
                origin: [0., 0.],
                size: [1440., 900.],
            },
            Screen {
                origin: [-1920., -100.],
                size: [1920., 1080.],
            },
        ];
        let min = [400., 300.];
        let mouse = [-2., 970.];
        assert_eq!(
            layout(&screens, mouse, Geometry::default(), min),
            Some(([-1210., 240.], [500., 400.]))
        );
        let follow = Geometry {
            position: Some(mouse),
            size: None,
        };
        assert_eq!(
            layout(&screens, mouse, follow, min),
            Some(([-500., 580.], [500., 400.]))
        );
        let saved = Geometry {
            position: Some([-1500., 30.]),
            size: Some([800., 500.]),
        };
        assert_eq!(
            layout(&screens, [0., 0.], saved, min),
            Some(([-1500., 30.], [800., 500.]))
        );
        assert_eq!(
            layout(&screens[..1], [0., 0.], saved, min),
            Some(([320., 200.], [800., 500.]))
        );
        assert_eq!(layout(&[], mouse, saved, min), None);
    }
}
