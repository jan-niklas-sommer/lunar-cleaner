"""Fieldbook illustration workshop. Local/offline: resvg-py 0.5.0, Pillow.
By default re-export canonical, editable masters. --redraw explicitly resets them.
--check validates stored rasters without writing files. Pure authoring; no game IO.
"""
import argparse, copy, hashlib, io, json, math, random, re, sys, tomllib
from pathlib import Path
import xml.etree.ElementTree as ET
from html import escape
from importlib.metadata import version
from PIL import Image
import resvg_py
from motifs import PAGE
from equipment_plates import HERO
ROOT=Path(__file__).resolve().parents[3]
OLD=ROOT/'assets/ui/svg'
OUT=ROOT/'assets/studio/cozy/icons'
DOC=ROOT/'docs/studio/cozy/icons'
T=(16,24,48,96)
C=dict(ink='#173D42',deep='#32535E',teal='#447978',sage='#8BA995',mint='#C6DFCA',paper='#FFF1CF',
       white='#FFFAE3',snow='#EBF1DB',glass='#A5D3CA',blue='#6D9CA9',ivory='#FAE6B5',gold='#F4C77B',
       apricot='#F5B272',copper='#C48860',rust='#AA654A',umber='#8C7756',acid='#BFCE85',violet='#9C92AD',lilac='#C5B9CD')
N='{http://www.w3.org/2000/svg}'
ET.register_namespace('',N[1:-1])
oldpal={'102737':'ink','0D2332':'ink','396478':'teal','EAF7FA':'snow','76D8EB':'glass',
        'FFB45F':'apricot','FF917B':'rust','F9D29A':'gold','9FC2D1':'sage','B7D989':'acid','A6DDE8':'mint',
        '7296A4':'sage','B56B3E':'rust','FFAF58':'apricot','355467':'deep','102B3C':'ink',
        'FFE8BE':'paper','5DBCCC':'sage','91E5EF':'mint','D2F5FB':'snow','244453':'teal','172B39':'ink',
        '396B83':'teal','A95736':'rust','DD8748':'copper','597787':'sage','2B4D60':'deep','172D3B':'ink',
        'D0F4FA':'mint','77BBC5':'glass','FFE2A9':'ivory','7EACB9':'sage','E58B49':'copper',
        'B36238':'rust','FFDEA2':'gold','B85A36':'rust','FF9E46':'apricot','FFD37A':'gold','FFF1BF':'paper'}
def material(hexcolor):
    raw=hexcolor[1:].upper()
    if raw in oldpal: return C[oldpal[raw]]
    # Preserve material ID and hue for rare emitters while harmonizing every layer.
    vals=[int(raw[i:i+2],16) for i in (0,2,4)]
    if max(vals)-min(vals)>38 and vals[0]>vals[2]*1.18: wash=(221,165,113)
    elif max(vals)-min(vals)>28 and vals[1]>vals[0]: wash=(158,190,166)
    else: wash=(179,186,159)
    return '#'+''.join(f'{round(x*.77+y*.23):02X}' for x,y in zip(vals,wash))
def path(d,c,s,w):
    return '<path d="%s" fill="%s" stroke="%s" stroke-width="%s" stroke-linecap="round" stroke-linejoin="round"/>'%(d,c,s,w)
def svg(body, name, size=64):
    return '<svg xmlns="http://www.w3.org/2000/svg" width="%d" height="%d" viewBox="0 0 %d %d" role="img"><title>%s</title>\n%s\n</svg>\n'%(size,size,size,size,escape(name),body)
def paint(d,seed,role):
    # Sparse small strokes break oversized flat enamel; clipping to each shape makes
    # every mark follow its actual material, not lie across transparent silhouette.
    rr=random.Random(seed)
    strokes=[]
    for i in range(19):
        x=rr.uniform(6,56); y=rr.uniform(9,53); dx=rr.uniform(1,4)
        strokes.append(path(f'M{x:.1f} {y:.1f}q{dx*.5:.1f} -.6 {dx:.1f} -.4','none',C['paper'] if i%3 else C['umber'],'.75'))
    return f'<defs><clipPath id="pigment{seed}"><path d="{d}"/></clipPath></defs><g opacity=".24" clip-path="url(#pigment{seed})">' + ''.join(strokes)+'</g>'
