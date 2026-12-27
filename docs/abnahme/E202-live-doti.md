# E202 – new actual frozen geological source catalog and host lifecycle

Historical baseline 07fed15 / 82124a3: original authored source art, actual
terrain/support and precise reveal were subsequently delivered in
[E202-natural-art-doti.md](E202-natural-art-doti.md). No native activation
was claimed by either worker evidence.

Base 07fed15, board f613142. Existing independent E202 kernel + new
production-adapter-ready source catalog, runtime and guest verification.
This is the fictional game environmental system only. No real heat/device
model, no additional simulation, no source art or central economy changes.

## Verified missing production prerequisites

Read-only origin source: src/session/types.rs Cause currently has
Player/Vehicle/Robot/Dev only. No dedicated natural attribution. Real
MaterialId has exactly Snow/Ice/Glacier/Blue/Black/Crystal/Ancient/Alien.
assets/nature/manifest.toml has **static** basalt_spire/basalt_cluster
with their own nature GLBs, not an actual volcanic heat source or lava
pool. Actual discovery catalog E199 contains Fossil, Dinosaur, GiantCreature,
Treasure, Wreck, ResearchStation, AlienTechnology, not a hot source.
Search for geothermal/geyser/lava-source/vent records gave only the old
E202 candidate metadata. No approved natural hot-source GLBs/anchors or
existing persisted source objects can be claimed. Do not relabel basalt
or a tool/Dev/player as a natural source. Binding fails closed today.

## Real new deterministic geological family catalog

FrozenReactionCatalog::generate_new(role,actual VolumeRound,PlanetGrid,
frozen ReactionConfig,max_active_ticks) is **explicit at a newly generated
authoritative world** (tick0, no confirmed receipt, empty field ledger,
not Guest). It creates logically existing, immutable new source IDs, not
an old-world retrospective source or claim of current visible assets.
No gameplay defaults/prices were invented: future campaign/planet descriptor
supplies explicitly frozen settings. Seed/WorldProfile and exact geodesic
body directions from existing E202 candidate layout, actual bed/relief/
climate. Each accepted source's own location and four support probes:
actual volcanic biome weight >= frozen positive bound; dry, outside
starter corridor, reasonable terrain normal/ground variation, actual
initial ice cover greater than proposed physical envelope. Initial cover
is actual generated column remainder + removed, stable after thaw. Region
center geothermal source required, each other site also individually
validated. Reject invalid candidates/foreign regions, no forced count.
Can legitimately be empty for an unsuitable seed/profile. Persist stable
SourceId (RegionId+slot), kind, body direction, ground mm, actual ground
normal, minimum initial thickness witness, exact model envelope, frozen
lifetime and layout/config/fingerprint. Source placement bounded by
existing candidate/region/source caps; no per-tick planet search.

Distinct future authored source families (these are NOT present assets):
- natural_geothermal_vent: original stylized vent/fumarole model,
  body-space GroundAnchor at actual terrain contact and EnvironmentSource
  at the actual visible vent emission location.
- natural_exposed_lava_pool: original small stylized visible hot pool
  (no existing Lava MaterialId), GroundAnchor and EnvironmentSource.
- Each record derives local radial footprint <= half frozen pulse radius
  and <=1m; maximum envelope height from that footprint (.45 geothermal,
  .10 pool). These are proposed game art acceptance dimensions, not
  fabricated GLBs or real-world specifications. Artist must supply
  actual independently verified GLB path/original hash, actual named
  anchors and actual bounding dimensions. The runtime verifies distinct
  stable family key, nonzero asset SHA256, exact anchor names and each
  frozen record's maximum footprint/height before enabling the source.
  ApprovedSourceAsset is an internal provider contract; never construct
  it from a guess, fallback mesh, user/network claim or unverified name.
  Renderer uses actual existing source body/normal, no unrelated props.
  Visible gate is real confirmed observed_cover_mm == 0 at source
  support probes + actual approved imported art. Active/Exhausted/
  Expired or SuppressedCompletion may be visually different, status
  never invents thermally active work. A completed field may reveal the
  actual object but does not autonomously initiate a neighbor reaction.

Catalog validate_world reconstructs deterministic frozen metadata for
verification on load/late join against the actual installed original
world; it compares the exact persisted identity/records, never chooses
new placements from current camera or exposed ground. Versioned persisted
source authoring catalog + RE01 queue in bounded ER02 wrapper. Explicit
producer/validator not a second generator clock.

## Real exposure, bounded host transaction

The existing ReactionLayout::bind_reveal_footprints extends the kernel's
center-only test layout ONLY for the new persisted catalog, binding
all footprint sizes into hash; true center + four real localized support
probes on across-chart fields indexed. New production catalog requires
reveal_cover_mm=0: actual maximum confirmed remaining thickness at those
samples must reach zero. This is a conservative physical sampled anchor/
support witness, not a claim of per-pixel complete model envelope; native
approved actual source shape/occlusion still needs its local art gate.
A touched source is visited once even if multiple relevant fields changed;
direct E97 contact accepted only on any actual support-owner chart and
within same local extent. Any corresponding completion/98% auto suppresses
dormant activation rather than converting removal bonus into a child.
Actual contact/receipt checks of existing E202 kernel remain. No guessed
source coordinates, no new material or world state generated by guest.

