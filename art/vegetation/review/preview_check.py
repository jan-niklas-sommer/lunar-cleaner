#!/usr/bin/env python3
"""CPU orthographic GLB preview with depth buffer and mesh diagnostics. Not Bevy/PBR proof."""
import argparse, json, math, pathlib
import numpy as np
import trimesh
from PIL import Image, ImageDraw, ImageFont

def load(p):
    s=trimesh.load(str(p),force='scene',process=False,skip_materials=False)
    parts=[]
    for node in sorted(s.graph.nodes_geometry):
        xform, name=s.graph.get(node)
        mesh=s.geometry[name]
        v=trimesh.transform_points(mesh.vertices,xform)
        f=np.asarray(mesh.faces,dtype=np.int64)
        if f.ndim!=2 or f.shape[1]!=3 or not len(f): continue
        colors=np.tile(np.array([.48,.57,.45]),(len(f),1))
        vis=mesh.visual
        if hasattr(vis,'face_colors') and vis.kind in ('face','vertex'):
            colors=np.asarray(vis.face_colors)[:,:3].astype(float)/255
        elif hasattr(vis,'material'):
            m=vis.material
            c=getattr(m,'baseColorFactor',None)
            if c is None: c=getattr(m,'diffuse',None)
            if c is not None:
                c=np.asarray(c,dtype=float)[:3]
                if c.max()>1: c/=255
                colors[:]=np.clip(c,0,1)
            va=getattr(vis,'vertex_attributes',{})
            if 'color' in va:
                vc=np.asarray(va['color'],dtype=float)[:,:3]
                if vc.max()>1: vc/=255
                if len(vc)==len(v): colors*=np.clip(vc[f].mean(axis=1),0,1)
        parts.append((node,v,f,colors))
    if not parts: raise ValueError(f'No triangles in {p}')
    verts=np.concatenate([x[1] for x in parts]); bmin,bmax=verts.min(axis=0),verts.max(axis=0)
    tri=np.concatenate([x[1][x[2]] for x in parts]); col=np.concatenate([x[3] for x in parts]);
    norm=np.cross(tri[:,1]-tri[:,0],tri[:,2]-tri[:,0]); lengths=np.linalg.norm(norm,axis=1); good=lengths>1e-10
    normals=np.zeros_like(norm); normals[good]=norm[good]/lengths[good,None]
    info={'file':str(p),'triangles':int(len(tri)),'vertices':int(len(verts)),'mesh_nodes':len(parts),'bounds_min_m':bmin.tolist(),'bounds_max_m':bmax.tolist(),'height_m':float(bmax[1]-bmin[1]),'radius_m':float(np.linalg.norm(verts[:,[0,2]],axis=1).max()),'ground_named':any(x.lower()=='ground' for x in s.graph.nodes),'finite':bool(np.isfinite(verts).all()),'degenerate_faces':int((~good).sum())}
    return tri,col,normals,info

def render(p,angle=0,size=360,scale=None):
    tri,col,norm,info=load(p)
    a=math.radians(angle); elev=math.radians(15 if angle!=135 else 34)
    cam=np.array([math.cos(elev)*math.sin(a),math.sin(elev),math.cos(elev)*math.cos(a)])
    right=np.cross(np.array([0.,1.,0.]),cam);right/=np.linalg.norm(right);up=np.cross(cam,right)
    flat=tri.reshape(-1,3); xy=np.stack([flat@right,flat@up],1); z=flat@cam
    lo,hi=xy.min(0),xy.max(0); span=max(float((hi-lo).max()),.01)
    factor=(size-34)/(scale or span); mid=(lo+hi)/2
    pr=((xy-mid)*factor+size/2).reshape(-1,3,2);pr[:,:,1]=size-pr[:,:,1];zz=z.reshape(-1,3)
    key=np.array([-.45,.85,.35]);key/=np.linalg.norm(key)
    light=.42+.52*np.maximum(0,norm@key)+.08*np.maximum(0,-norm@right)
    linear=np.clip(col*light[:,None],0,1)
    rgb=(np.where(linear<=.0031308,12.92*linear,1.055*np.power(linear,1/2.4)-.055)*255).astype(np.uint8)
    buf=np.full((size,size,3),[219,231,228],np.uint8); depth=np.full((size,size),-np.inf)
    ground_y=size-(0-mid[1])*factor-size/2
    x0=max(0,int(ground_y));
    if x0<size:buf[x0:,:,:]=[198,209,204]
    # Per-triangle true depth test; no painter-order false overlap.
    for q,d,c in zip(pr,zz,rgb):
        xmin=max(0,int(math.floor(q[:,0].min()))); xmax=min(size-1,int(math.ceil(q[:,0].max()))); ymin=max(0,int(math.floor(q[:,1].min()))); ymax=min(size-1,int(math.ceil(q[:,1].max())))
        if xmin>xmax or ymin>ymax: continue
        u=q[1]-q[0];v=q[2]-q[0];den=u[0]*v[1]-u[1]*v[0]
        if not np.isfinite(den) or abs(den)<1e-8:continue
        yy,xx=np.mgrid[ymin:ymax+1,xmin:xmax+1];x=xx+.5-q[0,0];y=yy+.5-q[0,1]
        b=(x*v[1]-y*v[0])/den; cc=(u[0]*y-u[1]*x)/den;aa=1-b-cc
        dep=aa*d[0]+b*d[1]+cc*d[2]; sl=np.s_[ymin:ymax+1,xmin:xmax+1];mask=(aa>=-1e-6)&(b>=-1e-6)&(cc>=-1e-6)&(dep>depth[sl]);depth[sl][mask]=dep[mask];buf[sl][mask]=c
    return Image.fromarray(buf), info

def main():
    ap=argparse.ArgumentParser();ap.add_argument('paths',nargs='+');ap.add_argument('--out',required=True);ap.add_argument('--size',type=int,default=300);a=ap.parse_args()
    out=pathlib.Path(a.out);out.mkdir(parents=True,exist_ok=True);size=a.size;cols=3;rows=len(a.paths);sheet=Image.new('RGB',(cols*size,rows*(size+26)),(242,243,235)); draw=ImageDraw.Draw(sheet); reports=[]
    for i,p in enumerate(a.paths):
        for j,angle in enumerate([20,110,135]):
            im,info=render(p,angle,size);sheet.paste(im,(j*size,i*(size+26)+26))
            if j==0:reports.append(info)
        draw.text((8,i*(size+26)+5),f'{pathlib.Path(p).stem}  |  {info["triangles"]} tris  |  H={info["height_m"]:.2f}m  R={info["radius_m"]:.2f}m',fill=(28,50,45))
    sheet.save(out/'review.png');(out/'metrics.json').write_text(json.dumps(reports,indent=2)); print(json.dumps(reports,indent=2))
if __name__=='__main__':main()
