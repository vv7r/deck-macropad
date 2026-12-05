# Entering JieLi USB Update Mode (`UBOOT`) — AC6321A / BD19

**English** · [Français](LISEZMOI.md)

Goal: put the deck's JieLi chip into its **USB bootloader mode** (`UBOOT`), needed for the very first flash backup and custom firmware install while the deck is still running its factory firmware.
**Nothing is written to the deck.** If timing misses, it simply boots normally.

> [!TIP]
> **Recommended all-in-one interactive assistant (Windows, Linux, macOS)**: run **`deck-tool.bat`** (Windows) or **`./deck-tool.sh`** (Linux / macOS) at the repository root and choose **`[A]`** (guided wizard) or **`[1]`** (*Enter USB update mode*).

Once our custom firmware is installed, you no longer need this wiring: the desktop app (**Device → Restart in update mode**) or `deck-tool` (`[1]`) can reboot the deck directly into update mode via USB HID.

## Required Hardware
- An **ESP32-C6** (or any ESP32 / **3.3 V** Arduino-compatible microcontroller: RP2040, SAMD21, STM32…).
  ⚠ **Never use a 5 V Arduino (Uno, Nano, Mega)**: putting 5 V onto USB `D+`/`D-` can damage the chip and PC port!
- A USB data cable for the deck with exposed `D+`, `D-`, and `GND` wires (or a USB breakout board).
- Two **~100 Ω** resistors (47 Ω to 220 Ω works fine), jumper wires, and a multimeter.

## Wiring & Direct USB Port Warning

![Wiring](../../docs/wiring-esp32.svg)

```text
PC (direct motherboard port) ──USB-A──┬───────── deck USB cable ─────────── USB-C ── deck
                                      │  Red   5V   : DO NOT CONNECT
                                      │  Green D+  ──[100 Ω]── GPIO18 (PIN_DPLUS)
                                      │  White D-  ──[100 Ω]── GPIO19 (PIN_DMINUS)
                                      │  Black GND ──────────── GND
ESP32 ──USB── PC (another USB port)
```

- **Always verify each wire with a multimeter**: wire colors are not always standard! Looking into the male USB-A plug with contacts facing up: `1 = 5V`, `2 = D-`, `3 = D+`, `4 = GND`.
- Using different pins? Edit `PIN_DPLUS` / `PIN_DMINUS` at the top of the sketch.
- **Direct USB port required (watch out for internal motherboard hubs!)**: plug the deck directly into a rear motherboard USB port, never through an external hub. Note that **some motherboards and front-panel ports sit behind an integrated internal USB hub chip** — if `BD19 UBOOT1.00` fails to enumerate, **try other USB ports one by one**!

## Flash the Microcontroller (Once)
Sketch: `jieli_usbkey/jieli_usbkey.ino` (pin definitions at the top of the file, bilingual EN/FR comments).

- **Arduino IDE**: add Espressif's ESP32 board manager URL
  (`https://raw.githubusercontent.com/espressif/arduino-esp32/gh-pages/package_esp32_index.json`), select your board
  (e.g. **ESP32C6 Dev Module**, set **USB CDC On Boot: Enabled**), and click Upload.
- **arduino-cli**:
  ```powershell
  arduino-cli config add board_manager.additional_urls https://raw.githubusercontent.com/espressif/arduino-esp32/gh-pages/package_esp32_index.json
  arduino-cli core install esp32:esp32
  arduino-cli compile --fqbn esp32:esp32:esp32c6:CDCOnBoot=cdc --output-dir jieli_usbkey\build jieli_usbkey
  arduino-cli upload -p COM3 --fqbn esp32:esp32:esp32c6:CDCOnBoot=cdc --input-dir jieli_usbkey\build
  ```

Quick check: in a serial monitor at `115200` baud, sending `PING` replies `PONG`.

## Procedure

### Option A — Interactive cross-platform script (Windows / Linux / macOS)
```bash
# Windows: .\deck-tool.bat
# Linux / macOS: ./deck-tool.sh
python3 hardware/deck_tool.py   # Choose [A] or [1]
```

### Option B — Standalone PowerShell script (Windows)
```powershell
.\hardware\usbkey\usbkey.ps1 -EspPort COM3
```

1. The script pings the ESP32, then asks you to unplug **only the USB-C end on the deck** (keep the ESP32 and USB-A end plugged in).
2. Press `Enter`: the script starts sending the key bitstream and counts down 3 seconds — **plug the USB-C back into the deck** right on the `PLUG IN NOW` / `BRANCHE MAINTENANT` signal.
3. The ESP32 transmits the handshake key in a loop while sampling `D+` after every bit. The instant the JieLi maskrom pulls `D+` high, the ESP32 releases both lines in a few microseconds so the chip can lock onto the PC's USB SOF packets.
4. **Success**: a **`BD19 UBOOT1.00`** device (`VID_4C4A&PID_3442`) appears! Unplugging the deck returns it to normal operation.

Manual fallback without any script: in a serial monitor at `115200` baud, send `GO 6 10 0` (`GO 6 10 1` to swap `D+`/`D-`) and plug in the deck within 6 seconds.

⚠ Windows assigns a drive letter to the UBOOT device: **never open it in Explorer and never format it**.
⚠ Other JieLi audio devices (e.g. Edifier G2000 speakers: `BR17 DEVICE V1.00`) also enumerate as SCSI drives — never confuse them with the deck (`BD19`).

## References
- Protocol details: [kagaimiq/jielie — USB key](https://kagaimiq.github.io/jielie/isp/usb/usb-key.html)
- Hardware inspiration: [Tom-Rfid/jieli-usbkey-unbrick](https://github.com/Tom-Rfid/jieli-usbkey-unbrick) (MIT)
- Next step (flash dump): [kagaimiq/jl-uboot-tool](https://github.com/kagaimiq/jl-uboot-tool)
