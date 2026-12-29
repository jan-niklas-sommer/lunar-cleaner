# E268 - real robot brush remainder at a dry ground centre (source only)

Actual issue: both the native original `RobotScene::contact` and canonical
`GlobalAutomation::advance_with_contact` rejected every ground contact with
`frost_at(centre)==0`, though the actual finite heat brush can still cover
assigned frozen cells. A repeatedly traversed job can clear its centre strip
and never request work for remaining adjacent assignment cells. The existing
canonical cap implementation already supports surrounding partial frost.

The native current original Effect-anchor/first-ground-contact/solid
occlusion, actual reached position and single permitted robot frame stay
exactly as before. No hit still emits no intent. A verified actual dry-centre
ground contact can now reach the job-side predicate. Positive centre remains
the old fast path. For a dry centre the existing bounded remaining assignment
queue is checked (native at most 100 waypoints, canonical max 2048), early
exit, no full surface/tile scan: an actual assigned cell centre must lie
inside the same spherical chord of the original radius half-width, and that
cell must have a current nonzero frost scalar. Unknown/cleared/far or no
assigned remaining cells do not admit a dry-centre stroke. No fake contact,
retarget, extra time, changed brush radius, or extra work area. No distance or
route-speed changes and no additional allocation of resources.

The same bounded work budget `traveled * width`, same noncopyable intent,
real authority frame and single canonical Frost/BeforeTiles/Economy/Story
receipt still decide the actual area. Partial coverage/quantization or another
accepted receipt can make the actual result zero; zero never pays and is not
reported as active working. Historical default/headless contact remains
centre-positive exactly as before. The correction does not invent a robot
kWh/litre consumption term (the original frozen robot profiles specify only
price, width and speed); real work clearance, existing supply and local-only
scene/owner gates are unchanged.

Unexecuted source regression: exact fine FrostSurface, cleared centre strip,
actual remaining positive cell inside 0.5m brush and another outside; only the
actual in-brush cell admits the stroke, real canonical receipt clears it,
then even a stale queued row cannot admit another dry-centre stroke. Existing
historical contact unchanged. E250 real grouped tests: first small and later
large robot, overlapping partial work, several distinct orders, Stop/Resume,
remaining completion and fresh/cold replay without a second payout. No local
build/tests/GPU/game run; actual co-op work/energy proof remains separate.
