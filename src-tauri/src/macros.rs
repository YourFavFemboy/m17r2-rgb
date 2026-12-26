//! Macro A-D listener (tap / long press) and Windows actions.
//!
//! Uses adaptive HID read timeouts (250ms idle, 20ms while held) to cut
//! background wakeups ~12x while keeping long-press timing crisp.
//! Launches apps via ShellExecuteW (no cmd.exe shell injection or flash)
//! and sends shortcuts via SendInput with proper extended-key flags.

use std::{
    ptr::null,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};

pub static HOLD_MS: AtomicU64 = AtomicU64::new(500);

fn fire(app: &AppHandle, key: u8, gesture: &str) {
    let idx = (key.wrapping_sub(0x4C)) as usize;
    let Some(&k) = ["a", "b", "c", "d"].get(idx) else {
        return;
    };
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.eval(&format!("window.rgbMacro&&rgbMacro('{k}','{gesture}')"));
    }
}

fn listen(app: &AppHandle) -> Option<()> {
    let api = hidapi::HidApi::new().ok()?;
    let d = api
        .device_list()
        .find(|d| {
            d.vendor_id() == 0x0D62
                && d.product_id() == 0x1A1C
                && d.usage_page() == 0x0C
                && d.usage() == 1
        })?
        .open_device(&api)
        .ok()?;
    let mut held: Option<(u8, Instant, bool)> = None;
    let mut b = [0u8; 8];
    loop {
        let timeout = if held.is_some() { 20 } else { 250 };
        let n = d.read_timeout(&mut b, timeout).ok()?;
        if n >= 3 && b[0] == 2 {
            if (0x4C..=0x4F).contains(&b[1]) && held.is_none() {
                held = Some((b[1], Instant::now(), false));
            } else if b[1] == 0 {
                if let Some((k, _, false)) = held.take() {
                    fire(app, k, "tap");
                }
                held = None;
            }
        }
        if let Some((k, t, done)) = held.as_mut() {
            if !*done && t.elapsed() >= Duration::from_millis(HOLD_MS.load(Ordering::Relaxed)) {
                *done = true;
                fire(app, *k, "long");
            }
        }
    }
}

pub fn start(app: AppHandle) {
    std::thread::spawn(move || loop {
        listen(&app);
        std::thread::sleep(Duration::from_secs(2));
    });
}

#[repr(C)]
#[derive(Copy, Clone)]
struct KeybdInput {
    w_vk: u16,
    w_scan: u16,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Copy, Clone)]
