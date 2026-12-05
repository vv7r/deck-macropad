# Step 2: Read-Only Flash Backup & Factory Restore

**English** · [Français](LISEZMOI.md)

Target chip: **JieLi BD19 (AC6321A / AC632N)**, identified in USB update mode as `BD19 UBOOT1.00`.

> [!TIP]
> **Recommended all-in-one interactive assistant (Windows & Linux)**: run **`deck-tool.bat`** (Windows) or **`./deck-tool.sh`** (Linux) at the repository root and choose **`[2]`** (*Back up original factory firmware*) or **`[6]`** (*Restore original factory firmware*). On macOS, pass USB device `4C4A:3442` into a Linux VM and run `./deck-tool.sh`.

> [!IMPORTANT]
> **Direct USB Port**: plug the deck into a direct rear motherboard USB port. Even without an external hub, some motherboards route certain ports through an **integrated internal USB hub chip** — if backup or restore fails with a SCSI error/timeout, **try other USB ports one by one**!

## Prerequisites
- Python 3.10+ (`deck_tool.py` includes built-in pure-Python JieLi CRC32; standalone `deck_dump.py` / `deck_restore.py` use `pip install crcmod`).
- [`kagaimiq/jl-uboot-tool`](https://github.com/kagaimiq/jl-uboot-tool) cloned into `hardware/dump/jl-uboot-tool` at commit `adb3f18` (`deck-tool` offers to clone it automatically):
  ```bash
  git clone https://github.com/kagaimiq/jl-uboot-tool.git hardware/dump/jl-uboot-tool
  git -C hardware/dump/jl-uboot-tool checkout adb3f18
  ```

## Flash Backup (Strictly Read-Only)
1. Put the chip into UBOOT mode (see [`../usbkey/README.md`](../usbkey/README.md)) and **leave the deck plugged in**.
2. Run **`deck-tool.bat`** / **`./deck-tool.sh`** → **`[2]`** *(or `.\hardware\dump\dump.ps1` on Windows)*.
   Accept the Administrator / `sudo` prompt (required for raw SCSI commands to `\\.\X:` on Windows or `/dev/sgX` on Linux).
3. Output in `hardware/deck-firmware-backup/` (git-ignored):
   - a `.bin` file containing the full raw SPI NOR flash image;
   - a `.txt` metadata report containing the SHA-256 hash, **chip key** (`clé de la puce : 0xXXXX`), and flash JEDEC ID.
4. Unplug the deck to reboot normally (or keep it in UBOOT mode to proceed straight to flashing).

## Safety Guarantees
- Verifies SCSI `INQUIRY` matches **`BD19` / `UBOOT1.00`** (refuses other JieLi devices such as Edifier `BR17` speakers).
- Loads `bd19loader.bin` (verified by SHA-256 against `jl-uboot-tool`) into **volatile RAM only** — vanishes on power-off.
- Reads chip metadata and then reads **the entire flash twice**, saving a validated dump only if both reads match byte-for-byte.
- **Strict SCSI opcode whitelist**: any erase, flash write, efuse/key write, or out-of-bounds RAM write is rejected before hitting the wire.

## Restoring the Original Factory Firmware
With the deck in `BD19 UBOOT1.00` mode:
- **Interactive (Windows & Linux)**: launch `deck-tool.bat` / `./deck-tool.sh` and select **`[6]`**.
- **Standalone CLI**:
  ```powershell
  python hardware\dump\deck_restore.py `
    --tool hardware\dump\jl-uboot-tool `
    --drive F: `
    --image hardware\deck-firmware-backup\<your_backup.bin>
  ```
  *(On Linux, pass `--drive /dev/sgX` with `sudo`.)* Automatically reads the companion `.txt` metadata file next to `<your_backup.bin>`, aborts before any write if SHA-256, image size, chip key, or flash JEDEC ID do not match, rewrites only the 4 KB sectors that differ, and reads back the full flash to verify the final SHA-256.
