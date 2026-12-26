# Alienware m17 R2 RGB protocol & Windows controller

Reverse-engineered USB HID protocol documentation for the **Alienware m17 R2**, plus a small Windows 10/11 desktop app built on top of it with Rust and Tauri v2.

## Protocol docs (the main event)

If you're writing your own controller, OpenRGB plugin, script, or Linux/Windows tool, start here:

**[docs/PROTOCOL.md](docs/PROTOCOL.md)**

It covers both controllers inside the m17 R2:

- **Chassis (`187C:0550`)**
  - 34-byte output report format (`0x00` pad + `0x03` payload) and the `GET_REPORT` handshake
  - Independent 3-zone live control (`0x00` left ring, `0x01` right ring, `0x03` lid Alien head)
  - Opcodes `0x21` (live RAM + persistent slot `0x61`), `0x22` (power button NVRAM `0x5B-0x60`), `0x23` (zone select), `0x24` (effect steps)
  - Stock power-button presets, verified mode encodings, and timing tables (Pulse `tempo` vs `duration`)
- **Keyboard (`0D62:1A1C`, Report ID `0xCC`)**
  - 64-byte feature reports on `COL02` (`UP=0xFF89, U=0x00CC`)
  - Brightness and gamma 2.2 curve (`cc 79`, `cc 8b`, `cc 83`), visible down to `0x01`, lock LEDs independent
  - All 9 global hardware effects (`cc 80`), 4-way wave direction (`pkt[6]`), and key-reactive trigger (`pkt[7]=0x03`)
  - Per-key RGB (`cc 8c`), streaming throughput limits, flash save (`cc 84 03`), and switching back to global modes
  - Complete 7x20 sparse key matrix (108 active IDs, 6 aliases, 32 ghost slots, unlit spacebar)
  - `COL04` Macro A-D input reports and `Fn+F12` (`VK_F18`) behavior

## Important note about AWCCService

Don't stop, kill, or disable `AWCCService`. On the m17 R2, force-ending it in Task Manager can cause a `CRITICAL_PROCESS_DIED` BSOD. Leave it running.

## Windows app

The repo also includes a lightweight Rust + Tauri v2 Windows app that implements the full spec:

- Download `m17r2-rgb-windows-x64.zip` from [Releases](../../releases)
- Keep `m17r2-rgb.exe` and `WebView2Loader.dll` in the same folder and run `m17r2-rgb.exe`
- Requires Windows 10 (1803+) or Windows 11 with WebView2

What's in the app:
- All 9 keyboard hardware modes, 4-way wave, key-reactive toggle, per-key painting (right-click erase, Alt+click eyedropper), unlit spacebar
- Live m17 R2 rear and lid preview with 3 independent chassis zones
- Staged power-button NVRAM slots (`0x5B-0x60`) with one-click restore to stock
- Macro A-D tap and long-press actions (`ShellExecuteW` + `SendInput`), `Fn+F12` cycle, `Ctrl+Alt+R`, tray switcher, OSD popup
- Per-app theme switching, idle/battery dimming, and JSON backup/import

## Building from source

```powershell
cd src-tauri
cargo test
cargo build --release
```

Binary ends up at `src-tauri/target/release/m17r2-rgb.exe` next to `WebView2Loader.dll`. `install.bat` copies it to `%LOCALAPPDATA%\Programs\m17r2-rgb` with a Start Menu shortcut (`uninstall.bat` removes it).

## Disclaimer

Unofficial community project, not affiliated with Dell or Alienware.
