"""Split the MADLIONS keyboard renders into an unlit base and a light mask.

The black render has shine-through caps lit red; the white render is lit blue.
The coloured light (lines, legends, glow between keys) becomes a grey mask, and
the base gets that colour removed, so the GUI can relight each key in any colour:
    pixel = base + key_colour * mask

    python tools/make_light_mask.py
writes assets/mad60-he-v2-{black,white}-{base,light}.png
"""
from pathlib import Path

from PIL import Image

ASSETS = Path(__file__).resolve().parent.parent / "assets"


def split(name: str, light_channel: int, gain: float) -> None:
    im = Image.open(ASSETS / f"mad60-he-v2-{name}.png").convert("RGBA")
    w, h = im.size
    src = im.load()
    base = Image.new("RGBA", (w, h))
    mask = Image.new("L", (w, h))
    b, m = base.load(), mask.load()
    others = [c for c in range(3) if c != light_channel]
    for y in range(h):
        for x in range(w):
            p = src[x, y]
            rest = max(p[others[0]], p[others[1]])
            excess = max(0, p[light_channel] - rest)
            m[x, y] = min(255, int(excess * gain * p[3] / 255))
            q = list(p)  # keeps the alpha (rounded case corners)
            q[light_channel] = rest  # remove the tint: what the cap looks like unlit
            b[x, y] = tuple(q)
    base.save(ASSETS / f"mad60-he-v2-{name}-base.png")
    mask.save(ASSETS / f"mad60-he-v2-{name}-light.png")
    print(name, "done")


if __name__ == "__main__":
    split("black", 0, 1.6)  # red light
    split("white", 2, 3.0)  # blue light
