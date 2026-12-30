# Licht an der Traufe

Die [Eingaben](controls.tsv) und die [Kamera](rail.tsv) erfassen zwei kurze Eiszapfen an der Vorderseite eines Schuppens. Nach dem Schmelzen der Spitzen tritt der Spieler seitwärts und streicht über die Schneekante. Die Kamera steigt zum Dachrand an.

## Sichtung saum01

```text
--exe korn --compact --slot-copy first02 --mode rail --fps 30 --clean
--setting TRAUFE 155 --mood clear-ice-day --recipe docs/marketing/02-capture/scenes/dach-saum
--resolution 540 960 --frames 198 420 6 --max 429
```

Der [Starter](../../launch.py) hat `first02` für die Ortsprobe unverändert übernommen. Die Quelle ist Compact-Solo auf `546b4eb0` mit regulär bezahltem Sturmfeuerzeug. Zwei echte Änderungen in 219 und 221 entfernen `Eiszapfen_008`. Der zweite Zapfen `Eiszapfen_009` reagiert in 241 und 243. Das Spiel blendet beide Teile jeweils nach dem Ablauf ihrer Schmelzbewegung aus. Die Bilder 204 und 252 bestätigen den Unterschied.

**Schnittgrenze vor Bild 261.** Anschließend legt die Schneekante in 30 wirksamen Schritten grünes Holz frei. Die Geometrie bleibt in 336 und 396 zerklüftet. Für eine Nahaufnahme der freigelegten Dachfläche ist diese Einstellung ungeeignet. Das Motiv der beiden Zapfen ist mit der warmen [Alternative am Schuppen](../dach-licht/) zu vergleichen.

Extern liegen das Manifest unter `captures/saum01/take.json` und die Messwerte unter `logs/saum01.log`. SHA-256 des Logs ist `89c26e417a765cda4357f2b6715359174f2614291867bf6009206a3f7388e2c3`.
