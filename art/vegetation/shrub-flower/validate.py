#!/usr/bin/env python3
"""Deterministic checks on authored part topology and exported glTF payloads."""
import collections, json, math, struct, hashlib
from pathlib import Path
from build import Form,TARGET,ORIGINAL,shrub,plant,fern,berry_bush,cross,dot,norm,sub,add,mul,unit
HERE=Path(__file__).parent

def inspect_glb(path,row):
    blob=path.read_bytes(); magic,ver,size,jlen,jtag=struct.unpack_from('<5I',blob)
    assert (magic,ver,size,jtag)==(0x46546c67,2,len(blob),0x4e4f534a)
    d=json.loads(blob[20:20+jlen]);offset=20+jlen;bn,bt=struct.unpack_from('<2I',blob,offset); assert bt==0x004e4942
    raw=blob[offset+8:offset+8+bn]
    assert d['nodes'][0]=={'name':'Ground','children':[1]}
    assert hashlib.sha256(blob).hexdigest()==row['sha256']
    def get(idx):
        a=d['accessors'][idx];v=d['bufferViews'][a['bufferView']];off=v['byteOffset'];ct=a['componentType'];typ=a['type'];fmt={5125:'I',5126:'f'}[ct];n={'SCALAR':1,'VEC2':2,'VEC3':3}[typ];return list(struct.iter_unpack('<'+fmt*n,raw[off:off+4*n*a['count']]))
    allp=[]; tris=0; seen=set();bad=0; normal_error=0
    for pr in d['meshes'][0]['primitives']:
        p=get(pr['attributes']['POSITION']); n=get(pr['attributes']['NORMAL']); uv=get(pr['attributes']['TEXCOORD_0']); i=[x[0] for x in get(pr['indices'])];assert len(i)%3==0
        assert len(p)==len(n)==len(uv)
        for v in p+n+uv:assert all(math.isfinite(x) for x in v)
        for k in range(0,len(i),3):
            a,b,c=(p[x] for x in i[k:k+3]); cr=cross(sub(b,a),sub(c,a)); l=norm(cr)
            if l<1e-10:bad+=1
            for x in i[k:k+3]:
                normal_error=max(normal_error,abs(norm(n[x])-1))
                if dot(cr,n[x])<=0:raise ValueError(f'{path.name}: normal/winding disagreement')
            q=tuple(sorted(tuple(round(v,6) for v in x) for x in (a,b,c)))
            assert q not in seen;seen.add(q);tris+=1
        allp+=p
    assert bad==0 and tris==row['triangles'] and normal_error<1e-5
    top,rad,low=TARGET[row['key']]
    ma=max(x[1] for x in allp); mi=min(x[1] for x in allp); r=max(math.hypot(x[0],x[2]) for x in allp)
    assert max(abs(ma-top),abs(mi-low),abs(r-rad))<1e-6
    return {'triangles':tris,'degenerate_faces':bad,'duplicate_faces':0,'max_normal_length_error':normal_error,'bounds_match':True}

def point_dist(p,tri):
    a,b,c=tri;ab=sub(b,a);ac=sub(c,a);n=unit(cross(ab,ac));h=dot(sub(p,a),n);proj=sub(p,mul(n,h));v=sub(proj,a)
    den=dot(ab,ab)*dot(ac,ac)-dot(ab,ac)**2
    if den>1e-18:
        u=(dot(ac,ac)*dot(v,ab)-dot(ab,ac)*dot(v,ac))/den;w=(dot(ab,ab)*dot(v,ac)-dot(ab,ac)*dot(v,ab))/den
        if u>=0 and w>=0 and u+w<=1:return abs(h)
    distances=[]
    for i,j in ((a,b),(b,c),(c,a)):
        e=sub(j,i);t=max(0,min(1,dot(sub(p,i),e)/max(1e-16,dot(e,e))));distances.append(norm(sub(p,add(i,mul(e,t)))))
    return min(distances)

