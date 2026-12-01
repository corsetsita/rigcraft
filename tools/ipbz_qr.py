"""Extract a binary IPBZ QR into a file for RigCraft. Requires Pillow and pyzbar."""
import argparse
from pathlib import Path
from PIL import Image
from pyzbar.pyzbar import decode, ZBarSymbol
import zlib

p = argparse.ArgumentParser()
p.add_argument("image", type=Path)
p.add_argument("-o", type=Path)
a = p.parse_args()
valid = set()
with Image.open(a.image) as im:
    for qr in decode(im, symbols=[ZBarSymbol.QRCODE]):
        candidates = [qr.data]
        try:
            candidates.append(qr.data.decode("utf-8").encode("latin-1"))
        except UnicodeError:
            pass
        for raw in candidates:
            if not raw.startswith(b"IPBZ"):
                continue
            try:
                dec = zlib.decompressobj(-15)
                d = dec.decompress(raw[8:], 1024*1024+1)
                if len(d) <= 1024*1024 and len(d) >= 20 and dec.eof and not dec.unused_data and int.from_bytes(d[4:8],"big") == len(d)-12 and int.from_bytes(d[-4:],"big",signed=True) == 4-len(d):
                    valid.add(raw)
            except zlib.error:
                pass
if len(valid) != 1:
    p.error("expected exactly one valid IPBZ payload")
out = a.o or a.image.with_suffix(".ipbz")
with out.open("xb") as f:
    f.write(valid.pop())
print(out)
