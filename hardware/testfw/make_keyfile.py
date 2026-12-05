# Generate the JieLi chip key file (.key) required by isd_download.exe (-key) when flashing a chip
# that has an efuse key burned in. Format (kagaimiq/jl-misctools, keyfile/): 72 hex chars =
# AES-128-ECB(random key, "XXXXA000\0" + 0xFF...) + AES key + JieLi CRC32. Verified against the
# published 0xBACA test vector before every generation.
#
# Génère le fichier de clé JieLi (.key) demandé par isd_download.exe (-key) pour flasher une puce dont la
# clé est gravée. Format (kagaimiq/jl-misctools, keyfile/) : 72 caractères hexa = AES-128-ECB(clé aléatoire,
# "XXXXA000\0" + 0xFF...) + clé AES + CRC32 JieLi. Vérifié sur l'exemple publié (0xBACA) avant chaque génération.
#
# Usage / Utilisation : python make_keyfile.py 0xXXXX chipkey.key
import os
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent / 'dump' / 'jl-uboot-tool'))
from jltech.crc import jl_crc32

def aes_ecb(key, data, decrypt=False):
    # Raw AES-128-ECB (no padding) via Windows BCrypt API (ctypes) / AES-128-ECB sans bourrage via l'API Windows BCrypt
    import ctypes
    from ctypes import wintypes, byref, c_void_p, c_ulong, create_string_buffer
    bc = ctypes.WinDLL('bcrypt')
    alg, hkey = c_void_p(), c_void_p()
    assert bc.BCryptOpenAlgorithmProvider(byref(alg), 'AES', None, 0) == 0
    mode = 'ChainingModeECB'.encode('utf-16-le') + b'\0\0'
    assert bc.BCryptSetProperty(alg, 'ChainingMode', mode, len(mode), 0) == 0
    assert bc.BCryptGenerateSymmetricKey(alg, byref(hkey), None, 0, key, len(key), 0) == 0
    out = create_string_buffer(len(data)); n = c_ulong()
    fn = bc.BCryptDecrypt if decrypt else bc.BCryptEncrypt
    assert fn(hkey, data, len(data), None, None, 0, out, len(data), byref(n), 0) == 0
    bc.BCryptDestroyKey(hkey); bc.BCryptCloseAlgorithmProvider(alg, 0)
    return out.raw[:n.value]

def parse(text):
    ct, key, crc = bytes.fromhex(text[0:32]), bytes.fromhex(text[32:64]), text[64:72]
    ok = '%08x' % jl_crc32(text[0:64].encode()) == crc
    plain = aes_ecb(key, ct, decrypt=True)
    return ok, plain

ex = 'd455e95927367bd753c27c6773c8bdb5c8c0d08b4580238cc8c0d08b4580238c35966a6b'
ok, plain = parse(ex)
print('exemple BACA : CRC ok =', ok, '; clair =', plain)
assert ok and plain[:8] == b'BACAA000'

chip = int(sys.argv[1], 0)
plain = ('%04XA000\0' % chip).encode()
plain += b'\xff' * (16 - len(plain))
key = os.urandom(8) * 2
hexs = (aes_ecb(key, plain) + key).hex()
text = hexs + '%08x' % jl_crc32(hexs.encode())
ok, back = parse(text)
assert ok and back == plain and len(text) == 72
open(sys.argv[2], 'w', newline='').write(text)
print('fichier', sys.argv[2], ':', text, '; relu :', back)
