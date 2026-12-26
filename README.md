# m17 R2 RGB

A small Windows 10/11 RGB controller for the Alienware m17 R2, built with Rust and Tauri v2.

It talks straight to the keyboard and chassis over USB HID. No Electron, no external CDNs, no replacing AWCC.

## Important note about AWCCService

Don't stop, kill, or disable `AWCCService`. On the m17 R2, force-ending it in Task Manager can cause a `CRITICAL_PROCESS_DIED` BSOD. This app runs alongside it and leaves it alone.

## What it does

- **Keyboard (`0D62:1A1C`)**
  - All 9 built-in hardware modes: Static, Breathing, Wave, Arrow Wave, Pulse, Morph, Scanner, Laser, and Spectrum
  - 4-way wave direction and key-reactive trigger toggle on animated modes
  - Per-key RGB on the 103-key Canadian layout with drag painting, right-click erase, Alt+click color pick, and group presets (the spacebar has no LED so it stays unlit)
  - Gamma 2.2 brightness down to `0x01`, independent Caps/Num lock LEDs, and `Fn+F12` 3-step cycling (Full, Night Dim, Off)
  - Manual Save to Laptop button (`cc 84 03`) to write to keyboard flash
- **Chassis (`187C:0550`)**
  - Live rear and lid preview matching the m17 R2 layout (stadium ring, vents, rear ports, Alien head, and the `17` on the lid)
  - 3 independent zones that can run linked or mixed modes (`0x00` left ring, `0x01` right ring, `0x03` lid Alien head)
  - Live updates stay in RAM (`0x21`); saving writes to slot `0x61`
- **Power button battery colors (zone `0x02`, NVRAM `0x5B-0x60`)**
  - Changes stage locally and only write when you hit Write to button or Apply
  - One-click restore back to stock presets
- **Macro keys A-D (`COL04`)**
  - Tap and long-press actions (8 total; hardware doesn't auto-repeat)
  - Launches apps with `ShellExecuteW` and sends shortcuts with `SendInput`
- **Extras**
  - Per-app theme switching, idle dimming, and battery dimming
  - Tray quick theme switcher, Start with Windows, wake re-apply, global `Ctrl+Alt+R` shortcut, and a small OSD popup
  - JSON backup and import (prompts before importing any custom launch commands)

## Download

1. Grab `m17r2-rgb-windows-x64.zip` from the [Releases](../../releases) page.
2. Keep `m17r2-rgb.exe` and `WebView2Loader.dll` in the same folder.
3. Run `m17r2-rgb.exe`. Requires Windows 10 (1803+) or Windows 11 with WebView2 (already installed on modern Windows).

## Protocol docs

The USB HID protocol notes are in [docs/PROTOCOL.md](docs/PROTOCOL.md). Covers report formats, chassis opcodes, keyboard opcodes, stock power-button slots, and the full 7x20 key matrix.

## Building from source

You need Windows 10/11, a stable Rust toolchain, C++ build tools (or MinGW-w64), and WebView2.

```powershell
cd src-tauri
cargo test
cargo build --release
```

The built binary ends up at `src-tauri/target/release/m17r2-rgb.exe` next to `WebView2Loader.dll`. You can also run `install.bat` to put it in `%LOCALAPPDATA%\Programs\m17r2-rgb` with a Start Menu shortcut (`uninstall.bat` removes it).

## Disclaimer

Unofficial community project, not affiliated with Dell or Alienware.
