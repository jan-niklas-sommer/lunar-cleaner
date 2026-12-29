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


## Separate selected HD network profile / Host envelope (source)

Both roles must independently verify the exact real NormalHomebasePlan,
asset-root-bound VerifiedOwnerTreeBank, nonzero bank tag and both original
source commits. The selected frozen bytes are salted only after the actual
compact Extended network identity. The exact plan bytes and bank tag remain
readable from that installed token. This new HD scene profile designation V16
does **not** introduce a new packet protocol: existing canonical V12 compact
Frost transport is retained. The selected first on-foot capability is timed,
configured all14 tools, research and stats; no Fleet, industry/V15, Station,
storage, Jetpack, Sandbox, ordinary NormalSolo or legacy format fallback.

- New independent Host envelope magic FRGLBCHD, private extension
  .forest-globe-compact-extended-host-hd-v16-checkpoint. The inner typed Host
  core, ledger, story, time and compensated paid area still belong to the
  actual single canonical world. No migration/import/conversion of older
  slots. A future exact same-profile resume can read only this envelope and
  the independently reverified selected immutable terms, with role/source
  checks; other selected Host/Solo formats remain unchanged.
- fresh_compact_hd_network_host_scoped and
  resume_selected_compact_hd_network_host_scoped return actual selected
  prepared owners. finish_hd_network_quarantined is distinct from the old
  finish and allows only an actual dormant original HD Host pair.
- join_compact_hd_network_guest derives the exact same independent identity
  before ticket/profile validation, then returns only read-only quarantined
  bridge. No Guest wallet, ledger or second simulation.
- hd_network_scene_selection reads back actual world + frozen plan + bank
  tag; hd_network_quarantined remains true. No arbitrary release method.
  Join ticket publication, normal gameplay tick, capture/external debit,
  guest movement/retry/reconnect and story/time/pose publication fail closed
  until later genuine native integration. No central selector is changed.

Source regression checks distinct Solo/Host/V15/HD magic/extension and
role restrictions. Tests and two-PC native execution are deferred. The real
spawn/streaming/context, per-actor support/heat, current physical bank roots,
and separate authenticated admission/release remain required. This is not a
claim that HD Host/Gast gameplay is already runnable.


## Native selected original scene staging and stationary witness (source)

The separately selected HD Host/Guest role can stage the actual same
original NormalHomebase using its independently verified bridge plan/tag,
asset root and actual original source/mesh inventory. Host must own the real
matching ExtendedSessionOwner (no Fleet, paid industry, Station); Guest
must have no owner/economy at all. The original Homebase visible source and
one actual WorldSupport publication are reused, not duplicated. Dynamic
doors remain disabled/neutral in this first network scope. Existing Solo,
Sandbox and Station bindings and readiness are not reinterpreted.

A new isolated native helper forest_session_hd_network_activation provides
prepare_homebase and bind_prepared_scene after the real bridge/role
resources are installed. The same NativeOwnerTreeCollision origin-bank
prefix is prepared for the selected explicit Host/Guest local scene; the
historical Solo path stays unchanged. NativeHdNetworkActivationRead is
private-field, only from current propagated physical source, same current
stream/decor/terrain/support/snow/object mark frontier and actual local
body. Host body is the actual runtime; Guest body is ONLY the current
authenticated Host-confirmed pose/pose-sequence and camera frame. Body
capsule must positively Clear against the actual HD tree rows and authored
support, first activation must be genuinely grounded/dry. Unknown or
missing roots/coverage/source is never ready. The Host witness additionally
carries a deterministic, distinct 2--4m near-peer spawn selected by the
actual GlobalMovement constructor, real support, the same native tree
capsule query and exact grounded tolerance, not a claimed flat position.

This isolated helper is not yet registered by the native central example.
There is no release setter/authority mutation and no network activation in
this patch. Guest still requires the later canonical read-only
bootstrap/object/pose poll before its witness can exist. The later exclusive
native release must recheck the current witness and bind the actual Host
spawn before first poll/ticket; near-peer movement/heat must use the exact
same real near scene with strict coverage and <=10m guard, not far support
or fake contact. No old-save migration or new default. No tests/builds.


## Selected bridge/controls read bootstrap and typed native release (source)

The selected immutable HD profile is now separate from mutable pending
physical admission. Its actual bridge lifetime owns a private Arc frontier
with canonical world, source, role, time, object presentation stamp, exact
frozen plan/bank tag, actual Host-owned body or authenticated Guest binding
and actual confirmed pose sequence. The shared path-imported bridge knows
only the typed witness interface, not a native example-only module. Its only
concrete native implementation is the private-field current original scene
read described above. No raw ready boolean, public/wire proof constructor,
or historical role may activate this route.

