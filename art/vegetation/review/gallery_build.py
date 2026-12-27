#!/usr/bin/env python3
"""Standalone local asset review gallery. Actual GLB mesh previews; not Bevy acceptance."""
import argparse, base64, hashlib, io, json, pathlib, re, sys
import numpy as np
from PIL import Image, ImageDraw
import preview_check as pc
GROUPS=[('conifers','Nadelbäume'),('trees','Laubbäume'),('shrub-flower','Sträucher & Blüten'),('groundcover','Bodendecker'),('fungi','Pilzbiom'),('rocks-deadwood','Felsen & Naturdetails')]
LABELS={'pine_a':'Kiefer A','pine_b':'Kiefer B','pine_sapling':'Junge Kiefer','pine_sparse':'Karge Kiefer','birch_a':'Birke A','birch_b':'Birke B','bush_a':'Busch','bush_flowering':'Blühender Busch','plant_flowering':'Blütenpflanze','grass_a':'Dichtes Gras','grass_sparse':'Spärliches Gras','moss_patch_a':'Moospolster','coastal_reed':'Küstenschilf','dry_tuft':'Trockener Grasbüschel','fungus_spire':'Hoher Pilz','fungus_canopy':'Breiter Schirmpilz','fungus_cluster':'Pilzgruppe','stone_a':'Stein A','stone_b':'Stein B','stone_tall':'Hoher Stein','stone_cluster':'Steingruppe','basalt_spire':'Basaltsäule','basalt_cluster':'Basaltgruppe','frost_willow_a':'Frostweide A','frost_willow_b':'Frostweide B','frost_willow_c':'Frostweide C','broadleaf_canopy':'Breite Laubbaumkrone','dead_tree':'Abgestorbener Baum','fern':'Farn','fern_a':'Farn','alpine_flowers':'Alpenblumenteppich','alpine_flower_carpet':'Alpenblumenteppich','lichen_mat_a':'Flechtenpolster','succulent_a':'Sukkulente','marsh_plant_low_a':'Niedrige Sumpfpflanze','fallen_log':'Totholzstamm','root_stump':'Wurzelstock','twig_pebble_group':'Totholz-/Kiesgruppe','fungus_luminous_cluster':'Leuchtende Pilzgruppe','fungal_mat':'Pilzteppich','fungus_low_mat':'Pilzteppich','fungus_luminous_group':'Leuchtende Pilzgruppe','succulent_rosette_a':'Sukkulentenrosette','mountain_birch':'Gebirgsbirke','alpine_cushion_a':'Alpines Polsterkraut','fungus_coral_cluster':'Korallenpilzgruppe','creeping_mountain_pine':'Kriechende Bergkiefer','berry_bush':'Beerenstrauch','mossy_glacial_boulder':'Bemooster Gletscherfindling'}
EXISTING={ 'conifers':['pine_a','pine_b','pine_sapling','pine_sparse'], 'trees':['birch_a','birch_b'], 'shrub-flower':['bush_a','bush_flowering','plant_flowering'], 'groundcover':['grass_a','grass_sparse','moss_patch_a','coastal_reed','dry_tuft'],'fungi':['fungus_spire','fungus_canopy','fungus_cluster'],'rocks-deadwood':['stone_a','stone_b','stone_tall','stone_cluster','basalt_spire','basalt_cluster'] }
TARGETS={'conifers':5,'trees':8,'shrub-flower':6,'groundcover':9,'fungi':6,'rocks-deadwood':10}

def imgdata(im):
    b=io.BytesIO();im.save(b,format='JPEG',quality=84,optimize=True);return 'data:image/jpeg;base64,'+base64.b64encode(b.getvalue()).decode()

def pack(path,center,extent):
    tri,col,norm,info=pc.load(path); v=tri.reshape(-1,3)
    arr=np.zeros(len(v),dtype=[('p','<i2',(3,)),('n','i1',(3,)),('c','u1',(3,))]); arr['p']=np.rint(np.clip((v-center)*1.7/extent,-1.,1.)*32767).astype('<i2');arr['n']=np.rint(np.clip(np.repeat(norm,3,axis=0),-1,1)*127).astype(np.int8);arr['c']=np.rint(np.clip(np.repeat(col,3,axis=0),0,1)*255).astype(np.uint8)
    return {'geom':base64.b64encode(arr.tobytes()).decode(),'vertices':len(v),'metrics':{k:info[k] for k in ('triangles','height_m','radius_m','ground_named','finite','degenerate_faces','bounds_min_m','bounds_max_m')}}

