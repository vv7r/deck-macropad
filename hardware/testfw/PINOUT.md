# Deck Board Pinout (JieLi AC6321A, BD19 / AC632N Family, QFN32)

**English** · [Français](BROCHAGE.md)

Reverse-engineered on PCB `AX-@KEY12-V02` using the pin-scanner test firmware (`pin_test_v2.c` + USB1 GPIO mode, JieLi AC63 SDK, UART output over `D+` captured by an ESP32-C6).

| Component | Pins | Details |
|---|---|---|
| 12 keys | 3 columns × 4 rows matrix | columns **PA2, PA1, PA0** driven low sequentially, rows **PA4, PA3, PB9, PB8** read with internal pull-ups (diodes: column → row) |
| Right knob click | column **PB2** × row **PB9** | 4th column of the same matrix |
| Left knob click | column **PB2** × row **PB8** | 4th column of the same matrix |
| Left rotary encoder | **PA7 + PB1** | quadrature encoder, common to GND, internal pull-ups |
| Right rotary encoder | **USB1DM + USB1DP** (`IO_PORT_DM1`, `IO_PORT_DP1`) | switch USB1 peripheral to GPIO (`usb1_iomode(1)`); `DM1` leading = counter-clockwise |
| Addressable RGB LEDs | data on **PA5** | SDK hardware `ledc`, WS2812 timings (`t_42ns`, 24/7, 7/24); LED 0 in the chain is key 10 (bottom-left in portrait) |
| USB to PC | USBDP / USBDM | primary USB full-speed interface |

Key matrix (physical key numbers in portrait orientation, knobs at the top):

| | PA2 | PA1 | PA0 | PB2 |
|---|---|---|---|---|
| **PA4** | 1 | 2 | 3 | |
| **PA3** | 4 | 5 | 6 | |
| **PB9** | 7 | 8 | 9 | right knob click |
| **PB8** | 10 | 11 | 12 | left knob click |

The factory firmware configuration also sets `RESET = PB01_08_0` (hardware reset if `PB1` is held low for 8 seconds).
Unused pins: `PA6, PA8, PA9, PB0, PB3–PB7, PP0`.

## Bluetooth, Battery & ON/OFF Switch Footprints on `AX-@KEY12-V02`

This firmware and app were developed on the **wired-only variant sold without Bluetooth or a battery**. However, the `AX-@KEY12-V02` PCB is shared with wireless variants and already includes:
- **Native BLE radio** inside the **JieLi AC6321A (`BD19`)** microcontroller (supported by `fw-AC63_BT_SDK`).
- **Integrated 2.4 GHz PCB trace antenna** etched directly on the board.
- **Unpopulated footprints/connectors for a LiPo battery and a physical ON/OFF slide switch** (plus internal battery charging symbols `charge_start_deal` present in the factory firmware).

**Current status**: our custom firmware (`deck_app.c`) and desktop app run strictly over USB and do **not** enable BLE or battery charging, but hardware modders can add a battery on the dedicated pads and an ON/OFF switch in the existing slot to build wireless BLE support on top of this codebase.

## Tiny Status LED (`RGB50`): Unresolved

Under the factory firmware, `RGB50` (near the USB-C receptacle) lit green and occasionally turned red before returning to green on its own. Under our custom firmware, it remains off. Summary of tests performed:

- Not part of the `PA5` WS2812 chain: driving indices 12..15 alone does not light it.
- Driving unused GPIOs (`PA6, PA8, PA9, PB0, PB3–PB7, PP0`) in static combinations (individual high/low, all high, all low, floating, Charlieplexed pairs) does not light it.
- Sending an addressable LED frame on **`PA6`** via the secondary controller `LEDC1` (`FO_LEDC1_DO`) lit it **red** twice on the very first frame after power-up, remaining latched across UBOOT until power-off, without responding to subsequent frames or colors.
- Later runs with the exact same `LEDC1` setup, `LEDC0` routed to `PA6`, or enabling the internal charger block (`TCFG_CHARGE_ENABLE`, matching `charge_start_deal` symbols found in the factory binary) left it off.

Next step for anyone investigating further: probe `RGB50` supply and data/anode traces directly on the PCB with a multimeter or oscilloscope.
