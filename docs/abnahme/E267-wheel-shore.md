# E267 - ground vehicle original tread shoreline support (source only)

Actual old movement tested only ground centre and forward/backward leading
centre. Turns tested only the paid/wood motion witness. A G-Class/Unimog side
wheel or rear axle can therefore be over the actual lake while those centres
remain dry, and the existing suspension `surface` returns its water level.
No supported wheeled water transport is intended by these two tiers.

Read-only actual GLB JSON headers for all three LODs, both original families,
all four wheels: G-Class original steer/front and rear wheel pivots X +/-0.93,
Z +/-1.42 m; Rubber transverse half-width .155 m. Unimog X +/-1.22,
Z +/-1.55 m; Rubber transverse half-width .190 m (actual original author
metres, nearest outward wheel-tread decimal, independent of heater/bumper).
The canonical unified ground-drive candidate now checks both original axles,
each wheel's centre and both lateral tread edges, aligned to the candidate
chassis heading (maximum 12 height-only queries, early reject). Turning and
forward/reverse translation use the same check before the existing paid/wood
collision owner. Existing centre/leading support, mechanical suspension pose,
energy/movement, accepted heat budget and geometry remain unchanged.

Actual terrain height-only query compares the existing frozen lake level;
within a conservative floating-point addition-rounding allowance it defers
to the existing complete `TerrainSample.water` classifier. Wetland remains
passable according to the pre-existing rules; no new slope/water classifier,
second support field, pseudo collider, or geometric search. Existing unified
host/non-HD and selected HD Solo mechanical paths share this correction;
non-unified historical demonstration and the Cessna, Hovercraft and UFO do not
perform these queries. This is a bounded sampled shoreline guard, not a claim
of continuous swept contact or a new suspension/steering-wheel solver.

Source-only regressions exercise original wheel-pivot versus outer-tread
lake edge, rear axle, reverse, heading-changing turn, 12-query upper bound,
invalid pose and the other three distinct vehicle roles. E250 real checks:
actual shoreline drive from both sides with both original classes, turn and
reverse, mixed wetland/dry terrain and dry path/service transitions, original
wheel pose and all Cessna/Hover/UFO landing/shore behaviours. No tests,
local build, game or GPU run. No balance or asset edits.
