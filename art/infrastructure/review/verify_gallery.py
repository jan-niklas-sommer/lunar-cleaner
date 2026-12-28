"""Independent static candidate geometry and standalone gallery for Cozy infrastructure.
No Bevy, rig pose, physics or runtime acceptance implied by a static pass.
Run with isolated numpy, Pillow, trimesh.
"""
from pathlib import Path
import argparse, base64, gzip, hashlib, io, json, math, re, struct, sys, tomllib
import numpy as np
import trimesh
from PIL import Image, ImageDraw
ROOT=Path(__file__).resolve().parents[3]
sys.path.insert(0,str(ROOT/'art/vegetation/review'))
import preview_check as pc

GROUPS={'robots':'Roboter','supply':'Versorgung & Automation','player':'Spieleranzüge','equipment':'Handschuhe & Jetpack','workshop':'Homebase & Werkstatt','hangar':'Hangar & Roboterstation','base':'Startbasis'}
EXPECTED={'robots':['kleiner_roboter','grosser_roboter','helper'],'supply':['gasfeld','gasanschluss','pipe','coupling','pipe_support','pipeline','solarzelle','speicher'],'player':['host','guest','host_seated','guest_seated'],'equipment':['hand_l','hand_r','jetpack'],'workshop':['workshop_left','workshop_right'],'hangar':['hangar_left','hangar_right','hangar_rear_left','hangar_rear_right'],'base':['homebase']}
LABELS={'kleiner_roboter':'Kleiner Auftauroboter','grosser_roboter':'Großer Auftauroboter','helper':'Fahrzeughelfer','gasfeld':'Gasfeld','gasanschluss':'Gasanschluss','pipe':'Rohrsegment','coupling':'Rohrmuffe','pipe_support':'Rohrstütze','pipeline':'Verteilerknoten','solarzelle':'Solarzelle','speicher':'Energiespeicher','host':'Host – Winteranzug','guest':'Gast – Winteranzug','host_seated':'Host – sitzend','guest_seated':'Gast – sitzend','hand_l':'Linker Handschuh','hand_r':'Rechter Handschuh','jetpack':'Jetpack','workshop_left':'Werkstatt links','workshop_right':'Werkstatt rechts','hangar_left':'Hangar links','hangar_right':'Hangar rechts','hangar_rear_left':'Hangar hinten links','hangar_rear_right':'Hangar hinten rechts','homebase':'Homebase – Startstation'}
OLD_GROUP={'robots':'bots','supply':'supply','player':'player','equipment':'player'}
def old_file(group,k):
    folder='jetpack' if k=='jetpack' else OLD_GROUP.get(group)
    return ROOT/'assets/models'/folder/(k+'.glb') if folder else None

def raw(path):
    b=path.read_bytes()
    magic,version,length=struct.unpack_from('<4sII',b)
    assert magic==b'glTF' and version==2 and length==len(b),path
    n,kind=struct.unpack_from('<I4s',b,12)
    assert kind==b'JSON'
    return json.loads(b[20:20+n])

def xform(node):
    if 'matrix' in node: return np.asarray(node['matrix'],float).reshape(4,4).T
    q=np.asarray(node.get('rotation',[0,0,0,1]),float); x,y,z,w=q
    R=np.array([[1-2*(y*y+z*z),2*(x*y-z*w),2*(x*z+y*w)],[2*(x*y+z*w),1-2*(x*x+z*z),2*(y*z-x*w)],[2*(x*z-y*w),2*(y*z+x*w),1-2*(x*x+y*y)]])
    M=np.eye(4); M[:3,:3]=R@np.diag(node.get('scale',[1,1,1]));M[:3,3]=node.get('translation',[0,0,0]);return M

def named_world(d):
    by_name={};nodes=d.get('nodes',[]); active=set()
    def visit(i,parent):
        if i in active: raise ValueError('cyclic GLTF parent')
        active.add(i);n=nodes[i];m=parent@xform(n);name=n.get('name','')
        if name: by_name.setdefault(name,[]).append((i,m))
        for c in n.get('children',[]):visit(c,m)
        active.remove(i)
    for i in d['scenes'][d.get('scene',0)]['nodes']:visit(i,np.eye(4))
    return by_name

