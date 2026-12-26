use crate::APP;
use dirs::config_dir;
use log::info;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use tauri::{Manager, Wry};
use tauri_plugin_store::Store;
use tauri_plugin_store::StoreExt;

pub struct StoreWrapper(pub Mutex<Arc<Store<Wry>>>);

pub const ORIGIN: &str = "https://openrouter.ai/api/v1";

pub fn init_config(app: &mut tauri::App) {
    let config_path = get_config_path(app);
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

pub fn get_config_path(app: &mut tauri::App) -> PathBuf {
    let config_path = config_dir().unwrap();
    let config_path = config_path.join(app.config().identifier.clone());
    let config_path = config_path.join("config.json");
    info!("Load config from: {:?}", config_path);
    return config_path;
}

pub fn get_config_value(key: &str) -> Option<Value> {
    let state = APP.get().unwrap().state::<StoreWrapper>();
    let store = state.0.lock().unwrap();
    match store.get(key) {
        Some(value) => Some(value.clone()),
        None => None,
    }
}

pub fn set_config_value<T: serde::ser::Serialize>(key: &str, value: T) {
    let state = APP.get().unwrap().state::<StoreWrapper>();
    let store = state.0.lock().unwrap();
    store.set(key.to_string(), json!(value));
    store.save().unwrap();
}
