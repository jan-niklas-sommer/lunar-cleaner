# E126 – productive existing HomeBase daylight fixtures

Base 2949dc2, reserved board 569af0b. Scope only daylight pure helper and
station adapter (not original art, models, terrain, global light or gameplay).
A concrete implementation gap found in E238 audit: existing E126 station_factor
was computed from the actual HomeBase radial direction, but no production
consumer; palette::station_work_lamp_at_daylight constructs a PointLight and
wasn't used.

## Actual authored fixtures, no duplicates

In src/models/home_base.rs E81 geometry() calls lamps(g,base) and the existing
sync_station spawns exactly seven actual E81 SpotLights as direct children
of StationVisual. They are genuine physically installed fixtures, not
floating emitters:
- 2 flush roof rails at +/-0.35 half deck width, -0.36 half deck length,
  roof clearance y-0.075m; 250k authored lm each at default clearance,
  cones 0.82, only two existing shadow maps.
- 1 recessed lens over real workbench_center, 65k lm down, range shorter
  than deck underside.
- 2 under-lip inspection lights at +/-0.23 bench width around the existing
  metal cabinet, 5.5k lm each at nominal height and very short range.
- 2 front post uplights from the actual E80 post_centers, 110k lm each at
  nominal clearance, their cones stay entirely above horizontal.

These values are preexisting game art parameters; no new light geometry,
no new PointLights, no change to ranges, shadow atlas, cone, warm palette,
authored lens emission/material (not ours), or ambient/SunKey. Reuse
the existing one parent transform, physical deck, exact authenticated
source coordinates. The light pools now follow the existing E126 station
smoothstep (0.28 daylight to 1.0 midnight), multiplied against immutable
original intensity, never last frame's value. This retains the artist's
literal original intensity maximum and avoids exponential drift.

## Productive ownership and root integration hooks

The reservation excludes central home_base.rs; coordinator applies exactly:
1. Add pub(crate) mod daylight; alongside review/shutter/trim.
2. In the existing sync_station for lamp in lights tuple add
   daylight::StationLamp::new(lamp.intensity) (the same tuple as the
   actual existing SpotLight). Do not spawn another entity or tag an
   unrelated light by name.
3. In HomeBaseModelsPlugin::build add
   .add_plugins(daylight::StationDaylightPlugin)
   alongside the existing Startup and Update chain, keep all current
   models/review/shutter behavior. No plugin registration in main needed
   besides this existing HomeBaseModelsPlugin.

StationDaylightPlugin schedules apply_station_lighting after actual
sync_station and CampaignWeatherFeed (same E126/E127/E235 producer),
mutates only actual typed fixture intensity. Checks live Playing,
actual ordinary Normal/Sandbox context (not opt-in art-review or Demo),
real FrozenCampaignProfile, role and actual current IceWorld Volume,
initialized enabled HomeBase with matching frozen grid/radius/real
Volume.relief.start_direction. Each typed fixture must still be a direct
child of the actual StationVisual matching HomeBase specification and
absolute origin; hidden/stale station resets to authored value. Ordinary
static/legacy/menu/missing campaign resources restore authored value.
Original scene root owns all transform/recenter and cleanup, no duplicated
child transform/world-origin controller. Query 7 bounded actual model
spots, no new shadow maps or per-frame asset mutations; unchanged f32
intensity does not change-tick the SpotLight.

station_factor_at_tick compares a published CampaignDaylight instant
and factor against canonical DaylightCycle::from_settings(actual frozen
profile,home.anchor).instant(actual VolumeRound.simulation_tick).
During camera replacement, no published observer, stale rejoin sample
or invalid old factor, it uses the exact same pure E126 function for
that actual current tick and station direction. No separate timer, state,
simulation, weather clock or camera-derived factor. On an identical
paused simulation tick or host/guest actual tick/profile, exactly the
same result. This camera-independent stationary adapter deliberately
does not instantiate palette::station_work_lamp_at_daylight's PointLight:
that helper's scalar is the same CampaignDaylight factor, but its source
constructor doesn't match the authored E81 SpotLight geometry.

## Tests prepared; coordinator executes centrally

cargo test --locked --offline --bin eisplanet e126_station_light
with central integration hooks in place. Two new actual tests invoke the
production sync_station and this StationDaylightPlugin schedule. Actual
Seed42 grid, VolumeRound/root, explicit valid 120s equinoctial frozen
campaign profile; genuine production geometry and all seven spots
created, only StandardMaterial handles stubbed (no RenderApp needed).
- Actual host midnight→day, exact real source position, parent,
  orientation, range/cones/radius/shadow/warm color unchanged; compare
  original and factor, same entity IDs, unrelated spot unchanged. Trigger
  actual WorldOriginPlugin with local main camera displacement >1000m;
  all seven absolute locations remain matched; profile loss and actual
  menu-state restore authored intensity.
- Actual generated host/guest ECS fixtures at same confirmed twilight
  tick: same factor despite different observer and guest stale published
  sample after snapshot epoch change; remove observer sample, hold
  same simulation tick, repeated update equal intensity/IDs. CPU test of
  real model & simulation datasource, not claimed second PC or live
  network.
- Existing E126 full cycle smoothness, E235 static/mode/sky tests and E81
  geometry/foot/rim tests remain unchanged.

This worker only ran rustfmt and git diff check. No local parallel
Cargo/GPU/native or hearing claim. Coordinator must compile root hooks,
run actual tests, and then one targeted ordinary marked Sandbox
campaign station dusk→night (same camera, local warm work surface/
hangar pools visually readable, no extra emitters, no light through
deck, old daytime static/menu reference untouched). Verify actual typed
StationLamp original/SpotLight readback and native picture; at polar and
equatorial viewpoints, full E126 rejoin/visibility remains separate
shared acceptance. No claim that all rendering/night exposure is accepted
from source or CPU. Existing stationary light design may require later
art-only tuning based on these actual captures; E126 remains open until
required native evidence exists.
