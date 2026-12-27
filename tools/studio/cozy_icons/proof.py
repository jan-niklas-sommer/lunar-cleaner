"""Print the checked SVGs/PNGs onto contact sheets. No screenshots are fabricated."""
from build import ROOT, OUT, DOC, PAGE, C, render
from PIL import Image,ImageDraw,ImageFont
import io, math
def font(sz,mode='Regular'):
    return ImageFont.truetype(str(ROOT/f'assets/fonts/FiraSans-{mode}.ttf'),sz)
def pen(sz):return font(sz,'Bold')
def ink(c):return C.get(c,c)
def box(im,rect,c):ImageDraw.Draw(im).rectangle(rect,fill=ink(c))
def txt(im,xy,s,sz,color='ink',bold=False):
    ImageDraw.Draw(im).text(xy,s,fill=ink(color),font=pen(sz) if bold else font(sz))
def image(fam,id,size):
    loc=OUT/fam/'raster'/f'{id}-{size}.png'
    if loc.exists():return Image.open(loc).convert('RGBA')
    return Image.open(io.BytesIO(render(OUT/fam/(id+'.svg'),size))).convert('RGBA')
def stamp(im,fam,id,size,cx,y):
    a=image(fam,id,size);im.paste(a,(round(cx-size/2),y),a)
def paper(w,h):return Image.new('RGB',(w,h),C['paper'])
def head(im,kicker,title,sub):
    w=im.width;d=ImageDraw.Draw(im);d.rectangle((0,0,w,9),fill=C['ink'])
    txt(im,(37,22),kicker.upper(),16,'teal',True);txt(im,(34,44),title,47,'ink',True)
    txt(im,(37,108),sub,19,'teal');d.line((38,146,w-38,146),fill=C['sage'],width=1)
def section(im,y,label):
    txt(im,(38,y),label,20,'rust',True);ImageDraw.Draw(im).line((255,y+16,im.width-38,y+16),fill=C['sage'],width=1)
def labels(id):
    if id in PAGE:return PAGE[id][0]
    return {'g_klasse':'Geländewagen','unkrautbrenner':'Einzelbrenner','doppel_unkrautbrenner':'Doppelbrenner','feuerstock':'Stein & Stahl','grosser_flammenwerfer':'Großbrenner','flammenwerfer':'Flammenwerfer','raumschiff':'Raumschiff','erklaeren':'Erklären'}.get(id,id.replace('_',' ').capitalize())
def main():
    DOC.mkdir(parents=True,exist_ok=True)
    im=paper(1270,943)
    head(im,'EISPLANET    /    ZEICHENATLAS NR. 01','Einmal quer durchs Feldbuch','Originale Raster und Vektoren für Navigation, Funde und Ausrüstung.   •   Studienbogen, keine Spielansicht.')
    rows=[('01   Auf Expedition','status',['nav-homebase','nav-map','nav-shop','nav-statistics','resource-money','resource-gas','resource-plasma','resource-power']),
          ('02   Eisproben','status',list(PAGE)[8:16]),('03   Wetter & Meldung','status',list(PAGE)[16:]),
          ('04   Werkstatt','equipment',['atem','feuerstock','feuerzeug','bunsenbrenner','unimog','g_klasse','hovercraft','raumschiff'])]
    for j,(label,fam,ids) in enumerate(rows):
        y=157+j*190;section(im,y,label)
        for k,id in enumerate(ids):
            x=108+k*150 if len(ids)==8 else 108+k*198;stamp(im,fam,id,112,x,y+34);txt(im,(int(x-58),y+152),labels(id.replace('-light','')),16)
    txt(im,(38,919),'E145–E149  /  Eigene Illustrationen, Original-Silhouetten der Station und warme Tinten.  /  Render: resvg',14,'teal')
    im.save(DOC/'Zeichenatlas.jpg',quality=93,subsampling=0)
    # True-scale overview, no screenshot scaling: 16/24 samples are exactly 16/24 pixels.
    im=paper(1330,1270)
    head(im,'EISPLANET    /    PRÜFBOGEN NR. 02','Klein, hell, dunkel','Unskalierte Laufzeitraster: 48, 24 und 16 px. Die rechte Spalte zeigt auch die alten 48-px-Zeichen.')
    rows=list(PAGE); linen=46
    for j,id in enumerate(rows):
        y=170+j*linen; txt(im,(35,y+9),PAGE[id][0],18)
        for x,v,bg in [(290,'','ink'),(465,'-light','paper'),(640,'-ink','mint'),(815,'-snow','ink')]:
            box(im,(x-36,y-1,x+132,y+44),bg)
            for dx,sz in [(0,40),(57,24),(101,16)]:
                # actual native 48, not 40
                if sz==40:sz=48
                stamp(im,'status',id+v,sz,x+dx,y+(44-sz)//2)
        old=ROOT/f'assets/ui/svg/status/raster/{id}-light-48.png'
        a=Image.open(old).convert('RGBA');im.paste(a,(1050,y-1),a)
        stamp(im,'status',id+'-light',48,1140,y-1)
    for x,s in [(255,'Farbe, dunkel'),(430,'Farbe, hell'),(605,'Einfarbig'),(780,'Negativ'),(1020,'Vorher  /  Jetzt')]:txt(im,(x,146),s,14,'teal',True)
    txt(im,(36,1208),'Bei 16 px gehört die Materialbezeichnung daneben. Wetter wird nicht allein durch Farbe unterschieden.',18,'teal')
    im.save(DOC/'Kleingroessen.png',optimize=True)
    im=paper(1230,870)
    head(im,'EISPLANET    /    WERKSTATT NR. 03','Ausrüstung & Glütchen','Alle 19 Katalog-IDs. Kein Modelltausch, kein neues Maskottchen; feste Formen in der Feldbuch-Palette.')
    ids=sorted(p.stem for p in (OUT/'equipment').glob('*.svg'))
    for i,id in enumerate(ids):
        x=101+(i%7)*169;y=161+(i//7)*157
        stamp(im,'equipment',id,96,x,y);stamp(im,'equipment',id,24,x+48,y+75);stamp(im,'equipment',id,16,x+70,y+80)
        txt(im,(x-67,y+111),labels(id),16)
    section(im,641,'05   Glütchen')
    for i,id in enumerate(['erklaeren','frieren','erschrecken','schlafen','jubeln']):
        x=139+228*i;stamp(im,'heater',id,120,x,681);txt(im,(x-40,809),labels(id),18)
    im.save(DOC/'Werkstatt.jpg',quality=94,subsampling=0)
if __name__=='__main__':main()
