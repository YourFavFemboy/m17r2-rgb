# Alienware m17 R2 USB HID RGB Protocol (Windows)

Reference specification for the two independent USB HID lighting controllers inside the **Alienware m17 R2** on **Windows 10/11**.

> **CRITICAL — NEVER stop, kill, or disable `AWCCService`.**
> Force-ending `AWCCService` in Task Manager can trigger a `CRITICAL_PROCESS_DIED` BSOD on the m17 R2. Leave it running untouched.

---

## Hardware Summary

| Controller | VID:PID | Usage Page / Usage | Report Format | Handshake |
| :--- | :---: | :---: | :--- | :--- |
| **Chassis** | `187C:0550` | `UP=0xFF00, U=0x0001` | Output Report `34` bytes (`0x00` pad + `0x03` + 32B payload) | `GET_REPORT` after ~15–16 ms |
| **Keyboard (RGB)** | `0D62:1A1C` | `UP=0xFF89, U=0x00CC` (`COL02`) | Feature Report `64` bytes (starts directly with `0xCC`, no pad) | None needed for live packets |
| **Macro Keys A–D** | `0D62:1A1C` | `UP=0x000C, U=0x0001` (`COL04`) | Input Report `3` bytes (`02 4c..4f 00` press, `02 00 00` release) | Overlapped/timeout read |

- **Factory default blues differ:** Chassis = `#00F0F0`, Keyboard = `#00FFFF`.
- **Sleep/wake & reboot:**
  - Unsaved live RAM (`0x21`, unsaved `cc 80`/`cc 8c`) **resets on sleep/wake** — re-apply on `WM_POWERBROADCAST`.
  - Saved chassis slot `0x61` and keyboard `cc 84 03` **persist across sleep/wake and reboot**.

---

## 1. Chassis Controller (`187C:0550`)

Transfer type: `HidD_SetOutputReport` / `HidD_GetInputReport` (34 bytes on Windows when `OutputReportByteLength == 34`: byte `0` = `0x00`, byte `1` = `0x03`, bytes `2..33` = payload).
After every `SET_REPORT`, wait **~15–16 ms** and issue `GET_REPORT`. After NVRAM erase (`0x04`) and close (`0x02`) packets, add an extra **280–300 ms** delay.

### Zones (seated, facing screen)
- `0x00` — **Left rear ring** (WASD side)
- `0x01` — **Right rear ring** (Numpad side)
- `0x03` — **Lid Alien head logo**
- `0x02` — **Power button** (*NVRAM-only via opcode `0x22`; never target `0x02` in live `0x21`/`0x23` writes*)

*(All 3 live zones can simultaneously run different modes.)*

### Opcodes
- **`0x21` — Live Control & Persistent Theme Slot `0x61`**
  - Live: `03 21 00 01 ff ff` → `0x23`/`0x24` → `03 21 00 03 00 ff`
  - Save `0x61`: `03 21 00 04 00 61` (wait 300 ms) → `03 21 00 01 00 61` → `0x23`/`0x24` → `03 21 00 02 00 61` (wait 300 ms) → `03 21 00 06 00 61`
- **`0x22` — Power Button NVRAM (`0x5B–0x60`)**
  - Mandatory 6-packet sequence targeting zone `0x02`:
    1. `03 22 00 04 00 XX` (wait 300 ms)
    2. `03 22 00 01 00 XX`
    3. `03 23 01 00 01 02` *(required)*
    4. `03 24 <payload>`
    5. `03 22 00 02 00 XX` (wait 300 ms)
    6. `03 22 00 06 00 XX` *(required)*
- **`0x23` — Zone Selector**
  - All 3 live zones: `03 23 01 00 03 00 01 03`
  - Rear pair: `03 23 01 00 02 00 01`
  - Single zone: `03 23 01 00 01 <zone>`
