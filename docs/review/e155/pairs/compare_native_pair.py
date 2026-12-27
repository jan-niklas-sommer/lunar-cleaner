"""Build the E155 A/B appendix from native captures. No edits to game frames.
Geometric audit: bounded normalized template correlation on original station
landmarks, in physical pixels. A low-confidence miss must be inspected; it
does not by itself prove a different camera. Camera is never post-registered.
"""
import argparse,hashlib,json,re
from pathlib import Path
import numpy as np
from scipy.signal import correlate
from PIL import Image,ImageDraw,ImageFont
p=argparse.ArgumentParser()
p.add_argument('before',type=Path);p.add_argument('after',type=Path)
p.add_argument('out',type=Path);p.add_argument('--expected-after-sha',required=True)
a=p.parse_args()
a.out.mkdir(parents=True,exist_ok=False)
BEFORE='75e2527bb0d02756cde239b84b93cc6949967b7d3bef046f225a55243d5ae02f'
SAVE='44c050fbe460a590e708b17608e20448736fa5ddeaf993e827c0aeee5a90421b'
def sh(f):return hashlib.sha256(f.read_bytes()).hexdigest()
def getfont(n):
 try:return ImageFont.truetype('segoeui.ttf',n)
 except OSError:return ImageFont.load_default(size=n)
def landmark(src,dst,x,y,w,h,search=80):
 # Patch edge gradient to be robust to physically changed lighting.
 def edge(im):
  v=np.asarray(im.convert('L'),dtype=float)/255
  gy,gx=np.gradient(v)
  return np.hypot(gx,gy)
 t=edge(src.crop((x-w,y-h,x+w,y+h)))
 aw=dst.width;ah=dst.height;x0=max(0,x-w-search);y0=max(0,y-h-search)
 arr=edge(dst.crop((x0,y0,min(aw,x+w+search),min(ah,y+h+search))))
 t=t-t.mean();n=t.size;sq=(t*t).sum()
 if sq<1e-8:return {'ncc':0,'valid':False}
 ky,kx=t.shape
 # Rectangular sum via summed-area table; patch and search in native pixels.
 def wins(v):
  ii=np.pad(v.cumsum(axis=0).cumsum(axis=1),((1,0),(1,0)))
  return ii[ky:,kx:]-ii[:-ky,kx:]-ii[ky:,:-kx]+ii[:-ky,:-kx]
 den=np.sqrt(np.maximum(0,(wins(arr*arr)-wins(arr)**2/n))*sq)
 ncc=correlate(arr,t,mode='valid',method='fft')/np.maximum(den,1e-8)
 j,i=np.unravel_index(ncc.argmax(),ncc.shape)
 return {'x_before':x,'y_before':y,'dx':int(x0+i+w-x),'dy':int(y0+j+h-y),'ncc':round(float(ncc[j,i]),4)}
before=json.loads((a.before/'summary.json').read_text('utf-8'));after=json.loads((a.after/'summary.json').read_text('utf-8'))
assert len(before)==len(after)==6
reports=[];case_text={'menu-e145':'Main menu','shop':'Tool shop','station-paired':'Hangar gate'}
for b in before:
 key=b['id'][7:]; c=next(v for v in after if v['id']=='after-'+key)
 assert b['exe_sha256']==BEFORE and c['exe_sha256'].lower()==a.expected_after_sha.lower()
 bi=a.before/b['id'];ai=a.after/c['id'];bw,bh=b['actual_pixels']
 assert b['actual_pixels']==c['actual_pixels']
 code=key.rsplit('-',1)[0]
 if code=='station-paired':assert b['paired_save_sha256']==c['paired_save_sha256']==SAVE
 ims=[];rs=[]
 for side,folder,row in [('before',bi,b),('after',ai,c)]:
  log=(folder/'native.log').read_text('utf-8')
  fp=folder/'capture.png';im=Image.open(fp).convert('RGB');assert im.size==(bw,bh)
  assert 'NVIDIA GeForce RTX 5080' in log and 'backend: Vulkan' in log and 'Screenshot saved to' in log
  assert row['game_evidence'] and (code!='station-paired' or 'Spielstand geladen:' in log)
  stem=f'{key}-{side}';im.save(a.out/(stem+'.jpg'),quality=92,subsampling=0)
  rs.append({'side':side,'case':code,'source_png_sha256':sh(fp),'native_size':[bw,bh],'jpeg':stem+'.jpg','jpeg_sha256':sh(a.out/(stem+'.jpg')),'exe_sha256':row['exe_sha256'],'source_base_rev':row['checkout_revision'],'isolated_profile':True,'native_review':row['game_evidence'],'matched_save_sha256':row['paired_save_sha256']})
  ims.append(im)
 w=min(bw,1260);h=round(bh*w/bw);gap=12;head=64
 board=Image.new('RGB',(2*w+gap,head+h),(16,28,40));drawer=ImageDraw.Draw(board)
 for i,(side,im) in enumerate(zip(['Baseline | a0a6e49','Integrated E155'],ims)):
  x=i*(w+gap);drawer.text((x+10,7),f'{side}   /   {case_text[code]}   /   {bw} x {bh}',font=getfont(22),fill=(234,244,249))
  drawer.text((x+10,36),'Native frame; no camera registration or colour adjustment.',font=getfont(15),fill=(157,188,197))
  board.paste(im.resize((w,h),Image.Resampling.LANCZOS),(x,head))
 board.save(a.out/(key+'-AB.jpg'),quality=90,subsampling=0)
 r={'case':key,'captures':rs,'panel':key+'-AB.jpg','comparison_scope':{'menu-e145':'Same menu state; no world-seed assumption.','shop':'Same tab and focus, fresh independent Solo starts. Not seed-matched.','station-paired':'Same SHA-verified loaded generated fixture. See landmarks and visual check for camera agreement.'}[code]}
 if code=='station-paired':
  scale=bh/720
  marks=[('left-ceiling-light',530,189,39,26),('right-ceiling-light',1020,190,85,24),('right-pillar-telltale',1005,302,16,24),('right-ramp-rail',802,323,25,24),('near-right-crossbar',1060,367,32,28)]
  r['station_landmarks']={name:landmark(*ims,round(bw/2+(x-640)*scale),round(y*scale),round(wt*scale),round(ht*scale),round(85*scale)) for name,x,y,wt,ht in marks}
 reports.append(r)
(a.out/'capture-audit.json').write_text(json.dumps(reports,indent=2,ensure_ascii=False)+'\n','utf-8')
print(json.dumps([(r['case'],r.get('station_landmarks')) for r in reports],indent=2))