"""Draws the Flamegrapher icon (stacked flame-graph bars) with the stdlib only.

Writes assets/icon.png (256px), assets/icon.ico (16-256px, PNG entries),
assets/icon.icns (macOS) and assets/icon_rgba64.bin (raw 64x64 RGBA for the
window icon). Run: python installer/make_icon.py
"""

import os
import struct
import zlib

ROWS = [  # (x0, x1) of bars per row, bottom row first, in a 16-unit grid
    [(1, 15)],
    [(1, 9), (9.5, 15)],
    [(1.5, 6), (6.5, 9), (10, 14)],
    [(2, 5), (6.5, 8.5), (10.5, 13)],
    [(2.5, 4.5), (11, 12.5)],
]
COLORS = [(240, 72, 60), (250, 140, 40), (253, 190, 47), (244, 214, 80), (255, 236, 140)]


def draw(size):
    px = bytearray(size * size * 4)
    u = size / 16.0
    bar_h = 2.3 * u
    gap = max(1, int(0.35 * u))
    for r, bars in enumerate(ROWS):
        y1 = size - (1.2 * u) - r * (bar_h + gap)
        y0 = y1 - bar_h
        for (a, b) in bars:
            x0, x1 = a * u, b * u
            rad = max(1.0, 0.45 * u)
            for y in range(max(0, int(y0)), min(size, int(y1 + 1))):
                for x in range(max(0, int(x0)), min(size, int(x1 + 1))):
                    # coverage with rounded corners (cheap 4x4 supersampling)
                    cov = 0
                    for sy in range(4):
                        for sx in range(4):
                            fx, fy = x + (sx + 0.5) / 4, y + (sy + 0.5) / 4
                            if not (x0 <= fx <= x1 and y0 <= fy <= y1):
                                continue
                            cx = min(max(fx, x0 + rad), x1 - rad)
                            cy = min(max(fy, y0 + rad), y1 - rad)
                            if (fx - cx) ** 2 + (fy - cy) ** 2 <= rad * rad:
                                cov += 1
                    if cov:
                        i = (y * size + x) * 4
                        a_ = int(255 * cov / 16)
                        if a_ > px[i + 3]:
                            px[i:i + 4] = bytes((*COLORS[r], a_))
    return bytes(px)


def png(size, rgba):
    raw = b"".join(b"\x00" + rgba[y * size * 4:(y + 1) * size * 4] for y in range(size))

    def chunk(t, d):
        c = struct.pack(">I", len(d)) + t + d
        return c + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)

    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def main():
    out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets")
    os.makedirs(out, exist_ok=True)
    pngs = {s: png(s, draw(s)) for s in (16, 32, 48, 64, 128, 256, 512)}
    with open(os.path.join(out, "icon.png"), "wb") as f:
        f.write(pngs[256])
    ico_sizes = [16, 32, 48, 64, 128, 256]
    head = struct.pack("<HHH", 0, 1, len(ico_sizes))
    offset = 6 + 16 * len(ico_sizes)
    entries, blobs = b"", b""
    for s in ico_sizes:
        d = pngs[s]
        entries += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(d), offset + len(blobs))
        blobs += d
    with open(os.path.join(out, "icon.ico"), "wb") as f:
        f.write(head + entries + blobs)
    icns = b""
    for t, s in ((b"icp4", 16), (b"icp5", 32), (b"icp6", 64), (b"ic07", 128), (b"ic08", 256), (b"ic09", 512)):
        icns += t + struct.pack(">I", 8 + len(pngs[s])) + pngs[s]
    with open(os.path.join(out, "icon.icns"), "wb") as f:
        f.write(b"icns" + struct.pack(">I", 8 + len(icns)) + icns)
    with open(os.path.join(out, "icon_rgba64.bin"), "wb") as f:
        f.write(draw(64))


if __name__ == "__main__":
    main()
