#!/usr/bin/env python3
"""
Deck — Interactive Cross-Platform Firmware & Backup Assistant (Windows / Linux / macOS)
Assistant interactif multi-plateforme de sauvegarde et de flash (Windows / Linux / macOS)
=========================================================================================
EN  All-in-one interactive tool (French & English) for the JieLi AC6321A (BD19) 1189:8840 macropad:
      [A] Guided first-time setup wizard (UBOOT -> Backup -> Keyfile -> Build -> Flash)
      [1] Enter USB update mode (UBOOT) via ESP32 USB key or software HID reboot
      [2] Read-only full flash backup (double-read + SHA-256 + chip key extraction)
      [3] Generate encrypted chip key file (.key) — pure Python AES-128, cross-platform
      [4] Build custom firmware (app.bin) from hardware/firmware/deck_app.c
      [5] Flash custom firmware (isd_download on Windows; Wine pack + native SG_IO flash on Linux)
      [6] Restore original factory firmware (verified by SHA-256, chip key & JEDEC flash ID)

FR  Outil interactif tout-en-un (français & anglais) pour le macropad 1189:8840 à puce JieLi AC6321A (BD19) :
      [A] Assistant guidé de premier flash (UBOOT -> Sauvegarde -> Clé -> Compilation -> Flash)
      [1] Entrer en mode mise à jour USB (UBOOT) via clé USB ESP32 ou commande HID logicielle
      [2] Sauvegarde intégrale en lecture seule (double lecture + SHA-256 + extraction clé puce)
      [3] Générer le fichier de clé chiffré (.key) — AES-128 pur Python, multi-plateforme
      [4] Compiler le firmware maison (app.bin) depuis hardware/firmware/deck_app.c
      [5] Flasher le firmware maison (isd_download sous Windows ; pack Wine + flash SG_IO natif sous Linux)
      [6] Restaurer le firmware d'origine (vérifié par SHA-256, clé puce & identifiant JEDEC flash)
"""

import ctypes
import glob
import hashlib
import locale
import os
import platform
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parent
BACKUP_DIR = HERE / "deck-firmware-backup"
UBOOT_TOOL_DIR = HERE / "dump" / "jl-uboot-tool"
SDK_DIR = HERE / "sdk" / "fw-AC63_BT_SDK"
TESTFW_DIR = HERE / "testfw"
FIRMWARE_DIR = HERE / "firmware"
USBKEY_DIR = HERE / "usbkey"

UBOOT_TOOL_COMMIT = "adb3f18"
SDK_COMMIT = "fdc018d"
LOADER_SHA256 = "faa1b519a3ff1b082f11ccafac8c73d31150161ac972ef9f1934002bcbb8df4f"
LOADER_ADDR = 0x2000
LOADER_BLOCK = 512
LOADER_ARG = 0x0001
SECTOR = 0x1000

IS_WIN = sys.platform == "win32"
IS_LINUX = sys.platform.startswith("linux")
IS_MAC = sys.platform == "darwin"

# =============================================================================================
# Bilingual helper (FR / EN) / Aide bilingue (FR / EN)
# =============================================================================================

def detect_default_lang() -> str:
    for var in ("LC_ALL", "LC_MESSAGES", "LANG"):
        val = os.environ.get(var, "").lower()
        if val.startswith("fr"):
            return "fr"
    try:
        loc = (locale.getlocale()[0] or "").lower()
        if loc.startswith("fr"):
            return "fr"
    except Exception:
        pass
    if IS_WIN:
        try:
            lang_id = ctypes.windll.kernel32.GetUserDefaultUILanguage()
            if (lang_id & 0x3FF) == 0x0C:
                return "fr"
        except Exception:
            pass
    return "en"


LANG = detect_default_lang()


def tr(fr: str, en: str) -> str:
    return fr if LANG == "fr" else en


def banner_box(title: str):
    line = "═" * (len(title) + 4)
    print(f"\n╔{line}╗")
    print(f"║  {title}  ║")
    print(f"╚{line}╝")


def warn_usb_ports():
    print(
        tr(
            "\n⚠ IMPORTANT — PORT USB DIRECT :\n"
            "  Branche le deck sur un port USB relié EN DIRECT à la carte mère (à l'arrière du PC).\n"
            "  Même sans hub externe, beaucoup de cartes mères et boîtiers passent certains ports par\n"
            "  un hub USB interne intégré : si la détection UBOOT, la sauvegarde ou le flash échoue,\n"
            "  essaie d'autres ports USB un par un !\n",
            "\n⚠ IMPORTANT — DIRECT USB PORT:\n"
            "  Plug the deck into a USB port wired DIRECTLY to the motherboard (rear I/O).\n"
            "  Even without an external hub, many motherboards and PC cases route some ports through\n"
            "  an integrated internal USB hub chip: if UBOOT detection, backup, or flashing fails,\n"
            "  try other USB ports one by one!\n",
        )
    )


# =============================================================================================
# Pure-Python AES-128-ECB & JieLi CRC32 (zero OS/C dependencies, works on Win/Linux/macOS)
# AES-128-ECB & CRC32 JieLi en pur Python (sans dépendance C/OS, compatible Win/Linux/macOS)
# =============================================================================================

_SBOX = (
    0x63,0x7C,0x77,0x7B,0xF2,0x6B,0x6F,0xC5,0x30,0x01,0x67,0x2B,0xFE,0xD7,0xAB,0x76,
    0xCA,0x82,0xC9,0x7D,0xFA,0x59,0x47,0xF0,0xAD,0xD4,0xA2,0xAF,0x9C,0xA4,0x72,0xC0,
    0xB7,0xFD,0x93,0x26,0x36,0x3F,0xF7,0xCC,0x34,0xA5,0xE5,0xF1,0x71,0xD8,0x31,0x15,
    0x04,0xC7,0x23,0xC3,0x18,0x96,0x05,0x9A,0x07,0x12,0x80,0xE2,0xEB,0x27,0xB2,0x75,
    0x09,0x83,0x2C,0x1A,0x1B,0x6E,0x5A,0xA0,0x52,0x3B,0xD6,0xB3,0x29,0xE3,0x2F,0x84,
    0x53,0xD1,0x00,0xED,0x20,0xFC,0xB1,0x5B,0x6A,0xCB,0xBE,0x39,0x4A,0x4C,0x58,0xCF,
    0xD0,0xEF,0xAA,0xFB,0x43,0x4D,0x33,0x85,0x45,0xF9,0x02,0x7F,0x50,0x3C,0x9F,0xA8,
    0x51,0xA3,0x40,0x8F,0x92,0x9D,0x38,0xF5,0xBC,0xB6,0xDA,0x21,0x10,0xFF,0xF3,0xD2,
    0xCD,0x0C,0x13,0xEC,0x5F,0x97,0x44,0x17,0xC4,0xA7,0x7E,0x3D,0x64,0x5D,0x19,0x73,
    0x60,0x81,0x4F,0xDC,0x22,0x2A,0x90,0x88,0x46,0xEE,0xB8,0x14,0xDE,0x5E,0x0B,0xDB,
    0xE0,0x32,0x3A,0x0A,0x49,0x06,0x24,0x5C,0xC2,0xD3,0xAC,0x62,0x91,0x95,0xE4,0x79,
    0xE7,0xC8,0x37,0x6D,0x8D,0xD5,0x4E,0xA9,0x6C,0x56,0xF4,0xEA,0x65,0x7A,0xAE,0x08,
    0xBA,0x78,0x25,0x2E,0x1C,0xA6,0xB4,0xC6,0xE8,0xDD,0x74,0x1F,0x4B,0xBD,0x8B,0x8A,
    0x70,0x3E,0xB5,0x66,0x48,0x03,0xF6,0x0E,0x61,0x35,0x57,0xB9,0x86,0xC1,0x1D,0x9E,
    0xE1,0xF8,0x98,0x11,0x69,0xD9,0x8E,0x94,0x9B,0x1E,0x87,0xE9,0xCE,0x55,0x28,0xDF,
    0x8C,0xA1,0x89,0x0D,0xBF,0xE6,0x42,0x68,0x41,0x99,0x2D,0x0F,0xB0,0x54,0xBB,0x16,
)
_INV_SBOX = [0] * 256
for _i, _v in enumerate(_SBOX):
    _INV_SBOX[_v] = _i


