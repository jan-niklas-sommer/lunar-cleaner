# Atlas Worldpack V1 - immutable static terrain pilot

**Development proof only.** This does not change generation, world selection, save
migration, economy, coop or frost authority, or activate a new product route.
The normal renderer still uses the original sampler; missing/mismatched pack data
must fail the cache lookup and use the exact original path (or reject a mandatory
approved package in a future explicitly gated product). No baked world is shipped
by this source change.

## Scope and data

The one existing curated Seed 42 recipe (explicit PlanetSizeProfile V2) for each
Small/Medium/Large size is used; size terms are taken from the actual selected
terrain, not inferred from radius or hardcoded a second time. This is the first
static terrain section for three hand-polished worlds. Other independently
versioned sections can later share the same directory concept. No other generator,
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
balancing.toml. No GLB, authored static placement or road data is currently
consumed or claimed verified. A later authored package must version and hash its
actual additional input assets. FNV-1a checksum/stamp catches damage and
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