- **`0x24` — Effect Steps (max 3 × 8-byte steps per packet)**
  - Format: `[0x03, 0x24, (mode, dur_hi, dur_lo, tempo_hi, tempo_lo, R, G, B)...]`
  - `mode`: `0x00` Static/Color, `0x01` Pulse (**`tempo` controls blink rate**; `duration` holds color), `0x02` Smooth fade.
  - `duration` & `tempo`: big-endian `u16` in ms.
  - No hardware brightness opcode — scale RGB in software. `00 00 00` = Off.

### Stock Power-Button Slots (`0x22`, Zone `0x02`)

| Slot | Power State | Stock Preset |
| :--- | :--- | :--- |
| `0x5B` | Sleep on AC | Breathing `#00F0F0` ↔ `#000000` (`1000 ms`, `tempo 100 ms`) |
| `0x5C` | AC full / charge cap | Solid `#00F0F0` (`2000 ms`) |
| `0x5D` | Charging on AC | Breathing `#00F0F0` ↔ `#FF9900` (`1000 ms`, `tempo 100 ms`) |
| `0x5E` | Sleep / BIOS-exit on battery | Breathing `#FF9900` ↔ `#000000` (`1000 ms`, `tempo 100 ms`) |
| `0x5F` | On battery (awake) | Solid `#FF9900` (`2000 ms`) |
| `0x60` | Low / critical battery (~12%) | Pulse `#FF9900` (`2000 ms`, `tempo 100 ms`) |

### Verified Chassis Modes & Speeds

| Mode | Steps | Speed Control | Slow | Default / Med | Fast |
| :--- | :--- | :--- | :---: | :---: | :---: |
| Morph | `0x02` + `0x02` (or `0x00`) | `duration` (`tempo=0x0064`) | `4999 ms` | `2999 ms` | `499 ms` |
| Pulse | `0x01` | **`tempo`** (`duration=0x07D0`) | `250 ms` | `100 ms` | `15 ms` (avoid `<50 ms`) |
| Color | `0x00` | — | — | `2000 ms` | — |
| Breathing | `0x02` + `0x02` (color ↔ black) | `duration` (`tempo=0x0064`) | `2500 ms` | `1500 ms` | `499 ms` |
| Spectrum | 7 × `0x02` (3 chained pkts) | `duration` (`tempo=0x000F`) | `1071 ms` | `642 ms` | `214 ms` |
| Rainbow Wave | 3 zones × 7 × `0x02` (`[0x03,0x01,0x00]`) | `duration` (`tempo=0x000F`) | `714 ms` | `428 ms` | `142 ms` |
| Default Blue | `0x00` `#00F0F0` | — | — | `2000 ms` | — |

Shared 7-color palette: Red `FF0000`, Orange `FFA500`, Yellow `FFFF00`, Green `008000`, Deep Sky Blue `00BFFF`, Blue `0000FF`, Purple `800080`.

---

## 2. Keyboard Controller (`0D62:1A1C`, Report ID `0xCC`)

### Brightness & Gamma 2.2
- Fast live drags: `cc 83 38 9c <b83>` alone (visible down to `0x01`; `0x00` = Off).
- Full synced sequence (discrete changes, `Fn+F12`, startup, pre-save):
  1. `cc 79 7b <0x0f..0x21> 7c <0x23..0x35> 87 00 f0 f0 <b79> ff 50 00 <b79> ff e0 00 <b79> 77`
  2. wait `31 ms` → `cc 79 88`
  3. wait `31 ms` → `cc 8b 01 <b8b> 00 00 00 00`
  4. wait `63 ms` → `cc 83 38 9c <b83>`
- Caps Lock & Num Lock pinhole LEDs are **independent of `cc 83`**.
- **Gamma 2.2:** `raw = round((pct / 100)^2.2 * 255)`; `0%` → `(0,0)`, `100%` → `(0xFF, 0xFE)`, otherwise `b83 = clamp(raw, 1, 254)` and `b79 = b83 | 1`.
- Preferred night dim (`35%`): `b79=0x19`, `b8b=0x18`, `b83=0x18`.

### Status Polls (`GET_REPORT`)
- `cc 94 00` → state dump (byte `2`: active mode `0x80`/`0x8c`, byte `9`: `<b79>`, byte `21`: `<b8b>`)
- `cc 93 00` → fixed `cc 93 17 11 03 ff`
- `cc 96 00` → fixed `cc 96 01 00 00 00`

