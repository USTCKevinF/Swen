use std::ffi::{c_char, CString};
extern "C" {
    fn swen_keychain(
        op: i32,
        service: *const c_char,
        account: *const c_char,
        input: *const u8,
        len: usize,
        output: *mut u8,
        capacity: *mut usize,
    ) -> i32;
}
fn call(op: i32, service: &str, account: &str, input: &str) -> Result<String, String> {
    let svc = CString::new(service).map_err(|_| "服务名称无效")?;
    let acct = CString::new(account).map_err(|_| "账号无效")?;
    let mut out = vec![0u8; if op == 2 { 16384 } else { 0 }];
    let mut n = out.len();
    // Both C strings live throughout this synchronous call. The C implementation
    // verifies the capacity before copying a result into the writable buffer.
    let status = unsafe {
        swen_keychain(
            op,
            svc.as_ptr(),
            acct.as_ptr(),
            input.as_ptr(),
            input.len(),
            out.as_mut_ptr(),
            &mut n,
        )
    };
    if status != 0 {
        return Err(format!(
            "无法访问 macOS 钥匙串 ({status})，请检查权限或重新填写密钥"
        ));
    }
    out.truncate(n);
    String::from_utf8(out).map_err(|_| "密钥格式无效".into())
}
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
    let id = uuid::Uuid::new_v4().to_string();
    call(1, &service(), &id, key)?;
    Ok(id)
}
pub fn read(id: &str) -> Result<String, String> {
    call(2, &service(), id, "")
}
pub fn retire(id: &str) {
    if uuid::Uuid::parse_str(id).is_ok() && call(3, &service(), id, "").is_err() {
        log::warn!("旧的钥匙串条目未能删除")
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn round_trip() {
        let service = "com.swen-app.swen.unittest";
        let id = uuid::Uuid::new_v4().to_string();
        super::call(1, service, &id, "fixture-key").unwrap();
        let saved = super::call(2, service, &id, "");
        super::call(3, service, &id, "").unwrap();
        assert_eq!(saved.as_deref(), Ok("fixture-key"));
        assert!(super::call(2, service, &id, "").is_err());
    }
}
