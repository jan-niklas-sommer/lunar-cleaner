# Atlas Worldpack - immutable static terrain and vegetation pilot

**Development proof only.** This does not change generation, world selection, save
migration, economy, coop or frost authority, or activate a new product route.
The normal renderer still uses the original sampler; missing/mismatched pack data
must fail the cache lookup and use the exact original path (or reject a mandatory
approved package in a future explicitly gated product). No baked world is shipped
by this source change.

## Scope and data

The one existing curated Seed 42 recipe (explicit PlanetSizeProfile V2) for each
Small/Medium/Large size is used; size terms are taken from the actual selected
terrain, not inferred from radius or hardcoded a second time. This is the static terrain foundation for three hand-polished worlds.
The additive V2 vegetation section described below uses the SAME container
and immutable source binding; further independently versioned sections can
later share this directory. No other generator,
layout, world clock, asset registry or shader is introduced.

- One 33x33 regular lattice per original ChunkGrid ID. Each sample stores the
  actual elevation (f64), normal xyz (f64), moisture (f64), water kind (u8).
  Body direction is recovered with the exact existing max-component
  normalization and checked at cook time; body position uses the original
  radius + elevation and multiplication, with no lossy quantization.
- Near 32 / Mid 16 / Far 8 all use exact integer subset addresses. The unchanged
  topology/zipper, orientation, support values, water clipping/fan and shoreline
  provenance are used for each actual edge-count spec. No static per-variant
  mesh copy is stored. The old terrain builder calls the same common helpers
  and still samples the original ForestTerrain when not using a cache.
- Shoreline bisection originally reads 42 intermediate ground heights plus
  the final actual terrain sample. Cook each possible actual crossing in the
  union of the invariant interior and four independent zipper strips for the
  8/16/32 variants once. LOD edge counts 2..segments remain powers of two.
  Store genuine crossing direction, UV, support, moisture and water kind;
  reconstruct the original water radial position/normal. Exact shoreline
  endpoints retain the original EarthVertex path and need no crossing record.
  Wet EarthVertex
  still uses the existing clipping routine. No fake water surface/level.
- Stable chunk origin is separately baked with the original exact center
  ground query. Nothing uses a camera-relative or snow-modified baseline.

Signed zeros and all f64/f32 bits are checked by the separate reference
verification command, including actual earth/water indices, lattice/edges,
water source IDs, normals, UVs and the chunk origin. Compiler/FP-target parity
must be demonstrated for any release producer/consumer configuration;
the non-cryptographic identity is not proof of bit parity across toolchains.

## File contract and capacity

LE binary .alwpack, 8-byte magic, version, exact identity byte count,
directory count, identity, canonical sorted directory and contiguous payloads.
V1 only recognizes section kind 1 (terrain); reserved field must be zero.
Each 28-byte directory row contains chunk ID, kind/reserved, u64 offset, u32
length, u64 checksum. Each page repeats its chunk ID. Parser rejects unknown
version/kind, wrong identity, duplicate/foreign IDs, noncontiguous intervals,
truncated/extra data, invalid lengths/nonfinite data, missing/duplicate crossing
keys and bad checksum. Elevations and origin radius must remain within the
actual selected terrain envelope with a small floating-point allowance.
Crossing directions must lie on the normalized chord of their exact sample
endpoints, with consistent interpolated UV (allowing reciprocal f32 rounding
and exact endpoints). This checks plausibility, not proof of arbitrary data.
Directory open checks its structure; payloads are checked
on demand before use, not claimed globally verified at open. Missing chunk
returns None. File is not accepted as a world identity source.

Identity contains exact selected recipe/size/terrain/version and seed terms
including all twelve actual terrain setting f64 bit patterns. A stable source
stamp incorporates terrain, biome, streaming, chunk mesh, size and cooker
sources, Cargo.toml, dependency lock, architecture and OS. CRLF source text
is normalized to LF before hashing and length-prefixing; no other bytes are
trimmed or normalized. Toolchain/profile parity is still a separate gate.
Actual parsed asset-derived size
terms are included, rather than invalidating on unrelated price changes in
balancing.toml. No GLB, authored static placement or road data enters V1 terrain.
V2 vegetation additionally binds the actual existing layout recipe and
selected Homebase plan (below), not a new game/world identity. Later asset
sections must bind their actual additional input assets. FNV-1a checksum/stamp catches damage and
conservative incompatibility; NOT authentication, arbitrary-manifest or
adversarial-tamper verification. Future distributable package authenticity needs
the normal trusted release manifest. Old saves are not changed.

