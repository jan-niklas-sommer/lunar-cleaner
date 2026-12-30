# Beide Bögen im Licht

Der zweite Aufnahmeort liegt auf demselben schneebedeckten Feld wie das [erste Herz](../ernte-herz/). Wenige Schritte weiter trifft die Sonne eine größere Fläche des darunterliegenden Rasens. Die schmale Schattenkante auf der rechten Seite vermittelt die Tiefe der Schneedecke.

Ausgangspunkt ist der regulär erworbene Werkzeugstand `first02` in Compact Solo auf `546b4eb0593f4ee735841e65fee639b0b3eb05a2`. Der Starter fertigt für jeden Lauf eine eigene Kopie an. In allen Varianten regelt das Spiel selbst, welcher Wärmetipp frische Fläche trifft und was dafür ausgezahlt wird.

## Weg der Spielfigur

Die [Eingabe](controls.tsv) beginnt geduckt und ohne Wärme. Die Figur geht 422 aktive Bilder über die Wiese. Sie hält an, schaut nach unten und setzt 17 kurze Wärmeimpulse ab. Das Werkzeug bleibt zwischen den Punkten aus. Die Regie bezeichnet die Zeit ab dem ersten spielbaren Bild. In der Probe `herz06` liegt die erste wirksame Auslösung bei Dateibild 509.

| Dateibilder | Im Spiel |
| --- | --- |
| 480 bis 508 | Blick auf den unberührten hellen Schnee |
| 509 bis 539 | Von der unteren Spitze über die linke Flanke bis zur Einkerbung |
| 548 bis 573 | Der zweite Bogen wächst von unten rechts zur Mitte |
| 582 und 587 | Die letzten zusammenhängenden Schneestellen im Inneren öffnen sich |
| ab 594 | Ruhe auf der grünen Fläche zwischen den beiden Bögen |

Im Protokoll sind 15 bestätigte Zahlungen von Nummer 1200 bis 1214 verzeichnet. Die Impulse bei 577 und 593 brachten keine zusätzliche Quittung. Die Gesamtfläche nahm von 11,709399427 auf 12,020813118 m² zu. Das verfügbare Guthaben stieg von 0,009399427 auf 0,320813118. Die Ausgaben blieben bei 11,71. Die [Bildprüfung](../ernte-herz/README.md#sichtprüfung-und-konturmessung) vergleicht die Kontur mit den beiden früheren Versuchen.

## Kameras und Wiederholung

Die [Hochformatkamera](rail.tsv) folgt dem Blick nach unten. Die [Querformatkamera](../ernte-herzspur-quer/rail.tsv) fährt zwischen Dateibild 486 und 606 behutsam heran. Die vier Sekunden für den Schnitt umfassen die 120 Bilder von 486 bis einschließlich 605. Die [Galeriekamera](../ernte-herzspur-paar/rail.tsv) behält für beide Originale exakt die letzte Einstellung der Querformatfahrt. Die [Dorfvariante](../ernte-herzspur-dorf/rail.tsv) beginnt mit niedriger Blickhöhe in Richtung der Häuser und hebt die Kamera über den Rasen. Die Steuerdateien der Spielfigur sind in allen vier Fällen bytegleich.

Der externe Stamm `$film` enthält den [Aufnahmebuild](../../launch.py), das freigegebene Assetprofil `wald` und das originale Feldbuch. Für jede Wiederholung ist ein neuer Aufnahmename erforderlich.

```powershell
$start = "docs/marketing/02-capture/launch.py"
$scenes = "docs/marketing/02-capture/scenes"
$options = @("--root", $film, "--exe", "korn", "--compact", "--slot-copy", "first02", "--mode", "rail", "--fps", "30", "--clean", "--mood", "clear-ice-day", "--setting", "CROUCH", "1")
python $start spurprobe @options --recipe "$scenes/ernte-herzspur" --resolution 540 960 --frames 480 648 6 --max 660
python $start spurhoch @options --recipe "$scenes/ernte-herzspur" --resolution 1080 1920 --frames 474 648 1 --max 660
python $start spurquer @options --recipe "$scenes/ernte-herzspur-quer" --resolution 1920 1080 --frames 474 636 1 --max 650
python $start spurpaar @options --recipe "$scenes/ernte-herzspur-paar" --resolution 3840 2160 --frames 480 600 120 --max 622
python $start spurdorf @options --recipe "$scenes/ernte-herzspur-dorf" --resolution 960 540 --frames 444 636 6 --max 650
```

Der Quellen- und Kopienvergleich von `captures/herz06/take.json` bestätigt den SHA-256-Wert `18a5022cd39c93e03f09d151d54423511cd63a4349482bc0d1e9d46e2f8f9414`. Das zugehörige Protokoll `logs/herz06.log` hat den SHA-256-Wert `ec6083c88465699c92d723486aef3b88fb51f48ec3f2f6697c1939032c6a3375`. Die Probe enthält 29 Sichtungsbilder. Die Endauflösungen werden separat erfasst.
