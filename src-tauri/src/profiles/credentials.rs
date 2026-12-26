use super::{model::normalize, Book};
use crate::{config, vault};

pub(super) fn legacy_string(k: &str) -> String {
    config::get_config_value(k)
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

// Resolve the reference before touching Keychain. A stale selection or a new
// endpoint must never inherit the credentials for a previous request.
fn reference<'a>(
    b: &'a Book,
    label: &str,
    id: &str,
    base: &str,
    model: Option<&str>,
) -> Result<&'a str, String> {
    if label != "settings" && (label != "home" || b.active != id || model != Some(b.model.as_str()))
    {
        return Err("模型已切换，请重新提问".into());
    }
    let Some(p) = b.find(id).filter(|p| p.url == base) else {
        if label == "settings" {
            return Ok("");
        }
        return Err("平台地址已变更，请重新配置".into());
    };

    Ok(&p.auth)
}

pub(super) async fn resolve(
    b: &Book,
    label: &str,
    id: &str,
    base: &str,
    model: Option<&str>,
) -> Result<String, String> {
    match reference(b, label, id, base, model)? {
        "legacy" if normalize(&legacy_string("llm.baseURL")) == base => {
            Ok(legacy_string("llm.apiKey"))
        }
        "anonymous" => Ok(String::new()),
        "" if label == "settings" => Ok(String::new()),
        s if uuid::Uuid::parse_str(s).is_ok() => {
            // Security.framework can block waiting for the user. Do not block
            // async dispatch or start an HTTP request in the blocking task.
            let account = s.to_owned();
            tokio::task::spawn_blocking(move || vault::read(&account))
                .await
                .map_err(|_| "无法读取平台密钥")?
        }
        _ => Err("请先配置 API 密钥".into()),
    }
}

// On success only the previous key can be retired. On failure only the new one
// can be retired. The vault ignores non-UUID markers such as "anonymous".
pub(super) fn rotate(
    previous: &str,
    next: &str,
    publish: impl FnOnce(bool) -> Result<(), String>,
    retire: impl FnOnce(&str),
) -> Result<(), String> {
    if previous == next {
        return publish(false);
    }
    let result = publish(previous == "legacy");
    retire(if result.is_ok() { previous } else { next });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::model::presets;
    #[test]
    fn a_stale_model_or_changed_url_cannot_reuse_a_key() {
        let mut b = presets();
        let url = config::ORIGIN;
        b.providers[0].auth = "fixture".into();
        b.providers[0].selected.push("a".into());
        b.select("router", "a").unwrap();
        assert_eq!(
            reference(&b, "home", "router", url, Some("a")).unwrap(),
            "fixture"
        );
        assert!(reference(&b, "home", "router", url, Some("b")).is_err());
        assert!(reference(&b, "home", "router", "https://example.org", Some("a")).is_err());
        assert!(reference(&b, "other", "router", url, Some("a")).is_err());
        assert_eq!(
            reference(&b, "settings", "router", "https://example.org", None).unwrap(),
            ""
        );
    }
    #[test]
    fn failed_publish_retires_only_the_staged_key_and_unchanged_keys_survive() {
        let mut retired = vec![];
        let mut retire = |id: &str| retired.push(id.to_owned());
        assert!(rotate("old", "new", |_| Err("disk full".into()), &mut retire).is_err());
        rotate(
            "old",
            "old",
            |erase| {
                assert!(!erase);
                Ok(())
            },
            &mut retire,
        )
        .unwrap();
        rotate(
            "old",
            "new",
            |erase| {
                assert!(!erase);
                Ok(())
            },
            &mut retire,
        )
        .unwrap();
        assert_eq!(retired, ["new", "old"]);
    }

    #[test]
    fn migration_erases_legacy_data_only_when_replacing_the_reference() {
        rotate(
            "legacy",
            "legacy",
            |erase| {
                assert!(!erase);
                Ok(())
            },
            |_| panic!(),
        )
        .unwrap();
        rotate(
            "legacy",
            "ref",
            |erase| {
                assert!(erase);
                Ok(())
            },
            |_| {},
        )
        .unwrap();
    }
}
