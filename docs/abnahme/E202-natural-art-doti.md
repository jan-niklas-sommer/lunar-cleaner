# E202 - original geological artwork and verified source binding

Source baseline 82124a3, original art authored for Eisplanet. The Garden of the
Sea user look is only a qualitative inspiration: welcoming shape silhouettes,
matte cool natural substrate and warm accents. No external model, image,
texture, recording or third-party source files copied. Existing E107 project
basalt palette and geological modeling conventions are the stylistic context.
No changed E92/E107 ordinary nature manifest, vehicle, tool or building art.

## Genuine new GLB assets and editable sources

- `assets/nature/reactions/natural_geothermal_vent.glb`: asymmetrical
  sloped and fractured fumarole shoulders, warmer mineral collar turning
  into a recessed molten throat. Not a tall stylized toy volcano, not a
  normal basalt prop tagged as warm. A continuous closed sculptural mesh.
- `assets/nature/reactions/natural_exposed_lava_pool.glb`: low irregular
  scalloped cooled-stone pocket, broad russet/orange molten centre, two
  darker cooling crust tongues connected to the same actual surface. No
  coplanar glowing layers, floating stones or assembled primitive stand-ins.
- `tools/nature/reaction_models.py`: completely reproducible editable
  original geometric profiles / colour and material gradients. Standard
  library to generate/validate GLBs, NumPy/Pillow only for optional CPU proof.
- `assets/nature/reactions/manifest.json`: exact canonical UTF-8/LF source hash (checkout line-ending independent), authored path,
  binary SHA256, measured conservative dimensions, triangles, bounds,
  appearance anchor coordinates and provenance. Original in-project art,
  no imported license burden. No claim of actual Bevy native acceptance.

| Actual asset | Radius upper mm | Height upper mm | Sole min Y | EnvironmentSource Y | Triangles | Welded vertices | GLB bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Fumarole | 285 | 113 | -24.0 mm | 45 mm | 720 | 362 | 110924 |
| Lava pool | 274 | 22 | -17.65 mm | 12 mm | 960 | 482 | 145528 |

Both assets +Y up, metre scale, exactly GroundAnchor root (identity) and
EnvironmentSource child at actual interior throat/pool location. Geometry
itself is continuous, mapped UV and explicit per-vertex colours PBR matte
nonmetal material with restricted warm emissive surface patches (not an
additional light source). 5 material primitives each; no textures or external
URI, no duplicate image payload. Exact total 256452 GLB bytes. No LOD fallback
or per-frame mesh rebuilding; actual game ModelRegistry can load once and
reuse shared immutable meshes and materials. A natural source is not an E92
flora spawn, so ordinary ambient placement does not instantiate it.

## Executed independent CPU evidence

`python tools/nature/reaction_models.py --check`: both GLB files regenerate
byte-for-byte, exact manifest source and GLB SHA, normalized normals/winding,
finite UVs and vertex colours, no degenerate triangles or duplicate faces,
welded manifold with each undirected edge twice and opposite directions,
positive signed volume, actual named anchors and bounded envelope. Also
compares the real binary hashes, dimensions and paths against the typed Rust
registry in `reaction_runtime.rs`.

Independent `trimesh.load(..., force='scene')` imports both real GLBs; merged
geometric vertices yield the exact triangle/vertex counts above, `is_watertight`
and `is_volume` both true, recognizes `GroundAnchor` and `EnvironmentSource`
scene nodes, measured identical bounds. No separate required dependency for
gameplay or release build.

`docs/abnahme/E202-natural-art-cpu.jpg`: actual GLB triangle raster CPU
inspection, three-quarter, reverse low and overhead views each. Looked at
first version and reworked plain circular outlines into broken shoulders,
scalloped mineral crust, contrasting cooling tongues and readable warm
recesses; corrected proof labels. Lighting is deliberately a *CPU studio
approximation* of exported vertex colors, normals and emission, not a Bevy
native shader or gameplay proof. Isolated visual stage has no terrain, so
sub-ground roots are visible in the proof. A genuine in-game ground-contact /
partial reveal / active source view is still open; do not label it passed.

## Runtime contract (implemented scoped data binding)

