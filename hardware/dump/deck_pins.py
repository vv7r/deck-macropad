# Pin detection for the deck (JieLi BD19 / AC6321A chip) WITHOUT touching the PCB or flash.
#
# Prerequisites: chip in "BD19 UBOOT1.00" mode (hardware/usbkey), elevated administrator console.
# Once the RAM loader is running, we poll the input registers of ports PA and PB (READ_MEMORY) while
# pressing keys / turning knobs: the pin that changes = the control.
#
# Allowed writes: ONLY the DIE (digital input enable) and PU (pull-up) registers of PA and PB,
# only for pins already configured as inputs, restored to their original values on exit. These are
# volatile registers: everything resets on unplug. No flash write/erase command is permitted.
# PD (internal flash), PP, and USB are never modified.
#
# Addresses (SDK fw-AC63_BT_SDK, include_lib/driver/cpu/bd19/asm/bd19.h):
#   ls_base 0x1E0000, map_adr(g, a) = (64*g + a)*4; PORTA = g 0x50 -> 0x1E5000, PORTB = g 0x51 -> 0x1E5100,
#   PORTD = 0x1E5300; struct: OUT +0, IN +4, DIR +8 (1 = input), DIE +0xC, PU +0x10, PD +0x14, HD0, HD, DIEH.
#
# Usage: python deck_pins.py --tool <jl-uboot-tool> --drive F: --log <file> [--seconds 180]
#
# Détection des broches du deck (puce JieLi BD19 / AC6321A) SANS toucher la carte ni la flash.
#
# Prérequis : puce en mode « BD19 UBOOT1.00 » (hardware/usbkey), console administrateur.
# Une fois le programme de chargement lancé (mémoire vive), on lit les registres d'entrée des ports PA et PB
# (READ_MEMORY) pendant qu'on appuie sur les touches / tourne les boutons : la broche qui change = la touche.
#
# Écritures autorisées : UNIQUEMENT les registres DIE (entrée numérique) et PU (tirage vers le haut) de PA et PB,
# seulement pour les broches déjà en entrée, et remise à leur valeur d'origine à la fin. Ce sont des registres
# volatils : tout s'efface au débranchement. Aucune commande flash d'écriture/effacement n'est permise.
# PD (flash interne), PP et l'USB ne sont jamais modifiés.
#
# Adresses (SDK fw-AC63_BT_SDK, include_lib/driver/cpu/bd19/asm/bd19.h) :
#   ls_base 0x1E0000, map_adr(g, a) = (64*g + a)*4 ; PORTA = g 0x50 -> 0x1E5000, PORTB = g 0x51 -> 0x1E5100,
#   PORTD = 0x1E5300 ; struct : OUT +0, IN +4, DIR +8 (1 = entrée), DIE +0xC, PU +0x10, PD +0x14, HD0, HD, DIEH.
#
# Usage : python deck_pins.py --tool <jl-uboot-tool> --drive F: --log <fichier> [--seconds 180]
import argparse, hashlib, sys, time
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument('--tool', required=True)
ap.add_argument('--drive', required=True)
ap.add_argument('--log', required=True)
ap.add_argument('--seconds', type=int, default=900, help='durée maximale ; Entrée arrête avant')
ap.add_argument('--pu8', action='store_true',
                help='tirage vers le haut sur les broches 0-7 de PA et PB. Le loader écrit octet par octet et le '
                     'registre ne garde que le DERNIER octet, dans ses bits 0-7 (constaté le 30/11/2026) : on envoie '
                     'donc 4 fois la même valeur ; les bits 8-9 retombent à 0.')
ap.add_argument('--rows-pb', action='store_true',
                help='écrit l\'octet bas de DIR de PB à 0xFF : PB0-7 restent en entrée, PB8 et PB9 (lignes de la '
                     'matrice) passent en sortie basse (OUT=0), comme le firmware quand il active ces lignes. '
                     'Restauré seulement au débranchement (bits 8-9 inaccessibles).')
ap.add_argument('--cols-pa', action='store_true',
                help='écrit l\'octet bas de DIR de PA à 0xF8 : PA0-2 (colonnes) en sortie basse, PA3-7 en entrée ; '
                     'EFFET DE BORD : PA8 et PA9 passent aussi en sortie basse (bits 8-9 inaccessibles).')
ap.add_argument('--loader-running', action='store_true',
                help='le programme de chargement tourne déjà (ne pas le renvoyer : il s\'écraserait lui-même)')