def status(id,variant,small=False,collection=PAGE):
    title,items=collection[id]
    mono=variant in ('ink','snow')
    monochrome=C['ink'] if variant=='ink' else C['snow']
    art=[]; halo=[]; shadow=[]
    for i,(k,role,d) in enumerate(items):
        if small and k=='f':continue
        color=C[role]; outline=C['ink']
        if k=='s':
            # Small normals keep structural strokes; the 16-tier is not the 96 raster downsized.
            w=3.1 if small else 2.15
            if mono:
                art.append(path(d,monochrome if role=='ink' else 'none',monochrome,4.7 if small else 2.6))
            else:
                art.append(path(d,color,outline,w))
                if not small and role not in ('ink','white','snow'):art.append(paint(d,100*list(collection).index(id)+i,role))
                halo.append(path(d,C['ivory'],C['ivory'],5 if small else 5.3))
                shadow.append(path(d,C['umber'],C['umber'],2.3))
        else:
            if k=='f' and mono:continue
            w=(4.0 if small else 2.35) if k=='l' else 1.15
            art.append(path(d,'none',monochrome if mono else color,w))
            if k=='l':
                halo.append(path(d,'none',C['ivory'],w+2.6))
    # No plaque: thin, cut-to-contour paper edge only on dark world backgrounds.
    layers=''
    if not mono and variant!='light':
        layers+='<g id="paper-cut" transform="translate(0 .15)">' + ''.join(halo)+'</g>'
    elif not mono and not small:
        layers+='<g id="soft-contact" transform="translate(.55 1)" opacity=".34">' + ''.join(shadow)+'</g>'
    return svg(layers+'<g id="field-sketch">'+''.join(art)+'</g>', title)
def clean_existing(el):
    for child in el.iter():
        for key in ('fill','stroke','stop-color'):
            v=child.get(key,'')
            if re.fullmatch(r'#[0-9a-fA-F]{6}',v): child.set(key,material(v))
    return el
def equipment(id,small=False):
    if not small and id in HERO: return status(id,'light',collection=HERO)
    old=OLD/'equipment'/('optical16' if small else '')/(id+'.svg')
    root=clean_existing(ET.parse(old).getroot())
    root.set('viewBox','-1 -1 18 18' if small else '-1 -1 50 50')
    # Preserve structural boundaries of the actual E146 drawings, add dry-brush
    # enamel bounded to each assembly's largest painted face plus stepped edge wash.
    for j,g in enumerate(root.findall(f'{N}g')):
        eligible=[p for p in list(g) if p.tag==N+'path' and p.get('fill','none') not in ('none',C['ink']) and p.get('d')]
        if small or not eligible:continue
        p=eligible[0]; d=p.get('d'); idx=list(g).index(p); ref=f'print{j}'
        defs=ET.Element(N+'defs'); clip=ET.SubElement(defs,N+'clipPath',{'id':ref});ET.SubElement(clip,N+'path',{'d':d})
        mask=ET.Element(N+'g',{'clip-path':f'url(#{ref})','id':f'enamel-brush-{j}'})
        face=ET.SubElement(mask,N+'g',{'opacity':'.45'})
        ET.SubElement(face,N+'path',{'d':d,'fill':'none','stroke':C['ivory'],'stroke-width':'1.55','transform':'translate(.7 1.1)','stroke-linejoin':'round'})
        # Figurative paint and maintenance marks: diagonal drybrush on metal and
        # hand-glazed edge on tool casing; no photographic noise on tiny optics.
        rnd=random.Random(f'{id}-{j}')
        for k in range(22):
            x,y=rnd.uniform(4,44),rnd.uniform(8,40); dx=rnd.uniform(1,3)
            ET.SubElement(mask,N+'path',{'d':f'M{x:.1f} {y:.1f}q.5 -.4 {dx:.1f} -.6','fill':'none','stroke':C['white'] if k%3 else C['ink'],'stroke-width':'.43','stroke-linecap':'round','opacity':'.38' if k%3 else '.2'})
        g.insert(idx+1,defs);g.insert(idx+2,mask)
    return ET.tostring(root, encoding='unicode')+'\n'
