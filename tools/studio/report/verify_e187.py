#!/usr/bin/env python3
"""Read back an E187 native QA run offline; never open a game profile or network URL."""
from __future__ import annotations

import argparse
import hashlib
from html.parser import HTMLParser
import json
from pathlib import Path
import re
import struct


CASES = {
    "Benign 720": ("Benign", 1, True, False, (1280, 720)),
    "Benign UW": ("Benign", 1, True, False, (2520, 1080)),
    "Sensitive": ("Sensitive", 0, True, False, None),
    "Unknown": ("Unknown", 0, True, False, None),
    "Cancel": ("Cancel", 1, False, True, None),
    "Stale": ("Stale", 1, True, False, None),
}
FORBIDDEN_FIXTURES = ("test-invite", "syntheticjan", "demo-only", "c:\\users")
ALLOWED_MEASURES = (
    "Frames im Fenster", "Frame-Durchschnitt", "Frame P95", "FPS",
    "GPU Rendergraph (nicht Auslastung)",
)


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def png_size(path: Path) -> tuple[int, int]:
    with path.open("rb") as handle:
        header = handle.read(24)
    require(header[:8] == b"\x89PNG\r\n\x1a\n" and header[12:16] == b"IHDR", "invalid PNG header")
    return struct.unpack(">II", header[16:24])


class LocalReport(HTMLParser):
    """Strictly limit active/external markup in the genuine generated HTML."""

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.images: list[str] = []
        self.text: list[str] = []
        self.csp = False

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        require(tag in {"html", "head", "meta", "title", "style", "body", "main", "header", "h1", "h2", "p", "strong", "section", "ol", "li", "table", "tbody", "tr", "th", "td", "img", "footer", "span", "div", "small", "code", "br"}, f"unexpected HTML tag: {tag}")
        for key, value in attrs:
            require(not key.startswith("on") and key not in {"href", "srcset", "action", "formaction"}, "active/external HTML attribute")
            if key == "src":
                require(tag == "img" and value == "screenshot.png", "nonlocal image source")
                self.images.append(value)
        d = dict(attrs)
        if tag == "meta" and str(d.get("http-equiv", "")).lower() == "content-security-policy":
            policy = str(d.get("content", ""))
            self.csp = "default-src 'none'" in policy and "img-src 'self' file:" in policy

    def handle_data(self, data: str) -> None:
        self.text.append(data)


def verify(root: Path, revision: str, exe: Path) -> dict:
    report = {"mode": "native-offline-readback", "revision": revision, "exe_sha256": sha256(exe), "cases": {}}
    build = None
    for label, (mode, count, exported, discarded, dimensions) in CASES.items():
        folder = root / f"{revision} {label}"
        native = (folder / "native.log").read_bytes()
        # Windows PowerShell may redirect stdout as UTF-16LE.
        log = native.decode("utf-16" if native.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8", errors="replace")
        if "\x00" in log:
            log = log.replace("\x00", "")
        match = re.search(r"E187 PASS mode=(\w+) captured_requests=(\d+) accepted=(\d+) export=(true|false) discarded=(true|false) raw_input_logged=false", log)
        require(match is not None, f"{label}: native PASS absent")
        actual_mode, requested, accepted, produced, canceled = match.groups()
        require((actual_mode, int(requested), produced == "true", canceled == "true") == (mode, count, exported, discarded), f"{label}: native state mismatch")
        require(int(accepted) == count or label == "Stale" and int(accepted) == 0, f"{label}: incorrect capture acceptance")
        require(not any(x in log.casefold() for x in FORBIDDEN_FIXTURES[:3]), f"{label}: private fixture appears in log")
        case = {"requests": int(requested), "accepted": int(accepted), "exported": exported, "discarded": discarded, "files": {}}
        dest = folder / "Local Report"
        require(dest.is_dir() == exported and dest.exists() == exported, f"{label}: unexpected report package")
        require(not any(f.name.startswith(".e187-stage-") for f in folder.iterdir()), f"{label}: staging remains")
        if exported:
            expected = {"report.txt", "report.html"} | ({"screenshot.png"} if dimensions else set())
            require({p.name for p in dest.iterdir()} == expected, f"{label}: extra or missing report files")
            txt = (dest / "report.txt").read_text(encoding="utf-8")
            html = (dest / "report.html").read_text(encoding="utf-8")
            require(not any(x in (txt + html).casefold() for x in FORBIDDEN_FIXTURES), f"{label}: raw fixture leaks")
            require(not any(x in html.casefold() for x in ("http://", "https://", "url(", "@import")), f"{label}: remotely loaded asset")
            parsed = LocalReport()
            parsed.feed(html)
            parsed.close()
            require(parsed.csp, f"{label}: missing offline CSP")
            require(parsed.images == (["screenshot.png"] if dimensions else []), f"{label}: wrong image element")
            visible = " ".join(parsed.text)
            build_match = re.search(r"Build .*? / ([0-9a-f]{40})", txt)
            require(build_match is not None, f"{label}: no full commit")
            if build is None:
                build = build_match.group(1)
            require(build_match.group(1) == build, f"{label}: different build commit")
            require(build in visible, f"{label}: build missing in HTML")
            for k in ALLOWED_MEASURES:
                require(k in txt and k in visible, f"{label}: selected field missing")
            for k in ("CPU Prozess", "RAM Prozess", "RTT (gemessen)", "Netz Senden", "Netz Empfangen"):
                require(k not in txt and k not in visible, f"{label}: unselected field leaked")
            if label == "Sensitive":
                require(txt.count("[Vertraulicher Inhalt entfernt]") == 3 and visible.count("[Vertraulicher Inhalt entfernt]") == 3, "sensitive: expected three redacted lines")
                require("Verbindungsdialog" in txt and "bleibt offen." in txt, "safe instructions missing")
            elif dimensions:
                require("Fahrzeug besteigen. Kamera drehen." in txt and "Fahrzeug besteigen. Kamera drehen." in visible, "native edited step missing")
                require(png_size(dest / "screenshot.png") == (800, 450), "isolated image has wrong size")
            case["files"] = {p.name: sha256(p) for p in sorted(dest.iterdir())}
        ui_images = {p.name for p in folder.iterdir() if p.suffix.lower() == ".png"}
        require(ui_images == ({"consent-ui.png", "preview-ui.png"} if dimensions else set()), f"{label}: unexpected UI capture")
        if dimensions:
            require(all(png_size(folder / p) == dimensions for p in ui_images), f"{label}: wrong native screenshot dimensions")
            case["ui_pixels"] = list(dimensions)
            case["approved_image_pixels"] = [800, 450]
            case["ui_sha256"] = {p: sha256(folder / p) for p in sorted(ui_images)}
        report["cases"][label] = case
    report["build_commit"] = build
    report["validation"] = "PASS (six native cases, local HTML/text readback; visual QA separately required)"
    return report


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="explicit isolated native proof folder")
    parser.add_argument("revision", choices=("R1", "R2", "R3"))
    parser.add_argument("exe", type=Path, help="immutable exact native executable")
    parser.add_argument("--output", type=Path, help="write new non-sensitive summary JSON")
    args = parser.parse_args()
    result = verify(args.root, args.revision, args.exe)
    content = json.dumps(result, indent=2, ensure_ascii=False) + "\n"
    if args.output:
        with args.output.open("x", encoding="utf-8") as file:
            file.write(content)
    else:
        print(content)


if __name__ == "__main__":
    main()
