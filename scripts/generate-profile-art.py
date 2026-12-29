#!/usr/bin/env python3
"""Pre-render the official radial avatar fills without a UWP shader.

Source in Silo-Server/silo-android: android-shared/src/androidMain/kotlin/org/siloserver/silo/common/ui/marquee/
MarqueeProfileAvatar.kt. Only the Python standard library is needed. Run with --check to detect stale assets.
"""

import argparse
import math
import re
import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "assets/app"


def lerp(a, b, t):
    return a + (b - a) * t


def byte(value):
    return max(0, min(255, int(value * 255 + 0.5)))


def rgb(argb):
    return tuple(((argb >> shift) & 255) / 255 for shift in (16, 8, 0))


def half(value):
    # Compose Color stores Oklab components as IEEE half floats.
    return struct.unpack("e", struct.pack("e", value))[0]


def oklab(color):
    linear = tuple(c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in color)
    r, g, b = linear
    l = math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
    m = math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
    s = math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
    return tuple(
        half(c)
        for c in (
            0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
            1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
            0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
        )
    )


def srgb(color):
    lightness, a, b = color
    l = (lightness + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m = (lightness - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s = (lightness - 0.0894841775 * a - 1.2914855480 * b) ** 3
    linear = (
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    )
    return tuple(byte(12.92 * c if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055) / 255 for c in linear)


def color_lerp(start, end, amount):
    # androidx.compose.ui.graphics.Color.lerp works in Oklab, NOT sRGB. Using
    # ordinary RGB multiplication for dimmed() makes the brand light far too bright.
    return srgb(tuple(half(lerp(a, b, amount)) for a, b in zip(oklab(start), oklab(end))))


def png(width, height, pixels):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    stride = width * 3
    rows = b"".join(b"\0" + pixels[y * stride : (y + 1) * stride] for y in range(height))
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
        + chunk(b"sRGB", b"\0")
        + chunk(b"IDAT", zlib.compress(rows, 9))
        + chunk(b"IEND", b"")
    )


def avatar(argb):
    size = 256  # 110dp at 2x Xbox output, including the 1.12 focus lift.
    tint = rgb(argb)
    stops = (color_lerp(tint, (1, 1, 1), 0.35), tint, color_lerp(tint, (0, 0, 0), 0.45))
    pixels = bytearray()
    for y in range(size):
        for x in range(size):
            # MarqueeProfileAvatar.kt: center (0.30w, 0.25h), radius 0.80w,
            # three equally spaced radial stops, clamped beyond the radius.
            distance = min(1, math.hypot((x + 0.5) / size - 0.3, (y + 0.5) / size - 0.25) / 0.8)
            index = min(1, int(distance * 2))
            amount = distance * 2 - index
            pixels.extend(byte(lerp(a, b, amount)) for a, b in zip(stops[index], stops[index + 1]))
    return png(size, size, pixels)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="compare with committed PNGs without writing")
    args = parser.parse_args()
    # The app looks for a picture by the name of its tint: its own palette says which there are.
    source = (ROOT / "native/bale-core/src/avatar_presets.rs").read_text(encoding="utf-8")
    palette = source.partition("const TILE_PALETTE: [u32; 8] = [")[2].partition("]")[0]
    colors = [int(value.replace("_", ""), 16) for value in re.findall(r"0xFF[0-9A-F_]{7}\b", palette)]
    if len(colors) != 8:
        raise SystemExit("Expected eight colors in TILE_PALETTE of avatar_presets.rs")
    assets = {f"ProfileAvatar-{color:08X}.png": avatar(color) for color in colors}
    stale = []
    for name, data in assets.items():
        path = ASSETS / name
        if args.check:
            if not path.exists() or path.read_bytes() != data:
                stale.append(str(path))
        else:
            path.write_bytes(data)
    if stale:
        raise SystemExit("Stale profile artwork: " + ", ".join(stale))
    print(f"{'Checked' if args.check else 'Generated'} {len(assets)} profile artwork assets")


if __name__ == "__main__":
    main()
