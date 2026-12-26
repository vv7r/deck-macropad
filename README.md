# Deck

<p align="center">
  <a href="../../releases"><img alt="release v1.4.0" src="https://img.shields.io/badge/release-v1.4.0-007ec6"></a>
  <img alt="platform Windows | Linux x64 | macOS arm64" src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20x64%20%7C%20macOS%20arm64-007ec6">
  <img alt="runtime none" src="https://img.shields.io/badge/runtime-none-2ea043">
  <img alt="built with Rust + egui" src="https://img.shields.io/badge/built%20with-Rust%20%2B%20egui-b7410e">
  <img alt="firmware v1.5" src="https://img.shields.io/badge/firmware-v1.5-8250df">
  <a href="LICENSE"><img alt="license MIT" src="https://img.shields.io/badge/license-MIT-007ec6"></a>
</p>

**English** · [Français](README.fr.md) · [Changelog](CHANGELOG.md)

Cross-platform desktop controller (**Windows**, **Linux**, **macOS**) and custom RGB firmware for the **1189:8840** USB macropad (12 keys, 2 clickable rotary encoders, per-key RGB LEDs). Replaces the vendor software with a single lightweight Rust executable, and optionally unlocks rich hardware per-key lighting effects on units powered by the **JieLi AC6321A (`BD19`)** microcontroller.

<p align="center">
  <img src="docs/product-1189-8840.jpg" alt="1189:8840 12-Key 2-Knob USB Macropad" width="520">
</p>

- **Cross-platform**: native builds for **Windows** (`x64`), **Linux** (`x64`), and **macOS** (`Apple Silicon`).
- **Bilingual UI & Tools**: English & French (follows OS language automatically, or selectable in Settings).
- **Ultra-lightweight**: runs as a minimal background tray daemon (**~3 MB private RAM on Windows**, **0% idle CPU**, zero GPU/OpenGL context while closed); the `egui` settings window is spawned on demand and frees 100% of its memory as soon as you close it.
- **All-in-one interactive firmware assistant**: single guided script (`deck-tool.bat` / `./deck-tool.sh`) handling `UBOOT` entry, read-only flash backup, `.key` generation, firmware compilation, flashing, and factory restore.

<p align="center">
  <img src="docs/screenshots/dashboard.jpg" alt="Deck dashboard: live deck view, output volume, lighting effect and profile" width="760">
</p>

| Keys | Knobs | Lighting |
|:---:|:---:|:---:|
| <img src="docs/screenshots/keys.jpg" alt="Keys page: per-key action inspector" width="250"> | <img src="docs/screenshots/knobs.jpg" alt="Knobs page: per-app or output volume roles" width="250"> | <img src="docs/screenshots/lighting.jpg" alt="Lighting page: built-in effects, press effect and live preview" width="250"> |

---

## Table of Contents

