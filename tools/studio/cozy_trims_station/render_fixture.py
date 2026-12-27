"""Blender CLI only: isolated material proof using the unchanged E153 reference geometry.
blender -b -t 4 --python tools/studio/cozy_trims_station/render_fixture.py
No scene, mesh, UV, light, exposure or camera is changed for the A/B. The
existing production fixture uses __file__ to select maps and render target.
Supply its file context from a scratch folder and retain only finished shots.
No protected assets or live game paths are modified.
"""
from pathlib import Path
import tempfile, shutil
import bpy
R=Path(__file__).resolve().parents[3]
OLD=R/'assets/materials/trims/station'
MAPS=R/'assets/studio/cozy/trims/station'
OUT=R/'docs/studio/cozy/trims-station'
OUT.mkdir(parents=True,exist_ok=True)
code=compile((OLD/'preview_pbr.py').read_text(encoding='utf-8'),str(OLD/'preview_pbr.py'),'exec')
with tempfile.TemporaryDirectory(prefix='station-fixture-',dir=OUT) as td:
    tmp=Path(td)
    for src in MAPS.rglob('*.png'):
        target=tmp/src.relative_to(MAPS)
        target.parent.mkdir(parents=True,exist_ok=True)
        shutil.copyfile(src,target)
    exec(code,{'__file__':str(tmp/'preview_pbr.py'),'__name__':'__main__'})
    for tag in ('grazing','detail'):
        shutil.copyfile(tmp/f'pbr_{tag}.jpg',OUT/f'cozy-{tag}.jpg')
