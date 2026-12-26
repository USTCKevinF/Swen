mod catalog;
mod credentials;
mod model;
mod storage;

use crate::{config, vault, APP};
use model::{normalize, validate, validate_url};
pub(crate) use model::{Book, Provider, DEEP};
use serde_json::{json, Value};
use std::sync::Mutex;
pub(crate) use storage::{book, init};
use storage::{persist, persist_change};
use tauri::{Emitter, WebviewWindow};

// Serialize read-modify-write operations, not network requests.
static WRITE: Mutex<()> = Mutex::new(());

#[tauri::command]
pub fn load_profiles(window: WebviewWindow) -> Result<Book, String> {
    config::require_settings(&window)?;
    book()
}

#[tauri::command]
pub fn load_active_profile() -> Result<Book, String> {
    storage::active()
}

fn signal(b: &Book) {
    let _ = APP.get().unwrap().emit(
        "chat-config-saved",
        json!({"active":b.active,"model":b.model}),
    );
}

#[tauri::command]
pub fn update_model_preferences(
    window: WebviewWindow,
    id: String,
    model: String,
    thinking: Option<bool>,
    level: Option<String>,
    turns: Option<u8>,
) -> Result<Value, String> {
    config::require_settings(&window)?;
    let _lock = WRITE.lock().unwrap();
    let mut b = book()?;
    let updated = b.preferences(&id, &model, thinking, level, turns)?;
    persist(&b)?;
    signal(&b);
    Ok(updated)
}

fn changed(b: &Book) {
    let app = APP.get().unwrap();
    signal(b);
    if crate::tray::refresh(app, b).is_err() {
        log::warn!("菜单刷新失败");
    }
}

#[tauri::command]
pub fn save_provider(
    window: WebviewWindow,
    mut provider: Provider,
    new_key: String,
    activate: Option<String>,
    allow_empty: bool,
) -> Result<Book, String> {
    config::require_settings(&window)?;
    provider.name = provider.name.trim().to_string();
    provider.url = normalize(&provider.url).to_owned();
    validate(&provider)?;
    let b = {
        let _lock = WRITE.lock().unwrap();
        let mut b = book()?;

        let key = new_key.trim();
        let (index, previous) =
            b.prepare_save(provider, activate.as_deref(), !key.is_empty(), allow_empty)?;
        if !key.is_empty() {
            b.providers[index].auth = vault::put(key)?;
        }
        persist_change(&b, &previous, &b.providers[index].auth)?;
        b
    };
    changed(&b);
    Ok(b)
}

#[tauri::command]
pub fn remove_provider(
    window: WebviewWindow,
    id: String,
    deactivate: Option<bool>,
) -> Result<Book, String> {
    config::require_settings(&window)?;
    let b = {
        let _lock = WRITE.lock().unwrap();
        let mut b = book()?;
        let auth = b.remove(&id, deactivate.unwrap_or(false))?;
        persist_change(&b, &auth, "")?;
        b
    };
    changed(&b);
    Ok(b)
}

pub fn choose(id: &str, model: &str) -> Result<Book, String> {
    let b = {
        let _lock = WRITE.lock().unwrap();
        let mut b = book()?;
        b.select(id, model)?;
        persist(&b)?;
        b
    };
    changed(&b);
    Ok(b)
}

#[tauri::command]
pub fn switch_model(window: WebviewWindow, id: String, model: String) -> Result<Book, String> {
    config::require_settings(&window)?;
    choose(&id, &model)
}

pub async fn key_for(
    label: &str,
    id: &str,
    base: &str,
    provided: String,
    model: Option<&str>,
) -> Result<String, String> {
    validate_url(base)?;
    if label == "settings" && !provided.is_empty() {
        return Ok(provided);
    }
    let b = if label == "home" {
        load_active_profile()?
    } else {
        book()?
    };

    credentials::resolve(&b, label, id, base, model).await
}

#[tauri::command]
pub async fn list_models(
    window: WebviewWindow,
    id: String,
    base: String,
    api_key: String,
) -> Result<Vec<Value>, String> {
    config::require_settings(&window)?;

    let key = if base == config::ORIGIN {
        // The public OpenRouter catalog must never receive a user credential.
        String::new()
    } else {
        key_for("settings", &id, &base, api_key, None).await?
    };
    catalog::fetch(&base, key).await
}
