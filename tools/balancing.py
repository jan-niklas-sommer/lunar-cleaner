"""Rechenhilfe für Playtests. Python 3.11+, keine zusätzlichen Pakete."""

import argparse
import math
import sys
import tomllib
from pathlib import Path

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


def ausbau(fahrzeug, daten):
    """Kosten beider Pfade. Wirkungslose Stufen sind nicht käuflich."""
    summe = 0
    for werte, anteile in (("breite_m", "breite_preisanteil"),
                           ("tempo_m_pro_s", "tempo_preisanteil")):
        stufen = fahrzeug[werte]
        for i, anteil in enumerate(daten["upgrades"][anteile]):
            if stufen[i + 1] != stufen[i]:
                summe += anteil * fahrzeug["preis"]
    return summe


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
    atem_swe = leistung(atem, daten["projektile"]) * t["handwerkzeug_tiefe_m"]["atem"] * referenz["waerme_pro_m3"]
    geld_s = atem_swe * schnee["effizienz"]["atem"] / schnee["waerme_pro_m3"] * schnee["erloes_pro_m3"]
    startrest = daten["wirtschaft"]["startgeld"] - atem["preis"]
    naechster_preis = daten["werkzeuge"]["feuerstock"]["preis"]
    sekunden = max(0.0, naechster_preis - startrest) / geld_s if geld_s > 0 else math.inf
    print(f"\nAtem auf frischem Schnee: {atem_swe:.6f} SWE/s, ideal {geld_s:.4f} Geld/s, "
          f"erster Feuerstein-Kauf nach {sekunden:.1f} s solo / {sekunden / 2:.1f} s zu zweit.")
    print("Nur Vorschau auf unberührtem Material ohne Laufwege, Überlappungen, Quantisierungsreste, Bonus oder tatsächlichen Weltgenerator.")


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
    parser.add_argument("--schichten", action="store_true", help="E93-Material- und Beispielsäulen-Rechnung statt Flächenreport")
    parser.add_argument("--datei", type=Path, default=DATEI, help="Alternative TOML nur für Vorschau (Spielwerte unverändert)")
    args = parser.parse_args()
    try:
        with args.datei.open("rb") as quelle:
            daten = tomllib.load(quelle)
        if args.radius_m is not None:
            daten["welt"]["radius_m"] = args.radius_m
        if args.hex_ziel_m2 is not None:
            daten["welt"]["hex_ziel_m2"] = args.hex_ziel_m2
        if args.schichten:
            schichtbericht(daten)
        else:
            bericht(daten)
        if args.weltvergleich:
            weltvergleich(daten)
    except (OSError, KeyError, TypeError, ValueError, ZeroDivisionError, OverflowError) as fehler:
        raise SystemExit(f"{DATEI.name} prüfen – {fehler}") from fehler