`source_art_spec(kind)` returns canonical original GLB path/hash/dimensions,
EnvironmentSource height; `spec.model_slot()` uses the existing real registry
without fallback. `verify_asset` now checks exact original asset SHA256 and
measured upper dimensions, not merely a nonzero arbitrary hash. It still
requires actual imported and visually validated proof, not raw manifest
presence. New catalogue version 2 first active-world authoring; version 1
was previously provisional unactivated art-free metadata and is explicitly
rejected, not silently moved. No existing game save modified.

`record_for` requires exact authored radius/height fit in immutable config
upper envelope; no art resize. True actual center/normal oriented body-space
bed plane and 16 directions at half radius + full measured radius. Actual
signed support-plane error must be ≤8mm; small actual sub-ground root
(17.65mm/24mm) prevents floating and shallow pool's centre can be seen.
Both original frozen biological/coast/starter/ice cover checks and additional
support samples pass for a site or it is discarded. The exact same center +
32 directions are stored once in the bound layout indexed by real owner hex
and checked for actual positive remaining thickness at any point through the
confirmed depth sample; prior center-only isolated kernel behavior is
unchanged. A touched source is checked once, no global/per-frame scan.
New actual partial-removal test proves that a center-only genuine E97
confirmed removal with nonzero remaining cover cannot activate the source
queue. Layout v2 binds actual authored radius and sampling version. This is conservative
physical sampling of original relief, not a native rendered mesh contact
claim. Unsuitable seed/profile legitimately yields fewer or zero sources;
no forced placement. Existing CPU real seed test includes plane support and
forged asset fingerprint rejection (queued with root combined test).

Actual model presentation hook: one world-local existing ModelSlot per
frozen authenticated source ID; no E92 random nature spawn. Set absolute
position `record.direction * record.ground_mm as f64 / 1000.` and local normal
rotation `Quat::from_rotation_arc(Vec3::Y, record.normal.as_vec3())`; use actual
WorldOrigin render translation as existing E200. Keep same stable position,
body normal, asset path and ID while frozen/exposed/rejoining. A model must
not get heat based on visibility request/camera/render-distance or loading.
Existing confirmed source state controls visual treatment, never new deposit
or work. Any inactive/exhausted source material variant must be separate
cache sharing actual source mesh and original PBR materials, no per-instance
asset duplication. GroundAnchor and EnvironmentSource must be checked on
actual imported world; match measured original hash through package check.

Exact central attribution action required, separate from the asset commit:

```rust
// Append after Dev, preserving all prior serde tags in session/types.rs.
Natural(crate::planet::reactions::SourceId),
// root authoritative source mapping, called only while verified host-owned
// source catalogue installed. No player/dev/vehicle identity borrowing.
|source| Some(Cause::Natural(source))
```

Then tighten `natural_bindings` to require `Cause::Natural(source)` exact
identifier rather than mere non-existing actor; only confirmed authorized host
queue produces it. `audio/ice_layers.rs` exhaustive cause key must use a
non-overlapping natural ID namespace; `audio/tools.rs` exhaustive cause label
must use a source key only (do not play actor equipment loops for sources).
`stats/production.rs present_cause` natural is not active player/vehicle/robot;
`personal_owner` already None for natural; team volume accounting remains
canonical existing E101 once per actual paid-removal batch, no new wallet,
no arbitrary actor income, no added bonus. E128 resource-yield research
premium explicitly excludes Nature and Dev per agent coordination. Existing
`tools/thermal.rs` research tool scaling must not amplify natural source
budget: natural offers appended only to genuine `VolumeRound::process`
transaction after existing player research path; explicitly exclude a
natural cause if that ordering changes. No player/Natural action accepted
from a guest. Snapshot/rejoin only actual bounded immutable frozen natural
catalogue and confirmed row state, validated source IDs. Protocol change
central parent owns. Existing E101 per-field `causes` only deduplicates
actual causes; direct material amount, auto remainder, and completion bonus
are canonical once, no extra natural-specific payout. All existing older
Cause wire tags untouched. If zero income from natural melt is desired, that
is a separate E101 policy change (currently team-wide real paid volume),
not something a visual worker should silently fake.

## Still not accepted

No game/native GPU render or parallel Cargo in this worker. Parent must
compile actual modified source, install genuinely verified imported art,
provide distinct authoritatively validated Cause and E101 integration,
connect CP02 and guest snapshots, and prove actual frozen/melting/reveal
and source ground support in game with at least one source of each family.
Do not treat original model manifest or CPU studio image as native acceptance.
