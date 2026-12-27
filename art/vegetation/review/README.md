# Original Cozy nature asset candidates – review and personal approval

These are **isolated source-art candidates only**. Existing active `assets/nature/models/` files, registry, seed placement, gameplay, snow volume, contacts and Doti's Studio packages remain unchanged. No model is marked accepted in the real Bevy world by this work. E226/E227/E239 and the original source licenses remain intact.

Six scoped agents created original variants for the existing 23 nature-model IDs and complementary species/details. Each candidate has LOD0/1/2, stable Ground node, +Y up, metre dimensions, original generator, SHA256 and per-model evidence. The root independently reopened GLBs, checked finite triangles, normalized coordinate scale, identity Ground, exact original-height/radius tolerances and progressive LOD reductions; checked coincident triangle duplicates, rendered actual model geometry from three camera angles with a depth buffer, and reviewed the actual LOD comparisons. Rejected early visual states were refined: pine crowns, shrubs and alpine flowers, moss/lichen/marsh and distinct broken stones/deadwood. Organic branch/root/leaf joints can intentionally overlap; absence of observed external clipping is not proof against every conceivable intersection. Agent validators additionally check closed volume/topology and junction support/clearance as scoped, with full triangle SAT for geology. CPU preview uses linear-to-sRGB material color, averaged vertex color and simple directional shading; original KTX texture detail and final Bevy lighting not simulated. Real runtime contact on sloped terrain, ice reveal/frozen object state, materials, actual LOD transitions and CPU/GPU performance remain mandatory before production integration. Some original replacements have higher LOD0 triangle counts; measure native dense forest budgets, do not claim a performance pass here.

## Build the local, standalone review gallery

Install pinned preview dependencies into an isolated environment, then from repository root run:

```sh
python3 -m pip install --target /tmp/lunar-veg-preview-deps -r art/vegetation/review/requirements.txt
PYTHONPATH=/tmp/lunar-veg-preview-deps python3 art/vegetation/review/qa_asset.py --base . --source . --out /tmp/vegetation-geometry-report.json
PYTHONPATH=/tmp/lunar-veg-preview-deps python3 art/vegetation/review/gallery_build.py --base . --source . --template art/vegetation/review/gallery_template.html --qa art/vegetation/review/qa_status.json --out /tmp/Vegetations-Feldbuch.html
```

The independent QA status is tied to the exact concatenated three GLB SHA256 hash per model; altered bytes cannot carry approval silently. The gallery embeds actual geometry and three-angle previews, requires no network, supports model rotation/zoom, LODs and existing-original geometry comparison. Its **Dot geprüft** status means candidate QA only. The human can approve, request revision and write notes per model, and export/import `lunar-vegetation-freigaben.json` with model hash. The default has no user approvals. User approval does not itself change Git or the active game. Use exported JSON as an explicit review record. On browser restrictions (WebGL/local storage), static images and JSON export still give review access; no credentials or private paths embedded in the HTML.

See `qa_status.json` for candidate-level root checks, `geometry_report.json` for independent actual GLB metrics, and `evidence/` for the CPU multi-angle and LOD comparisons. The original source candidate files and their own reports are under the six adjacent scoped folders.
