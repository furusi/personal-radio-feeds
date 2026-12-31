#!/usr/bin/env python3
"""番組ごとのカバー画像（1400x1400 PNG）を生成する。

公式の画像はコピーせず、番組名の文字だけの自作画像を使う。
Pillow が必要: pip install pillow
"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

from generate import SHOWS

ROOT = Path(__file__).resolve().parent
OUT = ROOT / "docs" / "feeds"
SIZE = 1400
COLORS = {
    "tokumei": (38, 38, 46),
    "onsei-hoso": (84, 62, 110),
    "mongol-night-fever": (122, 52, 84),
    "omocoro-watch": (36, 84, 110),
    "ariccha-ari": (150, 96, 40),
    "kamamiku": (52, 104, 72),
}
FONT_CANDIDATES = [
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc",
    "/usr/share/fonts/opentype/noto/NotoSerifCJK-Bold.ttc",
    "/System/Library/Fonts/ヒラギノ角ゴシック W6.ttc",
]


def load_font(size: int) -> ImageFont.FreeTypeFont:
    for path in FONT_CANDIDATES:
        if Path(path).exists():
            return ImageFont.truetype(path, size)
    return ImageFont.load_default(size)


def wrap(draw: ImageDraw.ImageDraw, text: str, font, max_width: int) -> list[str]:
    lines, current = [], ""
    for ch in text:
        if draw.textlength(current + ch, font=font) > max_width and current:
            lines.append(current)
            current = ch
        else:
            current += ch
    if current:
        lines.append(current)
    return lines


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    for show in SHOWS:
        img = Image.new("RGB", (SIZE, SIZE), COLORS.get(show["slug"], (60, 60, 60)))
        draw = ImageDraw.Draw(img)
        title_font = load_font(150)
        lines = wrap(draw, show["title"], title_font, SIZE - 240)
        line_height = 190
        y = (SIZE - line_height * len(lines)) // 2 - 60
        for line in lines:
            w = draw.textlength(line, font=title_font)
            draw.text(((SIZE - w) / 2, y), line, font=title_font, fill=(255, 255, 255))
            y += line_height
        small = load_font(56)
        label = "非公式・個人利用"
        w = draw.textlength(label, font=small)
        draw.text(((SIZE - w) / 2, SIZE - 220), label, font=small, fill=(255, 255, 255))
        out = OUT / f"{show['slug']}.png"
        img.save(out)
        print(out)


if __name__ == "__main__":
    main()
