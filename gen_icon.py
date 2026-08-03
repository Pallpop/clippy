"""Generate a 1024x1024 app icon: rounded gradient square with a clipboard glyph."""
from PIL import Image, ImageDraw, ImageFilter

SIZE = 1024
img = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
d = ImageDraw.Draw(img)

# Rounded-square background with a vertical gradient (indigo -> violet)
RADIUS = 220
mask = Image.new("L", (SIZE, SIZE), 0)
dm = ImageDraw.Draw(mask)
dm.rounded_rectangle([0, 0, SIZE, SIZE], radius=RADIUS, fill=255)

grad = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
dg = ImageDraw.Draw(grad)
top = (94, 84, 164, 255)      # #5E54A4
bottom = (139, 92, 246, 255)  # #8B5CF6
for y in range(SIZE):
    t = y / SIZE
    r = int(top[0] + (bottom[0] - top[0]) * t)
    g = int(top[1] + (bottom[1] - top[1]) * t)
    b = int(top[2] + (bottom[2] - top[2]) * t)
    dg.line([(0, y), (SIZE, y)], fill=(r, g, b, 255))
img = Image.composite(grad, img, mask)

# Clipboard body
cx, cy, cw, ch = 330, 250, 364, 520
body = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
db = ImageDraw.Draw(body)
db.rounded_rectangle([cx, cy, cx + cw, cy + ch], radius=56, fill=(255, 255, 255, 255))
# Clip tab at top
tab_top, tab_w, tab_h = cy - 10, 150, 60
db.rounded_rectangle(
    [cx + cw // 2 - tab_w // 2, tab_top, cx + cw // 2 + tab_w // 2, tab_top + tab_h],
    radius=30,
    fill=(255, 255, 255, 255),
)
img = Image.alpha_composite(img, body)

# Lines (content)
d2 = ImageDraw.Draw(img)
line_color = (109, 99, 197, 255)
for i, (lx, lw) in enumerate([(400, 224), (420, 184), (420, 184)]):
    y = cy + 120 + i * 110
    d2.rounded_rectangle([lx, y, lx + lw, y + 42], radius=21, fill=line_color)

img.save("/Users/eggenf/Code/clippy/app-icon.png")
print("icon written")
