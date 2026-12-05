# Read-only backup of the flash memory of the deck's JieLi BD19 (AC632N) chip.
#
# Prerequisites: chip in "BD19 UBOOT1.00" mode (see hardware/usbkey), elevated administrator console.
# Reuses the low-level building blocks of kagaimiq/jl-uboot-tool (MIT, commit adb3f18): Windows SCSI access,
# CRC, key encryption, and its bd19loader.bin RAM loader blob.
#
# Safety:
#  - WHITELIST of commands sent to the deck: INQUIRY, RAM write (strictly within the loader address range,
#    before jumping to it), jump to that loader, then read-only commands exclusively. Flash erase / flash write /
#    key burning / flash command overrides are rejected BEFORE sending.
#  - The drive must reply "BD19" / "UBOOT1.00" (never the Edifier "BR17" speakers).
#  - Flash is read twice; the output file is only validated if both reads match byte-for-byte.
#
# Usage: python deck_dump.py --tool <jl-uboot-tool folder> --drive F: --out <folder> [--size 0x80000]
#
# Sauvegarde (LECTURE SEULE) de la flash de la puce JieLi BD19 (AC632N) du deck.
#
# Prérequis : la puce est en mode « BD19 UBOOT1.00 » (voir hardware/usbkey), console administrateur.
# Réutilise les briques bas niveau de kagaimiq/jl-uboot-tool (MIT, commit adb3f18) : accès SCSI Windows,
# CRC, chiffrement des clés, et son programme de chargement bd19loader.bin.
#
# Sécurité :
#  - LISTE BLANCHE des commandes envoyées au deck : INQUIRY, écriture en MÉMOIRE VIVE (uniquement la plage
#    du programme de chargement, avant son lancement), saut vers ce programme, puis uniquement des
#    commandes de lecture. Effacement / écriture flash / gravure de clé / changement de commandes flash
#    sont refusés AVANT envoi.
#  - Le disque doit répondre « BD19 » / « UBOOT1.00 » (jamais les enceintes Edifier « BR17 »).
#  - La flash est lue deux fois ; le fichier n'est validé que si les deux lectures sont identiques.
#
# Usage : python deck_dump.py --tool <dossier jl-uboot-tool> --drive F: --out <dossier> [--size 0x80000]
import argparse, hashlib, sys, time
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument('--tool', required=True, help='dossier de jl-uboot-tool')
ap.add_argument('--drive', required=True, help='lettre du disque BD19 UBOOT1.00, ex. F:')
ap.add_argument('--out', required=True, help='dossier de sortie')
ap.add_argument('--size', type=lambda s: int(s, 0), help='taille de la flash si elle ne peut pas être déduite')
args = ap.parse_args()

sys.path.insert(0, str(Path(args.tool)))
from scsiio import SCSIDev                                  # noqa: E402
from scsiio.common import SCSIException                     # noqa: E402
from jltech.uboot import JL_UBOOT, JL_LoaderV2              # noqa: E402

LOADER = Path(args.tool) / 'data' / 'loaderblobs' / 'usb' / 'bd19loader.bin'
LOADER_SHA256 = 'faa1b519a3ff1b082f11ccafac8c73d31150161ac972ef9f1934002bcbb8df4f'
LOADER_ADDR = 0x2000      # data/usb-loaders.yaml: bd19 / data/usb-loaders.yaml : bd19
LOADER_BLOCK = 512
LOADER_ARG = 0x0001       # target 1 = SPI NOR, default divider, "3-wire" SPI (tool defaults) / cible 1 = SPI NOR, diviseur par défaut, SPI « 3 fils » (valeurs par défaut de l'outil)

READ_ONLY = {
    0xFC03: 'READ_STATUS', 0xFD05: 'READ_FLASH', 0xFD07: 'READ_MEMORY', 0xFC09: 'READ_KEY',
    0xFC0A: 'GET_ONLINE_DEVICE', 0xFC0B: 'READ_ID', 0xFC0E: 'FLASH_CRC16', 0xFC13: 'FLASH_CRC16_RAW',
    0xFC14: 'GET_USB_BUFF_SIZE', 0xFC15: 'GET_LOADER_VER', 0xFC16: 'GET_MASKROM_ID',
}