Raw lattice = 1089*41 = 44,649 bytes per chunk, plus 32 bytes page record overhead,
28 bytes directory and 49 bytes per genuine possible crossing. Upper bound
1 MiB per page; full directory bounded by actual selected graph. The three
current grids have 4,704 / 18,816 / 98,304 chunks, so raw lattice alone would
be about 200 MiB / 801 MiB / 4.09 GiB respectively (not complete file estimates).
Full world baking is intentionally NOT done. Next evaluate compression,
regional pack authoring, content-dedup, actual crossing density, cold/warm I/O
and bounded renderer residency before choosing release footprint. At 240
resident pages the raw lattice bytes alone are roughly 10.2 MiB; CPU structures,
shore crossings, mesh data, directory, OS file cache, GPU buffers and temporary
conversion are additional. There is no dense canonical frost raster, atlas
or mutable gameplay state in the pack.

Writer streams one page at a time to a fresh seekable output, then finalizes
directory. Reader opens only bounded metadata, seeks exact one checked page;
no all-world read/check and no duplicate global scalar cache. CLI deliberately
caps each invocation at 256 pages, explicit IDs or rectangular face region.
Interrupted output is rejected; CLI never overwrites an existing file.
No additional crates or runtime plugin changes.

## Proof commands for Lasse (not executed on Jan)

```powershell
cargo test --locked --example forest_worldpack_cpu actual_three_curated_pilots
cargo test --locked --example forest_worldpack_cpu deterministic_and_bounded_reader_rejects_bad_inputs
cargo test --locked --example forest_worldpack_cpu structural_validation_rejects_bad_height_origin_and_shore_even_with_checksum
cargo test --locked --example forest_worldpack_cpu normalized_source_stamp_is_checkout_line_ending_stable_without_trimming
cargo test --locked --example forest_worldpack_cpu worldpack_union_contains_all_supported_mixed_zipper_edges
cargo run --locked --release --example forest_worldpack_cpu -- pilot assets medium
cargo run --locked --release --example forest_worldpack_cpu -- pilot assets small
cargo run --locked --release --example forest_worldpack_cpu -- pilot assets large
cargo run --locked --release --example forest_worldpack_cpu -- bake assets medium C:/temp/atlas-medium-pilot.alwpack --pilot
cargo run --locked --release --example forest_worldpack_cpu -- verify assets medium C:/temp/atlas-medium-pilot.alwpack
# Example rectangular region (face, u, v, width, height; chosen explicitly):
cargo run --locked --release --example forest_worldpack_cpu -- bake assets medium C:/temp/atlas-medium-region.alwpack --region 5 10 10 2 2
```

Pilot selects an actual cube-face seam and actual coastline from the original
sampler, plus a shared chunk edge containing consecutive actual wet/dry
samples (prioritizing cube-face edges; falling back to a bounded same-face
search). Medium includes measured route chunk IDs 18185 and 18186. Each page
is compared with the runtime generator for six representative variants, and
the real near/far shared wet edge must contain genuine matching water
intersections. If bounded search cannot find that edge, pilot explicitly fails
the acceptance gate rather than claiming a dry seam proves the wet case.
Separate topology union test exhaustively verifies all independent mixed edge
combinations once in this example, not in every other example importing the
mesh module. Authored headless tests, not run or passed on this PC.

## Later integration seam

Use WorldpackIdentity::from_terrain from the actual terrain instance; construct
WorldpackReader::open with this expected terrain and a file handle in bounded
background I/O. Use read_chunk(id) then page.geometry(current_spec).
Cache immutable Arc<ChunkGeometry> keyed by actual world and complete
ChunkMeshSpec including all four neighbour edge counts. Ground and snow both
share the exact base Arc, not copied variants; snow's sorting/scratch/topology
is private. Validate existing streaming ticket/epoch/request at publication;
invalidate on actual world/terrain version/owner replacement. No active
movement, collision, ordinary/kinematic objects, melt receipts, FrostSurface,
save or coop should read this visual page as authority. Preserve water support
and snow seam contracts; validate one full exact page before reuse, not repeated
sample-by-sample noise validation on every snow rebuild if identity is trusted.