def scene_parts(p,hide=True):
    s=trimesh.load(str(p),force='scene',process=False,skip_materials=False)
    parts=[]
    for node in sorted(s.graph.nodes_geometry):
        xf,name=s.graph.get(node)
        # Collider geometry is explicitly hidden by the native importer, not art.
        if hide and (str(node).startswith('COL_') or str(name).startswith('COL_')):continue
        mesh=s.geometry[name];v=trimesh.transform_points(mesh.vertices,xf); f=np.asarray(mesh.faces,dtype=np.int64)
        if f.ndim!=2 or f.shape[1]!=3 or not len(f):continue
        colors=np.tile(np.array([.50,.59,.56]),(len(f),1));vis=mesh.visual
        if hasattr(vis,'face_colors') and vis.kind in ('face','vertex'):
            colors=np.asarray(vis.face_colors)[:,:3].astype(float)/255
        elif hasattr(vis,'material'):
            m=vis.material;c=getattr(m,'baseColorFactor',None)
            if c is None:c=getattr(m,'diffuse',None)
            if c is not None:
                c=np.asarray(c,dtype=float)[:3]
                if c.max()>1:c/=255
                colors[:]=np.clip(c,0,1)
            va=getattr(vis,'vertex_attributes',{})
            if 'color' in va:
                vc=np.asarray(va['color'],float)[:,:3]
                if vc.max()>1:vc/=255
                if len(vc)==len(v):colors*=np.clip(vc[f].mean(axis=1),0,1)
        parts.append((node,v,f,colors))
    if not parts: raise ValueError('no visible triangle meshes')
    return s,parts

def load_visible(p):
    s,parts=scene_parts(p); verts=np.concatenate([x[1] for x in parts]); bmin,bmax=verts.min(axis=0),verts.max(axis=0)
    tri=np.concatenate([x[1][x[2]] for x in parts]);col=np.concatenate([x[3] for x in parts]);norm=np.cross(tri[:,1]-tri[:,0],tri[:,2]-tri[:,0]);length=np.linalg.norm(norm,axis=1);good=length>1e-10
    normals=np.zeros_like(norm);normals[good]=norm[good]/length[good,None]
    info={'triangles':int(len(tri)),'vertices':int(len(verts)),'mesh_nodes':len(parts),'bounds_min_m':bmin.tolist(),'bounds_max_m':bmax.tolist(),'height_m':float(bmax[1]-bmin[1]),'radius_m':float(np.linalg.norm(verts[:,[0,2]],axis=1).max()),'ground_named':any(x.lower()=='ground' for x in s.graph.nodes),'finite':bool(np.isfinite(verts).all()),'degenerate_faces':int((~good).sum())}
    return tri,col,normals,info
pc.load=load_visible
def check(path,old,contract):
    tri,col,norm,info=load_visible(path)
    errors=[];notes=[]
    if not info['finite']:errors.append('nonfinite visible vertices')
    if info['degenerate_faces']:errors.append('degenerate visible faces')
    d=raw(path); names=named_world(d)
    if old and old.exists():
        orig=raw(old);prev=named_world(orig)
        essentials=sorted(n for n,v in prev.items() if re.search(r'^(Ground$|Joint_|Seat_|Grip_|Nozzle($|_)|Camera($|_)|Effect($|_)|Anchor($|_)|Attach($|_)|Pivot($|_)|Socket($|_)|Contact($|_))',n,re.I))
        for n in essentials:
            if len(names.get(n,[]))!=len(prev[n]): errors.append('missing/ambiguous original anchor '+n)
            else:
                remaining=[a[1] for a in names[n]]
                for _,mat in prev[n]:
                    idx=min(range(len(remaining)),key=lambda i:np.linalg.norm(remaining[i]-mat))
                    if not np.allclose(remaining.pop(idx),mat,atol=.002,rtol=0):errors.append('original anchor world transform changed: '+n)
        if orig.get('skins'):
            if not d.get('skins'):errors.append('original skin removed')
            else:
                orig_names=sorted(tuple(orig['nodes'][i].get('name','') for i in sk['joints']) for sk in orig['skins'])
                new_names=sorted(tuple(d['nodes'][i].get('name','') for i in sk['joints']) for sk in d['skins'])
                if orig_names!=new_names:errors.append('skin joint contract differs')
        notes.append(f'{len(essentials)} named anchor candidates compared')
    if contract:
        for name,value in contract['marker_translations_xyz_m'].items():
            if len(names.get(name,[]))!=1:errors.append('contract marker missing/ambiguous '+name)
            elif np.linalg.norm(names[name][0][1][:3,3]-value)>.02:errors.append('contract marker outside 2cm '+name)
        scene,_=scene_parts(path,False)
        for collider in contract['colliders']:
            name=collider['name']
            if len(names.get(name,[]))!=1:errors.append('missing collider '+name);continue
            match=[n for n in scene.graph.nodes_geometry if n==name]
            if not match:
                errors.append('no actual collider mesh '+name);continue
            m,gn=scene.graph.get(match[0]);mesh=scene.geometry[gn].copy();mesh.apply_transform(m);mesh.merge_vertices(digits_vertex=3)
            corners=np.array(collider['corners_xyz_m']); v=np.asarray(mesh.vertices)
            if not all(np.min(np.linalg.norm(v-c,axis=1))<=.02 for c in corners):errors.append('collider corners '+name)
            if not mesh.is_watertight:errors.append('collider not closed '+name)
            if abs(abs(mesh.volume)-collider['enclosed_volume_m3'])>collider['allowed_volume_error_m3']:errors.append('collider volume '+name)
        for j in contract['moving_joints']:
            if len(names.get(j['name'],[]))!=1:errors.append('missing moving joint '+j['name'])
        notes.append(f'{len(contract["marker_translations_xyz_m"])} measured markers and {len(contract["colliders"])} actual collider bodies compared')
    # Detect true identical/reversed visible triangles independently; intentional separate mesh overlap is a separate review.
    q=np.rint(tri*1e6).astype(np.int64)
    keys=set();dupes=0
    for t in q:
        key=tuple(sorted(map(tuple,t)))
        if key in keys:dupes+=1
        keys.add(key)
    info['coincident_triangles']=dupes
    if dupes:errors.append(f'{dupes} coincident visible triangles (review source)')
    info['skin_count']=len(d.get('skins',[]));info['node_count']=len(d.get('nodes',[]))
    return info,errors,notes

