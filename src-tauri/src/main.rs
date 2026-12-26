#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod extras;
mod hid;
mod hotkey;
mod macros;
mod power;
mod protocol;
mod system;
mod tray;

use hid::{HidBus, HwStatus};
use protocol::{
    chassis_body_packets, chassis_live_packets, fingerprint, kb_dim_packets, kb_flash_packets,
    kb_live_packets, nvram_packets, power_slot_packets, Ch, Kb, Slot,
};
use std::sync::{atomic::Ordering, Mutex};
use tauri::State;

type R = Result<(), String>;

#[derive(Default)]
pub struct Last {
    pub kb: Option<Kb>,
    pub ch: Option<Ch>,
    pub stealth: bool,
}

type LastS<'a> = State<'a, Mutex<Last>>;
type BusS<'a> = State<'a, Mutex<HidBus>>;

/// Writes keyboard & chassis to firmware flash and records the saved fingerprint.
pub fn flash(bus: &mut HidBus, kb: &Kb, ch: &Ch) -> R {
    bus.send_kb_seq(&kb_flash_packets(kb.bright))?;
    let nv = nvram_packets(0x21, 0x61, chassis_body_packets(ch));
    bus.send_ch_seq(&nv)?;
    power::save_fingerprint(&fingerprint(kb, ch));
    Ok(())
}

#[tauri::command(async)]
fn set_kb_live(kb: Kb, last: LastS, bus: BusS) -> R {
    let mut b = bus.lock().unwrap_or_else(|e| e.into_inner());
    let was_perkey = b.in_perkey.unwrap_or(true);
    b.send_kb_list(&kb_live_packets(&kb, was_perkey))?;
    b.in_perkey = Some(kb.mode == "PerKey");
    let mut l = last.lock().unwrap_or_else(|e| e.into_inner());
    l.kb = Some(kb);
    Ok(())
}

#[tauri::command(async)]
fn set_kb_brightness(percent: f64, last: LastS, bus: BusS) -> R {
    let mut b = bus.lock().unwrap_or_else(|e| e.into_inner());
    b.send_kb_list(&kb_dim_packets(percent))?;
    let mut l = last.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = l.kb.as_mut() {
        k.bright = protocol::clamp_pct(percent);
    }
    Ok(())
}

#[tauri::command(async)]
fn set_chassis_live(ch: Ch, last: LastS, bus: BusS) -> R {
    let mut b = bus.lock().unwrap_or_else(|e| e.into_inner());
    b.send_ch_list(&chassis_live_packets(&ch))?;
    let mut l = last.lock().unwrap_or_else(|e| e.into_inner());
    l.ch = Some(ch);
    Ok(())
}

#[tauri::command(async)]
fn set_stealth(enabled: bool, last: LastS, bus: BusS) -> R {
    let ch_opt = {
        let mut l = last.lock().unwrap_or_else(|e| e.into_inner());
        l.stealth = enabled;
        l.ch.clone()
    };
    if !enabled {
        return Ok(()); // UI immediately restores live lighting
    }
    let mut b = bus.lock().unwrap_or_else(|e| e.into_inner());
    b.send_kb_list(&kb_dim_packets(0.0))?;
    if let Some(mut c) = ch_opt {
        c.bright = 0.0;
        b.send_ch_list(&chassis_live_packets(&c))?;
    }
    Ok(())
}

#[tauri::command(async)]
fn save_chassis_nvram61(ch: Ch, bus: BusS) -> R {
    let mut b = bus.lock().unwrap_or_else(|e| e.into_inner());
    let _ = std::fs::remove_file(power::file("m17r2-rgb-saved.txt")); // chassis now differs from saved print
    let nv = nvram_packets(0x21, 0x61, chassis_body_packets(&ch));
    b.send_ch_seq(&nv)
}

#[tauri::command(async)]
fn save_all_flash(last: LastS, bus: BusS) -> R {
    let (kb, ch) = {
        let l = last.lock().unwrap_or_else(|e| e.into_inner());
        let (Some(kb), Some(ch)) = (l.kb.clone(), l.ch.clone()) else {
            return Err("apply a theme first, then save".into());
        };
        (kb, ch)
    };
    let mut b = bus.lock().unwrap_or_else(|e| e.into_inner());
    flash(&mut b, &kb, &ch)
}

#[tauri::command(async)]
fn set_power_slot(slot: Slot, bus: BusS) -> R {
    let seq = power_slot_packets(&slot)?;
    let mut b = bus.lock().unwrap_or_else(|e| e.into_inner());
    b.send_ch_seq(&seq)
}

#[tauri::command(async)]
fn apply_power_slots(slots: Vec<Slot>, bus: BusS) -> R {
    let mut b = bus.lock().unwrap_or_else(|e| e.into_inner());
    for slot in &slots {
        b.send_ch_seq(&power_slot_packets(slot)?)?;
    }
    Ok(())
}

#[tauri::command(async)]
fn restore_stock_power_slots(bus: BusS) -> R {
    let mut b = bus.lock().unwrap_or_else(|e| e.into_inner());
    let stock = [
        ("5B", "breathing", "00F0F0", "000000"),
        ("5C", "solid", "00F0F0", "000000"),
        ("5D", "breathing", "00F0F0", "FF9900"),
        ("5E", "breathing", "FF9900", "000000"),
        ("5F", "solid", "FF9900", "000000"),
        ("60", "pulse", "FF9900", "000000"),
    ];
    for (id, mode, c1, c2) in stock {
        let seq = power_slot_packets(&Slot {
            id: id.into(),
            mode: mode.into(),
            c1: c1.into(),
            c2: c2.into(),
        })?;
        b.send_ch_seq(&seq)?;
    }
    Ok(())
}

#[tauri::command(async)]
fn get_hw_status() -> HwStatus {
    hid::probe_status()
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| tray::show(app)))
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                if w.label() == "main" && system::CLOSE_TO_TRAY.load(Ordering::Relaxed) {
                    api.prevent_close();
                    let _ = w.hide();
                }
            }
        })
        .manage(Mutex::new(Last::default()))
        .manage(Mutex::new(HidBus::default()))
        .manage(Mutex::new(tray::TrayCache::default()))
        .setup(|app| {
            hotkey::start(app.handle().clone());
            macros::start(app.handle().clone());
            tray::build(app.handle())?;
            system::watch_wake(app.handle().clone());
            power::start(app.handle().clone());
            extras::start(app.handle().clone())?;
            if !std::env::args().any(|a| a == "--hidden") {
                tray::show(app.handle());
            } else {
                system::reapply_after_boot(app.handle().clone());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            set_kb_live,
            set_kb_brightness,
            set_chassis_live,
            set_stealth,
            save_chassis_nvram61,
            save_all_flash,
            set_power_slot,
            apply_power_slots,
            restore_stock_power_slots,
            get_hw_status,
            macros::run_macro_action,
            tray::sync_tray,
            system::save_last,
            system::load_last,
            system::get_runtime_prefs,
            system::set_autostart,
            system::set_close_to_tray,
            system::set_reapply_on_wake,
            extras::osd,
            extras::set_dim,
            extras::export_backup,
            extras::import_backup,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start");
}
