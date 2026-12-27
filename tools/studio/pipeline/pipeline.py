"""E188 native end-to-end pipeline using E167/E173/E174/E175, no production writes.

prepare (CPU) -> render (GPU) -> actual review -> curate (CPU) -> final-view (GPU).
Run the same sequence in two *new* absolute output folders. No path rewrites by hand.
"""
import argparse,collections,copy,hashlib,json,math,os,re,shutil,subprocess,sys,tomllib
from pathlib import Path
from PIL import Image
ROOT=Path(__file__).resolve().parents[1]
REPO=ROOT.parents[1]
sys.path[:0]=[str(ROOT/'export'),str(ROOT/'lint'),str(ROOT/'lod')]
from glb_manifest import digest,inspect,read_glb,dependencies,external_image_path
from audit import Audit
from attachments import compare_anchors
from package_glb import compact,write_glb,mesh_bytes
from compare import compare
from generate import material_contract
from portable import portable
from contract import contract
GROUP='forest_clearing'; SEED=168
VEHICLE='models/transport/g_klasse.glb'; DRIVER='models/player/host_seated.glb'
KINDS=('vehicle','tree')


def dump(path,obj):
    with path.open('x',encoding='utf-8') as f:json.dump(obj,f,indent=2,allow_nan=False);f.write('\n')


def load(path):return json.loads(path.read_text(encoding='utf-8'))


def audit(path,root,manifest=None,anchors=()):
    report=Audit(path,root,manifest,anchors,profile=False).run()
    if not report['static_pass']:raise ValueError(f'E173 failed {path}: {[d for d in report["diagnostics"] if d["severity"]=="error"]}')
    return report


def run(cmd,cwd,log,timeout=300):
    cmd=[str(x) for x in cmd];print('RUN',Path(cmd[0]).name,' '.join(cmd[1:4]),flush=True)
    with log.open('xb') as f:r=subprocess.run(cmd,cwd=cwd,stdout=f,stderr=subprocess.STDOUT,timeout=timeout)
    if r.returncode:raise RuntimeError(f'exit {r.returncode}, command: {cmd}, log: {log}')


def stage_files(root):
    paths=[]
    for d in ('nature','fonts','studio/nature','materials/trims/vehicles'):
        paths.extend(p for p in (root/d).rglob('*') if p.is_file())
    paths.extend([root/VEHICLE,root/DRIVER]);return sorted(set(paths))


def hash_stage(root):return {p.relative_to(root).as_posix():digest(p) for p in stage_files(root)}


def clone_stage(source,dest,skip=()):
    skip=set(skip);dest.mkdir(parents=True,exist_ok=False)
    for p in stage_files(source):
        rel=p.relative_to(source).as_posix()
        if rel in skip:continue
        q=dest/rel;q.parent.mkdir(parents=True,exist_ok=True);shutil.copyfile(p,q)
    make_catalog(dest)


def make_catalog(root):
    p=root/'studio/e175/catalog.toml';p.parent.mkdir(parents=True,exist_ok=True)
    p.write_text('''schema_version = 1
[[items]]
id = "vehicle"
title = "E188 Fahrzeugpipeline"
kind = "model"
source = "models/transport/g_klasse.glb"
note = "Original / geprüfte neue Exportgeometrie"
[[items]]
id = "forest"
title = "E188 Frostblüten-Lichtung"
kind = "nature"
source = "forest_clearing"
note = "E168 Seed 168 / identische Instanzen"
''',encoding='utf-8')


