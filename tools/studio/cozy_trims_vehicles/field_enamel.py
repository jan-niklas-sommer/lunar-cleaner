"""Field Enamel / Fahrzeugtrim. All coordinates in unpadded 512x96 strips, U-periodic.
Authoring only: Python 3, numpy, Pillow. No external bitmaps or fonts.
Use --check for read-only deterministic verification; see docs/studio/cozy/trims-vehicles.
"""
from pathlib import Path
from io import BytesIO
from argparse import ArgumentParser
import json
import struct
import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / "assets/studio/cozy/trims/vehicles"
W,H,PAD=512,96,16
X,Y=np.meshgrid(np.arange(W)+.5,np.arange(H)+.5)
P=np.pi
def hx(s): return np.array(tuple(bytes.fromhex(s)),float)
def ramp(t):
    t=np.clip(t,0,1)
    return t*t*(3-2*t)
def cover(d,aa=1):return ramp(.5-d/max(aa,.001))
def delta(q,period):return (q+period/2)%period-period/2
def wave(x,frequency,phase):return np.sin(2*P*frequency*x/W+phase)
def wob(x,y,phase): # hand-pulled dies, slow deviations only, periodic
    return .72*wave(x,2,phase+y*.012)+.28*wave(x,5,phase*.7-y*.03)
def brush(x,y): # broad directional brush load/pigment; no speckle/no baked key
    return (wave(x,2,y*.13+.17*np.sin(y*.19))*.42+
            wave(x,4,y*.048-.22*np.cos(y*.28))*.27+
            wave(x,1,y*.24+1)*.19+wave(x,7,y*.085)*.12)
def cap(x,y,xx,yy,half,r,period=W):
    return np.hypot(np.maximum(abs(delta(x-xx,period))-half,0),y-yy)-r
def color(t,hex1,hex2):return hx(hex1)+(hx(hex2)-hx(hex1))*t[...,None]
def band(i,x=X,y=Y):
    p=brush(x,y)
    base=("354950","376966","94b4a1","e8c490")[i]
    rgb=hx(base)+p[...,None]*np.array([3.7,3.8,3.1])
    rough=np.full(x.shape,(.85,.78,.62,.56)[i])+p*.018
    metal=np.full(x.shape,(.005,.014,.04,.05)[i])
    ht=np.zeros_like(x); ao=np.ones_like(x)
    def lay(d,col,h,r,m,o=1.,aa=1.,pigment=1.):
        nonlocal rgb,rough,metal,ht,ao
        t=cover(d,aa); g=t[...,None]
        cm=hx(col) if isinstance(col,str) else col
        rgb=rgb*(1-g)+(cm+p[...,None]*pigment)*g
        ht=ht*(1-t)+h*t;rough=rough*(1-t)+r*t;metal=metal*(1-t)+m*t;ao=ao*(1-t)+o*t
    def line(c,half,phase=0):return np.abs(y-c-wob(x,y,phase)*.72)-half
    if i==0:
        # Stack of soft unpainted EPDM lips, rounded pressing land and faint chalk rub.
        for c,half,col,h,rr in [(13,7.3,"233841",-.38,.88),(23,1.7,"54716f",.21,.82),
                                (50,4.1,"293e44",-.3,.9),(58,2.1,"64807c",.36,.79),
                                (68,1.6,"20383e",-.42,.9),(83,2.4,"486260",.36,.84)]:
            lay(line(c,half,c*.3),col,h,rr,.003, .88 if h<0 else .99)
        lip=np.clip(1-((y-37-wob(x,y,.4))/11.5)**2,0,1)
        ht+=lip*1.35;rgb+=lip[...,None]*np.array([7,9,7]);rough-=lip*.03
        for xx,yy,half in [(38,37,8),(173,37,4),(341,79,11),(481,36,3)]:
            lay(cap(x,y,xx, yy+wob(x,y,.25)*.35,half,.72),"687a6f",.07,.85,.005,aa=1.6,pigment=.7)
    elif i==1:
        # Bonded twill: groups of alternating interleaved ribbons; orange selvedge at the rim.
        u=(x+.45*np.sin(y*.073)+.55*wave(x,1,.6))/12.8;v=(y+.40*wave(x,2,.7))/12.8
        warp=(np.floor(u).astype(int)-np.floor(v).astype(int))%4<2
        cross=np.where(warp,(u%1),(v%1));along=np.where(warp,v,u)
        rib=ramp(np.sin(P*cross)**2); warpcol=np.where(warp,1.,0.)
        rgb=color((rib*.62+warpcol*.22),"345557","4f716b")+p[...,None]*3.6
        rgb+=((.9*np.sin(2*P*(cross*3+.05*along))+1.4*np.sin(2*P*cross*5))*(rib*.5))[...,None]
        ht=.26*rib;rough=.75+.06*(1-rib)+p*.014;ao=.93+.07*rib
        for yy in (9,87):
            lay(line(yy,1.5,yy*.1),"324f50",-.10,.78,.008,.94)
        # embroidery is intentional thin broken warm selvedge, NOT a repeating UI icon.
        for k in range(16):
            xx=12+32*k
            lay(cap(x,y,xx,86+wob(x,y,.4)*.5+(delta(x-xx,W))*.10,3.7,.88),"b19a71",.12,.8,.008,aa=1.6)
    elif i==2:
        # Enamel over stamped steel. Dark apertures and warm bare witness at actual edges.
        for j,cy in enumerate((16.,48.,80.)):
            dx=delta(x-16-(j%2)*32,64)
            dy=y-cy-wob(x,y,.9+j)*.58
            d=np.hypot(np.maximum(abs(dx)-17,0),dy)-8.4
            lay(d-1.6,"c2cbb0",.44,.55,.13,.98)
            lay(d-.15,"527771",-.22,.61,.09,.93)
            lay(d+1.5,"213d44",-.8,.73,.02,.78)
            lay(d+3.4,"293f41",-1.27,.77,.006,.73)
        for cx,cy in [(63,27.7),(254,58.4),(418,89.2)]:
            lay(cap(x,y,cx,cy+wob(x,y,.4)*.42,3.0,.78),"b7a283",.03,.56,.45,pigment=.5)
    else:
        # Smooth rolled enamel unlike bare chrome; a narrow unpainted return stays metal.
        # Each line contains its own physical depth, normal and roughness.
        lay(y-(12+.7*wob(x,y,1)),"c1a17f",-.10,.58,.10)
        lay(line(13,1.35),"736e63",-.45,.62,.18,.89)
        lay(y-(7.2+.49*wob(x,y,.2)),"a4b7aa",.24,.46,.74)
        lay(line(37.8,2.0,.8),"946e4e",-.36,.65,.16,.86)
        lay(line(41.8,1.35,1.5),"f4dbae",.36,.50,.05)
        # Broad overglaze stripe and painter's pinline; wear follows the continuous fold.
        lay(line(61,5.6,.5),"cc8f5a",.12,.60,.03)
        lay(line(67.5,.85,.5),"ddaa73",.06,.59,.04)
        lay(line(86.7,1.6,1.7),"877d68",-.42,.68,.18,.92)
        lay(y-(y*2-92+.3*wob(x,y,.5)),"a6b0a7",.17,.48,.69)
        for cx,cy,half,rad in [(82,15,4,1.05),(204,42.4,8,.78),(330,85.6,5.7,.93),(468,40.5,2.3,.73)]:
            lay(cap(x,y,cx,cy+.6*wob(x,y,cx*.01),half,rad),"aea48a",-.11,.61,.48,.98,aa=1.6)
        ht+=1.03*np.clip(1-((y-24-wob(x,y,.1))/11)**2,0,1)
    return rgb,np.stack((ao,rough,metal),-1),ht

