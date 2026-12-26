"""Build the standalone German E225 listening gallery from two Git snapshots."""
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
AFTER = "f3c9387fc63fb7bcfd78fb6e5f044bdca2d649fd"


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
    old, new = archive(BEFORE), archive(AFTER)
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
            assert old[key] != new[key]
            rows.append(dict(id=number, key=key, title=title, caption=caption, image=image,
                             category=category, clips=[clip(old[key]), clip(new[key])]))
    assert [r["id"] for r in rows] == [f"{i:02}" for i in range(1, 48)]
    assert {r["key"] for r in rows} == old.keys() == new.keys()
    template = Path(__file__).with_name("gallery.html").read_text(encoding="utf-8")
    page = template.replace("/*DATA*/", json.dumps([rows, images], ensure_ascii=False))
    output = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "docs/audio/Klangvergleich.html"
    output.write_text(page, encoding="utf-8", newline="\n")
    print(output, len(rows), "Paare")


if __name__ == "__main__":
    build()