def group_plan(root):
    data=tomllib.loads((root/'nature/manifest.toml').read_text(encoding='utf-8'))
    recipe=tomllib.loads((root/'studio/nature/groups.toml').read_text(encoding='utf-8'))
    group=next(g for g in recipe['groups'] if g['id']==GROUP);roles={r['key']:r for r in recipe['roles']};models={m['key']:m for m in data['models']}
    keys=sorted({k for slot in group['slots'] for k in roles[slot['role']]['models']})
    # Independent audit of E168's deterministic SplitMix64 sequence; no runtime
    # placement implementation. Validate known native E168 total, then count
    # exact model occurrences for aggregated geometry cost.
    mask=(1<<64)-1;state=SEED
    for b in GROUP.encode():state=(state*6364136223846793005+b)&mask
    def rand():
        nonlocal state
        state=(state+0x9E3779B97F4A7C15)&mask;z=state;z=((z^(z>>30))*0xBF58476D1CE4E5B9)&mask;z=((z^(z>>27))*0x94D049BB133111EB)&mask;return z^(z>>31)
    def pick(weights):
        v=rand()%sum(weights)
        for i,w in enumerate(weights):
            if v<w:return i
            v-=w
        raise AssertionError('weights')
    counts=collections.Counter();placements=[]
    for slot in group['slots']:
        role=roles[slot['role']];key=role['models'][pick(role['weights'])];scale=rand()>>40;yaw=rand()>>40;palette=pick(group['palette_weights'])
        counts[key]+=1;placements.append([key,slot['xz'],scale,yaw,palette])
    total=sum(models[k]['triangles']*n for k,n in counts.items())
    if len(placements)!=111 or total!=87722:raise ValueError(f'E168 seed/layout mismatch: {len(placements)}, {total}')
    return data,models,keys,dict(sorted(counts.items())),placements


def rewrite_manifest(root,updates):
    p=root/'nature/manifest.toml';s=p.read_text(encoding='utf-8');blocks=re.split(r'(?=^\[\[\w+\]\])',s,flags=re.M);done=set()
    for i,block in enumerate(blocks):
        if not block.startswith('[[models]]'):continue
        m=tomllib.loads(block)['models'][0];key=m['key']
        if key in updates:
            h,tris=updates[key];blocks[i]=re.sub(r'(?m)^sha256 = "[0-9a-f]+"$',f'sha256 = "{h}"',block);blocks[i]=re.sub(r'(?m)^triangles = \d+$',f'triangles = {tris}',blocks[i]);done.add(key)
    if done!=set(updates):raise ValueError('Missing staged model entries')
    p.write_text(''.join(blocks),encoding='utf-8')
    actual={m['key']:m for m in tomllib.loads(p.read_text(encoding='utf-8'))['models']}
    for k,(h,t) in updates.items():
        if (actual[k]['sha256'],actual[k]['triangles'])!=(h,t) or digest(root/actual[k]['path'])!=h:raise ValueError('Staged manifest stale')


def restore_runtime(canonical,exported,dest,source_root,runtime_root,manifest_path,export_manifest,anchors,comparison):
    """Exported mesh/skin/animation/accessors + original exact PBR images/samplers.
    The comparison gate established correspondence before rebind. Original
    glTF texture URIs remain relative to an equivalent root and point to copies.
    No unneeded Blender-added UV or tangent attributes are stripped.
    """
    if not comparison['passed']:raise ValueError('Cannot promote failed export')
    cd,cb=read_glb(canonical,True);ed,eb=read_glb(exported);ed=copy.deepcopy(ed)
    material_ids={m['name']:i for i,m in enumerate(cd['materials'])}
    if len(material_ids)!=len(cd['materials']):raise ValueError('Ambiguous source material names')
    for mesh in ed['meshes']:
        for pr in mesh['primitives']:
            pr['material']=material_ids[ed['materials'][pr['material']]['name']]
    for key in ('materials','textures','samplers','images'):
        if key in cd:ed[key]=copy.deepcopy(cd[key])
        else:ed.pop(key,None)
    for image in ed.get('images',[]):
        if 'uri' not in image:raise ValueError('Embedded canonical images need separate validated rebind implementation')
        src=external_image_path(canonical,image['uri']);target=(dest.parent/image['uri']).resolve(strict=True)
        if not src.is_relative_to(source_root) or not target.is_relative_to(runtime_root) or digest(src)!=digest(target):raise ValueError('Canonical texture closure changed')
    d,b=compact(ed,eb);dest.parent.mkdir(parents=True,exist_ok=True);write_glb(dest,d,b)
    # Direct original strict byte-hash materials (not only top-mip pixels).
    orig=inspect(canonical,True);actual=inspect(dest,True);compare(orig,actual)
    if material_contract(orig)!=material_contract(actual):
        # Blender changes float32 metadata within E167 tolerance; material objects
        # above were restored byte-for-byte, so any mismatch indicates a bug.
        raise ValueError('Runtime material byte/hash contract differs')
    provenance=load(export_manifest);provenance['source']={'name':exported.name,'format':'glb','sha256':digest(exported),'external_images':dependencies(exported),'canonical_asset_sha256':digest(canonical)}
    provenance['artifact']={'file':dest.name,'sha256':digest(dest),'bytes':dest.stat().st_size}
    provenance['authoring']['export_settings']['runtime_rebind']='exact canonical materials/samplers/texture URIs on actual exported geometry; no geometry edits'
    provenance['glb']=actual;dump(manifest_path,provenance)
    lint=audit(dest,runtime_root,manifest_path,anchors)
    issues=compare_anchors(audit(canonical,source_root,anchors=anchors),lint)
    if issues:raise ValueError(f'Runtime rebind anchor difference: {issues}')
    return lint


