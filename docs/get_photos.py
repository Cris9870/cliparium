"""Downloads the real photos of the README pictures (needs Pillow):

  python docs/get_photos.py <empty folder>

They are Unsplash photos, served by Lorem Picsum. The originals are not in the
repository; docs/images/CREDITS.md, which this writes, names who took them.
"""
import io
import json
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.request import Request, urlopen

from PIL import Image

# In the order they are seen, from the newest copy.
PHOTOS = [63, 164, 102, 49, 42, 195, 201, 76, 106, 199, 26, 75, 167, 124, 24, 152, 57, 174, 171, 158, 191, 182, 142, 77,
          40, 200, 82, 189, 193, 29, 60, 17, 128, 134, 84, 163]
SIZES = [(1600, 1067), (1920, 1080), (1200, 800), (1080, 1350), (1440, 960)]

out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)


def get(path):
    with urlopen(Request(f"https://picsum.photos/{path}", headers={"User-Agent": "readme-pictures"}), timeout=60) as r:
        return r.read()


def photo(item):
    i, id = item
    width, height = SIZES[i % len(SIZES)]
    Image.open(io.BytesIO(get(f"id/{id}/{width}/{height}"))).convert("RGB").save(out / f"{i:02}.png", compress_level=1)
    return json.loads(get(f"id/{id}/info"))


with ThreadPoolExecutor(6) as pool:
    infos = list(pool.map(photo, enumerate(PHOTOS)))
lines = sorted({f"- [{info['author']}]({info['url']})" for info in infos}, key=str.lower)
text = "# Photo credits\n\nThe photos in the screenshots are from [Unsplash](https://unsplash.com/license), by:\n\n"
(Path(__file__).parent / "images" / "CREDITS.md").write_text(text + "\n".join(lines) + "\n", encoding="utf-8", newline="\n")
print(len(infos), "photos")
