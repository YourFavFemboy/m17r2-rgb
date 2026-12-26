//! Global Fn+F12 (VK_F18) hook: swallows the key and runs the UI's 3-step cycle.
//! Debounced so the LL hook and GetAsyncKeyState fallback never double-fire.

use std::{
    ptr::null_mut,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        OnceLock,
    },
    time::{Instant},
};
use tauri::{AppHandle, Manager};

#[link(name = "user32")]
extern "system" {
    fn SetWindowsHookExW(
        id: i32,
        f: unsafe extern "system" fn(i32, usize, isize) -> isize,
        m: *mut u8,
        thread: u32,
    ) -> *mut u8;
    fn CallNextHookEx(h: *mut u8, code: i32, w: usize, l: isize) -> isize;
    fn GetMessageW(msg: *mut [u64; 8], hwnd: isize, min: u32, max: u32) -> i32;
    fn GetAsyncKeyState(vk: i32) -> i16;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut u8;
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static EPOCH: OnceLock<Instant> = OnceLock::new();
static DOWN: AtomicBool = AtomicBool::new(false);
static LAST_FIRE_MS: AtomicU64 = AtomicU64::new(0);

fn cycle() {
    let now_ms = EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1;
    let prev = LAST_FIRE_MS.load(Ordering::Relaxed);
    if now_ms.saturating_sub(prev) < 120 {
        return;
    }
    if LAST_FIRE_MS
        .compare_exchange(prev, now_ms, Ordering::SeqCst, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    if let Some(win) = APP.get().and_then(|a| a.get_webview_window("main")) {
        let _ = win.eval("window.rgbFnF12?window.rgbFnF12():document.getElementById('btn-test-fn-f12')?.click()");
    }
}

unsafe extern "system" fn hook(code: i32, w: usize, l: isize) -> isize {
    // The first field of KBDLLHOOKSTRUCT is the virtual key code.
    if code >= 0 && *(l as *const u32) == 0x81 {
        let down = w == 0x100 || w == 0x104;
        if !DOWN.swap(down, Ordering::SeqCst) && down {
            cycle();
        }
        return 1;
    }
    CallNextHookEx(null_mut(), code, w, l)
}

pub fn start(app: AppHandle) {
    let _ = APP.set(app);
    let _ = EPOCH.set(Instant::now());
    // The hook can stay silent while our own window has focus, so also poll the key.
    std::thread::spawn(|| {
        let mut held = false;
        loop {
            let s = unsafe { GetAsyncKeyState(0x81) };
            let down = s < 0;
            if !held && (down || s & 1 != 0) {
                cycle();
            }
            held = down;
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    });
    std::thread::spawn(|| unsafe {
        SetWindowsHookExW(13, hook, GetModuleHandleW(std::ptr::null()), 0);
        let mut msg = [0u64; 8];
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {}
    });
}
