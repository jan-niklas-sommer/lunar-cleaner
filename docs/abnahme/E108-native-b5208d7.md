# E108 – echte Küsten-Nachprüfung b5208d7

**6/6 native technische Prüfungen bestanden, Wasserabdeckung und
Wasseroptik deutlich verbessert.** Der neue Bevy-Build `b5208d7`
(SHA256 `F5B241F195203DD9E89AFC4798234F66D87B7A18D361626EC58A35557DF31090`)
enthält die drei E108-Quellkorrekturen (LOD, Material/Unterwasser,
Dampf/Ablauf) und die E99-Wandkorrektur. Isoliert --solo --volume,
Seed 42, 1280×720, passende eingefrorene Assets. Alle sechs Prozesse
Exit 0, PNG-Integrität und vollständige Log-Audits bestanden,
keine erkannten Shaderfehler. Vor diesem nativen Lauf sind
335 integrierte Tests ohne Fehler, 9 ignoriert, gemeldet.
[Sanitierter technischer Audit](E108-b5208d7/metrics.json).
Keine persönliche Speicherung, kein vergleichbarer Performanceversuch.

## Gleicher tatsächlicher Aufbau, Gegenprüfung zum alten Bildstand

| Szene | alter Build 19072b4 | neuer Build b5208d7 |
|---|---:|---:|
| Küste 46° Licht, Wasser-Meshes | 40 | 45 |
| Küste 12° Licht, Wasser-Meshes | 40 | 45 |
| wirklicher Flug, Wasser-Meshes in Luft | 31 | 45 |
| Boden-Durchquerung, max. Wasser-Meshes | 41 | 45 |

Identischer Seed, tatsächlicher Küsten-Mittelpunkt, 176,5002 m³
geprüfte vorbereitende Freilegung, 0,395 m flaches / 2,165 m tiefes
Wasser, 1,377 m erhaltenes Randeis. Im neuen Flugstand betrug die
tatsächliche maximale Beobachtungshöhe 12,489 m über Bett bei
aktivem regulärem Jetpack-Schub, **45 Wasser-Meshes**, davon im
letzten protokollierten Luftmoment 14 mit sichtbarem Grobfeld als
Owner. Die rechteckigen trockenen Lücken im Wasserinneren sind im
neuen Flugbild beseitigt; zusammenhängende bläuliche Fläche,
erkennbare weiche Wellen-/Glanzvariation und weiterhin freier
trockener Uferabschnitt. Die direkte Lichtprobe zeigt die gleiche
Geometrie mit nachvollziehbar kühlem 46° bzw. warmem/dunklerem 12°
Licht und einer lesbaren Wasserfläche in beiden Fällen. Keine
zweite Planetenkugel oder neue Wasser-Kollision.

[Küste vorher/nachher und beide echte Flugperspektiven](E108-b5208d7/coast-ab.png).
Die Standkamera und Lichtwinkel sind gleich; Flugbilder stammen
aus echten Bewegungsfolgen mit nicht exakt gleichen Höhen, daher
keine pixelgenaue Flug-/Performanceaussage.

## Durchwaten, tatsächliche lokale Unterwasseratmosphäre

Normaler Lauf, keine Teleportation nach einmaliger Positionierung:
Submerged → Wading → Dry, ohne Bett-Durchdringung. Die tatsächliche
Fog-Komponente ist während der aktiven Unterwasserphase protokolliert
(Frames 31, 51, 71, 91), nachfolgend im Wading und am trockenen Ufer
entfernt. Frame 104 zeigt nach der asynchronen Terrain-Publikation
echte Unterwasser-HUD-Anzeige und sichtbar blau gedämpfte Wand,
Frame 120 tatsächliches Wading ohne Unterwasser-Fog-Tönung,
Frame 176 trocken. Die sehr frühen Frames 64–96 sind durch
Render-/Asset-Publikation noch häufig Sternhintergrund; sie
werden **nicht** als Sichtabnahme ausgegeben. Die ergänzende
Prüfszene hält den wirklichen tiefen Stand künftig länger fest.
[Echter Unterwasser-/Wading-/Trockensequenz-Vergleich](E108-b5208d7/coast-motion.png).

## Dampf und Ablauf

- Tatsächlicher gewöhnlich gekaufter großer Flammenwerfer:
  neue direkt bestätigte 0,149418 m³ während der realen Haltephase,
  maximal 2 Dampf-Entities. Der Dampf war in der aktiven
  Bildfolge trotz neuer Optik nur äußerst schwach/teilweise
  nicht eindeutig sichtbar. Die ersten bestätigten Effekte
  treten auf, ehe die Szene komplett gerendert wurde; spätere
  tatsächliche FPS-Bilder zeigen Wand, Wasser, Werkzeug und
  Belege, aber kein zweifelsfreies Steam-Sichturteil.
- Separater bewusst beschleunigter thermischer Testimpuls
  über die normale Bestätigungs-/Beleglogik: unverändert neuer
  echter Abtrag 0,017625 m³, Beleg 2, zwei bestätigte Kontakte,
  kein verbliebenes Insel-Resteis, ein Steam- und ein
  Runoff-Entity. In Frame 112 und 144 ist eine weiche
  helle Dampffahne und die kleine cyanfarbene Ablaufspur
  an der tatsächlich freigelegten Stelle erkennbar. Damit
  ist die lokale Effektmaterial-/Ablauf-Sichtprobe positiv.
  Das ersetzt keinen gewöhnlichen Tool-Dampf-Nachweis.

[Direkte Steam-/Runoff-Frames in voller Auflösung](E108-b5208d7/steam-runoff.png).
Ergänzung `bc659c6` ist **nur opt-in Prüfablauf**: späterer
normaler echter Wärmestart nach geladenem Wasser, 2,4 Sekunden
gewöhnliche Host-Eingabe, gespeicherte tatsächliche Steam-Mittelpunkte
werden während der Live-Wirkung gegen Kamera-Viewport und
autoritative endliche Tiefenabfrage protokolliert. Keine erfundene
Wärme, Kontaktnachbildung oder Verschiebung der FX. Noch kein
neuer Build-Lauf auf dieser Diagnose-Ergänzung. Unterwasser wird
ebenfalls länger auf der tatsächlichen tiefen Auflage gehalten.

**Sichtstatus:** Die spezifischen rechteckigen Wasserlöcher und
die schlechte optische Trennbarkeit des Wassers sind im neuen
nativen Build behoben. Verbliebene schwarze Zipper am oberen
Geländerand gehören zu E99 und sind im echten Flug-/Laufbild
noch sichtbar. Normales heißes Steam-Trefferbild wird nochmals
gezielt geprüft; E108 bleibt zudem bis zu E107 offen.
