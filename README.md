# m17 R2 RGB

A lightweight, native **Windows 10/11** RGB lighting controller for the **Alienware m17 R2**, built with **Rust + Tauri v2 + native Windows `hidapi`**.

No Electron bloat, no external CDNs, no background service replacements — just direct USB HID control for the keyboard, rear Legend stadium ring, lid Alien head, power button battery indicators, and dedicated Macro A–D keys.

---

## ⚠️ Important Safety Note

**Never stop, kill, or disable `AWCCService`.**
On the Alienware m17 R2, force-ending `AWCCService` in Task Manager can trigger a `CRITICAL_PROCESS_DIED` BSOD. This app runs alongside it cleanly and **never** touches `AWCCService`.

---

## Features

- **Keyboard (`0D62:1A1C`, Report ID `0xCC`)**
  - All **9 built-in hardware effects**: Static, Breathing, Wave, Arrow Wave, Pulse, Morph (2-color fade), Scanner, Laser (key-reactive), and Spectrum.
  - **4-way wave direction** (R→L, L→R, Bot→Top, Top→Bot) and **key-reactive trigger toggle** across animated modes.
  - **Per-Key RGB (`cc 8c`)** on the 103-key Canadian Bilingual layout with drag-painting, right-click drag erase, Alt+click eyedropper, group presets, and **explicitly unlit Spacebar** (no LED in hardware).
  - **Gamma 2.2 brightness curve** visible down to `0x01`, independent Caps/Num Lock pinhole LEDs, and global **`Fn+F12` (`VK_F18`)** 3-step cycle (`Full → Night Dim → Off`).
  - Explicit **Save to Laptop** (`cc 84 03`) for persistent flash storage.
- **Chassis (`187C:0550`)**
  - **1:1 Alienware m17 R2 rear & lid live visualizer** (Legend stadium "Tron" ring, honeycomb vents, rear I/O ports, lid Alien head, and `17` graphic).
  - **3 independent zones** running linked or mixed modes simultaneously (`0x00` Left Ring, `0x01` Right Ring, `0x03` Lid Alien Head).
  - Live RAM updates (`0x21`) separated from persistent theme saves (`0x61`).
- **Power Button Battery Indicators (Zone `0x02`, NVRAM `0x5B–0x60`)**
  - Stages changes locally and only writes via the 6-packet `0x22` sequence when you click **Write to button** or **Apply**.
  - One-click **Restore Stock** to factory presets.
- **Macro Keys A–D (`COL04`)**
  - Clean **Tap + Long-Press** bindings (8 actions total; hardware does not auto-repeat).
  - Safe launching via Windows `ShellExecuteW` and shortcuts via `SendInput` (no `cmd.exe` flash or shell injection).
- **Extras & Automation**
  - **Per-app auto-themes**, **idle dimming**, and **battery dimming**.
  - **System tray** quick theme switcher, **Start with Windows**, **wake re-apply** (`WM_POWERBROADCAST`), global **`Ctrl+Alt+R`** shortcut, and accent-matched **OSD popup**.
  - **JSON backup/import** with confirmation prompt for any `CustomCmd` entries.
  - **Zero-waste UI**: OLED dark theme with Material 3 TonalSpot accents, cached HID handles, and an animation loop that pauses when idle or hidden.

---

## Download & Run (Ready-to-Use)

1. Grab **`m17r2-rgb-windows-x64.zip`** (or `m17r2-rgb.exe` + `WebView2Loader.dll`) from the [**Releases**](../../releases) page.
2. Keep `m17r2-rgb.exe` and `WebView2Loader.dll` in the same folder.
3. Run **`m17r2-rgb.exe`** (Windows 10 1803+ / Windows 11 with WebView2, preinstalled on modern Windows).

> **Note:** If you only have one running instance, launching again brings the existing window to the front.

---

## Documentation

Full hardware-verified reverse-engineered USB HID protocol documentation lives in **[docs/PROTOCOL.md](docs/PROTOCOL.md)**, including:
- Exact report formats, handshakes, and Windows `hid.dll` caps
- Chassis opcodes (`0x21`, `0x22`, `0x23`, `0x24`), speed tables, and `0x5B–0x60` stock presets
- Keyboard opcodes (`cc 79`, `cc 80`, `cc 83`, `cc 84 03`, `cc 8b`, `cc 8c`, `cc 93/94/96`)
- Complete 7×20 sparse key matrix (108 active IDs, 6 firmware aliases, 32 ghost slots)

---

## Build From Source

### Requirements
- Windows 10/11
- [Rust](https://rustup.rs/) toolchain (stable)
- Microsoft C++ Build Tools (*Desktop development with C++*) or MinGW-w64 (if using `x86_64-pc-windows-gnu`)
- WebView2 runtime

### Commands
```powershell
cd src-tauri

# Run pure protocol & macro unit tests
cargo test

# Build release executable
cargo build --release
```

The built binary is written to `src-tauri/target/release/m17r2-rgb.exe` alongside `WebView2Loader.dll`. You can also run `install.bat` from the repo root to install it to `%LOCALAPPDATA%\Programs\m17r2-rgb` with a Start Menu shortcut (and `uninstall.bat` to remove it).

---

## Project Layout

```text
m17r2-rgb/
├── docs/
│   └── PROTOCOL.md          # Complete Alienware m17 R2 USB HID protocol spec
├── src-tauri/
│   ├── src/
│   │   ├── main.rs          # Tauri commands & app lifecycle
│   │   ├── protocol.rs      # Pure packet builders, gamma math, validation & tests
│   │   ├── hid.rs           # Cached HidBus transport with auto-reconnect
│   │   ├── macros.rs        # COL04 Macro A–D listener, ShellExecuteW & SendInput
│   │   ├── hotkey.rs        # Debounced global Fn+F12 (VK_F18) hook
│   │   ├── power.rs         # Suspend/resume/shutdown broadcasts & flash fingerprint
│   │   ├── system.rs        # Autostart registry, atomic saves & wake recovery
│   │   ├── tray.rs          # System tray menu & theme quick-switcher
│   │   └── extras.rs        # Idle/battery/app ticks, dimming, OSD & backup
│   ├── icons/icon.ico       # Multi-size Legend stadium app icon
│   ├── Cargo.toml
│   ├── build.rs
│   └── tauri.conf.json
├── ui/
│   ├── index.html           # Single-file OLED dark UI & 1:1 chassis visualizer
│   ├── extras.js            # Automation, per-app rules, OSD & backup UI
│   └── osd.html             # On-screen display popup pill
├── install.bat
└── uninstall.bat
```

---

## Disclaimer

This is an unofficial community project for the Alienware m17 R2 and is not affiliated with or endorsed by Dell or Alienware. Use hardware flash/NVRAM saves carefully.