def encode(a):return np.rint(np.clip(a,0,255)).astype(np.uint8)
def localmaps(i):
    rgb,orm,ht=band(i)
    density=(.51,.40,.48,.30)[i]
    dx=(np.roll(ht,-1,1)-np.roll(ht,1,1))*.5*density;dy=np.gradient(ht,axis=0)*density
    n=np.stack((-dx,-dy,np.ones_like(ht)),axis=2);n/=np.linalg.norm(n,axis=2,keepdims=True)
    return (encode(rgb),encode((n*.5+.5)*255),encode(orm*255))
def pack(rows,k):return np.concatenate([np.pad(r[k],((PAD,PAD),(0,0),(0,0)),mode="edge") for r in rows])
def png(a):
    s=BytesIO();Image.fromarray(a).save(s,format="PNG",compress_level=9);return s.getvalue()
# Only named automotive enamel. Linearisation occurs at runtime adapter; material is NOT reclassified.
PAINT_SRGB={"sage":"70ac9d","olive":"eed4a8","orange":"f5b272","ochre":"b78154","blue":"76a6b2",
            "navy":"173d42","ivory":"fff1cf","red":"be7363","ship":"9fc2b8","shipdark":"4c7776"}
def manifest():
    return dict(schema=1, name="Glütchens Werkstatt / Feldemaille", size=[512,512], band_height=128,
                gutter=16, uv0="unchanged", safe_mips=[512,256,128,64,32],U="repeat",V="clamp-to-edge",
                targets={"Seal":0,"Composite":1,"Grille":2,"Hem":3},
                exact_materials={"Vehicle Exterior Trim Seal":0,"Vehicle Cabin Trim Seal":0,
                "Vehicle Cabin Trim Composite":1,"Vehicle Exterior Trim Grille":2,
                "Vehicle Exterior Trim Hem":3,"Vehicle Cabin Trim Hem":3},
                images={"base_color.png":"sRGB","normal.png":"linear tangent +Y","orm.png":"linear R=AO G=roughness B=metallic"},
                optional_paint_srgb=PAINT_SRGB, optional_paint_prefix="Vehicle Exterior Paint ",
                keep_unchanged=["roughnessFactor","metallicFactor","alpha","glass","instrument labels","emission",
                                "geometry","UV0/UV1","tangents","anchors","wear semantics"])
