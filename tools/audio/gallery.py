"""Build the standalone German listening gallery. Round 3 uses local WAVs by default.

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
ROUND_TWO = "3abfa75ddac4aa9569c5f8fbe1f886f70ef9ce07"
ROUND_THREE_IDS = frozenset("01 02 03 14 15 18 19 23 25".split())
ROUND_TWO_IDS = frozenset("01 02 03 14 15 18 19 23 25 32 34 38 39 40 41 42 43 45 46 47".split())


def archive(commit):
    data = subprocess.check_output(
        ["git", "archive", commit, "--", *["assets/audio/" + folder for folder in
                                         ("menu", "tools", "world", "rewards")]], cwd=ROOT)
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        return {p.name[13:-4]: tar.extractfile(p).read() for p in tar if p.name.endswith(".wav")}


def encode(raw):
    return base64.b64encode(raw).decode("ascii")


def lighter(ignition, flame):
    """One ignition followed immediately by one flame cycle, at original levels."""
    result = io.BytesIO()
    with wave.open(result, "wb") as out:
        out.setparams((1, 2, 48000, 0, "NONE", "NONE"))
        for raw in (ignition, flame):
            with wave.open(io.BytesIO(raw)) as part:
                if part.getparams()[:3] != (1, 2, 48000):
                    raise ValueError("Feuerzeug benötigt Mono-PCM16 mit 48 kHz")
                out.writeframesraw(part.readframes(part.getnframes()))
    return result.getvalue()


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
    parser.add_argument("--after", help="Git commit for round 3 WAVs instead of local files")
    args = parser.parse_args()
    old, first = archive(BEFORE), archive(ROUND_ONE)
    second = archive(ROUND_TWO)
    third, label = None, "Arbeitsstand"
    if args.after:
        commit = subprocess.check_output(
            ["git", "rev-parse", "--verify", "--end-of-options", args.after + "^{commit}"],
            cwd=ROOT, text=True).strip()
        third, label = archive(commit), commit[:7]

    def current(key):
        if third is not None:
            return third[key]
        return (ROOT / "assets/audio" / (key + ".wav")).read_bytes()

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
            if number in ROUND_THREE_IDS:
                revision, a, b = 3, second[key], current(key)
                if number == "03":
                    b = lighter(current("tools/feuerzeug_ignite"), b)
                    caption = "Nachher hörst du die Zündung und dann die Flamme"
            elif number in ROUND_TWO_IDS:
                revision, a, b = 2, first[key], second[key]
            else:
                revision, a, b = 1, old[key], first[key]
            if a == b:
                raise ValueError(f"{number} {key}: identical A and B")
            rows.append(dict(id=number, key=key, title=title, caption=caption, image=image,
                             category=category, revision=revision, clips=[clip(a), clip(b)]))
    assert [r["id"] for r in rows] == [f"{i:02}" for i in range(1, 48)]
    assert {r["key"] for r in rows} == old.keys() == first.keys()
    assert [sum(r["revision"] == i for r in rows) for i in (1, 2, 3)] == [27, 11, 9]
    template = Path(__file__).with_name("gallery.html").read_text(encoding="utf-8")
    page = template.replace("/*DATA*/", json.dumps([rows, images], ensure_ascii=False))
    page = page.replace("{{BEFORE}}", BEFORE[:7]).replace("{{FIRST}}", ROUND_ONE[:7])
    page = page.replace("{{SECOND}}", ROUND_TWO[:7]).replace("{{AFTER}}", label)
    output = args.output
    output.write_text(page, encoding="utf-8", newline="\n")
    print(output, len(rows), "Paare")


if __name__ == "__main__":
    build()
