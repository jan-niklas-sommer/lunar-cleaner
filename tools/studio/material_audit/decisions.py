"""Join the E259 group audit with instance witnesses and reviewed art decisions.

One row per (GLB, material) used on either route. This is the decision record
for the reviewed catalog, not an automatic quality rating for future artwork.
The full UV data, colors and texture slots remain in materials.tsv.
"""
import csv
from collections import Counter
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[3]
AUDIT = ROOT / "docs/abnahme/E259"
PROOF = AUDIT.parent / "global-materials"

# Visual references are family views, not claims about individual pixels.
VILLAGE = {
    "bank": "current-seat.jpg",
    "briefkasten": "post.jpg",
    "brunnen": "well.jpg",
    "dorfbogen": "arch.jpg",
    "gartentor": "gate.jpg",
    "hackklotz": "block.jpg",
    "handkarren": "wheel.mp4",
    "hochbeet": "raised.jpg",
    "holzlager": "logside.jpg",
    "laternenmast": "lamp.jpg",
    "ruderboot": "bow.jpg",
    "steg": "jetty.mp4",
    "veranda_modul": "porch.jpg",
    "vogelhaus": "bird.jpg",
    "waescheleine": "../material-review/laundry-000.png",
    "wegweiser": "../material-review/sign-000.png",
    "zaun": "joint-000.png",
    "zaun_pfosten": "end-000.png",
}


def table(path):
    with path.open(encoding="utf-8-sig") as src:
        yield from csv.DictReader(src, delimiter="\t")


def key(row):
    return row["GLB"], row["material"]


def review(row, projection, sites):
    source, material = key(row)
    stem = source.removeprefix("art/claude-cozy/")
    if stem == source:
        raise ValueError(f"Unknown source {source}")
    base, lod = re.fullmatch(r"(.+)_lod([012])\.glb", stem).groups()
    model = Path(base.removesuffix("_frost")).name
    action, placement = "behalten", "unverändert"
    if base.startswith("nature/"):
        site = sites[base.removeprefix("nature/"), lod]
        ref = f"nature-{lod}.jpg#{site}"
        if model in ("grass_a", "coastal_reed"):
            placement = "Bodenneigung auf der Kugel"
    elif base.startswith("villages/details/"):
        ref = VILLAGE[model]
        if model == "hackklotz" and lod == "1":
            ref = "chop.jpg"
        if model == "holzlager" and lod == "1":
            ref = "logend.jpg"
        if model == "handkarren" and lod == "1":
            ref = "current-wagon.jpg"
        if model == "steg":
            placement = "2-m-Anschluss und Seilenden"
        elif model == "zaun_pfosten":
            placement = "Zaunende und Stegleinen"
    elif base.startswith(("villages/haeuser/", "villages/nebengebaeude/")):
        ref = {"scheune": "scheune-000.png", "huette_ausguck": "tower-000.png"}.get(
            model, "village-000.png")
    elif base.startswith("infrastructure/"):
        ref = "../material-review/service.mp4"
        if model == "helper":
            ref = "current-seat.jpg"
            placement = "Sitzkontakt"
    else:
        raise ValueError(f"Unreviewed family {source}")

    if material == "collider_hidden":
        if row["alpha"] != "BLEND" or float(row["RGBA"].split(",")[-1]) != 0:
            raise ValueError("Unexpected visible homebase collider")
        action, ref, reason = "unsichtbar", "-", "Kollisionskörper mit Alpha null"
    elif model == "handkarren" and material == "Wood":
        action, reason = "Übergabe Claude", "Radkranzseite, vertikale Maserung ab 272/140, wheel.tsv"
    elif model == "handkarren" and material == "Holz2":
        reason = "Speichen längs gemasert, getrennt vom Radkranz, wheel.tsv"
    elif model == "ruderboot" and material in ("Cream", "Tank"):
        action, reason = "Übergabe Claude", "Anschluss von Abschlussleiste und Bug am ersten Spant"
    elif base.endswith("_frost"):
        reason = "Originale Frostauflage, Schmelzverlauf bei E251"
    elif row["source"] == "factor":
        reason = ("Originalfaktor, ohne UV-Textur" if float(row["rough"]) >= 0.24
                  else "Glanz am Visier des Helfers")
    elif projection:
        reason = ("Kein Treffer in fünf Außenansichten" if float(projection["max_pct"]) == 0
                  else "UV-Seitenverhältnis geprüft, Details in exposure-Tabellen")
    else:
        reason = "Originalmaps, UV und Tangenten geprüft"
    return action, reason, placement, ref


def build():
    present = {r["GLB"]: r for r in table(PROOF / "presence.tsv")
               if int(r["local_meshes"]) or int(r["globe_meshes"])}
    surfaces = {(r["GLB"], r["material"]): r
                for path in ("exposure.tsv", "exposure-global.tsv")
                for r in table(AUDIT / path) if r["selection"] == "UV>4"}
    sites = {(r["family"], r["lod"]): r["shot"] for r in table(PROOF / "pixels.tsv")}
    results = {}
    counts = Counter()
    for row in table(AUDIT / "materials.tsv"):
        source, material = key(row)
        if source not in present:
            continue
        if key(row) in results:
            raise ValueError(f"Duplicate group {key(row)}")
        p = present[source]
        for scene in ("local", "globe"):
            if p[scene + "_meshes"] != p[scene + "_candidates"]:
                raise ValueError(f"Missing camera evidence for {source}")
        lod = Path(source).stem[-1]
        view = "+".join(k for k in ("local", "globe") if int(p[k + "_meshes"]))
        projection = surfaces.get(key(row))
        if row["source"] == "maps":
            if (float(row["flat_pct"]) or row["tangent"] != "1" or
                    row["UVtriangles"] != row["triangles"] or row["maps"] == "-"):
                raise ValueError(f"Incomplete mapped group {key(row)}")
            if float(row["stretch4_pct"]) > 3 and not projection:
                raise ValueError(f"Missing UV exposure for {key(row)}")
        action, reason, placement, ref = review(row, projection, sites)
        if ref != "-" and not (PROOF / ref.split("#")[0]).is_file():
            raise ValueError(f"Missing family reference {ref}")
        exposure = projection["max_pct"] if projection else "-"
        results[key(row)] = (source, lod, material, view, row["source"], action, reason,
                             exposure, placement, ref)
        counts[source] += 1
    if counts != {s: int(p["groups"]) for s, p in present.items()} or not counts:
        raise ValueError("Check missing material decisions")
    if set(surfaces) - set(results):
        raise ValueError("Stale exposure entries")
    return results.values()


if __name__ == "__main__":
    decisions = build()
    with (AUDIT / "decisions.tsv").open("w", encoding="utf8", newline="") as file:
        out = csv.writer(file, delimiter="\t", lineterminator="\n")
        out.writerow(["GLB", "LOD", "material", "route", "source", "decision", "finding",
                      "max_silhouette_pct", "placement", "family_view"])
        out.writerows(decisions)
    print("Reviewed", len(decisions), "groups", dict(Counter(r[5] for r in decisions)))
