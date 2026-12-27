use super::{
    credentials::{self, legacy_string},
    model::{normalize, presets, Book, Provider, DEEP},
};
use crate::{config, vault, APP};
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::Manager;
const KEY: &str = "llm.platforms";
const ALI: &str = "https://dashscope.aliyuncs.com/compatible-mode/v1";
// Keep only the current model and its key reference in the chat path.
static ACTIVE: Mutex<Option<Book>> = Mutex::new(None);

pub(super) fn active() -> Result<Book, String> {
    ACTIVE
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "平台尚未初始化".into())
}

pub(crate) fn book() -> Result<Book, String> {
    serde_json::from_value(config::get_config_value(KEY).unwrap_or(Value::Null))
        .map_err(|_| "平台配置无法读取".into())
}

pub(super) fn persist(b: &Book) -> Result<(), String> {
    write(b, false)
}

pub(super) fn persist_change(b: &Book, previous: &str, next: &str) -> Result<(), String> {
    credentials::rotate(previous, next, |erase| write(b, erase), vault::retire)
}

fn destination(book: &Book) -> Option<(&str, &str, &str, &str)> {
    let p = book.active_profile()?;
    Some((&p.id, &p.url, &p.auth, &book.model))
}

fn write(b: &Book, erase: bool) -> Result<(), String> {
    let holder = APP.get().unwrap().state::<config::StoreWrapper>();
    let store = holder.0.lock().unwrap();
    let prev = store.get(KEY);
    let previous_key = if erase { store.get("llm.apiKey") } else { None };
    store.set(KEY, json!(b));
    if erase {
        store.set("llm.apiKey", json!(""));
    }
    if store.save().is_err() {
        if let Some(prev) = prev {
            store.set(KEY, prev)
        } else {
            store.delete(KEY);
        }
        if erase {
            if let Some(v) = previous_key {
                store.set("llm.apiKey", v)
            } else {
                store.delete("llm.apiKey");
            }
        }
        return Err("无法保存平台配置".into());
    }
    let next = b.active_only();
    let mut active = ACTIVE.lock().unwrap();
    // Invalidate both in-flight OCR/selection and results waiting in the queue
    // before the new destination can be read by the chat window.
    if active.as_ref().and_then(destination) != destination(&next) {
        crate::windows::invalidate_input();
    }
    *active = Some(next);
    Ok(())
}

// A locked Keychain during upgrade can leave a single legacy credential.
// Only retry for the original endpoint. Never replace a newly saved key.
fn pending_migration(b: &Book, base: &str) -> Option<usize> {
    let mut candidates = b
        .providers
        .iter()
        .enumerate()
        .filter(|(_, p)| p.auth == "legacy");
    let (index, p) = candidates.next()?;
    (candidates.next().is_none() && !p.url.is_empty() && p.url == normalize(base)).then_some(index)
}

pub(crate) fn init() -> Result<(), String> {
    if let Some(raw) = config::get_config_value(KEY) {
        let mut b: Book = serde_json::from_value(raw).map_err(|_| "平台配置无法读取")?;
        let normalized = b.trim_model_ids();
        if let Some(i) = pending_migration(&b, &legacy_string("llm.baseURL")) {
            if let Ok(id) = vault::put(legacy_string("llm.apiKey").trim()) {
                b.providers[i].auth = id.clone();
                return persist_change(&b, "legacy", &id);
            }
        }
        if normalized {
            return persist(&b);
        }
        *ACTIVE.lock().unwrap() = Some(b.active_only());
        return Ok(());
    }
    let mut b = presets();
    let url = normalize(&legacy_string("llm.baseURL")).to_owned();
    let mut migrated = None;
    if !url.is_empty() {
        let legacy = legacy_string("llm.apiKey");
        let id = match url.as_str() {
            config::ORIGIN => "router",
            DEEP | "https://api.deepseek.com/v1" => "deep",
            ALI => "ali",
            s if s.starts_with("https://")
                && s.ends_with(".maas.aliyuncs.com/compatible-mode/v1") =>
            {
                "ali"
            }
            _ => {
                b.providers
                    .push(Provider::new("custom-old", "自定义 API", &url));
                "custom-old"
            }
        };
        let p = b.providers.iter_mut().find(|x| x.id == id).unwrap();
        if id == "custom-old" {
            p.kind = "custom".into();
            p.format = "generic".into()
        }
        p.url = url;
        if !legacy.trim().is_empty() {
            match vault::put(legacy.trim()) {
                Ok(id) => {
                    p.auth = id.clone();
                    migrated = Some(id);
                }
                Err(_) => p.auth = "legacy".into(),
            }
        }
        let model = legacy_string("llm.model").trim().to_owned();
        p.extras = legacy_string("llm.extras");
        if !model.trim().is_empty() {
            let turns = config::get_config_value("llm.maxContextLength")
                .and_then(|v| v.as_u64())
                .unwrap_or(6)
                .clamp(1, 16);
            p.models
                .push(json!({"id":model,"name":model,"turns":turns}));
            p.selected.push(model.clone());
            p.last = model.clone();
            if p.configured() {
                b.active = id.into();
                b.model = model;
            }
        }
    }

    match migrated {
        Some(id) => persist_change(&b, "legacy", &id),
        None => persist(&b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalidate_delayed_input_on_destination_change_only() {
        let mut b = presets();
        b.active = b.providers[0].id.clone();
        b.providers[0].auth = "ref-1".into();
        b.providers[0].selected = vec!["first".into(), "second".into()];
        b.model = "first".into();
        let original = b.clone();
        b.providers[0].name = "renamed".into();
        assert_eq!(destination(&original), destination(&b));
        b.model = "second".into();
        assert_ne!(destination(&original), destination(&b));
        b.model = "first".into();
        b.providers[0].auth = "ref-2".into();
        assert_ne!(destination(&original), destination(&b));
        b.providers[0].auth = "ref-1".into();
        b.providers[0].url = "https://example.org/v1".into();
        assert_ne!(destination(&original), destination(&b));
        b.active.clear();
        assert_eq!(destination(&b), None);
    }
    #[test]
    fn retry_only_the_matching_legacy_key() {
        let mut b = presets();
        b.providers[0].auth = "legacy".into();
        b.providers[1].auth = "saved-key".into();
        assert_eq!(
            pending_migration(&b, "https://openrouter.ai/api/v1/"),
            Some(0)
        );
        assert_eq!(pending_migration(&b, DEEP), None);
        b.providers[1].auth = "legacy".into();
        assert_eq!(pending_migration(&b, config::ORIGIN), None);
        b.providers[0].auth = "saved-key".into();
        assert_eq!(pending_migration(&b, config::ORIGIN), None);
    }
}
