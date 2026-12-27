import argparse,pathlib
from PIL import Image,ImageDraw
import preview_check as pc
from gallery_build import get_models
ap=argparse.ArgumentParser();ap.add_argument('--base',required=True);ap.add_argument('--out',required=True);ap.add_argument('groups',nargs='+');a=ap.parse_args();base=pathlib.Path(a.base);out=pathlib.Path(a.out);out.mkdir(parents=True,exist_ok=True)
for g in a.groups:
 entries=get_models(base,g);s=220;sheet=Image.new('RGB',(3*s,(s+24)*len(entries)),(242,243,235));d=ImageDraw.Draw(sheet)
 for i,(k,fs) in enumerate(sorted(entries.items())):
  for j,p in sorted(fs.items()):
   im,info=pc.render(p,40,s);sheet.paste(im,(j*s,i*(s+24)+24));d.text((j*s+6,i*(s+24)+5),f'{k} L{j}: {info["triangles"]}',fill=(25,55,43))
 sheet.save(out/f'{g}-lods.png');print(g,len(entries))
