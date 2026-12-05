# Key-matrix scan of the deck (JieLi BD19 / AC6321A chip) in UBOOT mode, without touching flash.
#
# Read-only test from 2026-11-30: 4-row (PA4, PA3, PB9, PB8) x 3-column (PA2, PA1, PA0) matrix,
# plus one rotary encoder on PA7/PB1. Here:
#  1. calibrate register writes (plain format first, then "CrcDecode"-encrypted) with read-back check;
#  2. enable pull-ups (PU) + digital inputs (DIE) on PA0-9 / PB0-9;
#  3. scan: drive one row low at a time (DIR), read the remaining pins; plus a "no active row" read
#     for direct pins (knob clicks, rotary encoders).
# Allowed writes: DIR, DIE, PU of PA and PB only (volatile registers), restored on exit.
#
# Usage: python deck_scan.py --tool <jl-uboot-tool> --drive F: --log <file> [--seconds 240]
#
# Balayage de la matrice de touches du deck (puce JieLi BD19 / AC6321A) en mode UBOOT, sans toucher la flash.
#
# Essai en lecture seule du 30/11/2026 : matrice 4 lignes (PA4, PA3, PB9, PB8) x 3 colonnes (PA2, PA1, PA0),
# un bouton rotatif sur PA7/PB1. Ici :
#  1. calibration de l'écriture de registres (format simple, puis chiffré « CrcDecode ») avec relecture ;
#  2. tirage vers le haut (PU) + entrée numérique (DIE) sur PA0-9 / PB0-9 ;
#  3. balayage : une ligne à la fois mise en sortie basse (DIR), lecture des autres broches ; plus une lecture
#     « aucune ligne active » pour les broches directes (clics, boutons rotatifs).
# Écritures permises : DIR, DIE, PU de PA et PB uniquement (registres volatils), restaurés à la fin.
#
# Usage : python deck_scan.py --tool <jl-uboot-tool> --drive F: --log <fichier> [--seconds 240]
import argparse, hashlib, sys, time
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument('--tool', required=True)
ap.add_argument('--drive', required=True)
ap.add_argument('--log', required=True)
ap.add_argument('--seconds', type=int, default=240)
args = ap.parse_args()

sys.path.insert(0, str(Path(args.tool)))
from scsiio import SCSIDev                                  # noqa: E402
from jltech.uboot import JL_UBOOT, JL_LoaderV2              # noqa: E402
from jltech.cipher import cipher_bytes, jl_crc_cipher       # noqa: E402

LOADER = Path(args.tool) / 'data' / 'loaderblobs' / 'usb' / 'bd19loader.bin'
LOADER_SHA256 = 'faa1b519a3ff1b082f11ccafac8c73d31150161ac972ef9f1934002bcbb8df4f'
LOADER_ADDR, LOADER_BLOCK, LOADER_ARG = 0x2000, 512, 0x0001

PORTS = {'PA': 0x1E5000, 'PB': 0x1E5100}
REG = {'OUT': 0x0, 'IN': 0x4, 'DIR': 0x8, 'DIE': 0xC, 'PU': 0x10, 'PD': 0x14}
NPINS = 10
MASK = (1 << NPINS) - 1
WRITABLE = {base + REG[r] for base in PORTS.values() for r in ('DIR', 'DIE', 'PU')}
READABLE_LO, READABLE_HI = 0x1E5000, 0x1E5400
ROWS = [('PA', 4), ('PA', 3), ('PB', 9), ('PB', 8)]          # rows found during read-only test / lignes trouvées à l'essai en lecture seule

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
            elif op == 0xFD07:
                ok = READABLE_LO <= addr and addr + n <= READABLE_HI
            elif op == 0xFB06:
                ok = addr in WRITABLE and n == 4 and data_out is not None and len(data_out) == 4
            else:
                ok = op in (0xFC14, 0xFC09, 0xFC0A)
            if not ok:
                raise RuntimeError('COMMANDE REFUSÉE (phase %s) : %s' % (self.phase, cdb[:8].hex()))
        return self.dev.execute(cdb, data_out, data_in, *a, **kw)


def inquiry(dev):
    data = bytearray(36)
    dev.execute(b'\x12\x00\x00' + len(data).to_bytes(2, 'big') + b'\x00', None, data)
    return str(data[8:16], 'ascii').strip(), str(data[16:32], 'ascii').strip()


def pname(p, i):
    return '%s%d' % (p, i)


