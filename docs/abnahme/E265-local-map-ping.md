# E265 - local map ping (source candidate)

One read-only local annotation on the real confirmed Waldplanet globe map.
No new VillageId, story milestone, heat/contact, economy event, network
command or save row. This is not a shared multiplayer ping.

The map raster retains a private exact world/source/player-pose projection.
set_local_ping_from_raster accepts normalized actual image UV only while
the displayed map layout, confirmed source and checked body heading still
match. NaN, outside rectangle, paper and inter-disc gutter are rejected.
Both orthographic hemisphere inverses are analytic; only a valid body-space
unit direction can become the one local marker. The marker is reprojected
on the existing bounded map redraw, not tied to screen or render origin.
A small outlined gold/ink diamond is distinct from village circles and
Homebase squares, clipped to the hemisphere. No marker list growth or extra
texture; closes/reopen and foreign world clear it. Existing keyboard/guest
stale-map closure remains owned by native interface.

Native pointer integration remains separate: use map_image_entity's actual
computed image transform and current logical viewport, an accepted fresh map
frame, and existing focus/modal/input ownership; never raw camera direction
or guessed panel cursor. Right-click/clear and controller policy require that
native hookup. Do not mark E265 fully implemented/accepted from this alone.

Source-only regressions cover real raster/frame identity, stale source/pose,
roundtrip front/back/near horizon, gutter/NaN/outside, and marker pixels without
changing village identities/progress/statistics. No builds or tests executed.