def _xtime(a: int) -> int:
    return ((a << 1) ^ 0x1B) & 0xFF if (a & 0x80) else (a << 1)


def _gmul(a: int, b: int) -> int:
    p = 0
    for _ in range(8):
        if b & 1:
            p ^= a
        a = _xtime(a)
        b >>= 1
    return p


def _aes128_expand_key(key: bytes) -> list[list[int]]:
    assert len(key) == 16
    w = [list(key[i : i + 4]) for i in range(0, 16, 4)]
    rcon = 1
    for i in range(4, 44):
        temp = w[i - 1][:]
        if i % 4 == 0:
            temp = [_SBOX[temp[1]] ^ rcon, _SBOX[temp[2]], _SBOX[temp[3]], _SBOX[temp[0]]]
            rcon = _xtime(rcon)
        w.append([w[i - 4][j] ^ temp[j] for j in range(4)])
    return [sum(w[r * 4 : (r + 1) * 4], []) for r in range(11)]


def aes128_ecb_block(key: bytes, block: bytes, decrypt: bool = False) -> bytes:
    rk = _aes128_expand_key(key)
    s = list(block)
    if not decrypt:
        s = [s[i] ^ rk[0][i] for i in range(16)]
        for rnd in range(1, 11):
            s = [_SBOX[b] for b in s]
            # ShiftRows (column-major state: s[col*4 + row])
            s = [
                s[0], s[5], s[10], s[15],
                s[4], s[9], s[14], s[3],
                s[8], s[13], s[2], s[7],
                s[12], s[1], s[6], s[11],
            ]
            if rnd < 10:
                ns = [0] * 16
                for c in range(4):
                    col = s[c * 4 : c * 4 + 4]
                    t = col[0] ^ col[1] ^ col[2] ^ col[3]
                    for r in range(4):
                        ns[c * 4 + r] = col[r] ^ t ^ _xtime(col[r] ^ col[(r + 1) % 4])
                s = ns
            s = [s[i] ^ rk[rnd][i] for i in range(16)]
    else:
        s = [s[i] ^ rk[10][i] for i in range(16)]
        for rnd in range(9, -1, -1):
            # InvShiftRows
            s = [
                s[0], s[13], s[10], s[7],
                s[4], s[1], s[14], s[11],
                s[8], s[5], s[2], s[15],
                s[12], s[9], s[6], s[3],
            ]
            s = [_INV_SBOX[b] for b in s]
            s = [s[i] ^ rk[rnd][i] for i in range(16)]
            if rnd > 0:
                ns = [0] * 16
                for c in range(4):
                    col = s[c * 4 : c * 4 + 4]
                    ns[c * 4 + 0] = _gmul(col[0], 14) ^ _gmul(col[1], 11) ^ _gmul(col[2], 13) ^ _gmul(col[3], 9)
                    ns[c * 4 + 1] = _gmul(col[0], 9) ^ _gmul(col[1], 14) ^ _gmul(col[2], 11) ^ _gmul(col[3], 13)
                    ns[c * 4 + 2] = _gmul(col[0], 13) ^ _gmul(col[1], 9) ^ _gmul(col[2], 14) ^ _gmul(col[3], 11)
                    ns[c * 4 + 3] = _gmul(col[0], 11) ^ _gmul(col[1], 13) ^ _gmul(col[2], 9) ^ _gmul(col[3], 14)
                s = ns
    return bytes(s)


def jl_crc32(data: bytes, init: int = 0x26536734) -> int:
    # JieLi CRC32: crcmod.mkCrcFun(0x104C11DB7, initCrc=0x26536734, rev=True, xorOut=0)
    crc = init & 0xFFFFFFFF
    for b in data:
        crc ^= b
        for _ in range(8):
            crc = ((crc >> 1) ^ 0xEDB88320) if (crc & 1) else (crc >> 1)
    return crc & 0xFFFFFFFF


def verify_keyfile_selftest():
    ex = "d455e95927367bd753c27c6773c8bdb5c8c0d08b4580238cc8c0d08b4580238c35966a6b"
    ct, key, crc = bytes.fromhex(ex[0:32]), bytes.fromhex(ex[32:64]), ex[64:72]
    calc_crc = "%08x" % jl_crc32(ex[0:64].encode())
    plain = aes128_ecb_block(key, ct, decrypt=True)
    assert calc_crc == crc and plain[:8] == b"BACAA000", "AES/CRC self-test failed"


verify_keyfile_selftest()


# =============================================================================================
# Privilege & device discovery helpers / Privilèges et détection de périphériques
# =============================================================================================

def is_admin() -> bool:
    if IS_WIN:
        try:
            return bool(ctypes.windll.shell32.IsUserAnAdmin())
        except Exception:
            return False
    return os.geteuid() == 0


def relaunch_elevated(extra_args: list[str] | None = None) -> bool:
    args = [str(Path(__file__).resolve())] + (extra_args or [])
    if IS_WIN:
        params = " ".join(f'"{a}"' for a in args)
        rc = ctypes.windll.shell32.ShellExecuteW(None, "runas", sys.executable, params, str(REPO_ROOT), 1)
        return rc > 32
    if IS_LINUX:
        print(tr("→ Élévation sudo requise pour l'accès SCSI brut (/dev/sg*)…", "→ Requesting sudo for raw SCSI access (/dev/sg*)…"))
        res = subprocess.run(["sudo", sys.executable] + args)
        return res.returncode == 0
    return False


def ensure_jl_uboot_tool() -> bool:
    if (UBOOT_TOOL_DIR / "jltech" / "uboot.py").is_file():
        return True
    print(tr("\nOutil kagaimiq/jl-uboot-tool absent. Clonage automatique…", "\nkagaimiq/jl-uboot-tool not found. Cloning automatically…"))
    UBOOT_TOOL_DIR.parent.mkdir(parents=True, exist_ok=True)
    if subprocess.run(["git", "clone", "https://github.com/kagaimiq/jl-uboot-tool.git", str(UBOOT_TOOL_DIR)]).returncode != 0:
        print(tr("✗ Échec du git clone.", "✗ git clone failed."))
        return False
    subprocess.run(["git", "-C", str(UBOOT_TOOL_DIR), "checkout", UBOOT_TOOL_COMMIT], check=False)
    return (UBOOT_TOOL_DIR / "jltech" / "uboot.py").is_file()


