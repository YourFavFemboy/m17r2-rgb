//! Cached, thread-safe HID transport for Alienware m17 R2 keyboard & chassis.
//!
//! Keeps open device handles across updates so slider drags never trigger a
//! full Windows HID bus enumeration. On any I/O error, the stale handle is
//! dropped and re-opened once automatically to survive USB sleep/wake resets.

use crate::protocol::{CH_MAX_PAYLOAD, KB_MAX_PAYLOAD};
use hidapi::{HidApi, HidDevice};
use serde::Serialize;
use std::{
    fs::{File, OpenOptions},
    io::Error as IoError,
    os::windows::io::AsRawHandle,
    thread::sleep,
    time::Duration,
};

#[link(name = "hid")]
extern "system" {
    fn HidD_SetOutputReport(h: *mut std::ffi::c_void, b: *mut u8, n: u32) -> u8;
    fn HidD_GetInputReport(h: *mut std::ffi::c_void, b: *mut u8, n: u32) -> u8;
}

pub fn ms(n: u64) {
    if n > 0 {
        sleep(Duration::from_millis(n));
    }
}

fn err<E: ToString>(e: E) -> String {
    e.to_string()
}

#[derive(Serialize, Clone, Debug)]
pub struct HwStatus {
    pub kb: bool,
    pub chassis: bool,
    pub macros: bool,
}

#[derive(Default)]
pub struct HidBus {
    kb: Option<HidDevice>,
    ch: Option<File>,
    /// Tracks whether the keyboard controller is currently in Per-Key (0x8c) mode.
    /// `None` means unknown (e.g. just launched or reconnected), so exit sequence is sent defensively.
    pub in_perkey: Option<bool>,
}

fn open_keyboard() -> Result<HidDevice, String> {
    let api = HidApi::new().map_err(err)?;
    let d = api
        .device_list()
        .find(|d| {
            d.vendor_id() == 0x0D62
                && d.product_id() == 0x1A1C
                && d.usage_page() == 0xFF89
                && d.usage() == 0x00CC
        })
        .ok_or("keyboard 0D62:1A1C not found")?;
    d.open_device(&api).map_err(err)
}

fn open_chassis() -> Result<File, String> {
    let api = HidApi::new().map_err(err)?;
    let d = api
        .device_list()
        .find(|d| d.vendor_id() == 0x187C && d.product_id() == 0x0550)
        .ok_or("chassis 187C:0550 not found")?;
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(d.path().to_str().map_err(err)?)
        .map_err(err)
}

fn kb_write_raw(k: &HidDevice, data: &[u8]) -> Result<(), String> {
    if data.len() > KB_MAX_PAYLOAD {
        return Err(format!(
            "keyboard packet too long: {} > {KB_MAX_PAYLOAD}",
            data.len()
        ));
    }
    let mut p = [0u8; 64];
    p[0] = 0xCC;
    p[1..=data.len()].copy_from_slice(data);
    k.send_feature_report(&p).map_err(err)
}

/// SET_REPORT + handshake. `data` follows the 0x03 report ID.
fn ch_write_raw(f: &File, data: &[u8]) -> Result<(), String> {
    if data.len() > CH_MAX_PAYLOAD {
        return Err(format!(
            "chassis packet too long: {} > {CH_MAX_PAYLOAD}",
            data.len()
        ));
    }
    let mut p = [0u8; 34];
    p[1] = 0x03;
    p[2..2 + data.len()].copy_from_slice(data);
    let h = f.as_raw_handle() as *mut _;
    if unsafe { HidD_SetOutputReport(h, p.as_mut_ptr(), 34) } == 0 {
        return Err(format!("chassis write failed: {}", IoError::last_os_error()));
    }
    ms(16);
    let mut r = [0u8; 34];
    unsafe { HidD_GetInputReport(h, r.as_mut_ptr(), 34) };
    Ok(())
}

