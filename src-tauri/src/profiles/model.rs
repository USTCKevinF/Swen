use crate::config;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

pub(crate) const DEEP: &str = "https://api.deepseek.com";
pub(super) const MAX_MODELS: usize = 10_000;

pub(super) fn valid_model_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 512 && !id.chars().any(|c| c.is_whitespace() || c.is_control())
}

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
    pub(super) fn new(kind: &str, name: &str, url: &str) -> Self {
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
    pub(super) fn active_only(&self) -> Book {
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
    pub(super) fn trim_model_ids(&mut self) -> bool {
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
    pub(super) fn preferences(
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
    pub(super) fn remove(&mut self, id: &str, deactivate: bool) -> Result<String, String> {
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
    pub(super) fn select(&mut self, id: &str, model: &str) -> Result<(), String> {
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

    // Edit only a fresh, unpublished book. Validate the selection before asking
    // Keychain for a new reference. Never accept a reference sent by the UI.
    pub(super) fn prepare_save(
        &mut self,
        mut provider: Provider,
        activate: Option<&str>,
        replacement: bool,
        allow_empty: bool,
    ) -> Result<(usize, String), String> {
        let prev = self.find(&provider.id);
        let previous_auth = prev.map(|p| p.auth.clone()).unwrap_or_default();
        let same = prev.filter(|p| p.url == provider.url);
        if self.active == provider.id && same.is_none() && activate.is_none() {
            return Err("平台地址已变更，请重新选择模型并保存使用".into());
        }
        provider.auth = if replacement {
            "pending".into()
        } else if allow_empty && provider.kind == "custom" {
            "anonymous".into()
        } else {
            same.filter(|p| p.configured())
                .ok_or("请填写该平台的 API 密钥")?
                .auth
                .clone()
        };
        let id = provider.id.clone();
        if self
            .providers
            .iter()
            .any(|p| p.id != id && p.name.eq_ignore_ascii_case(&provider.name))
        {
            return Err("已存在同名平台".into());
        }
        let index = if let Some(i) = self.providers.iter().position(|p| p.id == id) {
            self.providers[i] = provider;
            i
        } else {
            self.providers.push(provider);
            self.providers.len() - 1
        };
        if let Some(model) = activate {
            self.select(&id, model)?;
        }
        if !self.active.is_empty() && self.active_profile().is_none() {
            return Err("请先切换到其他模型再移除当前模型".into());
        }
        Ok((index, previous_auth))
    }
}

pub(super) fn presets() -> Book {
    Book {
        providers: vec![
            Provider::new("router", "OpenRouter", config::ORIGIN),
            Provider::new("deep", "DeepSeek", DEEP),
            Provider::new("ali", "阿里云百炼", ""),
        ],
        ..Default::default()
    }
}

pub(super) fn normalize(s: &str) -> &str {
    s.trim().trim_end_matches('/')
}

pub(super) fn validate_url(url: &str) -> Result<(), String> {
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

pub(super) fn validate(p: &Provider) -> Result<(), String> {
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
        if !valid_model_id(id) || !ids.insert(id) {
            return Err("模型 ID 无效或重复".into());
        }
    }
    if p.models.len() > MAX_MODELS
        || p.selected.iter().any(|s| !ids.contains(s.as_str()))
        || p.selected.iter().collect::<HashSet<_>>().len() != p.selected.len()
    {
        return Err("请检查已选模型列表".into());
    }
    Ok(())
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
    fn saving_reuses_only_the_matching_local_reference() {
        let mut b = one_active();
        let mut provider = b.providers[0].clone();
        provider.auth = "untrusted".into();
        let (idx, old) = b.prepare_save(provider, None, false, false).unwrap();
        assert_eq!(old, "fixture");
        assert_eq!(b.providers[idx].auth, old);

        let mut custom = Provider::new("custom-local", "local", "http://localhost:8080/v1");
        custom.kind = "custom".into();
        custom.auth = "untrusted".into();
        assert!(b.prepare_save(custom.clone(), None, false, false).is_err());
        let (idx, _) = b.prepare_save(custom.clone(), None, false, true).unwrap();
        assert_eq!(b.providers[idx].auth, "anonymous");
        custom.url = "http://localhost:9000/v1".into();
        assert!(b.prepare_save(custom, None, false, false).is_err());
    }

    #[test]
    fn a_replacement_key_cannot_silently_move_the_active_endpoint() {
        let mut b = one_active();
        let mut p = b.providers[0].clone();
        p.url = "https://example.org/v1".into();
        assert!(b.prepare_save(p, None, true, false).is_err());
        assert_eq!(b.active_profile().unwrap().url, config::ORIGIN);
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
