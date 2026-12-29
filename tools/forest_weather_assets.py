"""Exact original E176/E177/E180/E235 presentation additions."""
WEATHER_PROFILE = "forest-weather-v1"
WEATHER_ASSETS = frozenset((
    "assets/studio/e169/sky.wesl",
    "assets/studio/e176/precip.wesl",
    "assets/studio/e177/frost_edge.png",
    "assets/studio/skybox-probe/painted.wesl",
    "assets/studio/ambience/ice_storm.wav",
    "assets/studio/ambience/hangar_air.wav",
    "assets/audio/world/motion_reserve.wav",
))
def check_weather_manifest(manifest, enabled):
    files = manifest.get("files", {})
    if not isinstance(files, dict):
        raise ValueError("Invalid asset manifest files")
    found = WEATHER_ASSETS.intersection(files)
    if enabled:
        if manifest.get("weather_profile") != WEATHER_PROFILE or found != WEATHER_ASSETS:
            raise ValueError("Weather package requires exact original weather additions")
    elif "weather_profile" in manifest or found:
        raise ValueError("Weather additions require explicit --weather")
