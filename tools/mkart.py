"""Draws the station's tile the plugin ships with (256 x 256, nobody's logo): a green disc with level bars.

  python mkart.py        writes plugin/assets/stream.png

Your own tile: any square PNG or JPEG, named in the settings file (`spotify_logo = ...`).
"""
from pathlib import Path
from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent.parent / "plugin" / "assets"
BIG = 1024  # drawn large and scaled down, for smooth edges


def ground(top, bottom):
    image = Image.new("RGB", (BIG, BIG))
    draw = ImageDraw.Draw(image)
    for y in range(BIG):
        mix = y / (BIG - 1)
        draw.line([(0, y), (BIG, y)], fill=tuple(round(a + (b - a) * mix) for a, b in zip(top, bottom)))
    return image, draw




def levels():
    image, draw = ground((26, 26, 26), (8, 8, 8))
    draw.ellipse([152, 152, 872, 872], fill=(30, 215, 96))
    for x, top in ((352, 400), (468, 300), (584, 440)):
        draw.rounded_rectangle([x, top, x + 76, 1024 - top], radius=38, fill=(14, 14, 14))
    return image


levels().resize((256, 256), Image.LANCZOS).save(OUT / "stream.png", optimize=True)
print(OUT / "stream.png")
