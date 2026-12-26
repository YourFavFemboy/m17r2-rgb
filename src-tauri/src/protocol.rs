//! Pure protocol builders & validation for Alienware m17 R2 RGB controllers.
//!
//! Keyboard: 0D62:1A1C (usage_page 0xFF89, usage 0x00CC), report ID 0xCC, max 63-byte payload.
//! Chassis:  187C:0550, report ID 0x03 at byte 1 of a 34-byte report, max 32-byte payload.
//!
//! All functions here are pure and unit-tested offline so packet framing,
//! length limits, brightness curves, and edge cases stay provably intact.

use serde::Deserialize;
use std::collections::BTreeMap;

pub type Rgb = [u8; 3];
pub const KB_MAX_PAYLOAD: usize = 63;
pub const CH_MAX_PAYLOAD: usize = 32;

pub const GHOST: [u8; 32] = [
    0x22, 0x2A, 0x37, 0x3C, 0x4A, 0x4C, 0x53, 0x5E, 0x60, 0x6A, 0x6B, 0x6C, 0x6D, 0x6E, 0x6F,
    0x79, 0x7A, 0x7B, 0x7C, 0x7D, 0x7E, 0x7F, 0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x89, 0x8A,
    0x8B, 0x8C,
];

pub const ALIAS: [(u8, u8); 6] = [
    (0x23, 0x24),
    (0x3D, 0x3E),
    (0x51, 0x52),
    (0x67, 0x68),
    (0x75, 0x76),
    (0x64, 0x78),
];

pub const PAL: [Rgb; 7] = [
    [255, 0, 0],
    [255, 165, 0],
    [255, 255, 0],
    [0, 128, 0],
    [0, 191, 255],
    [0, 0, 255],
    [128, 0, 128],
];

#[derive(Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Kb {
    pub mode: String,
    pub c1: String,
    pub c2: String,
    pub speed: String,
    pub dir: String,
    pub rainbow: bool,
    pub reactive: bool,
    pub bright: f64,
    #[serde(rename = "perKey")]
    pub per_key: BTreeMap<String, String>,
}

#[derive(Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Zone {
    pub mode: String,
    pub c1: String,
    pub c2: String,
    pub speed: String,
    pub tempo: u16,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Ch {
    pub linked: bool,
    pub bright: f64,
    pub unified: Zone,
    pub left: Zone,
    pub right: Zone,
    pub head: Zone,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Slot {
    pub id: String,
    pub mode: String,
    pub c1: String,
    pub c2: String,
}

/// Safe hex RGB parser supporting `#RRGGBB`, `RRGGBB`, and `#RGB` shorthand.
pub fn rgb(s: &str) -> Rgb {
    let raw = s.trim().trim_start_matches('#');
    if raw.len() == 3 && raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        let mut out = [0u8; 3];
        for (i, b) in raw.bytes().enumerate() {
            let v = (b as char).to_digit(16).unwrap_or(0) as u8;
            out[i] = (v << 4) | v;
        }
        return out;
    }
    if raw.len() == 6 && raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        let n = u32::from_str_radix(raw, 16).unwrap_or(0);
        return [(n >> 16) as u8, (n >> 8) as u8, n as u8];
    }
    [0, 0, 0]
}

/// Sanitizes a brightness percentage to finite `[0.0, 100.0]`.
pub fn clamp_pct(p: f64) -> f64 {
    if !p.is_finite() {
        return 0.0;
    }
    p.clamp(0.0, 100.0)
}

/// Gamma 2.2 brightness mapping returning `(b79, b83)` register bytes.
pub fn bright(p: f64) -> (u8, u8) {
    let p = clamp_pct(p);
    if p <= 0.0 {
        return (0, 0);
    }
    if p >= 100.0 {
        return (0xFF, 0xFE);
    }
    let v = ((p / 100.0).powf(2.2) * 255.0).round().clamp(1.0, 254.0) as u8;
    (v | 1, v)
}

/// Two brightness-register packets (`0x8b` + `0x83`).
pub fn kb_dim_packets(p: f64) -> [Vec<u8>; 2] {
    let v = bright(p).1;
    [vec![0x8b, 1, v], vec![0x83, 0x38, 0x9c, v]]
}