def get_models(base,group):
    p=base/group/'art/vegetation'/group; out={}
    if not p.exists():p=base/'art/vegetation'/group
    if not p.exists():return out
    for f in p.rglob('*.glb'):
        m=re.fullmatch(r'(.+?)[_-]lod[_-]?([012])',f.stem,re.I)
        if m:out.setdefault(m.group(1).lower(),{})[int(m.group(2))]=f
    return out

def main():
    ap=argparse.ArgumentParser();ap.add_argument('--base',required=True);ap.add_argument('--source',required=True);ap.add_argument('--template',required=True);ap.add_argument('--out',required=True);ap.add_argument('--qa',required=True);a=ap.parse_args()
    base,source=pathlib.Path(a.base),pathlib.Path(a.source);qpath=pathlib.Path(a.qa); qa=json.loads(qpath.read_text()) if qpath.exists() else {}
    entries=[];errors=[]
    for group,glabel in GROUPS:
        models=get_models(base,group); keys=list(EXISTING[group])+[k for k in sorted(models) if k not in EXISTING[group]]
        for k in keys:
            fs=models.get(k,{})
            entry={'id':group+'/'+k,'key':k,'label':LABELS.get(k,k.replace('_',' ').title()),'group':group,'groupLabel':glabel,'original':k in EXISTING[group],'lods':{},'state':'incomplete','qa':qa.get(group+'/'+k,{}),'hash':None,'thumbnail':None}
            if 0 not in fs:
                entries.append(entry);continue
            try:
                _,_,_,info=pc.load(fs[0]); low=np.array(info['bounds_min_m']);high=np.array(info['bounds_max_m']);center=(low+high)/2;extent=max(np.max(high-low),.001)
                hashes=[]
                for i,f in sorted(fs.items()):
                    e=pack(f,center,extent);e['sha256']=hashlib.sha256(f.read_bytes()).hexdigest();hashes.append(e['sha256']);entry['lods'][str(i)]=e
                entry['hash']=hashlib.sha256(''.join(hashes).encode()).hexdigest() if len(hashes)==3 else None
                im,_=pc.render(fs[0],20,240);entry['thumbnail']=imgdata(im)
                sheet=Image.new('RGB',(720,240));
                for jj,ang in enumerate((20,110,135)):
                    im,_=pc.render(fs[0],ang,240);sheet.paste(im,(jj*240,0))
                entry['angles']=imgdata(sheet)
                if entry['original']:
                    old=source/'assets/nature/models'/f'{k}.glb'
                    if old.exists():
                        try: entry['old']=pack(old,center,extent);entry['old']['sha256']=hashlib.sha256(old.read_bytes()).hexdigest()
                        except Exception as e:errors.append(str(k)+': original '+str(e))
                entry['state']='ready' if len(fs)==3 else 'incomplete'
                # Review is tied to exact three model file hashes; stale QA cannot silently carry forward.
                if entry['qa'].get('hash')!=entry['hash']:entry['qa']={}
            except Exception as e:errors.append(str(k)+': '+str(e));entry['state']='error'
            entries.append(entry)
    # A missing future candidate remains transparently reported at group level.
    data={'entries':entries,'groups':[{'id':k,'label':v,'target':TARGETS[k]} for k,v in GROUPS],'generated_at':__import__('datetime').datetime.now().astimezone().isoformat(),'errors':errors}
    ref=source/'docs/review/e92/sun-overview.png'
    if ref.exists():
        im=Image.open(ref).convert('RGB');im.thumbnail((1200,640));data['reference']=imgdata(im)
    out=pathlib.Path(a.out);out.parent.mkdir(parents=True,exist_ok=True); text=pathlib.Path(a.template).read_text();text=text.replace('/*__ASSET_DATA__*/',json.dumps(data,ensure_ascii=False,separators=(',',':')).replace('<','\\u003c'));out.write_text(text,encoding='utf-8');print('Entries:',len(entries),'complete:',sum(e['state']=='ready' for e in entries),'root verified:',sum(e['qa'].get('status')=='approved' for e in entries),'errors:',errors,'bytes:',out.stat().st_size)
if __name__=='__main__':main()
