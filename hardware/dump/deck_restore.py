# Restore the deck's flash (JieLi BD19 / AC6321A chip) from a raw deck_dump.py backup.
#
# Prerequisites: chip in "BD19 UBOOT1.00" mode (hardware/usbkey), elevated administrator console.
# Safeguards:
#  - the image must match the expected SHA-256 (--sha256 or read from the companion .txt), match the flash
#    size, and the chip must report the EXACT SAME chip key and flash ID as during backup (otherwise aborts
#    before any write);
#  - 4 KB sector-by-sector update: a sector is erased/written only if it differs from the backup;
#  - full read-back at the end and SHA-256 verification.
# Whitelist: INQUIRY, RAM loader upload, device info, READ_FLASH, ERASE_FLASH_SECTOR (4 KB),
# WRITE_FLASH. Never 64 KB block / full-chip erase, never key burning.
#
# Usage: python deck_restore.py --tool <jl-uboot-tool> --drive F: --image <file.bin> [--sha256 <hash>]
#
# Restauration de la flash du deck (puce JieLi BD19 / AC6321A) à partir d'une sauvegarde brute deck_dump.py.
#
# Prérequis : puce en mode « BD19 UBOOT1.00 » (hardware/usbkey), console administrateur.
# Sécurités :
#  - le fichier doit avoir l'empreinte SHA-256 attendue (--sha256 ou lue depuis le .txt associé), la taille
#    de la flash, et la puce doit avoir la MÊME clé et le même ID flash que lors de la sauvegarde (sinon arrêt
#    avant toute écriture) ;
#  - écriture par secteurs de 4 Ko : un secteur n'est effacé/écrit que s'il diffère de la sauvegarde ;
#  - relecture complète à la fin et comparaison de l'empreinte.
# Liste blanche : INQUIRY, chargement du loader en RAM, infos, READ_FLASH, ERASE_FLASH_SECTOR (4 Ko),
# WRITE_FLASH. Jamais d'effacement de bloc 64 Ko / puce entière, jamais de clé.
#
# Usage : python deck_restore.py --tool <jl-uboot-tool> --drive F: --image <fichier.bin> [--sha256 <empreinte>]
import argparse, hashlib, re, sys, time
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument('--tool', required=True)
ap.add_argument('--drive', required=True)
ap.add_argument('--image', required=True)
ap.add_argument('--sha256', help='SHA-256 attendu (lu depuis <image>.txt si omis)')
ap.add_argument('--key', type=lambda s: int(s, 0), help='clé de la puce attendue (lue depuis <image>.txt si omise)')
ap.add_argument('--flash-id', type=lambda s: int(s, 0), help='ID flash attendu (lu depuis <image>.txt si omis)')
args = ap.parse_args()

def load_meta(img_path: Path):
    txt = img_path.with_suffix('.txt')
    if not txt.is_file():
        return None, None, None
    content = txt.read_text(encoding='utf-8', errors='replace')
    sha = re.search(r'SHA-256\s*:\s*([0-9a-fA-F]{64})', content)
    key = re.search(r'clé de la puce\s*:\s*(0x[0-9a-fA-F]+)', content)
    fid = re.search(r'id\s+(0x[0-9a-fA-F]+)', content)
    return (
        sha.group(1) if sha else None,
        int(key.group(1), 16) if key else None,
        int(fid.group(1), 16) if fid else None,
    )

meta_sha, meta_key, meta_fid = load_meta(Path(args.image))
expected_sha = args.sha256 or meta_sha
expected_key = args.key if args.key is not None else meta_key
expected_fid = args.flash_id if args.flash_id is not None else meta_fid
if not expected_sha:
    sys.exit('SHA-256 manquant : passe --sha256 ou garde le fichier .txt de sauvegarde à côté du .bin.')
if expected_key is None or expected_fid is None:
    sys.exit('Clé puce ou ID flash manquant : passe --key et --flash-id ou garde le fichier .txt à côté du .bin.')

sys.path.insert(0, str(Path(args.tool)))
from scsiio import SCSIDev                                  # noqa: E402
from scsiio.common import SCSIException                     # noqa: E402
from jltech.uboot import JL_UBOOT, JL_LoaderV2              # noqa: E402

LOADER = Path(args.tool) / 'data' / 'loaderblobs' / 'usb' / 'bd19loader.bin'
LOADER_SHA256 = 'faa1b519a3ff1b082f11ccafac8c73d31150161ac972ef9f1934002bcbb8df4f'
LOADER_ADDR, LOADER_BLOCK, LOADER_ARG = 0x2000, 512, 0x0001
SECTOR = 0x1000
ALLOWED = {0xFC14: 'GET_USB_BUFF_SIZE', 0xFC09: 'READ_KEY', 0xFC0A: 'GET_ONLINE_DEVICE',
           0xFD05: 'READ_FLASH', 0xFB01: 'ERASE_FLASH_SECTOR', 0xFB04: 'WRITE_FLASH'}