def find_uboot_device() -> str | None:
    """
    Return OS device path for BD19 UBOOT1.00: '\\\\.\\F:' on Windows, '/dev/sgX' on Linux.
    Renvoie le chemin système du disque BD19 UBOOT1.00 : '\\\\.\\F:' sous Windows, '/dev/sgX' sous Linux.
    """
    if IS_WIN:
        ps = (
            "$w = @(Get-PnpDevice -PresentOnly -Class WPD -ErrorAction SilentlyContinue | "
            "Where-Object { $_.InstanceId -match 'VEN_BD19&PROD_UBOOT1\\.00' }); "
            "if ($w.Count -ge 1 -and $w[0].FriendlyName -match '^([A-Z]):') { Write-Output ($Matches[1] + ':') }"
        )
        r = subprocess.run(["powershell", "-NoProfile", "-Command", ps], capture_output=True, text=True)
        drv = r.stdout.strip()
        if drv:
            return f"\\\\.\\{drv}"
        # Fallback: check via scsiio if admin and jl-uboot-tool is present / Repli : test via scsiio en mode admin
        if is_admin() and (UBOOT_TOOL_DIR / "scsiio").is_dir():
            sys.path.insert(0, str(UBOOT_TOOL_DIR))
            from scsiio import SCSIDev
            for i in range(64):
                p = f"\\\\.\\HardDiskVolume{i}"
                if not os.path.exists(p):
                    continue
                try:
                    with SCSIDev(p) as dev:
                        inq = bytearray(36)
                        dev.execute(b"\x12\x00\x00\x00\x24\x00", None, inq)
                        if inq[8:16].decode("ascii", "ignore").strip() == "BD19" and inq[16:32].decode("ascii", "ignore").strip() == "UBOOT1.00":
                            return p
                except Exception:
                    pass
        return None

    if IS_LINUX:
        # Check sysfs first (works even without root!) / Lecture via sysfs d'abord (fonctionne même sans root !)
        for sg_sys in sorted(glob.glob("/sys/class/scsi_generic/sg*")):
            sg_name = os.path.basename(sg_sys)
            ven_p = os.path.join(sg_sys, "device", "vendor")
            mod_p = os.path.join(sg_sys, "device", "model")
            ven = Path(ven_p).read_text(errors="ignore").strip() if os.path.isfile(ven_p) else ""
            mod = Path(mod_p).read_text(errors="ignore").strip() if os.path.isfile(mod_p) else ""
            if ven == "BD19" and mod.startswith("UBOOT1.00"):
                return f"/dev/{sg_name}"
        return None

    if IS_MAC:
        r = subprocess.run(["ioreg", "-p", "IOUSB", "-l", "-w", "0"], capture_output=True, text=True)
        if "UBOOT" in r.stdout or ("19530" in r.stdout and "13378" in r.stdout):  # 0x4C4A=19530, 0x3442=13378
            return "macos-usb-4c4a:3442"
        return None

    return None


def latest_backup_info() -> tuple[Path | None, int | None, str | None]:
    if not BACKUP_DIR.is_dir():
        return None, None, None
    bins = sorted(BACKUP_DIR.glob("bd19*_full_*.bin"), key=lambda p: p.stat().st_mtime, reverse=True)
    for b in bins:
        txt = b.with_suffix(".txt")
        key_val, sha_val = None, None
        if txt.is_file():
            content = txt.read_text(encoding="utf-8", errors="replace")
            m_key = re.search(r"(?:clé de la puce|chip key)\s*:\s*(0x[0-9a-fA-F]+)", content, re.I)
            m_sha = re.search(r"SHA-256\s*:\s*([0-9a-fA-F]{64})", content)
            if m_key:
                key_val = int(m_key.group(1), 16)
            if m_sha:
                sha_val = m_sha.group(1)
        return b, key_val, sha_val
    return None, None, None


def find_key_files() -> list[Path]:
    return sorted(TESTFW_DIR.glob("*.key")) if TESTFW_DIR.is_dir() else []


# =============================================================================================
# Step 1: Enter USB Update Mode (UBOOT) / Étape 1 : Entrer en mode mise à jour USB (UBOOT)
# =============================================================================================

def list_serial_ports() -> list[tuple[str, str]]:
    try:
        import serial.tools.list_ports
        return [(p.device, p.description or "") for p in serial.tools.list_ports.comports()]
    except ImportError:
        ports = []
        if IS_LINUX:
            for pat in ("/dev/ttyACM*", "/dev/ttyUSB*"):
                ports.extend((p, "USB Serial") for p in sorted(glob.glob(pat)))
        elif IS_MAC:
            for pat in ("/dev/cu.usbmodem*", "/dev/cu.usbserial*", "/dev/cu.wchusbserial*"):
                ports.extend((p, "USB Serial") for p in sorted(glob.glob(pat)))
        return ports


def step_enter_uboot() -> bool:
    banner_box(tr("Étape 1 — Entrer en mode mise à jour USB (UBOOT)", "Step 1 — Enter USB Update Mode (UBOOT)"))
    warn_usb_ports()

    existing = find_uboot_device()
    if existing:
        print(tr(f"✔ Le deck est DÉJÀ en mode UBOOT ({existing}) !", f"✔ Deck is ALREADY in UBOOT mode ({existing})!"))
        return True

    print(tr("Comment veux-tu passer en mode UBOOT ?", "How do you want to enter UBOOT mode?"))
    print(tr("  [1] Via montage ESP32 (1er flash depuis le firmware d'origine)", "  [1] Via ESP32 USB-key wiring (first flash from factory firmware)"))
    print(tr("  [2] Via commande logicielle USB HID (deck déjà sous firmware maison)", "  [2] Via software USB HID command (deck already running custom firmware)"))
    print(tr("  [q] Retour", "  [q] Back"))
    choice = input("\n> ").strip().lower()
    if choice == "q" or not choice:
        return False

    if choice == "2":
        print(tr("Envoi de la commande de redémarrage UBOOT via cargo/fwctl…", "Sending UBOOT reboot command via cargo/fwctl…"))
        subprocess.run(["cargo", "run", "--quiet", "-p", "deck-core", "--example", "fwctl", "--", "uboot"], cwd=str(REPO_ROOT))
        for _ in range(12):
            time.sleep(0.5)
            dev = find_uboot_device()
            if dev:
                print(tr(f"✔ Mode UBOOT détecté : {dev}", f"✔ UBOOT mode detected: {dev}"))
                return True
        print(tr(
            "✗ Disque UBOOT non apparu. Branche le deck en direct sur un autre port USB de la carte mère et réessaie.",
            "✗ UBOOT drive did not appear. Plug the deck directly into another motherboard USB port and retry.",
        ))
        return False

    # ESP32 serial flow (cross-platform via pyserial) / Pilotage série de l'ESP32 (multi-plateforme via pyserial)
    try:
        import serial
    except ImportError:
        print(tr(
            "Module Python `pyserial` requis pour piloter l'ESP32.\nInstalle-le avec :  pip install pyserial",
            "Python module `pyserial` is required to drive the ESP32.\nInstall it with:  pip install pyserial",
        ))
        return False

    ports = list_serial_ports()
    if ports:
        print(tr("\nPorts série détectés :", "\nDetected serial ports:"))
        for i, (dev, desc) in enumerate(ports, 1):
            print(f"  [{i}] {dev}  ({desc})")
    port_in = input(tr(
        "Numéro ou nom du port série de l'ESP32 (ex. 1, COM3, /dev/ttyACM0) : ",
        "Number or name of the ESP32 serial port (e.g. 1, COM3, /dev/ttyACM0): ",
    )).strip()
    if not port_in:
        return False
    if port_in.isdigit() and 1 <= int(port_in) <= len(ports):
        esp_port = ports[int(port_in) - 1][0]
    else:
        esp_port = port_in

    swap_ans = input(tr("Inverser D+ et D- par logiciel ? [o/N] : ", "Swap D+ and D- in software? [y/N]: ")).strip().lower()
    swap = 1 if swap_ans in ("o", "y", "oui", "yes") else 0

    def open_esp():
        for reset in (False, True):
            try:
                s = serial.Serial(esp_port, 115200, timeout=0.25, write_timeout=0.3)
            except Exception:
                return None
            if reset:
                s.rts = True
                time.sleep(0.1)
                s.rts = False
                time.sleep(1.5)
                s.reset_input_buffer()
            for _ in range(8):
                try:
                    s.write(b"PING\n")
                    deadline = time.time() + 0.4
                    while time.time() < deadline:
                        if b"PONG" in s.readline():
                            return s
                except Exception:
                    pass
            s.close()
        return None

    print(tr(f"0. Vérification de l'ESP32 sur {esp_port}…", f"0. Checking ESP32 on {esp_port}…"))
    ser = open_esp()
    if not ser:
        print(tr(
            "✗ Pas de réponse PONG : téléverse d'abord `hardware/usbkey/jieli_usbkey/jieli_usbkey.ino` sur l'ESP32.",
            "✗ No PONG reply: upload `hardware/usbkey/jieli_usbkey/jieli_usbkey.ino` to the ESP32 first.",
        ))
        return False
    ser.close()
    print(tr("✔ ESP32 prêt.", "✔ ESP32 ready."))
    print(tr(
        "\n1. Débranche UNIQUEMENT la prise USB-C côté deck (l'ESP32 et la prise USB-A côté PC restent branchés).",
        "\n1. Unplug ONLY the USB-C plug on the deck (keep the ESP32 and the PC USB-A end plugged in).",
    ))
    input(tr("   Appuie sur Entrée quand c'est fait… ", "   Press Enter when ready… "))

    ser = open_esp()
    if not ser:
        print(tr("✗ L'ESP32 ne répond plus.", "✗ ESP32 stopped responding."))
        return False

    try:
        ser.reset_input_buffer()
        ser.write(f"GO 6 10 {swap}\n".encode())
        envoi_at = None
        announced = False
        last_left = None
        deadline = time.time() + 22.0
        while time.time() < deadline:
            line = ser.readline().decode("utf-8", "ignore").strip()
            if line:
                print(f"   [ESP32] {line}")
                if "ENVOI" in line and envoi_at is None:
                    envoi_at = time.time()
            if envoi_at and not announced:
                left = int(3.0 - (time.time() - envoi_at) + 0.99)
                if left <= 0:
                    print(tr(
                        "\n   >>> BRANCHE LE USB-C DU DECK MAINTENANT ! <<<\n",
                        "\n   >>> PLUG THE DECK USB-C IN RIGHT NOW! <<<\n",
                    ))
                    announced = True
                elif left != last_left:
                    print(tr(f"   … attends {left} s", f"   … wait {left} s"))
                    last_left = left
            dev = find_uboot_device()
            if dev:
                print(tr(
                    f"\n✔ RÉUSSI : puce détectée en mode mise à jour ({dev}) !\n"
                    "  ⚠ Ne l'ouvre jamais dans l'Explorateur et refuse tout formatage !",
                    f"\n✔ SUCCESS: chip detected in USB update mode ({dev})!\n"
                    "  ⚠ Never open it in file manager and never format it!",
                ))
                return True
    finally:
        ser.close()

    print(tr(
        "\n✗ Mode UBOOT non détecté. Rien n'a été écrit dans le deck.\n"
        "  → Essaie un AUTRE port USB relié en direct à la carte mère (sans hub interne), ou l'option D+/D- inversés.",
        "\n✗ UBOOT mode not detected. Nothing was modified on the deck.\n"
        "  → Try ANOTHER USB port wired directly to the motherboard (avoiding internal hubs), or try swapping D+/D-.",
    ))
    return False


