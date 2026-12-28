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

pub(super) fn write(service: &str, id: &str, key: &str) -> Result<(), String> {
    call(1, service, id, key).map(drop)
}

pub(super) fn read(service: &str, id: &str) -> Result<String, String> {
    call(2, service, id, "")
}

pub(super) fn delete(service: &str, id: &str) -> Result<(), String> {
    call(3, service, id, "").map(drop)
}
