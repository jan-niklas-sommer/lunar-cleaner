#!/usr/bin/env python3
"""E286: make a fresh playable testfield package with the owner-selected tree bank.

Only tree/conifer models are replaced. All other assets and executable remain
byte-for-byte identical; exact Git blobs and relative image URIs are verified.
"""
import argparse, hashlib, json, posixpath, shutil, struct, subprocess
from collections import Counter
from pathlib import Path
from urllib.parse import unquote
from forest_testfield_catalog import catalog, toml_text, read_verified

TREE_COMMIT = '0f0f728d541ad001b0a14cc68d0cc58eb628e73f'
BASE = 'art/claude-cozy/nature/'

def git(*args):
    return subprocess.check_output(['git', *args])

def read_blob(source):
    b = git('show', TREE_COMMIT + ':' + source)
    oid = git('rev-parse', TREE_COMMIT + ':' + source).decode().strip()
    assert hashlib.sha1(f'blob {len(b)}\0'.encode() + b).hexdigest() == oid
    return b, oid

def glb_doc(b):
    magic, version, size, n, typ = struct.unpack_from('<4sIIII', b)
    assert (magic, version, size, typ) == (b'glTF', 2, len(b), 0x4e4f534a)
    return json.loads(b[20:20+n])

def stage(src, dst):
    src, dst = src.resolve(), dst.resolve()
    if dst.exists() or src == dst or src in dst.parents:
        raise ValueError('Choose a fresh independent package directory')
    m, old = read_verified(src/'runtime-assets')
    dst.mkdir(parents=True)
    shutil.copytree(src/'runtime-assets', dst/'runtime-assets')
    for name in ('forest_asset_testfield.exe', 'Asset-Testfeld-Start.cmd'):
        shutil.copy2(src/name, dst/name)
    r = dst/'runtime-assets'
    # Keep one unique runtime entry per actual path. New relative image aliases
    # may use the same Git blob as the already-staged original Claude textures.
    files = m['files']; by_path = {v['path']:k for k,v in files.items()}
    replaced = 0; aliases = set(); tree_stats = {}
    def put(runtime, source):
        b, oid = read_blob(source)
        target = r/runtime
        assert target.resolve().is_relative_to(r.resolve())
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(b)
        key = by_path.get(runtime, 'e286-tree-alias:' + runtime)
        files[key] = {'path':runtime,'bytes':len(b),'sha256':hashlib.sha256(b).hexdigest(),'git_blob':oid,'source_path':source,'source_commit':TREE_COMMIT}
        by_path[runtime] = key
        return b, files[key]
    for family, record in m['nature_families'].items():
        if not family.startswith(('conifers/','trees/')): continue
        for row in record['lods']:
            runtime = row['runtime_path']; source = BASE + runtime.removeprefix('forest/nature/')
            b, meta = put(runtime, source); doc = glb_doc(b)
            deps = []
            for image in doc.get('images', []):
                uri = image.get('uri')
                if not uri or uri.startswith('data:'): continue
                uri = unquote(uri)
                dep_source = posixpath.normpath(posixpath.join(posixpath.dirname(source),uri))
                dep_runtime = posixpath.normpath(posixpath.join(posixpath.dirname(runtime),uri))
                assert dep_source.startswith('art/claude-cozy/texturen/') and dep_runtime.startswith('forest/texturen/')
                if dep_runtime not in aliases: put(dep_runtime,dep_source); aliases.add(dep_runtime)
                deps.append(dep_runtime)
            row.update(source_path=source,git_blob=meta['git_blob'],sha256=meta['sha256'],texture_dependencies=deps,source_commit=TREE_COMMIT)
            if row['lod']==0:
                triangles=sum(doc['accessors'][prim['indices']]['count']//3 if 'indices' in prim else doc['accessors'][prim['attributes']['POSITION']]['count']//3 for mesh in doc['meshes'] for prim in mesh['primitives'])
                tree_stats[family]={'triangles':triangles,'textures':len(doc.get('textures',[])),'sha256':meta['sha256']}
                assert tree_stats[family]['textures']>0
            replaced += 1
        record['selected_source']='owner-confirmed-high-detail-18-23'
    assert replaced==39 and len(tree_stats)==13
    m['nature_sources']=dict(Counter(v['selected_source'] for v in m['nature_families'].values()))
    m['tree_source_commit']=TREE_COMMIT
    m['total_bytes']=sum(x['bytes'] for x in files.values())
    m['summary']['png']+=len(aliases)
    m['notes']+=' | E286 owner confirmed 18:23 tree bank; separate exact 39 GLBs and verified relative image aliases; non-tree assets unchanged.'
    (r/'forest/asset-manifest.json').write_text(json.dumps(m,indent=2,ensure_ascii=False)+'\n',encoding='utf-8')
    new, by = read_verified(r)
    assert all(v['sha256']==by[k]['sha256'] for k,v in old.items() if not k.startswith(('forest/nature/trees/','forest/nature/conifers/')))
    data, counts = catalog(r)
    (dst/'testfield-catalog.json').write_text(json.dumps(data,ensure_ascii=False,indent=2)+'\n',encoding='utf-8')
    (dst/'testfield-catalog.toml').write_text(toml_text(data),encoding='utf-8')
    import tomllib
    mirror=tomllib.loads((dst/'testfield-catalog.toml').read_text('utf-8'))
    for row in mirror['entries']:row.setdefault('frost',None)
    assert mirror==data and len(data['entries'])==129
    assert hashlib.sha256((src/'forest_asset_testfield.exe').read_bytes()).digest()==hashlib.sha256((dst/'forest_asset_testfield.exe').read_bytes()).digest()
    proof={'source_commit':m['source_commit'],'tree_source_commit':TREE_COMMIT,'tree_files':replaced,'external_tree_texture_aliases':len(aliases),'tree_families':tree_stats,'manifest_files':len(by),'catalog_entries':len(data['entries']),'other_assets_unchanged':True,'exe_unchanged':True}
    (dst/'tree-proof.json').write_text(json.dumps(proof,indent=2)+'\n',encoding='utf-8')
    print(json.dumps(proof,indent=2))

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--source',type=Path,required=True);p.add_argument('--out',type=Path,required=True);a=p.parse_args();stage(a.source,a.out)
