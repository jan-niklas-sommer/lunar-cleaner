# Die erste grüne Insel abseits der Straße

Die Figur geht bis zum vorher unberührten Rasen neben dem Dorfweg. Eine kurze Spiralbewegung mit dem tatsächlich erworbenen Sturmfeuerzeug legt dort einen zusammenhängenden grünen Fleck frei. Das Motiv zeigt neue Bodenfläche. Am oberen Rand wirft ein Baum Schatten. Das Sonnenlicht trifft nur einen Teil des freigelegten Grases.

## Quellen

- [controls.tsv](controls.tsv) legt die Bewegung der geduckten Figur und den gehaltenen Wärmebefehl fest. Die Figur geht vom echten Einstieg aus 395 aktive Bilder in Richtung der Wiese.
- [rail.tsv](rail.tsv) verschiebt die Kamera relativ zum regulären Fußpunkt. Die Tabelle berücksichtigt die Sollposition der Figur entlang der Spirale. `FOLLOW 1` ist dafür erforderlich.
- Die [Feldkarte](../ernte-karte/) enthält die Berechnung für Dreieck 1283 und die Kontrollwerte. Die Bewegung liegt im ersten Kontaktbereich auf Feld 297. Die Sommerfarbe kommt vom bereits darunterliegenden Spielboden.

## Tatsächliche Aufnahme keim01

[launch.py](../../launch.py) hat den echten Compact-Spielstand `first02` für die isolierte Aufnahme kopiert. Das Spiel auf `546b4eb0593f4ee735841e65fee639b0b3eb05a2` verwendet die reguläre Compact-Assetbank `wald` und das Grafikprofil `high`. Der Starter führt die folgenden Parameter mit dem externen Stamm, einem neuen Aufnahmenamen und der genannten Quelle aus.

```text
--exe korn --compact --slot-copy first02 --mode rail --fps 30 --clean
--setting CROUCH 1 --setting FOLLOW 1 --mood clear-ice-day
--recipe docs/marketing/02-capture/scenes/ernte-keim
--resolution 540 960 --frames 462 600 6 --max 612
```

Zwischen Dateibild 491 und 560 bescheinigen elf Quittungen die Änderungen von Quellnummer 1199 auf 1210. Die Fläche stieg von 11,709399427 auf 11,955371080 m², das Guthaben von 0,009399427 auf 0,255371080. Die Ausgaben blieben bei 11,71. Die Sichtprüfung in 474, 510, 540, 570 und 600 bestätigt den Übergang von geschlossener Schneedecke über die erste kleine Öffnung zur vollständig erkennbaren grünen Insel. Der Schatten des Astes läuft durch das Motiv. Das ist eine Ortsprobe in halber Breite mit jedem sechsten Bild.

Das externe Manifest liegt unter `captures/keim01/take.json`. Quelle und ungespeicherte Aufnahme behalten die identische SHA-256-Prüfsumme `18a5022cd39c93e03f09d151d54423511cd63a4349482bc0d1e9d46e2f8f9414`. Das externe Protokoll `logs/keim01.log` hat die Prüfsumme `c54a5a4449ca560e10b14cf2f2d1e937397389c95401afcdb0ded513facba5f8`.
