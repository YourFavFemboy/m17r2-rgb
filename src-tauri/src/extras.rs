//! Idle/battery/foreground-app ticks, temporary dimming, OSD popup, atomic backup, Ctrl+Alt+R.

use crate::{
    hid::HidBus,
    protocol::{chassis_live_packets, js_string, kb_dim_packets},
    system::atomic_write,
    Last,
};
use std::{
    sync::{
        atomic::{AtomicIsize, AtomicU32, Ordering},
        Mutex,
    },
    time::Duration,
};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};

#[repr(C)]
struct LastInput {
    size: u32,
    time: u32,
}

#[link(name = "user32")]
extern "system" {
    fn GetLastInputInfo(i: *mut LastInput) -> i32;
    fn GetForegroundWindow() -> isize;
    fn GetWindowThreadProcessId(w: isize, pid: *mut u32) -> u32;
    fn RegisterHotKey(w: isize, id: i32, mods: u32, vk: u32) -> i32;
    fn GetMessageW(msg: *mut [u64; 8], w: isize, min: u32, max: u32) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetTickCount() -> u32;
    fn GetSystemPowerStatus(s: *mut [u8; 12]) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
    fn QueryFullProcessImageNameW(p: isize, flags: u32, name: *mut u16, len: *mut u32) -> i32;
    fn CloseHandle(h: isize) -> i32;
}

static LAST_HWND: AtomicIsize = AtomicIsize::new(0);
static LAST_APP: Mutex<String> = Mutex::new(String::new());

/// Returns lowercase executable name of the foreground window, caching by HWND
/// so OpenProcess/QueryFullProcessImageNameW only runs when focus changes.
fn foreground() -> String {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd == 0 {
            return String::new();
        }
        if hwnd == LAST_HWND.load(Ordering::Relaxed) {
            return LAST_APP.lock().unwrap_or_else(|e| e.into_inner()).clone();
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return String::new();
        }
        let p = OpenProcess(0x1000, 0, pid);
        if p == 0 {
            return String::new();
        }
        let (mut buf, mut len) = ([0u16; 520], 520u32);
        let ok = QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(p);
        if ok == 0 {
            return String::new();
        }
        let name = String::from_utf16_lossy(&buf[..len as usize])
            .rsplit('\\')
            .next()
            .unwrap_or("")
            .to_lowercase();
        LAST_HWND.store(hwnd, Ordering::Relaxed);
        *LAST_APP.lock().unwrap_or_else(|e| e.into_inner()) = name.clone();
        name
    }
}

pub fn start(app: AppHandle) -> tauri::Result<()> {
    let osd = WebviewWindowBuilder::new(&app, "osd", WebviewUrl::App("osd.html".into()))
        .inner_size(340.0, 56.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .focusable(false)
        .visible(false)
        .build()?;
    let _ = osd.set_ignore_cursor_events(true);
    if let Ok(Some(m)) = osd.primary_monitor() {
        let x = (m.size().width as f64 / m.scale_factor() - 340.0) / 2.0;
        let _ = osd.set_position(tauri::LogicalPosition::new(x, 54.0));
    }
    let a = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        let mut li = LastInput { size: 8, time: 0 };
        let mut power = [0u8; 12];
        let (idle, battery) = unsafe {
            GetLastInputInfo(&mut li);
            GetSystemPowerStatus(&mut power);
            (GetTickCount().wrapping_sub(li.time) / 1000, power[0] == 0)
        };
        if let Some(w) = a.get_webview_window("main") {
            let fg = js_string(&foreground());
            let _ = w.eval(&format!("window.rgbTick&&rgbTick({idle},{battery},{fg})"));
        }
    });
    std::thread::spawn(move || unsafe {
        // MOD_ALT (1) | MOD_CONTROL (2) | MOD_NOREPEAT (0x4000) = 0x4003, 'R' = 0x52
        if RegisterHotKey(0, 1, 0x4003, 0x52) == 0 {
            return;
        }
        let mut msg = [0u64; 8];
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            if msg[1] as u32 == 0x312 {
                crate::tray::show(&app);
            }
        }
    });
    Ok(())
}

static SHOWN: AtomicU32 = AtomicU32::new(0);

#[tauri::command(async)]
pub fn osd(app: AppHandle, text: String, accent: Option<String>) {
    let Some(w) = app.get_webview_window("osd") else {
        return;
    };
    let n = SHOWN.fetch_add(1, Ordering::SeqCst) + 1;
    let color = accent.unwrap_or_else(|| "#8ec5cc".into());
    let _ = w.eval(&format!(
        "window.showOsd?showOsd({},{}):(document.body.textContent={})",
        js_string(&text),
        js_string(&color),
        js_string(&text)
    ));
    let _ = w.show();
    std::thread::sleep(Duration::from_millis(1400));
    if SHOWN.load(Ordering::SeqCst) == n {
        let _ = w.eval("document.body.classList.remove('in')");
        std::thread::sleep(Duration::from_millis(180));
        if SHOWN.load(Ordering::SeqCst) == n {
            let _ = w.hide();
        }
    }
}

/// Temporary dimming. The remembered lighting stays untouched so flash saves keep full brightness.
#[tauri::command(async)]
pub fn set_dim(
    percent: Option<f64>,
    last: State<'_, Mutex<Last>>,
    bus: State<'_, Mutex<HidBus>>,
) -> Result<(), String> {
    let (stealth, kb_bright, ch) = {
        let l = last.lock().unwrap_or_else(|e| e.into_inner());
        (l.stealth, l.kb.as_ref().map(|k| k.bright), l.ch.clone())
    };
    if stealth {
        return Ok(());
    }
    let mut b = bus.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(full) = kb_bright {
        let target = percent.map_or(full, |p| p.min(full));
        b.send_kb_list(&kb_dim_packets(target))?;
    }
    if let Some(mut c) = ch {
        if let Some(p) = percent {
            c.bright = p.min(c.bright);
        }
        b.send_ch_list(&chassis_live_packets(&c))?;
    }
    Ok(())
}

fn backup() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
        .join("m17r2-rgb-backup.json")
}

#[tauri::command]
pub fn export_backup(data: String) -> Result<String, String> {
    let path = backup();
    atomic_write(&path, &data)?;
    Ok(path.display().to_string())
}

#[tauri::command]
pub fn import_backup() -> Result<String, String> {
    std::fs::read_to_string(backup()).map_err(|e| e.to_string())
}