class Guard:
    def __init__(self, dev, loader_len, flash_size):
        self.dev, self.phase, self.writes_ok = dev, 'uboot', False
        self.lo, self.hi = LOADER_ADDR, LOADER_ADDR + loader_len
        self.flash_size = flash_size

    def execute(self, cdb, data_out, data_in, *a, **kw):
        if cdb[0] == 0x12:
            ok = True
        else:
            op = int.from_bytes(cdb[:2], 'big')
            addr = int.from_bytes(cdb[2:6], 'big')
            n = int.from_bytes(cdb[6:8], 'big')
            if self.phase == 'uboot':
                ok = (op == 0xFB06 and self.lo <= addr and addr + n <= self.hi) or (op == 0xFB08 and addr == LOADER_ADDR)
            elif op in (0xFB01, 0xFB04):
                ok = self.writes_ok and addr < self.flash_size and (
                    op == 0xFB01 and addr % SECTOR == 0 or op == 0xFB04 and addr + n <= self.flash_size
                )
            else:
                ok = op in ALLOWED
            if not ok:
                raise RuntimeError('COMMANDE REFUSÉE (phase %s) : %s' % (self.phase, cdb[:8].hex()))
        return self.dev.execute(cdb, data_out, data_in, *a, **kw)


def inquiry(dev):
    data = bytearray(36)
    dev.execute(b'\x12\x00\x00' + len(data).to_bytes(2, 'big') + b'\x00', None, data)
    return str(data[8:16], 'ascii').strip(), str(data[16:32], 'ascii').strip()


def retry(fn, *a):
    for attempt in range(3):
        try:
            return fn(*a)
        except SCSIException:
            if attempt == 2:
                raise
            time.sleep(0.3)


def main():
    img = Path(args.image).read_bytes()
    size = len(img)
    if hashlib.sha256(img).hexdigest().lower() != expected_sha.lower():
        sys.exit('Empreinte de l\'image inattendue : arrêt.')
    if size not in (0x40000, 0x80000, 0x100000, 0x200000):
        sys.exit('Taille de l\'image inattendue (%d) : arrêt.' % size)
    blob = LOADER.read_bytes()
    if hashlib.sha256(blob).hexdigest() != LOADER_SHA256:
        sys.exit('bd19loader.bin ne correspond pas à la version vérifiée : arrêt.')

    drive = args.drive.rstrip('\\').rstrip(':').upper()
    raw = SCSIDev('\\\\.\\%s:' % drive)
    dev = Guard(raw, len(blob), size)
    try:
        vendor, product = inquiry(dev)
        print('Disque %s: -> %s %s' % (drive, vendor, product))
        if vendor != 'BD19' or product != 'UBOOT1.00':
            sys.exit('Ce n\'est pas la puce du deck en mode UBOOT1.00 : arrêt.')
        ub = JL_UBOOT(dev)
        for off in range(0, len(blob), LOADER_BLOCK):
            ub.mem_write(LOADER_ADDR + off, blob[off:off + LOADER_BLOCK])
        ub.mem_jump(LOADER_ADDR, LOADER_ARG)
        dev.phase = 'loader'
        time.sleep(0.3)
        ldr = JL_LoaderV2(dev)
        buf = ldr.usb_buffer_size()
        key = ldr.chip_key()
        fid = ldr.online_device()['id']
        print('Loader lancé ; tampon 0x%X, clé 0x%04X, ID flash 0x%06X' % (buf, key, fid))
        if key != expected_key or fid != expected_fid:
            sys.exit('Clé ou ID flash différents de la sauvegarde : arrêt, rien n\'a été écrit.')
        chunk = min(buf if 256 <= buf <= 0x10000 else 512, SECTOR)

        # 1. Read current flash contents / Lecture de l'état actuel
        cur = bytearray()
        for a in range(0, size, 0x8000 if buf >= 0x8000 else chunk):
            cur += retry(ldr.flash_read, a, min(0x8000 if buf >= 0x8000 else chunk, size - a))
        todo = [s for s in range(0, size, SECTOR) if cur[s:s + SECTOR] != img[s:s + SECTOR]]
        print('%d secteurs de 4 Ko à réécrire sur %d' % (len(todo), size // SECTOR))

        # 2. Erase + write differing sectors / Effacement + écriture des secteurs différents
        dev.writes_ok = True
        t0 = time.time()
        for k, s in enumerate(todo):
            retry(ldr.flash_erase_sector, s)
            for a in range(s, s + SECTOR, chunk):
                data = img[a:a + chunk]
                if data != b'\xff' * len(data):
                    retry(ldr.flash_write, a, data)
            print('\r  écrit %d/%d (0x%05X)' % (k + 1, len(todo), s), end='', flush=True)
        dev.writes_ok = False
        print('  (%.1f s)' % (time.time() - t0))

        # 3. Full read-back verification / Vérification complète
        back = bytearray()
        for a in range(0, size, 0x8000 if buf >= 0x8000 else chunk):
            back += retry(ldr.flash_read, a, min(0x8000 if buf >= 0x8000 else chunk, size - a))
        sha = hashlib.sha256(bytes(back)).hexdigest()
        if sha == expected_sha.lower():
            print('RESTAURATION VÉRIFIÉE : SHA-256 %s identique à la sauvegarde.' % sha)
        else:
            bad = [s for s in range(0, size, SECTOR) if back[s:s + SECTOR] != img[s:s + SECTOR]]
            print('ÉCHEC DE VÉRIFICATION : %d secteurs différents (%s). Relancer la restauration.'
                  % (len(bad), ', '.join('0x%X' % x for x in bad[:8])))
            sys.exit(5)
    finally:
        raw.close()
    print('Débranche le deck : il redémarrera avec le firmware d\'origine.')


main()
