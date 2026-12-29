# E256 - Native graphics profile status (source-only)

The existing native Fieldbook Settings page displays one read-only subtitle
under the selected Low/Balanced/High profile. It reports actual components of
the unique active original 3D camera: MSAA samples, TAA, HDR and Bloom. The
selected label remains the existing applied NativeVisualRig/water/profile read.
There is no new camera, preference, action, effect toggle, draw pass or default.
The isolated Studio fieldbook is unchanged.

SSAO distinguishes selection from real device/format/viewport eligibility using
the same `CozySsaoCandidate::for_device` and `viewport` checks as the existing
native owner. The cached result is tied to actual RenderDevice/RenderAdapter
change ticks and is not an empirical GPU/performance result. The water owner
keeps the existing exact `current_reflection_camera` check; its private device
state is not guessed or duplicated. Both startup opt-ins are requests only.
Settings masks the world, so optional requested effects ordinarily say
"check in game", never "supported/active" merely from High or a flag. A missing
optional camera component while the menu masks the scene is not evidence that
hardware is unsupported. Missing/mismatched camera/settings proof clears the
readback. Quality-off and not-requested are distinct. A current camera lease
is not equivalent to a rendered/passed visual effect.

The subtitle changes in place, does not drive book rebuild/focus, and preserves
actual notice/error precedence and existing subtitle error font size. Native
only: sampled when the Settings page is visible, cached device checks rather
than per-frame format probing, no world/object scan.

## Shared acceptance (not run here)

* On the pinned current release/candidate, open Settings and cycle all three
  profiles; confirm the selected owner, actual AA/HDR/Bloom read and clear
  optional labels. Validate DE/EN 16:9 and narrow fieldbook text plus keyboard,
  mouse and controller focus. Verify live notices are not replaced.
* With the explicit AO/reflection candidate on supported hardware, compare
  the menu's pending/check-in-game state to the actual in-world camera and
  E252/E254 visual proof; also check unrequested and unsupported/minimized cases.
* Existing E250 native, shader, performance and visual acceptance remains
  mandatory. No build, tests or GPU runs were started in this source-only lane.