args = ap.parse_args()
args.pullup = False

sys.path.insert(0, str(Path(args.tool)))
from scsiio import SCSIDev                                  # noqa: E402
from jltech.uboot import JL_UBOOT, JL_LoaderV2              # noqa: E402

LOADER = Path(args.tool) / 'data' / 'loaderblobs' / 'usb' / 'bd19loader.bin'
LOADER_SHA256 = 'faa1b519a3ff1b082f11ccafac8c73d31150161ac972ef9f1934002bcbb8df4f'
LOADER_ADDR, LOADER_BLOCK, LOADER_ARG = 0x2000, 512, 0x0001

PORTS = {'PA': 0x1E5000, 'PB': 0x1E5100}
READ_PORTS = {'PA': 0x1E5000, 'PB': 0x1E5100, 'PD': 0x1E5300}
NPINS = 10                                                   # PA0-PA9, PB0-PB9 on BD19 / PA0-PA9, PB0-PB9 sur la BD19
REG = {'OUT': 0x0, 'IN': 0x4, 'DIR': 0x8, 'DIE': 0xC, 'PU': 0x10, 'PD': 0x14}
WRITABLE = ({base + REG['PU'] for base in PORTS.values()} if args.pu8 else set()) | \
           ({0x1E5100 + REG['DIR']} if args.rows_pb else set()) | \
           ({0x1E5000 + REG['DIR']} if args.cols_pa else set())
READABLE_LO, READABLE_HI = 0x1E5000, 0x1E5400

logf = open(args.log, 'a', encoding='utf-8')


def log(msg=''):
    print(msg, flush=True)
    logf.write(msg + '\n')
    logf.flush()


class Guard:
    def __init__(self, dev, loader_len):
        self.dev, self.phase = dev, 'uboot'
        self.lo, self.hi = LOADER_ADDR, LOADER_ADDR + loader_len

    def execute(self, cdb, data_out, data_in, *a, **kw):
        if cdb[0] == 0x12:
            ok = True
        else:
            op = int.from_bytes(cdb[:2], 'big')
            addr = int.from_bytes(cdb[2:6], 'big')
            n = int.from_bytes(cdb[6:8], 'big')
            if self.phase == 'uboot':
                ok = (op == 0xFB06 and self.lo <= addr and addr + n <= self.hi) or (op == 0xFB08 and addr == LOADER_ADDR)
            elif op == 0xFD07:                                # memory read: port registers only / lecture mémoire : registres de ports seulement
                ok = READABLE_LO <= addr and addr + n <= READABLE_HI
            elif op == 0xFB06:                                # write: DIE / PU of PA, PB only, 4 bytes / écriture : DIE / PU de PA, PB uniquement, 4 octets
                ok = addr in WRITABLE and n == 4 and data_out is not None and len(data_out) == 4
            else:
                ok = op in (0xFC14, 0xFC09, 0xFC0A)           # proven info queries (dump) / infos déjà éprouvées (dump)
            if not ok:
                raise RuntimeError('COMMANDE REFUSÉE (phase %s) : %s' % (self.phase, cdb[:8].hex()))
        return self.dev.execute(cdb, data_out, data_in, *a, **kw)


def inquiry(dev):
    data = bytearray(36)
    dev.execute(b'\x12\x00\x00' + len(data).to_bytes(2, 'big') + b'\x00', None, data)
    return str(data[8:16], 'ascii').strip(), str(data[16:32], 'ascii').strip()


