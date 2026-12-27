use std::{
    path::{Path, PathBuf},
    process::Command,
};
use tauri::Manager;

// A capture belongs to one shortcut. Remove it on every exit, even if the
// system cancels after creating a partial file or a newer shortcut wins.
struct Capture(PathBuf);

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn selected_text(
    app: &tauri::AppHandle,
    current: impl FnOnce() -> bool,
) -> Result<Option<String>, String> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    with_capture(
        &dir,
        |path| {
            Command::new("/usr/sbin/screencapture")
                .arg("-i")
                .arg(path)
                .status()
                .map(|s| s.success())
        },
        current,
        |path| crate::ocr::recognize(app, path),
    )
}

fn with_capture(
    dir: &Path,
    capture: impl FnOnce(&Path) -> std::io::Result<bool>,
    current: impl FnOnce() -> bool,
    recognize: impl FnOnce(&Path) -> Result<String, String>,
) -> Result<Option<String>, String> {
    let image = Capture(dir.join(format!("Swen-{}.png", uuid::Uuid::new_v4())));
    if !capture(&image.0).map_err(|err| err.to_string())? || !image.0.is_file() || !current() {
        return Ok(None);
    }
    recognize(&image.0).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_or_stale_capture_never_starts_ocr() {
        for (ok, has_file, current) in [
            (false, true, true),
            (true, false, true),
            (true, true, false),
        ] {
            let mut path = PathBuf::new();
            let result = with_capture(
                &std::env::temp_dir(),
                |file| {
                    path = file.to_owned();
                    if has_file {
                        std::fs::write(file, b"partial")?;
                    }
                    Ok(ok)
                },
                || current,
                |_| panic!("unexpected OCR"),
            );
            assert_eq!(result, Ok(None));
            assert!(!path.exists());
        }
    }

    #[test]
    fn overlapping_captures_are_isolated_even_when_ocr_fails() {
        let dir = std::env::temp_dir();
        let mut outer = PathBuf::new();
        let mut inner = PathBuf::new();
        let result = with_capture(
            &dir,
            |path| {
                outer = path.to_owned();
                std::fs::write(path, b"first")?;
                Ok(true)
            },
            || true,
            |first| {
                let failed = with_capture(
                    &dir,
                    |path| {
                        inner = path.to_owned();
                        std::fs::write(path, b"second")?;
                        Ok(true)
                    },
                    || true,
                    |second| {
                        assert_ne!(first, second);
                        Err("OCR failed".to_owned())
                    },
                );
                assert!(failed.is_err());
                assert!(!inner.exists());
                Ok(std::fs::read_to_string(first).unwrap())
            },
        );
        assert_eq!(result, Ok(Some("first".to_owned())));
        assert!(!outer.exists());
    }
}
