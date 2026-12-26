use crate::APP;
use dirs::config_dir;
use log::info;
use serde_json::{Map, Value};
use std::sync::Arc;
use std::sync::Mutex;
use tauri::{Emitter, Manager, WebviewWindow, Wry};
use tauri_plugin_store::Store;
use tauri_plugin_store::StoreExt;

pub struct StoreWrapper(pub Mutex<Arc<Store<Wry>>>);

pub const ORIGIN: &str = "https://openrouter.ai/api/v1";

pub fn init_config(app: &mut tauri::App) {
    let config_path = config_dir()
        .unwrap()
        .join(&app.config().identifier)
        .join("config.json");
    info!("Load config from: {:?}", config_path);
    let store = app.handle().store(config_path).unwrap();
    // Pre-release builds used the hotkey_* keys. Prefer any existing main-branch binding.
    for (current, old) in [
        ("shortcut_text_selection", "hotkey_selection_get"),
        ("shortcut_screenshot_ocr", "hotkey_ocr"),
        ("shortcut_app_activation", "hotkey_call_swen"),
    ] {
        if store.get(current).is_none() {
            if let Some(value) = store.get(old) {
                store.set(current, value);
            }
        }
    }
    app.manage(StoreWrapper(Mutex::new(store)));
}

pub fn get_config_value(key: &str) -> Option<Value> {
    let state = APP.get().unwrap().state::<StoreWrapper>();
    let store = state.0.lock().unwrap();
    store.get(key)
}

pub fn require_settings(window: &WebviewWindow) -> Result<(), String> {
    if window.label() != "settings" {
        return Err("请在设置窗口操作".into());
    }
    Ok(())
}

// Hold the same lock as geometry and model settings until save or rollback completes.
pub fn save_value(key: &str, value: Value) -> Result<(), String> {
    let state = APP.get().unwrap().state::<StoreWrapper>();
    let store = state.0.lock().map_err(|_| "无法读取设置")?;
    let previous = store.get(key);
    if previous.as_ref() == Some(&value) {
        return Ok(());
    }
    store.set(key, value);
    if let Err(err) = store.save() {
        if let Some(old) = previous {
            store.set(key, old);
        } else {
            store.delete(key);
        }
        return Err(err.to_string());
    }
    Ok(())
}

fn valid_preference(key: &str, value: &Value) -> bool {
    match key {
        "language" => matches!(value.as_str(), Some("zh" | "en")),
        "windowPosition" => matches!(value.as_str(), Some("center" | "followMouse" | "remember")),
        "rememberSize" => value.is_boolean(),
        _ => false,
    }
}

// Absent or invalid values use the UI defaults. Never expose the whole config.
fn preferences(get: impl Fn(&str) -> Option<Value>) -> Map<String, Value> {
    ["language", "windowPosition", "rememberSize"]
        .into_iter()
        .filter_map(|key| {
            let value = get(key).filter(|v| valid_preference(key, v))?;
            Some((key.to_owned(), value))
        })
        .collect()
}

#[tauri::command]
pub fn load_preferences(
    state: tauri::State<'_, StoreWrapper>,
) -> Result<Map<String, Value>, String> {
    let store = state.0.lock().map_err(|_| "无法读取设置")?;
    Ok(preferences(|key| store.get(key)))
}

#[tauri::command]
pub fn save_preference(window: WebviewWindow, key: String, value: Value) -> Result<(), String> {
    require_settings(&window)?;
    if !valid_preference(&key, &value) {
        return Err("无效的通用设置".into());
    }
    save_value(&key, value.clone())?;
    if key == "language" {
        if let Err(err) = window.emit_to("home", "language_changed", value) {
            log::warn!("语言已保存，但未能通知主窗口 {err}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn preference_snapshot_preserves_false_and_excludes_other_data() {
        let data = json!({
            "language": "en", "rememberSize": false, "windowPosition": "unknown",
            "shortcut_text_selection": "Option+E", "llm.platforms": {}
        });
        assert_eq!(
            Value::Object(preferences(|key| data.get(key).cloned())),
            json!({"language": "en", "rememberSize": false})
        );
        assert!(preferences(|_| None).is_empty());
    }

    #[test]
    fn preference_writes_require_known_names_types_and_values() {
        for value in ["followMouse", "center", "remember"] {
            assert!(valid_preference("windowPosition", &json!(value)));
        }
        assert!(valid_preference("language", &json!("zh")));
        assert!(!valid_preference("rememberSize", &json!("false")));
        assert!(!valid_preference("language", &json!("remember")));
        assert!(!valid_preference(
            "shortcut_app_activation",
            &json!("Option+R")
        ));
        assert!(!valid_preference("llm.platforms", &json!({})));
    }
}