def prepare(out,blender):
    original=(REPO/'assets').resolve(strict=True);before=hash_stage(original)
    out.mkdir(parents=True,exist_ok=False);source=out/'source/assets';runtime=out/'runtime/assets'
    clone_stage(original,source);data,models,keys,counts,placements=group_plan(source)
    paths={'vehicle':VEHICLE,**{k:models[k]['path'] for k in keys}}
    clone_stage(source,runtime,paths.values());(out/'manifests').mkdir();(out/'reports').mkdir();(out/'exports').mkdir();(out/'portable').mkdir()
    recipes=load(ROOT/'lod/recipes.json');records={};updates={}
    for key,rel in paths.items():
        canonical=source/rel;anchors=recipes['vehicle']['required_anchors'] if key=='vehicle' else ['Ground']
        base=audit(canonical,source,anchors=anchors);dump(out/'reports'/f'{key}-source.json',base)
        if key=='vehicle':p=canonical;maps=[]
        else:p,maps=portable(canonical,out/'portable'/key,source)
        exp=out/'exports'/key
        cmd=[sys.executable,'-B',ROOT/'export/export.py','--blender',blender,'--source',p,'--out',exp]
        for anchor in anchors:cmd+=['--anchor',anchor]
        run(cmd,out,out/'reports'/f'{key}-export.log')
        artifact=exp/'asset.glb';exmanifest=exp/'manifest.json'
        e=audit(artifact,exp,exmanifest,anchors);dump(out/'reports'/f'{key}-export.json',e)
        result=contract(canonical,artifact);dump(out/'reports'/f'{key}-contract.json',result)
        if not result['passed']:raise ValueError(f'{key}: reject Blender export: {result}')
        dest=runtime/rel;manifest=out/'manifests'/f'{key}.json';r=restore_runtime(canonical,artifact,dest,source,runtime,manifest,exmanifest,anchors,result)
        dump(out/'reports'/f'{key}-runtime.json',r)
        cinfo=inspect(canonical,True);rinfo=inspect(dest,True);c_doc,_=read_glb(canonical,True);r_doc,_=read_glb(dest,True)
        rec={'source_url':rel,'source_sha256':digest(canonical),'source_dependencies':dependencies(canonical),'source_triangles':cinfo['triangle_count'],'source_mesh_bytes':mesh_bytes(c_doc),'portable_mip0_mapping':maps,'export_sha256':digest(artifact),'export_manifest_source_sha256':load(exmanifest)['source']['sha256'],'authoring_input_sha256':digest(p),'runtime_sha256':digest(dest),'runtime_triangle_count':rinfo['triangle_count'],'runtime_mesh_bytes':mesh_bytes(r_doc),'runtime_dependencies':dependencies(dest),'contract':result,'runtime_manifest':manifest.relative_to(out).as_posix(),'license':('project authored / E152 vehicle trim library' if key=='vehicle' else models[key]['source_id'])}
        records[key]=rec
        if key!='vehicle':updates[key]=(rec['runtime_sha256'],rec['runtime_triangle_count'])
        print('E188 export verified',key,rec['runtime_sha256'],flush=True)
    rewrite_manifest(runtime,updates)
    # Protect every chassis primitive that Blender added an unused UV/tangent
    # channel to. E174's original *safe* Ground steel selector is still valid;
    # do not strip/repair material-bound geometry just to force an LOD quota.
    recipes={k:recipes[k] for k in KINDS};recipes['vehicle']['selection']=[x for x in recipes['vehicle']['selection'] if x[0]=='Ground' and x[1]=='steel']
    if not recipes['vehicle']['selection']:raise ValueError('Expected source selection unavailable')
    recpath=out/'lod-recipe.json';dump(recpath,recipes)
    run([sys.executable,'-B',ROOT/'lod/generate.py','--asset-root',runtime,'--out',out/'lod','--recipe',recpath,'--kind','vehicle','--kind','tree','--blender',blender],out,out/'reports/lod-generation.log',timeout=900)
    lod={kind:load(out/'lod'/kind/'lod.json') for kind in KINDS}
    for kind,key in [('vehicle','vehicle'),('tree','pine_b')]:
        if lod[kind]['source_sha256']!=records[key]['runtime_sha256']:raise ValueError('LOD not based on actual restored Blender export')
        # Every generated accepted stage checked against the canonical source,
        # not merely its own E167 metadata, despite Blender vertex reorder.
        for s in lod[kind]['stages']:
            p=out/'lod'/kind/s['name']/'asset.glb';reference=source/records[key]['source_url'];ref=audit(reference,source);a=audit(p,out/'lod'/kind,p.with_name('manifest.json'),recipes[kind]['required_anchors'])
            if compare_anchors(ref,a) or material_contract(inspect(reference,True))!=material_contract(inspect(p,True)):raise ValueError(f'Original contract changed at {kind}/{s["name"]}')
        if kind=='vehicle':
            q=out/'lod'/kind/'qa';q.mkdir();shutil.copyfile(source/DRIVER,q/'host_seated.glb')
    if hash_stage(original)!=before:raise RuntimeError('Source asset closure changed during pipeline')
    licenses={s['id']:{k:s[k] for k in ('creator','license','page','license_evidence','sha256')} for s in data['sources'] if s['id'] in {models[k]['source_id'] for k in keys}}
    summary={'schema_version':1,'repository_commit':subprocess.check_output(['git','-C',str(REPO),'rev-parse','HEAD'],text=True).strip(),'group':GROUP,'seed':SEED,'instances':counts,'placements_sha256':hashlib.sha256(json.dumps(placements,separators=(',',':'),ensure_ascii=False).encode()).hexdigest(),'original_group_triangles':87722,'group_candidate_models':keys,'models':records,'lod':lod,'licenses':licenses,'source_hashes_before_and_after':before,'source_unchanged':True,'blender_version':lod['vehicle']['blender'],'python':sys.version.split()[0],'pillow':Image.__version__ if hasattr(Image,'__version__') else __import__('PIL').__version__,'bevy':'0.20.1'}
    dump(out/'prepare.json',summary);print('E188 PREPARE PASS',len(records),'exports;',len(placements),'group placements')


