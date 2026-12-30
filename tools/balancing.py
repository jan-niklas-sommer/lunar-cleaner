"""Rechenhilfe für Playtests. Python 3.11+, keine zusätzlichen Pakete."""

import argparse
import json
import math
import sys
import struct
import tomllib
from pathlib import Path
from typing import NamedTuple

DATEI = Path(__file__).resolve().parents[1] / "assets" / "balancing.toml"


def leistung(werkzeug, projektile):
    if "projektil" in werkzeug:
        treffer = projektile[werkzeug["projektil"]]["flaeche_m2"]
        return treffer / werkzeug["intervall_s"]
    return werkzeug["m2_pro_s"]


def feldzahl(flaeche, ziel):
    """Wie PlanetGrid::new: Das Raster hat immer 10 n² + 2 Felder."""
    n = max(1, math.floor(math.sqrt(max(0, flaeche / ziel - 2) / 10) + 0.5))
    return 10 * n * n + 2


def fahrzeug_stufenpreis(fahrzeug, daten, pfad, aktuelle_stufe):
    """Gleicher Preis wie catalog::upgrade_price im echten Shop."""
    werte, anteile = {
        "breite": ("breite_m", "breite_preisanteil"),
        "tempo": ("tempo_m_pro_s", "tempo_preisanteil"),
    }[pfad]
    if not 0 <= aktuelle_stufe < len(daten["upgrades"][anteile]):
        return None
    stufen = fahrzeug[werte]
    if stufen[aktuelle_stufe + 1] == stufen[aktuelle_stufe]:
        return None
    return fahrzeug["preis"] * daten["upgrades"][anteile][aktuelle_stufe]


def ausbau(fahrzeug, daten):
    """Kosten beider Pfade. Wirkungslose Stufen sind nicht kaeuflich."""
    summe = 0
    for pfad in ("breite", "tempo"):
        for i in range(3):
            preis = fahrzeug_stufenpreis(fahrzeug, daten, pfad, i)
            if preis is not None:
                summe += preis
    return summe


# E113 reuses this exact public calculation for campaign price previews.
_CAMPAIGN_CURVES = {
    "forschung": ("thermodynamik", "geologie", "maschinenbau", "robotik", "plasmatechnologie"),
    "fahrzeuge": ("motor", "turbo", "tank", "anbau"),
}
_STATION_PRICE_KEYS = ("werkstatt_preis", "hangar_preis", "industrie_preis", "raumhafen_preis")


def kampagnen_kurvenpreis(kurve, aktuelle_stufe):
    if not 0 <= aktuelle_stufe < 3:
        return None
    preis = kurve["basis_preis"] * kurve["preisfaktoren"][aktuelle_stufe]
    return preis if math.isfinite(preis) and preis > 0 else None


def validate_campaign(k):
    """Mirror CampaignSettings::validate with matching keyed diagnostics."""
    def fail(key, why):
        raise ValueError(f"{key}: {why}")

    def fields(key, table, keys):
        if not isinstance(table, dict):
            fail(key, "Tabelle erwartet")
        for missing in sorted(set(keys) - table.keys()):
            fail(f"{key}.{missing}", "fehlt")
        for unknown in sorted(table.keys() - set(keys)):
            fail(f"{key}.{unknown}", "unbekannter Schluessel")

    def num(key, val):
        if isinstance(val, bool) or not isinstance(val, (float, int)) or not math.isfinite(val):
            fail(key, "endliche Zahl erwartet")
        return float(val)

    def positive(key, val):
        val = num(key, val)
        if val <= 0.0:
            fail(key, "muss positiv und endlich sein")
        return val

    def valid_id(key, val):
        if not isinstance(val, str) or not val or any(c not in "abcdefghijklmnopqrstuvwxyz0123456789_" for c in val):
            fail(key, "ungueltige stabile ID")

    def increasing(key, items, count):
        if not isinstance(items, list) or len(items) != count:
            fail(key, f"genau {count} Stufen erwartet")
        vals = [positive(f"{key}[{i}]", v) for i, v in enumerate(items)]
        for i in range(1, count):
            if vals[i] <= vals[i-1]:
                fail(f"{key}[{i}]", "jede Stufe muss groesser als die vorherige sein")

    fields("kampagne", k, ("profil_id", "forschung", "station", "fahrzeuge", "orbit", "folgeplaneten", "tag_nacht"))
    valid_id("kampagne.profil_id", k["profil_id"])
    for system, paths in _CAMPAIGN_CURVES.items():
        fields(f"kampagne.{system}", k[system], paths)
        for path in paths:
            curve = k[system][path]
            key = f"kampagne.{system}.{path}"
            fields(key, curve, ("basis_preis", "preisfaktoren", "wirkungsfaktoren"))
            positive(f"{key}.basis_preis", curve["basis_preis"])
            increasing(f"{key}.preisfaktoren", curve["preisfaktoren"], 3)
            increasing(f"{key}.wirkungsfaktoren", curve["wirkungsfaktoren"], 4)
            if curve["wirkungsfaktoren"][0] != 1.0:
                fail(f"{key}.wirkungsfaktoren[0]", "Basiswirkung muss 1 sein")
            for i in range(3):
                if kampagnen_kurvenpreis(curve, i) is None:
                    fail(f"{key}.preisfaktoren[{i}]", "berechneter Stufenpreis nicht endlich und positiv")
    station = k["station"]
    fields("kampagne.station", station, _STATION_PRICE_KEYS)
    previous = 0.0
    for key in _STATION_PRICE_KEYS:
        value = positive(f"kampagne.station.{key}", station[key])
        if value <= previous:
            fail(f"kampagne.station.{key}", "Ausbaustufen muessen teurer werden")
        previous = value
    orbit = k["orbit"]
    orbit_keys = ("laser_preis", "laser_aufladung_s", "mini_sonne_preis", "mini_sonne_laufzeit_s")
    fields("kampagne.orbit", orbit, orbit_keys)
    for key in orbit_keys:
        positive(f"kampagne.orbit.{key}", orbit[key])
    if orbit["mini_sonne_preis"] <= orbit["laser_preis"]:
        fail("kampagne.orbit.mini_sonne_preis", "muss den Laserpreis uebersteigen")
    day = k["tag_nacht"]
    fields("kampagne.tag_nacht", day, ("tageslaenge_s", "achsenneigung_grad", "startphase"))
    positive("kampagne.tag_nacht.tageslaenge_s", day["tageslaenge_s"])
    if not -90.0 <= num("kampagne.tag_nacht.achsenneigung_grad", day["achsenneigung_grad"]) <= 90.0:
        fail("kampagne.tag_nacht.achsenneigung_grad", "muss in [-90,90] liegen")
    if not 0.0 <= num("kampagne.tag_nacht.startphase", day["startphase"]) < 1.0:
        fail("kampagne.tag_nacht.startphase", "muss in [0,1) liegen")
    follow = k["folgeplaneten"]
    fields("kampagne.folgeplaneten", follow, ("prestige_faktor", "planeten"))
    if positive("kampagne.folgeplaneten.prestige_faktor", follow["prestige_faktor"]) < 1.0:
        fail("kampagne.folgeplaneten.prestige_faktor", "darf den Spielerfortschritt nicht reduzieren")
    worlds = follow["planeten"]
    if not isinstance(worlds, dict) or not worlds:
        fail("kampagne.folgeplaneten.planeten", "mindestens ein Folgeplanet notwendig")
    planet_keys = ("radius_m", "hex_ziel_m2", "schwerkraft_m_pro_s2", "mittlere_temperatur_k", "eisdicke_faktor")
    for id, planet in worlds.items():
        key = f"kampagne.folgeplaneten.planeten.{id}"
        valid_id(key, id)
        fields(key, planet, planet_keys)
        for field in planet_keys:
            positive(f"{key}.{field}", planet[field])
        try:
            # Rust's world radius is f32. Preserve the actual grid rounding
            # order from E232, not the higher-precision user input.
            r = struct.unpack("f", struct.pack("f", float(planet["radius_m"])))[0]
        except OverflowError:
            fail(f"{key}.radius_m", "nicht darstellbar als f32")
        positive(f"{key}.radius_m", r)
        area = 4.0 * math.pi * r * r
        wanted = area / float(planet["hex_ziel_m2"])
        if not math.isfinite(wanted) or feldzahl(area, planet["hex_ziel_m2"]) > 100_000:
            fail(f"{key}.hex_ziel_m2", "mehr als 100000 geodaetische Felder")



