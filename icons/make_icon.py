"""Draws the icon of the app (needs Pillow): python icons/make_icon.py

A paper clip whose wire changes color like the drawers. Every size has its own
measures, in whole pixels, so the wire stays sharp in the tray.
"""
from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).parent
PLUM, CORAL, PEACH = "#8b4a93", "#f0655f", "#fbaa6c"
SMALL_PLUM = "#a05caa"  # lighter, to be seen on a dark taskbar
# Size: thickness of the wire, gap between its turns, height.
SIZES = {16: (2, 1, 16), 20: (3, 1, 20), 24: (3, 2, 24), 32: (4, 2, 32), 40: (5, 2, 38), 48: (6, 3, 46),
         64: (8, 3, 60), 128: (15, 6, 116), 256: (30, 13, 230)}


def draw(size):
    wire, gap, height = SIZES[size]
    plum = SMALL_PLUM if size <= 24 else PLUM
    k = 16  # drawn larger and reduced, for smooth curves
    image = Image.new("RGBA", (size * k, size * k))
    d = ImageDraw.Draw(image)
    step = wire + gap
    left, top = (size - 4 * wire - 3 * gap) // 2, (size - height) // 2
    bottom = top + height
    turn = bottom - wire / 2 - 1.5 * step  # where the lower curves start
    y = lambda part: top + round(height * part)

    def box(color, x0, y0, x1, y1):
        d.rectangle((round(x0 * k), round(y0 * k), round(x1 * k) - 1, round(y1 * k) - 1), color)

    def leg(color, column, y0, y1):
        box(color, left + column * step, y0, left + column * step + wire, y1)

    def curve(color, first, last, center, down):
        x0, x1 = left + first * step, left + last * step + wire
        r = (x1 - x0) / 2
        circle = (round(x0 * k), round((center - r) * k), round(x1 * k) - 1, round((center + r) * k) - 1)
        d.arc(circle, 0 if down else 180, 180 if down else 360, color, wire * k)

    curve(PEACH, 1, 2, turn, True)
    leg(PEACH, 1, y(0.39), turn)
    leg(PEACH, 2, y(0.39), turn)
    arch = top + wire / 2 + step
    curve(CORAL, 0, 2, arch, False)
    leg(CORAL, 0, arch, y(0.59))
    leg(CORAL, 2, arch, y(0.41))
    curve(plum, 0, 3, turn, True)
    leg(plum, 0, y(0.59), turn)
    leg(plum, 3, y(0.25), turn)
    return image.resize((size, size), Image.BOX)


if __name__ == "__main__":
    images = [draw(size) for size in SIZES]
    images[-1].save(HERE / "icon.ico", sizes=[(s, s) for s in SIZES], append_images=images[:-1])
