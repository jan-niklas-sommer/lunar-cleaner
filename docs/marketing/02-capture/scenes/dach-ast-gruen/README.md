# Auf dem Ast wird Grün sichtbar

Die [Spielereingaben](controls.tsv) und die [Kamera](rail.tsv) beginnen am selben Nadelbaum wie in [dach-ast-licht](../dach-ast-licht/). Der Spieler schmilzt den Zapfen mit einem kurzen Impuls. Er tritt anschließend 30 cm näher und streicht über die Unterseite der Nadelpartie. Die Spielkamera folgt der freigelegten Fläche von der Seite.

## Aufnahmeparameter der technischen Probe

```text
--exe korn --compact --slot-copy first02 --mode rail --fps 30 --clean
--setting TRAUFE 6 --mood clear-ice-day --recipe <Szenenordner>/dach-ast-gruen
--resolution 540 960 --frames 246 468 6 --max 478
```

Der [Starter](../../launch.py) kopiert den regulären Compact-Spielstand für jeden Durchlauf. Die Aufnahme `ast03` nutzt den Original-Assetbestand `wald` zum Stand `546b4eb0`. Das Manifest nennt 44 freigegebene Naturfamilien. Der Grafikmodus ist `high`. Diese Szene nutzt die reguläre Compact-Baumbank. Eine Abnahme der separat wählbaren HD-Baumbank lässt sich daraus nicht ableiten.

## Messergebnis

- In Dateibild 295 bestätigt das Spiel bei 0,989679 m den ersten Treffer am tatsächlichen Astzapfen. Die restliche Länge fällt wie in `ast02` innerhalb von 15 Bewegungsstufen bis auf null.
- Zwischen den Bildern 326 und 400 sind 15 Änderungen an der Nadelpartie bestätigt. Der letzte beobachtete Stand bei aktivem Bild 374 weist 4.193 verschobene Eckpunkte von 12.778 nach. Der Messwert erscheint unter `building_vertices`, weil dieselbe Präsentationsabfrage die Beschichtungen beider Objektarten erfasst. Der tatsächliche Kontakttyp ist in allen Fällen `VegetationSnow`.
- Die Bodenfläche bleibt bei 11,709399427 m². Die letzte Objektänderung hat Revisionsnummer 16. Die zugehörige Boden-Quellnummer bleibt auf 1199.

Die Abfolge 294, 354 und 390 zeigt zuerst den vollständigen Zapfen, danach das Grün und die noch verschneite Umgebung. Für einen Schnitt mit freier Silhouette eignet sich der Abschnitt vor Bild 415. Später wandert eine Baumkrone aus dem Hintergrund hinter die Spitze. Die Oberseite der Nadelpartie trägt weiterhin Schnee.

Die SHA-256-Prüfsumme von `logs/ast03.log` lautet `d49ad14b371247e663bf516adcb3dcaa2e150375040584fe62f6a119d8b5d5ba`. Der [Vermesser](../../director/traufe.rs) hat ausschließlich den Spielzustand und die veröffentlichte Geometrie gelesen.

## Hochformat in Originalgröße

Die Wiederholung `ast04` verwendet dieselben Steuerdateien und denselben bezahlten Spielstand `first02`. Die Einstellung `TRAUFE 9999` verschiebt lediglich die einmalige Standortvermessung hinter das Ende der Aufnahme. Die tatsächlich eintreffenden Kontakte und die aktive Geometrie werden weiterhin protokolliert.

```text
--exe korn --compact --slot-copy first02 --mode rail --fps 30 --clean
--setting TRAUFE 9999 --mood clear-ice-day --recipe docs/marketing/02-capture/scenes/dach-ast-gruen
--resolution 1080 1920 --frames 225 435 1 --max 446
```

Die 211 Bilder zeigen die gleiche Kontaktfolge wie die Ortsprobe. Der Zapfen trifft in Bild 295 auf die Wärme. Die Nadelpartie reagiert von 326 bis 400 mit 15 weiteren bestätigten Revisionen. Die Sichtprüfung in 288 und 390 zeigt den am Ast hängenden Zapfen und danach das freigelegte Grün vor dem verschneiten Wald. Das technische Protokoll `logs/ast04.log` hat die SHA-256-Prüfsumme `59375150c76455529a95511569a7c3c1bd08d61594e0619b92b4c73e3712c3bb`. Die Rohbilder und das Manifest liegen extern unter `captures/ast04/`.
