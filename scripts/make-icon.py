#!/usr/bin/env python3
"""Draws the emulator icon: a Minitel showing a videotex page.

Writes the PNG the window icon is loaded from, and the iconset macOS turns
into the bundle icon.

    python3 scripts/make-icon.py
"""

from pathlib import Path

from PIL import Image, ImageDraw

SIZE = 1024
ROOT = Path(__file__).resolve().parent.parent
ICON = ROOT / "minitel-emulator" / "assets" / "icon.png"
ICONSET = ROOT / "minitel-emulator" / "assets" / "icon.iconset"

CASE = (207, 200, 184, 255)
CASE_EDGE = (142, 135, 117, 255)
SCREEN = (10, 10, 12, 255)
SCREEN_EDGE = (74, 70, 64, 255)
KEY = (154, 147, 132, 255)

WHITE = (236, 236, 236, 255)
CYAN = (0, 204, 204, 255)
YELLOW = (221, 204, 0, 255)
MAGENTA = (204, 0, 204, 255)
GREEN = (0, 196, 0, 255)


def draw() -> Image.Image:
    image = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    canvas = ImageDraw.Draw(image)

    canvas.rounded_rectangle((56, 56, 968, 968), radius=168, fill=CASE, outline=CASE_EDGE, width=10)
    canvas.rounded_rectangle((144, 152, 880, 664), radius=44, fill=SCREEN, outline=SCREEN_EDGE, width=10)

    #a videotex page: a title row, body text and a coloured row, in cells of
    #the same 2 by 1 shape the Minitel gives its characters
    cell_x, cell_y = 56.0, 64.0
    left, top = 196.0, 200.0

    def cells(row: int, spans: list[tuple[int, int, tuple[int, int, int, int]]]) -> None:
        for start, length, color in spans:
            x0 = left + start * cell_x
            y0 = top + row * cell_y
            canvas.rectangle((x0, y0 + 8, x0 + length * cell_x - 12, y0 + cell_y - 20), fill=color)

    cells(0, [(0, 5, CYAN)])
    cells(1, [(0, 3, WHITE), (4, 4, WHITE)])
    cells(2, [(0, 6, WHITE), (7, 2, WHITE)])
    cells(3, [(0, 2, YELLOW), (3, 2, MAGENTA), (6, 3, GREEN)])

    #the keyboard, suggested rather than drawn key by key
    key_rows = [(728, 9), (800, 9), (872, 7)]
    for y, count in key_rows:
        width = (720 - (count - 1) * 16) / count
        x = 152 + (736 - (count * width + (count - 1) * 16)) / 2
        for _ in range(count):
            canvas.rounded_rectangle((x, y, x + width, y + 56), radius=14, fill=KEY)
            x += width + 16

    return image


def main() -> None:
    image = draw()
    ICON.parent.mkdir(parents=True, exist_ok=True)
    image.resize((256, 256), Image.LANCZOS).save(ICON)

    ICONSET.mkdir(parents=True, exist_ok=True)
    for size in (16, 32, 128, 256, 512):
        image.resize((size, size), Image.LANCZOS).save(ICONSET / f"icon_{size}x{size}.png")
        image.resize((size * 2, size * 2), Image.LANCZOS).save(
            ICONSET / f"icon_{size}x{size}@2x.png"
        )

    print(f"wrote {ICON} and {ICONSET}")


if __name__ == "__main__":
    main()
