use crate::APP;
use dirs::cache_dir;
use log::error;
use log::info;
use std::{thread::sleep, time::Duration};

#[tauri::command]
pub fn screenshot() -> Result<(), String> {
    let handle = APP.get().unwrap();
    let mut app_cache_dir_path = cache_dir().expect("获取缓存目录失败");
    app_cache_dir_path.push(&handle.config().identifier.clone());
    let screenshot_path = app_cache_dir_path.join("Swen_screenshot.png");

    // 确保目录存在
    if !app_cache_dir_path.exists() {
        std::fs::create_dir_all(&app_cache_dir_path).map_err(|e| e.to_string())?;
    }

    // 删除旧截图文件（如果存在）
    let _ = std::fs::remove_file(&screenshot_path);

    std::process::Command::new("screencapture")
        .arg("-x") // 添加静默模式参数
        .arg(screenshot_path.to_str().unwrap())
        .output()
        .map_err(|e| e.to_string())?;

    // 等待文件生成（最多等待2秒）
    let max_retries = 20;
    let mut retries = 0;
    while retries < max_retries {
        if screenshot_path.exists() {
            break;
        }
        sleep(Duration::from_millis(100));
        retries += 1;
    }

    if !screenshot_path.is_file() {
        return Err("截图文件未生成".into());
    }
    Ok(())
}

#[tauri::command]
pub fn cut_image(left: u32, top: u32, width: u32, height: u32, app_handle: tauri::AppHandle) {
    use dirs::cache_dir;
    use image::GenericImage;
    info!("Cut image: {}x{}+{}+{}", width, height, left, top);
    let mut app_cache_dir_path = cache_dir().expect("Get Cache Dir Failed");
    app_cache_dir_path.push(&app_handle.config().identifier.clone());
    app_cache_dir_path.push("YYSM_Tool_screenshot.png");
    if !app_cache_dir_path.exists() {
        return;
    }
    let mut img = match image::open(&app_cache_dir_path) {
        Ok(v) => v,
        Err(e) => {
            error!("error {:?}", e.to_string());
            return;
        }
    };
    let img2 = img.sub_image(left, top, width, height);
    app_cache_dir_path.pop();
    app_cache_dir_path.push("YYSM_Tool_screenshot_cut.png");
    match img2.to_image().save(&app_cache_dir_path) {
        Ok(_) => {}
        Err(e) => {
            error!("error cut image {:?}", e.to_string());
        }
    }
}

// The interactive shortcut owns its capture through recognition, including
// cancellation, OCR process errors and results superseded by a newer shortcut.
pub struct Capture(pub std::path::PathBuf);

impl Capture {
    fn new(dir: &std::path::Path) -> Self {
        Self(dir.join(format!("Swen-{}.png", uuid::Uuid::new_v4())))
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn system_screenshot() -> Result<Capture, String> {
    let app_handle = APP.get().unwrap();
    let app_cache_dir = cache_dir()
        .ok_or("无法获取缓存目录")?
        .join(&app_handle.config().identifier);
    std::fs::create_dir_all(&app_cache_dir).map_err(|err| err.to_string())?;
    let capture = Capture::new(&app_cache_dir);
    let status = std::process::Command::new("screencapture")
        .arg("-i")
        .arg(&capture.0)
        .status()
        .map_err(|e| e.to_string())?;

    if !status.success() || !capture.0.is_file() {
        return Err("已取消截图".into());
    }
    Ok(capture)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_capture_files_are_independent_and_cleaned_up() {
        let dir = std::env::temp_dir();
        let first = Capture::new(&dir);
        let second = Capture::new(&dir);
        let path = first.0.clone();
        assert_ne!(path, second.0);
        std::fs::write(&path, b"synthetic").unwrap();
        std::fs::write(&second.0, b"second").unwrap();
        drop(first);
        assert!(!path.exists());
        assert_eq!(std::fs::read(&second.0).unwrap(), b"second");
        let path = second.0.clone();
        drop(second);
        assert!(!path.exists());
    }
}