def validate_expedition(k, radius_m):
    """Independent mirror of ExpeditionSettings/E199 geometry validation.

    No actual world generation or reward simulation. Measured asset bounds
    are read from the same tracked E200 manifest, not guessed mesh sizes.
    """
    def fail(key, why):
        raise ValueError(f"{key}: {why}")

    def fields(key, table, keys):
        if not isinstance(table, dict):
            fail(key, "Tabelle erwartet")
        for missing in sorted(set(keys) - table.keys()):
            fail(f"{key}.{missing}", "fehlt")
        for unknown in sorted(table.keys() - set(keys)):
            fail(f"{key}.{unknown}", "unbekannter Schluessel")

    def num(key, val):
        if isinstance(val, bool) or not isinstance(val, (float, int)) or not math.isfinite(val):
            fail(key, "endliche Zahl erwartet")
        return float(val)

    def integer(key, val, lo, hi):
        if isinstance(val, bool) or not isinstance(val, int) or not lo <= val <= hi:
            fail(key, f"ganze Zahl in {lo}..{hi} erwartet")
        return val

    def positive(key, val):
        val = num(key, val)
        if val <= 0.0:
            fail(key, "muss positiv und endlich sein")
        return val

    radius = positive("welt.radius_m", radius_m)
    fields("expedition", k, ("discovery", "achievements"))
    d = k["discovery"]
    fields("expedition.discovery", d, ("family", "min_gap_m", "attempts_per_family"))
    gap = num("expedition.discovery.min_gap_m", d["min_gap_m"])
    if gap < 0.0:
        fail("expedition.discovery.min_gap_m", "muss nichtnegativ sein")
    integer("expedition.discovery.attempts_per_family", d["attempts_per_family"], 1, 65536)
    names = {"Fossil": "fossil", "Dinosaur": "dinosaur", "GiantCreature": "giant_creature", "Treasure": "treasure", "Wreck": "wreck", "ResearchStation": "research_station", "AlienTechnology": "alien_technology"}
    manifest_path = DATEI.parent / "studio/discoveries/manifest.json"
    with manifest_path.open("r", encoding="utf-8") as source:
        bounds = {r["family"]: r for r in json.load(source)["models"]}
    if set(bounds) != set(names.values()):
        fail("expedition.discovery.family", "E200 Modell-Manifest ist unvollstaendig")
    if not isinstance(d["family"], list) or len(d["family"]) != len(names):
        fail("expedition.discovery.family", "genau sieben Fundfamilien erwartet")
    expected = ("family", "count", "footprint_radius_m", "model_height_m", "burial_cover_m", "outline_cover_m", "biomes", "min_biome_weight", "max_slope_deg", "bed_tolerance_m", "dry_bed", "scanner_min_level")
    seen = set()
    count = 0
    for i, f in enumerate(d["family"]):
        key = f"expedition.discovery.family[{i}]"
        fields(key, f, expected)
        family = f["family"]
        if not isinstance(family, str) or family not in names or family in seen:
            fail(f"{key}.family", "unbekannte oder doppelte stabile Fundfamilie")
        seen.add(family)
        count += integer(f"{key}.count", f["count"], 1, 65535)
        for name in ("footprint_radius_m", "model_height_m", "burial_cover_m", "outline_cover_m", "bed_tolerance_m"):
            v = positive(f"{key}.{name}", f[name])
            if v >= radius * 0.25:
                fail(f"{key}.{name}", "ausserhalb tatsaechlicher Radiusgrenze")
        for name in ("footprint_radius_m", "model_height_m"):
            if float(f[name]) != float(bounds[names[family]][name]):
                fail(f"{key}.{name}", "muss der gemessenen E200-Huelle entsprechen")
        if f["footprint_radius_m"] + f["model_height_m"] + gap >= radius * 0.25:
            fail(f"{key}.footprint_radius_m", "Modellhuelle plus Mindestabstand ueberschreitet Radiusgrenze")
        if not isinstance(f["biomes"], list) or len(f["biomes"]) != 6 or any(type(v) is not bool for v in f["biomes"]) or not any(f["biomes"]):
            fail(f"{key}.biomes", "sechs Bool-Werte, mindestens ein erlaubtes Biom erwartet")
        if not 0.0 <= num(f"{key}.min_biome_weight", f["min_biome_weight"]) <= 1.0:
            fail(f"{key}.min_biome_weight", "muss in 0..1 liegen")
        if not 0.0 <= num(f"{key}.max_slope_deg", f["max_slope_deg"]) <= 90.0:
            fail(f"{key}.max_slope_deg", "muss in 0..90 liegen")
        if type(f["dry_bed"]) is not bool:
            fail(f"{key}.dry_bed", "Bool erwartet")
        integer(f"{key}.scanner_min_level", f["scanner_min_level"], 1, 5)
    if count > 2048:
        fail("expedition.discovery.family", "zu viele Fundstellen (maximal 2048)")
    a = k["achievements"]
    fields("expedition.achievements", a, ("mundgeruch_direct_m3", "final_max_covered_m2"))
    for key in ("mundgeruch_direct_m3", "final_max_covered_m2"):
        positive(f"expedition.achievements.{key}", a[key])
    return count

