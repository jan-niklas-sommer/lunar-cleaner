"""Erzeugt die mitnehmbare E318-Leseanleitung und prüft ihre lokalen Ziele."""
import argparse
from pathlib import Path
import re

QUELLE = Path(__file__).resolve().with_name("README.md")


def mitnahme(wurzel, pruefen=False):
    wurzel = wurzel.resolve(strict=True)
    datei = wurzel / "bearbeitung" / "README.md"
    if datei.resolve() != datei or datei == QUELLE:
        raise ValueError("Keine Umleitung oder Originaldatei als Ziel zulässig")
    text = QUELLE.read_text(encoding="utf-8")
    anpassungen = {
        "(../01-creative/board-03.jpg)": "(../../01-creative/board-03.png)",
        "(../01-creative/board-02.jpg)": "(../../01-creative/board-02.png)",
        "(../01-creative/quellen.json)": "(referenzen/quellen.json)",
        "[Brief und Referenztafeln](../01-creative/README.md)":
            "Brief und Referenztafeln (Git-Quelle `docs/marketing/01-creative/README.md`)",
        "(manifest.json)": "(../manifest.json)",
        "Medienwurzel ist `F:/Eisplanet-Marketing-20261230/Eisplanet-Intern/09-key-art/`.":
            "Die Medienwurzel liegt eine Ebene über dieser Anleitung in `09-key-art/`.",
        "In einer Arbeitskopie des Pakets ausführen.":
            "Im Ordner `bearbeitung/` einer Arbeitskopie ausführen. FFmpeg im Suchpfad bereitstellen.",
        "$art = 'F:/Eisplanet-Marketing-20261230/Eisplanet-Intern/09-key-art'":
            "$art = (Resolve-Path -LiteralPath '..').Path",
        "--ffmpeg E:/Studio/tools/ffmpeg.exe": "--ffmpeg ffmpeg",
    }
    for alt, neu in anpassungen.items():
        if text.count(alt) != 1:
            raise ValueError(f"README geändert, Übertrag prüfen für {alt}")
        text = text.replace(alt, neu)
    lokal = [ziel for ziel in re.findall(r"\]\(([^)]+)\)", text)
             if not ziel.startswith("https://")]
    for ziel in lokal:
        pfad = (datei.parent / ziel).resolve(strict=True)
        if not pfad.is_relative_to(wurzel.parent):
            raise ValueError(f"Ziel außerhalb der Medienmappe {ziel}")
    daten = text.encode("utf-8")
    if not pruefen:
        datei.write_bytes(daten)
    if datei.read_bytes() != daten:
        raise ValueError("Mitgenommene Anleitung weicht von der Quelle ab")
    print(f"E318 · {len(lokal)} lokale Verweise geprüft · bearbeitung/README.md")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("wurzel", type=Path, help="Medienordner 09-key-art")
    parser.add_argument("--pruefen", action="store_true", help="Nur vergleichen")
    auftrag = parser.parse_args()
    mitnahme(auftrag.wurzel, auftrag.pruefen)
