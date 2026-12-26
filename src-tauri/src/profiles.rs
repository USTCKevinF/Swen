use crate::{config, vault, APP};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
    time::Duration,
};
use tauri::{Emitter, Manager, WebviewWindow};
const KEY: &str = "llm.platforms";
pub const DEEP: &str = "https://api.deepseek.com";
const ALI: &str = "https://dashscope.aliyuncs.com/compatible-mode/v1";
static WRITE: Mutex<()> = Mutex::new(());
// Only the selected model and a Keychain reference are needed for chat.
static ACTIVE: Mutex<Option<Book>> = Mutex::new(None);

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub url: String,
    pub auth: String,
    pub selected: Vec<String>,
    pub models: Vec<Value>,
    pub format: String,
    pub last: String,
    pub extras: String,
    pub fetched: u64,
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Book {
    pub active: String,
    pub model: String,
    pub providers: Vec<Provider>,
}
impl Provider {
    fn new(kind: &str, name: &str, url: &str) -> Self {
        Self {
            id: kind.into(),
            kind: kind.into(),
            name: name.into(),
            url: url.into(),
            format: kind.into(),
            ..Default::default()
        }
    }
    pub fn configured(&self) -> bool {
        !self.auth.is_empty()
    }
    pub fn has(&self, id: &str) -> bool {
        self.configured() && self.selected.iter().any(|s| s == id)
    }
    pub fn label(&self, id: &str) -> String {
        self.models
            .iter()
            .find(|m| m["id"] == id)
            .and_then(|m| m["name"].as_str())
            .unwrap_or(id)
            .to_owned()
    }
}
impl Book {
    pub fn find(&self, id: &str) -> Option<&Provider> {
        self.providers.iter().find(|x| x.id == id)
    }
    pub fn active_profile(&self) -> Option<&Provider> {
        self.find(&self.active).filter(|p| p.has(&self.model))
    }
    fn active_only(&self) -> Book {
        let Some(p) = self.active_profile() else {
            return Book::default();
        };
        let Some(m) = p.models.iter().find(|m| m["id"] == self.model) else {
            return Book::default();
        };
        Book {
            active: self.active.clone(),
            model: self.model.clone(),
            providers: vec![Provider {
                id: p.id.clone(),
                name: p.name.clone(),
                kind: p.kind.clone(),
                url: p.url.clone(),
                auth: p.auth.clone(),
                selected: vec![self.model.clone()],
                models: vec![m.clone()],
                format: p.format.clone(),
                last: self.model.clone(),
                extras: p.extras.clone(),
                fetched: p.fetched,
            }],
        }
    }
    fn trim_model_ids(&mut self) -> bool {
        let dirty = |s: &str| s != s.trim();
        let mut changed = dirty(&self.model);
        if changed {
            self.model = self.model.trim().to_owned();
        }
        for p in &mut self.providers {
            if !dirty(&p.last)
                && !p.selected.iter().any(|s| dirty(s))
                && !p.models.iter().any(|m| m["id"].as_str().is_some_and(dirty))
            {
                continue;
            }
            changed = true;
            p.last = p.last.trim().to_owned();
            let mut seen = HashSet::new();
            p.selected.retain_mut(|id| {
                *id = id.trim().to_owned();
                !id.is_empty() && seen.insert(id.clone())
            });
            // The same ID may already exist in a subsequently fetched catalog.
            // Keep the canonical row's capabilities and merge the legacy preferences.
            let mut by_id = HashMap::<String, usize>::new();
            let rows = std::mem::take(&mut p.models);
            for mut m in rows {
                let Some(raw) = m["id"].as_str() else {
                    p.models.push(m);
                    continue;
                };
                let id = raw.trim().to_owned();
                if id.is_empty() {
                    continue;
                }
                let legacy = dirty(raw);
                if legacy {
                    if m["name"] == raw {
                        m["name"] = json!(id)
                    }
                    m["id"] = json!(id);
                }
                if let Some(&pos) = by_id.get(&id) {
                    let old = &mut p.models[pos];
                    if !legacy {
                        std::mem::swap(old, &mut m)
                    }
                    for field in ["thinking", "turns", "level", "manual"] {
                        if !m[field].is_null() {
                            old[field] = m[field].take()
                        }
                    }
                } else {
                    by_id.insert(id, p.models.len());
                    p.models.push(m);
                }
            }
        }
        if self.model.is_empty() && !self.active.is_empty() {
            self.active.clear();
            changed = true;
        }
        changed
    }
    fn preferences(
        &mut self,
        id: &str,
        model: &str,
        thinking: Option<bool>,
        level: Option<String>,
        turns: Option<u8>,
    ) -> Result<Value, String> {
        if id != self.active || model != self.model {
            return Err("模型已切换，请重试".into());
        }
        if turns.is_some_and(|n| !(1..=16).contains(&n))
            || level.as_deref().is_some_and(|s| {
                !matches!(
                    s,
                    "" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max"
                )
            })
        {
            return Err("模型偏好无效".into());
        }
        let m = self
            .providers
            .iter_mut()
            .find(|p| p.id == id && p.has(model))
            .and_then(|p| p.models.iter_mut().find(|m| m["id"] == model))
            .ok_or("请先选择模型")?;
        if let Some(on) = thinking {
            m["thinking"] = json!(on);
        }
        if let Some(effort) = level {
            m["level"] = json!(effort);
        }
        if let Some(n) = turns {
            m["turns"] = json!(n);
        }
        Ok(m.clone())
    }
    fn remove(&mut self, id: &str, deactivate: bool) -> Result<String, String> {
        let idx = self
            .providers
            .iter()
            .position(|p| p.id == id)
            .ok_or("平台不存在")?;
        if self.active == id {
            if !deactivate {
                return Err("请确认停用当前模型".into());
            }
            self.active.clear();
            self.model.clear();
        }
        if self.providers[idx].kind == "custom" {
            Ok(self.providers.remove(idx).auth)
        } else {
            Ok(std::mem::take(&mut self.providers[idx].auth))
        }
    }
    fn select(&mut self, id: &str, model: &str) -> Result<(), String> {
        let p = self
            .providers
            .iter_mut()
            .find(|x| x.id == id && x.has(model))
            .ok_or("请先配置平台并选择模型")?;
        p.last = model.into();
        self.active = id.into();
        self.model = model.into();
        Ok(())
    }
}
fn old(k: &str) -> String {
    config::get_config_value(k)
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}
fn presets() -> Book {
    Book {
        providers: vec![
            Provider::new("router", "OpenRouter", config::ORIGIN),
            Provider::new("deep", "DeepSeek", DEEP),
            Provider::new("ali", "阿里云百炼", ""),
        ],
        ..Default::default()
    }
}
fn normalize(s: &str) -> &str {
    s.trim().trim_end_matches('/')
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

pub fn init() -> Result<(), String> {
    if let Some(raw) = config::get_config_value(KEY) {
        let mut b: Book = serde_json::from_value(raw).map_err(|_| "平台配置无法读取")?;
        let normalized = b.trim_model_ids();
        if let Some(i) = pending_migration(&b, &old("llm.baseURL")) {
            if let Ok(id) = vault::put(old("llm.apiKey").trim()) {
                b.providers[i].auth = id.clone();
                if let Err(error) = persist(&b, true) {
                    vault::retire(&id);
                    return Err(error);
                }
                return Ok(());
            }
        }
        if normalized {
            return persist(&b, false);
        }
        *ACTIVE.lock().unwrap() = Some(b.active_only());
        return Ok(());
    }
    let mut b = presets();
    let url = normalize(&old("llm.baseURL")).to_owned();
    let mut erase = false;
    if !url.is_empty() {
        let legacy = old("llm.apiKey");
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
                    p.auth = id;
                    erase = true
                }
                Err(_) => p.auth = "legacy".into(),
            }
        }
        let model = old("llm.model").trim().to_owned();
        p.extras = old("llm.extras");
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
    let result = persist(&b, erase);
    if result.is_err() && erase {
        for p in &b.providers {
            vault::retire(&p.auth);
        }
    }
    result
}
fn persist(b: &Book, erase: bool) -> Result<(), String> {
    let holder = APP.get().unwrap().state::<config::StoreWrapper>();
    let store = holder.0.lock().unwrap();
    let prev = store.get(KEY);
    let previous_key = store.get("llm.apiKey");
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
            }
        }
        return Err("无法保存平台配置".into());
    }
    *ACTIVE.lock().unwrap() = Some(b.active_only());
    Ok(())
}
pub fn book() -> Result<Book, String> {
    serde_json::from_value(config::get_config_value(KEY).unwrap_or(Value::Null))
        .map_err(|_| "平台配置无法读取".into())
}
#[tauri::command]
pub fn load_profiles() -> Result<Book, String> {
    book()
}
#[tauri::command]
pub fn load_active_profile() -> Result<Book, String> {
    ACTIVE
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "平台尚未初始化".into())
}
fn settings(w: &WebviewWindow) -> Result<(), String> {
    if w.label() != "settings" {
        return Err("请在设置窗口操作".into());
    }
    Ok(())
}
pub fn validate_url(url: &str) -> Result<(), String> {
    let u = tauri::Url::parse(url).map_err(|_| "请填写完整的 Base URL")?;
    if !matches!(u.scheme(), "https" | "http")
        || u.host().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
        || url.chars().any(char::is_whitespace)
        || url.ends_with("/chat/completions")
        || url.ends_with("/models")
        || url.contains(['{', '}'])
    {
        return Err("请填写 API 根地址，不要包含密钥、查询参数或 /chat/completions".into());
    }
    Ok(())
}
fn validate(p: &Provider) -> Result<(), String> {
    validate_url(&p.url)?;
    if p.name.is_empty() || p.name.len() > 160 || p.name.chars().any(char::is_control) {
        return Err("请检查平台名称".into());
    }
    match p.id.as_str() {
        "router" if p.kind == "router" && p.url == config::ORIGIN => {}
        "deep"
            if p.kind == "deep"
                && matches!(p.url.as_str(), DEEP | "https://api.deepseek.com/v1") => {}
        "ali" if p.kind == "ali" && p.url.starts_with("https://") => {}
        s if s.starts_with("custom-") && p.kind == "custom" => {}
        _ => return Err("平台地址与类型不匹配".into()),
    }
    let mut ids = HashSet::new();
    for m in &p.models {
        let id = m["id"].as_str().ok_or("缺少模型 ID")?;
        if id.is_empty()
            || id.len() > 512
            || id.chars().any(|c| c.is_whitespace() || c.is_control())
            || !ids.insert(id)
        {
            return Err("模型 ID 无效或重复".into());
        }
    }
    if p.models.len() > 10000
        || p.selected.iter().any(|s| !ids.contains(s.as_str()))
        || p.selected.iter().collect::<HashSet<_>>().len() != p.selected.len()
    {
        return Err("请检查已选模型列表".into());
    }
    Ok(())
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
    settings(&window)?;
    let _lock = WRITE.lock().unwrap();
    let mut b = book()?;
    let updated = b.preferences(&id, &model, thinking, level, turns)?;
    persist(&b, false)?;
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
    settings(&window)?;
    provider.name = provider.name.trim().to_string();
    provider.url = normalize(&provider.url).to_owned();
    validate(&provider)?;
    let b = {
        let _lock = WRITE.lock().unwrap();
        let mut b = book()?;
        let prev = b.find(&provider.id).cloned();
        let same = prev.as_ref().filter(|p| p.url == provider.url);
        if b.active == provider.id && same.is_none() && activate.is_none() {
            return Err("平台地址已变更，请重新选择模型并保存使用".into());
        }
        provider.auth = same.map(|p| p.auth.clone()).unwrap_or_default();
        let replacement = !new_key.trim().is_empty();
        if replacement {
            provider.auth = "pending".into()
        } else if allow_empty && provider.kind == "custom" {
            provider.auth = "anonymous".into()
        } else if !provider.configured() {
            return Err("请填写该平台的 API 密钥".into());
        }
        let id = provider.id.clone();
        if b.providers
            .iter()
            .any(|x| x.id != id && x.name.eq_ignore_ascii_case(&provider.name))
        {
            return Err("已存在同名平台".into());
        }
        let idx = if let Some(i) = b.providers.iter().position(|p| p.id == id) {
            b.providers[i] = provider;
            i
        } else {
            b.providers.push(provider);
            b.providers.len() - 1
        };
        if let Some(selected) = activate {
            b.select(&id, &selected)?;
        }
        if !b.active.is_empty() && b.active_profile().is_none() {
            return Err("请先切换到其他模型再移除当前模型".into());
        }
        if replacement {
            b.providers[idx].auth = vault::put(new_key.trim())?
        }
        let auth = &b.providers[idx].auth;
        let prev_auth = prev.as_ref().map(|p| p.auth.as_str()).unwrap_or_default();
        if let Err(err) = persist(&b, prev_auth == "legacy" && prev_auth != auth) {
            if replacement {
                vault::retire(auth)
            }
            return Err(err);
        }
        if prev_auth != auth {
            vault::retire(prev_auth)
        }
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
    settings(&window)?;
    let b = {
        let _lock = WRITE.lock().unwrap();
        let mut b = book()?;
        let auth = b.remove(&id, deactivate.unwrap_or(false))?;
        persist(&b, auth == "legacy")?;
        vault::retire(&auth);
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
        persist(&b, false)?;
        b
    };
    changed(&b);
    Ok(b)
}
#[tauri::command]
pub fn switch_model(window: WebviewWindow, id: String, model: String) -> Result<Book, String> {
    settings(&window)?;
    choose(&id, &model)
}
pub fn key_for(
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
    if label != "settings" && (label != "home" || b.active != id || model != Some(b.model.as_str()))
    {
        return Err("模型已切换，请重新提问".into());
    }
    let Some(p) = b.find(id).filter(|p| p.url == base) else {
        if label == "settings" {
            return Ok(String::new());
        }
        return Err("平台地址已变更，请重新配置".into());
    };
    match p.auth.as_str() {
        "legacy" if normalize(&old("llm.baseURL")) == base => Ok(old("llm.apiKey")),
        "anonymous" => Ok(String::new()),
        "" if label == "settings" => Ok(String::new()),
        s if uuid::Uuid::parse_str(s).is_ok() => vault::read(s),
        _ => Err("请先配置 API 密钥".into()),
    }
}
#[tauri::command]
pub async fn list_models(
    window: WebviewWindow,
    id: String,
    base: String,
    api_key: String,
) -> Result<Vec<Value>, String> {
    settings(&window)?;
    validate_url(&base)?;
    let mut r = crate::llm::CLIENT
        .get(format!("{base}/models"))
        .timeout(Duration::from_secs(14));
    if base != config::ORIGIN {
        let key = key_for("settings", &id, &base, api_key, None)?;
        if !key.is_empty() {
            r = r.bearer_auth(key)
        }
    }
    let mut res = r.send().await.map_err(|_| "获取失败，请检查网络和地址")?;
    if !res.status().is_success() {
        return Err(format!(
            "HTTP {}，可检查密钥或手动添加模型",
            res.status().as_u16()
        ));
    }
    let mut data = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| "读取模型列表失败")? {
        if data.len() + chunk.len() > 16 * 1024 * 1024 {
            return Err("模型列表过大，请手动添加".into());
        }
        data.extend_from_slice(&chunk);
    }
    let v: Value = serde_json::from_slice(&data).map_err(|_| "平台未返回有效的模型列表")?;
    let rows = v["data"]
        .as_array()
        .or_else(|| v.as_array())
        .ok_or("请用模型 ID 手动添加")?;
    let mut out = vec![];
    for row in rows.iter().take(10000) {
        let Some(mid) = row["id"].as_str().or_else(|| row.as_str()) else {
            continue;
        };
        if mid.is_empty()
            || mid.len() > 512
            || mid.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            continue;
        }
        if let Some(modes) = row["architecture"]["output_modalities"].as_array() {
            if !modes.iter().any(|x| x == "text") {
                continue;
            }
        }
        let name = row["name"]
            .as_str()
            .unwrap_or(mid)
            .chars()
            .filter(|c| !c.is_control())
            .take(150)
            .collect::<String>();
        out.push(json!({"id":mid,"name":name,"reasoning":row["reasoning"],"effort":row["effort"]}));
    }
    if out.is_empty() {
        return Err("没有可用对话模型，可以手动输入 ID".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn one_active() -> Book {
        let mut b = presets();
        b.providers[0].auth = "fixture".into();
        b.providers[0].models = vec![json!({"id":"a","turns":5}), json!({"id":"b","level":"low"})];
        b.providers[0].selected = vec!["a".into(), "b".into()];
        b.select("router", "a").unwrap();
        b
    }
    #[test]
    fn trim_legacy_ids_without_duplicate_or_preference_loss() {
        let mut b = one_active();
        let p = &mut b.providers[0];
        p.models
            .push(json!({"id":" a ","name":" a ","turns":12,"thinking":true}));
        p.selected.insert(0, " a ".into());
        p.last = " a ".into();
        b.model = " a ".into();
        assert!(b.trim_model_ids());
        assert!(!b.trim_model_ids());
        let p = b.active_profile().unwrap();
        assert_eq!(p.selected, ["a", "b"]);
        assert_eq!(p.last, "a");
        assert_eq!(p.models.len(), 2);
        assert_eq!(p.models[0]["turns"], 12);
        assert_eq!(p.models[0]["thinking"], true);
        validate(p).unwrap();
    }
    #[test]
    fn compact_read_and_preferences_only_affect_active_model() {
        let mut b = one_active();
        assert!(b
            .preferences("router", "b", Some(true), None, None)
            .is_err());
        assert!(b.preferences("router", "a", None, None, Some(17)).is_err());
        assert!(b
            .preferences("router", "a", None, Some("unknown".into()), None)
            .is_err());
        b.preferences("router", "a", Some(false), Some("high".into()), None)
            .unwrap();
        let view = b.active_only();
        assert_eq!(view.providers.len(), 1);
        let p = view.active_profile().unwrap();
        assert_eq!(
            p.models,
            vec![json!({"id":"a","turns":5,"thinking":false,"level":"high"})]
        );
        assert_eq!(p.selected, ["a"]);
        assert_eq!(b.providers[0].models[1], json!({"id":"b","level":"low"}));
    }
    #[test]
    fn removing_active_requires_confirmation_and_never_auto_selects_another() {
        let mut b = one_active();
        assert!(b.remove("router", false).is_err());
        assert!(b.active_profile().is_some());
        assert_eq!(b.remove("router", true).unwrap(), "fixture");
        assert!(b.active.is_empty() && b.model.is_empty());
        assert!(b.active_only().providers.is_empty());
        assert_eq!(b.providers[0].selected, ["a", "b"]);
        assert!(!b.providers[0].configured());
        let mut b = one_active();
        b.providers[0].kind = "custom".into();
        b.remove("router", true).unwrap();
        assert!(b.find("router").is_none());
        assert!(b.active_profile().is_none());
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

    #[test]
    fn unselected_and_unconfigured_cannot_be_activated() {
        let mut b = presets();
        b.providers[0].models = vec![json!({"id":"a"}), json!({"id":"b"})];
        b.providers[0].selected = vec!["b".into()];
        assert!(b.select("router", "b").is_err());
        b.providers[0].auth = "test-reference".into();
        b.select("router", "b").unwrap();
        assert!(b.select("router", "a").is_err());
        assert_eq!(b.model, "b");
        assert!(b.active_profile().is_some());
        b.providers[0].selected.clear();
        assert!(b.active_profile().is_none());
    }
    #[test]
    fn reject_mismatched_endpoint_and_duplicated_picks() {
        let mut p = presets().providers.remove(0);
        p.url = "https://openrouter.ai.example/api/v1".into();
        assert!(validate(&p).is_err());
        p.url = config::ORIGIN.into();
        p.models = vec![json!({"id":"a"})];
        p.selected = vec!["a".into(), "a".into()];
        assert!(validate(&p).is_err());
        p.selected = vec!["a".into()];
        validate(&p).unwrap();
        for u in [
            "https://fake:secret@host/v1",
            "https://example.com/v1?key=a",
            "https://example.com/chat/completions",
            "file:///tmp/x",
        ] {
            assert!(validate_url(u).is_err())
        }
        validate_url("http://localhost:8080/v1").unwrap();
    }
}