# =============================================================================================
# Safe SCSI Guard + Dump / Flash / Restore over jl-uboot-tool (Windows & Linux)
# Garde-fou SCSI + Sauvegarde / Flash / Restauration via jl-uboot-tool (Windows & Linux)
# =============================================================================================

READ_ONLY_OPS = {
    0xFC03, 0xFD05, 0xFD07, 0xFC09, 0xFC0A, 0xFC0B, 0xFC0E, 0xFC13, 0xFC14, 0xFC15, 0xFC16,
}
WRITE_ALLOWED_OPS = {
    0xFC14, 0xFC09, 0xFC0A, 0xFD05, 0xFB01, 0xFB04,
}


class ScsiGuard:
    """
    Strict opcode & address-range whitelist wrapper around SCSIDev.
    Filtre strict par liste blanche d'opcodes et de plages d'adresses autour de SCSIDev.
    """

    def __init__(self, dev, loader_len: int, allow_sector_writes: bool = False, max_addr: int = 0):
        self.dev = dev
        self.phase = "uboot"
        self.lo = LOADER_ADDR
        self.hi = LOADER_ADDR + loader_len
        self.allow_writes = allow_sector_writes
        self.writes_armed = False
        self.max_addr = max_addr

    def execute(self, cdb, data_out, data_in, *a, **kw):
        if cdb[0] == 0x12:
            ok = True
        else:
            op = int.from_bytes(cdb[:2], "big")
            addr = int.from_bytes(cdb[2:6], "big")
            n = int.from_bytes(cdb[6:8], "big")
            if self.phase == "uboot":
                ok = (op == 0xFB06 and self.lo <= addr and addr + n <= self.hi) or (op == 0xFB08 and addr == LOADER_ADDR)
            elif not self.allow_writes:
                ok = op in READ_ONLY_OPS
            elif op in (0xFB01, 0xFB04):
                ok = self.writes_armed and addr < self.max_addr and (
                    (op == 0xFB01 and addr % SECTOR == 0) or (op == 0xFB04 and addr + n <= self.max_addr)
                )
            else:
                ok = op in WRITE_ALLOWED_OPS
            if not ok:
                raise RuntimeError(f"Blocked unsafe SCSI command (phase={self.phase}): {cdb[:8].hex()}")
        return self.dev.execute(cdb, data_out, data_in, *a, **kw)


def scsi_inquiry(dev) -> tuple[str, str]:
    data = bytearray(36)
    dev.execute(b"\x12\x00\x00\x00\x24\x00", None, data)
    return data[8:16].decode("ascii", "ignore").strip(), data[16:32].decode("ascii", "ignore").strip()


def size_from_jedec(jedec: int) -> int | None:
    for shift in (16, 0):
        cap = (jedec >> shift) & 0xFF
        if 0x10 <= cap <= 0x19:
            return 1 << cap
    return None


