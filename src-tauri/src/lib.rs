// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
mod config;
mod hotkey;
mod http;
#[cfg(target_os = "windows")]
mod instance_win;
mod llm;
#[cfg(target_os = "macos")]
mod ocr;
mod profiles;
#[cfg_attr(target_os = "windows", path = "screenshot_win.rs")]
mod screenshot;
#[cfg(target_os = "windows")]
mod selection_win;
mod tray;
mod vault;
mod windows;

use crate::windows::open_settings_window;
use hotkey::{initialize_default_shortcuts, initialize_shortcut_handler};
use log::info;
use once_cell::sync::OnceCell;

// Global AppHandle
pub static APP: OnceCell<tauri::AppHandle> = OnceCell::new();

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "windows")]
    let Some(instance) = instance_win::acquire().expect("无法启动随问实例") else {
        return;
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_sql::Builder::new().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Warn)
                .build(),
        )
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .setup(move |app| {
            info!("============== Start App ==============");
            #[cfg(target_os = "macos")]
            {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
                let trusted =
                    macos_accessibility_client::accessibility::application_is_trusted_with_prompt();
                info!("MacOS Accessibility Trusted: {}", trusted);
            }

            // Global AppHandle
            APP.get_or_init(|| app.handle().clone());

            config::init_config(app);
            profiles::init().map_err(std::io::Error::other)?;
            tray::init_tray(app.handle())?;
            // 初始化快捷键配置
            initialize_default_shortcuts();
            // Register Global Shortcut
            match initialize_shortcut_handler("all") {
                Ok(()) => {}
                Err(e) => log::warn!("Failed to register global shortcut: {}", e),
            }
            windows::preload_home(app.handle())?;
            #[cfg(target_os = "windows")]
            instance_win::listen(instance, app.handle().clone())?;
            // Check First Run
            if profiles::book()?.active_profile().is_none() {
                // Open Config Window
                info!("First Run, opening config window");
                open_settings_window();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            profiles::load_profiles,
            profiles::load_active_profile,
            profiles::update_model_preferences,
            profiles::save_provider,
            profiles::remove_provider,
            profiles::switch_model,
            profiles::list_models,
            config::load_preferences,
            config::save_preference,
            hotkey::load_shortcuts,
            hotkey::update_shortcut_from_frontend,
            llm::receive_stream,
            llm::cancel_stream,
            llm::warm_chat,
            windows::take_input,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
