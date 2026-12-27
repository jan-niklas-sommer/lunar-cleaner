"""Compare the same native E235 camera before/after; generate a lossless-detail contact view."""
from pathlib import Path
from PIL import Image, ImageChops, ImageDraw, ImageFont
F=Path(__file__).parent/'captures'
photos=[Image.open(p).convert("RGB") for p in sorted(F.glob("[0-9][0-9]-*.png"))]
assert len(photos)==4 and all(im.size==(1280,720) for im in photos)
font=ImageFont.load_default(size=17)
board=Image.new("RGB",(960,688),"#173d42")
pen=ImageDraw.Draw(board)
for i,(img,name) in enumerate(zip(photos,["Welt ohne HUD","Unterwegs / Auftrag","Bodenprobe / Team","Fahrzeug / Nachricht"])):
    x,y=480*(i%2),300*(i//2); board.paste(img.resize((480,270),Image.Resampling.LANCZOS),(x,y+27)); pen.text((x+10,y+3),name,font=font,fill="#fff1cf")
for x,(i,rect) in zip((10,260,540,750),[(1,(16,16,260,96)),(2,(14,620,287,700)),(3,(1071,14,1270,94)),(2,(1029,610,1233,690))]):
    board.paste(photos[i].crop(rect),(x,604))
board.save(F.parent/'Feldtasche-Ueberblick.jpg',quality=93)
for im in photos[1:]:
    d=ImageChops.difference(photos[0],im)
    r,g,b=d.split()
    mask=ImageChops.lighter(ImageChops.lighter(r,g),b).point(lambda n:255 if n>14 else 0)
    full=mask.histogram()[255]
    center=mask.crop((310,180,960,530)).histogram()[255]
    print(f"pixels changed >14: full={full} center={center} / 227500")
    assert full>4000 and center<15000
