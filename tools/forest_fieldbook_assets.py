"""Exact approved Lunex menu closure; does not copy files or run proofs."""
FIELDBOOK_ROOT = "assets/studio/cozy/menus/"
FIELDBOOK_PROFILE = "forest-fieldbook-v1"
FIELDBOOK_MARKER = FIELDBOOK_ROOT + "fieldbook-profile.txt"
FIELDBOOK_MARKER_BYTES = b"forest-fieldbook-v1\n"
FIELDBOOK_COOP_ICONS = frozenset({
    "assets/studio/cozy/icons/heater/raster/erklaeren-48.png",
    "assets/studio/cozy/icons/heater/raster/jubeln-48.png",
    "assets/studio/cozy/icons/status/raster/ice-crystal-48.png",
})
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
# Visual LODs are required in addition to the immutable contact sources.
FIELDBOOK_ROBOT_VISUALS = frozenset(
    f"assets/models/bots/arbeitsroboter/{name}_lod{lod}.glb"
    for name in ("kleiner_roboter", "grosser_roboter") for lod in range(3)
)
FIELDBOOK_INDUSTRY_TEXTURES = frozenset(
    "assets/materials/trims/" + family + "/" + name + ".png"
    for family in ("common", "tech") for name in ("base_color", "orm", "normal")
) | {"assets/materials/trims/tech/emissive.png"}
FIELDBOOK_INDUSTRY_AUDIO = frozenset({"assets/audio/world/robot_small.wav", "assets/audio/world/robot_large.wav"})
FIELDBOOK_INDUSTRY_ORIGINALS = FIELDBOOK_INDUSTRY_MODELS | FIELDBOOK_INDUSTRY_TEXTURES | FIELDBOOK_INDUSTRY_AUDIO
FIELDBOOK_INDUSTRY_ASSETS = FIELDBOOK_INDUSTRY_ORIGINALS | FIELDBOOK_ROBOT_VISUALS
# Two existing CC0 source-backed supply loops, separate from the unchanged
# nineteen industry model/trim/robot payloads and unrelated legacy inventory.
FIELDBOOK_SUPPLY_AUDIO_PINS = {
    "assets/audio/world/charge.wav": ("05fb0ba474eedabbe5a0ed4952e67a00f5c01551", 144044),
    "assets/audio/world/gas.wav": ("cc6cdb2f9a7acda5a0ce37cdac5a329cc3c8368c", 115244),
}
FIELDBOOK_SUPPLY_AUDIO = frozenset(FIELDBOOK_SUPPLY_AUDIO_PINS)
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
# Current approved Firing Order cabin counterparts, not regenerated audio or
# broad engine directory selection. The outside/UFO bank remains separate.
FIELDBOOK_ENGINE_CABIN_PINS = {
    "assets/audio/engines/air/cessna_idle_cabin.wav": "28e2e4e81ce43e084a8719e2cc6461585e42d130",
    "assets/audio/engines/air/cessna_load_cabin.wav": "59453357a0e41c8e0bfbaff05a8b100a95654dcb",
    "assets/audio/engines/air/hovercraft_idle_cabin.wav": "53476e85bf198f76063df668129766a1920bb6f9",
    "assets/audio/engines/air/hovercraft_load_cabin.wav": "743119d0e5f6f3e594e48a8fefb6c7a71c3bf4bf",
    "assets/audio/engines/road/g_klasse_idle_cabin.wav": "73363bbe87f08f630a42fdf76779dcab80f95088",
    "assets/audio/engines/road/g_klasse_load_cabin.wav": "ddc2b20374fe3189b574c628979924597130f55f",
    "assets/audio/engines/road/unimog_idle_cabin.wav": "500ced8e9071a798e239b8cebdbe13bab5cae355",
    "assets/audio/engines/road/unimog_load_cabin.wav": "4ee0d429573f44827b7ff29e327684c746748216",
}
FIELDBOOK_ENGINE_CABIN_AUDIO = frozenset(FIELDBOOK_ENGINE_CABIN_PINS)
FIELDBOOK_ENGINE_CABIN_BYTES = 259244
# E259 uses the unchanged original E154 shader and its original packed mask.
# Only the shader is a runtime payload. The same mask is compiled into the
# native adapter with include_bytes!, never duplicated in runtime-assets.
FIELDBOOK_DRY_WEAR_SHADER = "assets/shaders/e154_wear_surface.wesl"
FIELDBOOK_DRY_WEAR_MASK_SOURCE = "assets/materials/trims/wear/wear-mask-mips.rgba8"
FIELDBOOK_DRY_WEAR_ASSETS = frozenset({FIELDBOOK_DRY_WEAR_SHADER})
FIELDBOOK_DRY_WEAR_SOURCE_PINS = (
    (FIELDBOOK_DRY_WEAR_SHADER, "6f1c3411e0ff6ccedb506dbfa8f23e65c6e9ff63", 7394),
    (FIELDBOOK_DRY_WEAR_MASK_SOURCE, "fc51e5937c13ec977613196b08e2bac025b4480b", 1398100),
)