def step_backup_flash() -> bool:
    banner_box(tr("Étape 2 — Sauvegarde lecture seule du firmware d'origine", "Step 2 — Read-Only Factory Firmware Backup"))
    if IS_MAC:
        print(tr(
            "Note macOS : le pilote noyau Apple `IOSCSIArchitectureModelFamily` verrouille les commandes SCSI\n"
            "fournisseur sur le disque `BD19 UBOOT1.00`. Pour l'étape de dump/flash USB brut sur Mac, lance ce\n"
            "même script `python3 hardware/deck_tool.py` depuis une petite VM Linux (UTM / VMware Fusion gratuit)\n"
            "avec redirection USB du périphérique `4C4A:3442` !",
            "macOS note: Apple's `IOSCSIArchitectureModelFamily` kernel driver blocks vendor SCSI pass-through on\n"
            "`BD19 UBOOT1.00` drives. To run raw USB dump/flash from a Mac, run this exact `python3 hardware/deck_tool.py`\n"
            "script inside a lightweight Linux VM (free UTM / VMware Fusion) with USB passthrough of `4C4A:3442`!",
        ))
        return False

    if not ensure_jl_uboot_tool():
        return False

    dev_path = find_uboot_device()
    if not dev_path:
        print(tr(
            "✗ Aucun deck en mode `BD19 UBOOT1.00` détecté. Lance d'abord l'étape [1].",
            "✗ No deck in `BD19 UBOOT1.00` mode detected. Run step [1] first.",
        ))
        return False

    if not is_admin():
        ans = input(tr(
            "Droits Administrateur / root requis pour lire le disque SCSI brut. Relancer avec élévation ? [O/n] : ",
            "Administrator / root privileges are required for raw SCSI read. Relaunch elevated? [Y/n]: ",
        )).strip().lower()
        if ans not in ("n", "non", "no"):
            relaunch_elevated(["--step", "dump"])
        return False

    sys.path.insert(0, str(UBOOT_TOOL_DIR))
    from scsiio import SCSIDev
    from scsiio.common import SCSIException
    from jltech.uboot import JL_UBOOT, JL_LoaderV2

    loader_path = UBOOT_TOOL_DIR / "data" / "loaderblobs" / "usb" / "bd19loader.bin"
    blob = loader_path.read_bytes()
    if hashlib.sha256(blob).hexdigest() != LOADER_SHA256:
        print(tr("✗ SHA-256 de bd19loader.bin invalide.", "✗ bd19loader.bin SHA-256 mismatch."))
        return False

    raw = SCSIDev(dev_path)
    guard = ScsiGuard(raw, len(blob), allow_sector_writes=False)
    try:
        vendor, product = scsi_inquiry(guard)
        print(f"  {dev_path} -> {vendor} {product}")
        if vendor != "BD19" or product != "UBOOT1.00":
            print(tr("✗ Périphérique refusé (pas BD19 UBOOT1.00).", "✗ Device rejected (not BD19 UBOOT1.00)."))
            return False

        ub = JL_UBOOT(guard)
        for off in range(0, len(blob), LOADER_BLOCK):
            ub.mem_write(LOADER_ADDR + off, blob[off : off + LOADER_BLOCK])
        ub.mem_jump(LOADER_ADDR, LOADER_ARG)
        guard.phase = "loader"
        time.sleep(0.3)

        ldr = JL_LoaderV2(guard)
        buf_sz = ldr.usb_buffer_size()
        chip_key = ldr.chip_key()
        online = ldr.online_device()
        fid = online["id"]
        flash_size = size_from_jedec(fid) or 0x80000
        chunk = buf_sz if isinstance(buf_sz, int) and 256 <= buf_sz <= 0x10000 else 512

        print(tr(
            f"  Clé de la puce : 0x{chip_key:04X}  |  ID Flash : 0x{fid:06X}  |  Taille : {flash_size // 1024} Ko",
            f"  Chip key: 0x{chip_key:04X}  |  Flash ID: 0x{fid:06X}  |  Size: {flash_size // 1024} KB",
        ))

        def read_pass(label: str) -> bytes:
            out = bytearray()
            t0 = time.time()
            addr = 0
            while addr < flash_size:
                n = min(chunk, flash_size - addr)
                for att in range(3):
                    try:
                        out += ldr.flash_read(addr, n)
                        break
                    except SCSIException:
                        if att == 2:
                            raise
                        time.sleep(0.2)
                addr += n
                if addr % 0x10000 == 0 or addr == flash_size:
                    print(f"\r  {label}: {addr // 1024} / {flash_size // 1024} KB", end="", flush=True)
            print(f" ({time.time() - t0:.1f}s)")
            return bytes(out)

        pass1 = read_pass(tr("Lecture 1/2", "Read 1/2"))
        pass2 = read_pass(tr("Lecture 2/2", "Read 2/2"))
        if pass1 != pass2:
            print(tr(
                "✗ Les deux lectures diffèrent ! Essaie un autre port USB relié en direct à la carte mère.",
                "✗ The two reads differ! Try another USB port wired directly to the motherboard.",
            ))
            return False

        BACKUP_DIR.mkdir(parents=True, exist_ok=True)
        stamp = time.strftime("%Y%m%d-%H%M%S")
        fname = f"bd19_key{chip_key:04X}_full_{flash_size // 1024}KB_{stamp}.bin"
        bin_path = BACKUP_DIR / fname
        bin_path.write_bytes(pass1)
        sha = hashlib.sha256(pass1).hexdigest()
        meta = [
            "Sauvegarde de la flash du deck (puce JieLi BD19 / AC632N), lecture seule",
            f"Date : {stamp}",
            f"Fichier : {fname}",
            f"Taille : {flash_size} octets",
            f"SHA-256 : {sha}",
            "Deux lectures complètes identiques : oui",
            f"taille tampon USB : 0x{buf_sz:X}",
            f"clé de la puce : 0x{chip_key:04X}",
            f"périphérique : type 0x{online['type']:02X}, id 0x{fid:06X}",
        ]
        bin_path.with_suffix(".txt").write_text("\n".join(meta) + "\n", encoding="utf-8")
        print(tr(
            f"\n✔ SAUVEGARDE VALIDÉE : {bin_path}\n  SHA-256 : {sha}\n  Clé puce : 0x{chip_key:04X}",
            f"\n✔ BACKUP VERIFIED: {bin_path}\n  SHA-256: {sha}\n  Chip key: 0x{chip_key:04X}",
        ))
        return True
    finally:
        raw.close()


# =============================================================================================
# Step 3: Generate Chip Key File (.key) / Étape 3 : Générer le fichier de clé (.key)
# =============================================================================================

def generate_keyfile(chip_key: int, out_path: Path):
    plain = ("%04XA000\0" % chip_key).encode()
    plain += b"\xff" * (16 - len(plain))
    aes_key = os.urandom(8) * 2
    hexs = (aes128_ecb_block(aes_key, plain, decrypt=False) + aes_key).hex()
    text = hexs + ("%08x" % jl_crc32(hexs.encode()))
    # Verify round-trip before writing / Vérifie le déchiffrement et le CRC avant d'écrire
    ct_b, k_b, crc_s = bytes.fromhex(text[:32]), bytes.fromhex(text[32:64]), text[64:72]
    assert ("%08x" % jl_crc32(text[:64].encode())) == crc_s
    assert aes128_ecb_block(k_b, ct_b, decrypt=True) == plain
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(text, encoding="ascii")


def step_generate_keyfile() -> bool:
    banner_box(tr("Étape 3 — Générer le fichier de clé (.key)", "Step 3 — Generate Chip Key File (.key)"))
    _, auto_key, _ = latest_backup_info()
    default_hint = f" [0x{auto_key:04X}]" if auto_key is not None else ""
    raw = input(tr(
        f"Clé hexadécimale de la puce lue à l'étape 2 (ex. 0x8947){default_hint} : ",
        f"Hex chip key reported in Step 2 (e.g. 0x8947){default_hint}: ",
    )).strip()
    if not raw and auto_key is not None:
        chip_key = auto_key
    elif raw:
        try:
            chip_key = int(raw, 0)
        except ValueError:
            print(tr("✗ Valeur hexadécimale invalide.", "✗ Invalid hex number."))
            return False
    else:
        return False

    out_path = TESTFW_DIR / f"chipkey_{chip_key:04X}.key"
    generate_keyfile(chip_key, out_path)
    print(tr(
        f"✔ Fichier clé généré et vérifié : {out_path}",
        f"✔ Key file generated and verified: {out_path}",
    ))
    return True


# =============================================================================================
# Step 4: Build Custom Firmware (app.bin) / Étape 4 : Compiler le firmware maison (app.bin)
# =============================================================================================

def ensure_sdk() -> bool:
    if (SDK_DIR / "apps" / "hid" / "board" / "bd19").is_dir():
        return True
    ans = input(tr(
        "SDK JieLi `fw-AC63_BT_SDK` absent de `hardware/sdk/`. Le cloner et appliquer le patch maintenant ? [O/n] : ",
        "JieLi SDK `fw-AC63_BT_SDK` missing in `hardware/sdk/`. Clone and apply patch now? [Y/n]: ",
    )).strip().lower()
    if ans in ("n", "non", "no"):
        return False
    SDK_DIR.parent.mkdir(parents=True, exist_ok=True)
    if subprocess.run(["git", "clone", "https://github.com/Jieli-Tech/fw-AC63_BT_SDK.git", str(SDK_DIR)]).returncode != 0:
        return False
    subprocess.run(["git", "-C", str(SDK_DIR), "checkout", SDK_COMMIT], check=True)
    patch = FIRMWARE_DIR / "sdk_changes.patch"
    if patch.is_file():
        subprocess.run(["git", "-C", str(SDK_DIR), "apply", str(patch)], check=True)
    return True


