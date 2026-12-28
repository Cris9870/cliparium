"""Puts together the pictures of the README (needs Pillow). From PowerShell:

  python docs/get_photos.py <photos>
  cargo run --release --example seed -- <empty folder> 320 <photos>

and then, for each language (en, es):

  cargo run --release --example shots -- <that folder> <pictures>/en 2 en readme
  $env:CLIPARIUM_LANG = "en"; $env:CLIPARIUM_SHOT = "<pictures>/en/settings.png"
  cargo test settings_picture -- --ignored

  python docs/make_images.py <pictures>
"""
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

PICTURES = Path(sys.argv[1])
ROOT = Path(__file__).parent.parent
IMAGES = Path(__file__).parent / "images"
# Both change with the language, at the end.
SHOTS = OUT = None
INK, PAPER = "#23222b", "#f4f1ea"


def font(size, weight=700):
    return ImageFont.truetype(str(ROOT / "fonts" / f"onest-{weight}.ttf"), size)


def window(name, width=None, radius=16):
    """A picture of the window with its rounded corners."""
    image = Image.open(SHOTS / f"{name}.png").convert("RGB")
    if width:
        image = image.resize((width, round(image.height * width / image.width)), Image.LANCZOS)
    mask = Image.new("L", (image.width * 4, image.height * 4))
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, mask.width - 1, mask.height - 1), radius * 4, fill=255)
    image.putalpha(mask.resize(image.size, Image.LANCZOS))
    return image


def place(canvas, image, x, y, blur=22, strength=90):
    shadow = Image.new("RGBA", canvas.size)
    dark = Image.new("RGBA", image.size, (20, 18, 30, 0))
    dark.putalpha(image.getchannel("A").point(lambda a: a * strength // 255))
    shadow.paste(dark, (x, y + blur // 2))
    canvas.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(blur)))
    canvas.alpha_composite(image, (x, y))


def board(width, height, color=PAPER):
    canvas = Image.new("RGBA", (width, height))
    ImageDraw.Draw(canvas).rounded_rectangle((0, 0, width - 1, height - 1), 36, fill=color)
    return canvas


def save(image, name):
    image.save(OUT / name, optimize=True)


def hero():
    canvas = board(1900, 1000)
    left, right = window("theme-noche", 520, 16), window("theme-vivo-images", 520, 16)
    middle = window("theme-original", 600, 18)
    y = (canvas.height - left.height) // 2 + 20
    place(canvas, left, 90, y)
    place(canvas, right, canvas.width - 90 - right.width, y)
    place(canvas, middle, (canvas.width - middle.width) // 2, (canvas.height - middle.height) // 2, 34, 120)
    save(canvas, "hero.png")


def themes(names):
    names = list(zip(["original", "noche", "lienzo", "vivo", "contraste", "tintes"], names))
    w, gap, top = 520, 50, 50
    h = round(1020 * w / 732)
    canvas = board(3 * w + 4 * gap, 2 * (h + 90) + top)
    draw = ImageDraw.Draw(canvas)
    for i, (id, name) in enumerate(names):
        x, y = gap + i % 3 * (w + gap), top + i // 3 * (h + 90)
        place(canvas, window(f"theme-{id}-all", w, 14), x, y, 16, 70)
        draw.text((x + w / 2, y + h + 42), name, INK, font(30), "mm")
    save(canvas, "themes.png")


def feature(name, shot):
    canvas = Image.new("RGBA", (732 + 80, 1020 + 90))
    place(canvas, window(shot, 732, 22), 40, 30, 18, 80)
    save(canvas, name)


def settings():
    image = Image.open(SHOTS / "settings.png").convert("RGB")
    # Without the frame, which Windows draws differently off screen.
    x, y = 8, 31
    image = image.crop((x, y, x + 980, y + 556))
    mask = Image.new("L", (image.width * 4, image.height * 4))
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, mask.width - 1, mask.height - 1), 48, fill=255)
    image.putalpha(mask.resize(image.size, Image.LANCZOS))
    canvas = Image.new("RGBA", (image.width + 60, image.height + 70))
    place(canvas, image, 30, 22, 14, 80)
    save(canvas, "settings.png")


def animation():
    steps = [("10", 1100), ("11", 260), ("12", 260), ("13", 800), ("20", 260), ("21", 220), ("22", 220), ("23", 1200),
             ("24", 900), ("30", 900), ("31", 900), ("32", 900), ("33", 1100), ("40", 800), ("41", 800), ("42", 800),
             ("43", 800), ("44", 1100)]
    frames = []
    for name, _ in steps:
        frame = Image.new("RGBA", (490, 660), PAPER)
        place(frame, window(f"anim-{name}", 420, 12), 35, 32, 14, 80)
        frame = frame.convert("RGB")
        palette = frame.quantize(256, kmeans=2)
        # Photos need the dots; the plain colors around them are in the palette, so they stay clean.
        frames.append(frame.quantize(palette=palette, dither=Image.Dither.FLOYDSTEINBERG))
    frames[0].save(OUT / "demo.gif", save_all=True, append_images=frames[1:], duration=[d for _, d in steps],
                   loop=0, optimize=True, disposal=1)


def button(name, title, detail):
    k = 2
    w, h = 400 * k, 76 * k
    image = Image.new("RGBA", (w, h))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((0, 0, w - 1, h - 1), 18 * k, fill="#1d5be0")
    x, y = 42 * k, h // 2
    draw.line((x, y - 15 * k, x, y + 6 * k), "white", 4 * k)
    draw.line((x - 9 * k, y - 2 * k, x, y + 7 * k, x + 9 * k, y - 2 * k), "white", 4 * k, "curve")
    draw.line((x - 13 * k, y + 16 * k, x + 13 * k, y + 16 * k), "white", 4 * k)
    draw.text((76 * k, 28 * k), title, "white", font(21 * k), "lm")
    draw.text((76 * k, 54 * k), detail, "#dbe6ff", font(13 * k, 500), "lm")
    image.save(IMAGES / name, optimize=True)


def logo():
    Image.open(ROOT / "icons" / "icon.ico").resize((256, 256)).save(IMAGES / "logo.png", optimize=True)


for language, names in {
    "en": ["Original", "Night", "Canvas", "Vivid", "Contrast", "Tints"],
    "es": ["Original", "Noche", "Lienzo", "Vivo", "Contraste", "Tintes"],
}.items():
    SHOTS, OUT = PICTURES / language, IMAGES / language
    OUT.mkdir(parents=True, exist_ok=True)
    hero()
    themes(names)
    settings()
    animation()
    for name in ["search", "months", "favorites"]:
        feature(f"{name}.png", name)
logo()
button("download-en.png", "Download for Windows", "Free · 3 MB · No administrator needed")
button("download-es.png", "Descargar para Windows", "Gratis · 3 MB · Sin permisos de administrador")