def kampagnen_preise(daten):
    """Stable E113 quote keys; exact floats (no display rounding)."""
    if "kampagne" not in daten:
        raise ValueError("kampagne: fehlt; Kampagnenprofil angeben")
    k = daten["kampagne"]
    validate_campaign(k)
    out = {}
    for system, paths in _CAMPAIGN_CURVES.items():
        for path in paths:
            for i in range(3):
                out[f"kampagne.{system}.{path}[{i+1}]"] = kampagnen_kurvenpreis(k[system][path], i)
    for i, key in enumerate(_STATION_PRICE_KEYS, 1):
        out[f"kampagne.station[{i}]"] = float(k["station"][key])
    for key in ("laser_preis", "mini_sonne_preis"):
        out[f"kampagne.orbit.{key}"] = float(k["orbit"][key])
    for key, vehicle in daten["fahrzeuge"].items():
        for path in ("breite", "tempo"):
            for i in range(3):
                preis = fahrzeug_stufenpreis(vehicle, daten, path, i)
                if preis is not None:
                    out[f"upgrades.{key}.{path}[{i+1}]"] = preis
    return dict(sorted(out.items()))


def weltzahlen(daten, radius=None, ziel=None):
    """Geometrie und Folgen unveränderter Wirtschaft; keine empirische Spielzeit."""
    welt, geld = daten["welt"], daten["wirtschaft"]
    radius = welt["radius_m"] if radius is None else radius
    ziel = welt["hex_ziel_m2"] if ziel is None else ziel
    if not (math.isfinite(radius) and radius > 0):
        raise ValueError("welt.radius_m muss positiv und endlich sein")
    if not (math.isfinite(ziel) and ziel > 0):
        raise ValueError("welt.hex_ziel_m2 muss positiv und endlich sein")
    flaeche = 4 * math.pi * radius ** 2
    anzahl = feldzahl(flaeche, ziel)
    if anzahl > 100_000:
        raise ValueError(f"welt.hex_ziel_m2 ergibt {anzahl} Felder; höchstens 100.000")
    letztes = geld["bonus_grundwert"] + (anzahl - 1) * geld["bonus_anstieg"]
    bonussumme = anzahl * (geld["bonus_grundwert"] + letztes) / 2
    gas = 1 + (anzahl - 1) * welt["gasfeld_chance_pro_hex"]
    direkt = flaeche * welt["abschluss_prozent"] / 100
    flaechenlohn = (flaeche if geld["restflaeche_bezahlen"] else direkt) * geld["geld_pro_m2"]
    max_vehicle = max(
        (breite * tempo, name)
        for name, f in daten["fahrzeuge"].items()
        for breite, tempo in zip(f["breite_m"], f["tempo_m_pro_s"], strict=True)
    )
    return dict(radius=radius, ziel=ziel, flaeche=flaeche, anzahl=anzahl,
                mittel=flaeche / anzahl, letztes=letztes, bonussumme=bonussumme,
                gas=gas, gasdichte=gas / flaeche * 1e6,
                direkt=direkt, flaechenlohn=flaechenlohn,
                max_vehicle=max_vehicle,
                ideal_h=direkt / max_vehicle[0] / 3600 if max_vehicle[0] > 0 else math.inf)


def weltvergleich(daten):
    # E90-Referenzfälle, ausdrücklich kein Laufzeit-Multiplikator.
    print("\nE90 Geometrievergleich (gleiche Wirtschaft, Werte unabhängig)")
    print(f"{'Variante':22} {'R [m]':>7} {'Ziel [m²]':>11} {'km²':>10} {'Hex':>8} {'Mittel m²':>12} {'Bonus ges.':>15} {'Gas/km²':>10} {'Ideal h':>9}")
    for name, radius, ziel in [
        ("Bisher", 1000, 20000),
        ("Nur Radius x2", 2000, 20000),
        ("Nur halbes Ziel", 1000, 10000),
        ("Neuer Standard", 2000, 10000),
    ]:
        w = weltzahlen(daten, radius, ziel)
        print(f"{name:22} {radius:7g} {ziel:11g} {w['flaeche']/1e6:10.3f} {w['anzahl']:8d} {w['mittel']:12.1f} {w['bonussumme']:15.0f} {w['gasdichte']:10.2f} {w['ideal_h']:9.2f}")