No race-to-publish, startup all-world preload or single huge GPU upload.
Explicit prefetch and residency budgets, canonical body coordinates and unchanged
native staging. Next compare identical selected Mid/HD Solo route and LOD seam
cold/warm; first-frame geometry, water shoreline, authored ground support,
movement, CPU/GPU timings, actual cold/warm page I/O, resident memory and
visible melt/receipt parity. Validate all three sizes and split/guest paths
separately before production routing. This patch is a foundation, not a native
performance certificate.


## W2 - admitted vegetation pages (additive, no activation)

The existing layout owns the slot IDs, biome roles, slope/water and road/village
clearances, arch eligibility and construction exclusions. A page calls
`ForestLayout::vegetation_for_cell(terrain, NodeId(chunk_id))` exactly once
at cook time. It preserves ONLY admitted rows as stable sorted IDs (no second
generator, no missing-slot placeholders, no preallocated dense whole planet).
Each row keeps the exact f64 direction, ground position, yaw and scale, and
an explicit stable vegetation-kind tag. It has no mesh/GLB/physics ownership.
Existing streamed support/collision checks, genuine object frost, LOD, active
object identity and gameplay/receipt owners remain unchanged.

**One container:** V1 remains terrain only, with the original
`bake_worldpack` and `WorldpackReader::open` commands. V2 is an explicit
version with the same header and 28-byte directory row, kind=1 terrain and
kind=2 vegetation, canonically sorted by (kind, ChunkId). Each section may
cover an independent selected nonempty cell set. Both required in V2.
V1 readers fail closed on V2 instead of silently ignoring vegetation;
V2 requires its exact bound placement identity. The same reader supports
`chunk_ids/read_chunk` and `vegetation_chunk_ids/read_vegetation`, seeking
only the requested validated checked page. Missing valid cell returns None;
an admitted but empty cell returns Some(empty page). Foreign IDs fail.
A V1 terrain-cache file cooked with an older source fingerprint is deliberately
incompatible (the previous source stamp already included the reader source).
Re-cook source-side cache data; no legacy save/world migration.

**Identity and trust:** Production adapter calls
`PlacementWorld::from_finalized(terrain, layout, plan, start, canonical_recipe)`
only AFTER the actual current selected V2 Seed42 Homebase plan has been
constructed, reserved, and validated. It checks the actual typed plan via
`matches_spawn` and exact construction exclusion set. It encodes the existing
actual plan's `frozen_selection_bytes()` (including zero-exclusion case),
actual excluded IDs, and the original canonical layout recipe digest.
The trusted caller callback must use the existing validated core
`global_save_profile(terrain, layout, SNOW_M)` / profile rebuild check to obtain
`identity().layout.recipe_digest` and return a FinalizedPlacementCertificate
with the actual same source-prepared typed Homebase owner's frozen selection
bytes. The binding compares those bytes against the exact supplied plan.
The existing plan matcher does not itself pin the recipe or prove a V2
source-prepared selection. Never use an independently recombined V1 plan,
an arbitrary nonzero digest callback, or tokens from the pack/raw layout.
This module deliberately neither imports the large gameplay/save graph nor
recreates its identity. The certificate is a trusted producer/consumer
precondition, not file authentication or proof against a dishonest callback.
Actual source stamp
also binds layout/road index/placement source with normalized CRLF/LF.
The exact actual profile/selected marker and settings are checked. Layout
cannot mutate while the binding borrows it; invalidate reader and cached pages
on actual layout/epoch/owner replacement. A valid finalized plan may have NO
reserved vegetation IDs; empty exclusions alone prove nothing.

The example's **fixture** binding is a distinct, nonshipping V2 identity
domain using the actual original raw deterministic layout and its current
reservation list. It deliberately omits any purported canonical digest or
Homebase selection. It cannot open finalized packs, is unavailable in shipping,
and is not evidence that an unreserved raw world is a shipping layout.
No fixture data can be selected as the product source.

