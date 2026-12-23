"""從立繪裁出圓形圖示：python tools/icon.py"""
from PIL import Image, ImageDraw

SIZE, R, CENTER = 256, 165, (365, 150)
face = Image.open("assets/chara/gemini.webp").convert("RGBA")
box = (CENTER[0] - R, CENTER[1] - R, CENTER[0] + R, CENTER[1] + R)
face = face.crop(box).resize((SIZE * 4, SIZE * 4), Image.LANCZOS)
mask = Image.new("L", face.size, 0)
ImageDraw.Draw(mask).ellipse((8, 8, SIZE * 4 - 8, SIZE * 4 - 8), fill=255)
plate = Image.new("RGBA", face.size, (44, 34, 84, 255))
plate.alpha_composite(face)
plate.putalpha(mask)
icon = plate.resize((SIZE, SIZE), Image.LANCZOS)
icon.resize((64, 64), Image.LANCZOS).save("assets/icon.png")
icon.save("assets/icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (256, 256)])
