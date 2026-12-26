//! Start with Windows, atomic persistence, runtime preferences, and wake recovery.

use serde::Serialize;
use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime},
};
use tauri::{AppHandle, Manager};

#[link(name = "advapi32")]
extern "system" {
    fn RegSetKeyValueW(
        root: isize,
        key: *const u16,
        name: *const u16,
        kind: u32,
        data: *const u16,
        bytes: u32,
    ) -> i32;
    fn RegDeleteKeyValueW(root: isize, key: *const u16, name: *const u16) -> i32;
    fn RegGetValueW(
        root: isize,
        key: *const u16,
        name: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut u8,
        bytes: *mut u32,
    ) -> i32;
}

const HKCU: isize = 0x8000_0001u32 as i32 as isize;
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: &str = "m17r2-rgb";

pub static CLOSE_TO_TRAY: AtomicBool = AtomicBool::new(true);
pub static REAPPLY_ON_WAKE: AtomicBool = AtomicBool::new(true);

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Writes `contents` via a sibling `.tmp` file then renames atomically.
pub fn atomic_write(path: &Path, contents: &str) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, contents).map_err(|e| e.to_string())?;
    if fs::rename(&tmp, path).is_err() {
        // Windows rename can fail if destination exists on older filesystems; fall back cleanly.
        let _ = fs::remove_file(path);
        fs::rename(&tmp, path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            e.to_string()
        })?;
    }
    Ok(())
}

pub fn autostart() -> bool {
    unsafe {
        RegGetValueW(
            HKCU,
            w(RUN).as_ptr(),
            w(NAME).as_ptr(),
            2,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        ) == 0
    }
}

pub fn apply_autostart(enabled: bool) -> Result<(), String> {
    let code = if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let value = w(&format!("\"{}\" --hidden", exe.display()));
        unsafe {
            RegDeleteKeyValueW(HKCU, w(APPROVED).as_ptr(), w(NAME).as_ptr());
            RegSetKeyValueW(
                HKCU,
                w(RUN).as_ptr(),
                w(NAME).as_ptr(),
                1,
                value.as_ptr(),
                (value.len() * 2) as u32,
            )
        }
    } else {
        unsafe { RegDeleteKeyValueW(HKCU, w(RUN).as_ptr(), w(NAME).as_ptr()) }
    };
    if code == 0 || (!enabled && code == 2) {
        Ok(())
    } else {
        let msg = format!("registry error {code}");
        let _ = atomic_write(&crate::power::file("m17r2-rgb-startup-error.txt"), &msg);
        Err(msg)
    }
}

pub fn toggle_autostart() -> bool {
    let next = !autostart();
    let _ = apply_autostart(next);
    next
}

#[derive(Serialize)]
pub struct RuntimePrefs {
    pub autostart: bool,
    pub tray: bool,
    pub wake: bool,
}

#[tauri::command]
pub fn get_runtime_prefs() -> RuntimePrefs {
    RuntimePrefs {
        autostart: autostart(),
        tray: CLOSE_TO_TRAY.load(Ordering::Relaxed),
        wake: REAPPLY_ON_WAKE.load(Ordering::Relaxed),
    }
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<(), String> {
    apply_autostart(enabled)?;
    crate::tray::refresh_autostart(&app);
    Ok(())
}

#[tauri::command]
pub fn set_close_to_tray(enabled: bool) {
    CLOSE_TO_TRAY.store(enabled, Ordering::Relaxed);
}

#[tauri::command]
pub fn set_reapply_on_wake(enabled: bool) {
    REAPPLY_ON_WAKE.store(enabled, Ordering::Relaxed);
}

/// Re-applies lighting after sleep/wake (resets cached USB handles first).
pub fn trigger_wake_reapply(app: AppHandle) {
    if !REAPPLY_ON_WAKE.load(Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        let bus = app.state::<std::sync::Mutex<crate::hid::HidBus>>();
        bus.lock().unwrap_or_else(|e| e.into_inner()).reset_handles();
        for wait in [3, 6] {
            std::thread::sleep(Duration::from_secs(wait));
            if !REAPPLY_ON_WAKE.load(Ordering::Relaxed) {
                return;
            }
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.eval("window.rgbRestore&&rgbRestore()");
            }
        }
    });
}

/// At boot, other software may set the lights after us, so apply again later.
pub fn reapply_after_boot(app: AppHandle) {
    std::thread::spawn(move || {
        for wait in [15, 45] {
            std::thread::sleep(Duration::from_secs(wait));
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.eval("window.rgbRestore&&rgbRestore()");
            }
        }
    });
}

#[tauri::command]
pub fn save_last(data: String) -> Result<(), String> {
    atomic_write(&crate::power::file("m17r2-rgb-last.json"), &data)
}

#[tauri::command]
pub fn load_last() -> Result<String, String> {
    fs::read_to_string(crate::power::file("m17r2-rgb-last.json")).map_err(|e| e.to_string())
}

/// Wall-clock fallback wake detector (primary wake signal comes from WM_POWERBROADCAST).
pub fn watch_wake(app: AppHandle) {
    std::thread::spawn(move || loop {
        let before = SystemTime::now();
        std::thread::sleep(Duration::from_secs(2));
        if before.elapsed().map_or(false, |e| e > Duration::from_secs(15)) {
            trigger_wake_reapply(app.clone());
        }
    });
}
