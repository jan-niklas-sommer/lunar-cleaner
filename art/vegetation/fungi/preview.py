#!/usr/bin/env python3
"""CPU GLB preview (smooth normals, actual linear COLOR_0, depth visibility).
Requires shared preview deps numpy and Pillow; not Bevy/motion proof.
"""
import argparse,json,math,struct
from pathlib import Path
import numpy as np
from PIL import Image,ImageDraw
from build import HERE,SPECS


def load(p):
    blob=p.read_bytes();jlen=struct.unpack_from('<I',blob,12)[0];doc=json.loads(blob[20:20+jlen]);buf=blob[28+jlen:]
    def read(idx):
        a=doc['accessors'][idx];v=doc['bufferViews'][a['bufferView']];n={'SCALAR':1,'VEC2':2,'VEC3':3,'VEC4':4}[a['type']]
        dtype='<f4' if a['componentType']==5126 else '<u4';return np.frombuffer(buf,dtype=dtype,count=a['count']*n,offset=v.get('byteOffset',0)+a.get('byteOffset',0)).reshape((-1,n))
    attrs=doc['meshes'][0]['primitives'][0]['attributes'];v=read(attrs['POSITION']);n=read(attrs['NORMAL']);c=read(attrs['COLOR_0'])[:,:3]
    t=[];norm=[];col=[];em=[]
    for prim in doc['meshes'][0]['primitives']:
        f=read(prim['indices']).reshape((-1,3));m=doc['materials'][prim['material']]
        t.append(v[f]);norm.append(n[f]);col.append(c[f]*np.asarray(m['pbrMetallicRoughness']['baseColorFactor'][:3]));em.append(np.tile(m.get('emissiveFactor',[0,0,0]),(len(f),1)))
    return map(np.concatenate,(t,norm,col,em))


def srgb(a):
    a=np.clip(a,0,1);return np.where(a<.0031308,12.92*a,1.055*(a**(1/2.4))-.055)*255


def render(p,angle,elev,size,scale,mid_world):
    t,n,c,em=load(p);a,b=math.radians(angle),math.radians(elev)
    cam=np.array([math.cos(b)*math.sin(a),math.sin(b),math.cos(b)*math.cos(a)])
    right=np.cross([0,1,0],cam);right/=np.linalg.norm(right);up=np.cross(cam,right)
    center=np.array([0,mid_world,0]);v=t-center
    xy=np.stack([v@right,v@up],axis=-1);pr=xy*scale+size/2;pr[:,:,1]=size-pr[:,:,1];zz=v@cam
    depth=np.full((size,size),-np.inf);buf=np.full((size,size,3),[218,230,224],np.uint8)
    ground_y=size/2-(np.array([0,-mid_world,0])@up)*scale
    if elev>=0 and 0<=ground_y<size:buf[int(ground_y):,:,:]=[198,215,193]
    sun=np.array([-.45,.85,.35]);sun/=np.linalg.norm(sun)
    fill=np.array([.88,.18,-.44]);fill/=np.linalg.norm(fill)
    for q,d,ns,cs,e in zip(pr,zz,n,c,em):
        x0=max(0,int(np.floor(q[:,0].min())));x1=min(size-1,int(np.ceil(q[:,0].max())));y0=max(0,int(np.floor(q[:,1].min())));y1=min(size-1,int(np.ceil(q[:,1].max())))
        if x0>x1 or y0>y1:continue
        u=q[1]-q[0];w=q[2]-q[0];den=u[0]*w[1]-u[1]*w[0]
        if abs(den)<1e-8:continue
        yy,xx=np.mgrid[y0:y1+1,x0:x1+1];x=xx+.5-q[0,0];y=yy+.5-q[0,1]
        b=(x*w[1]-y*w[0])/den; cc=(u[0]*y-u[1]*x)/den;aa=1-b-cc
        dep=aa*d[0]+b*d[1]+cc*d[2];sl=np.s_[y0:y1+1,x0:x1+1];mask=(aa>=-1e-6)&(b>=-1e-6)&(cc>=-1e-6)&(dep>depth[sl]);
        if not mask.any():continue
        bary=np.stack([aa[mask],b[mask],cc[mask]],axis=1);normal=bary@ns;normal/=np.linalg.norm(normal,axis=1)[:,None];color=bary@cs
        shade=.48+.53*np.maximum(0,normal@sun)+.14*np.maximum(0,normal@fill)
        color=color*shade[:,None]+e
        depth[sl][mask]=dep[mask];buf[sl][mask]=srgb(color).astype(np.uint8)
    return Image.fromarray(buf)


def main():
    ap=argparse.ArgumentParser();ap.add_argument('--only',choices=SPECS);ap.add_argument('--size',type=int,default=300);a=ap.parse_args()
    m=json.loads((HERE/'manifest.json').read_text());size=a.size
    for key in [a.only] if a.only else list(SPECS):
        rows=m['models'][key]['lods'];s=rows[0];mid=(s['height_m']+s['min_y_m'])/2
        scale=(size-34)/max(s['height_m']-s['min_y_m'],2*s['footprint_radius_m'])*.97
        sheet=Image.new('RGB',(size*3,(size+30)*3),(244,241,229));draw=ImageDraw.Draw(sheet)
        for i,row in enumerate(rows):
            dy=i*(size+30);draw.text((8,dy+8),f"{key} · LOD{i} · {row['triangles']} triangles",fill=(35,56,48))
            for j,(angle,elev) in enumerate([(30,12),(140,30),(245,-20)]):
                im=render(HERE/row['path'],angle,elev,size,scale,mid);sheet.paste(im,(j*size,dy+30))
        out=HERE/'review'/(key+'_smooth.png');sheet.save(out)
        print(out.name)
if __name__=='__main__':main()
