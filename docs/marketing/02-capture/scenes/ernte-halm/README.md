# Eine durchgehende grüne Spur

Der [Bunsenbrenner](controls.tsv) beginnt neben dem Weg im Feld 354. Die Figur geht mit leichtem Gefälle auf den freien Rasen zu. Die [Kamera](rail.tsv) folgt der Spur von der Seite und gibt den Blick auf die gewellte Schneekante frei. Die Bewegung bei eingeschaltetem Werkzeug beträgt rund 1,91 m. In dieser Sequenz sind 157 Originalbilder mit 1.080 × 1.920 Pixeln vorhanden.

## Bezahlte Quelle

Die Aufnahme `halm01` nutzt eine Kopie des [echten Feldbuchs](../ernte-karte/#bestätigte-karriere) nach dem Kauf von Stufe 4 in `eisern10`. Für diesen Solospielstand gilt der frühere, bereits integrierte [Industriequellstand](../../director/industry/earn/aufnahme.md) `cb18269055c43aba87b0616dcf756e516700c02a`. Die Kamera und die Spielfigur verwenden die gleichen Originalassets wie diese Karriere. Die Aufnahme belegt ausschließlich den bodennahen Werkzeugeinsatz.

```powershell
$start = "docs/marketing/02-capture/launch.py"
$scenes = "docs/marketing/02-capture/scenes"
python $start rasen --root $film --exe hofbau --industry --slot-copy eisern10 --mode rail --fps 30 --clean --mood clear-ice-day --recipe "$scenes/ernte-halm" --resolution 1080 1920 --frames 222 378 1 --max 390
```

Der [Starter](../../launch.py) benötigt einen externen Stamm `$film` mit dem verifizierten Spielbuild und der Assetbank. Die Bilder 251 bis 305 enthalten elf tatsächliche Auszahlungen. Die fortlaufende Quellnummer steigt von 2524 auf 2535 und die bestätigte Fläche von 41,763769161 auf 42,313767648 m². Das Guthaben steigt von 3,063769161 auf 3,613767648. Die Kaufkosten bleiben bei 38,71.

Die Prüfsumme der Spielstandkopie ist `3f2d5dbf15929a17dfa6a0507edc2d7214659e034bcd255c3aeae1d73d9709d1`. Das Protokoll `logs/halm01.log` hat die SHA-256-Prüfsumme `e929122e9d4cee266fd3c468d2e0f3651632bb8b34527f265e1308fc0a63a732`. Das Manifest steht im externen Ordner `captures/halm01`.

## Zweiter Verlauf mit dem Sturmfeuerzeug

Bei der Aufnahme `bogen01` auf `546b4eb0` folgt die Figur einer [2,39 m langen Spur](../ernte-bogen/controls.tsv) mit kurzer Wendung. Die [Kamera](../ernte-bogen/rail.tsv) zieht mit dem Werkzeug mit. Der erste Weg bildet im Hochformat einen schmalen grünen Streifen. Bei der Rückfahrt wächst er nach rechts. Dieses Motiv verwendet einen eigenen regulären Compact-Spielstand auf Stufe 3.

```powershell
python $start zweitebahn --root $film --exe korn --compact --slot-copy first02 --mode rail --fps 30 --clean --mood clear-ice-day --setting CROUCH 1 --recipe "$scenes/ernte-bogen" --resolution 540 960 --frames 480 660 6 --max 674
```

Der Prüflauf zeigt 31 Sichtungsbilder. Die 18 bestätigten Kontakte von Bild 509 bis 603 erhöhten die Fläche von 11,709399427 auf 12,114396215 m². Das Protokoll `logs/bogen01.log` hat die SHA-256-Prüfsumme `af43bcc69a7ec0170dc974ba49b1ad981dc27d5e1effe5dfa21a77334d74e0b2`. Das Manifest liegt in `captures/bogen01`.

## Verworfene längere Wege

Der erste [Versuch auf der Wiese](../ernte-wiese/) endete in Bild 336 mit einer vom Spiel erkannten Verschlechterung der Schneekontur auf Feld 354. Das zuvor genaue Dreieck 186 fehlte im nächsten Darstellungsversuch. In der archivierten [Kameratabelle](../ernte-wiese/rail.tsv) bleiben die zwei Korrekturen bei aktivem Bild 201 vor und nach dem ersten Schritt erhalten. Die Regie verwendet an dieser Stelle den zweiten Wert. Bei der [längeren Rückfahrt](../ernte-bahn/) lag derselbe Fehler in Bild 628 auf Feld 297 bei Dreieck 1282 vor. Beide Läufe sind als verwendbare Aufnahmen ausgeschieden. Für die neuen Aufnahmen endete die Eingabe innerhalb des bereits stabil dargestellten Bereichs. Sämtliche Schutzprüfungen im Spiel blieben aktiv.
