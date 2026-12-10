"""Writes a minimal HDMV PGS (.sup) stream: one empty epoch-start display set (presentation composition with
no objects, then END) at each given time in milliseconds. Synthetic, for the demux fixtures (gen.sh).

usage: supgen.py out.sup width height ms [ms ...]
"""
import struct
import sys


def segment(pts90k, kind, body):
    return b"PG" + struct.pack(">IIBH", pts90k, pts90k, kind, len(body)) + body


def display_set(ms, width, height, number):
    pts = ms * 90
    # width, height, frame rate 0x10, composition number, state 0x80 (epoch start), no palette update,
    # palette id 0, no objects.
    pcs = struct.pack(">HHBHBBBB", width, height, 0x10, number, 0x80, 0, 0, 0)
    return segment(pts, 0x16, pcs) + segment(pts, 0x80, b"")


def main():
    out, width, height = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
    data = b"".join(display_set(int(ms), width, height, i) for i, ms in enumerate(sys.argv[4:]))
    with open(out, "wb") as f:
        f.write(data)


main()