### Global Hardware Effects (`cc 80`)
Packet layout (64 bytes, 0-based indices):
```text
cc 80 <effect_id> <dur> 00 00 <dir> <trig> 01 <cm> <R1 G1 B1> <R2 G2 B2> <p16>
```
- `pkt[6]` (`dir`): `0x00`/`0x01` R→L, `0x02` L→R, `0x03` Bot→Top, `0x04` Top→Bot (on Wave `0x03`; Arrow Wave uses horizontal `0x01`/`0x02`).
- `pkt[7]` (`trig`): `0x01` continuous, `0x03` key-reactive one-shot.

| Mode | `id` | `cm=1` (rainbow) | `pkt[7]=0x03` Reactive | Fast `(dur,p16)` | Med `(dur,p16)` | Slow `(dur,p16)` | Color Notes |
| :--- | :---: | :---: | :--- | :---: | :---: | :---: | :--- |
| Static | `0x01` | Ignored | Ignored | `(0,0)` | `(0,0)` | `(0,0)` | `c1` only |
| Breathing | `0x02` | Dark (`cm=0` only) | Yes | `(1,2)` | `(7,5)` | `(9,6)` | `c1` only |
| Wave | `0x03` | Rainbow | Yes (keeps `dir`) | `(2,2)` | `(5,5)` | `(9,6)` | `c1` if `cm=0` |
| Arrow Wave | `0x04` | Rainbow | Yes (alternates `c1`/`c2`) | `(1,2)` | `(5,5)` | `(9,6)` | Uses `c1` + `c2` *(wraps near `0x0F`)* |
| Pulse | `0x08` | Rainbow | Quirk (multi-pulse burst) | `(1,2)` | `(5,5)` | `(15,7)` | `c1` only |
| Morph | `0x09` | **Use `cm=0` only** | Yes (one-shot fade) | `(1,2)` | `(5,5)` | `(15,7)` | Uses `c1` + `c2` |
| Scanner | `0x0A` | Dark (`cm=0` only) | Yes (one-shot L→R→L) | `(4,5)` | `(7,6)` | `(15,7)` | `c1` only |
| Laser | `0x0B` | Same | Built-in (`COL03` only) | `(5,5)` | `(5,5)` | `(5,5)` | Fixed silver; ignores `COL04` macros |
| Spectrum | `0x0E` | Always `cm=1` | Yes (one-shot cycle) | `(2,4)` | `(6,1)` | `(7,2)` | Built-in palette |

### Per-Key RGB (`cc 8c`)
1. 3 enable-mask packets: `cc 8c 05 00 <60B>` (`0x01–0x3C`), `cc 8c 06 00 <60B>` (`0x3D–0x78`), `cc 8c 07 00 <20B>` (`0x79–0x8C`). Set all 108 active IDs to `0x01` (keep Windows alias `0x68=1`).
2. Header: `cc 8c 01 01 01 00 00 01 01 01 00 00 00 00 00 00 00 01`
3. Color chunks: `cc 8c 02 00` + up to 15 × `[id, R, G, B]` tuples.
4. Commit: `cc 8c 13 00` (+ brightness packets).
- Exit per-key back to global `cc 80`: send `cc 8c 10 00`, then `cc 8c 01 <id>` for `0x01, 0x02, 0x05, 0x08, 0x09, 0x0E`.
- Throughput: full 108-key frame ≈ `148 ms` (~6.7 FPS); 4-key partial update ≈ `4.9 ms` (~204 FPS).

### Flash Save (`cc 84 03`)
- Packet: `[0xCC, 0x84, 0x03, 0x00...]` (64 bytes). Triggers a ~26.5 ms MCU write stall. Explicit Save only!

### Hotkeys & `COL04` Macros
- **`Fn + F12`:** emits `VK_F18` (`0x81`, scan `0x69`). Swallow via `WH_KEYBOARD_LL` returning `1` so AWCC doesn't fight your cycle.
- **`Fn + Space`:** swallowed by firmware (plain Space).
- **`Macro A–D` (`COL04`):** Press `02 4c..4f 00` → Release `02 00 00`. No auto-repeat (great for tap vs. long-press); single-slot (no chords).