/// Exit sequence required when switching from Per-Key (`0x8c`) back to global (`0x80`) modes.
pub fn kb_exit_perkey_packets() -> Vec<Vec<u8>> {
    let mut out = Vec::with_capacity(7);
    out.push(vec![0x8c, 0x10]);
    for i in [1u8, 2, 5, 8, 9, 0x0E] {
        out.push(vec![0x8c, 1, i]);
    }
    out
}

/// Looks up the twin/alias key ID if `id` is part of a hardware-duplicated pair.
pub fn alias_of(id: u8) -> Option<u8> {
    ALIAS
        .iter()
        .find_map(|&(a, b)| if id == a { Some(b) } else if id == b { Some(a) } else { None })
}

/// Full Per-Key (`0x8c`) map + init + RGB chunk + commit packet sequence.
pub fn kb_perkey_packets(kb: &Kb) -> Vec<Vec<u8>> {
    let mut out = Vec::with_capacity(14);
    for (n, start) in [(5u8, 1u8), (6, 0x3D), (7, 0x79)] {
        let mut p = vec![0x8c, n, 0];
        p.extend((start..=(start + 59).min(0x8C)).map(|i| !GHOST.contains(&i) as u8));
        out.push(p);
    }
    out.push(vec![0x8c, 1, 1, 1, 0, 0, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 1]);
    let get = |i: u8| kb.per_key.get(&i.to_string());
    let keys: Vec<u8> = (1..=0x8C).filter(|i| !GHOST.contains(i)).collect();
    for chunk in keys.chunks(15) {
        let mut p = vec![0x8c, 2, 0];
        for &i in chunk {
            p.push(i);
            p.extend(rgb(get(i).or_else(|| alias_of(i).and_then(get)).map_or("0", |s| s)));
        }
        out.push(p);
    }
    out.push(vec![0x8c, 0x13]);
    out
}

/// Global keyboard effect packet (`0x80`).
pub fn kb_effect_packet(kb: &Kb) -> Vec<u8> {
    let i = match kb.speed.as_str() {
        "Fast" => 0,
        "Slow" => 2,
        _ => 1,
    };
    // effect id, then (dur, p16) for fast / medium / slow
    let (id, t): (u8, [(u8, u8); 3]) = match kb.mode.as_str() {
        "Breathing" => (0x02, [(1, 2), (7, 5), (9, 6)]),
        "Wave" => (0x03, [(2, 2), (5, 5), (9, 6)]),
        "ArrowWave" => (0x04, [(1, 2), (5, 5), (9, 6)]),
        "Pulse" => (0x08, [(1, 2), (5, 5), (15, 7)]),
        "Morph" => (0x09, [(1, 2), (5, 5), (15, 7)]),
        "Scanner" => (0x0A, [(4, 5), (7, 6), (15, 7)]),
        "Laser" => (0x0B, [(5, 5); 3]),
        "Spectrum" => (0x0E, [(2, 4), (6, 1), (7, 2)]),
        _ => (0x01, [(0, 0); 3]),
    };
    let dir = match id {
        3 => match kb.dir.as_str() {
            "RightToLeft" => 1,
            "BottomToTop" => 3,
            "TopToBottom" => 4,
            _ => 2,
        },
        4 => match kb.dir.as_str() {
            "RightToLeft" => 1,
            _ => 2, // ArrowWave supports horizontal directions only
        },
        _ => 1,
    };
    let trig = if kb.reactive && id != 1 { 3 } else { 1 };
    let cm = (id == 0x0E || (kb.rainbow && [3, 4, 8].contains(&id))) as u8;
    let mut p = Vec::with_capacity(16);
    p.extend([0x80, id, t[i].0, 0, 0, dir, trig, 1, cm]);
    p.extend(rgb(&kb.c1));
    p.extend(rgb(&kb.c2));
    p.push(t[i].1);
    p
}

/// Complete keyboard update sequence (`packets`, ending with brightness registers).
pub fn kb_live_packets(kb: &Kb, was_perkey: bool) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    if kb.mode == "PerKey" {
        out.extend(kb_perkey_packets(kb));
    } else {
        if was_perkey {
            out.extend(kb_exit_perkey_packets());
        }
        out.push(kb_effect_packet(kb));
    }
    out.extend(kb_dim_packets(kb.bright));
    out
}

