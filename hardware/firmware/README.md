# Custom Deck Firmware (JieLi AC6321A / BD19)

**English** · [Français](LISEZMOI.md)

Custom C firmware replacing the factory firmware while remaining 100% compatible with the Deck desktop app (Windows, Linux, macOS):
same USB VID/PID (`1189:8840`), same `MI_00` and `MI_01` HID descriptors, same key-mapping protocol (`03 FE …`, `03 FD FE FF`), and same physical key IDs.

> [!TIP]
> **Recommended all-in-one interactive assistant**: run **`deck-tool.bat`** (Windows) or **`./deck-tool.sh`** (Linux / macOS) at the repository root — steps **`[3]`** (`.key`), **`[4]`** (build), and **`[5]`** (flash) automate everything below!

Extended `03 FA …` commands on vendor interface `MI_00` (see `crates/deck-core/src/firmware.rs`):

| Command | Purpose |
|---|---|
| `FA 10` | background effect, speed, brightnesses, RGB colors, key-press effect (color, duration, fade/hold) |
| `FA 12` / `FA 13` | per-key RGB colors / angled gradient colors (computed by the desktop app) |
| `FA 01` / `FA 02` | live RAM frame override (e.g. volume bar on keys while turning a knob) / stop live override |
| `FA 11` | save current lighting config to internal flash (sent by the app 2 s after the last tweak) |
| `FA 20` | query firmware version (`DKFW`) and active state |
| `FA F0 55 AA` | reboot straight into USB update mode (`UBOOT`), without needing an ESP32 |

Hardware pinout & Bluetooth/battery PCB notes: [`../testfw/PINOUT.md`](../testfw/PINOUT.md). LED output uses gamma 2.2 correction.

## Driving the LEDs from another app
First turn on **Lighting → Let another app control the LEDs** in Deck, otherwise both apps write to the same LEDs. Then, from the other app:
- Stream `FA 01 <start> <count> <r g b>…` frames (LED 0 = key with protocol ID 1). They stay in RAM, and the lighting set in Deck comes back by itself when they stop. Bytes 61–62 of the report (report ID `03` = byte 0, little endian) say how many ms a frame lasts when no other one follows; `0` = 3 s. `FA 02` ends them at once.
- The deck draws its press effect over everything, live frames included, and that effect stays set in Deck (**None** to hide it). When the user changes it, Deck sends one `FA 10`, which ends the current live frame, then an empty frame (`FA 01 00 00`), which shows it again for 3 s: send your frame again every second or two, even when its colours do not change.
- Leave `FA 11` alone: it writes to the flash, over the lighting saved by Deck.

## Build
Prerequisites:
1. JieLi PI32 toolchain installed in `C:\JL` (on Linux, inside `~/.wine/drive_c/JL`; the official installer can also be extracted with `innoextract`).
2. `Jieli-Tech/fw-AC63_BT_SDK` cloned into `hardware/sdk/fw-AC63_BT_SDK` (commit `fdc018d`) with `sdk_changes.patch` applied (`deck-tool` offers to clone and patch automatically):
   ```bash
   git clone https://github.com/Jieli-Tech/fw-AC63_BT_SDK.git hardware/sdk/fw-AC63_BT_SDK
   git -C hardware/sdk/fw-AC63_BT_SDK checkout fdc018d
   git -C hardware/sdk/fw-AC63_BT_SDK apply ../../firmware/sdk_changes.patch
   ```
3. Build `app.bin` via **`deck-tool` → `[4]`** (or `.\hardware\firmware\build.ps1` on Windows).
   This step **never flashes**: it outputs `cpu/bd19/tools/app.bin` inside the SDK and enforces `FLASH_WRITE_PROTECT = NO` in `isd_config.ini`.
   It asks whether the key LEDs should **turn off while the PC is off or asleep** (build option `DECK_LEDS_OFF_WITH_PC`, default 1): the firmware watches the USB frame counter (SOF, one per ms from the PC), blanks the LEDs after 500 ms without frames and lights them again at the first frame. `build.ps1 -LedsWithPc On|Off` skips the question.

## Flash
> [!IMPORTANT]
> Plug the deck into a **direct motherboard USB port** — some motherboards route certain ports behind an **integrated internal USB hub chip**, so if `UBOOT` or flashing fails, **try other USB ports one by one**!

1. Put the deck into update mode: click **Restart in update mode** in the app (**Device** tab), or choose **`[1]`** in `deck-tool`. On factory firmware (first flash): use the ESP32 setup ([`../usbkey/README.md`](../usbkey/README.md)).
2. Generate your chip `.key` file once (`deck-tool` → **`[3]`**, or `python hardware/testfw/make_keyfile.py 0xXXXX hardware/testfw/chipkey.key`).
3. Flash via **`deck-tool` → `[5]`** (or `.\hardware\testfw\flash_testfw.ps1` on Windows):
   - On **Windows**, runs `isd_download.exe` directly over USB.
   - On **Linux**, runs `isd_download.exe` offline under Wine to pack the chip-encrypted `jl_isd.bin` image, then writes changed 4 KB sectors directly via `/dev/sgX` (`SG_IO`) and verifies SHA-256 read-back.
4. Unplug and plug the deck back in.

## Restore Factory Firmware
See [`../dump/README.md`](../dump/README.md) (`deck-tool` → **`[6]`** or `deck_restore.py` using your backup from `hardware/deck-firmware-backup/`).

## Known Limitations
- The tiny status LED (`RGB50`, next to the USB-C port) stays off under the custom firmware.
- Bluetooth / battery charging are not enabled in the current firmware code (see [`../testfw/PINOUT.md`](../testfw/PINOUT.md) for PCB antenna, battery connector, and ON/OFF switch pad details).
