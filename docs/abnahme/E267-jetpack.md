# E267 original Jetpack on ForestSurfaceV1 - physical core source

The existing original `assets/balancing.toml [jetpack]` is the only selected
terms source: price, reserve seconds, regeneration, ignition delay, fictional
vertical boost, maximum climb, air speed and air acceleration. The existing
legacy pack had a team purchase, separate per-actor reserve, dry-ground
regeneration, accepted held airborne ignition, and bounded thrust. No new
balance values, second vehicle or old Voxel locomotion are introduced here.

`global_movement::jetpack::FrozenJetpackProfile::load(actual_asset_root,
movement_settings)` reads all eight original terms, checks finite positive
values, actual jump/ignition relation and existing movement geometry. To
reuse the existing true HD capsule sweep, `|net radial acceleration| <= g`
is required; the actual current original terms satisfy this. A future custom
profile outside that proved movement envelope must update the collision
contract instead of silently enabling stronger motion. `frozen_bytes()`
provides exact immutable term bits and a version label for the later explicit
profile/ledger/checkpoint contract, never a caller-guessed fingerprint.

The `ConfirmedJetpackReserve` has no free/default ownership. Its checked record
contains only actual reserve bits and monotonic ignition ID, with non-persisted
hold/thrust/air-speed transients explicitly reset on restore. The future typed
owner MUST check real team purchase and actual actor entitlement before
constructing it or `JetpackStep::from_confirmed_owner`; there is currently NO
native purchase/activation or save path. A separate exact role/profile ledger
must persist the actual per-actor reserve, not refill it on reconnect. Original
price and full initial reserve are merely terms, not an installed purchase.

The existing `GlobalMovement::step_with_sweep_jetpack` accepts an optional
short-lived actual owner pack; all old callers go through the exact None path.
It uses the same radial, heading, terrain/support, native true swept capsule
and maximum-substep/distance bounds. The actual pack speed/climb are included
in those existing bounds. Grounded dry accepted support regenerates reserve;
new jump still comes from normal jump action. Held input in air consumes the
existing ignition delay and finite reserve, capped vertical boost and original
monotonic ignition start. The actual existing Forest controller has scalar
speed rather than the old separate inertial velocity; while boosting, its
speed approaches original air speed using original air acceleration, then the
same normalized radial movement/sweep consumes that scalar. No second mover.
Crouched, submerged/swimming and missing scene/support stop pack thrust; the
actual post-horizontal water check prevents stale underwater boost. Ceiling,
obstruction and landing retain the real original sweep, floor and grounded
rules; no teleport or direct mutation of a claimed network position. Motion
without actual positive boost preserves the exact original gravity arithmetic.
Pauses, landing/water and owner readiness loss reset only transient hold/FX,
not grant free reserve. No thaw/area/wallet/payout operation at all.

## Remaining actual owner and native gates

Bind a distinct explicit typed Extended immutable profile with actual paid
purchase (original predecessor condition), actor records/reserve/checkpoint and
join/hold command validation. Attach to actual one runtime tick with accepted
local/Host-owned input lease, no seat, pause, swim or scene bypass. Existing
original jetpack.glb mounted on actual already installed avatar and original
ignition/thrust/cool PCM require real current pose/actual thrust/ignition
read. Native shop/HUD reserve and actual controller hold, no guessed spend or
client position. Host/Gast actual shared ownership, separate reserves and
rejoin are mandatory; current source does not claim them. Preserve old mode
and typed storage bytes unless explicit new capability. No new assets.

Grouped E250 colleague checks: exact old None movement behavior; actual
original selected config; paid profile/ledger and per-actor reserve; delay,
partial final reserve, bounded ascent/air acceleration, dry support regen,
water/blocked ceiling/solid and HD tree sweep, focus/menu/seat loss, repeated
hold/release, save/load no refill/duplicate sound or purchase, actual native
first/third person original pack and Solo/Duo transport. No local build/CPU,
GPU, network, audio or game run. E267 remains open until actual ownership,
visibility, controls, persistence and grouped real acceptance.

Source-only regression added using the actual selected original TOML, existing
flat Forest fixture and real optional movement sweep (ordinary jump/ignition
delay, positive reserve-backed movement, existing sweep calls, pause without
refill, actual dry recharge and cold reset of transient plume). Not executed.
