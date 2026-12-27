"""Print layout only; screenshots are always read from native GPU output."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

root = Path(__file__).resolve().parent
font = root.parents[2] / "assets/fonts/FiraSans-Bold.ttf"
sheet = Image.new("RGB", (1184, 1095), "#193C41")
draw = ImageDraw.Draw(sheet)
large = ImageFont.truetype(str(font), 32)
small = ImageFont.truetype(str(font), 20)
draw.text((18, 12), "Eisplanet   /   Glütchens Feldbuch", font=large, fill="#FFF1CF")
draw.text((19, 57), "01     Expedition beginnen", font=small, fill="#E0AB79")
for name, pos, size in [
        ("01-feldbuch", (18, 88), (1148, 646)),
        ("02-einladung", (18, 772), (566, 318)),
        ("03-einstellungen", (600, 772), (566, 318))]:
    with Image.open(root / "captures" / f"{name}.png") as im:
        assert im.size == (1280, 720)
        sheet.paste(im.convert("RGB").resize(size, Image.Resampling.LANCZOS), pos)
draw.text((18, 740), "02     Einladung · Fehler und Fokus", font=small, fill="#FFF1CF")
draw.text((600, 740), "03     Einstellungen · Aprikosenabend", font=small, fill="#FFF1CF")
sheet.save(root / "Feldbuch-Ueberblick.jpg", quality=94, subsampling=0)
