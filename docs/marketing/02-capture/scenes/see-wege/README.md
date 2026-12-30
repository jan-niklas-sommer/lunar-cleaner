# Ufer, Waldsaum und Dorfblick

[Sichtung und Kamerawahl](sichtung.md) enthält die Ergebnisse der Erkundung, konkrete Bildnummern und die handgesetzten Tabellen pro Motiv.

[Die Regie](../../director/lake.rs) arbeitet im regulären Compact-Solo des Waldplaneten. Sie liest das Gelände und die bereits geladenen Bäume, Gebäude und Böden aus der laufenden Partie. Für die Anreise gibt sie ausschließlich Bewegung, Sprint und Blickrichtung an den normalen Eingabepfad weiter. Startort, Kollision, Gelände, Schnee, Werkzeuge, Guthaben und Beobachter bleiben unter Kontrolle des Spiels. Es findet keine Wärmeaktion statt.

## Motivsuche

| Modus | Tatsächliche Auswahl |
| --- | --- |
| `lake-map` | Einmalig vom normalen Startpunkt aus messen, stehen bleiben. |
| `lake-walk` | Trockener Uferstandort mit Blick auf mehrere als See klassifizierte Geländepunkte. Eine breitere Wasserfläche kann vor einer näheren schmalen Bucht den Vorzug bekommen. |
| `lake-deep` | Größere Wasserfläche. Bei jeder Richtung wird nur das erste Ufer geprüft. Auf 42 m muss jeder ganze Meter unter dem Pegel liegen. Mindestens eine von vier Tiefenproben erreicht 1,6 m. In mindestens zwei Querprofilen liegen sieben Proben über 30 m jeweils mehr als 25 cm unter Wasser. |
| `lake-wood` | Waldsaum außerhalb der Dorflichtung, 12 bis 68 m vom Start entfernt. Bäume rahmen nach Möglichkeit eine Lücke, dahinter steht eine weitere Baumreihe. |
| `lake-ridge` | Blick zur Fischerhütte oder zum Mittelpunkt des Startdorfs, 12 bis 100 m vom Start entfernt. Die Auswahl bevorzugt Höhe und wenige Stämme in Blickrichtung. Das Gelände wird auf Sichtlinie geprüft. |

Die Gehmodi messen selbst. `LAKE NEAREST` ist der nächste gefundene Höhenübergang am Seepegel auf 360 Peilungen mit 3 m Schrittlänge und anschließender Verfeinerung. Kleine Buchten zwischen den Messpunkten können fehlen. Die Suche endet spätestens nach 2.400 m. Die Entfernung in `LAKE SITE` ist der direkte Bogen zum Standpunkt. Für die tatsächlich zurückgelegte Strecke zählt `walked_m` aus `LAKE ARRIVE`. Bei `lake-deep` weist `LAKE DEEP` die Entfernung zum gewählten Ufer und die Proben in 12, 22, 32 und 42 m Entfernung ab Ufer aus.

## Aufnahme

[launch.py](../../launch.py) aus der privaten Medienablage mit der dort gebauten Regiefassung verwenden. Pro Lauf einen neuen Take-Namen wählen. Beispiel für einen Messlauf mit einem auf `check` gebauten Adapter und dem Assetpaket `wald` im externen Arbeitsordner, aufgerufen aus `02-capture` in PowerShell.

```powershell
python launch.py ufermessung01 --root $Medienordner --exe check --mode lake-map --compact --fps 30 --frames 60 180 60
```

Für den Gehweg den gewünschten Modus einsetzen. Regulärer frischer Start, Seed 42 in `LAKE MAP` bestätigen. Für die erste Sichtung den Ausstieg großzügig hinter die Ankunft legen und zunächst nur jede Sekunde ein Bild sichern. Im darauf folgenden Dreh für einen durchgehenden Schnitt `--frames ERSTES LETZTES 1` verwenden. `--clean` blendet die Oberfläche aus. Ohne `--recipe` bleibt die normale Spielkamera aktiv.