def schichtbericht(daten):
    """E93: reine Rechenprobe zentraler Werte, keine Welt-/Spielzeitmessung."""
    schichten = daten.get("eisschichten")
    if schichten is None:
        print("\nKein E93-Profil: alte Konfiguration bleibt im Flächenmodus.")
        return
    material = schichten["materialien"]
    ids = {"schnee", "eis", "gletschereis", "blaueis", "schwarzeis",
           "kristalleis", "uralt_eis", "alien_eis"}
    if set(material) != ids:
        raise ValueError("eisschichten.materialien: genau acht stabile Material-IDs benötigt")
    for name, m in material.items():
        w = m["verteilungsgewicht"]
        if not (math.isfinite(w) and 0 <= w <= 1):
            raise ValueError(f"eisschichten.materialien.{name}.verteilungsgewicht außerhalb 0..1")
    gewichte = sum(m["verteilungsgewicht"] for m in material.values())
    if not math.isclose(gewichte, 1.0, rel_tol=0.0, abs_tol=1e-6):
        raise ValueError(f"eisschichten.materialien.verteilungsgewicht: Summe {gewichte:g} statt 1")
    print(f"\nE93 Volumenprofil, Generator {schichten['generator_version']} (Rechenprobe)")
    print(f"Lokaler Automatikrest: {'bezahlt' if schichten['rest_bezahlen'] else 'unbezahlt'}, "
          f"maximal {schichten['rest_basis_erloes_pro_m3']:g} Geld/m³ (zusätzlich begrenzt auf Materialtarif).")
    print(f"{'Material-ID':16} {'Gewicht':>8} {'Min m':>8} {'Max m':>8} {'SWE/m³':>9} {'Geld/m³':>10}")
    for name, m in material.items():
        print(f"{name:16} {m['verteilungsgewicht']:8.3f} {m['dicke_min_m']:8.3f} {m['dicke_max_m']:8.3f} "
              f"{m['waerme_pro_m3']:9.2f} {m['erloes_pro_m3']:10.2f}")

    for key in ("start", "tiefgletscher"):
        total_mm = 0
        waerme = 0.0
        erloes = 0.0
        print(f"\n{key}: pro 1 m² Referenzfläche, oben nach unten")
        for lage in schichten[key]:
            name = lage["material"]
            m = material[name]
            dicke = lage["dicke_m"]
            if not (math.isfinite(dicke) and dicke >= .001 and m["dicke_min_m"] <= dicke <= m["dicke_max_m"]):
                raise ValueError(f"eisschichten.{key}: Dicke {name} außerhalb des gültigen Bereichs")
            # Wie LayerSpec::depth_mm: jede positive Schicht einmal in mm
            # runden. Python round() rundet Halbwerte anders als Rust.
            mm = math.floor(dicke * 1000 + .5)
            total_mm += mm
            volumen = mm / 1000
            waerme += volumen * m["waerme_pro_m3"]
            erloes += volumen * m["erloes_pro_m3"]
            print(f"  {name:16} {mm:>6} mm")
        print(f"  Gesamt {total_mm} mm = {total_mm / 1000:g} m³, "
              f"Materialwärme {waerme:.4f} SWE, direkter Vollabtrag {erloes:.4f} Geld")

    t = schichten["thermal"]
    atem = daten["werkzeuge"]["atem"]
    referenz = material[t["referenzmaterial"]]
    schnee = material["schnee"]
    atem_swe = waermerate("atem", atem, daten["projektile"],
                          t["handwerkzeug_tiefe_m"]["atem"] * referenz["waerme_pro_m3"])
    geld_s = atem_swe * wirkungsgrad(schnee, "atem") / schnee["waerme_pro_m3"] * schnee["erloes_pro_m3"]
    startrest = daten["wirtschaft"]["startgeld"] - atem["preis"]
    naechster_preis = daten["werkzeuge"]["feuerstock"]["preis"]
    sekunden = max(0.0, naechster_preis - startrest) / geld_s if geld_s > 0 else math.inf
    print(f"\nAtem auf frischem Schnee: {atem_swe:.6f} SWE/s, ideal {geld_s:.4f} Geld/s, "
          f"erster Feuerstein-Kauf nach {sekunden:.1f} s solo / {sekunden / 2:.1f} s zu zweit.")
    print("Nur Vorschau auf unberührtem Material ohne Laufwege, Überlappungen, Quantisierungsreste, Bonus oder tatsächlichen Weltgenerator.")


def rund_positiv(wert):
    """Wie f64::round für nichtnegative Zahlen, auch direkt unter Halbwerten."""
    ganz = math.floor(wert)
    return ganz + (wert - ganz >= 0.5)


def waermerate(key, tool, projektile, swe_pro_m2):
    """E100 rundet pro Impuls/Geschoss, bei Dauerwerkzeugen pro Sekunde."""
    intervall = tool.get("intervall_s", 1.0)
    if not (math.isfinite(intervall) and intervall > 0):
        raise ValueError(f"Wärmeangebot {key}: ungültiges Intervall")
    nominal = (projektile[tool["projektil"]]["flaeche_m2"] if "projektil" in tool
               else tool["m2_pro_s"] * intervall)
    mikro = nominal * swe_pro_m2 * 1_000_000  # E100-Protokoll, keine Preis-/Tuningkonstante.
    if not (math.isfinite(mikro) and 0 <= mikro < 2**64) or rund_positiv(mikro) == 0:
        raise ValueError(f"Wärmeangebot {key}: außerhalb des Mikro-SWE-Rasters")
    return rund_positiv(mikro) / 1_000_000 / intervall


def wirkungsgrad(material, familie):
    """Dasselbe E97-Effizienzraster wie ThermalRules::from_profile."""
    eta = material["effizienz"][familie]
    if not (math.isfinite(eta) and 0 <= eta <= 1):
        raise ValueError(f"Effizienz {familie}: außerhalb 0..1")
    mikro = rund_positiv(eta * 1_000_000)
    if eta > 0 and mikro == 0:
        raise ValueError(f"Effizienz {familie}: außerhalb des Wärmerasters")
    return mikro / 1_000_000


