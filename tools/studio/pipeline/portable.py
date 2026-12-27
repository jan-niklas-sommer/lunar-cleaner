"""E188 offline authoring adapter for the E92 RGBA8/Zstd texture contract.

Only new staging files; all source geometry, UVs, local/world placements,
material/sampler parameters and canonical KTX2 mip chains remain unchanged.
"""
import hashlib,io,struct,sys,copy
from pathlib import Path
from PIL import Image
ROOT=Path(__file__).resolve().parents[1]
sys.path[:0]=[str(ROOT/'export'),str(ROOT/'lint'),str(ROOT/'lod')]
from glb_manifest import read_glb,external_image_path,digest,dependencies
from package_glb import write_glb
from ktx2 import decode_ktx2


def pixels(raw,suffix):
    if suffix.lower()=='.ktx2':
        decode_ktx2(raw) # every mip checked before using the exact first level
        _,_,w,h=struct.unpack_from('<4I',raw,12)
        off,size,expected=struct.unpack_from('<3Q',raw,80)
        compression=struct.unpack_from('<I',raw,44)[0]
        if compression==2:
            from compression import zstd
            with zstd.ZstdFile(io.BytesIO(raw[off:off+size]),'rb') as f: rgba=f.read(expected+1)
        else:rgba=raw[off:off+size]
        if len(rgba)!=w*h*4:raise ValueError('KTX2 mip0 size')
        return (w,h),rgba
    with Image.open(io.BytesIO(raw)) as im:
        image=im.convert('RGBA');return image.size,image.tobytes()


def pixel_hash(raw,suffix):
    size,p=pixels(raw,suffix);return hashlib.sha256(struct.pack('<2I',*size)+p).hexdigest()


def portable(source,out,asset_root):
    source=source.resolve(strict=True);asset_root=asset_root.resolve(strict=True)
    if not source.is_relative_to(asset_root) or out.exists():raise ValueError('source root/new portable directory required')
    initial=digest(source);deps=dependencies(source);doc,blob=read_glb(source,True);doc=copy.deepcopy(doc)
    out.mkdir(parents=True,exist_ok=False);maps=[]
    for i,im in enumerate(doc.get('images',[])):
        if 'uri' not in im:continue
        p=external_image_path(source,im['uri'])
        if not p.is_relative_to(asset_root):raise ValueError('Image dependency outside source asset root')
        raw=p.read_bytes();sha=digest(p);suffix=p.suffix.lower()
        if suffix=='.ktx2':
            size,rgba=pixels(raw,suffix);dest=out/(sha+'.png'); Image.frombytes('RGBA',size,rgba).save(dest)
            if pixel_hash(dest.read_bytes(),'.png')!=pixel_hash(raw,suffix):raise ValueError('Mipmap authoring conversion changed pixels')
        elif suffix in ('.png','.jpg','.jpeg'):
            dest=out/(sha+suffix)
            if not dest.exists():dest.write_bytes(raw)
        else:raise ValueError(f'Unsupported authoring image type: {p.name}')
        maps.append(dict(source_uri=im['uri'],canonical_sha256=sha,portable_uri=dest.name,portable_sha256=digest(dest),mip0_rgba_sha256=pixel_hash(raw,suffix)))
        im['uri']=dest.name
    glb=out/'source.glb';write_glb(glb,doc,blob)
    if digest(source)!=initial or dependencies(source)!=deps:raise RuntimeError('Source changed')
    return glb,maps


def images_by_hash(path):
    d,b=read_glb(path,True);out={}
    for im in d.get('images',[]):
        if 'uri' in im:
            p=external_image_path(path,im['uri']);raw=p.read_bytes();suffix=p.suffix
        else:
            view=d['bufferViews'][im['bufferView']];off=view.get('byteOffset',0);raw=b[off:off+view['byteLength']];suffix={'image/png':'.png','image/jpeg':'.jpg'}[im['mimeType']]
        out[hashlib.sha256(raw).hexdigest()]=pixel_hash(raw,suffix)
    return out