/// Hardware flash commit sequence for keyboard MCU (`cc 79` + `cc 8b` + `cc 83` + `cc 84 03`).
/// Each tuple is `(payload, post_delay_ms)`.
pub fn kb_flash_packets(bright_pct: f64) -> Vec<(Vec<u8>, u64)> {
    let (a, b) = bright(bright_pct);
    let mut p = vec![0x79, 0x7b];
    p.extend(0x0f..=0x21u8);
    p.push(0x7c);
    p.extend(0x23..=0x35u8);
    p.extend([0x87, 0, 0xf0, 0xf0, a, 0xff, 0x50, 0, a, 0xff, 0xe0, 0, a, 0x77]);
    vec![
        (p, 31),
        (vec![0x79, 0x88], 31),
        (vec![0x8b, 1, b], 63),
        (vec![0x83, 0x38, 0x9c, b], 0),
        (vec![0x84, 0x03], 0),
    ]
}

pub fn step(mode: u8, dur: u16, tempo: u16, c: Rgb) -> [u8; 8] {
    let (d, t) = (dur.to_be_bytes(), tempo.to_be_bytes());
    [mode, d[0], d[1], t[0], t[1], c[0], c[1], c[2]]
}

pub fn effect_packets(steps: &[[u8; 8]]) -> Vec<Vec<u8>> {
    steps
        .chunks(3)
        .map(|chunk| {
            let mut p = Vec::with_capacity(1 + chunk.len() * 8);
            p.push(0x24);
            for s in chunk {
                p.extend_from_slice(s);
            }
            p
        })
        .collect()
}

