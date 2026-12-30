"""Prüft eine lokale Sichtungsdatei mit Standardbibliothek und optionalem Node-CLI-Test."""
import argparse
import base64
import hashlib
from html.parser import HTMLParser
import json
from pathlib import Path
import re
import subprocess
from urllib.parse import unquote, urlsplit

from sichtung import HERE, PORTRAIT, LANDSCAPE, group_id, read_srt, render, require


class Page(HTMLParser):
    def __init__(self):
        super().__init__()
        self.tags = []
        self.ids = set()
        self.stack = []
        self.content = {"style": "", "script": "", "inventory": ""}
        self.policy = ""
        self.videos = 0

    def handle_starttag(self, tag, attrs):
        d = dict(attrs)
        require(len(attrs) == len(d), f"Doppeltes Attribut {tag}")
        require(not (set(d) & {"src", "href", "action", "autoplay", "srcset", "formaction", "style"}), tag)
        require(not any(key.startswith("on") for key in d), "Inline-Ereignis")
        require(tag not in {"a", "base", "form", "link", "object", "iframe", "embed", "img"}, tag)
        if "id" in d:
            require(d["id"] not in self.ids, d["id"])
            self.ids.add(d["id"])
        if tag == "meta" and d.get("http-equiv") == "Content-Security-Policy":
            self.policy = d["content"]
        if tag == "video":
            require({"muted", "playsinline"} <= set(d), "Telefonwiedergabe")
            self.videos += 1
        if tag == "button":
            require(d.get("type") == "button", "Typ fehlt")
        self.tags.append([tag, d])
        if tag not in {"meta", "input", "br", "hr"}:
            self.stack.append((tag, d.get("id")))

    def handle_endtag(self, tag):
        require(bool(self.stack) and self.stack.pop()[0] == tag, f"Schließendes Element {tag}")

    def handle_data(self, data):
        if self.stack:
            kind, key = self.stack[-1]
            if kind in {"style", "script"}:
                self.content[key or kind] += data


def parsed(raw):
    a = Page()
    a.feed(raw.decode("utf8"))
    a.close()
    require(not a.stack and a.videos == 1, "Rahmen")
    require("connect-src 'none'" in a.policy and "font-src 'none'" in a.policy, "Netzsperre")
    for kind in ("style", "script"):
        body = a.content[kind]
        h = base64.b64encode(hashlib.sha256(body.encode()).digest()).decode()
        require(f"{kind}-src 'sha256-{h}'" in a.policy, kind)
    css, js = a.content["style"], a.content["script"]
    require(css.count("{") == css.count("}") and not re.search(r"url\(|@import|@font-face", css), "CSS")
    require(not re.search(r"\b(?:fetch|eval|XMLHttpRequest|WebSocket|localStorage|innerHTML)\b", js), "Netz oder HTML-Injektion")
    require(set(re.findall(r'\$\("(\w+)"\)', js)) <= a.ids, "DOM-Verweis")
    return a


def check(page, node):
    raw = page.read_bytes()
    a = parsed(raw)
    films = json.loads(a.content["inventory"])
    require(render(films) == raw, "Vorlage oder Programm wurde zwischenzeitlich geändert")
    require(group_id("blick-hoch-b", "9:16") == ("blick", "B"), "Namenskonvention")
    require(group_id("blick-a-quer", "16:9") == ("blick", "A"), "Namenskonvention")
    require(read_srt("1\r\n00:00:00,033 --> 00:00:02,067\r\nEins\r\nZwei\r\n")
            == [[1, 62, "Eins\nZwei"]], "SRT-Rundung")
    injected = [{"text": "</script><script>alert('x')</script>"}]
    require(json.loads(parsed(render(injected)).content["inventory"]) == injected, "JSON-Grenze")
    files = set()
    for f in films:
        require(tuple(f["safe"]) == (PORTRAIT if f["height"] > f["width"] else LANDSCAPE), f["name"])
        require(f["fps"] == 30 and f["cuts"][-1][1] == f["frames"], "Zeitbasis")
        require(all(c[1] == d[0] for c, d in zip(f["cuts"], f["cuts"][1:])), "Bildlücke")
        for code, record in f["versions"].items():
            rel = urlsplit(record["path"])
            require(not (rel.scheme or rel.netloc or rel.query or rel.fragment), "Externer Bezug")
            file = (page.parent / unquote(rel.path)).resolve()
            require(file.is_relative_to(page.parent.resolve()) and file.is_file(), file)
            require(file not in files and file.name == f["name"] + "-" + code + ".mp4", file)
            require("homebase-study" not in file.parts or f["section"] == "study", "Studienbereich")
            files.add(file)
            require(file.stat().st_size == record["bytes"], file)
            with file.open("rb") as stream:
                require(hashlib.file_digest(stream, "sha256").hexdigest() == record["sha"], file)
            if record.get("srt"):
                require(record["cues"] == read_srt(file.with_suffix(".srt").read_text("utf-8-sig")), file)
    print("HTML, Richtlinie und Medien geprüft.", len(films), "Schnitte,", len(files), "Videos.", flush=True)
    if node:
        payload = dict(elements=a.tags, js=a.content["script"], films=films)
        subprocess.run(["node", str(HERE / "bedienung.cjs")],
                       input=json.dumps(payload, allow_nan=False).encode(), check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("seite", type=Path)
    parser.add_argument("--node", action="store_true", help="Zusätzlicher DOM-Ersatztest ohne Browser")
    args = parser.parse_args()
    check(args.seite, args.node)