The actual native release re-reads the world immediately in one exclusive
call and compares the genuine source witness and bridge frontier. Host
additionally rechecks the same real ExtendedSessionOwner before the same
GlobalSessionControls installs the exact independently validated separate
guest spawn (real canonical support, current HD near triangles, 2--4m).
No Host tick/accepted input or invitation publication before release. The
ordinary initial spawn setter refuses this selected profile. Guest release
is only for its actual authenticated current confirmed body, no Guest
owner. Shop/checkpoint HUD permissions are false during quarantine, while
the real confirmed body remains readable for scene preparation.

Guest pending controls use the one existing authenticated Guest poll and
canonical object/replica processing as a separate pure read bootstrap.
Actual received pose, equipment catalogue read and replicated Frost/time
can populate the existing presenters; no prediction/physics, canonical
time tick, movement (even neutral), heat, shop action or new debit. An old
pending equipment order suppresses the snapshot helper during bootstrap
because that helper would otherwise retry a paid order. Bootstrap frames
have no receipts and no input or movement; only actual confirmed HUD pose
may position/show the native camera. The legacy required camera field is
not presentation evidence. The existing lower actual in-progress canonical resync flag is read through
getter-only adapters, so recovery/binding expiry re-quarantines before
post-poll gameplay and invalidates the lifetime (even before Recovered);
retained old selected-HD Frost/pose/object/time/source are not current reads; a new real current
physical proof is needed. Old roles use the same extracted canonical poll
with their historical behavior.

Central explicit native profile selection, no dormant Fleet for on-foot
HD, independent one actual Host timed-owner finalizer and current near
local/peer sweep wiring are still separate. This does not certify far
actors, network door changes, or an end-to-end runnable build. Initial
Guest proof must actually ground; no guessed recovery pose or cross-profile
save migration. No local builds/tests executed.


## Explicit native Fieldbook HD V16 network candidate (source)

Only FOREST_FIELDBOOK_HD_NETWORK_V16=1 selects this new route. It also
requires explicit Fieldbook, NORMAL_WORLD=1, actual verified independently
selected original OWNER_TREE_BANK, EXTENDED=1,
COMPACT_EXTENDED_NETWORK=1, CONFIGURED_HEAT=1, and actual configured Guest
V10 selection. No Solo, no old V9/V8 fallback, Fleet, industry/V15, storage,
station, Jetpack, Sandbox, Complete or old save migration. Optional V11/V13
observation remains independently matching-build. Sole private Host slot
FOREST_BOOK_COMPACT_HD_V16_HOST_SLOT has exact extension
.forest-globe-compact-extended-host-hd-v16-checkpoint. Other slots and an
invitation path masquerading as a checkpoint are refused. Fresh uses an
absent new slot; future Continue only the same actual typed HD envelope.
Guest has no wallet or local checkpoint. Old native constructors unchanged.

The actual selected factory is NativeSessionPlay::open_hd_network, using
the already existing selected compact owner/Guest bridge. No dormant Fleet
resource or industry runtime is installed; the one existing timed Host
finalizer is explicitly registered after native_session_dispatch even
without those domains. Fieldbook holds the private slot/invitation in a
pending transaction until the actual original Homebase, same-bank tree
geometry, current snow/object marks and exact role body read are ready.
Host resident Frost is prepared without an owner tick; Guest reads only the
actual authenticated bootstrap and configured catalogue. The actual Host
release first binds the same real original-plan GlobalPeerSupport union to
the existing peer movement owner using the verified current plan while its
Pilot/scene resources remain in World. No Host invitation is written until
the full real activation consumes that proof. Guest enters only after its
actual read plus release, not after a Welcome or pose alone. While pending,
the menu camera remains available but its world render layers are hidden;
Escape/timeout/failure clear the incomplete session without saving.
Same-binding resync re-enters the read-only Guest wait, not old visibility.

The selected Host dispatch explicitly uses the actual verified peer-support
route, same local original publication and real per-actor swept HD tree
capsule. Authenticated peer spawn and established movement have distinct
checked callbacks; possible unknown geometry cannot become a clear read.
Both from/to peer feet stay in the actual <=10m near source, and the Host
local candidate is constrained by the actual post-peer-step confirmed body
in the verified controls route, or actual verified initial guest spawn while waiting. The existing >10m guard remains.
Missing current Host scene/plan freezes its actual tick before polling;
no far heat/source substitution or old tree circles. Guest presentation
gets its stationary body stamp only from the actual Host-confirmed body
and camera frame. Dynamic network doors remain disabled, old Solo doors
unchanged. This is intentionally a bounded first near-only network
candidate, not whole-world remote streaming/optical proof or a default.

