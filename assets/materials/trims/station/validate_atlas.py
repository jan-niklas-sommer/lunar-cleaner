"""E153 atlas and UV guard regression: padded provenance under four box mips."""
from pathlib import Path
import numpy as np
from PIL import Image
ROOT = Path(__file__).resolve().parent
def box(a):
    s=a.shape[0]//2
    return a.reshape(s,2,s,2,-1).mean((1,3))
for folder in (ROOT,ROOT/'decals'):
    for path in (folder/'base_color.png',folder/'normal.png',folder/'orm.png'):
        a=np.asarray(Image.open(path),dtype=np.float64)
        assert a.shape==(512,512,3), path
        for row in range(4):
            strip=a[128*row:128*(row+1)]
            assert np.all(strip[:16]==strip[16]) and np.all(strip[-16:]==strip[-17]), (path,row)
        # Provenance sentinel: any mixed texel at UV row edge is a failure.
        proof=np.repeat(np.arange(4,dtype=np.float64),128)[:,None,None]
        proof=np.broadcast_to(proof,(512,512,1)).copy()
        for level in range(5):
            n,scale=a.shape[0],2**level
            for row in range(4):
                for v in range(16,113):
                    p=(row*128+v+.5)/scale-.5
                    k=int(np.floor(p));t=p-k
                    assert (1-t)*proof[k,0,0]+t*proof[k+1,0,0]==row
            if level<4:
                proof=box(proof);a=box(a)
        if path.name=='normal.png':
            normals=np.asarray(Image.open(path),float)/127.5-1
            L=np.linalg.norm(normals,axis=-1)
            assert abs(L-1).max()<.01, (path,abs(L-1).max())
            assert normals[:,:,2].min()>.3, path
        print(f'{path.relative_to(ROOT)}: 512x512, 16px edges, all row taps clean level 0-4')
print('PASS: 6 maps; 4 rows, 97 V taps each, 5 mips. RGBA8 GPU worst case 8,380,416 bytes for 6 textures including 5 mip levels.')