def step_build_firmware() -> bool:
    banner_box(tr("Étape 4 — Compiler le firmware maison (app.bin)", "Step 4 — Build Custom Firmware (app.bin)"))
    if not ensure_sdk():
        return False

    pi32_dir = Path(os.environ.get("JL_TOOLCHAIN", r"C:\JL\pi32\bin" if IS_WIN else "/opt/jieli/pi32/bin"))
    objcopy = pi32_dir / ("llvm-objcopy.exe" if IS_WIN else "llvm-objcopy")
    if not objcopy.is_file():
        print(tr(
            f"✗ Toolchain JieLi PI32 introuvable dans {pi32_dir}.\n"
            "  Installe la toolchain officielle JieLi (C:\\JL sous Windows ou /opt/jieli sous Linux, ou définis JL_TOOLCHAIN).",
            f"✗ JieLi PI32 toolchain not found at {pi32_dir}.\n"
            "  Install JieLi's PI32 toolchain (C:\\JL on Windows or /opt/jieli on Linux, or set JL_TOOLCHAIN).",
        ))
        return False

    # Build option: key LEDs off while the PC is off or asleep (USB stays powered on many motherboards).
    # Option de compilation : LED des touches éteintes PC éteint ou en veille (l'USB reste alimenté sur beaucoup de cartes mères).
    ans = input(tr(
        "Éteindre les LED des touches quand le PC est éteint ou en veille ? [O/n] : ",
        "Turn the key LEDs off while the PC is off or asleep? [Y/n]: ",
    )).strip().lower()
    leds_off_with_pc = 0 if ans in ("n", "non", "no") else 1
    print(f"DECK_LEDS_OFF_WITH_PC = {leds_off_with_pc}")
    src = (FIRMWARE_DIR / "deck_app.c").read_text(encoding="utf-8")
    (SDK_DIR / "apps" / "hid" / "examples" / "idle" / "app_idle.c").write_text(
        f"#define DECK_LEDS_OFF_WITH_PC {leds_off_with_pc}\n" + src, encoding="utf-8", newline="\n")
    env = os.environ.copy()
    sep = ";" if IS_WIN else ":"
    env["PATH"] = f"{SDK_DIR / 'tools' / 'utils'}{sep}{pi32_dir}{sep}{env.get('PATH', '')}"
    make_bin = "make.exe" if IS_WIN else "make"
    board_dir = SDK_DIR / "apps" / "hid" / "board" / "bd19"
    print(tr("Compilation de sdk.elf…", "Compiling sdk.elf…"))
    res = subprocess.run([make_bin, "-j8", "RUN_POST_SCRIPT=echo NO_POST_FLASH"], cwd=str(board_dir), env=env)
    if res.returncode != 0:
        print(tr("✗ Échec de compilation make.", "✗ make build failed."))
        return False

    tools = SDK_DIR / "cpu" / "bd19" / "tools"
    sections = [
        (".text", "text.bin"),
        (".data", "data.bin"),
        (".data_code", "data_code.bin"),
        (".overlay_aec", "aec.bin"),
        (".overlay_aac", "aac.bin"),
        (".overlay_aptx", "aptx.bin"),
        (".common", "common.bin"),
    ]
    for sec, out_f in sections:
        subprocess.run([str(objcopy), "-O", "binary", "-j", sec, "sdk.elf", out_f], cwd=str(tools), check=True)
    banks = []
    for i in range(21):
        bf = f"bank{i}.bin"
        subprocess.run([str(objcopy), "-O", "binary", "-j", f".overlay_bank{i}", "sdk.elf", bf], cwd=str(tools), check=True)
        banks.extend([bf, "0x0"])

    lz4 = tools / ("lz4_packet.exe" if IS_WIN else "lz4_packet")
    lz4_cmd = [str(lz4)] if (IS_WIN or IS_LINUX) else ["wine", str(tools / "lz4_packet.exe")]
    subprocess.run(lz4_cmd + ["-dict", "text.bin", "-input", "common.bin", "0"] + banks + ["-o", "bank.bin"], cwd=str(tools), check=True)

    app_bytes = bytearray()
    for part in ("text.bin", "data.bin", "data_code.bin", "aec.bin", "aac.bin", "bank.bin", "aptx.bin"):
        app_bytes += (tools / part).read_bytes()
    app_bin = tools / "app.bin"
    app_bin.write_bytes(bytes(app_bytes))

    for tmp in list(tools.glob("bank*.bin")) + [tools / p for _, p in sections]:
        tmp.unlink(missing_ok=True)

    ini = tools / "isd_config.ini"
    ini_txt = ini.read_text(encoding="latin-1").replace("FLASH_WRITE_PROTECT = YES;", "FLASH_WRITE_PROTECT = NO;")
    ini.write_text(ini_txt, encoding="latin-1")

    sha = hashlib.sha256(app_bytes).hexdigest()
    print(tr(
        f"✔ app.bin compilé ({len(app_bytes)} octets, SHA-256 {sha[:16]}…)",
        f"✔ app.bin built ({len(app_bytes)} bytes, SHA-256 {sha[:16]}…)",
    ))
    return True


# =============================================================================================
# Step 5 & 6: Flash Custom Firmware & Restore Factory Firmware
# Étapes 5 & 6 : Flash du firmware maison et restauration du firmware d'origine
# =============================================================================================

def write_sectors_verified(dev_path: str, img: bytes, expected_key: int | None, expected_fid: int | None, full_chip: bool) -> bool:
    """
    Write `img` starting at offset 0x0000 in 4 KB sectors via JL_LoaderV2, then verify read-back.
    Écrit `img` à partir de 0x0000 par secteurs de 4 Ko via JL_LoaderV2, puis vérifie la relecture complète.
    """
    sys.path.insert(0, str(UBOOT_TOOL_DIR))
    from scsiio import SCSIDev
    from scsiio.common import SCSIException
    from jltech.uboot import JL_UBOOT, JL_LoaderV2

    loader_path = UBOOT_TOOL_DIR / "data" / "loaderblobs" / "usb" / "bd19loader.bin"
    blob = loader_path.read_bytes()
    if hashlib.sha256(blob).hexdigest() != LOADER_SHA256:
        print(tr("✗ bd19loader.bin invalide.", "✗ Invalid bd19loader.bin."))
        return False

    assert len(img) % SECTOR == 0, "Image size must be a multiple of 4 KB"
    write_len = len(img)

    def retry(fn, *a):
        for att in range(3):
            try:
                return fn(*a)
            except SCSIException:
                if att == 2:
                    raise
                time.sleep(0.3)

    raw = SCSIDev(dev_path)
    guard = ScsiGuard(raw, len(blob), allow_sector_writes=True, max_addr=write_len)
    try:
        vendor, product = scsi_inquiry(guard)
        if vendor != "BD19" or product != "UBOOT1.00":
            print(tr(f"✗ Périphérique {dev_path} refusé ({vendor} {product}).", f"✗ Device {dev_path} rejected ({vendor} {product})."))
            return False

        ub = JL_UBOOT(guard)
        for off in range(0, len(blob), LOADER_BLOCK):
            ub.mem_write(LOADER_ADDR + off, blob[off : off + LOADER_BLOCK])
        ub.mem_jump(LOADER_ADDR, LOADER_ARG)
        guard.phase = "loader"
        time.sleep(0.3)

        ldr = JL_LoaderV2(guard)
        buf = ldr.usb_buffer_size()
        key = ldr.chip_key()
        fid = ldr.online_device()["id"]
        flash_total = size_from_jedec(fid) or 0x80000
        print(f"  Loader OK — key=0x{key:04X}, flash=0x{fid:06X} ({flash_total // 1024} KB)")

        if expected_key is not None and key != expected_key:
            print(tr(
                f"✗ Clé puce différente (attendue 0x{expected_key:04X}, lue 0x{key:04X}) : arrêt immédiat !",
                f"✗ Chip key mismatch (expected 0x{expected_key:04X}, got 0x{key:04X}): aborting!",
            ))
            return False
        if expected_fid is not None and fid != expected_fid:
            print(tr(
                f"✗ ID flash différent (attendu 0x{expected_fid:06X}, lu 0x{fid:06X}) : arrêt immédiat !",
                f"✗ Flash ID mismatch (expected 0x{expected_fid:06X}, got 0x{fid:06X}): aborting!",
            ))
            return False
        if full_chip and write_len != flash_total:
            print(tr("✗ Taille de sauvegarde différente de la flash.", "✗ Backup size does not match flash size."))
            return False

        chunk = min(buf if isinstance(buf, int) and 256 <= buf <= 0x10000 else 512, SECTOR)
        read_step = 0x8000 if (isinstance(buf, int) and buf >= 0x8000) else chunk

        cur = bytearray()
        for a in range(0, write_len, read_step):
            cur += retry(ldr.flash_read, a, min(read_step, write_len - a))
        todo = [s for s in range(0, write_len, SECTOR) if cur[s : s + SECTOR] != img[s : s + SECTOR]]
        print(tr(
            f"  {len(todo)} secteurs de 4 Ko à mettre à jour sur {write_len // SECTOR}…",
            f"  {len(todo)} of {write_len // SECTOR} sectors (4 KB) to update…",
        ))

        guard.writes_armed = True
        t0 = time.time()
        for idx, s in enumerate(todo, 1):
            retry(ldr.flash_erase_sector, s)
            for a in range(s, s + SECTOR, chunk):
                block = img[a : a + chunk]
                if block != b"\xff" * len(block):
                    retry(ldr.flash_write, a, block)
            print(f"\r  [{idx}/{len(todo)}] 0x{s:05X}", end="", flush=True)
        guard.writes_armed = False
        print(f" ({time.time() - t0:.1f}s)")

        back = bytearray()
        for a in range(0, write_len, read_step):
            back += retry(ldr.flash_read, a, min(read_step, write_len - a))
        if bytes(back) != img:
            print(tr("✗ Échec de vérification après écriture ! Ne débranche pas, relance.", "✗ Read-back verification failed! Retry before unplugging."))
            return False
        print(tr(
            "✔ ÉCRITURE ET VÉRIFICATION SHA-256 RÉUSSIES ! Débranche puis rebranche le deck.",
            "✔ WRITE & SHA-256 READ-BACK VERIFIED! Unplug and plug the deck back in.",
        ))
        return True
    finally:
        raw.close()


