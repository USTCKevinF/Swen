use crate::{
    profiles::{self, Book},
    windows::open_settings_window,
};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, Submenu},
    tray::TrayIconBuilder,
    AppHandle, Wry,
};

fn menu(app: &AppHandle, book: &Book) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::new(app)?;
    #[cfg(target_os = "windows")]
    menu.append(&MenuItem::with_id(
        app,
        "ask",
        "打开随问",
        true,
        None::<&str>,
    )?)?;
    let choices = Submenu::new(app, "切换模型", true)?;
    let mut count = 0;
    for p in book.providers.iter().filter(|p| p.configured()) {
        for id in &p.selected {
            let key = format!("model:{}", serde_json::json!([p.id, id]));
            let label = format!("{}  ·  {}", p.name, p.label(id)).replace('&', "&&");
            choices.append(&CheckMenuItem::with_id(
                app,
                key,
                label,
                true,
                p.id == book.active && id == &book.model,
                None::<&str>,
            )?)?;
            count += 1;
        }
    }
    if count > 0 {
        menu.append(&choices)?
    }
    menu.append(&MenuItem::with_id(
        app,
        "config",
        "配置",
        true,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?)?;
    Ok(menu)
}
pub fn refresh(app: &AppHandle, b: &Book) -> tauri::Result<()> {
    if let Some(t) = app.tray_by_id("swen") {
        t.set_menu(Some(menu(app, b)?))?
    }
    Ok(())
}
pub fn init_tray(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let items = menu(app, &profiles::book()?)?;
    TrayIconBuilder::with_id("swen")
        .menu(&items)
        .icon(app.default_window_icon().unwrap().clone())
        .show_menu_on_left_click(true)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            #[cfg(target_os = "windows")]
            "ask" => crate::windows::activate(app),
            "config" => open_settings_window(),
            "quit" => app.exit(0),
            id => {
                if let Some(s) = id.strip_prefix("model:") {
                    if let Ok((provider, model)) = serde_json::from_str::<(String, String)>(s) {
                        tauri::async_runtime::spawn_blocking(move || {
                            if profiles::choose(&provider, &model).is_err() {
                                log::warn!("切换模型失败");
                            }
                        });
                    }
                }
            }
        })
        .build(app)?;
    Ok(())
}