**Budget/validation:** each vegetation page is 8-byte header + 73 bytes per
row (u64 ID + 2*DVec3 + u8 kind + 2*f64). Count bounded by actual selected
`vegetation_subdivisions^2` slots, hence 64/64/121 maximum in current size
profiles, 4,680 / 4,680 / 8,841 bytes per full page. Only admitted rows are
encoded. Theoretical full planet row payload before headers/directory
if *every possible slot* admitted: about 21 / 84 / 828 MiB (actual substantially
dependent on generation rejection; not measured). No full planet bake.
Directory count bounded by 2*coarse cells, and each section's length validated
independently before allocation. Reader checks row count, length, version,
checksum, repeated cell, strictly increasing IDs, real cell/slot ID and geometric subcell membership,
excluded IDs, known kind, finite/unit direction, radial anchor support within
actual elevation envelope, yaw and actual current 0.61..1.25 scale range;
checks are plausibility, not proof of adversarial recomputed checksums.
Exact regeneration compares every admitted row bit-for-bit including f64
values and stable ID/kind. No procedural sample/placement regeneration on page
read; only explicitly requested offline parity verification does so.
Every decoded page retains a cheap shared immutable PlacementSourceKey
(Arc of the exact terrain and placement identity). It is designed to key
residency by (source key, ChunkId); hash equality alone cannot certify a
hit, distinct Arc instances compare complete identity bytes. No large plan
certificate is cloned per decoded cell.

### W2 bounded acceptance commands for Lasse (authored, not executed)

```powershell
cargo test --locked --example forest_worldpack_cpu actual_bounded_vegetation_fixture_reservation_binding_and_section_roundtrip
cargo test --locked --example forest_worldpack_cpu vegetation_reader_rejects_bad_record_shapes_even_with_recomputed_checksum
cargo test --locked --example forest_worldpack_cpu planning_only_homebase_cannot_mint_finalized_vegetation_binding -- --ignored
cargo run --locked --release --example forest_worldpack_cpu -- vegetation-pilot assets small
cargo run --locked --release --example forest_worldpack_cpu -- vegetation-pilot assets medium
# Large uses the same bounded selected-cell fixture; actual world layout generation
# itself is not a cheap per-cell step. Run on the acceptance machine explicitly.
cargo run --locked --release --example forest_worldpack_cpu -- vegetation-pilot assets large
cargo run --locked --release --example forest_worldpack_cpu -- bake-vegetation-fixture assets medium C:/temp/atlas-medium-fixture.alwpack --region 5 10 10 2 2
cargo run --locked --release --example forest_worldpack_cpu -- verify-vegetation-fixture assets medium C:/temp/atlas-medium-fixture.alwpack
```

Fixture tests use actual generated original slots, independent cell sets,
roundtrip order independence, missing cells/section separation, rejection
of foreign size/layout or changed exact reservation, and actual removal of
one reserved slot without modifying siblings, plus reservation of every actual
admitted slot of a separate requested cell to prove Some(empty) versus absent
None. Tests also compare old/new opaque source keys and independent identical
binding keys before caching. Separate malformed-page tests
recompute the non-authenticating checksum to exercise structural checks.
The ignored explicit real Homebase planning proof ensures a planning-only
plan cannot invoke the canonical digest callback. None of these authored
tests replaces actual finalized production adapter acceptance.

### Later production connector and native acceptance

Once existing core owns verified `NativeProductSources.world/plan` (or
equivalent selected immutable runtime after construction) and canonical
profile, pass their same terrain/layout/plan/start to the finalized binding.
Cook with `bake_worldpack_with_vegetation` to an approved output using explicit
terrain and vegetation IDs/regions; open as `WorldpackReader::open_with_vegetation`
with the actual binding. File can be generated offline by a future tool that
owns the actual full source preparation; this example deliberately only exports
the nonshipping fixture and cannot authenticate a shipping profile by itself.
Compare actual finalized cached anchors and original generator in all three
sizes, including an actual Homebase reservation / zero-exclusion site,
cube faces, dense forests and arid rocks, road edges and both observer charts.
Publish same stable IDs and exact supports through existing decoration/physics
owners; missing pages use the canonical generator fallback without deriving
new world identity or changing economy. Measure actual cold/warm I/O,
resident pages, render and CPU before selecting the shipping footprint.

