use crate::config::{get_config_value as get, StoreWrapper};
use crate::screenshot::selected_text;
use crate::APP;
use log::warn;
#[cfg(target_os = "macos")]
use mouse_position::mouse_position::Mouse;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Mutex,
};
#[cfg(target_os = "windows")]
use tauri::PhysicalPosition;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, WebviewWindow, WindowEvent};
#[cfg(target_os = "macos")]
use tauri::{LogicalPosition, Monitor};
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
    #[cfg(target_os = "macos")]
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
                #[cfg(target_os = "macos")]
                let p = p.to_logical::<f64>(scale);
                #[cfg(target_os = "windows")]
                let p = p.cast::<f64>();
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

#[cfg(target_os = "windows")]
fn place(
    window: &WebviewWindow,
    mouse: Point,
    desired: Geometry,
    minimum: Point,
) -> tauri::Result<()> {
    use ::windows::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONULL},
    };
    // Windows uses virtual-desktop pixels for positions, even on mixed-DPI
    // monitors. Only convert size to logical units on the chosen screen.
    let at = |[x, y]: Point| window.monitor_from_point(x, y).ok().flatten();
    let Some(screen) = desired
        .position
        .and_then(at)
        .or_else(|| at(mouse))
        .or(window.primary_monitor()?)
    else {
        return window.center();
    };
    let scale = screen.scale_factor();
    let origin = screen.position();
    let mut area = Screen {
        origin: [origin.x as f64, origin.y as f64],
        size: [screen.size().width as f64, screen.size().height as f64],
    };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the monitor is borrowed from the system, info is a live output buffer.
    unsafe {
        let monitor = MonitorFromPoint(
            POINT {
                x: origin.x,
                y: origin.y,
            },
            MONITOR_DEFAULTTONULL,
        );
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let r = info.rcWork;
            area.origin = [r.left as f64, r.top as f64];
            area.size = [(r.right - r.left) as f64, (r.bottom - r.top) as f64];
        }
    }
    let pixels = |size: Point| size.map(|value| (value * scale).round());
    let desired = Geometry {
        size: Some(pixels(desired.size.unwrap_or([500., 400.]))),
        ..desired
    };
    if let Some(([x, y], [w, h])) = layout(&[area], mouse, desired, pixels(minimum)) {
        window.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32))?;
        window.set_size(tauri::PhysicalSize::new(w as u32, h as u32))?;
    }
    Ok(())
}

fn present(window: &WebviewWindow, home: bool) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    let mouse = match Mouse::get_mouse_position() {
        Mouse::Position { x, y } => [x as f64, y as f64],
        Mouse::Error => [0., 0.],
    };
    #[cfg(target_os = "windows")]
    let mouse = window
        .cursor_position()
        .map(|p| [p.x, p.y])
        .unwrap_or([0., 0.]);
    #[cfg(target_os = "macos")]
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
    #[cfg(target_os = "macos")]
    let _ = window.set_visible_on_all_workspaces(true);
    window.set_min_size(Some(LogicalSize::new(minimum[0], minimum[1])))?;
    #[cfg(target_os = "windows")]
    place(window, mouse, desired, minimum)?;
    #[cfg(target_os = "macos")]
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
            let builder = tauri::WebviewWindowBuilder::new(
                app,
                "settings",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .visible(false)
            .disable_drag_drop_handler();
            #[cfg(target_os = "macos")]
            let builder = builder
                .title("Settings")
                .title_bar_style(tauri::TitleBarStyle::Overlay)
                .hidden_title(true);
            #[cfg(target_os = "windows")]
            let builder = builder.title("随问设置");
            match builder.build() {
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
        let builder = tauri::WebviewWindowBuilder::new(
            app,
            "home",
            tauri::WebviewUrl::App("index.html".into()),
        )
        .inner_size(500., 400.)
        .center()
        .visible(false)
        .focused(false);
        #[cfg(target_os = "macos")]
        let builder = builder
            .title("Home")
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true);
        #[cfg(target_os = "windows")]
        let builder = builder.title("随问");
        let window = builder.build()?;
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
    #[cfg(target_os = "windows")]
    {
        let source = crate::selection_win::foreground();
        let handle = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            finish_input(&handle, id, crate::selection_win::selected_text(source));
        });
    }
    #[cfg(target_os = "macos")]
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
        let result = selected_text(&handle, || INPUT.lock().unwrap().latest == id);
        finish_input(&handle, id, result);
    });
}

fn finish_input(app: &AppHandle, id: u64, result: Result<Option<String>, String>) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || match result {
        Ok(Some(text)) => submit_text(&handle, id, text),
        Ok(None) => {}
        #[cfg(target_os = "macos")]
        Err(_) => warn!("截图文字识别失败"),
        #[cfg(target_os = "windows")]
        Err(notice) => {
            // Local guidance is never entered into the request path.
            let mut pending = INPUT.lock().unwrap();
            if pending.latest != id {
                return;
            }
            pending.payload = Some(json!({"requestId":id,"notice":notice,"payload":""}));
            drop(pending);
            open_main_window(&handle);
        }
    });
}

pub(crate) fn invalidate_input() {
    INPUT.lock().unwrap().begin();
}

pub fn activate(app: &AppHandle) {
    invalidate_input();
    open_main_window(app);
}

pub fn handle_app_activation_shortcut(app: &AppHandle, _: &Shortcut, event: ShortcutEvent) {
    if event.state() == ShortcutState::Pressed {
        activate(app);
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
    fn changing_destination_invalidates_a_pending_or_queued_selection() {
        let old = INPUT.lock().unwrap().begin();
        invalidate_input();
        assert!(!INPUT.lock().unwrap().submit(old, "late OCR".to_owned()));
        let id = INPUT.lock().unwrap().begin();
        assert!(INPUT.lock().unwrap().submit(id, "selection".to_owned()));
        invalidate_input();
        assert!(INPUT.lock().unwrap().payload.is_none());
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
