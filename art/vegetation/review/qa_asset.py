#!/usr/bin/env python3
import argparse,hashlib,json,pathlib,re,sys
import numpy as np
import trimesh
import preview_check as pc
from gallery_build import GROUPS,EXISTING,get_models

def geometry_check(p):
    tri,col,norm,info=pc.load(p)
    scene=trimesh.load(p,force='scene',process=False)
    problems=[]
    if not info['finite']:problems.append('nonfinite vertices')
    if info['degenerate_faces']:problems.append('degenerate triangles')
    if not info['ground_named']:problems.append('Ground absent')
    else:
        t,_=scene.graph.get(next(x for x in scene.graph.nodes if x.lower()=='ground'))
        if not np.allclose(t,np.eye(4),atol=1e-5):problems.append('Ground nonidentity')
    # Detect identical/reversed coincident triangles by exact quantized coordinate keys;
    # deliberate biological junction contact is reviewed separately, never universally proven by this check.
    q=np.rint(tri*1e6).astype(np.int64)
    uniq=set(); duplicates=0
    for t in q:
        key=tuple(sorted(map(tuple,t)))
        if key in uniq:duplicates+=1
        uniq.add(key)
    if duplicates:problems.append(f'{duplicates} coincident duplicate triangles')
    return info,problems

def run(base,source,groups):
    report={}
    for group in groups:
        for k,fs in sorted(get_models(base,group).items()):
            id=group+'/'+k;problems=[];infos=[];hashes=[]
            if set(fs)!=set(range(3)):problems.append('missing LOD')
            for i,p in sorted(fs.items()):
                try:
                    inf,issues=geometry_check(p);infos.append(inf);hashes.append(hashlib.sha256(p.read_bytes()).hexdigest());problems += [f'LOD{i} {x}' for x in issues]
                except Exception as e:problems.append(f'LOD{i} parse: {e}')
            if len(infos)==3:
                t=[i['triangles'] for i in infos]
                if not t[0]>t[1]>t[2]:problems.append('LOD triangle reductions not progressive')
                if t[2]>t[0]*.60:problems.append('LOD2 too costly')
                for i,inf in enumerate(infos[1:],1):
                    for field in ('height_m','radius_m'):
                        if abs(inf[field]-infos[0][field])>max(.008,infos[0][field]*.10):problems.append(f'LOD{i} {field} differs >10%')
                old=source/'assets/nature/models'/f'{k}.glb'
                if old.exists():
                    *_,orig=pc.load(old)
                    for i,inf in enumerate(infos):
                        for actual,ref,label in ((inf['bounds_max_m'][1],orig['bounds_max_m'][1],'top'),(inf['radius_m'],orig['radius_m'],'radius')):
                            if abs(actual-ref)>max(.005,abs(ref)*.055):problems.append(f'LOD{i} existing {label} differs >5.5%')
                elif any(i['bounds_min_m'][1]>.005 for i in infos):problems.append('new model floats above ground')
            digest=hashlib.sha256(''.join(hashes).encode()).hexdigest() if len(hashes)==3 else None
            report[id]={'hash':digest,'metrics':[{k:v for k,v in x.items() if k!='file'} for x in infos],'problems':problems}
    return report

def main():
    ap=argparse.ArgumentParser();ap.add_argument('--base',required=True);ap.add_argument('--source',required=True);ap.add_argument('--out',required=True);ap.add_argument('groups',nargs='*');a=ap.parse_args();g=a.groups or [x[0] for x in GROUPS];out=run(pathlib.Path(a.base),pathlib.Path(a.source),g);pathlib.Path(a.out).write_text(json.dumps(out,indent=2));
    for name,e in out.items():print(name,','.join(str(m['triangles']) for m in e['metrics']), 'PASS' if not e['problems'] else '; '.join(e['problems']))
if __name__=='__main__':main()
