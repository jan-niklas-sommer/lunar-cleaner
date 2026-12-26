"""Apply the Frostline trim to native Bunsenbrenner geometry (glTF, no external libraries).
Running this file rebuilds only this tool from its authoritative mesh source; running
tools/make_hand_models.py invokes apply() on the same fresh geometry.
"""
import json, math, struct, sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[4]
def vec_sub(a,b): return tuple(x-y for x,y in zip(a,b))
def dot(a,b): return sum(x*y for x,y in zip(a,b))
def mul(a,x): return tuple(v*x for v in a)
def unit(a):
    s=math.sqrt(dot(a,a))
    if s<1e-10: raise ValueError("Degenerate tangent")
    return mul(a,1/s)
def cross(a,b): return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def collar_distance(z):
    # Function of axial position in metres. Integrate along the actual stepped
    # surface, so the cone shoulder does not acquire a stretched groove.
    rings=((-0.015,.030),(-.012,.037),(.008,.045),(.021,.047))
    distance=0.
    for (za,ra),(zb,rb) in zip(rings,rings[1:]):
        distance+=max(0.,min(1.,(z-za)/(zb-za)))*math.hypot(zb-za,rb-ra)
    return distance

def apply(path):
    raw=Path(path).read_bytes()
    js_len=struct.unpack_from('<I',raw,12)[0]
    doc=json.loads(raw[20:20+js_len]); buf=bytearray(raw[28+js_len:])
    def values(index,n):
        a=doc['accessors'][index]; view=doc['bufferViews'][a['bufferView']]
        off=view.get('byteOffset',0)+a.get('byteOffset',0)
        return list(struct.iter_unpack('<'+'f'*n,buf[off:off+4*n*a['count']]))
    def add(data,n):
        while len(buf)%4: buf.append(0)
        start=len(buf); buf.extend(b''.join(struct.pack('<'+'f'*n,*v) for v in data))
        vi=len(doc['bufferViews']); doc['bufferViews'].append(dict(buffer=0,byteOffset=start,byteLength=len(buf)-start,target=34962))
        ai=len(doc['accessors']);doc['accessors'].append(dict(bufferView=vi,componentType=5126,count=len(data),type=f"VEC{n}"));return ai
    assert 'textures' not in doc, 'use a freshly generated mesh'
    doc['images']=[dict(uri='../../materials/trims/common/'+k+'.png') for k in ('base_color','normal','orm')]
    doc['samplers']=[dict(magFilter=9729,minFilter=9987,wrapS=10497,wrapT=33071)]
    doc['textures']=[dict(source=i,sampler=0) for i in range(3)]
    m_id=len(doc['materials'])
    doc['materials'].append(dict(name='Iceworks / Frostline enamel + steel',pbrMetallicRoughness=dict(
        baseColorTexture=dict(index=0),metallicRoughnessTexture=dict(index=2),metallicFactor=1,roughnessFactor=1),
        normalTexture=dict(index=1,scale=.65),occlusionTexture=dict(index=2,strength=.75)))
    # Dominant surfaces carry a whole coherent row. Local physical planar charts meet
    # under the rolled corners. The round nose uses its own seam-split cylindrical chart.
    for mesh in doc['meshes']:
        name=mesh['name']
        if name not in {'Body','VentCassette','InsetBand','RetainingFerrule'}: continue
        p=mesh['primitives'][0];a=p['attributes']
        pos=values(a['POSITION'],3);norms=values(a['NORMAL'],3)
        uvs=[]; tangents=[]
        for i in range(0,len(pos),3):
            n=norms[i]
            axis=max(range(3),key=lambda j:abs(n[j]))
            sign=1 if n[axis]>=0 else -1
            if name=='Body':
                if axis==0: row=0; direction=(0,0,sign); down=(0,-1,0); mid=(0,.055,-.055); density=740; xoff=57-42*sign
                elif axis==1: row=0;direction=(0,0,-1);down=(sign,0,0);mid=(0,.055,-.055);density=740; xoff=384
                else: row=0;direction=(sign,0,0);down=(0,-1,0);mid=(0,.055,-.055);density=760;xoff=172
            elif name=='VentCassette':
                row=2;mid=(0,.115,-.057);density=920
                # One centered uninterrupted bank above, clean dark folded edges.
                direction=((0,0,sign),(0,0,-1),(sign,0,0))[axis]
                down=((0,-1,0),(sign,0,0),(0,-1,0))[axis]
                xoff=65 if n[1] > .995 else 384  # actual top face only: no punched holes in bevel/underside

            elif name=='InsetBand':
                row=1; mid=(0,.064,-.09);density=1050;xoff=26 if axis==0 else 384
                direction=((0,0,sign),(1,0,0),(sign,0,0))[axis]
                down=((0,-1,0),(0,0,sign),(0,-1,0))[axis]
            else:  # physically nested, brushed nickel ferrule behind the nozzle socket
                row=3; mid=(0,.045,-.166);density=996;xoff=144
                direction=((0,0,sign),(1,0,0),(sign,0,0))[axis]
                down=((0,-1,0),(0,0,sign),(0,-1,0))[axis]
            tri=[vec_sub(v,mid) for v in pos[i:i+3]]
            uv=[((xoff+density*dot(v,direction))/512,(row*128+64+density*dot(v,down))/512) for v in tri]
            if name=='RetainingFerrule':
                if abs(n[2]) < .999:   # cylinder and bevel; seam split in unindexed vertices
                    angles=[math.atan2(v[1],v[0])/math.tau for v in tri]
                    angles=[theta+round(angles[0]-theta) for theta in angles]
                    uv=[(theta*.5,(3*128+64+(collar_distance(v[2])-collar_distance(0))*996)/512) for theta,v in zip(angles,tri)]
                else:                  # concealed end disks, bounded, nondegenerate planar chart
                    uv=[((160+v[0]*700)/512,(3*128+64+v[1]*700)/512) for v in tri]
            assert all(row*128+16<=v*512<=row*128+112 for u,v in uv), (name,row,uv)
            # Exactly orthogonal to the exported normal even on chamfered/oblique faces.
            e0=vec_sub(tri[1],tri[0]);e1=vec_sub(tri[2],tri[0]);s0,t0=vec_sub(uv[1],uv[0]);s1,t1=vec_sub(uv[2],uv[0]);det=s0*t1-s1*t0
            assert abs(det)>1e-12
            t=unit(mul(vec_sub(mul(e0,t1),mul(e1,t0)),1/det))
            b=mul(vec_sub(mul(e1,s0),mul(e0,s1)),1/det); handed=1 if dot(cross(n,t),b)>0 else -1
            tangents.extend([(*t,handed)]*3);uvs.extend(uv)
        a['TEXCOORD_0']=add(uvs,2);a['TANGENT']=add(tangents,4);p['material']=m_id
    doc['buffers'][0]['byteLength']=len(buf)
    encoded=json.dumps(doc,separators=(',',':'),ensure_ascii=True).encode();encoded+=b' '*(-len(encoded)%4)
    Path(path).write_bytes(struct.pack('<4sII',b'glTF',2,28+len(buf)+len(encoded))+
        struct.pack('<I4s',len(encoded),b'JSON')+encoded+struct.pack('<I4s',len(buf),b'BIN\0')+buf)
if __name__=='__main__':
    sys.dont_write_bytecode=True
    sys.path.insert(0,str(ROOT/'tools'))
    import make_hand_models as src
    next(m for m in src.early_models() if m.key=='bunsenbrenner').export()
