//! Saves lighting to firmware before sleep/shutdown/reboot (only when changed),
//! and triggers wake recovery on PBT_APMRESUMEAUTOMATIC.

use crate::{flash, protocol::fingerprint, system::atomic_write, HidBus, Last};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{Mutex, OnceLock},
};
use tauri::{AppHandle, Manager};

type Proc = unsafe extern "system" fn(*mut u8, u32, usize, isize) -> isize;
#[link(name = "user32")]
extern "system" {
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: *mut u8,
        menu: *mut u8,
        inst: *mut u8,
        param: *mut u8,
    ) -> *mut u8;
    fn SetWindowLongPtrW(h: *mut u8, index: i32, value: isize) -> isize;
    fn DefWindowProcW(h: *mut u8, msg: u32, w: usize, l: isize) -> isize;
    fn GetMessageW(msg: *mut [u64; 8], hwnd: isize, min: u32, max: u32) -> i32;
    fn DispatchMessageW(msg: *const [u64; 8]) -> isize;
    fn RegisterSuspendResumeNotification(recipient: *mut u8, flags: u32) -> *mut u8;
}

static APP: OnceLock<AppHandle> = OnceLock::new();

pub fn file(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(name)
}

pub fn save_fingerprint(fp: &str) {
    let _ = atomic_write(&file("m17r2-rgb-saved.txt"), fp);
}

fn save(reason: &str) {
    let Some(app) = APP.get() else { return };
    let last_state = app.state::<Mutex<Last>>();
    let snapshot = {
        let l = last_state.lock().unwrap_or_else(|e| e.into_inner());
        match (&l.kb, &l.ch) {
            (Some(kb), Some(ch)) => Some((kb.clone(), ch.clone())),
            _ => None,
        }
    };
    let Some((kb, ch)) = snapshot else { return };
    let now = fingerprint(&kb, &ch);
    let result = if fs::read_to_string(file("m17r2-rgb-saved.txt")).map_or(false, |old| old == now) {
        "unchanged, skipped".to_string()
    } else {
        let bus = app.state::<Mutex<HidBus>>();
        let mut bus = bus.lock().unwrap_or_else(|e| e.into_inner());
        flash(&mut bus, &kb, &ch).map_or_else(|e| format!("failed: {e}"), |_| "saved".to_string())
    };
    if let Ok(mut log) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file("m17r2-rgb-save.log"))
    {
        let _ = writeln!(log, "{reason}: {result}");
    }
}

unsafe extern "system" fn wndproc(h: *mut u8, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        0x218 if w == 4 => {
            save("sleep"); // WM_POWERBROADCAST, PBT_APMSUSPEND
            1
        }
        0x218 if w == 0x12 => {
            // WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC
            if let Some(app) = APP.get() {
                crate::system::trigger_wake_reapply(app.clone());
            }
            1
        }
        0x11 => {
            save("shutdown/restart/sign-out"); // WM_QUERYENDSESSION
            1
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}

pub fn start(app: AppHandle) {
    let _ = APP.set(app);
    std::thread::spawn(|| unsafe {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // A hidden top-level window: message-only windows do not receive power/session broadcasts.
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            null(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        );
        SetWindowLongPtrW(h, -4, wndproc as Proc as isize);
        RegisterSuspendResumeNotification(h, 0);
        let mut msg = [0u64; 8];
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    });
}