def verify_prepared(out):
    p=load(out/'prepare.json');original=REPO/'assets'
    if hash_stage(original)!=p['source_hashes_before_and_after']:raise ValueError('Original source closure changed since prepare')
    for key,v in p['models'].items():
        if digest(out/'source/assets'/v['source_url'])!=v['source_sha256'] or digest(out/'exports'/key/'asset.glb')!=v['export_sha256'] or digest(out/'runtime/assets'/v['source_url'])!=v['runtime_sha256'] or dependencies(out/'runtime/assets'/v['source_url'])!=v['runtime_dependencies']:raise ValueError(f'Stale pipeline stage {key}')
    return p


def native_set(out,viewer,lod_viewer):
    prep=verify_prepared(out);native=out/'native';native.mkdir(exist_ok=False)
    for rootkey in ('source','runtime'):
        for item in ('vehicle','forest'):
            # Native standard orbit: hero plus original front/rear/side; complete
            # E175 model views can be requested separately. Same source camera
            # verified from actual logs before declaring a matched comparison.
            args=[viewer,'--asset-root',out/rootkey/'assets','--entry',item,'--proof',native/f'{rootkey}-{item}','--size','1280x720']
            if item=='forest':args.append('--glance')
            run(args,out,native/f'{rootkey}-{item}.log')
    proof={}
    for kind in KINDS:
        r=out/'lod'/kind;dest=native/f'lod-{kind}';run([lod_viewer,r,r/'viewer.toml',dest],out,native/f'lod-{kind}.log',timeout=300)
        pictures=sorted(dest.glob('*.png'));stages=prep['lod'][kind]['stages']
        if len(pictures)<len(stages)+15 or not all((dest/f'compare-{i}.png').is_file() for i in range(len(stages))):raise ValueError(f'Incomplete native sweep {kind}')
        proof[kind]={'stages':[[x['name'],digest(r/x['name']/'asset.glb')] for x in stages],'images':{q.name:digest(q) for q in pictures},'exe_sha256':digest(lod_viewer)}
        if proof[kind]['stages']!=[[x['name'],x['sha256']] for x in stages]:raise ValueError('Native hash changed')
    # Proof exists for review only; curate still requires explicit actual assessment.
    dump(native/'native-proof.json',proof);dump(native/'viewer-binaries.json',{'e175':digest(viewer),'e174':digest(lod_viewer)})
    print('E188 NATIVE CANDIDATES ready for actual review')