class Guard:
    """
    SCSI device wrapper: rejects any command outside the whitelist.
    Enveloppe du périphérique SCSI : refuse toute commande hors liste blanche.
    """

    def __init__(self, dev, loader_len):
        self.dev = dev
        self.phase = 'uboot'      # 'uboot' -> 'loader'
        self.lo, self.hi = LOADER_ADDR, LOADER_ADDR + loader_len

    def execute(self, cdb, data_out, data_in, *a, **kw):
        if cdb[0] == 0x12:
            ok = True                                       # INQUIRY (standard SCSI / SCSI standard)
        else:
            op = int.from_bytes(cdb[:2], 'big')
            addr = int.from_bytes(cdb[2:6], 'big')
            if self.phase == 'uboot' and op == 0xFB06:      # RAM write: loader only / écriture en mémoire vive : le loader seulement
                n = int.from_bytes(cdb[6:8], 'big')
                ok = self.lo <= addr and addr + n <= self.hi
            elif self.phase == 'uboot' and op == 0xFB08:    # jump to loader / lancement du loader
                ok = addr == LOADER_ADDR
            else:
                ok = self.phase == 'loader' and op in READ_ONLY
            if not ok:
                raise RuntimeError('COMMANDE REFUSÉE (phase %s) : %s' % (self.phase, cdb[:8].hex()))
        return self.dev.execute(cdb, data_out, data_in, *a, **kw)


def inquiry(dev):
    data = bytearray(36)
    dev.execute(b'\x12\x00\x00' + len(data).to_bytes(2, 'big') + b'\x00', None, data)
    return str(data[8:16], 'ascii').strip(), str(data[16:32], 'ascii').strip()


