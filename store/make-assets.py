"""Make the MSIX tile images from the app icon. Usage: python make-assets.py icon.png outdir"""
import sys, os
from PIL import Image

src, out = sys.argv[1], sys.argv[2]
os.makedirs(out, exist_ok=True)
icon = Image.open(src).convert("RGBA")

def square(name, size, pad=0.0):
    canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    inner = round(size * (1 - 2 * pad))
    canvas.paste(icon.resize((inner, inner), Image.LANCZOS), ((size - inner) // 2,) * 2)
    canvas.save(os.path.join(out, name))

square("Square44x44Logo.png", 44)
square("Square44x44Logo.targetsize-44_altform-unplated.png", 44)
square("Square150x150Logo.png", 150, 0.15)
square("StoreLogo.png", 50)
wide = Image.new("RGBA", (310, 150), (0, 0, 0, 0))
wide.paste(icon.resize((110, 110), Image.LANCZOS), (100, 20))
wide.save(os.path.join(out, "Wide310x150Logo.png"))