def find_models(group):
    out={}
    for f in (ROOT/'art/infrastructure'/group).rglob('*.glb'):
        # Only model exports, not comparison/pose/evidence artifacts.
        if any(s.lower() in ('review','evidence','previews','poses') for s in f.relative_to(ROOT/'art/infrastructure'/group).parts[:-1]):continue
        m=re.fullmatch(r'(.+?)[_-]lod[_-]?([012])',f.stem,re.I)
        k,i=(m.group(1).lower(),int(m.group(2))) if m else (f.stem.lower(),0)
        if i in out.setdefault(k,{}):raise ValueError('duplicate LOD '+str(f))
        out[k][i]=f
    return out

def imgdata(im):
    b=io.BytesIO();im.save(b,format='JPEG',quality=84,optimize=True);return 'data:image/jpeg;base64,'+base64.b64encode(b.getvalue()).decode()

def pack(path,center,extent):
    tri,col,norm,info=load_visible(path);v=tri.reshape(-1,3)
    arr=np.zeros(len(v),dtype=[('p','<i2',(3,)),('n','i1',(3,)),('c','u1',(3,))])
    arr['p']=np.rint(np.clip((v-center)*1.7/extent,-1.,1.)*32767).astype('<i2')
    arr['n']=np.rint(np.clip(np.repeat(norm,3,axis=0),-1,1)*127).astype(np.int8)
    arr['c']=np.rint(np.clip(np.repeat(col,3,axis=0),0,1)*255).astype(np.uint8)
    return {'geom':base64.b64encode(gzip.compress(arr.tobytes(),compresslevel=6,mtime=0)).decode(),'encoding':'gzip','vertices':len(v),'metrics':info,'sha256':hashlib.sha256(path.read_bytes()).hexdigest()}

