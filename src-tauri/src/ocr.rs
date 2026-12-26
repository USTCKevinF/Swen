use log::info;
use std::path::{Path, PathBuf};
use tauri::Manager;

#[tauri::command(async)]
#[cfg(target_os = "macos")]
pub fn system_ocr(app_handle: tauri::AppHandle, lang: &str) -> Result<String, String> {
    let path = app_handle
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("Swen_screenshot.png");
    let result = recognize(&app_handle, &path, lang);
    let _ = std::fs::remove_file(path);
    result
}

pub fn recognize(app_handle: &tauri::AppHandle, path: &Path, lang: &str) -> Result<String, String> {
    let arch = std::env::consts::ARCH;
    let resource_dir: PathBuf = app_handle
        .path()
        .resource_dir()
        .map_err(|_| "Failed to get resource directory".to_string())?;
    let bin_path = resource_dir.join(format!("resources/ocr-{arch}-apple-darwin"));

    info!("OCR 二进制文件路径: {:?}", bin_path);
    let output = match std::process::Command::new(bin_path)
        .arg(path)
        .arg(lang)
        .output()
    {
        Ok(v) => v,
        Err(e) => return Err(e.to_string()),
    };
    if output.status.success() {
        let content = String::from_utf8(output.stdout).unwrap_or_default();
        Ok(content)
    } else {
        let content = String::from_utf8(output.stderr).unwrap_or_default();
        Err(content)
    }
}
