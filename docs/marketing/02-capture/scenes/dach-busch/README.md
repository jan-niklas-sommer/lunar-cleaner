# Blattgrün unter der Schneehaube

Die [Eingaben](controls.tsv) führen die geduckte Figur an einen kleinen Busch oberhalb der Dorfstraße. Die [Kamera](rail.tsv) steigt über die vorderen Blätter. Das regulär erworbene Sturmfeuerzeug streicht über die vorderen Hüllen.

## Sichtung busch01

```text
--exe korn --compact --slot-copy first02 --mode rail --fps 30 --clean
--setting CROUCH 1 --setting TRAUFE 480 --mood clear-ice-day
--recipe docs/marketing/02-capture/scenes/dach-busch
--resolution 540 960 --frames 522 792 9 --max 803
```

Der [Starter](../../launch.py) verwendet Compact-Solo auf `546b4eb0` und die Original-Assetbank `wald`. Erste echte Veränderung in 558, letzte in 717. Das Protokoll erfasst 48 und 6 wirksame Kontakte an den beiden beteiligten Teilen der Pflanze. Insgesamt 54 Änderungen des Typs `VegetationSnow`. Die bestätigte Bodenfläche bleibt bei 11,709399427 m².

In 522 stehen die Blätter unter Eis. Ab 612 kommt das erste gedeckte Grün zum Vorschein. In 738 sind mehrere vordere Blattflächen frei. Der hintere Teil behält seine Schneehauben. Die [Einstellung am Ast](../dach-ast-gruen/) macht die Veränderung mit dem gleichzeitig sichtbaren Eiszapfen deutlicher.

Das externe Manifest liegt unter `captures/busch01/take.json`. SHA-256 des Messprotokolls `logs/busch01.log` ist `8de08e21e237214eca0873b0adcfaa18a1134f75a0311378ea9950e0e66c4774`.
