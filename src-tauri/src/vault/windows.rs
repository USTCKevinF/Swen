// Generic credentials store application-defined bytes. Use UTF-8 for the key
// and a UTF-16 target scoped to this app and this credential's random ID.
use std::ptr;
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_NOT_FOUND},
    Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_MAX_CREDENTIAL_BLOB_SIZE,
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    },
};

fn target(service: &str, id: &str) -> Vec<u16> {
    // Service comes from the bundle ID. Callers only pass validated UUIDs.
    format!("{service}:{id}\0").encode_utf16().collect()
}

fn error(code: u32) -> String {
    format!("无法访问 Windows 凭据管理器 ({code})，请检查权限或重新填写密钥")
}

pub(super) fn write(service: &str, id: &str, key: &str) -> Result<(), String> {
    if key.is_empty() || key.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        return Err(format!(
            "Windows 凭据管理器要求密钥长度为 1 到 {CRED_MAX_CREDENTIAL_BLOB_SIZE} 字节"
        ));
    }
    let mut name = target(service, id);
    let mut username: Vec<u16> = "Swen\0".encode_utf16().collect();
    // SAFETY: all fields are integer types or raw pointers. Zero leaves optional
    // fields unset. CredWriteW only reads these buffers during this call.
    let mut entry: CREDENTIALW = unsafe { std::mem::zeroed() };
    entry.Type = CRED_TYPE_GENERIC;
    entry.TargetName = name.as_mut_ptr();
    entry.UserName = username.as_mut_ptr();
    entry.CredentialBlob = key.as_ptr().cast_mut();
    entry.CredentialBlobSize = key.len() as u32;
    entry.Persist = CRED_PERSIST_LOCAL_MACHINE;
    if unsafe { CredWriteW(&entry, 0) } == 0 {
        return Err(error(unsafe { GetLastError() }));
    }
    Ok(())
}

struct Credential(ptr::NonNull<CREDENTIALW>);

impl Drop for Credential {
    fn drop(&mut self) {
        // SAFETY: CredReadW allocates the entry and its fields as one block.
        unsafe { CredFree(self.0.as_ptr().cast()) }
    }
}

pub(super) fn read(service: &str, id: &str) -> Result<String, String> {
    let name = target(service, id);
    let mut raw = ptr::null_mut();
    // SAFETY: name is NUL-terminated and raw is a writable output pointer.
    if unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) } == 0 {
        return Err(error(unsafe { GetLastError() }));
    }
    let owned = Credential(ptr::NonNull::new(raw).ok_or("系统凭据为空")?);
    // SAFETY: the successful read returned a live credential owned by this scope.
    let entry = unsafe { owned.0.as_ref() };
    let len = entry.CredentialBlobSize;
    if entry.CredentialBlob.is_null() || len == 0 || len > CRED_MAX_CREDENTIAL_BLOB_SIZE {
        return Err("系统凭据长度无效，请重新填写密钥".into());
    }
    // SAFETY: the credential owns len readable bytes until dropped. Copy only a valid key.
    let bytes = unsafe { std::slice::from_raw_parts(entry.CredentialBlob, len as usize) };
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(|_| "密钥格式无效".into())
}

pub(super) fn delete(service: &str, id: &str) -> Result<(), String> {
    let name = target(service, id);
    // SAFETY: name stays alive and NUL-terminated for the duration of the call.
    if unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
        let code = unsafe { GetLastError() };
        if code != ERROR_NOT_FOUND {
            return Err(error(code));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_oversized_utf8_without_overwriting_a_valid_key() {
        let service = "com.swen-app.swen.unittest";
        let id = uuid::Uuid::new_v4().to_string();
        let oversized = "测".repeat(CRED_MAX_CREDENTIAL_BLOB_SIZE as usize / 3 + 1);
        write(service, &id, "测试-key").unwrap();
        let result = write(service, &id, &oversized);
        let saved = read(service, &id);
        delete(service, &id).unwrap();
        assert!(result.is_err());
        assert_eq!(saved.as_deref(), Ok("测试-key"));
    }
}
