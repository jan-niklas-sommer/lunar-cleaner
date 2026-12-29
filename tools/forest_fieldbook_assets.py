"""Exact approved Lunex menu closure; does not copy files or run proofs."""
FIELDBOOK_ROOT = "assets/studio/cozy/menus/"
FIELDBOOK_PROFILE = "forest-fieldbook-v1"
FIELDBOOK_MARKER = FIELDBOOK_ROOT + "fieldbook-profile.txt"
FIELDBOOK_MARKER_BYTES = b"forest-fieldbook-v1\n"
FIELDBOOK_MENU_AUDIO = frozenset(
    "assets/audio/menu/" + name + ".wav"
    for name in ("focus","activate","back","reject","purchase","connection_error")
)
# Actual original configured late-tool and contact cues. Explicit fieldbook
# closure only: do not rewrite the legacy preview inventory.
FIELDBOOK_CONFIGURED_AUDIO = frozenset(
    "assets/audio/tools/" + name + ".wav"
    for name in ("lavawerfer", "plasmagewehr", "plasmapistole", "plasmawerfer",
                 "impact_lava", "impact_plasma", "impact_plasmaball")
)
# Original stored/solar/revealed gas models and exact external image URIs
# from their actual GLB headers. No review PNGs or unrelated model families.
FIELDBOOK_INDUSTRY_MODELS = frozenset(
    "assets/models/supply/" + name + ".glb" for name in ("speicher", "solarzelle", "gasfeld", "gasanschluss", "pipeline", "pipe", "coupling", "pipe_support")
) | frozenset(
    "assets/models/bots/" + name + ".glb" for name in ("kleiner_roboter", "grosser_roboter")
)
FIELDBOOK_INDUSTRY_TEXTURES = frozenset(
    "assets/materials/trims/" + family + "/" + name + ".png"
    for family in ("common", "tech") for name in ("base_color", "orm", "normal")
) | {"assets/materials/trims/tech/emissive.png"}
FIELDBOOK_INDUSTRY_AUDIO = frozenset({"assets/audio/world/robot_small.wav", "assets/audio/world/robot_large.wav"})
FIELDBOOK_INDUSTRY_ASSETS = FIELDBOOK_INDUSTRY_MODELS | FIELDBOOK_INDUSTRY_TEXTURES | FIELDBOOK_INDUSTRY_AUDIO
# The approved Cozy pack LODs are already ordinary original Claude payloads;
# require those exact three in Fieldbook without making them exclusive to it or
# copying the older decorative E84 GLB as a runtime fallback. The original
# E84 catalog render/PCM assets are genuinely optional outside Fieldbook.
FIELDBOOK_JETPACK_MODELS = frozenset(
    f"art/claude-cozy/infrastructure/equipment/jetpack_lod{lod}.glb" for lod in range(3)
)
FIELDBOOK_JETPACK_CATALOG = frozenset({"assets/ui/catalog/jetpack.png"})
FIELDBOOK_JETPACK_AUDIO = frozenset(
    f"assets/audio/world/jetpack_{cue}.wav" for cue in ("ignite", "thrust", "cool")
)
FIELDBOOK_JETPACK_ASSETS = FIELDBOOK_JETPACK_CATALOG | FIELDBOOK_JETPACK_AUDIO
FIELDBOOK_ASSETS = frozenset(
    FIELDBOOK_ROOT + name + ".png"
    for name in (
        "fieldbook", "button-primary", "button-rest", "button-hot", "button-down",
        "button-disabled", "focus-ring", "error-ring", "icon-solo", "icon-duo",
        "icon-settings", "icon-back", "glutchen-sticker", "postcard-radio",
        "postcard-camp", "postcard-thaw", "postcard-field",
    )
) | {FIELDBOOK_MARKER} | FIELDBOOK_MENU_AUDIO | FIELDBOOK_CONFIGURED_AUDIO | FIELDBOOK_INDUSTRY_ASSETS | FIELDBOOK_JETPACK_ASSETS

def check_fieldbook_manifest(manifest, enabled):
    files = manifest.get("files", {})
    if not isinstance(files, dict):
        raise ValueError("Invalid asset manifest files")
    found = {name for name in files if name.casefold().startswith(FIELDBOOK_ROOT)}
    found.update(FIELDBOOK_MENU_AUDIO.intersection(files))
    found.update(FIELDBOOK_CONFIGURED_AUDIO.intersection(files))
    found.update(FIELDBOOK_INDUSTRY_MODELS.intersection(files))
    found.update(FIELDBOOK_INDUSTRY_AUDIO.intersection(files))
    found.update(FIELDBOOK_JETPACK_ASSETS.intersection(files))
    # Shared trim textures may be used independently of fieldbook in future.
    if enabled: found.update(FIELDBOOK_INDUSTRY_TEXTURES.intersection(files))
    if enabled:
        if (manifest.get("fieldbook_profile") != FIELDBOOK_PROFILE or found != FIELDBOOK_ASSETS
                or not FIELDBOOK_JETPACK_MODELS <= files.keys()):
            raise ValueError("Fieldbook package requires the exact 17 original menu PNGs, marker, six original UI cues and seven original configured tool/contact cues, ten original industry and robot models, seven exact trim dependencies, two original robot cues, original Jetpack catalog/three PCM cues and all three approved Cozy Jetpack LODs")
    elif "fieldbook_profile" in manifest or found:
        raise ValueError("Fieldbook assets require explicit --fieldbook")
