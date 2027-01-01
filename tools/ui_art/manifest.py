"""Traegt geaenderte und neue ALW-Laufzeitbilder exakt ins Runtime-Manifest ein."""
import hashlib, json, pathlib
R = pathlib.Path(__file__).resolve().parents[2]; A = R / "assets/ui/alw"; P = A / "runtime-manifest.json"
GR = (64, 96, 128, 192, 512)
text = P.read_bytes(); d = json.loads(text)
alias = [l.split("=")[1].strip() for l in (A / "icons/approved-aliases.txt").read_text(encoding="utf-8").splitlines() if "=" in l and not l.startswith("#")]
ziel = [A / f"icons/raster/{n}-{g}.png" for n in sorted(set(alias)) for g in GR] + sorted((A / "menu").glob("*.png"))
ziel += [R / p for p in d["files"] if p.startswith("assets/ui/alw/")]
# Die Plaketten- und Fensterformen aus platten.html samt HUD-Platten
ziel += [A / f"foundation/{n}.png" for n in ("plaque-short", "plaque-focus", "plaque-short-focus", "sheet-night", "sheet-ivory")]
ziel += sorted((A / "hud").glob("*.png"))
for f in ziel:
    b = f.read_bytes()
    d["files"][f.relative_to(R).as_posix()] = {"git_blob": hashlib.sha1(b"blob %d\0" % len(b) + b).hexdigest(), "sha256": hashlib.sha256(b).hexdigest(), "bytes": len(b)}
d["files"] = dict(sorted(d["files"].items()))
P.write_bytes((json.dumps(d, indent=2, ensure_ascii=False) + "\n").encode())
print(len(d["files"]), "Dateien,", sum(v["bytes"] for v in d["files"].values()) // 1024, "KiB")
