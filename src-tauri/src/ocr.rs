use std::path::Path;
use tauri::Manager;

pub fn recognize(app: &tauri::AppHandle, path: &Path) -> Result<String, String> {
    let dir = app.path().resource_dir().map_err(|e| e.to_string())?;
    let binary = format!("resources/ocr-{}-apple-darwin", std::env::consts::ARCH);
    let output = std::process::Command::new(dir.join(binary))
        .arg(path)
        .arg("auto")
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("文字识别失败".to_owned());
    }
    String::from_utf8(output.stdout).map_err(|_| "无法解码识别结果".to_owned())
}
