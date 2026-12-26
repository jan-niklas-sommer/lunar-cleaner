"""Montage authentic native E153 screenshots. No filters/grade/reconstruction."""
from pathlib import Path
from PIL import Image,ImageDraw,ImageFont
import argparse
p=argparse.ArgumentParser()
p.add_argument('before',type=Path);p.add_argument('r1',type=Path);p.add_argument('r2',type=Path);p.add_argument('r4',type=Path);p.add_argument('out',type=Path)
p.add_argument('--motion-frames',type=int,nargs='*',default=[])
p.add_argument('--after',type=Path)
p.add_argument('--same-camera',action='store_true')
p.add_argument('--fixed-menu-before',type=Path)
p.add_argument('--fixed-menu-after',type=Path)
a=p.parse_args()
a.out.mkdir(parents=True,exist_ok=True)
fontroot=Path(__file__).resolve().parents[3]/'assets/fonts'
FONT=ImageFont.truetype(str(fontroot/'FiraSans-Bold.ttf'),25)
SM=ImageFont.truetype(str(fontroot/'FiraSans-Regular.ttf'),18)
def tile(src,size=None,crop=None):
    im=Image.open(src).convert('RGB')
    if crop: im=im.crop(crop)
    if size: im=im.resize(size,Image.Resampling.LANCZOS)
    return im
def grid(name,title,tiles,cols=1,foot='Native Bevy 0.20.1 · actual captures · no color adjustment'):
    w,h=tiles[0][1].size
    n=(len(tiles)+cols-1)//cols
    out=Image.new('RGB',(cols*w+16*(cols+1),72+n*(h+42)+64),(16,30,40));d=ImageDraw.Draw(out)
    d.text((16,18),title,font=FONT,fill=(227,239,243))
    for i,(label,im) in enumerate(tiles):
        x=16+(w+16)*(i%cols);y=63+(h+42)*(i//cols)
        d.text((x,y),label,font=SM,fill=(162,202,209));out.paste(im,(x,y+30))
    d.text((16,n*(h+42)+87),foot,font=SM,fill=(162,182,190))
    out.save(a.out/name,quality=95,subsampling=0)
before=a.before; r1=a.r1; second=a.r2; r2=a.r4; after=a.after or ((r2/'after-paired.png') if (r2/'after-paired.png').exists() else (r2/'after-play.png'))
grid('native-comparison.jpg','HOMEBASE / same loaded Solo fixture',[
    ('Before E153 · reference E147 · same station',tile(before,(1280,720))),
    ('After E153 R4 · actual Solo game',tile(after,(1280,720))),
],foot='Native Bevy 0.20.1 · same saved world, no color adjustment'+(' · same camera' if a.same_camera else ' · captured player view differs slightly'))
grid('deck-detail.jpg','Deck and frame / actual grazing-light pixels',[
    ('Before E153',tile(before,crop=(15,510,925,937))),
    ('After E153 R4',tile(after,crop=(15,510,925,937)))
],cols=2,foot=('Unedited crops from the same-camera native pair.' if a.same_camera else 'Unedited comparison crops; player view angle differs slightly.'))
crop=(844,255,1704,843)
grid('service-cover.jpg','Physical service bay / same camera, real moving geometry',[
 ('R1 · gate print insufficiently lit',tile(r1/'bench-closed.png',crop=crop)),
 ('R2 · grazing strip, still too dark',tile(second/'bench-closed.png',crop=crop)),
 ('R4 · high-visibility printed enamel',tile(r2/'bench-closed.png',crop=crop)),
 ('R4 · open within its upper pocket',tile(r2/'bench-open.png',crop=crop)),
],cols=2,foot='Native menu station model (same geometry as the game). Closed/open images at the same camera.')
grid('actual-player.jpg','Actual Solo, native A/S walk and mouse look',[
 ('Player at the workbench · real proximity state',tile(r2/'native-play.png',(1440,810))),
],foot='Real input route; not a pose teleport. No game progress or material state fabricated.')
seq=[f for f in sorted((r2/'flight-seq').glob('frame-*.png')) if int(f.stem.split('-')[-1])>=120]
def sample(seq,n):return [seq[round(i*(len(seq)-1)/(n-1))] for i in range(n)]
if len(seq)>=4:
    grid('flight.jpg','Native oblique service flight / sampled actual frames',
      [(f'Frame {f.stem.split("-")[-1]}',tile(f,(960,270))) for f in sample(seq,5)] + [('End of camera flight',tile(r2/'flight.png',(960,270)))],cols=2)
if a.motion_frames:
    motion=[r2/'native-play-seq'/f'frame-{n:05}.png' for n in a.motion_frames]
    actual_crop=(800,330,1600,790)
    grid('cover-motion.jpg','Actual Solo approach / intermediate cover positions',
      [(f'Native frame {f.stem.split("-")[-1]}',tile(f,crop=actual_crop)) for f in motion]+[('Settled open / same actual player route',tile(r2/'native-play.png',crop=actual_crop))],cols=2,foot='Actual captured shared-player proximity animation. No pose override, no reconstructed frames.')



if a.fixed_menu_before and a.fixed_menu_after:
    grid('fixed-menu-comparison.jpg','Native fixed menu camera / same station preview geometry',[
      ('Before E153',tile(a.fixed_menu_before,(1280,720))),
      ('After E153 R4',tile(a.fixed_menu_after,(1280,720)))
    ],foot='Same deterministic menu_view eye and target, native Bevy rendering. Not an interactive game capture.')
