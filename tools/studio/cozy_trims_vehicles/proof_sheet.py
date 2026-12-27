"""Arrange actual Blender CPU A/B images without repainting them, plus actual base-color rows.
Usage: python -B tools/studio/cozy_trims_vehicles/proof_sheet.py <render-output-dir>
"""
from pathlib import Path
import sys
from PIL import Image,ImageDraw,ImageFont
R=Path(__file__).resolve().parents[3];src=Path(sys.argv[1])
new=R/"assets/studio/cozy/trims/vehicles";old=R/"assets/materials/trims/vehicles"
out=R/"docs/studio/cozy/trims-vehicles";out.mkdir(parents=True,exist_ok=True)
def font(size,bold=False):
    for path in [Path("C:/Windows/Fonts")/("segoeuib.ttf" if bold else "segoeui.ttf"),
                 Path("/usr/share/fonts/truetype/dejavu")/("DejaVuSans-Bold.ttf" if bold else "DejaVuSans.ttf")]:
        if path.exists():return ImageFont.truetype(str(path),size)
    return ImageFont.load_default(size=size)
sheet=Image.new("RGB",(1312,1060),"#fff1cf");d=ImageDraw.Draw(sheet)
ink="#173d42";thin="#486662";mint="#d5e8d9";orange="#f5b272"
d.rectangle((0,0,1312,95),fill=ink)
d.text((24,9),"WERKSTATTARCHIV   /   FELDNOTIZ  02",font=font(16,True),fill=orange)
d.text((24,33),"Feldemaille: der Geländewagen",font=font(37,True),fill="#fff1cf")
d.text((24,100),"Dieselbe Kamera, Beleuchtung und Geometrie. Rechts: neue PBR-Trims + optionaler Außenlack.",font=font(19),fill=ink)
d.rectangle((24,144,645,176),fill="#c9d4c9");d.rectangle((666,144,1287,176),fill=orange)
d.text((36,147),"01  /  Frostline • Original",font=font(19,True),fill=ink)
d.text((678,147),"02  /  Feldemaille • Materialvariante",font=font(19,True),fill=ink)
def frm(name,x,y,w,h):
    im=Image.open(src/(name+".png")).convert("RGB")
    sheet.paste(im.resize((w,h),Image.Resampling.LANCZOS),(x,y))
for col,pfx in enumerate(("old","field")):
    xx=24+642*col
    frm(pfx+"-outside",xx,182,622,351)
    frm(pfx+"-detail",xx,561,307,173);frm(pfx+"-cabin",xx+315,561,307,173)
    for dx,t in ((0,"Karosseriefalz / Kühlung"),(315,"Cockpit / Instrumententräger")):
        d.text((xx+dx+2,536),t,font=font(15,True),fill=thin)
d.text((24,744),"Vier Materialregister",font=font(24,True),fill=ink)
d.text((300,751),"Original → Feldemaille   •   Originaltexturen ohne Renderlicht, identischer Ausschnitt.",font=font(16),fill=thin)
for i,title in enumerate(["EPDM-Dichtlippe","Kabinengewebe","Gestanztes Kühlgitter","Gerollte Blechkante"]):
    xx=24+(i%2)*642;yy=783+(i//2)*115
    d.text((xx,yy),("%02d"%(i+1))+"   "+title,font=font(17,True),fill=ink)
    for ci,folder in enumerate((old,new)):
        a=Image.open(folder/"base_color.png").convert("RGB");tile=a.crop((0,i*128+16,320,i*128+112))
        sheet.paste(tile.resize((307,80),Image.Resampling.LANCZOS),(xx+315*ci,yy+26))
d.line((24,1016,1287,1016),fill="#bcc8b6",width=1)
d.text((24,1024),"Materialstudie  /  Original-GLB nur gelesen  /  Blender 5.2 • Cycles CPU  /  keine Behauptung einer produktiven Bevy-Integration",font=font(15),fill=thin)
sheet.save(out/"Feldemaille-Fahrzeug-Vergleich.jpg",quality=92,optimize=True,subsampling=0)