---

## 3. Sparse 7×20 Key Matrix (`0x01`–`0x8C`)

140 total slots = **108 active IDs** (102 unique backlit keys + **6 aliases**) + **32 ghost slots** (no Spacebar LED). `0x8D` wraps to `0x01`.

- **Aliases (last write wins):** Backspace `0x23/0x24`, Caps Lock `0x3D/0x3E`, Left Shift `0x51/0x52`, Windows `0x67/0x68` *(keep `0x68=1` in mask)*, Num 0 `0x75/0x76`, Num Enter `0x64/0x78`.

```text
# Row 1 (0x01-0x14): 20/20 active
0x01=Esc       0x02=F1        0x03=F2        0x04=F3        0x05=F4
0x06=F5        0x07=F6        0x08=F7        0x09=F8        0x0A=F9
0x0B=F10       0x0C=F11       0x0D=F12       0x0E=Home/Prt  0x0F=End/Pause
0x10=Del/Ins   0x11=Macro A   0x12=Macro B   0x13=Macro C   0x14=Macro D

# Row 2 (0x15-0x28): ghost 0x22; alias 0x23/0x24=Backspace
0x15=Grave(`)  0x16=1         0x17=2         0x18=3         0x19=4
0x1A=5         0x1B=6         0x1C=7         0x1D=8         0x1E=9
0x1F=0         0x20=-         0x21==         0x22=(ghost)   0x23=Backspace
0x24=Backspace 0x25=NumLock   0x26=Num /     0x27=Num *     0x28=Num -

# Row 3 (0x29-0x3C): ghosts 0x2A, 0x37, 0x3C
0x29=Tab       0x2A=(ghost)   0x2B=Q         0x2C=W         0x2D=E
0x2E=R         0x2F=T         0x30=Y         0x31=U         0x32=I
0x33=O         0x34=P         0x35=[         0x36=]         0x37=(ghost)
0x38=\         0x39=Num 7     0x3A=Num 8     0x3B=Num 9     0x3C=(ghost)

# Row 4 (0x3D-0x50): ghosts 0x4A, 0x4C; alias 0x3D/0x3E=CapsLock
0x3D=CapsLock  0x3E=CapsLock  0x3F=A         0x40=S         0x41=D
0x42=F         0x43=G         0x44=H         0x45=J         0x46=K
0x47=L         0x48=;         0x49='         0x4A=(ghost)   0x4B=Enter
0x4C=(ghost)   0x4D=Num 4     0x4E=Num 5     0x4F=Num 6     0x50=Num +

# Row 5 (0x51-0x64): ghosts 0x53, 0x5E, 0x60; aliases 0x51/0x52=LShift, 0x64/0x78=NumEnter
0x51=LShift    0x52=LShift    0x53=(ghost)   0x54=Z         0x55=X
0x56=C         0x57=V         0x58=B         0x59=N         0x5A=M
0x5B=,         0x5C=.         0x5D=/         0x5E=(ghost)   0x5F=RShift
0x60=(ghost)   0x61=Num 1     0x62=Num 2     0x63=Num 3     0x64=Num Enter

# Row 6 (0x65-0x78): ghosts 0x6A-0x6F (Spacebar); aliases 0x67/0x68=Win, 0x75/0x76=Num0, 0x78/0x64=NumEnter
0x65=LCtrl     0x66=Fn        0x67=Windows   0x68=Windows   0x69=LAlt
0x6A-0x6F=(ghost / unlit Spacebar)
0x70=RAlt      0x71=RCtrl     0x72=Page Up   0x73=Arrow Up
0x74=Page Down 0x75=Num 0     0x76=Num 0     0x77=Num Del   0x78=Num Enter

# Row 7 (0x79-0x8C): ghosts 0x79-0x85, 0x89-0x8C
0x86=ArrowLeft 0x87=ArrowDown 0x88=ArrowRight
```
