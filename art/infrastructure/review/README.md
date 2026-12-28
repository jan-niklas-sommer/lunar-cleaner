# Cozy infrastructure asset review — 28 December 2026

**Candidate art only.** 25 model entries and 73 real exported GLBs. All candidate-level QA results are tied to the exact ordered SHA256 of each model's GLB bytes in `qa_status.json`. The user has approved the previous nature package, not this new package; the gallery starts with zero owner approvals. No existing game asset, runtime, ticket status, Studio package or player save changed.

## Package scope and actual checkpoints

- Robots: 2 distinct functional-looking melting robots with 3 real LODs each, plus seated helper with 10 original weighted skins retained at LOD0. Original anchors / visible hull and belt closure / true rotation clearance rechecked. Candidate-level visual revision corrected the roof gasket and distinguished large from small. No fake LOD copies for the skinned helper.
- Automation: 8 supply models, 24 GLBs; exact old attachments, unit pipe axis/radii and actually exported joint, sleeve and cradle clearance tests. 12° sampled curve clearance, live-facing display glyphs, actual material and placement envelope. Central mineral vent refined and all principal gas nodules kept across LODs.
- Player and equipment: 4 standing/seated host/guest suits + 2 gloves + decorative fictional jetpack, 21 GLBs. Actual exported original rig and skin data, stable anchors, visible seams, weighted pose checks. New Host + backpack actual six sampled CPU triangle-intersection states: no external arm/leg/helmet surface intersection; intended mount contacts remain. No implied native actual grip/cab or movement acceptance.
- Workshop: 2 measured left/right alternatives, 6 GLBs. 38 exact contract markers / 8 closed collider bodies per model; 37 sampled actual door/lift poses per GLB. Root detected and agent removed coincident deck/ramp seam triangles; roof/bench/panel detail revised.
- Hangar: 4 measured placement variants, 12 GLBs. 61 exact marker transforms and 9 actual closed collider witnesses per LOD; 5 free lanes, 18 actual animated door channels and 12 sampled poses. Hero 14,944 total triangles; lower 5,268 and 2,376 including colliders; all eight lower levels rechecked individually by root for exact contracts and door bounds (57,024/47,520 tests per LOD). Hero bytes remain unchanged.
- Startbase: 1 nominal R2000 visual author reference with 3 LODs, 19,080 / 14,504 / 12,088 triangles. Uses measured E81 deck/ramp/roof/post proportions; actual center path, underdeck, sloped ramp clearance, welded shell topology verified. No substitution for the dynamic E81 curvature, authoritative procedural geometry or collision.

All source generators, original/LOD/pose images, and package-specific QA are in the adjacent directories. Root re-opened every actual exported GLB, checked valid finite triangle geometry / duplicate visible triangles, all applicable original anchors, skin joint contracts, measured station markers and actual collider corner positions/volumes/closed topology. Independent actual 3-angle RGB and movement/LOD evidence reviewed for every model, with iterative rejection/fixes where necessary. Root repeated the player, supply, workshop, robot, hangar (all 12 including low LODs) and base contract validators. See `evidence/geometry_report.json` and the package reports for concrete metrics. Views render actual exported geometry at candidate level; KTX textures/custom native shaders and lighting are not reproduced by the WebGL gallery, station hidden COL meshes excluded. One rigid hero or static projection does not prove complete swept-volume or native runtime contact.

## Rebuild and review

Use an isolated Python environment with `requirements.txt` (tested Python 3.15). From repo root:

```powershell
python -m pip install --target .review-deps -r art/infrastructure/review/requirements.txt
$env:PYTHONPATH = '.review-deps'
python -B art/infrastructure/review/verify_gallery.py --out .review-output --qa art/infrastructure/review/qa_status.json --html Werkstatt-Feldbuch.html
```

The optional `--proof-root` cache reuses independent preview images only when the exact combined model hash matches its checked report. The generated self-contained offline HTML embeds real GLB triangle data with gzip compression through browser DecompressionStream and includes static previews, original comparison for existing models, available LODs, detail / movement evidence, local approval state, notes and JSON export/import (`lunar-infrastructure-approval-v1`). No fetch of external scripts/assets. If inactive WebGL/decompression, fallback to static images. Gallery does not activate models.

Final checked HTML: 8,592,886 bytes, SHA256 `99dcc03d519bb14374f728f3581d0b539bb1cd5d775bc4d5fa720b8c95a70182`. Actual separate headless Chrome 1440x1000 software-WebGL screenshot `evidence/gallery-desktop.png`. 17/17 semantic checks passed: cards, valid data, root QA, zero owner approvals, working WebGL, LOD switch, original switch, details, approval+note hash, isolated localStorage, JSON export exact hash/schema, next pending, exact 25 count, gzip, skinned helper LOD disabled correctly, station variant with lower LODs, and base detail evidence. Test performed only on a temporary copy/profile; the delivered HTML remains unapproved by the owner.

## Remaining integration gate

A real isolated native fit scene should verify actual robot movement/docking, first-person grips and third-person jetpack and seating clearance, widest supported vehicle through both building doors at angles, actual E109 floor/curved terrain contact, animations/materials/Cozy lighting, save/rejoin/Koop and native LOD/large-world performance. No user sandbox was touched or native GPU acceptance claimed here. Do not copy candidates blindly over productive assets or change pricing/collisions to accommodate visible geometry. Preserve previously approved nature art, all other teams and all existing saves.
