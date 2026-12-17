"""Generate Hush's original icons: an "H" formed by rounded audio bars.

Usage: python3 scripts/gen_icons.py   (then `pnpm tauri icon src-tauri/icons/app-1024.png`)
"""
from PIL import Image, ImageDraw
import os

OUT = os.path.join(os.path.dirname(__file__), "..", "src-tauri", "icons")


def bars(draw, box, heights, color, width_ratio=0.13, gap_ratio=None):
    x0, y0, x1, y1 = box
    w = x1 - x0
    h = y1 - y0
    n = len(heights)
    bw = w * width_ratio
    gap = (w - n * bw) / (n - 1)
    cy = y0 + h / 2
    for i, r in enumerate(heights):
        bh = max(bw, h * r)
        x = x0 + i * (bw + gap)
        draw.rounded_rectangle([x, cy - bh / 2, x + bw, cy + bh / 2], radius=bw / 2, fill=color)


def tray(name, heights, dot=False, size=36):
    s = 4  # supersample
    img = Image.new("RGBA", (size * s, size * s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    pad = 5 * s
    bars(d, (pad, pad, size * s - pad, size * s - pad), heights, (0, 0, 0, 255), width_ratio=0.15)
    if dot:
        r = 3.2 * s
        cx, cy = size * s - r - 0.5 * s, r + 0.5 * s
        d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=(0, 0, 0, 255))
    img = img.resize((size, size), Image.LANCZOS)
    img.save(os.path.join(OUT, name))


def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(len(a)))


def app_icon(size=1024):
    s = 2
    S = size * s
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    # macOS icon grid: 824/1024 body with soft corner radius.
    body = int(S * 824 / 1024)
    off = (S - body) // 2
    bg = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    bd = ImageDraw.Draw(bg)
    for y in range(body):
        t = y / body
        c = lerp((46, 44, 58, 255), (26, 25, 32, 255), t)
        bd.line([(off, off + y), (off + body, off + y)], fill=c)
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle([off, off, off + body, off + body], radius=int(body * 0.225), fill=255)
    img.paste(bg, (0, 0), mask)
    # inner hairline
    ImageDraw.Draw(img).rounded_rectangle(
        [off + 2, off + 2, off + body - 2, off + body - 2], radius=int(body * 0.225), outline=(255, 255, 255, 40), width=4
    )
    # gradient bars forming an H
    heights = [0.80, 0.16, 0.21, 0.26, 0.21, 0.16, 0.80]
    layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    ld = ImageDraw.Draw(layer)
    pad = int(body * 0.24)
    bars(ld, (off + pad, off + pad, off + body - pad, off + body - pad), heights, (255, 255, 255, 255), width_ratio=0.095)
    grad = Image.new("RGBA", (S, S))
    gd = ImageDraw.Draw(grad)
    for x in range(S):
        t = x / S
        gd.line([(x, 0), (x, S)], fill=lerp((167, 139, 250, 255), (214, 139, 250, 255), t))
    img.paste(grad, (0, 0), layer)
    img = img.resize((size, size), Image.LANCZOS)
    img.save(os.path.join(OUT, "app-1024.png"))


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    tray("tray-idle.png", [0.95, 0.22, 0.22, 0.22, 0.95])
    tray("tray-recording.png", [0.95, 0.45, 0.8, 0.45, 0.95])
    app_icon()
    print("icons written to", os.path.abspath(OUT))
