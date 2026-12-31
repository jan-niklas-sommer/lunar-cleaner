#!/usr/bin/env python3
# Static source/layout study, never a native screenshot or purchase proof.
from pathlib import Path
import tomllib
from PIL import Image,ImageDraw,ImageFont
ROOT=Path(__file__).resolve().parents[4]
HERE=Path(__file__).parent
A=ROOT/'assets'
F=A/'ui/alw/foundation'; I=A/'studio/cozy/icons/equipment/raster'
INK='#18383F';BODY='#365551';CREAM='#FFF1D6';WARM='#F8B85A';MUTED='#BCD9D8'
def font(size,bold=False): return ImageFont.truetype(str(A/'fonts'/('FiraSans-Bold.ttf' if bold else 'FiraSans-Regular.ttf')),size)
def words(s,w,d,f):
    out=[]
    for paragraph in s.split('\n'):
        current=''
        for word in paragraph.split():
            test=(current+' '+word).strip()
            if current and d.textlength(test,font=f)>w:out.append(current);current=word
            else:current=test
        out.append(current)
    return out
def txt(im,x,y,s,w,size,fill=INK,bold=False):
    d=ImageDraw.Draw(im);f=font(size,bold)
    for line in words(s,w,d,f): d.text((x,y),line,font=f,fill=fill);y+=round(size*1.22)
def load(p): return Image.open(p).convert("RGBA")
def png(im,path,x,y,w,h):
    im.alpha_composite(load(path).resize((w,h),Image.Resampling.LANCZOS),(x,y))