def curate(out):
    prep=verify_prepared(out);native=out/'native';root=out/'runtime/assets';dest=root/'studio/e188-review'
    proof=load(native/'native-proof.json')
    for kind in KINDS:
        actual={p.name:digest(p) for p in (native/f'lod-{kind}').glob('*.png')}
        if actual!=proof[kind]['images'] or len(actual)<len(prep['lod'][kind]['stages'])+15:raise ValueError('Native proof was changed or is incomplete')
    run([sys.executable,'-B',ROOT/'lod/curate.py','--data',out/'lod','--native-proof',native/'native-proof.json','--asset-root',root,'--out',dest,'--report',out/'package-lint.json','--kind','vehicle','--kind','tree','--approve-reviewed-native'],out,out/'reports/curate.log')
    catalog=load(dest/'catalog.json');tree=next(m for m in catalog['models'] if m['id']=='tree');variant=tree['variants'][-1];native_tree=root/variant['url']
    # Actual native group A/B review rejected promoting the full Blender roundtrip
    # (birch_b crown shading changes). Keep all untouched canonical models, not
    # the visually different or cost-inflated re-exports. Insert ONLY the native-
    # reviewed pine_b LOD on the identical E168 seed/key as a quality correction.
    # The other independently re-exported artifacts remain evidence, not output.
    group=out/'group-lod/assets';pine=prep['models']['pine_b']['source_url'];clone_stage(out/'source/assets',group,[pine]);target=group/pine
    shutil.copyfile(native_tree,target)
    for uri,h in dependencies(native_tree).items():
        src=external_image_path(native_tree,uri);dst=(target.parent/uri).resolve()
        if not dst.is_relative_to(group.resolve()):raise ValueError('Variant dependency escapes staged final root')
        dst.parent.mkdir(parents=True,exist_ok=True)
        if not dst.exists():shutil.copyfile(src,dst)
        if digest(dst)!=h:raise ValueError('Variant texture closure differs')
    if digest(target)!=variant['sha256']:raise ValueError('Final group LOD bytes differ')
    rewrite_manifest(group,{'pine_b':(variant['sha256'],variant['triangles'])})
    r=audit(target,group,anchors=['Ground']);ref=audit(out/'source/assets'/pine,out/'source/assets')
    if compare_anchors(ref,r) or material_contract(inspect(target,True))!=material_contract(inspect(out/'source/assets'/pine,True)):raise ValueError('Final nature group original contract differs')
    count=prep['instances']['pine_b'];excluded={}
    for key in prep['group_candidate_models']:
        if key=='pine_b':continue
        proposed=prep['models'][key]
        if digest(group/proposed['source_url'])!=proposed['source_sha256'] or dependencies(group/proposed['source_url'])!=proposed['source_dependencies']:raise ValueError(f'Excluded canonical model/texture changed: {key}')
        reason=('Native repeated crown shading changed; deliberately retain canonical original' if key=='birch_b' else 'Not instantiated by seed 168; no native group proof or curated LOD' if key not in prep['instances'] else 'No separate E174 LOD visual approval; keep canonical geometry/cost instead of replacing with roundtrip')
        excluded[key]={'canonical_sha256':proposed['source_sha256'],'rejected_roundtrip_sha256':proposed['runtime_sha256'],'instances':prep['instances'].get(key,0),'reason':reason}
    original_mesh=sum(prep['models'][key]['source_mesh_bytes']*n for key,n in prep['instances'].items());original_unique=sum(prep['models'][key]['source_mesh_bytes'] for key in prep['instances']);pine_original=prep['models']['pine_b']['source_mesh_bytes']
    cost={'instances':sum(prep['instances'].values()),'pine_b_instances':count,'original_group_triangles':prep['original_group_triangles'],'runtime_group_triangles':sum(prep['models'][key]['runtime_triangle_count']*n for key,n in prep['instances'].items()),'lod_group_triangles':prep['original_group_triangles']-count*(tree['original_triangles']-variant['triangles']),'original_group_mesh_bytes_instanced_sum':original_mesh,'runtime_group_mesh_bytes_instanced_sum':sum(prep['models'][key]['runtime_mesh_bytes']*n for key,n in prep['instances'].items()),'lod_group_mesh_bytes_instanced_sum':original_mesh-count*(pine_original-variant['mesh_bytes']),'original_group_unique_mesh_bytes':original_unique,'runtime_group_unique_mesh_bytes':sum(prep['models'][key]['runtime_mesh_bytes'] for key in prep['instances']),'lod_group_unique_mesh_bytes':original_unique-(pine_original-variant['mesh_bytes']),'selected_tree_variant':variant,'excluded_group_roundtrips':excluded,'catalog_models':catalog['models']}
    dump(out/'final.json',cost);print('E188 CURATED',cost['lod_group_triangles'],'group triangles')


