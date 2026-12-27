# E125 actual guest victory timelapse witness

Base 2949dc2, board ea12052. Reserved source: victory/timelapse.rs,
victory/guest_timelapse.rs, victory.rs and this proof. Existing E125 host
immutable exact field-history, CP02/HCP1/TL01 save, gameplay and payments
untouched. No local Cargo/GPU runs, no fabricated completed world.

## Authentic authority, bounded transfer

The previous Victory modal explicitly hid the replay from guests.
GuestHistoryPlugin now registers a transient typed key e125_guest_history
with the actual authenticated Replication transport. This is included in
atomic Host snapshots/deltas (including late join/rejoin), never in
Replication::encode_persistent or disk V4/CP02. Root has reserved Protocol7
for combined changes; since registry expects exact keys, do not release
this with peers still using old Protocol6 (bump once centrally for the
combined source).

Host-only publish runs once **after** real HistoryPlugin receive_history
and confirmed Victory in SimSet::AfterThaw, before SimSet::Output.
It requires Role::Host, real true Victory, actual IceWorld all_complete,
real installed Volume and current E125 archive/epoch. No one sets
Victory or payment from this presentation. An unfinished world, Solo or
missing archive sends empty status. On a loaded true victory before
history binds, wait rather than invent a story. Host runtime faults
are explicit unavailable status; a guest never writes wire data.
Caching publication by host local epoch and actual last receipt avoids
rebuilding/encoding history on each fixed tick. StateSender's existing
change-tick/byte dedup sends changed resource once, ordinary later
heartbeats have no history payload. Rejoin gets the already frozen
same witness through the existing full snapshot, not guest FX samples.

Guest preview is TL01 **exact** at all retained real frames, host
observed baseline and protected milestones. encode_guest_preview
uses the existing deterministic compaction on a private copy and
BoundedVec postcard writer limited to 2 MiB incl magic, at most
12 compaction passes; no huge temporary encoded archive just to reject.
If true protected baseline/milestones/tail still don't fit,
Unavailable/TooLarge with truthful visible caption, host full exact
archive remains on disk/runtime. No partial pretend historical map
or extrapolated first hole. The existing playback UI already labels
partial observed baseline and declared resolution; actual retained frames
and real fields preserved. No new external dependency or global state.

BoundedArchive is a custom serialize_bytes/deserialize_bytes visitor;
Postcard borrows the bounded message bytes, reject >2 MiB before creating
the owned copy. Envelope stamp version, exact actual profile/home/campaign
digest plus world seed/radius/field count, captured host tick and latest
confirmed accounting receipt. Integrity checksum uses existing format
checksum (not an independent cryptographic signature; trust is the
existing authenticated host link). The receiver validates identity against
the actual installed authoritative VolumeProfile+HomeBase and optional
actual frozen campaign (not local TOML). Tick must not exceed local latest
confirmed world tick, receipt equal. Decode normal TL01 and validate exact
world tail: *every observed field's real material denominator, cumulative
removed amounts and completion flags* equal the actual installed
authoritative volume; no merely matching field count/seed. Immutable
replay retains the host captured final tick even when a later empty
heartbeat advances actual simulation. No world/accounting/timer writes.
Do not compare host local SnapshotEpoch number to guest local number:
they have different lifetimes; cache is bound to the receiver's current
actual local epoch, revalidated after epoch/wire/receipt/profile changes,
cleared on disconnected/role exit/non-victory/incomplete/invalid world.
No every-frame archive clone/decode.

## Real UI / final size fallback

Existing native VictoryPanel now reads GuestHistoryView when Role::Guest,
else original HistoryRuntime unmodified. Result panel re-rendered once
when validated availability changes so a delayed authenticated end-state
payload can enable its existing native button. Existing immutable
PlaybackUi controls/scrubber/orbital two-sided accurate projection are
the only playback; no second UI/renderer. Waiting, unavailable and
over-budget (host keeps original) are explicit DE/EN messages.
Actual V/Back/Replay/local pause semantics remain. No automatic replay
opens from a newly received archive.

2 MiB cap is deliberately below current 8 MiB metadata and 256 MiB full
snapshot envelope. Those total constraints still apply to all other
game state; never claim added bytes guarantee a huge endgame snapshot
fits. If a pathological near-limit world cannot encode the full outgoing
snapshot, root may connect GuestHistoryWire::suppress_outgoing_share
to the existing HostDepth::start_snapshot final bounded encoder retry:
replace only the optional presentation StateBlob in outgoing typed list
with explicit TooLarge; keep key registered and all other state, original
archive and ledger unchanged. Do not ignore a genuine core snapshot
encoder error. The helper is deliberately separate; no net central edit
in this worker. Delta meta overflow already uses real full snapshot
fallback. No chunked 48MiB stream nor repeated huge archive frames.

## Actual data regression, not a played native victory

Run central cargo test --locked --offline --bin eisplanet e125_guest.
Tests prepared:
- real generated R100 Seed77, two actual E97/E101 receipt ticks,
  first opening and actual Host/Gast simultaneous fronts; real
  VolumeSave::from_excavation and detached exact stage install, actual
  typed Replication::encode_all/prepare_all/install_prepared, no persistent
  key. Replay authentic first/parallel fields and exact original end
  even after confirmed idle tick. Different actual HomeBase identity or
  further real paid receipt rejects stale archive. Original archive bytes,
  host tick, volume, ledger/accounting unchanged.
- actual archive too-small budget, damaged payload integrity, explicit
  outgoing optional fallback retaining key, serialization and deserialization
  cap negative case (>2MiB).
- actual generated **unfinished** Volume even with intentionally injected
  Victory flag and stale local archive cannot enable replay, cache cleared.
  This is a rejection test, not a genuine completed world.

The first two are genuine confirmed partial-field witnesses using the
same real production payload and detached archive verification, not
assertions of an already won native full sphere or actual network replay
UI. Existing E125 host actual history/persistence tests remain. No
cargo build/test or GPU run here; rustfmt/diff check only. Root runs
central suite, ensures Protocol7 and if desired optional snapshot
overflow adapter. Remaining actual fixture: real full world confirmed
win (not synthetic Victory flag), physical guest sees same first/parallel/
final maps with existing native playback controls after win/rejoin,
unchanged host archive and normal Save, total actual 256 MiB limit and
network bytes; compare deliberate shared TooLarge fallback if old
archive cannot fit. No final acceptance until actual proof.
