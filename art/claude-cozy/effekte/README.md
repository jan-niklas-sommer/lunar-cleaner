# Effektatlanten für Werkzeuge

![Animierte Vorschau](vorschau.gif)

Im Spiel gab es dafür bisher keine Sprites: `src/projectiles.rs`, `src/fx/tools.rs` und `src/vehicles/flame.rs` nutzen einfarbige Körper. Die ersten 21 Atlanten sind ein Angebot zum Ersetzen, getrennt von allen Modellen. [Alle Bilder auf hellem und dunklem Grund](vorschau.jpg).

| Atlas | Verwendung |
|---|---|
| `flamme_feuer`, `flamme_gas` | Dauerflamme, Drehpunkt unten |
| `muendung_{feuer,lava,plasma,plasmaball}` | Mündungsfeuer, Richtung rechts |
| `projektil_{lava,plasma,plasmaball}` | Geschoss mit Schweif, Schleife, Richtung rechts |
| `einschlag_*`, `bodenring_*`, `funken_*` | Treffer, Ring flach auf dem Boden, 8 Funkenvarianten |
| `dampf`, `rauch`, `schmelzspritzer` | Schmelzstelle, Fehlschlag, Treffer auf Eis |
| `kaminfeuer` | Holzfeuer im Kamin der Homebase, 24 Bilder als Schleife, Drehpunkt unten. `dampf` steigt dort auch aus dem Suppentopf |

[atlas.json](atlas.json) nennt je Atlas Raster, Bildzahl, fps, Ablauf, Drehpunkt, Mischmodus, Größe, Werkzeug und SHA-256. fps und Größen sind Vorschläge, im Spiel gehören sie nach `assets/balancing.toml`.

- PNG in sRGB mit geradem Alpha, Kacheln 256 px, transparenter Rand je Kachel. Farbe läuft unter dem durchsichtigen Rand weiter, das verhindert dunkle Säume.
- `Blend` für Flammen und Projektile, weil additives Mischen auf hellem Schnee verschwindet. Nur `funken_*` ist für `Add` gedacht.
- Unbeleuchtet rendern, Tiefe prüfen, aber nicht schreiben. Projektilquads zur Kamera drehen und die rechte Bildachse an der Flugrichtung ausrichten.
- `groesse_m` ist beim Projektil so gewählt, dass der Kern dem bisherigen Radius entspricht (0,35 / 0,18 / 1,0 m).

Neu erzeugen: `python -B malen.py`. Eigene prozedurale Malerei.