def read_all(ldr, size, chunk, label):
    out = bytearray()
    t0 = time.time()
    addr = 0
    while addr < size:
        n = min(chunk, size - addr)
        for attempt in range(3):
            try:
                out += ldr.flash_read(addr, n)
                break
            except SCSIException:
                if attempt == 2:
                    raise
                time.sleep(0.2)
        addr += n
        if addr % 0x10000 == 0 or addr == size:
            print('\r  %s : %d / %d Ko' % (label, addr // 1024, size // 1024), end='', flush=True)
    print('  (%.1f s)' % (time.time() - t0))
    return bytes(out)


def size_from_id(jedec):
    cap = jedec & 0xFF
    return (1 << cap) if 0x10 <= cap <= 0x19 else None     # 64 KB .. 32 MB / 64 Ko .. 32 Mo


def main():
    blob = LOADER.read_bytes()
    if hashlib.sha256(blob).hexdigest() != LOADER_SHA256:
        sys.exit('bd19loader.bin ne correspond pas à la version vérifiée : arrêt.')

    drive = args.drive.rstrip('\\').rstrip(':').upper()
    if len(drive) != 1 or not drive.isalpha():
        sys.exit('Lettre de disque invalide : %s' % args.drive)
    raw = SCSIDev('\\\\.\\%s:' % drive)
    dev = Guard(raw, len(blob))
    try:
        vendor, product = inquiry(dev)
        print('Disque %s: -> %s %s' % (drive, vendor, product))
        if vendor != 'BD19' or product != 'UBOOT1.00':
            sys.exit('Ce n\'est pas la puce du deck en mode UBOOT1.00 : arrêt, rien n\'a été envoyé.')

        # 1. Loader -> RAM (already "MengLi"-encrypted, sent as-is) / Programme de chargement -> mémoire vive (déjà chiffré « MengLi », envoyé tel quel)
        ub = JL_UBOOT(dev)
        for off in range(0, len(blob), LOADER_BLOCK):
            ub.mem_write(LOADER_ADDR + off, blob[off:off + LOADER_BLOCK])
        ub.mem_jump(LOADER_ADDR, LOADER_ARG)
        dev.phase = 'loader'
        time.sleep(0.3)
        print('Programme de chargement lancé (mémoire vive uniquement).')

        # 2. Device info: only the commands (and in the exact order) used by jl-uboot-tool itself.
        # An unknown command leaves the loader unresponsive -> Windows resets the port -> chip reboots
        # (observed with GET_LOADER_VER on 2026-11-30). Abort on the first error.
        # 2. Informations : uniquement les commandes (et dans l'ordre) qu'utilise jl-uboot-tool lui-même.
        # Une commande inconnue du loader le laisse muet -> Windows réinitialise le port -> la puce redémarre
        # (constaté avec GET_LOADER_VER le 30/11/2026). On s'arrête donc à la première erreur.
        ldr = JL_LoaderV2(dev)
        info = {}
        for name, fn in (('taille tampon USB', ldr.usb_buffer_size), ('clé de la puce', ldr.chip_key),
                         ('périphérique', ldr.online_device)):
            try:
                info[name] = fn()
            except Exception as e:                          # noqa: BLE001
                sys.exit('%s : échec (%s). Arrêt : rien n\'a été écrit, débranche le deck.' % (name, e))
        for k, v in info.items():
            if isinstance(v, int):
                v = '0x%X' % v
            elif isinstance(v, dict):
                v = 'type 0x%02X, id 0x%06X' % (v['type'], v['id'])
            print('  %-20s %s' % (k, v))

        size = args.size
        if size is None:
            fid = info['périphérique']['id']
            size = size_from_id(fid >> 16) or size_from_id(fid)
        if size is None:
            size = 0x100000
            print('Taille de la flash non déduite de l\'ID : lecture de 1 Mo (la répétition éventuelle sera signalée).')
        chunk = info.get('taille tampon USB')
        chunk = chunk if isinstance(chunk, int) and 256 <= chunk <= 0x10000 else 512
        print('Flash : %d Ko, lecture par blocs de %d octets' % (size // 1024, chunk))

        # 3. Two full read passes / Deux lectures complètes
        a = read_all(ldr, size, chunk, 'lecture 1')
        b = read_all(ldr, size, chunk, 'lecture 2')

        outdir = Path(args.out)
        outdir.mkdir(parents=True, exist_ok=True)
        stamp = time.strftime('%Y%m%d-%H%M%S')
        key = info.get('clé de la puce')
        tag = 'bd19_key%04X' % key if isinstance(key, int) else 'bd19'
        if a != b:
            diff = [i for i in range(0, size, 4096) if a[i:i + 4096] != b[i:i + 4096]]
            (outdir / ('%s_%s_lecture1.bin' % (tag, stamp))).write_bytes(a)
            (outdir / ('%s_%s_lecture2.bin' % (tag, stamp))).write_bytes(b)
            print('LES DEUX LECTURES DIFFÈRENT (%d secteurs de 4 Ko, premiers : %s) : rien n\'est validé.'
                  % (len(diff), ', '.join('0x%X' % x for x in diff[:8])))
            sys.exit(4)

        name = '%s_full_%dKB_%s.bin' % (tag, size // 1024, stamp)
        (outdir / name).write_bytes(a)
        sha = hashlib.sha256(a).hexdigest()
        # Actual size: if the 2nd half mirrors the 1st, the flash is smaller (wrapped addresses).
        # Taille réelle : si la 2e moitié recopie la 1re, la flash est plus petite (adresses repliées).
        wraps = size >= 0x20000 and a[:size // 2] == a[size // 2:]
        blank = a.count(0xFF) * 100 // size
        lines = ['Sauvegarde de la flash du deck (puce JieLi BD19 / AC632N), lecture seule',
                 'Date : %s' % stamp, 'Fichier : %s' % name, 'Taille : %d octets' % size, 'SHA-256 : %s' % sha,
                 'Deux lectures complètes identiques : oui', 'Octets 0xFF : %d %%' % blank]
        lines += ['%s : %s' % (k, ('0x%X' % v) if isinstance(v, int) else
                               ('type 0x%02X, id 0x%06X' % (v['type'], v['id'])) if isinstance(v, dict) else v)
                  for k, v in info.items()]
        if wraps:
            lines.append('ATTENTION : la 2e moitié est identique à la 1re (flash probablement 2x plus petite).')
        lines.append('Outil : kagaimiq/jl-uboot-tool adb3f18, bd19loader.bin sha256 %s' % LOADER_SHA256)
        (outdir / (name[:-4] + '.txt')).write_text('\n'.join(lines) + '\n', encoding='utf-8')
        print('\nRÉUSSI : %s\n  SHA-256 %s' % (outdir / name, sha))
        if wraps:
            print('  Note : la 2e moitié recopie la 1re, la flash fait sans doute %d Ko.' % (size // 2048))
    finally:
        raw.close()
    print('Débranche le deck : il redémarrera normalement (rien n\'a été écrit).')


main()
