# E268 mobile storage energy on the selected original HD station route

## Concrete missing connection

The existing native Industry scene called `Fleet::prepare_storage_power`,
which always offers `FleetWoodMode::Legacy`. An actually selected original
HD Fleet binds its real world in `resolve_wood_binding`; Legacy is then
Unavailable, so a valid parked vehicle could never request source-backed kWh
in the combined Station+Industry profile. The fail-closed core behavior is
correct; the actual native call was missing the current verified read.

## Source correction

* `forest_session_fleet.rs::prepare_industry_storage_demand` reads the existing
  actual scoped-out Fleet, same confirmed owner/world/frame and current scene,
  not a fake World Resource or a second hull. On selected HD it consumes the
  existing `hd_read` with exact original tree/fleet banks, current Pilot/frame,
  stream/decor coverage and object presentation stamp, current actual base
  plan plus exact paid station wing support prefix, same current robot and
  industry physical obstacle reads. The existing actual `prepare_storage_power_with_wood`
  verifies stationary dry grounded owned chassis, full current original
  swept hull and paid supports, exact battery/capacity, vehicle charging rate,
  and produces its one opaque `FleetStorageDemand`. Unknown or invalid HD
  read returns no demand; never fall back to Legacy. The historical unbound
  native route still uses its original method.
* `forest_session_industry_scene.rs` receives the actual borrowed play/owner
  alongside the exactly same one mutable Fleet; passes the real confirmed
  frame into that source. The existing `StoragePowerSink` is unchanged:
  the request is a real kWh need, `GlobalSupply` enforces physical range,
  current stored power and shared source rate, the typed consumed service
  grant installs the actual matching battery increment once and is observed
  by the same typed energy ledger. No wallet debit, free kWh or second clock.
* `forest_session_industry_runtime.rs`: when a new paid native object may
  still be pending in the same frame, selected HD storage demand waits just
  like robot movement; actual supply/solar/storage still tick and previously
  bound Legacy behavior is unchanged. Paid wing readiness is checked against
  the actual owner ledger, not the previously visible stage.

## Deferred actual proof (grouped E250/E268 on colleague machine)

No local tests, build, game or GPU run. Prove a true combined HD+station+industry
session: parked selected vehicle with empty/partly filled battery, available
source-backed mobile storage kWh within real range, measured actual matching
battery/stored energy change once, no extra paid draw/charge or area. Confirm
outside source range, moving/seated/flying, snow/blocked hull, stale decor/base,
new paid wing/industry publication and missing original asset all decline the
request without pausing independent solar/storage generation. Cold save/load
and continue with the actual same shared ledger, no duplicated kWh/paid area.
Old Legacy storage route remains a separate baseline. Native source only;
no actual acceptance or result claimed here.
