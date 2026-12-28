#!/usr/bin/env python3
"""Stage or verify ForestSurfaceV1 with the five E282–E285 vehicle families.

python tools/forest_fleet_assets.py --out E:/path/to/isolated/assets --rev HEAD
Append --verify-only to check the staged files without writing to them.
"""
import forest_preview_assets as base


FLEET_ROOT = "assets/models/waldflotte/"
FLEET_MODELS = {
    f"{FLEET_ROOT}{stem}_lod{level}.glb"
    for stem in (
        "front/gelaendewagen", "front/buschflugzeug", "front/unimog",
        "front/hovercraft", "ufo/ufo",
    )
    for level in range(3)
}
ENGINE_AUDIO = {
    f"assets/audio/engines/{engine}_{state}_outside.wav"
    for engine in (
        "road/g_klasse", "air/cessna", "road/unimog", "air/hovercraft",
    )
    for state in ("idle", "load")
}
ENGINE_AUDIO.update(f"assets/audio/waldflotte/ufo_{voice}.wav" for voice in ("hover","flight","beam"))
TOOL_AUDIO = {
    f"assets/audio/tools/{stem}.wav"
    for stem in (
        "bunsenbrenner", "grosser_flammenwerfer", "lava_gun", "ice_hiss",
    )
}
FONTS = {"assets/fonts/FiraSans-Bold.ttf", "assets/fonts/FiraSans-Regular.ttf"}


def main():
    # The base loader resolves external image and buffer URIs only inside a
    # declared root. Preserve the relative layout for shared fleet textures.
    base.ROOTS[FLEET_ROOT] = FLEET_ROOT.removeprefix("assets/")
    base.EXTRA_FILES |= FLEET_MODELS | ENGINE_AUDIO | TOOL_AUDIO | FONTS
    # The preview inventory already includes the tools and fonts directories.
    base.EXTRA_ROOTS += tuple(sorted(ENGINE_AUDIO))
    base.__doc__ = __doc__
    base.main()


if __name__ == "__main__":
    main()