- `LAKE MAP` nennt Seed, Radius und Anzahl der aktuell erfassten Baumanker. In `LAKE SITE` und `LAKE ARRIVE` sind die Koordinaten in Metern relativ zum ersten Standpunkt angegeben. X geht nach rechts, Y nach oben, Z in die anfängliche Blickrichtung.
- `LAKE WALK` meldet die verbleibende direkte Entfernung. Das Spiel prüft jeden Schritt. Die Regie plant den Weg in kurzen Etappen um neu geladene Hindernisse und kann einen versperrten Standpunkt seitlich verlegen.
- `LAKE ARRIVE` beginnt eine zehnsekündige Einstellung. Nach rund 1,6 s zum Beruhigen gleitet der Blick sieben Sekunden lang um etwa 16 Grad über das Motiv. Bis `LAKE END` und danach hält die Figur den Blick. Beide Marken zählen aktive Bilder (`ready`). Die tatsächliche PNG-Nummer zum jeweiligen Zeitpunkt ergibt sich aus den Paaren `CAMERA RECORD <Bild> <ready>`. Ladepausen berücksichtigen.
- `LAKE BLOCK` meldet ein ungeeignetes Profil, eine Störung oder einen nicht erreichten Weg. Ein Messpunkt allein belegt weder eine erfolgreiche Anreise noch die Bildqualität.

Für E316 und E319 nur gesichtete Bilder übernehmen. Vorab Wasser oder Eis, Kronen, Sicht auf die Hütte, Vordergrund, Ladesprünge und Ausschnitt im Zielformat prüfen. Die Höhenmessung trifft keine Aussage über die sichtbare Oberfläche des Sees. Eine zusätzlich eingesetzte `rail.tsv` im Aufnahmeprotokoll als Filmkamera kennzeichnen. Ein solcher Ausschnitt belegt keine frei verfügbare Spielerperspektive und keine Abnahme der HD-Station.

## Zusätzliche Filmfahrt

[tele.py](tele.py) kann aus den Marken einer abgeschlossenen Anreise ein Rezept für einen zweiten Dreh ableiten. Es liest das Konsolenprotokoll lokal mit der Python-Standardbibliothek. In die Tabelle gelangen nur Motiv, Bildrate, die Ankunftsmarke und drei Kamera-Schlüsselbilder. Beispiel mit privaten Pfadvariablen, aufgerufen aus `02-capture`.

```powershell
python scenes/see-wege/tele.py $Erstlauf --out $NeuesRezept
python launch.py uferfilm02 --root $Medienordner --exe check --mode lake-walk --compact --fps 30 --clean --recipe $NeuesRezept --resolution 1920 1080 --frames $ErstesBild $LetztesBild 1
python scenes/see-wege/tele.py $Erstlauf --verify $Zweitlauf
```

Der erste Lauf am Ufer nutzt ebenfalls `lake-walk` bei 30 fps. Für Baumgasse und Dorf jeweils in beiden Läufen denselben anderen Gehmodus wählen. Das Werkzeug erwartet den frischen Start mit Seed 42 und Radius 2.000 m sowie eine vollständige Ankunft und Schlussmarke. Als Ziel einen leeren externen Rezeptordner verwenden. Die Koordinaten beziehen sich auf den festen Startpunkt. `FOLLOW` bleibt aus.

- Ufer beginnt niedrig über dem Boden, öffnet den Blick über das Wasser und verengt den vertikalen Bildwinkel von 32 auf 28 Grad.
- Wald verschiebt die Kamera seitlich durch die Lücke und hebt den Blick etwas zu den Ästen. Die Brennweitenänderung bleibt klein.
- Dorf beginnt mit 15 Grad vertikalem Bildwinkel auf der Hütte und öffnet langsam auf 21 Grad.

Erstes und letztes Bild anhand der Ankunftsmarke und `CAMERA RECORD` bestimmen. Das erste Schlüsselbild liegt 1,5 s nach Ankunft, das letzte rund 8,7 s danach. Die Filmkamera hält vor dem ersten Schlüsselbild bereits die erste Zielposition. Nur die Einstellung nach Ankunft ist vorgesehen. Den Lauf bis `LAKE END` fortführen, bei Bedarf `--max` erhöhen.

Bei einheitlichem Abstand zwischen Bildnummer und `ready` innerhalb der protokollierten Einstellung gibt das Werkzeug eine passende Spanne für `--frames` und `--max` aus. Die Werte des Erstlaufs sind eine Schätzung für den Zweitlauf. Zur Sicherheit bei der Aufnahme vorne und hinten eine Sekunde Spielraum einplanen.

`--verify` kontrolliert die protokollierte Anzahl von drei Kameraschlüsseln und vergleicht Motiv, Takt, aktive Bildnummer der Ankunft, Standort und Ziel zwischen beiden Läufen. Das Werkzeug meldet Abweichungen von mehr als 0,25 s oder 0,25 m als Fehler. Der Vergleich prüft weder Bildinhalt noch die Werte der geladenen Kameratabelle. Beide Ankünfte gegen die echten Bildnummern prüfen und jeden Ausschnitt auf freie Sicht und ruhige Bewegung sichten. Bei Änderungen am Rezept das tatsächlich eingesetzte TSV gemeinsam mit dem Take sichern.
