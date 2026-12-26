"""Check exported GLB + PBR maps. Run from anywhere (NumPy/Pillow). Read-only."""
import json, struct
from pathlib import Path
import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
GLB = HERE.parents[2] / "models/early/bunsenbrenner.glb"
raw = GLB.read_bytes()
jslen = struct.unpack_from("<I",raw,12)[0]
d = json.loads(raw[20:20+jslen]); b=raw[28+jslen:]
def value(i,n):
    a=d["accessors"][i]; v=d["bufferViews"][a["bufferView"]]
    return np.frombuffer(b,dtype="<f4",count=a["count"]*n,offset=v.get("byteOffset",0)+a.get("byteOffset",0)).reshape(-1,n)
names=("base_color","normal","orm")
imgbytes=0
for img,name in zip(d["images"],names,strict=True):
    path=(GLB.parent/img["uri"]).resolve()
    assert path==HERE/(name+".png") and path.is_file()
    im=np.asarray(Image.open(path).convert("RGB"))
    assert im.shape==(512,512,3)
    imgbytes+=path.stat().st_size
    for strip in np.split(im,4):
        assert np.all(strip[:16]==strip[16]) and np.all(strip[-16:]==strip[-17])
    if name=="normal":
        norm=im.astype(float)/127.5-1
        assert np.all(norm[:,:,2]>0)
        assert np.max(abs(np.linalg.norm(norm,axis=2)-1))<.007
print("PNG bytes:",imgbytes,"; GLB bytes:",len(raw),"GPU: 4190208 bytes for 3 RGBA8 maps incl. 5 mips")
assert d["samplers"]==[dict(magFilter=9729,minFilter=9987,wrapS=10497,wrapT=33071)]
mats=set();mapped=[]
for m in d["meshes"]:
    for p in m["primitives"]:
        mats.add(p["material"])
        if m["name"] not in ("Body","VentCassette","InsetBand","RetainingFerrule"): continue
        a=p["attributes"]; pos=value(a["POSITION"],3); normal=value(a["NORMAL"],3);t=value(a["TANGENT"],4)
        assert np.max(abs((t[:,:3]*normal).sum(axis=1)))<1e-5
        assert np.allclose(np.linalg.norm(t[:,:3],axis=1),1) and np.all(abs(t[:,3])==1)
        uv=value(a["TEXCOORD_0"],2).reshape(-1,3,2)*512
        assert np.all(np.isfinite(uv))
        rows=np.floor(uv[:,:,1]/128)
        assert (rows==rows[:,:1]).all() and (rows>=0).all() and (rows<4).all()
        guard=np.minimum((uv[:,:,1]%128),128-(uv[:,:,1]%128))
        assert np.min(guard)>=16
        duv=uv[:,1:,:]-uv[:,:1,:]
        assert np.min(abs(np.linalg.det(duv)))>1e-5
        geo=pos.reshape(-1,3,3); edges=geo[:,1:,:]-geo[:,:1,:]
        per_pixel=np.linalg.solve(duv.astype(float),edges.astype(float))
        sv=1/np.linalg.svd(per_pixel,compute_uv=False)
        ratio=sv[:,1]/sv[:,0]
        assert ratio.max()<1.5, (m['name'],ratio.max())
        mapped.append(p["material"])
        print(f'{m["name"]}: {len(uv)} triangles, texels/m min/median/max {sv.min():.0f}/{np.median(sv):.0f}/{sv.max():.0f}; max. anisotropy {ratio.max():.3f}, minimum edge guard {guard.min():.2f}px')
assert len(mapped)==4 and len(set(mapped))==1
print("Unique nonempty material slots:",len(mats),"; single common material on all four mapped pieces; PASS")