def heater(id):
    root=clean_existing(ET.parse(OLD/'heater'/(id+'.svg')).getroot())
    # No fake flat emoji. E149 body/eyes/mitten rig remains editable; fit in a
    # small specimen drawing on opaque play fields. Use E149 atlas for motion.
    return ET.tostring(root,encoding='unicode')+'\n'
def sources(redraw):
    def save(p,data):
        if redraw or not p.exists(): p.parent.mkdir(parents=True,exist_ok=True);p.write_text(data,encoding='utf-8')
    ids=[p.stem for p in sorted((OLD/'equipment').glob('*.svg'))]
    tools=tomllib.loads((ROOT/'assets/balancing.toml').read_text(encoding='utf-8-sig'))
    if set(ids)!=set(tools['werkzeuge'])|set(tools['fahrzeuge']): raise ValueError('equipment registry mismatch')
    for id in ids:
        for small in (False,True):save(OUT/'equipment'/('optical16' if small else '')/(id+'.svg'),equipment(id,small))
    if {p.stem for p in (OLD/'status').glob('*.svg')}!={id+v for id in PAGE for v in ('','-ink','-snow','-light')}: raise ValueError('status catalog mismatch')
    for id in PAGE:
        for v in ('','light','ink','snow'):
            for small in (False,True):
                name=id+('-'+v if v else '')
                save(OUT/'status'/('optical16' if small else '')/(name+'.svg'),status(id,v,small))
    for p in (OLD/'heater').glob('*.svg'):save(OUT/'heater'/p.name,heater(p.stem))
def render(p,size):
    raw=p.read_text(encoding='utf-8')
    for n in ET.fromstring(raw).iter():
        if n.tag.split('}')[-1] in ('image','script','foreignObject','text'):raise ValueError(f'not self-contained: {p}')
        for k,v in n.attrib.items():
            if k.split('}')[-1]=='href' and not v.startswith('#'):raise ValueError('external href')
    # Keep one transparent texel outside all motifs at each actual tier; this is
    # a clear gutter, not destructive masking of edge pixels. An extra 2% SVG
    # view margin also protects outline caps right at the hand-authored page.
    r=ET.fromstring(raw); x,y,w,h=map(float,r.get('viewBox').split())
    pad=.02; r.set('viewBox',f'{x-w*pad:.5f} {y-h*pad:.5f} {w*(1+2*pad):.5f} {h*(1+2*pad):.5f}')
    png=resvg_py.svg_to_bytes(svg_string=ET.tostring(r,encoding='unicode'),width=size-2,height=size-2,skip_system_fonts=True,dpi=96)
    a=Image.open(io.BytesIO(png)).convert('RGBA'); canvas=Image.new('RGBA',(size,size)); canvas.paste(a,(1,1))
    out=io.BytesIO();canvas.save(out,format='PNG',optimize=False,compress_level=8)
    return out.getvalue()