def main():
    blob = LOADER.read_bytes()
    if hashlib.sha256(blob).hexdigest() != LOADER_SHA256:
        sys.exit('bd19loader.bin ne correspond pas à la version vérifiée : arrêt.')
    drive = args.drive.rstrip('\\').rstrip(':').upper()
    raw = SCSIDev('\\\\.\\%s:' % drive)
    dev = Guard(raw, len(blob))
    saved = {}
    ldr = None
    try:
        vendor, product = inquiry(dev)
        log('Disque %s: -> %s %s' % (drive, vendor, product))
        if vendor != 'BD19' or product != 'UBOOT1.00':
            sys.exit('Ce n\'est pas la puce du deck en mode UBOOT1.00 : arrêt.')
        if not args.loader_running:
            ub = JL_UBOOT(dev)
            for off in range(0, len(blob), LOADER_BLOCK):
                ub.mem_write(LOADER_ADDR + off, blob[off:off + LOADER_BLOCK])
            ub.mem_jump(LOADER_ADDR, LOADER_ARG)
            time.sleep(0.3)
        dev.phase = 'loader'
        ldr = JL_LoaderV2(dev)
        log('Loader lancé ; tampon USB 0x%X, clé 0x%04X' % (ldr.usb_buffer_size(), ldr.chip_key()))

        def rd(addr):
            return int.from_bytes(ldr.mem_read(addr, 4), 'little')

        def wr8(addr, val):
            """
            The register only retains the last written byte (bits 0-7): send the same byte 4 times.
            Le registre ne garde que le dernier octet écrit (bits 0-7) : on envoie 4 fois la même valeur.
            """
            ldr.mem_write(addr, bytes([val & 0xFF]) * 4)

        # 1. Original state / État d'origine
        for p, base in READ_PORTS.items():
            regs = {r: rd(base + o) for r, o in REG.items()}
            log('  %s : %s' % (p, '  '.join('%s=%04X' % (r, v & 0xFFFF) for r, v in regs.items())))
            if p in PORTS:
                saved[p] = regs

        # 2. With --pu8: enable pull-ups on pins 0-7 of PA and PB (the loader leaves DIE enabled).
        # 2. Avec --pu8 : tirage vers le haut sur les broches 0-7 de PA et PB (le loader laisse DIE actif).
        mask = (1 << NPINS) - 1
        for p, base in (PORTS.items() if args.pu8 else ()):
            wr8(base + REG['PU'], 0xFF)
            pu = rd(base + REG['PU'])
            log('  %s : PU=%04X après réglage (attendu 00FF)' % (p, pu & 0xFFFF))
        if args.cols_pa:
            if saved['PA']['OUT'] & 0x307:
                sys.exit('OUT de PA0-2/PA8-9 non nul : arrêt (les broches ne seraient pas basses).')
            wr8(PORTS['PA'] + REG['DIR'], 0xF8)
            log('  PA : DIR=%04X après réglage (attendu 00F8 : PA0-2 et PA8-9 en sortie basse)'
                % (rd(PORTS['PA'] + REG['DIR']) & 0xFFFF))
        if args.rows_pb:
            if saved['PB']['OUT'] & ((1 << 8) | (1 << 9)):
                sys.exit('OUT de PB8/PB9 non nul : arrêt (la ligne ne serait pas basse).')
            wr8(PORTS['PB'] + REG['DIR'], 0xFF)
            log('  PB : DIR=%04X après réglage (attendu 00FF : PB8, PB9 en sortie basse)'
                % (rd(PORTS['PB'] + REG['DIR']) & 0xFFFF))

        # 3. Monitoring / Surveillance
        def snap():
            return {p: rd(base + REG['IN']) & mask for p, base in PORTS.items()}
        prev = snap()
        log('\nÉtat de repos : ' + '  '.join('%s=%s' % (p, format(v, '010b')[::-1]) for p, v in prev.items())
            + '   (bit 0 à gauche)')
        log('SURVEILLANCE : fais les gestes demandés (un à la fois, avec ~2 s de pause entre chaque),\n'
            'puis appuie sur ENTRÉE dans cette fenêtre quand tu as fini.\n')
        import msvcrt
        t0 = time.time()
        end = t0 + args.seconds
        while time.time() < end:
            if msvcrt.kbhit() and msvcrt.getwch() in '\r\n':
                log('  (arrêt demandé)')
                break
            cur = snap()
            for p in PORTS:
                diff = cur[p] ^ prev[p]
                for i in range(NPINS):
                    if diff >> i & 1:
                        log('  %7.2f s  %s%d : %d -> %d' % (time.time() - t0, p, i, prev[p] >> i & 1, cur[p] >> i & 1))
            prev = cur
            time.sleep(0.01)
    finally:
        if ldr is not None and saved and args.pu8:
            for p, base in PORTS.items():
                try:
                    wr8(base + REG['PU'], saved[p]['PU'])
                except Exception as e:                       # noqa: BLE001
                    log('  (remise de %s impossible : %s ; le débranchement suffit)' % (p, e))
            log('Tirages remis (bits 0-7 ; les bits 8-9 reviendront au débranchement).')
        raw.close()
    log('Terminé. Débranche le deck : il redémarrera normalement (flash jamais touchée).')


main()