Production runtime default inactive. install_new and restore require
approved actual source asset proof **and** unique dedicated natural Cause
for every persisted source. All legacy actor and Dev causes rejected,
no active kernel registered as a fake source. New terminal Expired appended
to SourceStatus (prior discriminants unchanged), finite max_active_ticks
frozen in new catalogue, validated when restoring. At existing actual
confirmed tick expiry discards only unoffered budget, keeps actual offered
amount/trigger, no heat, no payout, no fictitious offered work. Original
kernel's finite offer and region limits/receipt checks remain.

Exact central hooks (outside scope, not applied in this worker):
- pub mod reaction_runtime; in src/planet.rs, init optional
  ReactionRuntime resource (default disabled). New campaign planet
  generator calls explicit FrozenReactionCatalog::generate_new only with
  real authorised frozen config and original approved family proof.
  Store catalog+queue together when enabled. No old world gets a new
  retrospective catalog; missing source art/data means no active source.
- In the existing src/planet/ice.rs thaw_tick (one real VolumeRound::process):
  when verified runtime matching actual host local epoch and role, call
  prepare_tick(role,epoch,volume,grid) once. Append returned natural
  fictional environmental offers to *same* existing authorized tick
  offers; do not make a second VolumeRound, Ledger or separate thermal
  call. It stores exact BoundBatch before process, never consumes
  budget before real confirmation. After success, while actual full
  ExcavationReport incl heat is still present (TickVolume otherwise
  drops heat), call finish_confirmed(role,epoch,volume,grid,&report,
  receipt.as_ref()) exactly once, then existing TickVolume assignment.
  On actual atomic process error call finish_rejected only if true
  world rollback/receipt unchanged and tick advanced; kernel validates
  actual unchanged local cover. Any stage/commit fault stops only source
  runtime, blocks source archive capture (cannot erase already spent
  budget or replay accepted host receipt), never repeats gameplay
  payment. Ordinary core world may continue independently, no duplicate
  source activation. Guest cannot append offers.
- Required actual proposed Cause::Natural(SourceId) **append-only**
  after all old Cause variants; central E101/VolumeReceipt, network,
  snapshots and analytics must validate explicit immutable source ID
  against same frozen source catalog. Use one canonical actual E101
  receipt and one world accounting; no arbitrary player income or
  bonus credited from natural event, no additional Ledger or payout.
  Exact team-wide/direct/completion monetary policy needs central
  E101/Save/Replica invariant check, not a second economy here.
  E128 geology premium excludes actual natural source (not assigned to
  player); stats analytics must not attribute it to arbitrary operator.
  No new real equipment or weapon behavior. Coordinate protocol version
  with root once a new actual wire key/Cause is emitted. Existing code
  deliberately refuses every old Cause as natural.
- capture(role,epoch,actual volume,grid) only on confirmed matching tick
  with no pending/fault. Persist ER02 in genuine per-planet CP02
  metadata under bounds (<=3MiB) with exact shared world budget, no
  silent omission of active state on failed save. restore validates
  actual generated geometry+matching exact RE01 cover/tick/receipt,
  lifetime and real approved art+distinct causes before host enable.
  Retain private original persisted bytes if missing approved asset
  or natural adapter temporarily prevents activation; do not replace
  with an empty state and silently lose finite budget. No actual
  current source save integration claimed.
- GuestReactionView::from_confirmed is read-only and requires authenticated
  host actual fully installed atomic snapshot/tick/receipt; validates
  immutable exact catalog and RE01 world cover. For same epoch and
  source revision, apply_confirmed reuses verified immutable layout
  instead of re-scanning frozen candidates, validates exact installed
  tick/receipt source rows before exposing. On new epoch discard/rebind,
  guest never generates/activates/updates queue. Share only immutable
  catalog and changed source absolute state on actual atomic confirmed
  revision; no full snapshot every idle tick (runtime.revision changes
  only actual source row/expiry, empty confirmed ticks update host tick
  but no transport revision). Snapshot/rejoin always send exact current
  source state alongside same real host tick. Central optional bounded
  network integration still owed, no transport edits here.

## Prepared targeted actual CPU tests (no Cargo/GPU in worker)

cargo test --locked --offline --bin eisplanet e202_ after root module
registration. Existing boundary/local receipt/finite snapshot tests
still real E97/E101 with explicitly marked old test-only Dev probe,
not runtime natural attribution.

New e202_real_new_source_catalog_reproduces_frozen_geology_and_no_runtime_impersonation:
actual generated R100 DEPOSITION seeds42/77/202, require representative
actual valid volcanic sources, deterministic repeated real metadata,
true biome/bed/cover, versioned bytes roundtrip, reject modified anchor/
different world/Guest creation. Actual default runtime remains inactive,
missing asset proof and legacy actor mapping rejected, actual dormant
new source data encoded/decoded against real guest world (no active
natural source claim); stale local epoch and damaged bytes refused.
New e202_actual_confirmed_exposure_source_lifetime_expiry_never_books_extra_work:
existing actual known boundary/confirmed activation fixture, one marked
test-only existing natural probe through real E97/E101, one confirmed
lifetime expiry preserves prior offered budget/actual wallet/receipt/
volume unchanged and no future offers, exact RE01 restore and invalid
lifetime rejection. True physical confirmed receipt tests, not actual
production Cause or art native acceptance.

Read-only real asset search/terrain inspection, rustfmt and git diff check
only in this worktree. No native or parallel cargo. Root integrates
module after central compilation; real source families authored by
asset owner + dedicated validated authority/CP02/replication actual
integration and native source reveal/save-mid-chain/guest proof remain
explicit C. No source artwork invented or borrowed, no active
geothermal/lava source claimed on current base.
