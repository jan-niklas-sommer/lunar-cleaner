# E249 - Selected HD Guest reconnect remains a read-only bootstrap

The selected HD bridge releases its physical admission only from the actual
current native scene witness. Disconnect, received binding loss and canonical
recovery expire that lifetime. Previously `reconnect_guest` also rejected every
quarantined bridge, making the same Guest instance impossible to reconnect after
its own genuine disconnect.

The narrow bridge correction allows a selected quarantined Guest reconnect only
with an existing valid HD lifetime, no authority fault, no lower actual bound
session and no in-flight canonical recovery. The lower `GlobalCoopGuest::session`
read is used, not a possibly masked bridge render read; lower transport commits
its binding only after accepted Welcome and validated replica and disconnects on
foreign replica evidence. Existing exact world epoch/profile and private scope
checks remain in the lower actual `reconnect`. Failed tickets do not grant any
new bridge admission. A successful reconnect resets the existing authenticated
read frontier and creates a fresh HD lifetime which is STILL quarantined. No
input/heat/shop/physics, fabricated spawn, save migration or second owner is
introduced; the existing controls reset and actual native release remain
mandatory. Historical unselected profiles keep their original reconnect path.

Deferred shared regression: selected HD Host/Guest two-PC with real native
scene, disconnect/reconnect same actual Guest and exact ticket (including socket
loss), observe no input before freshly confirmed pose/snow/objects/time/physical
proof; reject stale/foreign ticket, live still-bound pending Guest and active
resync. Recover/rejoin must never credit heat twice or show old camera. No local
builds, tests, network or GPU execution in this source-only lane.
