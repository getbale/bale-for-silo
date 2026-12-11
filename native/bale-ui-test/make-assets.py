#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=11"]
# ///
"""Writes the test app's logos and pictures: gradients with a shape and a number, at the sizes the server sends.

    uv run make-assets.py <Assets folder>
"""

import colorsys
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROWS, CARDS = 6, 20
LOGOS = {
    "Square44x44Logo.png": (44, 44),
    "Square150x150Logo.png": (150, 150),
    "Wide310x150Logo.png": (310, 150),
    "StoreLogo.png": (50, 50),
    "SplashScreen.png": (620, 300),
}


def color(hue: float, saturation: float, value: float) -> tuple[int, int, int]:
    red, green, blue = colorsys.hsv_to_rgb(hue % 1, saturation, value)
    return round(red * 255), round(green * 255), round(blue * 255)


def picture(size: tuple[int, int], n: int, label: str) -> Image.Image:
    """Distinct per `n`: the golden ratio keeps neighbours' hues apart."""
    hue = n * 0.618034
    ramp = Image.linear_gradient("L").rotate(30 + n * 47 % 360).crop((38, 38, 218, 218)).resize(size)
    top, bottom = color(hue, 0.55, 0.85), color(hue + 0.12, 0.75, 0.25)
    bands = [ramp.point([a + (b - a) * i // 255 for i in range(256)]) for a, b in zip(top, bottom)]
    image = Image.merge("RGB", bands)
    draw = ImageDraw.Draw(image)
    width, height = size
    for i in range(3):
        radius = height * (0.12 + 0.07 * ((n + i) % 4))
        x, y = width * ((n * 37 + i * 41) % 100) / 100, height * ((n * 53 + i * 29) % 100) / 100
        draw.ellipse((x - radius, y - radius, x + radius, y + radius), fill=color(hue + 0.3 + i * 0.1, 0.5, 0.6))
    font = ImageFont.load_default(size=height // 5)
    draw.text((width / 2, height / 2), label, font=font, fill="white", anchor="mm")
    return image


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    assets = Path(sys.argv[1])
    pictures = assets / "Pictures"
    pictures.mkdir(parents=True, exist_ok=True)
    for name, (width, height) in LOGOS.items():
        image = Image.new("RGB", (width, height), "black")
        side = min(width, height) // 3
        left, top = (width - side) // 2, (height - side) // 2
        ImageDraw.Draw(image).rounded_rectangle((left, top, left + side, top + side), side // 6, fill="white")
        image.save(assets / name)
    for row in range(ROWS):
        for card in range(CARDS):
            n = row * CARDS + card
            size = (640, 360) if row == 0 else (400, 600)
            picture(size, n, str(n + 1)).save(pictures / f"p{row}_{card}.jpg", quality=85)
            picture((1920, 1080), n, str(n + 1)).save(pictures / f"b{row}_{card}.jpg", quality=85)
    return 0


if __name__ == "__main__":
    sys.exit(main())
