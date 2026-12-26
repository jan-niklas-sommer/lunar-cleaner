# E154 – Vehicle frost eligibility: actual authoring and regression audit

This material-only separation is part of E154, not a second weather shader.
It is integrated in the ten existing full and LOD vehicle GLBs. The
E152 vehicle source and both versions of all five vehicle geometry files
were checked unchanged at worktree base `8f870da` versus `fd37c01`.
No external art, textures, new triangles, material overlays, vehicle
dimensions, anchor changes, animation changes or gameplay values.

## Local material classes

- `Vehicle Exterior Paint <palette> / FrostTop`: only explicitly
  authored outside exposed upper faces, with actual geometric
  local outward normal Y > 0.25. Existing original paint-selection prefix
  and factors preserved.
- Other `Vehicle Exterior Paint ...`, exact exterior Grille/Hem:
  ordinary wear/dust only. Unrelated seals, interior, glasses,
  gauges, seats, tires and legacy colors remain protected.
- G-Klasse: outer cab roof, exposed bonnet and roof carrier cover;
  cabin door sill and inner roof are excluded.
- Cessna: outer skin, upper wing and horizontal tail; no inner liner,
  glazing, trim or cockpit.
- Unimog: outer cab roof and outward top of tank; no inner door lip.
- Hovercraft: outward upper blue shoulder slope. No frost on the
  broad flat top deck, which includes the open cockpit and footwell.
- Raumschiff: upper outer shell and wing surfaces; no inner insulation,
  cockpit, luminous thrusters or pods.

The material class is chosen at authoring time only. The runtime
uses the shared E154 weather material system and original paint.
No generic upward-normal check is allowed to mark all upward faces:
open cockpits and seats also contain upward-facing normals. A single
stable model-local XZ noise projection is recommended for upper
surfaces. Keep geometric orientation distinct from normal-mapped
PBR shading, including arbitrary planet orientation and LOD swaps.

## Reproduce / verify

From the repository root, no Cargo or GPU use is required:

```text
python tools/models/vehicle_models.py --assets-only
python tools/models/audit_vehicle_weather.py --catalog docs/review/e154/vehicle/vehicle-catalog.json
python tools/models/check_vehicle_trims.py --baseline 43872f2
python tools/models/validate_vehicle_models.py
```

All four commands actually exit 0 on E154 base 8f870da + these edits.
See geometry-audit.txt, trim-audit.txt, mechanism-audit.txt and
vehicle-catalog.json. Source: vehicle_models.py and vehicle_weather.py;
independent assertion: audit_vehicle_weather.py. All original oriented
triangle position/normal/UV0/tangent records match E152 exactly when
the new suffix is stripped. All existing material definitions and
articulated nodes, eye/seat/hand anchors, actual protective glass and
trim mapping are identical. Each new material inherits identical
factors. UV anisotropy remains <=1.350 in all ten real assets.

| Type | Eligible tris full / LOD | Area m² full / LOD | Orientation weighted difference* | Added groups per level |
| --- | ---: | ---: | ---: | ---: |
| G-Klasse | 90 / 90 | 12.479 / 12.315 | 0.98% | 2 |
| Cessna | 152 / 92 | 30.153 / 28.967 | 0.16% | 2 |
| Unimog | 66 / 44 | 9.728 / 10.641 | 3.81% | 2 |
| Hovercraft | 176 / 96 | 15.841 / 15.757 | 0.80% | 1 |
| Raumschiff | 66 / 47 | 207.610 / 224.880 | 3.48% | 1 |

*Weight = smoothstep(.22,.78,n.y) on authored geometric normals,
used to compare potential frost coverage between existing LOD shapes,
not a GPU measurement. Actual triangle/normal/vertex/index-buffer
data volume is unchanged. The ten GLB containers grow by a total
11,784 bytes from extra material/table metadata only. Up to two
added material draw groups per rendered vehicle; total across ten
authoring variants 16; 58 potential source material cache entries
across those variants, not per owner.

The catalog and SHA256 list document exact exported assets. Native
runtime verification must still exercise the actual shared E154
shader: cold roofs outside, clear cabin/glass and driver view,
real use then recovery, vehicle LOD and state retention, and shared
material/cache counts. These source-level regression results do not
substitute for the parent-coordinated actual in-game and GPU proofs.