def final_view(out,viewer):
    prep=verify_prepared(out);native=out/'native';cost=load(out/'final.json')
    if digest(out/'group-lod/assets'/prep['models']['pine_b']['source_url'])!=cost['selected_tree_variant']['sha256']:raise ValueError('Stale final group variant')
    run([viewer,'--asset-root',out/'group-lod/assets','--entry','forest','--proof',native/'final-forest','--size','1280x720','--glance'],out,native/'final-forest.log')
    print('E188 FINAL NATIVE ready')


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('phase',choices=('prepare','render','curate','final-view'));p.add_argument('--out',required=True,type=Path);p.add_argument('--blender');p.add_argument('--viewer',type=Path);p.add_argument('--lod-viewer',type=Path);p.add_argument('--approve-reviewed-native',action='store_true');a=p.parse_args()
    out=a.out.resolve()
    if out.is_relative_to(REPO.resolve()) or out.is_relative_to((REPO/'assets').resolve()):p.error('Output must be outside source checkout; no production writes')
    if a.phase=='prepare':
        if out.exists() or not a.blender or not shutil.which(a.blender):p.error('A NEW isolated output and actual Blender path are required')
        prepare(out,shutil.which(a.blender))
    else:
        if not (out/'prepare.json').is_file():p.error('Missing prepared run')
        if a.phase=='render':
            if not (a.viewer and a.viewer.is_file() and a.lod_viewer and a.lod_viewer.is_file()):p.error('Provide the genuine compiled E175/E174 executables')
            native_set(out,a.viewer.resolve(),a.lod_viewer.resolve())
        elif a.phase=='curate':
            if not a.approve_reviewed_native:p.error('Actually review native candidates before approval')
            curate(out)
        else:
            if not a.viewer or not a.viewer.is_file():p.error('Actual E175 executable needed')
            final_view(out,a.viewer.resolve())

if __name__=='__main__':main()
