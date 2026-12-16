#!/usr/bin/env python3
"""Generate original stand-in cover art for the local mock Navidrome server.

These images are test fixtures only. They are never imported into the app.
"""
from __future__ import annotations

import math
import random
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent
OUT = ROOT / "covers"
OUT.mkdir(parents=True, exist_ok=True)

W = H = 640
SERIF = "/System/Library/Fonts/Supplemental/Georgia.ttf"
SERIF_ITALIC = "/System/Library/Fonts/Supplemental/Georgia Italic.ttf"
SANS = "/System/Library/Fonts/Supplemental/Arial.ttf"
SANS_BOLD = "/System/Library/Fonts/Supplemental/Arial Bold.ttf"

COVERS = {
    "al-1": ("Quiet Architecture", "Mina Vale", ("#e9dfc8", "#d86f45", "#1c2a25"), "arches"),
    "al-2": ("Paper Weather", "Mina Vale", ("#dfe6df", "#3f6965", "#152220"), "bands"),
    "al-3": ("Northbound", "The Long Rooms", ("#16343b", "#6ba6a1", "#e8dcc0"), "horizon"),
    "al-4": ("A Smaller Sky", "The Long Rooms", ("#dba95d", "#8b4e27", "#f0dcb2"), "sun"),
    "al-5": ("Salt & Signal", "Ivo Mar", ("#161d1c", "#f0a35f", "#8ed4c2"), "waves"),
    "al-6": ("Cornerlight", "Ivo Mar", ("#261c16", "#e9b267", "#7d4c33"), "window"),
    "al-7": ("Soft Engines", "Lumen Field", ("#1d2624", "#97b9a7", "#e6e1cf"), "orbits"),
    "al-8": ("Matinal", "Ana Pera", ("#e7d7aa", "#7e9db4", "#2b4554"), "blind"),
    "al-9": ("Fio de Luz", "Ana Pera", ("#151312", "#c6863e", "#f3dfb4"), "beam"),
    "al-10": ("Blue Hour Radio", "Sora Haze", ("#0e1e2d", "#3d6785", "#efb166"), "radio"),
}


def font(path: str, size: int) -> ImageFont.FreeTypeFont:
    return ImageFont.truetype(path, size)


def gradient(size: tuple[int, int], top: str, bottom: str) -> Image.Image:
    w, h = size
    a = Image.new("RGB", (1, 2), top)
    # Interpolate between the two colours row by row for a smooth diagonal base.
    top_rgb = Image.new("RGB", (1, 1), top).getpixel((0, 0))
    bot_rgb = Image.new("RGB", (1, 1), bottom).getpixel((0, 0))
    rows = Image.new("RGB", (1, h))
    for y in range(h):
        t = y / max(1, h - 1)
        rows.putpixel(
            (0, y),
            tuple(round(top_rgb[i] * (1 - t) + bot_rgb[i] * t) for i in range(3)),
        )
    return rows.resize((w, h), Image.Resampling.BICUBIC)


def add_grain(image: Image.Image, amount: int = 16) -> Image.Image:
    noise = Image.effect_noise((W, H), 28).convert("L")
    noise = noise.filter(ImageFilter.GaussianBlur(0.4))
    grey = Image.new("RGB", (W, H), (128, 128, 128))
    grain = Image.merge("RGB", (noise, noise, noise))
    return Image.blend(image, Image.blend(grey, grain, 0.25), 0.12)


def add_text(image: Image.Image, title: str, artist: str, dark: bool = True) -> None:
    draw = ImageDraw.Draw(image)
    ink = (20, 24, 21) if dark else (244, 239, 226)
    small = font(SANS_BOLD, 15)
    title_font = font(SERIF, 54 if len(title) < 15 else 46)
    artist_font = font(SANS, 19)
    x, y = 42, H - 156
    draw.text((x, y - 27), artist.upper(), font=small, fill=(*ink, 255))
    for index, line in enumerate(title.split("\n")):
        draw.text((x, y + index * 54), line, font=title_font, fill=ink)
    draw.line((x, H - 48, x + 46, H - 48), fill=ink, width=2)
    draw.text((x + 60, H - 58), "SHHHHIFY MOCK PRESS", font=small, fill=ink)


