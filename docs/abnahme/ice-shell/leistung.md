# Kosten der Eisschicht auf der nativen GPU

[Zur Bildprüfung](README.md) · [Quantile aller 33 Kameravergleiche](messwerte.csv) · [Rohdaten der sechs Läufe](rohmessungen.zip)

Gemessen am 29.12.2026 unter Windows 11 auf einem Ryzen 9 3900X mit GeForce RTX 2070 SUPER, 8 GB, Vulkan, NVIDIA 610.88. Das Fenster hatte 1920 × 1080 physische Pixel. Die Messung gilt für den optimierten Dev-Build von `forest_planet_global_play` aus `d4476416581730a84ec6d4d19bd4cf4ef32fb1a7` und das verifizierte Standardpaket mit 707 Dateien. `6c30b5d9` korrigiert danach ausschließlich die Aufnahme und Prüfung der Bildfolgen. `391d3422` ergänzt danach die Freigabe für andere Darsteller und prüft bereits freigelegte Objekte bei weiteren Marken erneut. Die Shader, die geometrische Vorlage und der Messpfad blieben gleich. `b35126a4` ordnet die Veröffentlichung neu erzeugter Meshes nach der Objektaktualisierung desselben Frames ein. Eine neue Messreihe für diese späteren CPU-Änderungen ist hier nicht enthalten.

## Ergebnis

Die größte gemessene Differenz der GPU-Mediane entfiel auf die bildfüllende Holzfassade. Auf High nahm der gesamte Rendergraph dort im Median 4,51 ms in Anspruch, bei ausgeschalteter Schicht 3,79 ms. Auf Low und Medium betrug der Unterschied jeweils rund 1,08 ms. Ein einzelner Durchlauf je Profil und Zustand erlaubt keine Rangfolge der Profile nach Geschwindigkeit.

| Profil | Median der elf GPU-Differenzen | Größte Differenz | Höchstes GPU-p95 mit Eis | Median der elf CPU-Differenzen | Höchstes Frame-p95 mit Eis |
| --- | ---: | ---: | ---: | ---: | ---: |
| Low | +0,107 ms | +1,083 ms | 5,385 ms | −0,589 ms | 13,886 ms |
| Medium | +0,497 ms | +1,080 ms | 5,719 ms | +1,460 ms | 19,401 ms |
| High | +0,399 ms | +0,716 ms | 5,751 ms | +0,225 ms | 14,444 ms |

Jeweils zuerst die Mediane derselben Kamera voneinander abziehen, dann den Median der elf Differenzen bilden. Die Framezeit umfasst auch Wartezeiten. Die CPU-Probe läuft von `First` bis `Last`. Sie misst weder die reine Arbeit der Eisschicht noch die CPU-Zeit sämtlicher Renderthreads. GPU und CPU arbeiten überlappend. Die Zeiten dürfen deshalb nicht addiert werden.

| Kamera | Profil | GPU ohne / mit Eis, p50 in ms | GPU ohne / mit Eis, p95 in ms | Fragmentaufrufe pro Pixel mit Eis¹ |
| --- | --- | ---: | ---: | ---: |
| `grove` | Low | 2,736 / 2,640 | 3,377 / 3,738 | 1,98 |
| `grove` | Medium | 2,701 / 2,669 | 3,579 / 3,471 | 2,00 |
| `grove` | High | 2,919 / 2,691 | 3,926 / 3,784 | 2,00 |
| `cabin` | Low | 3,341 / 2,923 | 4,008 / 3,937 | 3,47 |
| `cabin` | Medium | 2,970 / 3,961 | 4,127 / 5,175 | 4,07 |
| `cabin` | High | 3,148 / 3,641 | 4,285 / 4,662 | 3,34 |
| `facade` | Low | 3,230 / 4,313 | 3,752 / 5,385 | 7,01 |
| `facade` | Medium | 3,413 / 4,493 | 4,651 / 5,719 | 5,29 |
| `facade` | High | 3,793 / 4,509 | 4,892 / 5,751 | 5,21 |
| `distance` | Low | 2,857 / 2,964 | 3,391 / 3,678 | 3,08 |
| `distance` | Medium | 2,966 / 3,463 | 4,221 / 4,684 | 3,33 |
| `distance` | High | 3,122 / 3,686 | 4,304 / 4,868 | 3,56 |

¹ Die Summe der Fragmentshader-Aufrufe beider 3D-Hauptpässe, geteilt durch 2.073.600 Ausgabepixel, dient als Indikator für Überzeichnung. Der Zähler erfasst die gesamte Szene einschließlich anderer Geometrie, verworfener Fragmente und möglicher Hilfsaufrufe. Er zeigt keine exakte Zahl übereinanderliegender Eisschichten.