def inside(p,tris):
    # Odd-even ray through closed consistently wound parent volume.
    direction=unit((1,.317,.123)); hits=[]
    for a,b,c in tris:
        e1=sub(b,a);e2=sub(c,a);h=cross(direction,e2);det=dot(e1,h)
        if abs(det)<1e-13:continue
        f=1/det;s=sub(p,a);u=f*dot(s,h)
        if u<-1e-8 or u>1+1e-8:continue
        q=cross(s,e1);v=f*dot(direction,q);t=f*dot(e2,q)
        if v>=-1e-8 and u+v<=1+1e-8 and t>1e-8:hits.append(round(t,8))
    return len(set(hits))%2==1

def check_parts(key,lod):
    f=Form(key,lod)
    if key.startswith('bush'):shrub(f,key=='bush_flowering')
    elif key=='fern':fern(f)
    elif key=='berry_bush':berry_bush(f)
    else:plant(f,key=='alpine_flower_carpet')
    f.normalize();parts=collections.defaultdict(list)
    for arr in f.tris.values():
        for a,b,c,p in arr:parts[p].append((a,b,c))
    failed=[]; orientation_errors=0; nonmanifold_edges=0
    for k,triangles in parts.items():
        edges=collections.defaultdict(list);vol=0
        for a,b,c in triangles:
            vol+=dot(a,cross(b,c))/6
            a,b,c=(tuple(round(v,8) for v in p) for p in (a,b,c))
            for i,j in ((a,b),(b,c),(c,a)):edges[tuple(sorted((i,j)))].append(i<j)
        bad=[e for e,o in edges.items() if len(o)!=2]; wrong=[e for e,o in edges.items() if len(o)==2 and o[0]==o[1]]
        if bad or wrong or vol<=0:failed.append((f.parts[k]['name'],len(bad),len(wrong),vol))
        nonmanifold_edges+=len(bad);orientation_errors+=len(wrong)
    joints=[]; maxgap=0; base_roots=0; joint_fail=[]
    for q in f.parts:
        p=q['joint']; parent=q['parent']
        if parent is None:
            base_roots+=1
            if min(t[i][1] for t in parts[q['id']] for i in range(3))>=0:joint_fail.append((q['name'],'above-ground root'))
            continue
        gap=min(point_dist(p,tri) for tri in parts[parent]); supported=inside(p,parts[parent]) or gap<=.0025
        if not supported:
            # Authoring allows small overlap between child base volume and parent
            # even if center lies just outside. Test actual child vertices near base.
            samples=[v for t in parts[q['id']] for v in t if norm(sub(v,p))<=.016]
            supported=any(inside(v,parts[parent]) or min(point_dist(v,t) for t in parts[parent])<=.001 for v in samples)
        maxgap=max(maxgap,gap if not inside(p,parts[parent]) else 0)
        if not supported:joint_fail.append((q['name'],f.parts[parent]['name'],round(gap,6)))
        joints.append(supported)
    return {'component_count':len(parts),'nonmanifold_edges':nonmanifold_edges,'inconsistent_component_edges':orientation_errors,'failed_components':failed,'root_components':base_roots,'joint_count':len(joints),'supported_joints':sum(joints),'max_outside_joint_center_gap_m':round(maxgap,6),'failed_joints':joint_fail}

def main():
    d=json.loads((HERE/'manifest.json').read_text()); result=[]
    for row in d['models']:
        v=inspect_glb(HERE/row['file'],row);p=check_parts(row['key'],row['lod']);result.append({'file':row['file'],**v,**p});print(row['file'],'topology',p['nonmanifold_edges'],p['inconsistent_component_edges'],'failed:',len(p['failed_components']),p['failed_components'][:3],'joints',p['supported_joints'],p['joint_count'],p['failed_joints'][:4])
    for key in TARGET:
        a=[r['triangles'] for r in d['models'] if r['key']==key]; assert a[0]>a[1]>a[2]
    (HERE/'validation.json').write_text(json.dumps({'models':result,'certificate':'Scoped static checks only; Bevy visual runtime gate remains open.'},indent=2)+'\n')
    if any(x['failed_components'] or x['failed_joints'] for x in result):raise SystemExit('component topology check failed')
if __name__=='__main__':main()