def volumen_waermeraten(daten):
    """E100 Nennflächenleistung × Referenztiefe × Referenzwärmebedarf.
    Reine Rechenvorschau; tatsächliche E97-Zellmengen kommen aus Rust.
    """
    strata = daten["eisschichten"]
    thermal = strata["thermal"]
    referenz = strata["materialien"][thermal["referenzmaterial"]]["waerme_pro_m3"]
    hand_familie = {
        "atem": "atem", "feuerstock": "funke",
        "feuerzeug": "flamme", "sturmfeuerzeug": "flamme",
        "bunsenbrenner": "flamme", "unkrautbrenner": "flamme",
        "doppel_unkrautbrenner": "flamme", "flammenwerfer": "flamme",
        "grosser_flammenwerfer": "flamme", "lava_gun": "lava",
    }
    projektil_familie = {"lava": "lava", "plasma": "plasma", "plasmaball": "plasma"}
    profile = {}
    for key, tool in daten["werkzeuge"].items():
        if "projektil" in tool:
            projektil = tool["projektil"]
            familie = projektil_familie[projektil]
            tiefe = thermal["projektil_tiefe_m"][projektil]
        else:
            familie = hand_familie[key]
            tiefe = thermal["handwerkzeug_tiefe_m"][key]
        profile[key] = (familie, waermerate(key, tool, daten["projektile"], tiefe * referenz))
    return profile


class Saeulenbilanz(NamedTuple):
    gesamt_geld: float
    gesamt_m3: float
    erreichbar_swe: float
    erreichbar_geld: float
    erreichbar_m3: float
    sperre: str | None

    def vollrate(self, swe_s):
        """Geld/min für ganze Säulen; hinter der ersten Sperre nicht erreichbar."""
        if self.sperre is not None:
            return None
        return 60 * swe_s * self.gesamt_geld / self.erreichbar_swe


def saeulenarbeit(lagen, material, familie):
    """Inventar vs. von oben abtragbares Präfix einer idealen 1-m²-Säule."""
    geld = volumen = swe = praefix_geld = praefix_m3 = 0.0
    sperre = None
    for lage in lagen:
        name = lage["material"]
        m = material[name]
        v = rund_positiv(lage["dicke_m"] * 1000) / 1000
        volumen += v
        erloes = v * m["erloes_pro_m3"]
        geld += erloes
        if sperre is None:
            eta = wirkungsgrad(m, familie)
            if eta == 0:
                sperre = name
            else:
                swe += v * m["waerme_pro_m3"] / eta
                praefix_geld += erloes
                praefix_m3 += v
    return Saeulenbilanz(geld, volumen, swe, praefix_geld, praefix_m3, sperre)