## Interpretation für die Integration

- **Fernbereich.** Bei `distance` in rund 18,5 m Abstand meldete der transparente Hauptpass mit Eisschicht im Median null Fragmentaufrufe auf Low und Medium. Auf High lag die Hütte noch im Übergang. Der Pass meldete 472.869 Aufrufe. Bei `cabin` in rund 12,5 m waren es 0, 733.552 und 871.857. Die Messung erfasst alle dort gezeichneten Objekte.
- **Überzeichnung.** Für neun Kameras mit vollständigen Zählerpaaren stieg der Median der Differenzen um 0,655, 0,688 bzw. 0,689 Aufrufe pro Pixel. Bei `eaves` und `facade` lieferte der Lauf ohne Eis keine Messung des transparenten Hauptpasses. Diese Felder und die Differenz bleiben in der CSV leer. Der Lauf mit Eis lieferte gültige Werte. Die Fassade ist insbesondere auf Low ein sinnvoller Prüfpunkt für weitere Optimierung, dort überlappen sich die beiden Masken im Übergang.
- **Wiederverwendung.** In `grove` teilen 363 Objekte 53 Meshes mit zusammen 143.010 unterschiedlichen Mesh-Vertices und zwei Materialhandles. Über alle Kameras lagen 357–366 Schichten, 47–54 geteilte Meshes und 133.805–147.047 Vertices vor. Die 714–732 Zeichen-Entities enthalten pro Objekt je einen Nah- und Ferneintrag. Distanzfilter, Sichtkegel und Instancing bestimmen die tatsächlichen Zeichenvorgänge. Diese Zahlen sind keine Draw-Call-Zählung. Außerhalb der Überblendung ist nur ein Entfernungspfad relevant.
- **Streuung.** Sicht, Auflösung, Licht und Profil waren je Paar gleich. Fotos protokollieren dieselben Bestände an Kappen, Dächern und Eiszapfen. Der gemeinsame Rechner hatte variable Hintergrundlast und Taktung. Negative Differenzen sind keine belegte Beschleunigung. Die oberste Framezeit auf Medium trat bei `pine` auf. Aus einem Paar lässt sich ihre Ursache nicht isolieren.
- **Gültigkeitsbereich.** Die Route misst die stationäre, eingefrorene Szene nach dem Streaming. Sie trennt Screenshot-Rücklesen, Markenerzeugung und Laden vom Messfenster. Sie belegt keine Kosten für einen Kaltstart, einen Wärmestoß über viele Objekte, den HD-Baumdatensatz, zwei Rechner oder andere Grafikhardware.

## Nachmessen

[bench.rs](../../../src/forest_planet/ice_shell/bench.rs) nutzt den vorhandenen Rendergraph-Timer, Zeitstempel und Pipeline-Zähler. `off` entfernt beim Start ausschließlich die neue Palette. Damit entfallen die Eishaut und ihre ergänzende Behandlung kleiner Auflagen. `on` benutzt denselben Build mit Palette. Es gibt keine Änderung der regulären Spieloptionen. Der Vergleich benutzt Seed 42, dieselben elf [Kameras](../../../src/forest_planet/ice_shell/review.rs) und `clear-ice-day`. Die Stufen liefen nacheinander, jeweils zuerst ohne und dann mit Schicht.

Nach dem Einlaufen gehen pro Kamera und Prozess 180 Frames ein, zusammen 11.880. Pro Fenster gab es 161–177 neue gültige GPU-Zeitstempel. Jeder Zeitstempel zählt höchstens einmal. Da das Rücklesen asynchron erfolgt, werden Verteilungen verglichen. [compare.py](../../../tools/ice_shell/compare.py) prüft Geräte- und Bildparameter, die Kamerareihenfolge und die Meshbestände. Der Median und der nächste Rang bei 95 % werden erst ab 120 Werten ausgewiesen.

Die Befehle setzen den Build und das Asset-Verzeichnis aus der [Anleitung](README.md) voraus. Für jeden Lauf einen frischen Ausgabeordner verwenden. Zur unabhängigen Auswertung reichen die sechs entpackten `bench.csv` aus dem ZIP.

```powershell
foreach ($stufe in 'low','balanced','high') {
    $ordner = Join-Path $ausgabe $stufe
    python -B tools/ice_shell/capture.py bench --assets $paket --exe $spiel --out $ordner --profile $stufe
    python -B tools/ice_shell/compare.py "$ordner/off" "$ordner/on" --scene facade
    python -B tools/ice_shell/compare.py "$ordner/off" "$ordner/on" --csv
}
```
