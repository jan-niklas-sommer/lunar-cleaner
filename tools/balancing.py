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
    args = parser.parse_args()
    try:
        with DATEI.open("rb") as quelle:
            daten = tomllib.load(quelle)
        if args.radius_m is not None:
            daten["welt"]["radius_m"] = args.radius_m
        if args.hex_ziel_m2 is not None:
            daten["welt"]["hex_ziel_m2"] = args.hex_ziel_m2
        bericht(daten)
        if args.weltvergleich:
            weltvergleich(daten)
    except (OSError, KeyError, TypeError, ValueError, ZeroDivisionError, OverflowError) as fehler:
        raise SystemExit(f"{DATEI.name} prüfen – {fehler}") from fehler