def volumen_balance(daten):
    """E111 Zahlen aus zentralen Werten, strikt getrennt von gemessenen
    Rust-Simulationstests. Keine Weltgenerator-Prognose als Messwert ausgeben.
    """
    strata = daten.get("eisschichten")
    if strata is None:
        raise ValueError("--volumen-balance benötigt eisschichten")
    material = strata["materialien"]
    profile = volumen_waermeraten(daten)
    # E93 IDs; nicht lexikografisch umsortieren.
    ids = ("schnee", "eis", "gletschereis", "blaueis", "schwarzeis",
           "kristalleis", "uralt_eis", "alien_eis")
    reihe = sorted(daten["werkzeuge"].items(), key=lambda p: p[1]["preis"])
    print("\nE111 Volumen-Vorschau (ideal, keine Messzeit)")
    print("Geometrische Nennleistung, echte E100-Wärmeprofile; homogenes frisches Material ohne Überlappung.")
    print(f"{'Werkzeug':23} {'SWE/s':>10} " + " ".join(f"{name[:5]:>8}" for name in ids))
    print("Spalten: ideale m³/min je Sorte; 0 = Familie wirkt nicht.")
    for key, _ in reihe:
        familie, swe_s = profile[key]
        mengen = [
            60.0 * swe_s * wirkungsgrad(material[name], familie) / material[name]["waerme_pro_m3"]
            for name in ids
        ]
        print(f"{key:23} {swe_s:10.4f} " + " ".join(f"{v:8.3g}" for v in mengen))

    print("\nErstzugang / stärkere Spezialisierung (E100 + E93, keine Freischaltung angenommen)")
    for name in ids:
        m = material[name]
        erreichbar = [(key, tool) for key, tool in reihe if wirkungsgrad(m, profile[key][0]) > 0]
        if not erreichbar:
            raise ValueError(f"Material {name} hat kein wirksames Handwerkzeug")
        billig, preis = erreichbar[0][0], erreichbar[0][1]["preis"]
        fertig = max(erreichbar, key=lambda p: profile[p[0]][1] * wirkungsgrad(m, profile[p[0]][0]))[0]
        print(f"{name:16} {billig:22} ab {preis:9.2f}; höchste ideale Rate: {fertig}")

    print("\nIdeale direkte Einnahme je Minute über eine vollständige Beispielsäule:")
    print("Kaufzeiten nur bei wiederholtem direktem Vollabtrag der Startspezifikation ab leerem Konto;"
          " Duo mit zwei getrennten Zielen, ohne Wege, Feldbonus oder Automatikrest.")
    print(f"{'Werkzeug':23} {'Start/min':>11} {'Tief/min':>11} {'Nächster Kauf solo [min]':>25} {'Team [min]':>11}")
    sperren = {}
    for idx, (key, tool) in enumerate(reihe):
        familie, swe_s = profile[key]
        start = saeulenarbeit(strata["start"], material, familie)
        tief = saeulenarbeit(strata["tiefgletscher"], material, familie)
        start_rate, tief_rate = start.vollrate(swe_s), tief.vollrate(swe_s)
        for ort, bilanz in (("Start", start), ("Tiefgletscher", tief)):
            if bilanz.sperre is not None:
                sperren[(ort, familie)] = bilanz
        zeit = "-"
        team = "-"
        if idx + 1 < len(reihe):
            next_price = reihe[idx + 1][1]["preis"]
            # Start jeder Stufe mit leerem Konto nach vorherigem Kauf;
            # weder Differenzpreis noch hypothetische Boni anrechnen.
            if start_rate is not None and start_rate > 0:
                minutes = next_price / start_rate
                zeit, team = f"{minutes:.2f}", f"{minutes / 2:.2f}"
            else:
                zeit = team = "blockiert"
        raten = ["gesperrt" if rate is None else f"{rate:.2f}" for rate in (start_rate, tief_rate)]
        print(f"{key:23} {raten[0]:>11} {raten[1]:>11} {zeit:>25} {team:>11}")
    for (ort, familie), b in sperren.items():
        print(f"{ort}/{familie}: Vollabtrag gesperrt bei {b.sperre}; davor "
              f"{b.erreichbar_m3:g} m³, {b.erreichbar_geld:g} Geld je m² direkt erreichbar "
              "(eine Beispielsäule ohne Feldautomatik, keine Dauerrate/Spielzeit).")

    print("\nVerteilung und Bonusgrenzen")
    print("Generator-Gewichte sind Eingaben, NICHT gemessene Volumenanteile des Planeten.")
    for name in ids:
        m = material[name]
        auto_tarif = min(m["erloes_pro_m3"], strata["rest_basis_erloes_pro_m3"]) if strata["rest_bezahlen"] else 0.0
        print(f"{name:16} Gewicht {m['verteilungsgewicht']:6.3f}, direkt {m['erloes_pro_m3']:8.2f}/m³, auto höchstens {auto_tarif:8.2f}/m³")
    start = saeulenarbeit(strata["start"], material, "flamme")
    tief = saeulenarbeit(strata["tiefgletscher"], material, "plasma")
    # E97 prüft den Abschluss in ppm statt gegen die ungerundete Prozentzahl.
    finish_ppm = rund_positiv(daten["welt"]["abschluss_prozent"] / 100.0 * 1_000_000)
    if not 1 <= finish_ppm <= 1_000_000:
        raise ValueError("welt.abschluss_prozent außerhalb des Volumenrasters")
    rest_anteil = (1_000_000 - finish_ppm) / 1_000_000
    # Compare actual mean area (E90 raster) and explicit small test world.
    for title, w in [("Konfiguration", weltzahlen(daten)), ("Kleinprobe", weltzahlen(daten, 12.0, 100.0))]:
        for label, per_area_g, per_area_v in [
            ("Start", start.gesamt_geld, start.gesamt_m3),
            ("Tiefgletscher", tief.gesamt_geld, tief.gesamt_m3),
        ]:
            max_auto = rest_anteil*per_area_v*w["mittel"]*strata["rest_basis_erloes_pro_m3"] if strata["rest_bezahlen"] else 0.0
            direct_all = per_area_g*w["mittel"]
            bonus_first = daten["wirtschaft"]["bonus_grundwert"]
            bonus_last = w["letztes"]
            # The actual unearned direct tariff depends on which 2% material
            # remains. Do not mix the cap with a fictitious actual payout.
            print(f"{title} {label}: hypothetisches mittleres Feld {w['mittel']:.1f} m², "
                  f"Vollabtrag direkt {direct_all:.2f}, Automatikrest höchstens {max_auto:.2f}; "
                  f"Bonus erster/letzter {bonus_first:.2f}/{bonus_last:.2f} "
                  f"(bei reinem Vollabtrag {bonus_first/(direct_all+bonus_first):.1%}/{bonus_last/(direct_all+bonus_last):.1%} Anteil).")
    print("Gemessenen Erstkauf, Seed-Mix, echten Restabschluss und Host/Gast-Gleichheit separat im Rust E111-Protokoll nachsehen.")

def waldgesten(daten):
    """Gleiche endliche Zeitfenster und Raycast-Grenzen wie im Wald-Adapter."""
    werte = daten.get("waldgesten")
    if not isinstance(werte, dict):
        raise ValueError("[waldgesten] fehlt oder ist keine Tabelle")
    bewegung = daten.get("bewegung")
    reichweite = bewegung.get("interaktion_m") if isinstance(bewegung, dict) else None
    if type(reichweite) not in (int, float) or not math.isfinite(reichweite) or reichweite <= 0:
        raise ValueError("bewegung.interaktion_m muss endlich und positiv sein")
    zeiten = ("einladung_s", "winken_s", "abklatschen_s", "jubel_s", "zeigen_s",
              "markierung_s", "hinweis_s", "anlass_s", "pause_s")
    grenzen = {key: (1/30, 600) for key in zeiten}
    grenzen.update(zielweite_m=(0, 60), bewegung_m=(0, 0.05))
    for key in sorted(werte.keys() - grenzen.keys()):
        raise ValueError(f"waldgesten.{key} ist unbekannt")
    for key, (unten, oben) in grenzen.items():
        wert = werte.get(key)
        if (type(wert) not in (int, float) or not math.isfinite(wert)
                or not (wert > 0 and unten <= wert <= oben)):
            raise ValueError(f"waldgesten.{key} muss positiv zwischen {unten:g} und {oben:g} liegen")
    return {key: math.ceil(werte[key] * 30) for key in zeiten}


