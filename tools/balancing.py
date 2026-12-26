"""Rechenhilfe für Playtests. Python 3.11+, keine zusätzlichen Pakete."""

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


def bericht(daten):
    welt, geld = daten["welt"], daten["wirtschaft"]
    flaeche = 4 * math.pi * welt["radius_m"] ** 2
    anzahl = feldzahl(flaeche, welt["hex_ziel_m2"])
    letztes = geld["bonus_grundwert"] + (anzahl - 1) * geld["bonus_anstieg"]
    print(f"Planet mit {flaeche / 1e6:.2f} km² und {anzahl} Feldern")
    print(f"Abschluss bei {welt['abschluss_prozent']:g} %, erster Bonus "
          f"{geld['bonus_grundwert']:g}, letzter Bonus {letztes:g}")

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
    try:
        with DATEI.open("rb") as quelle:
            bericht(tomllib.load(quelle))
    except (OSError, KeyError, TypeError, ValueError, ZeroDivisionError) as fehler:
        raise SystemExit(f"{DATEI.name} prüfen – {fehler}") from fehler