def nine(im,path,x,y,w,h,inset,corner=None):
    # Same E345 source inset / 0.5x destination cap used by Material.image.
    img=load(path);corner=corner or inset//2
    xi=[0,inset,img.width-inset,img.width];yi=[0,inset,img.height-inset,img.height]
    c=min(corner,w//2,h//2);xo=[0,c,w-c,w];yo=[0,c,h-c,h]
    for j in range(3):
        for i in range(3):
            piece=img.crop((xi[i],yi[j],xi[i+1],yi[j+1]))
            size=(xo[i+1]-xo[i],yo[j+1]-yo[j])
            if min(size)>0:im.alpha_composite(piece.resize(size,Image.Resampling.LANCZOS),(x+xo[i],y+yo[j]))
def panel(im,x,y,w,h):
    nine(im,F/'card-normal.png',x,y,w,h,48)
def button(im,x,y,w,h,label,selected=False,disabled=False,size=16):
    tone='primary' if selected else 'secondary'
    state='disabled' if disabled else 'selected' if selected else 'normal'
    path=F/f'button-{tone}-{state}.png'
    nine(im,path,x,y,w,h,40 if selected else 24)
    color=MUTED if disabled else INK if selected else CREAM
    txt(im,x+8,y+(h-size*1.3)//2,label,w-16,size,color,True)
def sheet(title,subtitle,num):
    img=Image.new("RGBA",(600,704))
    nine(img,F/'dialog-normal.png',0,0,600,704,48)
    txt(img,80,78,f'STATION  Nº 01   /   FELDBUCH  {num}',430,17,'#CC6539',True)
    txt(img,77,109,title,439,60,INK,True)
    txt(img,81,196,subtitle,435,23,BODY)
    return img
def tabs(img,labels,selected):
    for i,label in enumerate(labels):
        button(img,74+i*111,232,108,48,('• ' if i==selected else '')+label,i==selected,size=14)
def mini(img,slot,id,label,selected=False):
    x=126+114*slot
    button(img,x,283,110,56,'',selected)
    if id:
        png(img,I/f'{id}-96.png',x+5,290,37,37)
        txt(img,x+44,290,label,64,13,INK if selected else CREAM,True)
    else:
        txt(img,x+7,289,label,98,13,INK if selected else CREAM,True)
def shop():
    im=sheet('Werkbank','Ausrüstung für den nächsten Schritt.','07')
    tabs(im,['Start','Brenner','Lava/Plasma','Weitere'],0)
    button(im,74,283,48,56,'‹',size=22);button(im,468,283,48,56,'›',size=22)
    mini(im,0,'feuerstock','Feuer-\nstein');mini(im,1,'feuerzeug','Feuer-\nzeug',True);mini(im,2,'sturmfeuerzeug','Sturm-\nfeuer')
    txt(im,76,340,'Eintrag  2/3',435,12,BODY)
    panel(im,74,357,442,170)
    png(im,HERE/'equipment-stage.png',84,361,146,146);png(im,I/'feuerzeug-96.png',92,369,130,130)
    txt(im,236,366,'Feuerzeug',264,23,CREAM,True)
    txt(im,236,408,'Preis · 2,40',264,21,WARM,True)
    txt(im,236,446,'Die kleine Flamme hält. Auch wenn der Wind um die Station zieht.',263,17,CREAM)
    txt(im,84,532,'Nur Ansicht · kein Rundenguthaben verbunden',425,16,BODY)
    button(im,74,591,442,52,'Kauf anfragen',True,True,24)
    button(im,74,646,442,48,'‹  Zurück',size=19);return im
def research():
    im=sheet('Versorgung','Forschung und Aufbau.','09');tabs(im,['Übersicht','Anlagen','Roboter','Forschung'],3)
    button(im,74,283,48,56,'‹',size=22);button(im,468,283,48,56,'›',size=22)
    mini(im,0,None,'Maschinenbau\nRang 1');mini(im,1,None,'Robotik\nRang 1',True);mini(im,2,None,'Plasma\nRang 1')
    txt(im,76,340,'Eintrag  4/5',435,12,BODY)
    txt(im,83,357,'Testbeispiel, keine bestätigte Welt\nProfilwerte aus balancing.toml\nKein Kauf ausgelöst',426,14,BODY)
    panel(im,74,412,442,138) # no icon until this specific identity is approved
    data=tomllib.loads((A/'balancing.toml').read_text(encoding='utf-8'))['kampagne']['forschung']['robotik']
    price=f"{data['basis_preis']:.2f}".replace('.',',')
    txt(im,89,420,'Robotik • Rang 0 → 1',411,21,CREAM,True)
    txt(im,89,470,f'{price} EUR | Route ×1,00 → ×1,08\nBenötigt: Maschinenbau 1 (fehlt)',411,17,CREAM)
    txt(im,83,555,'Voraussetzung fehlt',426,16,BODY)
    button(im,74,591,442,52,'Rang erforschen',True,True,24)
    button(im,74,646,442,48,'‹  Zurück',size=19);return im
def grid():
    old=load(ROOT/'docs/studio/cozy/menus/captures/07-werkbank.png').crop((48,57,559,663))
    base=Image.new("RGBA",(1520,676),(18,50,59,255))
    for i,(label,img) in enumerate([
        ('Vorher: echte Studio-Aufnahme',old),
        ('Nachher: statische Asset-/Layoutprobe',shop()),
        ('Forschung: deklarierte Testkarte',research()),
    ]):
        x=24+i*505;txt(base,x,12,label,490,19,CREAM,True)
        factor=min(489/img.width,610/img.height,1.0);w=round(img.width*factor);h=round(img.height*factor)
        base.alpha_composite(img.resize((w,h),Image.Resampling.LANCZOS),(x,48))
    base.convert('RGB').save(HERE/'layout-comparison.jpg',quality=95,subsampling=0)
def fleet_preview():
    im=Image.new("RGBA",(924,636),(18,50,59,255))
    panel(im,20,50,884,562)
    txt(im,20,10,"Flottenkarte · statische Vorschau / kein echtes Angebot",880,22,CREAM,True)
    txt(im,49,69,"Feldservice",342,30,CREAM,True);txt(im,565,79,"Teamkonto: nicht bestätigt",313,19,WARM,True)
    for x,w,label in [(51,232,"STUFE / FAHRZEUG"),(329,96,"SPUR"),(432,114,"MAX. FLÄCHE"),(573,114,"PREIS"),(716,154,"BESITZ")]:
        txt(im,x,124,label,w,13,MUTED,True)
    data=tomllib.loads((A/'balancing.toml').read_text(encoding='utf-8'))['waldflotte']['tiers']
    for i,tier in enumerate(data):
        x=36;y=149+i*64;selected=i==2
        nine(im,F/f"card-{'selected' if selected else 'normal'}.png",x,y,852,59,48)
        if selected:ImageDraw.Draw(im).rounded_rectangle((x+5,y+5,x+12,y+54),radius=3,fill=WARM)
        txt(im,x+23,y+16,str(i+1),20,19,CREAM,True)
        icon='raumschiff' if tier['id']=='ufo' else tier['id']
        png(im,I/f'{icon}-48.png',x+48,y+2,53,53)
        txt(im,x+111,y+6,tier['name'],173,19,CREAM,True)
        txt(im,x+111,y+31,tier['device'],174,14,MUTED)
        width=tier['width_m'];area=width*tier['work_speed_m_s']
        txt(im,x+293,y+17,(f'{width:.1f} m'.replace('.',',') if width>0 else '-'),93,18,CREAM,True)
        txt(im,x+396,y+17,f'{area:.0f} m²/s',135,18,CREAM,True)
        txt(im,x+537,y+17,f'{tier["price"]:.2f} €'.replace('.',','),133,18,WARM,True)
        txt(im,x+680,y+17,'Unbestätigt',157,17,CREAM,True)
    txt(im,51,485,'Unimog • Beispiel-Auswahl, keine Besitz-/Kaufbestätigung',823,17,CREAM,True)
    txt(im,51,512,'Spielerfahrzeuge ohne Energieverbrauch im aktiven Profil.',823,15,MUTED)
    button(im,47,542,831,49,'Keine bestätigte Aktion · 1–5 auswählen / ESC schließen',True,True,17)
    im.convert('RGB').save(HERE/'fleet-layout-proof.jpg',quality=95,subsampling=0)
if __name__=="__main__":grid();fleet_preview()
