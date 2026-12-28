use crate::config::{get_config_value, require_settings, save_value};
use crate::windows::{
    handle_app_activation_shortcut, handle_screenshot_ocr_shortcut, handle_text_selection_shortcut,
};
use crate::APP;
use log::warn;
use once_cell::sync::Lazy;
use std::{collections::HashMap, sync::Mutex};
use tauri::{AppHandle, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent};

type Handler = fn(&AppHandle, &Shortcut, ShortcutEvent);
macro_rules! alt {
    ($key:literal) => {
        if cfg!(target_os = "windows") {
            concat!("Alt+", $key)
        } else {
            concat!("Option+", $key)
        }
    };
}
const BINDINGS: [(&str, &str, Handler); 3] = [
    (
        "shortcut_text_selection",
        alt!("E"),
        handle_text_selection_shortcut,
    ),
    (
        "shortcut_screenshot_ocr",
        alt!("W"),
        handle_screenshot_ocr_shortcut,
    ),
    (
        "shortcut_app_activation",
        alt!("Q"),
        handle_app_activation_shortcut,
    ),
];

// Only successful registrations belong to us. A conflicting entry in the store
// must never unregister another action's working shortcut.
static ACTIVE: Lazy<Mutex<HashMap<&'static str, Shortcut>>> = Lazy::new(Default::default);

#[tauri::command]
pub fn load_shortcuts(window: WebviewWindow) -> Result<HashMap<&'static str, String>, String> {
    require_settings(&window)?;
    Ok(BINDINGS
        .into_iter()
        .map(|(name, default, _)| {
            let saved = get_config_value(name);
            let key = saved
                .as_ref()
                .and_then(|v| v.as_str())
                .filter(|v| !v.trim().is_empty())
                .unwrap_or(default);
            (name, key.to_owned())
        })
        .collect())
}

pub fn initialize_default_shortcuts() {
    for (name, default, _) in BINDINGS {
        if get_config_value(name).and_then(|v| v.as_str().map(|s| !s.trim().is_empty()))
            != Some(true)
        {
            if let Err(err) = save_value(name, default.into()) {
                warn!("无法保存默认快捷键 {name}: {err}");
            }
        }
    }
}

fn replace(
    previous: Option<Shortcut>,
    next: Shortcut,
    register: impl Fn(Shortcut) -> Result<(), String>,
    unregister: impl Fn(Shortcut) -> Result<(), String>,
    persist: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if previous == Some(next) {
        return Ok(());
    }
    // Keep the working binding in place through validation and registration.
    register(next)?;
    if let Some(old) = previous {
        if let Err(err) = unregister(old) {
            let _ = unregister(next);
            return Err(err);
        }
    }
    if let Err(err) = persist() {
        let _ = unregister(next);
        if let Some(old) = previous {
            register(old).map_err(|restore| format!("{err}；恢复原快捷键失败 {restore}"))?;
        }
        return Err(err);
    }
    Ok(())
}

#[cfg(any(target_os = "windows", test))]
fn windows_shortcut_allowed(key: Shortcut) -> bool {
    use tauri_plugin_global_shortcut::Modifiers;
    // Global shortcuts also fire while editing another application. A plain
    // letter (or Shift+letter) must never send a selection to a provider.
    key.mods
        .intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER)
        || key
            .key
            .to_string()
            .strip_prefix('F')
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| (1..=24).contains(&n))
}

fn apply(name: &str, key: &str, persist: bool) -> Result<(), String> {
    let &(name, _, handler) = BINDINGS.iter().find(|b| b.0 == name).ok_or("未知快捷键")?;
    let next = key.trim().parse::<Shortcut>().map_err(|_| "无效的快捷键")?;
    #[cfg(target_os = "windows")]
    if !windows_shortcut_allowed(next) {
        return Err("请使用含 Ctrl、Alt 或 Win 的组合键，或单独使用功能键。".into());
    }
    let manager = APP.get().unwrap().global_shortcut();
    let mut active = ACTIVE.lock().map_err(|_| "无法读取快捷键状态")?;
    replace(
        active.get(name).copied(),
        next,
        |key| {
            if manager.is_registered(key) {
                return Err("该快捷键已被注册".into());
            }
            manager.on_shortcut(key, handler).map_err(|e| e.to_string())
        },
        |key| manager.unregister(key).map_err(|e| e.to_string()),
        || {
            if persist {
                save_value(name, key.trim().into())
            } else {
                Ok(())
            }
        },
    )?;
    active.insert(name, next);
    Ok(())
}

fn for_bindings(
    shortcut: &str,
    mut init: impl FnMut(&str, &str) -> Result<(), String>,
) -> Result<(), String> {
    let mut errors = Vec::new();
    for (name, default, _) in BINDINGS {
        if shortcut == "all" || shortcut == name {
            if let Err(err) = init(name, default) {
                errors.push(format!("{name}: {err}"));
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join(", "))
    }
}

pub fn initialize_shortcut_handler(shortcut: &str) -> Result<(), String> {
    for_bindings(shortcut, |name, default| {
        let config = get_config_value(name);
        let key = config.as_ref().and_then(|v| v.as_str()).unwrap_or(default);
        apply(name, key, false)
    })
}

#[tauri::command]
pub fn update_shortcut_from_frontend(
    window: WebviewWindow,
    name: &str,
    shortcut: &str,
) -> Result<(), String> {
    require_settings(&window)?;
    apply(name, shortcut, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn typing_never_triggers_a_windows_shortcut() {
        for key in ["E", "Shift+E", "Space", "Digit3"] {
            assert!(!windows_shortcut_allowed(key.parse().unwrap()), "{key}");
        }
        for key in ["F6", "Ctrl+E", "Alt+W", "Super+Q"] {
            assert!(windows_shortcut_allowed(key.parse().unwrap()), "{key}");
        }
    }

    #[test]
    fn startup_continues_after_conflict() {
        let mut attempted = vec![];
        let result = for_bindings("all", |name, default| {
            attempted.push(name.to_owned());
            assert!(default.parse::<Shortcut>().is_ok());
            if attempted.len() == 1 {
                Err("conflict".into())
            } else {
                Ok(())
            }
        });
        assert!(result.is_err());
        assert_eq!(
            attempted,
            [
                "shortcut_text_selection",
                "shortcut_screenshot_ocr",
                "shortcut_app_activation"
            ]
        );
    }

    #[test]
    fn conflict_and_save_failure_preserve_old_binding() {
        let old = alt!("E").parse::<Shortcut>().unwrap();
        let conflict = alt!("W").parse::<Shortcut>().unwrap();
        let next = alt!("T").parse::<Shortcut>().unwrap();
        let keys = RefCell::new(vec![old, conflict]);
        let add = |k| {
            if keys.borrow().contains(&k) {
                return Err("conflict".into());
            }
            keys.borrow_mut().push(k);
            Ok(())
        };
        let remove = |k| {
            keys.borrow_mut().retain(|&v| v != k);
            Ok(())
        };
        assert!(replace(Some(old), conflict, add, remove, || panic!()).is_err());
        assert_eq!(*keys.borrow(), [old, conflict]);
        assert!(replace(Some(old), next, add, remove, || Err("I/O".into())).is_err());
        assert_eq!(*keys.borrow(), [conflict, old]);
        replace(Some(old), next, add, remove, || Ok(())).unwrap();
        assert_eq!(*keys.borrow(), [conflict, next]);
        replace(Some(next), next, add, remove, || panic!()).unwrap();
    }
}