def step_flash_firmware() -> bool:
    banner_box(tr("Étape 5 — Flasher le firmware maison", "Step 5 — Flash Custom Firmware"))
    warn_usb_ports()
    if IS_MAC:
        print(tr(
            "Sur macOS, exécute cette étape dans une VM Linux (UTM / VMware) avec redirection USB `4C4A:3442`.",
            "On macOS, run this step inside a Linux VM (UTM / VMware) with USB passthrough of `4C4A:3442`.",
        ))
        return False

    tools = SDK_DIR / "cpu" / "bd19" / "tools"
    app_bin = tools / "app.bin"
    if not app_bin.is_file():
        print(tr("✗ `app.bin` introuvable : lance d'abord l'étape [4] (Compiler).", "✗ `app.bin` not found: run step [4] (Build) first."))
        return False

    keys = find_key_files()
    if not keys:
        print(tr("✗ Aucun fichier `.key` trouvé dans `hardware/testfw/` : lance l'étape [3].", "✗ No `.key` file found in `hardware/testfw/`: run step [3]."))
        return False
    key_file = keys[0]
    if len(keys) > 1:
        for i, kf in enumerate(keys, 1):
            print(f"  [{i}] {kf.name}")
        pick = input(tr("Choisis le fichier .key [1] : ", "Pick .key file [1]: ")).strip()
        if pick.isdigit() and 1 <= int(pick) <= len(keys):
            key_file = keys[int(pick) - 1]

    ini = tools / "isd_config.ini"
    if "FLASH_WRITE_PROTECT = NO" not in ini.read_text(encoding="latin-1", errors="ignore"):
        print(tr("✗ Sécurité : FLASH_WRITE_PROTECT doit être NO dans isd_config.ini !", "✗ Safety check: FLASH_WRITE_PROTECT must be NO in isd_config.ini!"))
        return False

    dev_path = find_uboot_device()
    if not dev_path:
        print(tr("✗ Deck non détecté en mode `BD19 UBOOT1.00` (lance l'étape [1]).", "✗ Deck not detected in `BD19 UBOOT1.00` mode (run step [1])."))
        return False

    if not is_admin():
        ans = input(tr("Élévation Administrateur / sudo requise pour flasher. Continuer ? [O/n] : ", "Administrator / sudo required to flash. Continue? [Y/n]: ")).strip().lower()
        if ans not in ("n", "non", "no"):
            relaunch_elevated(["--step", "flash"])
        return False

    fmt_ans = input(tr("Effacer aussi les réglages lumineux en mémoire VM ? [o/N] : ", "Also reset saved LED settings in VM? [y/N]: ")).strip().lower()
    fmt_vm = fmt_ans in ("o", "y", "oui", "yes")

    dt = tools / "download" / "data_trans"
    for f in ("tone.cfg", "cfg_tool.bin", "app.bin", "bd19loader.bin", "p11_code.bin", "script.ver", "flash_params.bin"):
        shutil.copyfile(tools / f, dt / f)

    isd_args = [
        str(tools / "isd_download.exe"),
        "..\\..\\isd_config.ini" if IS_WIN else "../../isd_config.ini",
        "-tonorflash", "-dev", "bd19", "-boot", "0x2000", "-div8", "-wait", "300",
        "-uboot", "..\\..\\uboot.boot" if IS_WIN else "../../uboot.boot",
        "-app", "..\\..\\app.bin" if IS_WIN else "../../app.bin",
        "..\\..\\cfg_tool.bin" if IS_WIN else "../../cfg_tool.bin",
        "-res", "..\\..\\p11_code.bin" if IS_WIN else "../../p11_code.bin",
        "-uboot_compress", "-flash-params", "flash_params.bin",
        "-key", str(key_file),
    ]
    if fmt_vm:
        isd_args += ["-format", "vm"]

    if IS_WIN:
        res = subprocess.run(isd_args, cwd=str(dt))
        if res.returncode == 0:
            print(tr("\n✔ FLASH RÉUSSI ! Débranche puis rebranche le deck.", "\n✔ FLASH COMPLETE! Unplug and plug the deck back in."))
            return True
        print(tr(f"\n✗ isd_download code {res.returncode}. Essaie un autre port USB direct.", f"\n✗ isd_download exit {res.returncode}. Try another direct USB port."))
        return False

    # Linux: pack `jl_isd.bin` offline using Wine, then flash natively over /dev/sgX!
    # Linux : assemble `jl_isd.bin` hors-ligne via Wine, puis flashe nativement sur /dev/sgX !
    if shutil.which("wine") is None:
        print(tr("✗ Installe `wine` sous Linux pour assembler l'image chiffrée `jl_isd.bin`.", "✗ Install `wine` on Linux to pack the encrypted `jl_isd.bin` image."))
        return False
    if not ensure_jl_uboot_tool():
        return False
    jl_isd = dt / "jl_isd.bin"
    jl_isd.unlink(missing_ok=True)
    print(tr("Assemblage de jl_isd.bin via Wine…", "Packing jl_isd.bin via Wine…"))
    subprocess.run(["wine"] + isd_args, cwd=str(dt))
    if not jl_isd.is_file():
        print(tr("✗ `jl_isd.bin` n'a pas été produit.", "✗ `jl_isd.bin` was not produced."))
        return False
    img = jl_isd.read_bytes()
    if len(img) < 0x8000 or img[4:8] != b"0.01":
        print(tr("✗ En-tête `jl_isd.bin` inattendu.", "✗ Unexpected `jl_isd.bin` header."))
        return False
    if len(img) % SECTOR != 0:
        img += b"\xff" * (SECTOR - (len(img) % SECTOR))
    _, b_key, _ = latest_backup_info()
    return write_sectors_verified(dev_path, img, b_key, None, full_chip=False)