def run(check):
    cfg=tomllib.loads((ROOT/'assets/balancing.toml').read_text(encoding='utf-8-sig'))
    equipment_ids=set(cfg['werkzeuge'])|set(cfg['fahrzeuge'])
    expected={'equipment':equipment_ids,'heater':{p.stem for p in (OLD/'heater').glob('*.svg')},'status':{id+v for id in PAGE for v in ('','-light','-ink','-snow')}}
    for family, ids in expected.items():
        old={p.stem for p in (OLD/family).glob('*.svg')}; current={p.stem for p in (OUT/family).glob('*.svg')}
        if ids!=current or old!=ids:raise ValueError(f'{family} missing, renamed or orphan ID: {ids^current}, {old^ids}')
        if family in ('status','equipment') and {p.stem for p in (OUT/family/'optical16').glob('*.svg')}!=ids:raise ValueError(f'{family}: optical ID mismatch')
        if check:
            actual={p.name for p in (OUT/family/'raster').glob('*.png')}
            if actual!={f'{name}-{sz}.png' for name in ids for sz in T}:raise ValueError(f'{family}: missing or orphan PNG')
    inventory=[];pixels=0;nbytes=0
    for family in ('status','equipment','heater'):
        for p in sorted((OUT/family).glob('*.svg')):
            if not check:(p.parent/'raster').mkdir(exist_ok=True)
            small=p.parent/'optical16'/p.name
            row={'category':family,'id':p.stem,'source':'studio/cozy/icons/'+p.relative_to(OUT).as_posix(),'sizes':{}}
            for size in T:
                src=small if size==16 and small.exists() else p
                data=render(src,size);im=Image.open(io.BytesIO(data)).convert('RGBA')
                if im.size!=(size,size):raise ValueError('wrong size')
                a=im.getchannel('A'); bbox=a.getbbox()
                if not bbox or (bbox[2]-bbox[0])<size*.35 or (bbox[3]-bbox[1])<size*.22:raise ValueError(f'empty silhouette {p} {bbox}')
                if max(im.getpixel((x,y))[3] for x in (0,size-1) for y in (0,size-1))>0:raise ValueError(f'corners not clear: {p}')
                if min(bbox[0],bbox[1],size-bbox[2],size-bbox[3])<1:raise ValueError(f'edge bleed: {p}')
                if size==16 and sum(1 for v in a.get_flattened_data() if v>=128)<19:raise ValueError(f'16px silhouette too weak: {p}')
                if family=='status' and p.stem.endswith(('-ink','-snow')) and p.stem not in PAGE: # ice-snow itself is color.
                    target=tuple(bytes.fromhex(C['ink' if p.stem.endswith('-ink') else 'snow'][1:]))
                    if not any(max(abs(px[i]-target[i]) for i in range(3))<=4 and px[3]>160 for px in im.get_flattened_data()):raise ValueError(f'mono no readable body {p} {size}')
                out=p.parent/'raster'/f'{p.stem}-{size}.png'
                if check:
                    if not out.is_file() or out.read_bytes()!=data:raise ValueError(f'stale: {out}')
                elif not out.exists() or out.read_bytes()!=data:out.write_bytes(data)
                pixels+=size*size;nbytes+=len(data)
                row['sizes'][str(size)]='studio/cozy/icons/'+out.relative_to(OUT).as_posix()
            inventory.append(row)
    if len(inventory)!=112:raise ValueError(f'expected 112 master variants, got {len(inventory)}')
    manifest=json.dumps({'schema':1,'raster_sizes':T,'assets':inventory},ensure_ascii=False,indent=2)+'\n'
    mp=OUT/'manifest.json'
    if check:
        if mp.read_text(encoding='utf-8')!=manifest:raise ValueError('stale manifest')
    else:mp.write_text(manifest,encoding='utf-8')
    print(f'{len(inventory)} canonical SVGs, {len(inventory)*len(T)} runtime PNGs; {nbytes} bytes, {pixels*4} uncompressed RGBA8 bytes across ALL sizes. Every export and registry ID verified.')
if __name__=='__main__':
    ap=argparse.ArgumentParser();ap.add_argument('--redraw',action='store_true');ap.add_argument('--check',action='store_true');args=ap.parse_args()
    if args.check and args.redraw:ap.error('check is read-only')
    if not args.check:sources(args.redraw)
    def luma(hexcolor):
        u=[int(hexcolor[i:i+2],16)/255 for i in (1,3,5)]
        u=[k/12.92 if k<=.04045 else ((k+.055)/1.055)**2.4 for k in u]
        return sum(k*v for k,v in zip(u,(.2126,.7152,.0722)))
    def ratio(a,b):
        aa,bb=sorted((luma(a),luma(b))); return (bb+.05)/(aa+.05)
    for fg,bg,limit in ((C['ink'],C['paper'],7),(C['snow'],C['ink'],7),(C['ink'],'#D5E8D9',7),(C['ink'],C['apricot'],4.5)):
        assert ratio(fg,bg)>=limit,(fg,bg)
    run(args.check)
