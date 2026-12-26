//! Tray icon: open, quick theme switch, autostart sync, exit.

use crate::{macros::HOLD_MS, protocol::js_string};
use std::sync::{atomic::Ordering, Mutex};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Wry,
};

#[derive(Default)]
pub struct TrayCache {
    themes: Vec<(String, String)>,
    active: String,
    autostart: bool,
}

pub fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn menu(app: &AppHandle, themes: &[(String, String)], active: &str, autostart: bool) -> tauri::Result<Menu<Wry>> {
    let sub = Submenu::new(app, "Quick themes", true)?;
    for (id, name) in themes {
        sub.append(&CheckMenuItem::with_id(
            app,
            format!("t:{id}"),
            name,
            true,
            id == active,
            None::<&str>,
        )?)?;
    }
    let open = MenuItem::with_id(app, "open", "Open", true, None::<&str>)?;
    let auto = CheckMenuItem::with_id(app, "auto", "Start with Windows", true, autostart, None::<&str>)?;
    let exit = MenuItem::with_id(app, "exit", "Exit", true, None::<&str>)?;
    Menu::with_items(app, &[&open, &sub, &auto, &exit])
}

fn apply_menu(app: &AppHandle, themes: &[(String, String)], active: &str, autostart: bool) -> Result<(), String> {
    let m = menu(app, themes, active, autostart).map_err(|e| e.to_string())?;
    if let Some(t) = app.tray_by_id("tray") {
        t.set_menu(Some(m)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn refresh_autostart(app: &AppHandle) {
    let auto = crate::system::autostart();
    let cache_state = app.state::<Mutex<TrayCache>>();
    let (themes, active) = {
        let mut c = cache_state.lock().unwrap_or_else(|e| e.into_inner());
        c.autostart = auto;
        (c.themes.clone(), c.active.clone())
    };
    let _ = apply_menu(app, &themes, &active, auto);
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.eval(&format!("window.rgbSyncAutostart&&rgbSyncAutostart({auto})"));
    }
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let auto = crate::system::autostart();
    TrayIconBuilder::with_id("tray")
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("m17 R2 RGB")
        .menu(&menu(app, &[], "", auto)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "open" => show(app),
            "exit" => app.exit(0),
            "auto" => {
                crate::system::toggle_autostart();
                refresh_autostart(app);
            }
            id => {
                if let (Some(t), Some(w)) = (id.strip_prefix("t:"), app.get_webview_window("main")) {
                    let _ = w.eval(&format!("window.rgbTheme&&rgbTheme({})", js_string(t)));
                }
            }
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                show(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

#[tauri::command]
pub fn sync_tray(
    app: AppHandle,
    themes: Vec<(String, String)>,
    active: String,
    hold: u64,
) -> Result<(), String> {
    HOLD_MS.store(hold.clamp(150, 3000), Ordering::Relaxed);
    let auto = crate::system::autostart();
    let cache_state = app.state::<Mutex<TrayCache>>();
    let changed = {
        let mut c = cache_state.lock().unwrap_or_else(|e| e.into_inner());
        let diff = c.themes != themes || c.active != active || c.autostart != auto;
        if diff {
            c.themes = themes.clone();
            c.active = active.clone();
            c.autostart = auto;
        }
        diff
    };
    if changed {
        apply_menu(&app, &themes, &active, auto)?;
    }
    Ok(())
}
