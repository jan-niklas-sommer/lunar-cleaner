# Waldplanet · Vier Fassungen pro Klang

Die 26 häufig wiederholten Aktionen wurden anhand der Wiedergabepfade ausgewählt. Im Mittelpunkt stehen Schnee und Erde, Reibrad und Schmelzzischen, Atem und Feuerstock. Dazu kommen acht Brenner und Strahlen, vier Schüsse, drei Treffer, Jetpack-Zündung und Ausklang sowie Fokus, Auswahl und Zurück. Warnungen und Motoren behalten ihre eindeutigen Signale.

A ist jeweils die freigegebene WAV-Datei. Die Dateien in diesem Ordner enthalten B, C und D hintereinander als Mono-PCM16, Little Endian, 48 kHz. Jede Fassung hat exakt die Framezahl von A. Der Generator verwendet die vorhandenen CC0-Aufnahmen und die eigenen Originaleffekte. Die Quellen, Urheber und Ausschnitte sind in [Werkzeuge](../tools/CREDITS.md), [Bewegung](../world/CREDITS.md) und [Menü](../menu/CREDITS.md) belegt. Die eigenen Bearbeitungen stehen unter CC0 1.0, soweit eigene Rechte daran bestehen.

- Schritte schichten Ferse, Sohle, Schnee und Kies mit unterschiedlichem Abstand und Gewicht.
- Reibrad und Feuerstock trennen Reibung, Anschlag und Nachlauf. Atem variiert die beiden Luftaufnahmen.
- Schmelzen und Brenner nutzen andere Ausschnitte, Filter und Druckverläufe. Die Fourier-Filter formen die Resonanzen. Bei Schleifen wird die Grenze auf einen ruhigen Übergang gelegt.
- Kurze Schüsse, Treffer, Jetpack und Schalter verändern den zeitlichen Verlauf von Anschlag und Ausklang getrennt. Zusätzliche Dampf-, Funken- und Druckanteile bleiben auf die passenden Aktionen beschränkt.

[Auswahl im Decoder](../../../src/audio/variants.rs) bindet die Alternativen beim Kompilieren ein. Der nächste reguläre Spielbuild enthält die neuen Daten. Das Laden bereitet die Samplefelder einmal vor. Beim Start einer Stimme entscheidet der gemeinsame Zähler des Clips. Schon der erste Take wird beim Start einer Stimme zufällig aus A bis D gewählt. Jeder Ladevorgang erhält einen neuen Zufallsstartwert. In jeder Vierergruppe spielt jede Aufnahme einmal, auch über die Gruppengrenze hinweg ohne direkte Wiederholung. Eine gehaltene Schleife wechselt erst beim nächsten Start. Das Spiel erzeugt keine zusätzlichen Treffer, Netzereignisse oder Stimmen.

## Erzeugung und Hörseite

Im Projektstamm mit Python und NumPy 2.5.5 ausführen. Die erste Zeile prüft die vorhandenen Daten und schreibt eine portable Hörseite. Die zweite erzeugt die 78 alternativen Aufnahmen neu. Änderungen an den Originalen erfordern eine erneute Erzeugung.

```powershell
python -B assets/audio/variants/render.py --check-only --page "$env:TEMP/Klangvarianten.html"
python -B assets/audio/variants/render.py
```

Statisch geprüft wurden die Zuordnung aller 26 Gruppen, verschiedene PCM-Inhalte, Format, Länge, RMS-Abweichung unter 0,6 Prozent, Pegelspitzen und Schleifengrenzen. Die Rust-Tests prüfen die Reihenfolge und die gemeinsam genutzten Handles. Die Ausführung der Rust-Tests und die Hörprobe im laufenden Spiel sind für E250 vorgemerkt.