def cover(kind: str, name: str, artist: str, palette: tuple[str, str, str], motif: str) -> Image.Image:
    light, mid, dark = palette
    if motif == "arches":
        im = gradient((W, H), light, "#efe7d6")
        d = ImageDraw.Draw(im)
        for i, color in enumerate((mid, dark, "#c95734")):
            r = 250 - i * 42
            d.pieslice((250 - r, 80 + i * 46, 250 + r, 80 + i * 46 + r * 2), 180, 360, fill=color)
        d.rectangle((30, 460, W - 30, 470), fill=dark)
        add_text(im, name, artist, True)
    elif motif == "bands":
        im = gradient((W, H), light, "#ccd8d2")
        d = ImageDraw.Draw(im)
        for i in range(14):
            y = 40 + i * 26
            color = mid if i % 3 else "#8ab0a8"
            d.rounded_rectangle((50 + (i % 4) * 9, y, 330 - (i % 5) * 12, y + 13), 6, fill=color)
        d.ellipse((420, 110, 600, 290), fill=dark)
        d.arc((455, 145, 565, 255), 200, 520, fill=light, width=3)
        add_text(im, name, artist, True)
    elif motif == "horizon":
        im = gradient((W, H), "#102c34", "#417982")
        d = ImageDraw.Draw(im)
        d.ellipse((432, 66, 528, 162), fill="#f1d7a8")
        for i in range(9):
            y = 286 + i * 22
            d.line((0, y, W, y + 4), fill=(230, 220, 195, 70), width=1)
        d.polygon([(0, 330), (230, 286), (390, 322), (640, 290), (640, 640), (0, 640)], fill="#0d2228")
        add_text(im, name, artist, False)
    elif motif == "sun":
        im = gradient((W, H), "#dca65d", "#b8672e")
        d = ImageDraw.Draw(im)
        d.rectangle((0, 405, W, H), fill="#1e1812")
        d.ellipse((120, 145, 460, 485), fill="#f1dfb9")
        d.ellipse((185, 205, 515, 535), fill="#8d4d27")
        d.rectangle((0, 405, W, H), fill="#1e1812")
        add_text(im, name, artist, False)
    elif motif == "waves":
        im = gradient((W, H), "#121a19", "#1d2d2a")
        d = ImageDraw.Draw(im)
        for row in range(8):
            pts = []
            for x in range(0, W + 20, 20):
                y = 170 + row * 34 + math.sin(x / 52 + row * 0.7) * 26
                pts.append((x, y))
            d.line(pts, fill=(142, 212, 194, 120 - row * 7), width=2)
        d.ellipse((430, 76, 528, 174), fill="#f0a35f")
        d.rectangle((42, 86, 188, 94), fill="#e8deca")
        add_text(im, name, artist, False)
    elif motif == "window":
        im = gradient((W, H), "#2d211a", "#5c3a2a")
        d = ImageDraw.Draw(im)
        d.polygon([(0, 0), (370, 0), (200, 640), (0, 640)], fill="#e5ae66")
        d.polygon([(90, 0), (250, 0), (130, 640), (30, 640)], fill="#f2cb91")
        d.line((470, 70, 470, 430), fill="#b77749", width=14)
        d.line((390, 300, 560, 170), fill="#0f0c0a", width=20)
        add_text(im, name, artist, False)
    elif motif == "orbits":
        im = gradient((W, H), "#1d2825", "#3a5147")
        d = ImageDraw.Draw(im)
        for i, r in enumerate((250, 200, 150, 100)):
            color = ("#d7d6c3", "#9bb9a6", "#e4b16f", "#1f2f2a")[i]
            d.ellipse((330 - r, 250 - r, 330 + r, 250 + r), outline=color, width=3 if i < 3 else 0, fill=color if i == 3 else None)
        d.rectangle((0, 486, W, 492), fill="#e7dfcd")
        add_text(im, name, artist, False)
    elif motif == "blind":
        im = gradient((W, H), "#e8d7a8", "#c5cdbd")
        d = ImageDraw.Draw(im)
        d.rounded_rectangle((80, 68, 560, 380), 12, fill="#2b4a5b")
        for i in range(7):
            d.rectangle((80, 86 + i * 42, 560, 100 + i * 42), fill="#7e9daf")
        d.rectangle((80, 400, 560, 430), fill="#f4ecd8")
        add_text(im, name, artist, True)
    elif motif == "beam":
        im = gradient((W, H), "#12100f", "#2a2119")
        d = ImageDraw.Draw(im)
        d.polygon([(610, 0), (450, 0), (150, 640), (330, 640)], fill="#c6863e")
        d.polygon([(520, 0), (490, 0), (195, 640), (225, 640)], fill="#f2ddb0")
        for i in range(12):
            d.ellipse((70 + i * 31, 430 + (i % 3) * 18, 76 + i * 31, 436 + (i % 3) * 18), fill="#e4c288")
        add_text(im, name, artist, False)
    else:  # radio
        im = gradient((W, H), "#0b1927", "#19354c")
        d = ImageDraw.Draw(im)
        for x in range(38, W, 56):
            for y in range(38, 420, 56):
                d.ellipse((x, y, x + 3, y + 3), fill="#6f8fa7")
        d.ellipse((380, 80, 590, 290), fill="#efb166")
        d.ellipse((418, 118, 552, 252), fill="#132a3b")
        d.arc((440, 140, 530, 230), 160, 380, fill="#efb166", width=4)
        add_text(im, name, artist, False)
    im = add_grain(im)
    return im


def main() -> None:
    random.seed(7)
    for key, (name, artist, palette, motif) in COVERS.items():
        image = cover(key, name, artist, palette, motif)
        image.save(OUT / f"{key}.jpg", "JPEG", quality=88, optimize=True)
        print(f"wrote {OUT / f'{key}.jpg'}")


if __name__ == "__main__":
    main()