def verify_dry_wear_sources(repo, commit, git_read):
    """Verify exact original Git source pins, not an executable or GPU upload."""
    rows = []
    for path, oid, length in FIELDBOOK_DRY_WEAR_SOURCE_PINS:
        raw = git_read(repo, "ls-tree", "-l", "-z", commit, "--", path)
        records = raw.split(b"\0")
        if len(records) != 2 or records[1] or b"\t" not in records[0]:
            raise ValueError(f"Missing exact original E154 source: {path}")
        metadata, name = records[0].split(b"\t", 1)
        if (metadata.split() != [b"100644", b"blob", oid.encode("ascii"), str(length).encode("ascii")]
                or name.decode("utf-8", "strict") != path):
            raise ValueError(f"Original E154 source differs from approved Git pin: {path}")
        rows.append({"source_path": path, "git_blob": oid, "bytes": length,
                     "runtime_payload": path in FIELDBOOK_DRY_WEAR_ASSETS})
    return rows


FIELDBOOK_ASSETS = frozenset(
    FIELDBOOK_ROOT + name + ".png"
    for name in (
        "fieldbook", "button-primary", "button-rest", "button-hot", "button-down",
        "button-disabled", "focus-ring", "error-ring", "icon-solo", "icon-duo",
        "icon-settings", "icon-back", "glutchen-sticker", "postcard-radio",
        "postcard-camp", "postcard-thaw", "postcard-field",
    )
) | {FIELDBOOK_MARKER} | FIELDBOOK_COOP_ICONS | FIELDBOOK_MENU_AUDIO | FIELDBOOK_CONFIGURED_AUDIO | FIELDBOOK_INDUSTRY_ASSETS | FIELDBOOK_JETPACK_ASSETS | FIELDBOOK_DRY_WEAR_ASSETS | FIELDBOOK_ENGINE_CABIN_AUDIO | FIELDBOOK_SUPPLY_AUDIO

def check_fieldbook_manifest(manifest, enabled):
    files = manifest.get("files", {})
    if not isinstance(files, dict):
        raise ValueError("Invalid asset manifest files")
    found = {name for name in files if name.casefold().startswith(FIELDBOOK_ROOT)}
    found.update(FIELDBOOK_MENU_AUDIO.intersection(files))
    found.update(FIELDBOOK_COOP_ICONS.intersection(files))
    found.update(FIELDBOOK_CONFIGURED_AUDIO.intersection(files))
    found.update(FIELDBOOK_INDUSTRY_MODELS.intersection(files))
    found.update(FIELDBOOK_ROBOT_VISUALS.intersection(files))
    found.update(FIELDBOOK_INDUSTRY_AUDIO.intersection(files))
    found.update(FIELDBOOK_SUPPLY_AUDIO.intersection(files))
    found.update(FIELDBOOK_JETPACK_ASSETS.intersection(files))
    found.update(FIELDBOOK_DRY_WEAR_ASSETS.intersection(files))
    found.update(FIELDBOOK_ENGINE_CABIN_AUDIO.intersection(files))
    # Shared trim textures may be used independently of fieldbook in future.
    if enabled: found.update(FIELDBOOK_INDUSTRY_TEXTURES.intersection(files))
    if enabled:
        fehlend = FIELDBOOK_COOP_ICONS - files.keys()
        if fehlend:
            raise ValueError(f"Missing original fieldbook gesture icon: {min(fehlend)}")
        if FIELDBOOK_DRY_WEAR_MASK_SOURCE in files:
            raise ValueError("E154 packed mask is an embedded original source, not a duplicate runtime payload")
        for source, (oid, length) in FIELDBOOK_SUPPLY_AUDIO_PINS.items():
            row = files.get(source)
            if (not isinstance(row, dict) or row.get("path") != source.removeprefix("assets/")
                    or row.get("git_blob") != oid or row.get("bytes") != length):
                raise ValueError(f"Missing or altered original supply PCM: {source}")
        for source, oid in FIELDBOOK_ENGINE_CABIN_PINS.items():
            row = files.get(source)
            if (not isinstance(row, dict) or row.get("path") != source.removeprefix("assets/")
                    or row.get("git_blob") != oid or row.get("bytes") != FIELDBOOK_ENGINE_CABIN_BYTES):
                raise ValueError(f"Missing or altered original Firing Order cabin PCM: {source}")
        if (manifest.get("fieldbook_profile") != FIELDBOOK_PROFILE or found != FIELDBOOK_ASSETS
                or not FIELDBOOK_JETPACK_MODELS <= files.keys()):
            raise ValueError("Fieldbook package requires the exact 17 original menu PNGs, marker, six original UI cues and seven original configured tool/contact cues, ten original industry and robot models, six articulated robot LODs, seven exact trim dependencies, two original robot and two separate supply cues, original Jetpack catalog/three PCM cues, all three approved Cozy Jetpack LODs, exact original E154 WESL shader, and eight original Firing Order cabin PCM loops")
    elif "fieldbook_profile" in manifest or found:
        raise ValueError("Fieldbook assets require explicit --fieldbook")