def eishaut_uebergaenge(profil):
    """Gleiche Schlüssel, f32-Grenzen und Blenden wie in IceSettings::validate."""
    if not isinstance(profil, dict):
        raise ValueError("[eishaut] fehlt oder ist keine Tabelle")
    dicke = ("baum_m", "fels_m", "haus_m")
    stufen = ("nah_m", "blende_m")
    keys = {*dicke, *stufen, "schmelze_s", "deckkraft", "rauheit", "kristalle"}
    for key in sorted(keys - profil.keys()):
        raise ValueError(f"eishaut.{key} fehlt")
    for key in sorted(profil.keys() - keys):
        raise ValueError(f"eishaut.{key} ist unbekannt")

    def f32(key, value):
        if type(value) not in (int, float):
            raise ValueError(f"eishaut.{key} muss eine Zahl sein")
        try:
            result = struct.unpack("f", struct.pack("f", value))[0]
        except (OverflowError, struct.error) as error:
            raise ValueError(f"eishaut.{key} ist als f32 nicht darstellbar") from error
        if not math.isfinite(result):
            raise ValueError(f"eishaut.{key} muss endlich sein")
        return result

    for key in dicke:
        if not 0 < f32(key, profil[key]) <= f32(key, 0.1):
            raise ValueError(f"eishaut.{key} muss über 0 und höchstens 0,1 m sein")
    if f32("schmelze_s", profil["schmelze_s"]) <= 0:
        raise ValueError("eishaut.schmelze_s muss positiv sein")
    if not 0 < f32("deckkraft", profil["deckkraft"]) < 1:
        raise ValueError("eishaut.deckkraft muss über 0 und unter 1 liegen")
    for key in ("rauheit", "kristalle"):
        if not 0 <= f32(key, profil[key]) <= 1:
            raise ValueError(f"eishaut.{key} muss zwischen 0 und 1 liegen")
    for key in stufen:
        if not isinstance(profil[key], list) or len(profil[key]) != 3:
            raise ValueError(f"eishaut.{key} braucht Werte für Low, Medium und High")
    baender = []
    for i, wert in enumerate(profil["nah_m"]):
        nah = f32(f"nah_m[{i}]", wert)
        if not 0 < nah < 45:
            raise ValueError(f"eishaut.nah_m[{i}] muss über 0 und unter 45 m liegen")
        key = f"blende_m[{i}]"
        ende = f32(key, nah + f32(key, profil["blende_m"][i]))
        if not nah < ende <= 45:
            raise ValueError(f"eishaut.{key} muss eishaut.nah_m[{i}] auf höchstens 45 m verlängern")
        baender.append((nah, ende))
    return baender


def bericht_eishaut(profil, baender):
    print("Maximale Eisdicke je Meter Modellmaß")
    print(f"Baum {1000 * profil['baum_m']:g} mm, Fels {1000 * profil['fels_m']:g} mm, "
          f"Haus {1000 * profil['haus_m']:g} mm")
    print(f"Sichtbarer Rückzug {profil['schmelze_s']:g} s, Deckkraft {profil['deckkraft']:.1%}, "
          f"Rauheit {profil['rauheit']:g}, Kristallstärke {profil['kristalle']:.1%}")
    for stufe, (nah, ende) in zip(("Low", "Medium", "High"), baender, strict=True):
        print(f"{stufe:6}  Überblendung ab {nah:g} m, nur Dithering ab {ende:g} m")


def bericht(daten):
    welt, geld = daten["welt"], daten["wirtschaft"]
    w = weltzahlen(daten)
    print(f"Planet mit {w['flaeche'] / 1e6:.3f} km² und {w['anzahl']} Feldern")
    print(f"Radius {w['radius']:g} m; Zielfeld {w['ziel']:g} m²; tatsächlicher Mittelwert {w['mittel']:.2f} m²")
    print(f"Abschluss bei {welt['abschluss_prozent']:g} %, erster Bonus "
          f"{geld['bonus_grundwert']:g}, letzter Bonus {w['letztes']:g}")
    print(f"Gesamtbonus aller Felder {w['bonussumme']:.0f}; Flächenlohn vollständig {w['flaechenlohn']:.0f} (ohne Ausgaben)")
    print(f"Gasquellen Erwartungswert inkl. Startquelle {w['gas']:.2f}, Dichte {w['gasdichte']:.2f}/km² (tatsächlicher Seed streut)")
    rate, kind = w["max_vehicle"]
    print(f"Ideale reine Schmelz-Untergrenze mit 1x {kind} voll ausgebaut ({rate:g} m²/s): {w['ideal_h']:.2f} h; 2 gleiche: {w['ideal_h']/2:.2f} h.")
    print("Nur theoretische Untergrenze ab vorhandener Maschine: kein Kauf, Rangieren, Versorgung, Überlappung, Pausen oder Spielzeitmessung.")

    tools = daten["werkzeuge"]
    atem = tools["atem"]
    fleck = atem["m2_pro_s"] * atem["intervall_s"]
    rest = geld["startgeld"] - atem["preis"]
    if rest < 0:
        raise ValueError("Das Startgeld reicht nicht für den Atem.")

    print("\nZeit zum nächsten Werkzeug auf frischem Eis, ohne Boni oder Umwege")
    print(f"{'Aktuelles Werkzeug':24} {'Preis':>10} {'m²/s':>9} {'Solo':>10} {'Zu zweit':>10}")
    reihe = sorted(tools.items(), key=lambda eintrag: eintrag[1]["preis"])
    for i, (name, werkzeug) in enumerate(reihe):
        tempo = leistung(werkzeug, daten["projektile"])
        zeiten = ""
        if i + 1 < len(reihe):
            preis = reihe[i + 1][1]["preis"]
            sekunden = max(0, preis - rest) / (tempo * geld["geld_pro_m2"])
            rest = max(0, rest - preis)
            zeiten = f" {sekunden:9.1f}s {sekunden / 2:9.1f}s"
        print(f"{name:24} {werkzeug['preis']:10.2f} {tempo:9.2f}{zeiten}")

    print("\nFahrzeuge mit gleicher Stufe für Breite und Tempo, auf frischem Eis")
    for name, fahrzeug in daten["fahrzeuge"].items():
        bahnen = zip(fahrzeug["breite_m"], fahrzeug["tempo_m_pro_s"], strict=True)
        werte = [breite * tempo for breite, tempo in bahnen]
        if any(werte):
            stufen = " / ".join(f"{wert:g}" for wert in werte)
            print(f"{name:14} {stufen} m²/s  (max. {werte[-1] / fleck:g} Atemzüge/s)")
    print("\nKosten für Kauf und vollen Ausbau")
    for name, fahrzeug in daten["fahrzeuge"].items():
        preis = fahrzeug["preis"]
        print(f"{name:14} {preis:10.0f} + {ausbau(fahrzeug, daten):.0f}")

    print("\nRoboter auf frischem Eis")
    for name, roboter in daten["automatisierung"].items():
        if "breite_m" in roboter:
            print(f"{name:18} {roboter['breite_m'] * roboter['tempo_m_pro_s']:g} m²/s")


