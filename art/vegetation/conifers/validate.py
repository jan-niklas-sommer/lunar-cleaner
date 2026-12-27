#!/usr/bin/env python3
"""Check all final scaled construction parts, deterministic exported GLB bytes."""
import contextlib
import hashlib
import io
import json
from pathlib import Path
import tempfile
import build

manifest=json.loads((build.OUT/'manifest.json').read_text())
records={(r['key'],r['lod']):r for r in manifest['models']}
for key, spec in build.SPEC.items():
    a,_=build.make(key,spec,0)
    _,hi,rad=build.bounds(a)
    fac=(spec['r']/rad,spec['h']/hi[1],spec['r']/rad)
    for lod in (0,1,2):
        m=a if lod==0 else build.make(key,spec,lod)[0]
        build.rescale(m,fac)
        row=records[key,lod]
        existing=build.OUT/row['file']
        assert hashlib.sha256(existing.read_bytes()).hexdigest()==row['sha256']
        with tempfile.TemporaryDirectory() as td:
            out=Path(td)/existing.name
            build.combine(m).save(out,build.MATS)
            assert out.read_bytes()==existing.read_bytes(),(key,lod,'nondeterministic output')
            build.inspect(m,out,key,lod,spec)
        log=io.StringIO()
        with contextlib.redirect_stdout(log):
            m.schwebend((0,0,0),nah=.008 if key=='creeping_mountain_pine' else .012 if key=='pine_sapling' else .018)
        assert log.getvalue().strip()=='0 schwebende Baugruppen',(key,lod,log.getvalue())
        print(key,lod,'deterministic GLB; geometry valid; zero floating assemblies',flush=True)
