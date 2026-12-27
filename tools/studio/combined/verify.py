#!/usr/bin/env python3
"""E189 combined studio: independent native QA readback, not a render generator."""
from __future__ import annotations

import argparse
import hashlib
import json
import math
from pathlib import Path
import re
from PIL import Image, ImageStat


STEPS = (
    "01-ice", "02-forest", "03-hangar", "04-guide", "05-bindings", "06-badges",
    "07-settings", "08-photo", "09-photo-restored", "10-report",
    "11-report-privacy", "12-weather-missing", "13-contacts-missing",
    "14-audio-missing", "15-texts-missing", "16-build-missing",
    "17-camera-missing", "18-restored",
)
EXTRA_STEPS = ("01a-storm", "01b-thunder", "01c-aurora", "04a-guide-result", "05a-bindings-conflict", "06a-badges-locked", "07a-settings-preview", "07b-settings-reverted")
VISOR_STEP = "01d-visor-breath"
PANELS = {"04-guide":"Guide", "04a-guide-result":"Guide", "05-bindings":"Bindings", "05a-bindings-conflict":"Bindings", "06-badges":"Badges", "06a-badges-locked":"Badges", "07-settings":"Settings", "07a-settings-preview":"Settings", "07b-settings-reverted":"Settings", "08-photo":"Photo", "10-report":"Report", "11-report-privacy":"Report"}
MISSING = {
    "12-weather-missing": "weather", "13-contacts-missing": "contacts",
    "14-audio-missing": "audio", "15-texts-missing": "texts",
    "16-build-missing": "build_id", "17-camera-missing": "camera",
}
ALL_INPUTS = set(MISSING.values())
FORBIDDEN_FIXTURES = ("test-invite", "syntheticjan", "demo-only", "spielstand.eis")


