"""Compact unretouched E152 contact sheets from actual Bevy PNGs.
python tools/review_vehicle_trim_proof.py <native-dir> <game-dir> <out-dir>
Every source path expected; no dummy images for absent captures.
"""
from pathlib import Path
from PIL import Image,ImageDraw,ImageFont
import argparse
KEYS=("g_klasse","cessna","unimog","hovercraft","raumschiff")
LABELS={"g_klasse":"G-Klasse","cessna":"Cessna","unimog":"Unimog",
        "hovercraft":"Hovercraft","raumschiff":"Raumschiff"}
VIEWS=("eye","pass-front","pass-side","lod-distance")
INK=(23,37,48);FG=(230,240,240)
def draw(out,name,rows,size):
 tw,th=size;count=max(map(len,rows))
 img=Image.new("RGB",(tw*count,(th+26)*len(rows)),INK)
 d=ImageDraw.Draw(img);font=ImageFont.load_default(size=16)
 for i,row in enumerate(rows):
  for j,(label,path,crop) in enumerate(row):
   assert path.is_file(),path
   source=Image.open(path).convert("RGB")
   if crop:
    w,h=source.size
    source=source.crop((w//2-64,h//2-48,w//2+64,h//2+48))
    source=source.resize((384,288),Image.Resampling.NEAREST)
   source.thumbnail((tw,th),Image.Resampling.LANCZOS)
   x,y=tw*j,(th+26)*i;d.text((x+7,y+5),label,font=font,fill=FG)
   img.paste(source,(x+(tw-source.width)//2,y+26+(th-source.height)//2))
 img.save(out/name,quality=90,subsampling=0)
def main():
 p=argparse.ArgumentParser(__doc__);p.add_argument('native',type=Path);p.add_argument('game',type=Path);p.add_argument('out',type=Path);a=p.parse_args()
 a.out.mkdir(parents=True,exist_ok=True)
 def file(state,key,level,phase,view):
  return a.native/f"{state}-{key}-{level}-{phase}-{view}.png"
 for key in KEYS:
  rows=[[(f"{LABELS[key]}  /  {state} {phase}  /  {v}",file(state,key,"full",phase,v),False)
        for v in VIEWS] for phase in ("day","night") for state in ("before","after")]
  draw(a.out,key+"-native.jpg",rows,(435,315))
  motion=[]
  for phase in ("day","night"):
   motion.append([(LABELS[key]+"  /  "+phase+" 00",file("after",key,"full",phase,"pass-front"),False)]
     +[(f"{phase}  /  sweep {(n+1)*4.5:g} deg",file("after",key,"full",phase,f"motion-{n:02}"),False) for n in range(5)])
  draw(a.out,key+"-sweep.jpg",motion,(330,239))
 paint=[];game=[];lod=[]
 for key in KEYS:
  paint.append([(LABELS[key]+"  /  normal",file("after",key,"full","day","pass-front"),False),
                ("Lackwechsel",file("after",key,"full","paint","pass-front"),False),
                ("High @ LOD axis  /  3x nearest crop",file("after",key,"full","day","lod-distance"),True),
                ("Low @ LOD axis  /  3x nearest crop",file("after",key,"lod","day","lod-distance"),True)])
  lod.append([(LABELS[key]+"  /  High close",file("after",key,"full","day","pass-front"),False),
              ("LOD close at same view",file("after",key,"lod","day","pass-front"),False)])
  game.append([(LABELS[key]+"  /  "+state+" / "+v,
              a.game/(f"{state}-{key}-full.png" if v=="cockpit" else f"{state}-{key}-exterior.png"),False)
              for v in ("chase","cockpit") for state in ("before","after")])
 draw(a.out,"lod-paint.jpg",paint,(430,311))
 draw(a.out,"lod-close.jpg",lod,(650,470))
 draw(a.out,"gameplay.jpg",game,(560,315))
if __name__=="__main__":main()
