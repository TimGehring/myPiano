#!/usr/bin/env python3
"""Packt PNG-Dateien zu einer Windows-.ico (PNG-Einträge, ab Windows Vista erlaubt).

    scripts/pack-ico.py ziel.ico 16.png 32.png 48.png 256.png

Nur Standardbibliothek. Größe aus dem PNG-Kopf (IHDR); 256 wird im Verzeichnis als 0 notiert.
"""
import struct
import sys


def png_size(data: bytes) -> tuple[int, int]:
    if data[:8] != b"\x89PNG\r\n\x1a\n" or data[12:16] != b"IHDR":
        raise SystemExit("kein PNG")
    return struct.unpack(">II", data[16:24])


def main() -> None:
    out, *pngs = sys.argv[1:]
    images = [open(p, "rb").read() for p in pngs]
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    entries, blobs = b"", b""
    for data in images:
        w, h = png_size(data)
        if w > 256 or h > 256:
            raise SystemExit(f"zu groß für .ico: {w}x{h}")
        entries += struct.pack("<BBBBHHII", w % 256, h % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
        blobs += data
    with open(out, "wb") as f:
        f.write(header + entries + blobs)


if __name__ == "__main__":
    main()