def need(ok: bool, why: str) -> None:
    if not ok:
        raise ValueError(why)


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def read_log(path: Path) -> str:
    raw = path.read_bytes()
    return raw.decode("utf-16" if raw.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8", errors="replace").replace("\x00", "")


def verify_png(path: Path, size: tuple[int, int]) -> dict:
    with Image.open(path) as im:
        need(im.format == "PNG" and im.size == size, f"{path.name}: native PNG dimension/format mismatch ({im.size}, {im.format})")
        rgb = im.convert("RGB")
        # A nonblank rendered frame is only a mechanical prerequisite, *not* visual approval.
        variance = max(ImageStat.Stat(rgb).var)
        need(variance > 4.0, f"{path.name}: blank/flat frame")
    return {"sha256": sha(path), "pixels": list(size), "max_channel_variance": round(variance, 2)}


def verify_report(run: Path, log: str) -> dict:
    opened = re.findall(r"E189_REPORT OPEN id=(\d+) scene=(\w+) screenshot=blocked:no-isolated-target build=([a-f0-9]{40,64}) frame_snapshot=(true|false)", log)
    state_lines = re.findall(r"E189_REPORT STATE id=(\d+) editing=(true|false) review=(true|false) redacted=(\d+) metrics=(\d+) image=(\w+) requests=(\d+) accepted=(\d+) exported=(true|false) discarded=(true|false) package=(true|false) package_image=(true|false)", log)
    closed = re.findall(r"E189_REPORT CLOSE id=(\d+) exported=(true|false) discarded=(true|false) requests=(\d+) accepted=(\d+) package=(true|false)", log)
    widgets = re.findall(r"E189_REPORT WIDGETS active=(true|false) count=(\d+)", log)
    need(opened and state_lines and closed and widgets, "native E187 lifecycle markers missing")
    need("E189 NATIVE_ACTION report-private-image-negative" in log, "adversarial disabled-image action not exercised")
    need(re.search(r"E189_REPORT_NEGATIVE attempted=true requests=0 accepted=0 ready=false", log) is not None, "no observed fail-closed capture result")
    need(all(frame == "true" for _, _, _, frame in opened), "report lacks a real E172 frame snapshot")
    ids = {x[0] for x in opened}
    need(ids == {x[0] for x in closed}, "report modal not closed or unknown close")
    need(any(x[1] == "true" for x in state_lines), "actual E187 editor was never opened")
    need(any(x[2] == "true" for x in state_lines), "actual E187 review was never opened")
    need(any(int(x[3]) >= 3 for x in state_lines), "synthetic sensitive fixture not redacted")
    need(any(int(x[4]) >= 4 for x in state_lines), "actual E172 metric selection not demonstrated")
    need(any(x[5] == "Blocked" for x in state_lines), "unknown view did not visibly block optional capture")
    need(all(x[6] == x[7] == "0" and x[11] == "false" for x in state_lines), "unsafe combined report image requested/accepted/exported")
    need(all(x[8] == "true" or x[10] == "false" for x in state_lines), "package exists before explicit confirmation")
    need(any(x[2] == "true" and x[5] == "false" for x in closed), "abort/discard left a report or was never exercised")
    need(all(x[3] == x[4] == "0" for x in closed), "unsafe report capture at close")
    need(widgets[0] == ("false", "0") and widgets[-1] == ("false", "0") and any(a == "true" and int(n) > 0 for a,n in widgets), "inactive report widget leak or no real modal controls")
    need(not any(x in log.casefold() for x in FORBIDDEN_FIXTURES), "raw sensitive fixture leaked into native log")
    exported_ids = {int(x[0]) for x in closed if x[1] == "true"}
    seen_packages = {p.name for p in run.glob("report-*") if p.is_dir()}
    need(seen_packages == {f"report-{serial:02}" for serial in exported_ids}, "unexpected/dangling report directory")
    need(not list(run.glob(".e187-stage-*")), "partial report staging left behind")
    packages = {}
    for serial in exported_ids:
        folder = run / f"report-{serial:02}"
        need({p.name for p in folder.iterdir()} == {"report.html", "report.txt"}, "combined report must be text-only")
        txt = (folder / "report.txt").read_text(encoding="utf-8")
        html = (folder / "report.html").read_text(encoding="utf-8")
        need(not any(x in (txt + html).casefold() for x in FORBIDDEN_FIXTURES + ("c:\\users", "http://", "https://", "<img ", "<script")), "report contains private or active/external content")
        need("default-src 'none'" in html, "offline HTML missing restrictive CSP")
        packages[folder.name] = {p.name: sha(p) for p in sorted(folder.iterdir())}
    return {"opened": len(opened), "closed": len(closed), "capture_requests": 0, "accepted": 0, "privacy_redacted": True, "editor_review_exercised": True, "inactive_widgets_removed": True, "packages": packages}


def verify_run(run: Path, native_log: Path, language: str, size: tuple[int, int], *, historical_r1: bool = False) -> dict:
    log = read_log(native_log)
    need(re.search(r"\bE189(?:_AUDIT)? PASS\b", log) is not None, f"{language}: missing native success marker")
    need(not re.search(r"(?:panicked at|E189(?:_AUDIT)? FAIL|(?:ERROR|WARN) bevy_asset::)", log, re.I), f"{language}: native panic/asset error/QA failure")
    audit_path = run / "audit.json"
    audit_text = audit_path.read_text(encoding="utf-8")
    need(not any(x in audit_text.casefold() for x in FORBIDDEN_FIXTURES), f"{language}: raw sensitive fixture in structured audit")
    audit = json.loads(audit_text)
    need(audit.get("pass") is True, f"{language}: native audit not marked success")
    need(str(audit.get("language", "")).casefold() == language, f"{language}: wrong locale")
    need(tuple(audit.get("native_size", [])) == size, f"{language}: native dimensions missing/mismatch")
    rows = audit.get("steps")
    need(isinstance(rows, list) and all(isinstance(row, dict) for row in rows), "missing measured step snapshots")
    byname = {r.get("name"): r for r in rows}
    required = STEPS + EXTRA_STEPS + (() if historical_r1 else (VISOR_STEP,))
    need(len(byname) == len(rows) and set(required).issubset(byname), "native required stages missing or duplicate")
    screenshots = {}
    for name, row in byname.items():
        need(row.get("camera_count") == row.get("world_camera_count") == 1, f"{name}: expected exactly one native active world camera")
        need(row.get("duplicate_effects") is False, f"{name}: duplicate-effect probe absent or failed")
        counts = row.get("effect_counts")
        need(isinstance(counts, list) and len(counts) == 7 and counts[:2] == [1,2] and counts[2] in (0,1) and counts[3:] == [1,4,6,3], f"{name}: actual effect entity owners differ")
        need(str(row.get("language", "")).casefold() == language, f"{name}: locale not observed")
        need(tuple(row.get("native_size", [])) == size, f"{name}: logged native dimensions wrong")
        need(row.get("panel") == PANELS.get(name,"None"), f"{name}: incorrect active modal")
        need(row.get("models_expected",0) > 0 and row.get("models_ready") == row.get("models_expected"), f"{name}: native original assets not ready")
        need(row.get("air_marks") == 0, f"{name}: ground marks in air/water")
        need(row.get("inactive_tabbable") == 0 and row.get("hidden_focus") is False, f"{name}: hidden panel interactive")
        need(row.get("report_requests") == row.get("report_accepted") == row.get("report_exported") == 0, f"{name}: unapproved report action")
        inputs = row.get("availability")
        need(isinstance(inputs, dict) and ALL_INPUTS.issubset(inputs) and all(isinstance(inputs[k], bool) for k in ALL_INPUTS), f"{name}: missing live availability fields")
        missing = MISSING.get(name)
        disabled = {missing} if missing else set()
        # Weather presentation and spatial audio require a camera/listener pose.
        # Their view inputs may consequently be absent in the camera-missing test.
        if missing == "camera": disabled |= {"weather","audio"}
        need(all(inputs[key] == (key not in disabled) for key in ALL_INPUTS), f"{name}: unrelated input disabled or missing input not isolated")
        screenshots[name] = verify_png(run / f"{name}.png", size)
    for stage, scene in zip(STEPS[:3], ("ice", "forest", "hangar")):
        need(str(byname[stage].get("scene", "")).casefold() == scene, f"{stage}: actual scene did not switch")
    need(len({byname[s].get("generation") for s in STEPS[:3]}) == 3, "scene generations did not change")
    need(len({screenshots[key]["sha256"] for key in STEPS[:3]}) == 3, "three scene captures are identical")
    weather = byname["12-weather-missing"]
    need(weather["weather_fog"] == weather["snow"] == weather["rain"] == 0, "missing weather still rendered effects")
    contacts = byname["13-contacts-missing"]
    need(contacts["heat_particles"] == contacts["heat_max"] == contacts["tracks"] == 0, "missing contacts still rendered effects")
    if not historical_r1:
        need(contacts.get("visor_residue") == 0, "missing contacts did not clear visor residue")
    need(byname["14-audio-missing"]["audio_inputs"] is False, "missing audio still active")
    need(byname["15-texts-missing"]["interface_roots"] == 0, "missing text still exposed panel")
    camera = byname["17-camera-missing"]
    need(camera["weather_fog"] == camera["heat_particles"] == camera["visor_frost"] == 0 and camera["audio_inputs"] is False, "camera-dependent effects not cleared")
    if not historical_r1:
        need(camera.get("visor_residue") == 0, "missing camera did not clear visor residue")
    breath = None
    if not historical_r1:
        b = byname[VISOR_STEP]
        frost, residue = b.get("visor_frost"), b.get("visor_residue")
        need(b.get("scene") == "Ice" and b.get("panel") == "None", "visor breath not demonstrated in exterior ice view")
        need(isinstance(frost, (int,float)) and math.isfinite(frost) and frost >= 0.08, "native visor frost did not meet the actual visible threshold (0.08)")
        need(isinstance(residue, int) and residue > 0, "native visor residue was not actually activated")
        need(re.search(r"E189 NATIVE_KEY 01d-visor-breath KeyU\b", log) is not None, "no real input receipt for native visor breath")
        breath = {"frost": frost, "residue": residue, "capture": screenshots[VISOR_STEP]}
    photo = byname["08-photo"]
    need(photo["photo_active"] is True and photo["photo_saved"] is True and photo["photos_issued"] >= 1, "real isolated photo not produced")
    need(byname["09-photo-restored"]["photo_restored"] is True and byname["09-photo-restored"]["photo_active"] is False, "photo did not restore state")
    photo_files = list(run.glob("photo-*/photo.png"))
    need(len(photo_files) == 1 and "E189 PHOTO_SAVED isolated=" in log, "actual local isolated photo artifact/receipt missing")
    actual_photo = verify_png(photo_files[0], size)
    restored = byname["18-restored"]
    need(restored["listener_count"] == 1 and restored["audio_sinks"] == 6 and restored["audio_started"] is True and restored["audio_warning_count"] > 0, "real audio owner/warning restore missing")
    need(restored["binding_proposals"] > 0 and restored["gpu_ms"] is not None and restored["fps"] is not None and restored["fps"] > 0 and restored["report_discarded"] > 0, "restored metrics/binding/report proof incomplete")
    return {"language": language, "size": list(size), "audit_sha256": sha(audit_path), "log_sha256": sha(native_log), "screenshots": screenshots, "photo": actual_photo, "visor_breath": breath, "report": verify_report(run, log)}


def resolution(text: str) -> tuple[int, int]:
    w, h = text.lower().split("x")
    return int(w), int(h)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--de", type=Path, required=True)
    parser.add_argument("--en", type=Path, required=True)
    parser.add_argument("--de-log", type=Path, required=True)
    parser.add_argument("--en-log", type=Path, required=True)
    parser.add_argument("--de-size", type=resolution, default=(1280,720))
    parser.add_argument("--en-size", type=resolution, default=(2520,1080))
    parser.add_argument("--output", type=Path)
    parser.add_argument("--historical-r1", action="store_true", help="read back the pre-breath R1 only; explicitly NOT final E189 acceptance")
    a = parser.parse_args()
    need(a.de.resolve() != a.en.resolve(), "two independent native language runs required")
    result = {"schema": "eisplanet.studio.combined.verify", "version": 1,
              "de": verify_run(a.de, a.de_log, "de", a.de_size, historical_r1=a.historical_r1),
              "en": verify_run(a.en, a.en_log, "en", a.en_size, historical_r1=a.historical_r1),
              "mechanical_verdict": ("HISTORICAL R1 PASS, NOT final E189 acceptance: actual breath/frost/residue gate is absent" if a.historical_r1 else "PASS; native visual and acoustic review still required, not inferred from hashes")}
    text = json.dumps(result, indent=2, ensure_ascii=False) + "\n"
    if a.output:
        with a.output.open("x", encoding="utf-8") as f: f.write(text)
    else:
        print(text)


if __name__ == "__main__":
    main()
