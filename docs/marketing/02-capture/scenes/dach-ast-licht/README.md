# Ein einzelner Zapfen am Nadelbaum

[Spielereingaben](controls.tsv) und [Kamera](rail.tsv) verwenden das regulär bezahlte Sturmfeuerzeug im Stand. Die Kamera folgt der Spitze und steigt anschließend zum hellen Waldrand. In der [ersten Astprobe](../dach-ast/) hebt ein zweiter Kontakt die Beschichtung rund um die Nadelpartie ab. Die sichtbaren kreisförmigen Ränder dieser Variante haben zur tieferen Zielrichtung in der neuen Aufnahme geführt.

## Technische Probe

```text
--exe korn --compact --slot-copy first02 --mode rail --fps 30 --clean
--setting TRAUFE 6 --mood clear-ice-day --recipe <Szenenordner>/dach-ast-licht
--resolution 540 960 --frames 230 435 3 --max 446
```

Im externen Lauf `ast02` liegt die bestätigte Gehstrecke bei 31,843 m. Der erste sichtbare Treffer wird in Bild 295 bei 0,989679 m als `VegetationSnow` bestätigt. Die verbleibende Länge am Originalast fällt in 15 Schritten von 0,93 auf null. Die ersten Werte betragen 0,93 und 0,86, die letzten 0,09, 0,02 und 0. Die Instanz ist bei null ausgeblendet. Das Objektprotokoll enthält genau eine Änderung. Guthaben und bezahlte Bodenfläche bleiben konstant. Im Bildausschnitt 274–336 ist die Bewegung vollständig sichtbar.

Die [Breitbildfassung](../dach-ast-breit/) besitzt dieselben Eingaben mit einem eigenen Kamerapfad. Der [Vermesser](../../director/traufe.rs) beobachtet den vom Spiel bestätigten Zapfen. Die feste Aufhängung bleibt am Ast.

| Externer Beleg | SHA-256 |
| --- | --- |
| `logs/ast01.log` | `a145ea76d6cf355a2fe07f780457bd99e1d7d0ce69b3e0ca8834ffb09498b7f1` |
| `logs/ast02.log` | `b7458125f1575ef07a121b08718e75f6a776ffdb35a65ef88ba6de755f23819b` |