1. [Features](#features)
2. [Hardware Model & Where to Buy](#hardware-model--where-to-buy)
3. [Original Firmware vs. Custom Firmware](#original-firmware-vs-custom-firmware)
4. [Quick Start — Desktop App (Windows, Linux, macOS)](#quick-start--desktop-app-windows-linux-macos)
5. [Check Your Hardware Before Flashing](#check-your-hardware-before-flashing)
6. [Custom Firmware Guide (Interactive & Step-by-Step)](#custom-firmware-guide-interactive--step-by-step)
   - [Critical Note: Direct USB Port & Internal Motherboard Hubs](#critical-note-direct-usb-port--internal-motherboard-hubs)
   - [Interactive All-in-One Script (`deck-tool`)](#interactive-all-in-one-script-deck-tool)
   - [Prerequisites & External Tools](#prerequisites--external-tools)
   - [Step 1 — Wiring & Entering USB Update Mode (`UBOOT`)](#step-1--wiring--entering-usb-update-mode-uboot)
   - [Step 2 — Full Read-Only Flash Backup & Chip Key Extraction](#step-2--full-read-only-flash-backup--chip-key-extraction)
   - [Step 3 — Generating Your Chip Key File (`.key`)](#step-3--generating-your-chip-key-file-key)
   - [Step 4 — Building the Custom Firmware](#step-4--building-the-custom-firmware)
   - [Step 5 — Flashing the Custom Firmware](#step-5--flashing-the-custom-firmware)
   - [Subsequent Updates (No ESP32 Needed)](#subsequent-updates-no-esp32-needed)
   - [Restoring the Original Factory Firmware](#restoring-the-original-factory-firmware)
7. [Hardware Pinout, Bluetooth/Battery Pads & Limitations](#hardware-pinout-bluetoothbattery-pads--limitations)
8. [Building the Desktop App from Source](#building-the-desktop-app-from-source)
9. [Repository Layout](#repository-layout)
10. [Credits & License](#credits--license)

---

## Features

- **12 Programmable Keys**:
  - **Soundboard**: play audio clips (`mp3`, `wav`, `ogg`, `flac`, `m4a`, `aac`) with per-key & master volume, loop toggle, overlap or restart, stop-others, and a dedicated audio output device (e.g. VB-Cable or a PipeWire virtual sink for Discord).
  - **Keyboard Shortcuts**: record and send any modifier + key combination into the active window.
  - **Launcher**: open applications, scripts, folders, shortcuts, or web URLs with optional arguments.
  - **Stop All Sounds** & **Switch Profile** (cycle or jump to a specific profile).
  - **Drag & Drop**: drag a key onto another in the Keys view to swap their actions, labels, and per-key LED colors.
- **2 Clickable Knobs**:
  - **Applications mode**: turn to adjust the volume of a specific app playing audio (Spotify, Discord, games, browser…); click the knob to cycle through active audio sessions (*Windows Core Audio, Linux PipeWire/PulseAudio, macOS 14.2+ Core Audio process taps*).
  - **Audio Output mode**: turn to adjust output volume; click the knob to cycle and switch the **system default audio output** instantly (*Windows native COM, Linux `pactl`, macOS CoreAudio + `SwitchAudioSource` to switch outputs*).
- **Click-Through On-Screen Overlay**:
  - Crisp HUD showing target name, color-coded dots, mute state, and volume bar. Never steals focus from fullscreen games. Adjustable screen anchor, margins, scale, opacity, display duration, and active-monitor tracking.
- **Profiles, Orientations & Themes**:
  - Unlimited profiles (each with its own keys and knob roles), 4 physical deck orientations (portrait, upside-down, landscape knobs-left, landscape knobs-right — renumbers keys automatically without recalibrating), 4 UI color themes, and optional OS login autostart (`--tray`).

---

## Hardware Model & Where to Buy

This project was built for the generic **12-key + 2-knob RGB USB-C macropad** (`USB VID:PID 1189:8840`), commonly sold on AliExpress:

- **Reference AliExpress listing (wired, non-Bluetooth version used for this project)**: <https://www.aliexpress.com/item/1005007980710302.html>

> [!WARNING]
> **No Chip Guarantee!** Even when ordering from the exact same AliExpress listing, sellers frequently ship different internal PCB revisions inside identical plastic/acrylic enclosures:
> - Some units contain a **JieLi AC6321A (`BD19`)** microcontroller on PCB **`AX-@KEY12-V02`** (compatible with **both** our desktop app and our custom RGB firmware).
> - Other units contain a **WCH CH57x** (`CH571` / `CH573` / `CH552`) microcontroller (**compatible with our desktop app**, **NOT** compatible with our custom firmware).
>
> **We cannot guarantee which chip you will receive.** Always open the 4 screws on the back to verify the chip before attempting any firmware dump or flash!

---

## Original Firmware vs. Custom Firmware

The desktop app and the custom firmware are **independent and complementary**:
- **You do NOT need to flash your deck to use the app.** Sounds, shortcuts, per-app/per-output volume, profiles, and the on-screen overlay all work out of the box on the factory firmware across Windows, Linux, and macOS.
- **The custom firmware** preserves the exact USB VID/PID (`1189:8840`), HID descriptors, key programming protocol, and key numbering, while adding an extended `03 FA …` HID command set on interface `0` (`MI_00`) that the app detects automatically (**Device → Firmware**).

| Capability | Original Factory Firmware | Custom JieLi Firmware (`DKFW`) |
| :--- | :---: | :---: |
| Sounds, shortcuts, app launcher, profiles, knobs, overlay | ✔ | ✔ |
| Works on both JieLi and WCH CH57x hardware revisions | ✔ | **JieLi AC6321A only** |
| Background lighting effects | 1 mode & 1 color (out of 8) for the whole pad | **9 hardware effects** (static, per-key RGB, 2/3-color angled gradient, rainbow, color cycle, breathing, twinkle, fire) |
| Key-press lighting effects | Basic single-mode | **4 overlay effects** (flash, ripple, cross, rainbow) with independent color, fade/hold, duration & brightness |
| Live volume bar on key LEDs when turning a knob | ✘ | ✔ (target color or custom color, brightness, hold time) |
| Leave the LEDs to another app (one switch) | ✔ | ✔ |
| One-click reboot into USB update mode (`UBOOT`) | ✘ (requires ESP32 USB key once) | ✔ (**Device → Restart in update mode**) |

> **When the Deck app is not running**: the deck sends media codes that nothing uses, written once by the app (`0x120–0x12B` for the keys, `0x130–0x135` for the knobs, all reserved in the USB HID tables). No keyboard key is pressed, so neither the system nor a game reacts to them. Its LEDs keep running standalone in hardware from internal flash.

> **Already using an RGB app for the whole PC?** Turn on **Let another app control the LEDs**, at the top of the settings on the **Lighting** page: Deck then leaves the LEDs alone (no background effect, no volume bar), and everything else keeps working. With the custom firmware, that app can light the keys through the [`03 FA …` commands](hardware/firmware/README.md#driving-the-leds-from-another-app), and the key-press effect set in Deck still plays over its colours; it can also read the `external` key of the `[led]` section in `config.toml`.

---

## Quick Start — Desktop App (Windows, Linux, macOS)

Download the archive or binary for your OS from the [Releases](../../releases) page:

### Windows (`Deck-windows-x64.exe` / `Deck.exe`)
1. Run **`Deck.exe`** (single portable executable, no installer, standard Windows HID drivers).
2. Config file: **`%APPDATA%\deck\config.toml`**.

### Linux (`Deck-linux-x64`)
1. Install the udev rule once so `Deck` can access USB HID (`hidraw`) and input events (`evdev`) without `root`:
   ```bash
   sudo cp hardware/99-deck-1189-8840.rules /etc/udev/rules.d/
   sudo udevadm control --reload-rules && sudo udevadm trigger
   # Unplug and replug the deck once
   ```
2. Optional runtime helpers:
   - Audio control uses **`pactl`** (`pulseaudio-utils` / `pipewire-pulse`, preinstalled on most desktop distros).
   - Keyboard shortcut injection uses **`wtype`** on Wayland or **`xdotool`** on X11.
3. Make the binary executable and launch it:
   ```bash
   chmod +x Deck-linux-x64
   ./Deck-linux-x64
   ```
4. Config file: **`~/.config/deck/config.toml`**.

### macOS (`Deck-macos-arm64.dmg`, Apple Silicon)
1. Open the `.dmg` and drag **Deck** into **Applications**.
2. First launch: the app is not notarized by Apple, so macOS blocks it once. Right-click **Deck** in Applications → **Open**, or go to **System Settings → Privacy & Security** and click **Open Anyway**. Deck then lives in the **menu bar** (no Dock icon); its settings window opens from there.
3. Allow **Deck** in **System Settings → Privacy & Security**:

   | Setting | What it is for |
   |---|---|
   | **Input Monitoring** | **Required.** Reading the deck's keys and knobs (`IOHIDManager`). Without it the deck shows as connected, but keys and knobs do nothing. |
   | **Screen & System Audio Recording** → **System Audio Recording Only** | The knobs' **Applications** mode (per-app volume, macOS 14.2+). macOS asks the first time you turn such a knob. |
   | **Accessibility** | The **Keyboard Shortcut** key action (`CGEventPost`). |

   macOS asks for each permission only once. If **Deck** is missing from a list (request dismissed, entry removed…), click **+** under the list, press **⌘⇧G**, type `/Applications/Deck.app` and switch it on — or drag **Deck** from the Finder into the list. Deck picks the permission up by itself, no restart needed.
4. **After every Deck update**: Deck is signed *ad hoc* (no paid Apple Developer ID), so macOS ties each permission to the exact build and silently stops honouring it when the app changes. Symptom: the deck is detected, but keys and knobs do nothing (or per-app volume reports a permission error). Fix: in each list above, select **Deck**, remove it with **−**, then add it back with **+**.
5. **Coming from an earlier Deck version**: press a key or turn a knob, then click **Update the deck** at the bottom of the window. The codes of earlier versions press Ctrl, Shift and Alt, which games react to, and the oldest ones (bare `F14`/`F15`) change the Mac's display brightness before Deck can see them. (Old codes are still recognised, so nothing breaks in the meantime.)
6. **Custom firmware**: detected on macOS as on Windows (**Device** page: *Deck firmware v1.5 detected*). macOS does not send the HID `SET_IDLE` request the deck's USB stack waits for before answering, so Deck sends it itself.
7. **Per-app volume** (*Applications* knob mode): lists the apps with a Dock icon that played sound in the last 10 minutes (a browser's audio helper counts as the browser). macOS has no per-app volume API: below 100 %, Deck mutes the app's own output through a Core Audio *process tap* and plays it again at the chosen volume on the default output; back at 100 %, the tap is removed and the sound takes its normal path again.
8. *(Optional)* Install `SwitchAudioSource` (`brew install switchaudio-osx`) to switch between audio outputs with a knob click. Output volume and mute work natively (CoreAudio).
9. Config file: **`~/Library/Application Support/deck/config.toml`**.
10. **Debug tool** (`deck-debug-macos-arm64`, optional): a plain executable. Make it runnable and launch it from **Terminal**:
    ```bash
    xattr -d com.apple.quarantine deck-debug-macos-arm64
    chmod +x deck-debug-macos-arm64
    ./deck-debug-macos-arm64
    ```
    Started from Terminal, it uses **Terminal**'s permissions: allow **Terminal** under **Input Monitoring** to see the deck's keys in it.

### First-Time Calibration (All OSes)
1. Open **Device → Set up the deck…**:
   - **Step 1** writes media codes that nothing else uses into the deck's internal memory, once. After updating from an earlier Deck version, a click on **Update the deck**, at the bottom of the window, does it: no new calibration.
   - **Step 2** asks you to press each key and turn/click each knob once so physical positions match your layout.
2. Closing the window (`[X]`) exits the GUI process and leaves only the lightweight tray daemon running; choose **Quit** in the tray menu to stop everything.

---

## Check Your Hardware Before Flashing

> [!CAUTION]
> **The custom firmware is strictly for `1189:8840` macropads built around the JieLi AC6321A (`BD19` / `AC632N`) chip.**
> Visually identical `1189:8840` macropads built around a **WCH CH57x** microcontroller **must NOT be flashed with these tools.**

Unscrew the 4 screws on the back of your macropad and inspect the PCB and QFN32 chip:
- **Supported**: PCB silkscreen **`AX-@KEY12-V02`**, QFN32 chip bearing the **`JL` (JieLi)** logo (`AC6321A4` / `AC632N` family).
- **Unsupported for custom firmware** (use the desktop app only!): WCH `CH571` / `CH573` / `CH552` markings.

---

## Custom Firmware Guide (Interactive & Step-by-Step)

### Critical Note: Direct USB Port & Internal Motherboard Hubs

> [!IMPORTANT]
> **Plug the deck into a direct USB port — and try other ports if needed!**
>
> For first-time `UBOOT` entry, flash backup (dump), and flashing, the JieLi maskrom USB bootloader requires tight USB Start-Of-Frame (SOF) timing and direct raw SCSI transfers:
> 1. **Never plug the deck through an external USB hub**, monitor USB port, keyboard pass-through, or docking station.
> 2. **Watch out for internal motherboard hubs**: even when plugging straight into your PC, many motherboards (and almost all front-panel case ports) route several USB sockets through an **integrated internal USB hub chip** soldered onto the motherboard!
> 3. **If `BD19 UBOOT1.00` fails to appear, disconnects, or if dump/flash returns a SCSI timeout/error, simply unplug and try your other rear motherboard USB ports one by one** (USB 2.0 black ports or CPU-routed rear ports usually work immediately).

---

### Interactive All-in-One Script (`deck-tool`)

Instead of running separate commands manually, everything is consolidated into a **single bilingual interactive assistant** (`hardware/deck_tool.py`) with launchers for Windows, Linux, and macOS:

- **Windows**: double-click **`deck-tool.bat`** or run `.\deck-tool.bat` in a terminal.
- **Linux / macOS**: run **`./deck-tool.sh`** (or `python3 hardware/deck_tool.py`).

```text
────────────────────────────────────────────────────────────────────
  Deck Hardware Assistant  ·  Français / English
────────────────────────────────────────────────────────────────────
  [A] Guided first-time setup wizard (Steps 1 → 2 → 3 → 4 → 5)
  [1] Enter USB update mode (UBOOT: ESP32 key or HID command)
  [2] Back up original factory firmware (read-only + chip key)
  [3] Generate encrypted chip key file (.key)
  [4] Build custom firmware (app.bin)
  [5] Flash custom firmware
  [6] Restore original factory firmware (SHA-256 verified)
  [L] Passer en Français / Switch language
  [Q] Quit
```

**OS support matrix for firmware operations:**

| Firmware Step | Windows | Linux | macOS |
| :--- | :---: | :---: | :---: |
| `[1]` Enter `UBOOT` (ESP32 serial or HID command) | ✔ Native | ✔ Native | ✔ Native |
| `[2]` Read-only double-verified flash backup | ✔ Native (`\\.\X:`) | ✔ Native (`/dev/sgX`) | Via Linux VM (`4C4A:3442` USB passthrough)* |
| `[3]` Chip `.key` generation (pure-Python AES-128) | ✔ Native | ✔ Native | ✔ Native |
| `[4]` Firmware build (`app.bin`) | ✔ Native (`C:\JL`) | ✔ Via Wine (`C:\JL`) | Via Linux/Win VM or CI artifact |
| `[5]` Flash custom firmware | ✔ Native (`isd_download`) | ✔ Wine pack + native `/dev/sgX` | Via Linux VM (`4C4A:3442` USB passthrough)* |
| `[6]` Restore factory backup (SHA-256 verified) | ✔ Native (`\\.\X:`) | ✔ Native (`/dev/sgX`) | Via Linux VM (`4C4A:3442` USB passthrough)* |

*\*On macOS, Apple's `IOSCSIArchitectureModelFamily` kernel driver exclusively claims USB mass-storage devices (`BD19 UBOOT1.00`), blocking user-space vendor SCSI opcodes (`0xFB`/`0xFC`/`0xFD`). Passing the USB device `4C4A:3442` into a lightweight Linux VM (e.g. free [UTM](https://mac.getutm.app/) or VMware Fusion) lets `./deck-tool.sh` perform dump/flash/restore cleanly over `/dev/sgX`.*

---

### Prerequisites & External Tools

#### Hardware (required **only once** for the very first flash)
- **1× ESP32-C6** (or any ESP32 / **3.3 V** Arduino-compatible board such as RP2040, STM32, SAMD21).
  - **NEVER use a 5 V Arduino (Uno, Nano, Mega)**: USB data lines `D+`/`D-` are 3.3 V logic!
- **2× ~100 Ω resistors** (any value between 47 Ω and 220 Ω works).
- **A USB-A to USB-C data cable** with exposed `D+`, `D-`, and `GND` wires (or a USB breakout adapter) + jumper wires + a **multimeter**.

#### Software
1. **Python 3.10+** + `pyserial` (for ESP32 serial control in `deck_tool.py`):
   ```bash
   pip install pyserial
   ```
   *(Note: `deck_tool.py` includes built-in pure-Python AES-128 & JieLi CRC32, and can also automatically clone `jl-uboot-tool` and `fw-AC63_BT_SDK` when asked! On Linux, install `sg3-utils` / ensure the `sg` kernel module is loaded (`sudo modprobe sg`), plus `wine` if building/packing firmware locally.)*
2. **Arduino IDE** or **`arduino-cli`** with the Espressif ESP32 core (only for Step 1).
3. **[`kagaimiq/jl-uboot-tool`](https://github.com/kagaimiq/jl-uboot-tool)** at verified commit `adb3f18` in `hardware/dump/jl-uboot-tool` (provides `bd19loader.bin`; `deck-tool` offers to clone & checkout `adb3f18` automatically):
   ```bash
   git clone https://github.com/kagaimiq/jl-uboot-tool.git hardware/dump/jl-uboot-tool
   git -C hardware/dump/jl-uboot-tool checkout adb3f18
   ```
4. **JieLi PI32 Compiler Toolchain (`C:\JL`)** & **[`Jieli-Tech/fw-AC63_BT_SDK`](https://github.com/Jieli-Tech/fw-AC63_BT_SDK)** at commit `fdc018d` in `hardware/sdk/fw-AC63_BT_SDK` with our board patch (`deck-tool` can clone and apply `sdk_changes.patch` automatically):
   ```bash
   git clone https://github.com/Jieli-Tech/fw-AC63_BT_SDK.git hardware/sdk/fw-AC63_BT_SDK
   git -C hardware/sdk/fw-AC63_BT_SDK checkout fdc018d
   git -C hardware/sdk/fw-AC63_BT_SDK apply ../../firmware/sdk_changes.patch
   ```

---

### Step 1 — Wiring & Entering USB Update Mode (`UBOOT`)

The factory firmware has no software command to enter bootloader mode. For the first flash, JieLi chips enter their maskrom USB bootloader (`UBOOT`) when a handshake bitstream is injected onto `D+`/`D-` right at power-up, then released within microseconds so the PC can enumerate the chip.

**Nothing is written to the deck in this step.** If timing misses, the deck simply boots normally.

![ESP32-C6 wiring on the deck's USB cable](docs/wiring-esp32.svg)

```text
PC (direct motherboard port) ──USB-A──┬───────── deck USB cable ───────── USB-C ── Deck
                                      │  Red   5V  : DO NOT CONNECT TO ESP32
                                      │  Green D+  ──[ 100 Ω ]── GPIO18 (PIN_DPLUS)
                                      │  White D-  ──[ 100 Ω ]── GPIO19 (PIN_DMINUS)
                                      │  Black GND ───────────── GND
ESP32-C6 ──USB── PC (another port)
```

**Critical safety & reliability rules:**
- **Always verify wire continuity with a multimeter** — cheap cables often swap wire colors! Looking into the male USB-A plug (contacts facing up): Pin 1 = `5V`, Pin 2 = `D-`, Pin 3 = `D+`, Pin 4 = `GND`.
- **Never connect the 5 V wire (red) to the ESP32.**
- **Plug the deck into a direct motherboard USB port** — remember that some motherboard ports sit behind an integrated internal USB hub; **try other USB ports** if `BD19 UBOOT1.00` does not enumerate.

1. **Flash the ESP32 sketch** (`hardware/usbkey/jieli_usbkey/jieli_usbkey.ino`, see [`hardware/usbkey/README.md`](hardware/usbkey/README.md)):
   - In Arduino IDE, select **ESP32C6 Dev Module**, enable **USB CDC On Boot: Enabled**, and upload.
2. **Launch `deck-tool.bat` / `./deck-tool.sh`** and choose **`[A]`** (guided wizard) or **`[1]`** (*Enter USB update mode*).
3. Select your ESP32 serial port (`COMx`, `/dev/ttyACM0`, `/dev/cu.usbmodem*`). When prompted, **unplug ONLY the USB-C plug from the deck**, press `Enter`, wait for the 3-second countdown, and **plug the USB-C back into the deck right on `PLUG IN NOW!`**.
4. **Success**: **`BD19 UBOOT1.00`** (`VID_4C4A&PID_3442`) appears! *(If `D+`/`D-` were wired reversed, answer `y` to the swap option in `deck-tool`.)*

> [!WARNING]
> - On Windows, a drive letter is assigned to `BD19 UBOOT1.00`: **NEVER open it in Explorer and NEVER format it!**
> - Other JieLi audio peripherals (e.g. Edifier G2000 speakers: `BR17 DEVICE V1.00`) also expose JieLi SCSI interfaces. Our tool strictly verifies `BD19` + `UBOOT1.00` and ignores any other drive.

---

### Step 2 — Full Read-Only Flash Backup & Chip Key Extraction

With the deck in **`BD19 UBOOT1.00`** mode, select **`[2]`** in `deck-tool` (or continue automatically in `[A]`).

It uploads `bd19loader.bin` to **volatile RAM only**, enforces a strict read-only SCSI opcode whitelist (blocking all erase/write opcodes in software), reads the entire SPI NOR flash **twice**, verifies both reads match byte-for-byte, and saves two files in `hardware/deck-firmware-backup/` (git-ignored):
- `bd19_keyXXXX_full_512KB_<timestamp>.bin` — **keep this safe!** Your exact factory firmware backup.
- `bd19_keyXXXX_full_512KB_<timestamp>.txt` — SHA-256 hash, **16-bit chip key (`0xXXXX`)**, and JEDEC flash ID.

---

### Step 3 — Generating Your Chip Key File (`.key`)

JieLi's flasher encrypts firmware blocks with a 16-bit key burned into each chip's efuse. Select **`[3]`** in `deck-tool`: it automatically detects the `0xXXXX` key from your Step 2 backup and writes `hardware/testfw/chipkey.key` using pure-Python AES-128 + JieLi CRC32 (works on Windows, Linux, and macOS with zero external libraries).

---

### Step 4 — Building the Custom Firmware

Select **`[4]`** in `deck-tool` (or run `.\hardware\firmware\build.ps1` on Windows).
This copies [`hardware/firmware/deck_app.c`](hardware/firmware/deck_app.c) into the patched JieLi SDK, compiles `sdk.elf`, packs `cpu/bd19/tools/app.bin`, and enforces `FLASH_WRITE_PROTECT = NO` in `isd_config.ini` so the flash is never write-locked.

It first asks **whether the key LEDs should turn off while the PC is off or asleep** (default: yes). Many motherboards keep USB powered when the PC is off; with this option the deck notices the PC has stopped talking on USB and turns its LEDs off, then lights them again as soon as the PC wakes up. On Windows you can skip the question with `build.ps1 -LedsWithPc On` or `-LedsWithPc Off`.

---

### Step 5 — Flashing the Custom Firmware

1. Ensure the deck is in **`BD19 UBOOT1.00`** mode, then select **`[5]`** in `deck-tool`:
   - **On Windows**: launches `isd_download.exe` with your `.key` file (with elevated Administrator privileges).
   - **On Linux**: runs `isd_download.exe` offline under Wine to pack the chip-encrypted `jl_isd.bin` image, then flashes changed 4 KB sectors directly via `/dev/sgX` (`SG_IO`) and reads back the flash to verify SHA-256.
2. **Unplug and plug the deck's USB-C cable back in.**
3. Remove the ESP32 wiring — **you will never need the ESP32 again!** Open `Deck` → **Device** to confirm `Custom firmware v1.x` is detected, then open **Lighting**.

---

### Subsequent Updates (No ESP32 Needed)

Once running the custom firmware:
1. Click **Device → Restart in update mode** in the Deck app, **or** choose **`[1]`** in `deck-tool` (which sends the `03 FA F0 55 AA` HID reboot packet directly).
   *(Remember: if `BD19 UBOOT1.00` does not enumerate on your current port due to an internal motherboard hub, plug the deck into another direct USB port.)*
2. Run steps **`[4]`** (build) and **`[5]`** (flash) in `deck-tool`, then replug the deck.

---

### Restoring the Original Factory Firmware

You can return to the exact factory firmware at any time:
1. Put the deck into **`BD19 UBOOT1.00`** mode (`[1]`).
2. Select **`[6]`** (*Restore original factory firmware*) in `deck-tool` and pick your backup from `hardware/deck-firmware-backup/`.
   `deck-tool` verifies the `.bin` SHA-256 against its companion `.txt`, checks that the connected chip's key and JEDEC flash ID match before writing a single byte, rewrites only differing 4 KB sectors, and reads back the entire flash to verify the final SHA-256.

---

## Hardware Pinout, Bluetooth/Battery Pads & Limitations

Full reverse-engineered schematic notes and key matrix table are in [`hardware/testfw/PINOUT.md`](hardware/testfw/PINOUT.md) ([FR](hardware/testfw/BROCHAGE.md)):

- **MCU**: JieLi **AC6321A** (`BD19` / `AC632N`, QFN32), native USB full-speed HID (`USBDP`/`USBDM`), zero custom drivers needed.
- **12 Keys + 2 Knob Clicks**: 4×4 diode matrix — columns `PA2, PA1, PA0, PB2` driven low sequentially, rows `PA4, PA3, PB9, PB8` pulled up.
- **Left Rotary Encoder**: quadrature on `PA7` + `PB1`.
- **Right Rotary Encoder**: quadrature on `USB1DM` + `USB1DP` switched to GPIO mode (`usb1_iomode(1)`).
- **12 Per-Key RGB LEDs**: single-wire WS2812-compatible chain on **`PA5`** driven by hardware `ledc` with gamma 2.2 correction (LED 0 = bottom-left key 10 in portrait).
- **Tiny status LED (`RGB50`)**: located next to the USB-C connector; stays off under the custom firmware (diagnostic experiments documented in [`hardware/testfw/PINOUT.md`](hardware/testfw/PINOUT.md)).

### Bluetooth, Battery & ON/OFF Switch Hardware Note (Unused Modding Potential)

This firmware and desktop app were developed on a macropad **sold as wired-only (without Bluetooth or a battery)**. However, inspecting the **`AX-@KEY12-V02`** PCB reveals that the board is designed as a dual-purpose wired/wireless PCB:
- **Native BLE silicon**: the **JieLi AC6321A (`BD19`)** microcontroller natively integrates a 2.4 GHz **Bluetooth Low Energy (BLE)** radio (and JieLi's `fw-AC63_BT_SDK` includes a complete BLE HID keyboard/consumer stack plus internal battery charger management).
- **Integrated PCB antenna**: the serpentine **2.4 GHz PCB antenna is already printed on the board** — no external antenna is missing.
- **Battery & switch footprints present**: unpopulated **solder pads/footprints for a LiPo battery connector and a physical ON/OFF slide switch** are already routed on the PCB.
- **Current code status**: **neither our custom firmware (`deck_app.c`) nor the desktop app currently enables Bluetooth or battery management** (everything runs strictly over wired USB). Hardware modders who solder a LiPo battery onto the battery pads and add an ON/OFF switch in the dedicated slot have all the hardware needed on-board to extend `deck_app.c` with BLE HID support.

---

## Building the Desktop App from Source

Requires a **Rust stable** toolchain (`1.80+`):

- **Windows** (`x86_64-pc-windows-msvc` + Windows SDK):
  ```powershell
  cargo build --release -p deck-app       # → target\release\Deck.exe
  ```
- **Linux** (`Ubuntu / Debian` dependencies shown):
  ```bash
  sudo apt-get install -y pkg-config libudev-dev libgtk-3-dev libasound2-dev
  cargo build --release -p deck-app       # → target/release/Deck
  ```
- **macOS** (Xcode Command Line Tools):
  ```bash
  cargo build --release -p deck-app       # → target/release/Deck
  ```
- **Run unit tests**:
  ```bash
  cargo test --workspace
  ```

GitHub Actions ([`.github/workflows/build.yml`](.github/workflows/build.yml)) compiles and tests **Windows**, **Linux**, and **macOS** builds on every push, and attaches the binaries (macOS: `Deck.app` in a `.dmg`, built by [`tools/macos_bundle.sh`](tools/macos_bundle.sh)) to GitHub Releases on `vX.Y.Z` tags.

---

## Repository Layout

- `deck-tool.bat` / `deck-tool.sh` / `hardware/deck_tool.py` — Unified bilingual interactive assistant for UBOOT, backup, `.key` generation, build, flash, and factory restore across Windows, Linux, and macOS.
- `crates/deck-core` — Cross-platform USB HID discovery (`hidapi`), vendor protocol (`03 FE …`), low-overhead raw key listener (`Win32 RawInput` / Linux `evdev` / macOS `IOHIDManager`), 18-control decoder, custom firmware protocol (`03 FA …`).
- `crates/deck-app` — Lightweight tray daemon (`daemon.rs`), IPC (`Named Pipe` on Windows / `UnixStream` on Linux & macOS), system audio controller (`Core Audio` / `pactl` / macOS CoreAudio with per-app process taps in `mac_audio.rs`), `rodio` soundboard (`sound.rs`), click-through OSD (`overlay.rs`), and on-demand `egui` settings UI (`ui/`).
- `crates/deck-debug` — Standalone diagnostic GUI (raw HID/input monitor, interactive learning, packet tester).
- `hardware/99-deck-1189-8840.rules` — Linux `udev` rule granting non-root `hidraw` & `evdev` access for `1189:8840`.
- `hardware/usbkey` — ESP32 Arduino sketch & helper script for first-time `UBOOT` entry ([EN](hardware/usbkey/README.md) · [FR](hardware/usbkey/LISEZMOI.md)).
- `hardware/dump` — Read-only double-verified flash backup & sector-level factory restore ([EN](hardware/dump/README.md) · [FR](hardware/dump/LISEZMOI.md)).
- `hardware/firmware` — Custom JieLi AC6321A C firmware (`deck_app.c`), SDK patch & build script ([EN](hardware/firmware/README.md) · [FR](hardware/firmware/LISEZMOI.md)).
- `hardware/testfw` — Board pinout documentation ([EN](hardware/testfw/PINOUT.md) · [FR](hardware/testfw/BROCHAGE.md)), chip `.key` generator, SDK builder & flasher script.

---

## Credits & License

- **[kagaimiq/jielie](https://kagaimiq.github.io/jielie/)** & **[kagaimiq/jl-uboot-tool](https://github.com/kagaimiq/jl-uboot-tool)** (MIT) — JieLi architecture documentation, USB key protocol, `bd19loader`, and SCSI flash reading.
- **[Tom-Rfid/jieli-usbkey-unbrick](https://github.com/Tom-Rfid/jieli-usbkey-unbrick)** (MIT) — USB `D+`/`D-` key hardware concept.
- **[Jieli-Tech/fw-AC63_BT_SDK](https://github.com/Jieli-Tech/fw-AC63_BT_SDK)** (Apache-2.0) — JieLi AC63 / BD19 firmware SDK.
- **[kriomant/ch57x-keyboard-tool](https://github.com/kriomant/ch57x-keyboard-tool)** (MIT) — `1189:8840` HID key-mapping protocol reference.

Released under the [MIT License](LICENSE).
