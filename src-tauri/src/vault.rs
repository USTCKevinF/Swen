#[cfg(target_os = "macos")]
#[path = "vault/macos.rs"]
mod backend;
#[cfg(target_os = "windows")]
#[path = "vault/windows.rs"]
mod backend;

fn service() -> String {
    format!(
        "{}.providers",
        crate::APP.get().unwrap().config().identifier
    )
}

pub fn put(key: &str) -> Result<String, String> {
    if key.is_empty() || key.len() > 16384 || key.chars().any(char::is_whitespace) {
        return Err("请检查 API 密钥".into());
    }
    // The profile stores only a reference. Rotate the old credential after commit.
    let id = uuid::Uuid::new_v4().to_string();
    backend::write(&service(), &id, key)?;
    Ok(id)
}

pub fn read(id: &str) -> Result<String, String> {
    uuid::Uuid::parse_str(id).map_err(|_| "密钥引用无效")?;
    backend::read(&service(), id)
}

pub fn retire(id: &str) {
    if uuid::Uuid::parse_str(id).is_ok() && backend::delete(&service(), id).is_err() {
        log::warn!("旧的系统凭据未能删除")
    }
}

#[cfg(test)]
mod tests {
    use super::backend;

    #[test]
    fn round_trip() {
        let service = "com.swen-app.swen.unittest";
        let id = uuid::Uuid::new_v4().to_string();
        backend::write(service, &id, "fixture-key").unwrap();
        let saved = backend::read(service, &id);
        backend::delete(service, &id).unwrap();
        assert_eq!(saved.as_deref(), Ok("fixture-key"));
        assert!(backend::read(service, &id).is_err());
    }
}