No native builds, CPU/GPU tests, two-PC sessions or performance measurements
were run here. Actual final source/geometry/near-join/save/recovery and
full integrated E250 acceptance remain necessary.


## Independent authenticated remote movement seam (Phase D core, source)

The old near-only route remains exactly selectable. A distinct optional
core route tick_scene_with_verified_remote_peer_support can move an already
established real Host-owned peer using the **independent actual canonical
GlobalPeerSupport village/normal-base union** and a separately verified
bounded original tree source. It accepts a prior opaque
HdRemoteMotionFrontier read only from the actual current selected controls
owner (complete PeerPoseSnapshot, authenticated binding, accepted/simulated
frontier, exact Frost source). NativeOwnerTreeCollision preparation reads
this actual same frontier and retains its real canonical terrain/layout/
original source patch, reused within its bounded recenter radius; no client
observation, arbitrary point, scene duplication or prior-binding fallback.
Independent original source/triangle query is not an optical witness.

Missing/stale current remote frontier neutralizes and holds ONLY the peer
at dt=0 in the verified structure owner; the actual Host local step and
canonical owner clock can continue. Exact native remote candidate callback
must deny unknown original tree overlap/coverage, never substitute local
old-radius circles or bare earth. Near-only default movement and its
post-peer Host cap are untouched. First/new/rejoin binding still requires
actual published LOCAL near spawn proof at both pre/post Host positions,
real ground and matching canonical support; a new binding has no prior
authenticated remote body. Far rejoin admission is not claimed.

The actual Guest remote optical/action path stays separate. It requires the
real post-peer simulated body still within 10m of the current original local
scene, exact local/canonical support radius and body-blocker parity,
independent positive local near optical coverage for actual selected reach
and real near swept stance read. Missing/unknown/far gives no
RoutedGuestView, not a purported zero target. The existing actual
HostConfiguredEffects synchronization cancels absent Guest accepted due
effects before completion, and the same route is needed for V10 paid order
commit. The bridge independently refilters the selected HD Guest against
the actual **post-local-movement** Host direction for both direct/configured
heat and frame-tail equipment commit, never the older camera. Guest own
pre/post-poll actual authenticated local and remote foot bodies must be
near to send heat/shop (movement stays allowed); stale far pending paid or
heat retries are not resent by the honest client. All old profile behavior
remains unchanged. Source-only strict spherical arc regression checks both
sides of 10m and invalid input.

### Native explicit remote movement selection

The actual existing HD V16 network Fieldbook additionally accepts
FOREST_FIELDBOOK_HD_REMOTE_MOVEMENT=1 (strict 0/1, default off). It requires
the already selected original verified HD V16 network candidate; no Solo,
alternate profile, new default, replacement scene or save migration. The
same explicit private HD V16 Host slot and immutable source terms are
retained: this opt-in changes availability of the authoritative movement
query, not saved data, the network wire or paid world identity. Select
on the Host; matching explicit clients display the current authenticated
near-action restriction. Near-only default V16 remains unchanged.

After native object and original local tree publication and the actual
book visibility read, the existing owner prepares exactly the current
authenticated Host peer bounded original source. No second stream,
renderer, camera or simulation. Next native dispatch pairs the exact
current core-owned source/body frontier with the existing original remote
tree read before resource scopes. Its sole peer movement call consumes
the real canonical structure union and actual swept original-tree
callback; unknown or over-budget candidate coverage blocks, never Clear.
Missing/stale whole read holds only that peer, while the actual local
Host can continue its ready canonical frame. The old global >10m pause
is bypassed only in this explicit route. Initial/rejoin admission still
requires the actual near local spawn witness; a Host that walked away
can walk back, not guess a distant spawn.

Separate remote optics use actual current post-peer body, true selected
reach plus the same 16m source margin, exact same local decor view and
published native stream tick/frame/visible earth. The actual existing
near swept stance and support parity gates and the post-Host-motion 10m
filter remain. Unknown remote selected terms or pending extra remote
optical coverage do not pause the genuine Host local scene in this
option, but cannot confer any optical route.
Authentic current Guest HUD poses provide the distance notice; near
alone is not evidence that melting or purchases succeeded.

Still required: native two-PC tests of separate observers walking past
10m in both directions, tree/family source waits, genuine structure
collision, unchanged Host movement/own heat, blocked remote heat/shop
outside optical proof, correct returning near action, disconnect/rejoin
near admission, and all old near-only behavior. No far heat or far
spawn/rejoin is claimed. No local builds/tests executed.