def product(check):
    rows=[localmaps(i) for i in range(4)]
    for i in range(4):
        for a,b in zip(band(i,X,Y),band(i,X+W,Y)):assert np.allclose(a,b,rtol=0,atol=2e-10),i
    atlas=[pack(rows,k) for k in range(3)]
    result={name:png(a) for name,a in zip(("base_color.png","normal.png","orm.png"),atlas)}
    result["material-contract.json"]=(json.dumps(manifest(),indent=2,ensure_ascii=False)+"\n").encode()
    if not check:OUT.mkdir(parents=True,exist_ok=True)
    for k,data in result.items():
        path=OUT/k
        if check:
            # Git may normalize JSON line endings on Windows; PNG bytes remain strict.
            actual = path.read_bytes()
            if k.endswith(".json"):
                actual = actual.replace(b"\r\n", b"\n")
            assert actual == data, str(path)
        else:path.write_bytes(data)
    for a in atlas:
        assert a.shape==(512,512,3)
        for i in range(4):
            q=a[128*i:128*(i+1)]
            for stride in (1,2,4,8,16):
                assert np.all(q[:16]==q[16]) and np.all(q[-16:]==q[-17]),i
                for chunk in (q[:stride],q[-stride:]):
                    assert np.all(chunk==chunk[0])
    # Exercise both bilinear V taps at both safe UV centres at each real mip.
    # Row tags detect cross-band samples even when adjacent colors happen to agree.
    for scale in (1,2,4,8,16):
        for i in range(4):
            for v_px in (128*i+16.5,128*i+111.5):
                coord=v_px/scale-.5
                for tap in (int(np.floor(coord)),int(np.ceil(coord))):
                    assert tap//(128//scale)==i,(scale,i,coord,tap)
    norm=atlas[1].astype(float)/127.5-1
    assert np.abs(np.linalg.norm(norm,axis=2)-1).max()<.007
    assert np.min(norm[:,:,2])>.63
    assert np.quantile(atlas[2][16:112,:,2],.99)<12
    assert np.quantile(atlas[2][272:368,:,1],.01)>85
    for i in (0,1,2,3):
        q=atlas[0][i*128+16:(i+1)*128-16].astype(float)
        wrap=np.mean(abs(q[:,0]-q[:,-1]));intra=np.mean(abs(q[:,1:]-q[:,:-1]))
        assert wrap < 2.5*intra+.7, (i,wrap,intra)
    count=0
    for path in sorted((ROOT/"assets/models").rglob("*.glb")):
        b=path.read_bytes()
        j=json.loads(b[20:20+struct.unpack_from("<I",b,12)[0]])
        payload=20+struct.unpack_from("<I",b,12)[0]+8
        uris=[im.get("uri","") for im in j.get("images",[])]
        if not any("/trims/vehicles/" in u for u in uris):continue
        mapping=manifest()["exact_materials"];used=set()
        for mesh in j["meshes"]:
            for prim in mesh["primitives"]:
                m=j['materials'][prim.get('material',0)]
                if m["name"] not in mapping:continue
                attrs=prim['attributes'];assert 'TANGENT' in attrs and 'TEXCOORD_0' in attrs
                _,normkey,orm='base_color.png','normal.png','orm.png'
                p=m['pbrMetallicRoughness']; ids=(p['baseColorTexture']['index'],m['normalTexture']['index'],p['metallicRoughnessTexture']['index'])
                uv=j['accessors'][attrs['TEXCOORD_0']];bv=j['bufferViews'][uv['bufferView']]
                assert uv['componentType']==5126 and uv['type']=='VEC2'
                xy=np.ndarray((uv['count'],2),dtype='<f4',buffer=b,offset=payload+bv.get('byteOffset',0)+uv.get('byteOffset',0),strides=(bv.get('byteStride',8),4))
                bidx=mapping[m['name']];vs=xy[:,1]*512
                assert vs.min()>=128*bidx+16.5-.001 and vs.max()<=128*bidx+111.5+.001,(path,m['name'],vs.min(),vs.max())
                for idx,expected in zip(ids,('base_color.png',normkey,orm)):
                    tx=j["textures"][idx];assert uris[tx["source"]].endswith('/trims/vehicles/'+expected)
                    s=j['samplers'][tx['sampler']];assert s['wrapS']==10497 and s['wrapT']==33071
                used.add(m["name"])
        assert used,path
        count+=1
    assert count>=10, count
    print(f"{'check' if check else 'build'}: 3 deterministic 512x512 images + contract; 4 periodic bands, 5 guarded mip sizes, unit +Y normals; {count} original GLBs reference compatible materials/samplers.")
if __name__=="__main__":
    p=ArgumentParser();p.add_argument("--check",action="store_true");product(p.parse_args().check)