if __name__ == "__main__":
    if sys.platform == "win32" and not sys.stdout.isatty():
        sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="Playtest-Werte aus balancing.toml; Varianten ohne Dateiänderung")
    parser.add_argument("--radius-m", type=float, help="Nur für Bericht: Radius überschreiben")
    parser.add_argument("--hex-ziel-m2", type=float, help="Nur für Bericht: Zielfeldfläche überschreiben")
    parser.add_argument("--weltvergleich", action="store_true", help="Vier E90-Referenzfälle zusätzlich zeigen")
    parser.add_argument("--eishaut", action="store_true", help="Eisdicke, Materialwerte und Übergänge der drei Grafikstufen")
    parser.add_argument("--waldgesten", action="store_true", help="Zeitfenster für Gesten und Markierungen bei 30 Hz")
    fleet = parser.add_argument_group("Waldflotte · Modellannahmen für eine Fahrt ab Station")
    fleet.add_argument("--waldflotte", action="store_true", help="E275 Transport, gemeinsame Front- und Dachleistung, Zeit- und Energievergleich")
    fleet.add_argument("--anfahrt-m", type=float, default=200.0, help="Strecke je Richtung in m")
    fleet.add_argument("--einsatz-s", type=float, default=90.0, help="Fahrzeit im Arbeitsgebiet in s")
    fleet.add_argument("--altanteil", type=float, default=0.1, help="Anteil schon freier Fläche, 0 bis 1")
    fleet.add_argument("--ueberlappung", type=float, default=0.25, help="Gemeinsamer Spurbereich im Duo, 0 bis 1")
    fleet.add_argument("--manuell-anteil", type=float, default=0.8, help="Anteil der Zeit mit gedrücktem Auslöser")
    fleet.add_argument("--rest-m2", type=float, help="Verbleibender Schnee für einen abschließenden Einsatz")
    parser.add_argument("--schichten", action="store_true", help="E93-Material- und Beispielsäulen-Rechnung statt Flächenreport")
    parser.add_argument("--volumen-balance", action="store_true", help="E111 ideale Wärme-, Material-, Kauf- und Bonusgrenzen")
    parser.add_argument("--datei", type=Path, default=DATEI, help="Alternative TOML nur für Vorschau (Spielwerte unverändert)")
    parser.add_argument("--kampagne-profil", type=Path, help="Explizites alternatives Kampagnenfragment fuer neue Runden; keine Aenderung an Spielwerten")
    parser.add_argument("--kampagne-preise", action="store_true", help="Exakte Kampagnen- und Fahrzeug-Stufenpreise als TSV")
    parser.add_argument("--expedition-check", action="store_true", help="Nur E199/E163-Fundprofil und Schwellen validieren; keine Welt erzeugen")
    args = parser.parse_args()
    try:
        with args.datei.open("rb") as quelle:
            daten = tomllib.load(quelle)
        if "waldgesten" in daten or args.waldgesten:
            fenster = waldgesten(daten)
        if "eishaut" in daten or args.eishaut:
            baender = eishaut_uebergaenge(daten.get("eishaut"))
        if "kampagne" in daten:
            validate_campaign(daten["kampagne"])
        expedition_count = None
        if "expedition" in daten:
            expedition_count = validate_expedition(daten["expedition"], daten["welt"]["radius_m"])
        if args.kampagne_profil is not None:
            with args.kampagne_profil.open("rb") as quelle:
                profil = tomllib.load(quelle)
            if set(profil) != {"kampagne"}:
                raise ValueError("kampagne: Fragment muss ausschliesslich [kampagne] enthalten")
            validate_campaign(profil["kampagne"])
            daten["kampagne"] = profil["kampagne"]
        if args.radius_m is not None:
            daten["welt"]["radius_m"] = args.radius_m
        if args.hex_ziel_m2 is not None:
            daten["welt"]["hex_ziel_m2"] = args.hex_ziel_m2
        if args.waldgesten:
            for key, ticks in fenster.items():
                print(f"{key:20} {daten['waldgesten'][key]:6g} s  {ticks:4} Ticks")
            print(f"Markierung bis {daten['waldgesten']['zielweite_m']:g} m")
            print(f"Paare bis {daten['bewegung']['interaktion_m']:g} m, High-five nur bei Handschuhkontakt")
        elif args.eishaut:
            bericht_eishaut(daten["eishaut"], baender)
        elif args.waldflotte:
            from simulation.waldflotte import bericht_waldflotte
            bericht_waldflotte(daten, args)
        elif args.expedition_check:
            if expedition_count is None:
                print("Kein explizites Expeditionsprofil (Legacy).")
            else:
                print(f"E199/E163: {expedition_count} Fundstellen, sieben Familien, gemessene E200-Modellhuellen und eigene Erfolgsschwellen validiert.")
        elif args.kampagne_preise:
            for key, price in kampagnen_preise(daten).items():
                print(f"{key}\t{price!r}")
        elif args.volumen_balance:
            volumen_balance(daten)
        elif args.schichten:
            schichtbericht(daten)
        else:
            bericht(daten)
        if args.weltvergleich:
            weltvergleich(daten)
    except (OSError, KeyError, TypeError, ValueError, ZeroDivisionError, OverflowError) as fehler:
        raise SystemExit(f"{DATEI.name} prüfen – {fehler}") from fehler
