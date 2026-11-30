#!/usr/bin/env python3
"""Minimal PPM (P3) -> PNG converter so the simulator's frame dump is viewable.

    python3 tools/ppm2png.py sim/frame.ppm sim/frame.png
"""
import struct
import sys
import zlib


def chunk(tag, payload):
    return (struct.pack(">I", len(payload)) + tag + payload +
            struct.pack(">I", zlib.crc32(tag + payload) & 0xFFFFFFFF))


def main(src, dst):
    data = open(src, "rb").read()
    head = data.split(b"\n", 3)
    assert head[0].strip() == b"P3", "only plain PPM (P3) is supported"
    w, h = map(int, head[1].split())
    vals = list(map(int, head[3].split()))
    assert len(vals) == w * h * 3, f"expected {w*h*3} samples, got {len(vals)}"
    raw = bytearray()
    for y in range(h):
        raw.append(0)                                 # filter type 0
        raw.extend(bytearray(vals[y * w * 3:(y + 1) * w * 3]))
    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    png += chunk(b"IEND", b"")
    open(dst, "wb").write(png)
    print(f"{w}x{h} -> {dst} ({len(png)} bytes)")


if __name__ == "__main__":
    main(*(sys.argv[1:3] or ["frame.ppm", "frame.png"]))