def main():
    blob = LOADER.read_bytes()
    if hashlib.sha256(blob).hexdigest() != LOADER_SHA256:
        sys.exit('bd19loader.bin ne correspond pas à la version vérifiée : arrêt.')
    drive = args.drive.rstrip('\\').rstrip(':').upper()
    raw = SCSIDev('\\\\.\\%s:' % drive)
    dev = Guard(raw, len(blob))
    saved = {}
    state = {'ldr': None, 'enc': None}

    def rd(addr):
        return int.from_bytes(state['ldr'].mem_read(addr, 4), 'little')

    def wr(addr, val, enc=None):
        data = (val & 0xFFFFFFFF).to_bytes(4, 'little')
        if (state['enc'] if enc is None else enc):
            data = cipher_bytes(jl_crc_cipher, data)
        state['ldr'].mem_write(addr, data)

    try:
        vendor, product = inquiry(dev)
        log('Disque %s: -> %s %s' % (drive, vendor, product))
        if vendor != 'BD19' or product != 'UBOOT1.00':
            sys.exit('Ce n\'est pas la puce du deck en mode UBOOT1.00 : arrêt.')
        ub = JL_UBOOT(dev)
        for off in range(0, len(blob), LOADER_BLOCK):
            ub.mem_write(LOADER_ADDR + off, blob[off:off + LOADER_BLOCK])
        ub.mem_jump(LOADER_ADDR, LOADER_ARG)
        dev.phase = 'loader'
        time.sleep(0.3)
        state['ldr'] = JL_LoaderV2(dev)
        log('Loader lancé ; tampon USB 0x%X, clé 0x%04X' % (state['ldr'].usb_buffer_size(), state['ldr'].chip_key()))

        for p, base in PORTS.items():
            saved[p] = {r: rd(base + REG[r]) for r in ('DIR', 'DIE', 'PU', 'OUT')}
            log('  %s origine : %s' % (p, '  '.join('%s=%04X' % (r, v & 0xFFFF) for r, v in saved[p].items())))
            if saved[p]['OUT'] & MASK:
                sys.exit('OUT de %s non nul : arrêt prudent (une ligne mise en sortie ne serait pas basse).' % p)

        # 1. Calibrate writes on PA PU (original value | PA0) / Calibration de l'écriture sur PU de PA (valeur d'origine | PA0)
        pa_pu = PORTS['PA'] + REG['PU']
        target = saved['PA']['PU'] | 1
        for enc in (False, True):
            wr(pa_pu, target, enc)
            back = rd(pa_pu)
            log('  essai d\'écriture (%s) : écrit %04X, relu %04X' % ('chiffré' if enc else 'simple', target, back & 0xFFFF))
            if back & MASK == target & MASK:
                state['enc'] = enc
                break
        if state['enc'] is None:
            # restore original value using both formats, then abort / remise à l'origine avec les deux formats, puis arrêt
            for enc in (False, True):
                wr(pa_pu, saved['PA']['PU'], enc)
            sys.exit('Aucun format d\'écriture ne fonctionne : arrêt (registres remis, rien d\'autre écrit).')
        log('  Format d\'écriture retenu : %s' % ('chiffré CrcDecode' if state['enc'] else 'simple'))

        # 2. Digital input + pull-up on input pins / Entrée numérique + tirage vers le haut sur les broches en entrée
        for p, base in PORTS.items():
            inputs = saved[p]['DIR'] & MASK
            wr(base + REG['DIE'], saved[p]['DIE'] | inputs)
            wr(base + REG['PU'], saved[p]['PU'] | inputs)
            log('  %s : DIE=%04X PU=%04X' % (p, rd(base + REG['DIE']) & 0xFFFF, rd(base + REG['PU']) & 0xFFFF))

        def read_in():
            return {p: rd(base + REG['IN']) & MASK for p, base in PORTS.items()}

        def scan():
            """
            Return (state with no active row, {row: low pins when that row is pulled low}).
            Retourne (état sans ligne active, {ligne: broches basses quand cette ligne est à la masse}).
            """
            idle = read_in()
            reads = {}
            for rp, ri in ROWS:
                base = PORTS[rp]
                wr(base + REG['DIR'], saved[rp]['DIR'] & ~(1 << ri))     # row driven low (OUT = 0) / ligne en sortie (OUT = 0)
                reads[(rp, ri)] = read_in()
                wr(base + REG['DIR'], saved[rp]['DIR'])                  # row released / ligne relâchée
            after = read_in()
            hits = {}
            for (rp, ri), cur in reads.items():
                low = []
                for p in PORTS:
                    for i in range(NPINS):
                        if (p, i) in ROWS:
                            continue
                        # low with active row, high at idle BEFORE and AFTER (otherwise: direct button)
                        # basse avec la ligne active, haute au repos AVANT et APRÈS (sinon : bouton direct)
                        if not (cur[p] >> i & 1) and (idle[p] >> i & 1) and (after[p] >> i & 1):
                            low.append(pname(p, i))
                hits[pname(rp, ri)] = low
            return after, hits

        idle0, _ = scan()
        log('\nRepos (tirage actif) : ' + '  '.join('%s=%s' % (p, ' '.join('%d' % (v >> i & 1) for i in range(NPINS)))
                                                   for p, v in idle0.items()) + '   (bits 0 à 9)')
        log('BALAYAGE %d s : touches 1 à 12 dans l\'ordre (~1 s chacune), puis clic GAUCHE (~1 s), clic DROIT (~1 s),\n'
            'puis bouton GAUCHE : 3 crans à gauche, 3 crans à droite ; puis bouton DROIT pareil.\n' % args.seconds)
        t0 = time.time()
        prev_idle, prev_keys = idle0, set()
        while time.time() < t0 + args.seconds:
            idle, hits = scan()
            t = time.time() - t0
            keys = {(r, c) for r, cols in hits.items() for c in cols}
            for r, c in sorted(keys - prev_keys):
                log('  %7.2f s  TOUCHE   ligne %s x colonne %s' % (t, r, c))
            for p in PORTS:
                diff = idle[p] ^ prev_idle[p]
                for i in range(NPINS):
                    if diff >> i & 1 and (p, i) not in ROWS:
                        log('  %7.2f s  DIRECT   %s : %d -> %d' % (t, pname(p, i), prev_idle[p] >> i & 1, idle[p] >> i & 1))
            prev_idle, prev_keys = idle, keys
    finally:
        if state['ldr'] is not None and saved and state['enc'] is not None:
            for p, base in PORTS.items():
                for r in ('DIR', 'PU', 'DIE'):
                    try:
                        wr(base + REG[r], saved[p][r])
                    except Exception as e:                   # noqa: BLE001
                        log('  (remise de %s.%s impossible : %s ; le débranchement suffit)' % (p, r, e))
            log('Registres remis à leur valeur d\'origine.')
        raw.close()
    log('Terminé. Débranche le deck : il redémarrera normalement (flash jamais touchée).')


main()
