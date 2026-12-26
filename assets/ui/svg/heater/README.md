# Glutchen – Heizroboter (E149)

Original Eisplanet artwork; no stock graphics or copied third-party character design. E145 design family, own large-form interpretation of its small kiln-bot glyph. Cool enamel housing, brass carry handle, dark LED visor, warm protected heating grille, rubber feet and articulated insulated mittens. All editable SVG groups and a deterministic authoring-time renderer in tools/heater_export.py. Individual groups: eyes, eyelids, mouth, core_light, heat_halo, arm_left, arm_right, and contextual particles. The 5 emotion masters have 16/24/48/96 px raster siblings compatible with E145. The game uses one padded RGBA atlas, not per-frame independent textures; 80 frames, 16 per emotion, 12fps, 192px each. Runtime decoded pixel payload 12,015,600 bytes; compressed PNG dimensions 1550×1938. No runtime SVG dependency.

Regeneration (tooling only):
python tools/heater_export.py --proof
python tools/heater_export.py --proof --check
python tools/svg_export.py --family heater --check --expect frieren erklaeren jubeln erschrecken schlafen

The menu header uses a real Lunex-shell row, not a clickable overlay. Existing actions remain native keyboard/mouse targets. A small noninteractive avatar activates alongside actual existing opening hints in the upper-right empty HUD corner, without resizing their text panel. Completion and future event reactions take the same reserved position. Pause sleeps only in actual pause panel. No replay on restored game or network snapshot. "Heizroboter Glutchen" in local Accessibility settings independently disables the companion; "Reduzierte Bewegung" selects the static first frame instead of animated atlas playback. Future mini-sun code should emit HeaterCue::MiniSunIgnited only following confirmed ignition, not on preview/selection. No E141 logic implemented here.

Authoring renderer resvg-py==0.6.0 (MIT/Apache-2.0) and Pillow (HPND); developer-only. E145 credits and sources apply to common palette, not external sprite artwork. Bevy/Lunex use existing project dependencies. No other artwork licence obligations.
