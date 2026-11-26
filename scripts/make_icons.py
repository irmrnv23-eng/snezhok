#!/usr/bin/env python3
"""Generate Snezhok icons (a snowflake) with PIL, no assets needed.

Writes:
  assets_backup/snezhok-icons/icon.ico   (16..256 px, embedded into the exe)
  assets_backup/snezhok-icons/preview.png (128 px, for README)
and mirrors them into crates/snow-app/icons/.
"""
from __future__ import annotations

import math
import os

from PIL import Image, ImageDraw, ImageFilter

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# Keep the master copies outside download/ — resilient to sandbox sync quirks.
BACKUP = os.path.abspath(os.path.join(ROOT, "..", "..", "assets_backup", "snezhok-icons"))
DEST = os.path.join(ROOT, "crates", "snow-app", "icons")


def snowflake(size: int) -> Image.Image:
    ss = 4  # supersample for crisp edges
    S = size * ss
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    c = S / 2
    r = S * 0.44

    # Segments: 6 arms with branch pairs + faint hexagonal plate.
    segs = []
    for i in range(6):
        a = i * math.tau / 6 + (size % 3) * 0.02
        dx, dy = math.cos(a), math.sin(a)
        r0, r1 = r * 0.13, r * 0.84
        segs.append((c + dx * r0, c + dy * r0, c + dx * r1, c + dy * r1))
        for t in (0.42, 0.68):
            bx, by = c + dx * r1 * t, c + dy * r1 * t
            bl = r1 * 0.26 * (1.15 - t)
            for s in (-1, 1):
                ba = a + s * 1.05
                segs.append((bx, by, bx + math.cos(ba) * bl, by + math.sin(ba) * bl))
    hex_r = r * 0.3
    for i in range(6):
        a0, a1 = i * math.tau / 6, (i + 1) * math.tau / 6
        segs.append((c + math.cos(a0) * hex_r, c + math.sin(a0) * hex_r,
                     c + math.cos(a1) * hex_r, c + math.sin(a1) * hex_r))

    w_main = max(2, S * 0.055)
    w_hex = max(1, S * 0.03)

    # Soft ice-blue glow behind the crisp white arms.
    glow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    gdraw = ImageDraw.Draw(glow)
    for seg in segs:
        gdraw.line(seg, fill=(150, 205, 255, 160), width=int(w_main * 2.1))
    glow = glow.filter(ImageFilter.GaussianBlur(S * 0.035))
    img.alpha_composite(glow)

    draw = ImageDraw.Draw(img)
    for seg in segs[:36]:  # arms and branches
        draw.line(seg, fill=(255, 255, 255, 255), width=int(w_main))
        # round caps
        for pt in (seg[:2], seg[2:]):
            rr = w_main / 2
            draw.ellipse([pt[0] - rr, pt[1] - rr, pt[0] + rr, pt[1] + rr],
                         fill=(255, 255, 255, 255))
    draw.polygon([(c + math.cos(i * math.tau / 6) * hex_r,
                   c + math.sin(i * math.tau / 6) * hex_r) for i in range(6)],
                 outline=(235, 248, 255, 220), width=int(w_hex))
    # centre dot
    rr = S * 0.045
    draw.ellipse([c - rr, c - rr, c + rr, c + rr], fill=(255, 255, 255, 255))

    return img.resize((size, size), Image.LANCZOS)


def main() -> None:
    os.makedirs(BACKUP, exist_ok=True)
    os.makedirs(DEST, exist_ok=True)

    base = snowflake(256)
    ico_path = os.path.join(BACKUP, "icon.ico")
    base.save(ico_path, format="ICO",
              sizes=[(16, 16), (24, 24), (32, 32), (48, 48),
                     (64, 64), (128, 128), (256, 256)])
    base.resize((128, 128), Image.LANCZOS).save(
        os.path.join(BACKUP, "preview.png"))

    for name in ("icon.ico", "preview.png"):
        with open(os.path.join(BACKUP, name), "rb") as src, \
                open(os.path.join(DEST, name), "wb") as dst:
            dst.write(src.read())
    print("icons written:", sorted(os.listdir(BACKUP)))


if __name__ == "__main__":
    main()
