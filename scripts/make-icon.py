"""Draws the app icon (crescent and star) and the macOS menu bar template icon."""
import math, sys
from PIL import Image, ImageDraw

def crescent(draw, cx, cy, r, fill, cut_fill, shift=0.32):
    draw.ellipse([cx - r, cy - r, cx + r, cy + r], fill=fill)
    s = r * shift
    r2 = r * 0.86
    draw.ellipse([cx - r2 + s, cy - r2 - s * 0.35, cx + r2 + s, cy + r2 - s * 0.35], fill=cut_fill)

def star(draw, cx, cy, r, fill):
    pts = []
    for i in range(10):
        a = -math.pi / 2 + i * math.pi / 5
        rr = r if i % 2 == 0 else r * 0.42
        pts.append((cx + rr * math.cos(a), cy + rr * math.sin(a)))
    draw.polygon(pts, fill=fill)

out = sys.argv[1]
S = 1024
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.rounded_rectangle([64, 64, S - 64, S - 64], radius=200, fill=(14, 92, 74, 255))
bg = (14, 92, 74, 255)
crescent(d, 470, 530, 300, (245, 236, 210, 255), bg)
star(d, 690, 400, 95, (245, 236, 210, 255))
img.save(f"{out}/app-icon.png")

# Menu bar template: black on transparent, 44px (shown at 22pt)
T = 44 * 8
t = Image.new("RGBA", (T, T), (0, 0, 0, 0))
dt = ImageDraw.Draw(t)
crescent(dt, T * 0.44, T * 0.52, T * 0.36, (0, 0, 0, 255), (0, 0, 0, 0))
star(dt, T * 0.72, T * 0.36, T * 0.12, (0, 0, 0, 255))
t = t.resize((44, 44), Image.LANCZOS)
t.save(f"{out}/tray-template.png")