## W3a: original road graph, opt-in nonshipping V3 fixture

`road-pilot <assets> <small|medium|large>` prepares the original selected layout once per invocation; the caller explicitly requests **only one** terrain and vegetation page alongside the complete road graph. The original ALWPACK directory adds kind 3 to V1/V2's unchanged layouts; fixture V3 is explicitly rejected by both older readers. Existing source-stamped artifacts may need recooking. Road fields come from `ForestLayout::roads()` (no approximation): canonical ID encodes the smaller/larger node, with the full kind, jittered unit directions and five binary64 width/length/support values stored once at the smaller endpoint. The larger endpoint stores only the stable ID; this also works across cube faces. The bounded container distinguishes admitted empty cell, missing cell/owner and invalid foreign ID. W3's manifest and expected per-cell checksums come independently from the same immutable layout; like the existing checksum they guard accidental damage, not hostile content.

This is **endpoint incidence, not spatial coverage** of a road curve or its width. It is not a replacement for `roads_in_cap`, near-road distance or junction tie-breaking. No active renderer, index, Homebase, colliders, save/coop paths or hand-authored assets change. Runtime activation needs a separately finalized authoritative build, verified spatial coverage, village/building sections and actual matched native evidence. The fixture stores a small offline road index; do not generate the procedural layout at runtime merely to open the future product cache.

### W3b – complete original anchors and selected canonical settlement rows

`village-pilot <assets> <small|medium|large> [count|all]` defaults to **one** ordinary settlement (stable-ID sorted). `0` cooks anchors only; `all` is the explicit potentially expensive every-ordinary-village cook. The real layout is generated once. The existing immutable typed `place_village_v2` is called exactly once per selected ordinary village; its complete result is preserved: stable seed/village/slot identity, original authored model family slot, binary64 world poses, footprint, connected road ID, every entry path sample and foundation relief, optional plaza, role-slot decor anchors and their poses/limits. The compact model family decoding table accepts only eight original authored cabin IDs, never a path supplied by the file. The unchanged product data and source stamps plus a fixture-specific manifest bind this exact selected composition set. Every encoded road/building/plaza relation resolves against the actual immutable source graph.

ALWPACK V4 adds directory kind 4 with independent bounded versioned pages. A present cell can be empty, contain an anchor without a composition, or contain an anchor plus the complete real V2 composition. An omitted directory page is missing, never a known empty cell. The original Homebase anchor is preserved but always **anchor-only**: it is not the selected/finalized station or construction exclusion certificate. This is intentionally opt-in nonshipping. All settlement IDs use their original stable node owners, not geographic footprint visibility. The pilot validates every anchor and every cooked field bit-exactly, all building/decor stable IDs, and attached road IDs. It does not duplicate the original generator just to replay, and does not claim unselected villages have been composed. This adds neither a production placement/culling path nor a broader asset catalogue, mesh generator, world authority, save or coop route.

### W4 – complete immutable original-order *planning* snapshot (nonshipping V5)

`snapshot-pilot <assets> <small|medium|large>` is deliberately complete and may be slow: it cooks one original ForestLayout and one genuine `place_village_v2` composition per original village, **including** the historical home-site composition used by the canonical planning procedure. V2 dispatch already delegates to the same V2 recipe; do not generate it twice. The Homebase selected station/spawn and final construction vegetation exclusions remain **unproved**. V4 still rejects a populated home-site page.

V5 extends the same ALWPACK directory with exactly one kind-5 metadata page at cell 0. Its complete-only versioned envelope contains the exact original-order village ID sequence, original home-site ID, sorted full stable RoadId set and checked building/plaza/decor/route-point totals. The entire nonempty road directory and full village directory are mandatory and must exactly match independently expected fixture membership; neither partial selection nor additional empty pages are allowed for these sections. Terrain/vegetation pages remain separately selected. `read_layout_snapshot` reads each road once, checks the complete matching endpoint-reference set, returns original RoadId order and reconstructs original village order from metadata. Missing/foreign/repeated rows, wrong counts, unsupported version/mode and damaged checksums are errors. All original typed rows (not just summary counts) are replayed bit-exactly by the pilot. This is data for the future explicitly validated import-only constructor, not a runtime cache activation or a second layout generation algorithm.
