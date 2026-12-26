from pathlib import Path
import numpy as np
from PIL import Image
root=Path(__file__).resolve().parent
proof=np.broadcast_to(np.repeat(np.arange(4,dtype=float),128)[:,None,None],(512,512,1)).copy()
for level in range(5):
    for row in range(4):
        for v in range(16,112):
            y=(row*128+v+.5)/(2**level)-.5
            i=int(y);t=y-i
            assert np.all((1-t)*proof[i]+t*proof[i+1]==row)
    if level<4:
        s=proof.shape[0]//2;proof=proof.reshape(s,2,s,2,1).mean((1,3))
for f in root.glob('*.png'):
    a=np.asarray(Image.open(f))
    assert a.shape==(512,512,3)
    for row in range(4):
        x=a[128*row:128*(row+1)]
        assert np.all(x[:16]==x[16]) and np.all(x[-16:]==x[-17])
    if f.stem=='normal':
        assert np.max(abs(np.linalg.norm(a.astype(float)/127.5-1,axis=-1)-1))<.01
    if f.stem=='emissive':
        assert not a[:128].any() and not a[256:384].any()
        assert a[128:256].max()==255 and a[384:].max()==255
    print(f.name,'PASS')
print('4 maps, 5 mips, no row bleed; emission isolated to lens bands')
