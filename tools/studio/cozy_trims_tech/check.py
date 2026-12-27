"""Bounded offline validation for both opt-in trim packs. Does not write or run the game."""
from pathlib import Path
import hashlib,json,struct
import numpy as np
from PIL import Image
from paint import ROOT, OUT, common, tech

def filtered(arr,key):
    n,w,c=arr.shape
    x=arr.astype(np.float64)/255
    if key in ('base_color','emissive'):
        x=np.where(x<.04045,x/12.92,((x+.055)/1.055)**2.4)
    elif key=='normal':x=x*2-1
    x=x.reshape(n//2,2,w//2,2,c).mean((1,3))
    if key=='normal':x=(x/np.linalg.norm(x,axis=2,keepdims=True)+1)*.5
    elif key in ('base_color','emissive'):x=np.where(x<=.0031308,12.92*x,1.055*x**(1/2.4)-.055)
    return np.rint(np.clip(x,0,1)*255).astype(np.uint8)

def main():
    byte_count=0;map_count=0
    for family,fn in [('common',common),('tech',tech)]:
        rows=[fn(i) for i in range(4)]
        for k in rows[0]:
            f=OUT/family/(k+'.png'); im=Image.open(f); assert im.mode=='RGB' and im.size==(512,512)
            arr=np.array(im);byte_count+=f.stat().st_size;map_count+=1
            regenerated=np.concatenate([np.pad(row[k],((16,16),(0,0),(0,0)),mode='edge') for row in rows])
            assert np.array_equal(arr,regenerated),f'Rebuild differs: {f}'
            ref=np.array(Image.open(ROOT/'assets/materials/trims'/family/f.name))
            if k=='base_color': assert np.mean(np.abs(arr.astype(float)-ref))>10
            if k=='emissive':assert np.array_equal(ref,arr),'Must preserve all existing optical mode intensities'
            if k=='normal':
                vec=arr.astype(float)/127.5-1
                assert np.max(abs(np.linalg.norm(vec,axis=2)-1))<.007 and np.min(vec[:,:,2])>0
            if k=='orm':
                assert arr[:,:,0].min()>120 and arr[:,:,1].min()>35
                assert arr[:,:,2].max()>190 and arr[:,:,2].min()<22
            for strip in np.split(arr,4): assert (strip[:16]==strip[16]).all() and (strip[-16:]==strip[-17]).all()
            # Compare actual full-atlas filtering against FOUR separately clamped
            # strips, rather than assuming an arbitrary mip count is harmless.
            for level in range(1,5):
                isolated=np.concatenate([filtered(s,k) for s in np.split(arr,4)])
                arr=filtered(arr,k)
                assert np.array_equal(isolated,arr) and arr.shape[0]==512//(2**level)
                hh=arr.shape[0]//4;g=16//2**level
                for i in range(4):
                    # Bilinear halo of the allowed [16.5,111.5] V positions
                    # must remain within that strip at this sample level.
                    yy=(i*128+np.array((16.5,111.5)))/(2**level)-.5
                    assert yy.min()//1>=i*hh and np.ceil(yy.max())<(i+1)*hh and g>=1
                if k=='normal':assert abs(np.linalg.norm(arr.astype(float)/127.5-1,axis=2)-1).max()<.007
            print(f'{family}/{k}: RGB 512, deterministic, padded, 5 mips, PASS')
    # Actual source meshes bind the expected external atlases, no fake preview geometry.
    for rel in ('models/early/bunsenbrenner.glb','models/bots/kleiner_roboter.glb','models/supply/speicher.glb'):
        f=ROOT/'assets'/rel;raw=f.read_bytes();doc=json.loads(raw[20:20+struct.unpack_from('<I',raw,12)[0]])
        n=0
        for tex in doc['textures']:
            uri=doc['images'][tex['source']]['uri'];img=(f.parent/uri).resolve()
            if img.parent.name not in ('common','tech') or img.parent.parent.name!='trims': continue
            assert img.is_file() and (OUT/img.parent.name/img.name).is_file()
            sampler=doc['samplers'][tex['sampler']]
            assert sampler['wrapS']==10497 and sampler['wrapT']==33071
            n+=1
        assert n>=3
        print(f'{rel}: {n} canonical map bindings, source sha256 {hashlib.sha256(raw).hexdigest()}')
    print(f'{map_count} RGB maps; {byte_count} PNG bytes; 5 bounded RGBA8 GPU mips {map_count*1396736} bytes. CPU only.')
if __name__=='__main__':main()
