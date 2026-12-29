"""Exact approved Lunex menu closure; does not copy files or run proofs."""
FIELDBOOK_ROOT = "assets/studio/cozy/menus/"
FIELDBOOK_PROFILE = "forest-fieldbook-v1"
FIELDBOOK_ASSETS = frozenset(
    FIELDBOOK_ROOT + name + ".png"
    for name in (
        "fieldbook", "button-primary", "button-rest", "button-hot", "button-down",
        "button-disabled", "focus-ring", "error-ring", "icon-solo", "icon-duo",
        "icon-settings", "icon-back", "glutchen-sticker", "postcard-radio",
        "postcard-camp", "postcard-thaw", "postcard-field",
    )
)

def check_fieldbook_manifest(manifest, enabled):
    files = manifest.get("files", {})
    if not isinstance(files, dict):
        raise ValueError("Invalid asset manifest files")
    found = {name for name in files if name.casefold().startswith(FIELDBOOK_ROOT)}
    if enabled:
        if manifest.get("fieldbook_profile") != FIELDBOOK_PROFILE or found != FIELDBOOK_ASSETS:
            raise ValueError("Fieldbook package requires the exact 17 original menu assets")
    elif "fieldbook_profile" in manifest or found:
        raise ValueError("Fieldbook assets require explicit --fieldbook")
