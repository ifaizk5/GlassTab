"""Draws GlassTab's icon (the blue tray dot on a dark rounded tile) as a multi-size .ico."""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

SIZE = 256
BLUE = (74, 158, 255, 255)


def draw() -> Image.Image:
    image = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    canvas = ImageDraw.Draw(image)
    canvas.rounded_rectangle((8, 8, SIZE - 8, SIZE - 8), radius=56, fill=(20, 22, 30, 255))
    glow = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    ImageDraw.Draw(glow).ellipse((58, 58, SIZE - 58, SIZE - 58), fill=(74, 158, 255, 150))
    image.alpha_composite(glow.filter(ImageFilter.GaussianBlur(18)))
    canvas.ellipse((76, 76, SIZE - 76, SIZE - 76), fill=BLUE)
    return image


if __name__ == "__main__":
    out = Path(__file__).with_name("glasstab.ico")
    draw().save(out, sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
    print(f"wrote {out}")