def main():
    parser=argparse.ArgumentParser();parser.add_argument('--groups',nargs='*',default=list(GROUPS));parser.add_argument('--out',required=True);parser.add_argument('--qa',default='');parser.add_argument('--html',default='');parser.add_argument('--proof-root',default='');args=parser.parse_args()
    out=Path(args.out);out.mkdir(parents=True,exist_ok=True)
    qa=json.loads(Path(args.qa).read_text(encoding='utf-8')) if args.qa else {}
    measured=tomllib.loads((ROOT/'docs/abnahme/E129-E130-station-authoring.toml').read_text(encoding='utf-8'))
    contracts={Path(c['asset_path']).stem:c for c in measured['model_assets']}
    report={};entries=[];errors=[]; cached={}
    if args.proof_root:
        for rf in Path(args.proof_root).glob('*/geometry_report.json'):
            for id,rec in json.loads(rf.read_text(encoding='utf-8')).items():
                if 'hash' in rec:cached.setdefault((id,rec['hash']),[]).append((rec,rf.parent))
    for group in args.groups:
        models=find_models(group)
        for k in EXPECTED[group]+sorted(set(models)-set(EXPECTED[group])):
            fs=models.get(k,{})
            id=group+'/'+k;old=old_file(group,k)
            entry={'id':id,'key':k,'label':LABELS.get(k,k.replace('_',' ').title()),'group':group,'groupLabel':GROUPS[group],'original':bool(old and old.exists()),'lods':{},'state':'incomplete','qa':{},'hash':None,'thumbnail':None}
            entry_errors=[];notes=[];infos={};hashes=[]
            if 0 not in fs:report[id]={'problems':['LOD0 missing']};entries.append(entry);continue
            try:
                hashes=[hashlib.sha256(p.read_bytes()).hexdigest() for i,p in sorted(fs.items())]
                digest=hashlib.sha256(''.join(hashes).encode()).hexdigest()
                prior=next(((r,folder) for r,folder in cached.get((id,digest),[]) if (folder/(group+'-'+k+'-angles.jpg')).is_file() and not r['problems']),None)
                if prior:
                    rec,folder=prior
                    infos=rec['metrics'];entry_errors=rec['problems'];notes=rec['notes']
                    sheet=Image.open(folder/(group+'-'+k+'-angles.jpg')).convert('RGB')
                    entry['thumbnail']=imgdata(sheet.crop((0,24,320,344)))
                else:
                    for i,p in sorted(fs.items()):
                        inf,issues,n=check(p,old,contracts.get(k))
                        infos[str(i)]=inf;entry_errors += [f'LOD{i} '+x for x in issues];notes+=n
                    sheet=Image.new('RGB',(960,344),(237,243,235));draw=ImageDraw.Draw(sheet)
                    for j,angle in enumerate([20,110,135]):
                        im,_=pc.render(fs[0],angle,320);sheet.paste(im,(j*320,24))
                        if j==0:entry['thumbnail']=imgdata(im)
                    draw.text((10,5),id+' / LOD0 '+str(infos['0']['triangles'])+' tris',fill=(31,55,49))
                entry['hash']=digest
                if set(fs)=={0,1,2}:
                    counts=[infos[str(i)]['triangles'] for i in range(3)]
                    if not counts[0]>counts[1]>counts[2]:entry_errors.append('LOD count not decreasing')
                sheet.save(out/(group+'-'+k+'-angles.jpg'),quality=92)
                entry['angles']=imgdata(sheet)
                if args.html:
                    evidence=[]
                    for img in (ROOT/'art/infrastructure'/group).rglob('*'):
                        if img.suffix.lower() not in ('.png','.jpg','.jpeg'):continue
                        stem=img.stem.lower()
                        if (((stem.startswith(k+'_') or stem.startswith(k+'-') or (k in ('coupling','pipe') and stem=='actual_pipe_joint')) and any(x in stem for x in ('bend','pose','closed','half','lift','detail','cutaway','fit','joint'))) or (group=='base' and stem in ('entry','underdeck','bench')) or (group=='robots' and stem=='motion')) and not ('lod1' in stem or 'lod2' in stem):
                            if 'lod1' in stem or 'lod2' in stem:continue
                            evidence.append(img)
                    evidence.sort(key=lambda i:(0 if any(x in i.stem.lower() for x in ('bend','pose','closed','lift','fit','joint')) else 1,i.name))
                    entry['extra']=[]
                    for img in evidence[:3]:
                        im=Image.open(img).convert('RGB');im.thumbnail((1040,680))
                        entry['extra'].append({'label':img.stem.replace('_',' ').replace('-',' '),'image':imgdata(im)})
                if old and old.exists() and not prior:
                    im,old_info=pc.render(old,20,320)
                    comp=Image.new('RGB',(640,344),(237,243,235));comp.paste(im,(0,24))
                    comp.paste(pc.render(fs[0],20,320)[0],(320,24))
                    dd=ImageDraw.Draw(comp);dd.text((10,4),'EXISTING',fill=(31,55,49));dd.text((330,4),'CANDIDATE',fill=(31,55,49))
                    comp.save(out/(group+'-'+k+'-compare.jpg'),quality=92)
                if args.html:
                    b=infos['0'];lo=np.array(b['bounds_min_m']);hi=np.array(b['bounds_max_m']);center=(lo+hi)/2;extent=max(np.max(hi-lo),.001)
                    for i,p in sorted(fs.items()):entry['lods'][str(i)]=pack(p,center,extent)
                    if old and old.exists():entry['old']=pack(old,center,extent)
                entry['state']='ready';entry['qa']=qa.get(id,{}) if qa.get(id,{}).get('hash')==digest else {}
                if entry_errors and entry['qa'].get('status')=='approved':raise ValueError('approved entry has validation errors '+id)
                report[id]={'hash':digest,'paths':{str(i):p.relative_to(ROOT).as_posix() for i,p in fs.items()},'metrics':infos,'problems':entry_errors,'notes':sorted(set(notes))}
            except Exception as e:
                entry['state']='error';errors.append(id+': '+str(e));report[id]={'problems':[str(e)]}
            entries.append(entry);print(id,report[id].get('problems'),flush=True)
    (out/'geometry_report.json').write_text(json.dumps(report,indent=2,ensure_ascii=False),encoding='utf-8')
    if args.html:
        data={'entries':entries,'groups':[{'id':g,'label':GROUPS[g],'target':len(EXPECTED[g])+len(set(find_models(g))-set(EXPECTED[g]))} for g in args.groups],'generated_at':__import__('datetime').datetime.now().astimezone().isoformat(),'errors':errors}
        ref=ROOT/'art/vegetation/review/evidence/gallery-desktop.png'
        if ref.exists():
            im=Image.open(ref).convert('RGB');im.thumbnail((1200,640));data['reference']=imgdata(im)
        template=(ROOT/'art/vegetation/review/gallery_template.html').read_text(encoding='utf-8').replace('Natur-Feldbuch','Eisplanet · Werkstatt-Feldbuch').replace('Eigenständige Cozy-Naturmodelle','Cozy-Roboter, Spieler, Automation und Gebäude').replace('lunar-natur-freigaben-v2','lunar-infrastructure-freigaben-v1').replace('lunar-vegetation-approval-v1','lunar-infrastructure-approval-v1').replace('lunar-vegetation-freigaben.json','lunar-infrastructure-freigaben.json').replace('Bestehende echte E92-Szene als Stil- und Maßstabsreferenz.','Bereits freigegebene Cozy-Naturmodelle als Stilreferenz.').replace('Terrain-/Eis-Freilegung, Laufzeitkontakt- und LOD-Wechselprüfung','Echtspiel-Import, Bewegungs-, Kollisions- und LOD-Wechselprüfung')
        template=template.replace('function loadGeometry(m){verts=0;','let loadSerial=0;async function loadGeometry(m){let serial=++loadSerial;verts=0;')
        template=template.replace("let dv=new DataView(bytes.buffer),out=new Float32Array(m.vertices*9);", "if(m.encoding==='gzip'){try{if(typeof DecompressionStream==='undefined')throw new Error('gzip unavailable');let stream=new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip'));bytes=new Uint8Array(await new Response(stream).arrayBuffer());}catch(e){if(serial===loadSerial){canvas.style.display='none';$('#fallback').style.display='block';$('#fallback').src=selected?.thumbnail||'';}return}}if(serial!==loadSerial)return;let dv=new DataView(bytes.buffer,bytes.byteOffset,bytes.byteLength),out=new Float32Array(m.vertices*9);")
        template=template.replace('<p class="smallnote" id="hash"></p>','<details class="panel reference" id="detailsMore"><summary>Detail- und Bewegungsnachweise</summary><div id="extraEvidence"></div></details><p class="smallnote" id="hash"></p>')
        template=template.replace("showModel();showQA();renderCards()}", "let extraBox=$('#extraEvidence');extraBox.replaceChildren();for(let x of e.extra||[]){let title=document.createElement('p');title.className='smallnote';title.textContent=x.label;let img=document.createElement('img');img.src=x.image;img.alt=x.label;img.style.width='100%';img.loading='lazy';extraBox.append(title,img)}$('#detailsMore').style.display=e.extra?.length?'block':'none';showModel();showQA();renderCards()}")
        Path(args.html).write_text(template.replace('/*__ASSET_DATA__*/',json.dumps(data,ensure_ascii=False,separators=(',',':')).replace('<','\\u003c')),encoding='utf-8')
    print('Reported',len(report),'models; import failures',errors,flush=True)
if __name__=='__main__':main()