impl HidBus {
    /// Drops cached handles (e.g. after sleep) so the next command re-opens cleanly.
    pub fn reset_handles(&mut self) {
        self.kb = None;
        self.ch = None;
        self.in_perkey = None;
    }

    fn ensure_kb(&mut self) -> Result<&HidDevice, String> {
        if self.kb.is_none() {
            self.kb = Some(open_keyboard()?);
        }
        Ok(self.kb.as_ref().unwrap())
    }

    fn ensure_ch(&mut self) -> Result<&File, String> {
        if self.ch.is_none() {
            self.ch = Some(open_chassis()?);
        }
        Ok(self.ch.as_ref().unwrap())
    }

    /// Sends a sequence of keyboard feature reports with post-delays.
    /// Automatically re-opens and retries once if the cached handle went stale.
    pub fn send_kb_seq(&mut self, seq: &[(Vec<u8>, u64)]) -> Result<(), String> {
        for attempt in 0..2 {
            let res = (|| {
                let k = self.ensure_kb()?;
                for (pkt, delay) in seq {
                    kb_write_raw(k, pkt)?;
                    ms(*delay);
                }
                Ok(())
            })();
            match res {
                Ok(()) => return Ok(()),
                Err(_) if attempt == 0 => {
                    self.kb = None;
                    self.in_perkey = None;
                }
                Err(e) => return Err(e),
            }
        }
        unreachable!()
    }

    pub fn send_kb_list(&mut self, pkts: &[Vec<u8>]) -> Result<(), String> {
        for attempt in 0..2 {
            let res = (|| {
                let k = self.ensure_kb()?;
                for pkt in pkts {
                    kb_write_raw(k, pkt)?;
                }
                Ok(())
            })();
            match res {
                Ok(()) => return Ok(()),
                Err(_) if attempt == 0 => {
                    self.kb = None;
                    self.in_perkey = None;
                }
                Err(e) => return Err(e),
            }
        }
        unreachable!()
    }

    /// Sends a sequence of chassis reports with post-delays.
    /// Automatically re-opens and retries once if the cached handle went stale.
    pub fn send_ch_seq(&mut self, seq: &[(Vec<u8>, u64)]) -> Result<(), String> {
        for attempt in 0..2 {
            let res = (|| {
                let f = self.ensure_ch()?;
                for (pkt, delay) in seq {
                    ch_write_raw(f, pkt)?;
                    ms(*delay);
                }
                Ok(())
            })();
            match res {
                Ok(()) => return Ok(()),
                Err(_) if attempt == 0 => {
                    self.ch = None;
                }
                Err(e) => return Err(e),
            }
        }
        unreachable!()
    }

    pub fn send_ch_list(&mut self, pkts: &[Vec<u8>]) -> Result<(), String> {
        for attempt in 0..2 {
            let res = (|| {
                let f = self.ensure_ch()?;
                for pkt in pkts {
                    ch_write_raw(f, pkt)?;
                }
                Ok(())
            })();
            match res {
                Ok(()) => return Ok(()),
                Err(_) if attempt == 0 => {
                    self.ch = None;
                }
                Err(e) => return Err(e),
            }
        }
        unreachable!()
    }
}

pub fn probe_status() -> HwStatus {
    let Ok(api) = HidApi::new() else {
        return HwStatus {
            kb: false,
            chassis: false,
            macros: false,
        };
    };
    let mut kb = false;
    let mut chassis = false;
    let mut macros = false;
    for d in api.device_list() {
        let (vid, pid, up, u) = (d.vendor_id(), d.product_id(), d.usage_page(), d.usage());
        if vid == 0x0D62 && pid == 0x1A1C && up == 0xFF89 && u == 0x00CC {
            kb = true;
        } else if vid == 0x0D62 && pid == 0x1A1C && up == 0x0C && u == 1 {
            macros = true;
        } else if vid == 0x187C && pid == 0x0550 {
            chassis = true;
        }
    }
    HwStatus {
        kb,
        chassis,
        macros,
    }
}
