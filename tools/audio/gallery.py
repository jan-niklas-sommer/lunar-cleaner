"""Build the standalone German listening gallery. Round 2 uses local WAVs by default.

    python tools/audio/gallery.py [output.html] [--after COMMIT]
"""
import argparse
import base64
import io
import json
from pathlib import Path
import subprocess
import tarfile
import wave
from array import array
import sys

ROOT = Path(__file__).resolve().parents[2]
BEFORE = "3ef9957392d59fe22615df51df08a8618020da0b"
ROUND_ONE = "f3c9387fc63fb7bcfd78fb6e5f044bdca2d649fd"
ROUND_TWO_IDS = frozenset("01 02 03 14 15 18 19 23 25 32 34 38 39 40 41 42 43 45 46 47".split())


def archive(commit):
    data = subprocess.check_output(
        ["git", "archive", commit, "--", *["assets/audio/" + folder for folder in
                                         ("menu", "tools", "world", "rewards")]], cwd=ROOT)
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        return {p.name[13:-4]: tar.extractfile(p).read() for p in tar if p.name.endswith(".wav")}


def encode(raw):
    return base64.b64encode(raw).decode("ascii")


def clip(raw):
    with wave.open(io.BytesIO(raw)) as wav:
        assert wav.getparams()[:3] == (1, 2, 48000)
        data = array("h", wav.readframes(wav.getnframes()))
    if sys.byteorder == "big":
        data.byteswap()
    bars = [max(map(abs, data[i*len(data)//80:(i+1)*len(data)//80])) for i in range(80)]
    return dict(src="data:audio/wav;base64," + encode(raw), bars=bars, duration=len(data)/48000)


def build():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", nargs="?", type=Path, default=ROOT / "docs/audio/Klangvergleich.html")
    parser.add_argument("--after", help="Git commit for the 20 round 2 WAVs instead of local files")
    args = parser.parse_args()
    old, first = archive(BEFORE), archive(ROUND_ONE)
    second, label = None, "Arbeitsstand"
    if args.after:
        commit = subprocess.check_output(
            ["git", "rev-parse", "--verify", "--end-of-options", args.after + "^{commit}"],
            cwd=ROOT, text=True).strip()
        second, label = archive(commit), commit[:7]
    rows, images = [], {}
    for line in Path(__file__).with_name("gallery.txt").read_text(encoding="utf-8").splitlines():
        if line.startswith("#"):
            category = line[1:]
        elif line:
            number, key, title, caption, image = line.split("|")
            if image == "=":
                image = key.split("/")[1]
            if not image.startswith("@") and image not in images:
                path = ROOT / "assets/ui/catalog" / (image + ".png")
                images[image] = "data:image/png;base64," + encode(path.read_bytes())
            revised = number in ROUND_TWO_IDS
            a, b = old[key], first[key]
            if revised:
                a = first[key]
                b = second[key] if second is not None else (ROOT / "assets/audio" / (key + ".wav")).read_bytes()
            if a == b:
                raise ValueError(f"{number} {key}: identical A and B")
            rows.append(dict(id=number, key=key, title=title, caption=caption, image=image,
                             category=category, revised=revised, clips=[clip(a), clip(b)]))
    assert [r["id"] for r in rows] == [f"{i:02}" for i in range(1, 48)]
    assert {r["key"] for r in rows} == old.keys() == first.keys()
    assert sum(r["revised"] for r in rows) == 20
    template = Path(__file__).with_name("gallery.html").read_text(encoding="utf-8")
    page = template.replace("/*DATA*/", json.dumps([rows, images], ensure_ascii=False))
    page = page.replace("{{BEFORE}}", BEFORE[:7]).replace("{{FIRST}}", ROUND_ONE[:7]).replace("{{AFTER}}", label)
    output = args.output
    output.write_text(page, encoding="utf-8", newline="\n")
    print(output, len(rows), "Paare")


if __name__ == "__main__":
    build()