union InputUnion {
    ki: KeybdInput,
    _pad: [u8; 32],
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Input {
    input_type: u32,
    u: InputUnion,
}

const _: () = assert!(std::mem::size_of::<Input>() == 40);

#[link(name = "user32")]
extern "system" {
    fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        hwnd: isize,
        op: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}

fn vk(name: &str) -> Option<(u16, bool)> {
    Some(match name {
        "ctrl" | "control" => (0x11, false),
        "shift" => (0x10, false),
        "alt" => (0x12, false),
        "win" | "meta" | "super" => (0x5B, true),
        "space" => (0x20, false),
        "enter" | "return" => (0x0D, false),
        "tab" => (0x09, false),
        "esc" | "escape" => (0x1B, false),
        "delete" | "del" => (0x2E, true),
        "insert" | "ins" => (0x2D, true),
        "backspace" | "bksp" => (0x08, false),
        "left" => (0x25, true),
        "up" => (0x26, true),
        "right" => (0x27, true),
        "down" => (0x28, true),
        "home" => (0x24, true),
        "end" => (0x23, true),
        "pageup" | "pgup" => (0x21, true),
        "pagedown" | "pgdn" => (0x22, true),
        "printscreen" | "prtsc" => (0x2C, true),
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => {
            (s.as_bytes()[0].to_ascii_uppercase() as u16, false)
        }
        s => {
            let n: u16 = s.strip_prefix('f')?.parse().ok()?;
            if !(1..=24).contains(&n) {
                return None;
            }
            (0x6F + n, false)
        }
    })
}

fn key_input(code: u16, extended: bool, up: bool) -> Input {
    let mut flags = 0u32;
    if extended {
        flags |= 0x0001; // KEYEVENTF_EXTENDEDKEY
    }
    if up {
        flags |= 0x0002; // KEYEVENTF_KEYUP
    }
    Input {
        input_type: 1, // INPUT_KEYBOARD
        u: InputUnion {
            ki: KeybdInput {
                w_vk: code,
                w_scan: 0,
                dw_flags: flags,
                time: 0,
                dw_extra_info: 0,
            },
        },
    }
}

fn press(keys: &[(u16, bool)]) {
    let mut events = Vec::with_capacity(keys.len() * 2);
    for &(code, ext) in keys {
        events.push(key_input(code, ext, false));
    }
    for &(code, ext) in keys.iter().rev() {
        events.push(key_input(code, ext, true));
    }
    if !events.is_empty() {
        unsafe {
            SendInput(
                events.len() as u32,
                events.as_ptr(),
                std::mem::size_of::<Input>() as i32,
            );
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Splits a user command line into `(target, optional_args)` without invoking cmd.exe.
fn split_cmd(raw: &str) -> (&str, Option<&str>) {
    let s = raw.trim();
    if let Some(rest) = s.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            let file = &rest[..end];
            let args = rest[end + 1..].trim();
            return (file, (!args.is_empty()).then_some(args));
        }
        return (rest, None);
    }
    match s.find(char::is_whitespace) {
        Some(idx) => {
            let file = &s[..idx];
            let args = s[idx..].trim();
            (file, (!args.is_empty()).then_some(args))
        }
        None => (s, None),
    }
}

fn launch(raw: &str) -> Result<(), String> {
    let (file, args) = split_cmd(raw);
    if file.is_empty() {
        return Err("empty command".into());
    }
    let op = wide("open");
    let w_file = wide(file);
    let w_args = args.map(wide);
    let ret = unsafe {
        ShellExecuteW(
            0,
            op.as_ptr(),
            w_file.as_ptr(),
            w_args.as_ref().map_or(null(), |v| v.as_ptr()),
            null(),
            1, // SW_SHOWNORMAL
        )
    };
    if ret <= 32 {
        Err(format!("could not launch '{file}' (code {ret})"))
    } else {
        Ok(())
    }
}

#[tauri::command]
pub fn run_macro_action(app: AppHandle, action: String, custom: String) -> Result<(), String> {
    match action.as_str() {
        "OpenApp" => crate::tray::show(&app),
        "MediaPlayPause" => press(&[(0xB3, true)]),
        "MediaNext" => press(&[(0xB0, true)]),
        "MediaPrev" => press(&[(0xB1, true)]),
        "MediaStop" => press(&[(0xB2, true)]),
        "VolumeMute" => press(&[(0xAD, true)]),
        "VolumeUp" => press(&[(0xAF, true)]),
        "VolumeDown" => press(&[(0xAE, true)]),
        "LaunchCmd" => launch("cmd.exe")?,
        "LaunchWT" => launch("wt.exe")?,
        "LaunchPS" => launch("powershell.exe")?,
        "LaunchTaskMgr" => launch("taskmgr.exe")?,
        "CustomCmd" if !custom.trim().is_empty() => launch(&custom)?,
        "SendKeys" => {
            let keys: Option<Vec<(u16, bool)>> = custom
                .to_lowercase()
                .split('+')
                .map(|p| vk(p.trim()))
                .collect();
            let keys = keys.ok_or("unknown key name")?;
            if keys.is_empty() {
                return Err("no keys specified".into());
            }
            press(&keys);
        }
        _ => return Err("nothing to run".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_cmd_handles_quoted_and_unquoted() {
        assert_eq!(split_cmd("wt.exe"), ("wt.exe", None));
        assert_eq!(split_cmd("notepad.exe notes.txt"), ("notepad.exe", Some("notes.txt")));
        assert_eq!(
            split_cmd("\"C:\\Program Files\\App\\app.exe\" --flag 1"),
            ("C:\\Program Files\\App\\app.exe", Some("--flag 1"))
        );
    }

    #[test]
    fn vk_maps_extended_and_fkeys() {
        assert_eq!(vk("ctrl"), Some((0x11, false)));
        assert_eq!(vk("left"), Some((0x25, true)));
        assert_eq!(vk("f12"), Some((0x7B, false)));
        assert_eq!(vk("f25"), None);
        assert_eq!(vk("m"), Some((b'M' as u16, false)));
    }
}
