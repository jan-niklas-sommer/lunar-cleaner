# E249 / E281: original HD woody geometry for a future authenticated peer

Source candidate only. No new scene, renderer, authority, saved world,
network selection, migration or runtime activation. Existing normal HD
Solo stays on the actual currently published LOD0 witness. Historical
banks, older saves and selectors remain untouched.

## Shared original geometry source

The existing OwnerTreeSurfaceCache now supports the actual immutable
loaded original GLB Scene(0) graph without spawning a second instance.
Exact AssetServer scene path/label, actually loaded dependencies and
WorldAsset are mandatory. The graph walk retains source-root transforms
exactly as the existing live identity holder, validates unique Ground,
Holz/Laub hierarchy, woody ancestors/visibility, mesh/asset paths and
bounded actual triangle indices/vertices. Same original source/wood
model-space signature must match an already-captured published BVH.
If the original source was captured first, the existing stricter local
verify_published checks the real live instance against that same
signature. The single cache holds one geometry per measured family, not
another scene or a copied mesh bank. Native caller independently checks
VerifiedOwnerTreeBank immutable file stamps and exact measured bounds,
meshes, vertices, triangles and no zero-area primitives. Source capture
alone never claims a current visible local root.

The actual source handle is requested only for families in the bounded
remote patch, by the existing AssetServer. Max one expensive capture per
real preparation call; failed immutable source measurements are not
retried at render rate. Unknown/pending source family may only clear
when its measured conservative envelope cannot overlap the candidate.
Real asset modification/removal invalidates the existing bank binding
and both local/remote reads.

## Complete canonical per-peer vegetation patch

project_vegetation_only uses EXACT existing preview_global_layout
cube-face conservative candidate-cell planes and the same
layout.vegetation_for_cell recipe, stable VegetationId and chart
inclusion, without constructing roads/village views. Strict bounded
source cells/slots/anchors, full source result or unavailable (never
truncate a falsely clear prefix). Actual native remote patch uses
DecorBodyPose::plant, canonical measured family radius/extent, original
yaw, ground anchor and exact f32 uniform scale cap. Bounded query centered
on the actual Host-owned authoritative PeerPoseSnapshot after real
network poll; full coverage extends beyond 18m body reach by measured
max woody extent; refresh immutable patch after real 6m motion. Query
denies coverage exhaustion/unknown possible wood overlap. Exact source,
same authenticated SessionBinding, actual pose and monotone
source/tick/accepted/simulated sequence required. No fabricated Guest
position/collider. Same foot-sweep narrow phase, original curve margin
and visit/triangle/interval bounds as current local native HD body.

New source interfaces, not registered:
- OwnerTreeSurfaceCache::capture_loaded_source(world,handle,stem,generation)
- project_vegetation_only(layout,terrain,basis,bounds,max_cells,max_anchors)
- native_owner_trees::prepare_authenticated_peer(world): actual Host
  authoritative peer, existing explicit verified bank/world bind required
- NativeOwnerTreeCollision::authenticated_read(actual_peer,source)
- NativeOwnerTreeCollision::sweep_authenticated_peer(read,binding,from,to,...)

The existing bind_verified_solo and selected_hd_view still reject all
Host/Guest roles. Do not silently relax them, infer an authority from a
plan/hash/asset handle or call this candidate in historical worlds.

## Remaining real network activation gates

1. Explicit fresh isolated same-bank HD network profile with immutable
   original Homebase plan and verified bank/source terms on both sides.
   Separate new private Host slot/ticket; no cross-profile import,
   migration or fallback to old Solo/Host saves. Guest actual read-only
   selected identity, never a second paid owner.
2. Actual trusted spawn and current authenticated peer lifecycle before
   any movement, including source loading and pose binding. This patch
   has no raw spawn read constructor; future Host must expose its real
   selected spawn and prove bounded original geometry before admission.
3. Actual remote village/terrain/building support and object/heat contact,
   not current Host-local WorldSupport/SceneContactQuery reused beyond
   its loaded bounds. An independent exact bounded original support read
   or explicit availability denial must precede remote control. Same
   existing canonical movement and original local published HD checks.
4. Actual selected role/obstacle integration and two-machine proof with
   remote actor beyond current Host local render footprint, including
   cube edges, old/no source rejection, matching bank only, same-source
   source-vs-published woody signature and no clipping/through-tree
   motion. Full V15/industry/fleet/Station composition remains separate.

Source-only regressions cover source-root transform equivalence and
bounded vegetation-only equality at seam/poles, cap/foreign-world
rejection. No builds/tests or asset sweeps executed locally. This is
not an accepted native HD network game or a performance claim.