pub fn chassis_body_packets(ch: &Ch) -> Vec<Vec<u8>> {
    let m = if ch.bright.is_finite() {
        (ch.bright / 100.0).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let sc = |c: Rgb| c.map(|v| (v as f64 * m).round() as u8);
    let zones: [(u8, &Zone); 3] = if ch.linked {
        [(3, &ch.unified), (1, &ch.unified), (0, &ch.unified)]
    } else {
        [(3, &ch.head), (1, &ch.right), (0, &ch.left)]
    };
    let mut out = Vec::with_capacity(12);
    for (n, (id, z)) in zones.into_iter().enumerate() {
        out.push(vec![0x23, 1, 0, 1, id]);
        let sp = |a: u16, b: u16, c: u16| match z.speed.as_str() {
            "Fast" => a,
            "Slow" => c,
            _ => b,
        };
        let (c1, c2) = (sc(rgb(&z.c1)), sc(rgb(&z.c2)));
        let steps: Vec<[u8; 8]> = match z.mode.as_str() {
            "Color" => vec![step(0, 2000, 250, c1)],
            "Morph" => {
                let d = sp(499, 2999, 4999);
                vec![step(2, d, 100, c1), step(2, d, 100, c2)]
            }
            "Pulse" => vec![step(1, 2000, z.tempo.max(50), c1)],
            "Breathing" => {
                let d = sp(499, 1500, 2500);
                vec![step(2, d, 100, c1), step(2, d, 100, [0; 3])]
            }
            "Spectrum" => PAL
                .iter()
                .map(|&c| step(2, sp(214, 642, 1071), 15, sc(c)))
                .collect(),
            "RainbowWave" => (0..7)
                .map(|i| step(2, sp(142, 428, 714), 15, sc(PAL[(i + 7 - n) % 7])))
                .collect(),
            _ => vec![step(0, 2000, 250, sc([0, 0xF0, 0xF0]))],
        };
        out.extend(effect_packets(&steps));
    }
    out
}

pub fn chassis_live_packets(ch: &Ch) -> Vec<Vec<u8>> {
    let mut out = Vec::with_capacity(14);
    out.push(vec![0x21, 0, 1, 0xff, 0xff]);
    out.extend(chassis_body_packets(ch));
    out.push(vec![0x21, 0, 3, 0, 0xff]);
    out
}

pub fn nvram_packets(op: u8, slot: u8, body: Vec<Vec<u8>>) -> Vec<(Vec<u8>, u64)> {
    let mut out = Vec::with_capacity(body.len() + 4);
    out.push((vec![op, 0, 4, 0, slot], 300));
    out.push((vec![op, 0, 1, 0, slot], 0));
    for p in body {
        out.push((p, 0));
    }
    out.push((vec![op, 0, 2, 0, slot], 300));
    out.push((vec![op, 0, 6, 0, slot], 0));
    out
}

pub fn validate_slot_id(id: &str) -> Result<u8, String> {
    let cleaned = id
        .trim()
        .trim_start_matches("0x")
        .trim_start_matches("0X");
    let v = u8::from_str_radix(cleaned, 16).map_err(|e| format!("invalid slot '{id}': {e}"))?;
    if !(0x5B..=0x60).contains(&v) {
        return Err(format!("slot 0x{v:02X} outside valid range 0x5B..=0x60"));
    }
    Ok(v)
}

pub fn power_slot_packets(s: &Slot) -> Result<Vec<(Vec<u8>, u64)>, String> {
    let id = validate_slot_id(&s.id)?;
    let (a, b) = (rgb(&s.c1), rgb(&s.c2));
    let steps = match s.mode.as_str() {
        "breathing" => vec![step(2, 1000, 100, a), step(2, 1000, 100, b)],
        "pulse" => vec![step(1, 2000, 100, a)],
        _ => vec![step(0, 2000, 100, a)],
    };
    let mut body = vec![vec![0x23, 1, 0, 1, 2]];
    body.extend(effect_packets(&steps));
    Ok(nvram_packets(0x22, id, body))
}

/// Canonical string fingerprint for change detection before flash saves.
pub fn fingerprint(kb: &Kb, ch: &Ch) -> String {
    let mut k = kb.clone();
    k.bright = clamp_pct(k.bright).round() + 0.0; // normalizes -0.0 to 0.0
    if k.mode != "PerKey" {
        k.per_key.clear();
    }
    let mut c = ch.clone();
    c.bright = clamp_pct(c.bright).round() + 0.0;
    if c.linked {
        c.left = Zone::default();
        c.right = Zone::default();
        c.head = Zone::default();
    } else {
        c.unified = Zone::default();
    }
    format!("{k:?}|{c:?}")
}

/// Safely encodes any Rust string as a double-quoted JavaScript string literal.
/// Zero dependencies, safe against quotes, backslashes, control chars, and U+2028/U+2029.
pub fn js_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_ch() -> Ch {
        let z = Zone {
            mode: "Color".into(),
            c1: "#00F0F0".into(),
            c2: "#000000".into(),
            speed: "Medium".into(),
            tempo: 200,
        };
        Ch {
            linked: true,
            bright: 100.0,
            unified: z.clone(),
            left: z.clone(),
            right: z.clone(),
            head: z,
        }
    }

    #[test]
    fn rgb_parses_formats_and_falls_back() {
        assert_eq!(rgb("#00F0F0"), [0, 0xF0, 0xF0]);
        assert_eq!(rgb("ff9900"), [0xFF, 0x99, 0x00]);
        assert_eq!(rgb("#f0a"), [0xFF, 0x00, 0xAA]);
        assert_eq!(rgb("invalid"), [0, 0, 0]);
        assert_eq!(rgb(""), [0, 0, 0]);
    }

    #[test]
    fn bright_handles_bounds_and_nan() {
        assert_eq!(bright(0.0), (0, 0));
        assert_eq!(bright(-10.0), (0, 0));
        assert_eq!(bright(f64::NAN), (0, 0));
        assert_eq!(bright(100.0), (0xFF, 0xFE));
        assert_eq!(bright(250.0), (0xFF, 0xFE));
        let (b79, b83) = bright(35.0);
        assert!(b83 >= 1 && b83 <= 0xFE);
        assert_eq!(b79, b83 | 1);
    }

    #[test]
    fn all_kb_packets_fit_report_limit() {
        let mut kb = Kb {
            mode: "PerKey".into(),
            c1: "#FF00AA".into(),
            c2: "#00FFAA".into(),
            speed: "Slow".into(),
            dir: "LeftToRight".into(),
            rainbow: true,
            reactive: true,
            bright: 75.0,
            per_key: BTreeMap::new(),
        };
        kb.per_key.insert("35".into(), "#112233".into()); // alias 0x23 -> 0x24
        for p in kb_live_packets(&kb, false) {
            assert!(p.len() <= KB_MAX_PAYLOAD, "kb packet len {} > {KB_MAX_PAYLOAD}", p.len());
        }
        // Confirm alias 0x24 received 0x23's color
        let chunk_hit = kb_perkey_packets(&kb)
            .into_iter()
            .filter(|p| p.starts_with(&[0x8c, 2, 0]))
            .flat_map(|p| p[3..].chunks(4).map(|c| c.to_vec()).collect::<Vec<_>>())
            .find(|c| c[0] == 0x24)
            .expect("0x24 entry present");
        assert_eq!(chunk_hit, vec![0x24, 0x11, 0x22, 0x33]);

        // Global mode packets + exit sequence + flash sequence
        for mode in ["Static", "Breathing", "Wave", "ArrowWave", "Pulse", "Morph", "Scanner", "Laser", "Spectrum"] {
            kb.mode = mode.into();
            kb.dir = "TopToBottom".into();
            let eff = kb_effect_packet(&kb);
            assert_eq!(eff.len(), 16);
            if mode == "ArrowWave" {
                assert_eq!(eff[5], 2, "ArrowWave must clamp vertical dir to horizontal");
            }
            for p in kb_live_packets(&kb, true) {
                assert!(p.len() <= KB_MAX_PAYLOAD);
            }
        }
        for (p, _) in kb_flash_packets(50.0) {
            assert!(p.len() <= KB_MAX_PAYLOAD);
        }
    }

    #[test]
    fn all_chassis_and_power_packets_fit_limit() {
        let mut ch = sample_ch();
        for mode in ["DefaultBlue", "Color", "Morph", "Pulse", "Breathing", "Spectrum", "RainbowWave"] {
            ch.unified.mode = mode.into();
            for p in chassis_live_packets(&ch) {
                assert!(p.len() <= CH_MAX_PAYLOAD, "ch packet len {} > {CH_MAX_PAYLOAD}", p.len());
            }
        }
        for id in ["0x5B", "0X5C", "5d", "0x5E", "0x5F", "0x60"] {
            let slot = Slot { id: id.into(), mode: "breathing".into(), c1: "#00F0F0".into(), c2: "#FF9900".into() };
            let pkts = power_slot_packets(&slot).unwrap();
            assert_eq!(pkts[0].1, 300);
            for (p, _) in pkts {
                assert!(p.len() <= CH_MAX_PAYLOAD);
            }
        }
        assert!(power_slot_packets(&Slot { id: "0x5A".into(), mode: "solid".into(), c1: "#fff".into(), c2: "#000".into() }).is_err());
        assert!(power_slot_packets(&Slot { id: "0x61".into(), mode: "solid".into(), c1: "#fff".into(), c2: "#000".into() }).is_err());
    }

    #[test]
    fn fingerprint_ignores_irrelevant_fields() {
        let mut kb1 = Kb { mode: "Static".into(), c1: "#00ffff".into(), bright: 50.0, ..Default::default() };
        let mut kb2 = kb1.clone();
        kb2.per_key.insert("1".into(), "#ffffff".into());
        kb2.bright = 50.04;
        let ch1 = sample_ch();
        let mut ch2 = ch1.clone();
        ch2.left.c1 = "#ff0000".into(); // ignored while linked
        assert_eq!(fingerprint(&kb1, &ch1), fingerprint(&kb2, &ch2));
        kb1.bright = -0.0;
        kb2.bright = 0.0;
        assert_eq!(fingerprint(&kb1, &ch1), fingerprint(&kb2, &ch2));
    }

    #[test]
    fn js_string_escapes_safely() {
        assert_eq!(js_string("a\"b\\c\n\u{2028}"), "\"a\\\"b\\\\c\\n\\u2028\"");
        assert_eq!(js_string("café"), "\"café\"");
        assert_eq!(js_string("\x00"), "\"\\u0000\"");
    }
}
