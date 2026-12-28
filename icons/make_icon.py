"""Draws the icon of the app (needs Pillow): python icons/make_icon.py

Three drawers in the colours of the interface, on its dark ink.
"""
from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).parent
INK, COLORS = "#23222b", ["#c3dafc", "#ffe48f", "#ffd0c4"]


def draw(size):
    k = 8  # drawn larger and reduced, for smooth edges
    image = Image.new("RGBA", (size * k, size * k))
    d = ImageDraw.Draw(image)
    u = size * k / 16  # designed on a grid of 16
    d.rounded_rectangle((0, 0, 16 * u - 1, 16 * u - 1), 3.2 * u, fill=INK)
    for i, color in enumerate(COLORS):
        top = (2 + i * 4.25) * u
        d.rounded_rectangle((2 * u, top, 14 * u - 1, top + 3.5 * u - 1), 0.8 * u, fill=color)
        d.rounded_rectangle((6 * u, top + 1.25 * u, 10 * u - 1, top + 2.25 * u - 1), 0.5 * u, fill=INK)
    return image.resize((size, size), Image.LANCZOS)


sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
images = [draw(s) for s in sizes]
images[-1].save(HERE / "icon.ico", sizes=[(s, s) for s in sizes], append_images=images[:-1])
draw(32).save(HERE / "32x32.png")
