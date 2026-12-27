# E108 – nachgeladene Unterwasser- und Steam-Sichtprobe b01475f

**2/2 native technische Prüfungen bestanden.**
Echter isolierter Bevy-Build `b01475f`, SHA256
`9414F781A2E0858DFDCFADC1996BD6CC833315FD989598A3AFBF3684E1F6CC34`,
Seed 42, 1280×720, passende Assets; `coast:steam` 420 Frames,
`coast:walk` 500 Frames; beide Prozesse Exit 0, PNG-Integrität,
vollständige Logs, 48 bzw. 58 echte Sequenzbilder. Keine
persönliche Speicherung, kein Systemton-/Performanceurteil.
[Sanitierte Messwerte](E108-b01475f/metrics.json).

## Unterwasser – sichtbarer Zustand jetzt zuverlässig nachgewiesen

Das spätere Startsignal der isolierten Prüfbewegung lässt die
tatsächliche tiefe Auflage unverändert bestehen, bis Terrain und
Wasser vollständig erschienen sind. 45 echte Wasser-Meshes,
gleiche freigelegte Küste (176,5002 m³). Echte negative relative
Fußhöhe im tiefen Wasser −3,616 m, anschließend Wading −3,186 m
und Dry −1,457 m. Fog-Komponente wirklich aktiv unter Wasser,
noch in Frame 191, später entfernt. Kein Eingriff in die
normale Fortbewegung, kein Jetpack. Das Bild in Frame 144 und 176
zeigt deutlich blaue optische Dämpfung des Bodens/der Wand,
Frame 240 Schmelzwasser ohne Unterwasserfärbung, Frame 328
trockenen, weiterhin begehbaren Grund. [Tatsächliche Bewegungsbilder](E108-b01475f/walk.png).
Die bekannte E99-Oberflächennaht am oberen Rand bleibt getrennt.

## Normaler heißer Treffer – echte Wirkung, sichtbar zu schwacher Dampf

Tatsächlicher Kauf des großen Flammenwerfers, erst **Frame 150**
normaler Wärmestart nach gemeldeter Publikation aller 45
Wasser-Meshes, 2,4 Sekunden gewöhnliche Host-Tool-Haltephase;
kein zusätzlicher beschleunigter Wärmeeintrag nach dem bereits
bekannten Küsten-Aufbau. 0,112064 m³ zusätzlicher tatsächlicher
Abtrag, maximal zwei echte bestätigte Steam-Entities. Keine
Ablaufspur in diesem speziellen Dampf-Fall beabsichtigt.

Alle **14/14** während der tatsächlichen Wirkung gemessenen
Steam-Mittelpunkte sind im echten Kamera-Viewport; endliche
autoritative Strahlabfrage zum tatsächlichen Mittelpunkt meldet
in jedem Fall `solid_before=None`. Entfernung 5,5946–5,8102 m,
projizierte Mittelpunkte x587–590, y251–299 in 1280×720.
Die Reihenfolge der y-Werte folgt dem wirklichen Anstieg der
Dampfkarte. Es ist also nicht einfach ein außerhalb des
Bildausschnitts liegender oder physikalisch von fester
Masse verdeckter Kontakt. Der separate Prüfstart-Marker wird
nicht als zusätzlicher Kontakt gezählt.

Unveränderte native Screenshots bei gleicher Kamera, Frame 144
vor normalem Wärmestart als Referenz. Die projizierte
108×112-Pixel-Region x535..642, y220..331 enthält die echten
Steam-Mittelpunkte. Differenz der sRGB-Luminanz
0,2126 R + 0,7152 G + 0,0722 B zum Referenzbild:
Frame 152 maximal +1, Frame 160 +1,7874, jeweils **0 von 12.096**
Pixel über +6. Erst Frame 184 maximal +10,3398 und 327 Pixel
über +6, Frame 192 maximal +8,2086 und 374 Pixel über +6.
Nicht als reine Dampffläche interpretieren:
auch laufende optische Wasserwellen oder reale kleine Schmelz-
Änderungen können einzelne Pixel beeinflussen. Bei direkter
Betrachtung bleibt das Dampfsignal zu Beginn kaum lesbar.
[Unveränderte Steam-Frames und beschriftete Ausschnitte](E108-b01475f/steam.png).

Die plausible konkrete Schwäche: initial sitzt die **Mitte**
der kreisförmigen Dampfkarte nur 0,05 m radial über der
Kontaktoberfläche, obwohl die vertikale Halbausdehnung etwa
0,22 m beträgt; große Teile beginnen im Boden oder
benachbartem transparentem Wasser und werden in den ersten
Bildern optisch abgeschwächt. `551d4f8` setzt ausschließlich
die visuelle Kartenbasis an den wirklich bestätigten Kontakt
(Halbhöhe +0,015 m), hebt die Anfangsopazität begrenzt an,
prüft die Lage während der gesamten Lebenszeit. Kontakt,
Bestätigung, Wärmewirkung, Reichweitenprüfung und
Partikelbudget unverändert; kein Tiefentest-Override.
**Diese optische Korrektur ist noch nicht Gegenstand dieses
Builds oder Laufs.** Erneuter echter A/B-Test und Sichtprüfung
der normalen Dampfkarte erforderlich. Wasser-/Unterwasser-
und bestätigte Ablauf-Sichtnachweise aus b5208d7 bleiben gültig.