def step_restore_factory() -> bool:
    banner_box(tr("Restauration du firmware d'origine", "Restore Original Factory Firmware"))
    if IS_MAC:
        print(tr(
            "Sur macOS, exécute cette restauration depuis une VM Linux avec redirection USB `4C4A:3442`.",
            "On macOS, run factory restore from a Linux VM with USB passthrough of `4C4A:3442`.",
        ))
        return False
    if not ensure_jl_uboot_tool():
        return False
    bins = sorted(BACKUP_DIR.glob("*.bin"), key=lambda p: p.stat().st_mtime, reverse=True) if BACKUP_DIR.is_dir() else []
    if not bins:
        print(tr(f"✗ Aucune sauvegarde `.bin` dans {BACKUP_DIR}.", f"✗ No `.bin` backup found in {BACKUP_DIR}."))
        return False
    for i, b in enumerate(bins, 1):
        print(f"  [{i}] {b.name}  ({b.stat().st_size // 1024} KB)")
    pick = input(tr("Numéro de la sauvegarde à restaurer [1] : ", "Backup number to restore [1]: ")).strip()
    idx = (int(pick) - 1) if (pick.isdigit() and 1 <= int(pick) <= len(bins)) else 0
    chosen = bins[idx]
    txt = chosen.with_suffix(".txt")
    sha_exp, key_exp, fid_exp = None, None, None
    if txt.is_file():
        c = txt.read_text(encoding="utf-8", errors="replace")
        m_s = re.search(r"SHA-256\s*:\s*([0-9a-fA-F]{64})", c)
        m_k = re.search(r"clé de la puce\s*:\s*(0x[0-9a-fA-F]+)", c)
        m_f = re.search(r"id\s+(0x[0-9a-fA-F]+)", c)
        sha_exp = m_s.group(1) if m_s else None
        key_exp = int(m_k.group(1), 16) if m_k else None
        fid_exp = int(m_f.group(1), 16) if m_f else None

    img = chosen.read_bytes()
    actual_sha = hashlib.sha256(img).hexdigest()
    if sha_exp and actual_sha.lower() != sha_exp.lower():
        print(tr("✗ SHA-256 du fichier .bin corrompu ! Arrêt.", "✗ Backup .bin SHA-256 mismatch! Aborting."))
        return False

    dev_path = find_uboot_device()
    if not dev_path:
        print(tr("✗ Deck non détecté en mode `BD19 UBOOT1.00` (lance l'étape [1]).", "✗ Deck not in `BD19 UBOOT1.00` mode (run step [1])."))
        return False

    if not is_admin():
        ans = input(tr("Élévation Administrateur / sudo requise. Continuer ? [O/n] : ", "Administrator / sudo required. Continue? [Y/n]: ")).strip().lower()
        if ans not in ("n", "non", "no"):
            relaunch_elevated(["--step", "restore"])
        return False

    return write_sectors_verified(dev_path, img, key_exp, fid_exp, full_chip=True)


def step_guided_wizard():
    banner_box(tr("Assistant complet de premier flash (Étapes 1 → 5)", "Guided First-Time Flash Wizard (Steps 1 → 5)"))
    print(tr(
        "⚠ Vérifie avant de commencer que ton macropad 1189:8840 contient bien la carte\n"
        "  « AX-@KEY12-V02 » avec une puce JieLi (logo « JL »), et NON une puce WCH CH57x !",
        "⚠ Before starting, confirm your 1189:8840 macropad has the « AX-@KEY12-V02 » PCB\n"
        "  with a JieLi chip (« JL » logo), and NOT a WCH CH57x chip!",
    ))
    warn_usb_ports()
    ok = input(tr("Continuer ? [O/n] : ", "Proceed? [Y/n]: ")).strip().lower()
    if ok in ("n", "non", "no"):
        return
    for step_fn in (step_enter_uboot, step_backup_flash, step_generate_keyfile, step_build_firmware, step_flash_firmware):
        if not step_fn():
            print(tr("\nAssistant interrompu (tu peux reprendre à l'étape souhaitée depuis le menu).", "\nWizard paused (you can resume from any step in the main menu)."))
            return


# =============================================================================================
# Main interactive loop / Boucle interactive principale
# =============================================================================================

def print_status():
    os_name = f"{platform.system()} ({platform.machine()})"
    uboot = find_uboot_device()
    b_path, b_key, _ = latest_backup_info()
    keys = find_key_files()
    app_bin = SDK_DIR / "cpu" / "bd19" / "tools" / "app.bin"

    print("\n" + "─" * 68)
    print(f"  Deck Hardware Assistant  ·  OS: {os_name}  ·  " + ("Français" if LANG == "fr" else "English"))
    print("─" * 68)
    print("  • UBOOT       :", (f"✔ {uboot}" if uboot else tr("non actif (mode normal ou débranché)", "inactive (normal mode or unplugged)")))
    print("  • " + tr("Sauvegarde  :", "Backup      :"), (f"✔ {b_path.name} (key 0x{b_key:04X})" if (b_path and b_key is not None) else (f"✔ {b_path.name}" if b_path else tr("aucune", "none yet"))))
    print("  • " + tr("Fichier .key:", "Key file    :"), (f"✔ {keys[0].name}" if keys else tr("aucun", "none yet")))
    print("  • Firmware    :", (f"✔ app.bin ({app_bin.stat().st_size} B)" if app_bin.is_file() else tr("non compilé", "not built yet")))
    print("─" * 68)


def main():
    global LANG
    if "--step" in sys.argv:
        idx = sys.argv.index("--step")
        which = sys.argv[idx + 1] if idx + 1 < len(sys.argv) else ""
        if which == "dump":
            step_backup_flash()
        elif which == "flash":
            step_flash_firmware()
        elif which == "restore":
            step_restore_factory()
        input(tr("\nAppuie sur Entrée pour fermer…", "\nPress Enter to close…"))
        return

    while True:
        print_status()
        print(tr("  [A] Assistant complet guidé (1er flash de A à Z : 1 → 2 → 3 → 4 → 5)", "  [A] Guided first-time setup wizard (Steps 1 → 2 → 3 → 4 → 5)"))
        print(tr("  [1] Entrer en mode mise à jour USB (UBOOT : ESP32 ou commande HID)", "  [1] Enter USB update mode (UBOOT: ESP32 key or HID command)"))
        print(tr("  [2] Sauvegarder le firmware d'origine (lecture seule + clé puce)", "  [2] Back up original factory firmware (read-only + chip key)"))
        print(tr("  [3] Générer le fichier de clé puce (.key)", "  [3] Generate encrypted chip key file (.key)"))
        print(tr("  [4] Compiler le firmware maison (app.bin)", "  [4] Build custom firmware (app.bin)"))
        print(tr("  [5] Flasher le firmware maison", "  [5] Flash custom firmware"))
        print(tr("  [6] Restaurer le firmware d'origine (vérifié par SHA-256)", "  [6] Restore original factory firmware (SHA-256 verified)"))
        print(tr("  [L] Switch language to English", "  [L] Passer en Français"))
        print(tr("  [Q] Quitter", "  [Q] Quit"))

        ans = input("\n> ").strip().lower()
        if ans == "a":
            step_guided_wizard()
        elif ans == "1":
            step_enter_uboot()
        elif ans == "2":
            step_backup_flash()
        elif ans == "3":
            step_generate_keyfile()
        elif ans == "4":
            step_build_firmware()
        elif ans == "5":
            step_flash_firmware()
        elif ans == "6":
            step_restore_factory()
        elif ans == "l":
            LANG = "en" if LANG == "fr" else "fr"
        elif ans in ("q", "quit", "exit"):
            break


if __name__ == "__main__":
    main()
