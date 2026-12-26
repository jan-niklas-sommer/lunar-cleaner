# E154 – native Sichtprüfung und GPU-Benchmark

**Integrierter Windows-Spielbuild, R2**, 26.12.2026. SHA256 der EXE:
24c8821a558cb46fd5eab933598a0f8b63be260ab522ede36fe369ded80764a5.
WESL SHA256: 347adf7c3a8b1ea7d19f6d7779b23232a58d85f18b1a63b1b78c1051170894b9.
1920×1080 physische Pixel, Vulkan, NVIDIA GeForce RTX 5080, Treiber 617.14.

## Sichtprüfung

R1 belegt die Zustände technisch, war aber als Bildabnahme unzureichend:
Die frühen Kalt-/Trockenbilder zeigten noch Himmel/HUD ohne Spielfläche.
Das wurde **nicht** als bestanden gewertet. R2 beginnt erst, wenn die
richtigen Modelle importiert sowie das feine Bodennetz am Objekt und an der
Kamera tatsächlich sichtbar bereit sind; mindestens 1,2 s stabile
Bereitschaft und Frame 480. Alle 16 R2-Spielaufnahmen bestanden ihre
phasenbezogenen technischen Prüfungen, wurden in nativen Bildern betrachtet
und die repräsentativen Phasen der korrigierten Kameras geprüft.

| Vergleich, jeweils off/on | Geprüfte Aktion und Wirkung |
|---|---|
| [Werkzeug Partner](tool-partner-on/native-motion.mp4) | Reale Host-Inbox-Aktionen eines ausdrücklich synthetischen Partners; Kaltstart → aktiver Brenner → Loslassen → Abkühlen → Aufheizen → heißer Werkzeugwechsel → erneute kalte Auswahl. Kein Netzwerk-/Koop-Beleg. |
| [Werkzeug Ego](tool-ego-on/native-motion.mp4) | Echte native Linksklick-Nachrichten, freigeschalteter Brenner, Treffer, geschmolzene Fläche. |
| [Unimog außen](vehicle-exterior-on/native-motion.mp4) | Normaler Kauf/Einsteigen/DriveIntent; Reviewkamera folgt dem tatsächlichen dargestellten Fahrzeug. Frost sichtbar am Tank-/Dachoberteil; Werte 209→202→20/255 bei echter Fahrt bis 26 km/h. |
| [Unimog innen](vehicle-cabin-on/native-motion.mp4) | Originaler nativer C-Kamerawechsel, echte Fahrzeuginstrumente und Kabine. Kein Frost auf Verglasung, Innenmaterial, Armaturen; Bilder und Mesh-Zustände geprüft. |
| [Gasleitung nah](pipe-on/native-motion.mp4) und [Anlagentotale](network-on/native-motion.mp4) | Tatsächlicher Verbrauch bei stehender Arbeit, tatsächlicher Hosttransfer: 0,016666667 l pro Tick, GasFlow-Bau-IDs 1,4,7. Nasswert 0→230→227 unmittelbar nach Transferende→0. Keine künstlich entleerten Tanks. Die Meldung „Kein Speicher für die Solarzelle“ in frühen Bildern ist die absichtliche Ablehnung einer verwaisten Zelle des bestehenden E74-Fixtures, **kein** Asset-/Shaderfehler. |
| [Stationsdach](station-roof-off/phase-station_cold.jpg) → [mit Frost](station-roof-on/phase-station_cold.jpg) | Tatsächlicher Hangar, erhöhte Review-Freikamera: leichter Frost auf vorhandenen oberen Dachfeldern, nicht auf Kanten/Innenhimmel. |
| [Werkbank aus](station-bench-off/phase-station_cold.jpg) → [an](station-bench-on/phase-station_cold.jpg) | Identisches intaktes Stationsinneres; kein Frost, keine Beleuchtungs-/Materialänderung an Werkbank, Deck, Geländer. |

Die echten PNGs wurden ohne Zuschnitt/Retusche als JPEG (Qualität 90, 4:4:4,
optimiert) archiviert. Die MP4s enthalten die tatsächlich angeforderten
nativen Frames und ihren beobachteten Zeitabstand (VFR, stumm, keine
Zwischenbildsynthese). Die Original-PNG- und MP4-Prüfsummen, Frame-IDs und
Archiv-JPEG-Prüfsummen stehen in [manifest.json](manifest.json).
Die großen Roh-PNG-Streifen und die isolierten Testprofile werden nicht ins
Repo aufgenommen. gzip-Logs enthalten unveränderte Prozess-Logs.
Die Zahlenwerte der visuellen Phasen stammen aus tatsächlich vorhandenen
MeshTags, gebundenen Wear-Materialien, autoritativen Spielern/Fahrzeugen
und GasFlow/MachineSupply. „confirmed_use“ ist der beobachtete Treffer-/
Flammennachweis dieser Testphase, keine behauptete Daueraktivität.

[image-checks.json](image-checks.json): unterstützende Messung an den
**unveränderten Original-PNGs**:

- Brenner-Mündungs-ROI: 107 warmrote Pixel unmittelbar nach Loslassen
  ausschließlich mit Wear; 0 in beiden Kalt-/Abkühlbildern und in allen
  passenden Off-Bildern. Die Glut ist von der tatsächlichen Flamme getrennt.
- Feste, streifend beleuchtete Leitungsoberfläche, 3.150 Pixel ohne Muffe
  oder Gaspartikel: P95 der mittleren RGB-Helligkeit 212,33 trocken,
  237,00 bei Transfer, 237,00 direkt nach Transferende, 212,33 abgeklungen.
  Rund 36,3 % der Pixel sind während des Transfervorgangs >8 Helligkeitswerte
  heller; nach dem Abklingen 0 %. 3.148/3.150 der RGB-Pixel entsprechen
  beim erneuten Trockenzustand exakt der Ausgangsaufnahme.
- Station innen: 210.000/210.000 Pixel des Werkbank-ROI identisch.
  Unimog-Kabine kalt: mittlere absolute RGB-Kanalabweichung 0,0347/255
  (174.000 Pixel). Zusätzlich FrostTop-/Innenmaterial- und Geometrieprüfung
  aller fünf Fahrzeugklassen und ihrer LODs in [vehicle](../vehicle/README.md).

Wear-Assets werden im Renderer nicht je Partikel vervielfältigt:
beobachtete Wear-Materialhandles sind aus tatsächlich verschiedenen
Quellmaterial-/statischen Maskenklassen abgeleitet; kein WearMaterial ohne
WearBinding an Partikeln; genau ein gemeinsamer Maskenatlas im On-Lauf.
Die Tests prüfen unzulässige Hitze-/Frost-/Kondensat-Tags und Restglut nach
Wechsel. Nicht gemessene Kanäle sind nicht als positives Ergebnis ausgelegt.

## GPU-Kosten in der aktiven Anlage

[Vergleich](gpu/comparison.json) · [1.890 rohe Samples als CSV](gpu/samples.csv) ·
[Exakte Vorher-GLBs](gpu/baseline-provenance.json).

Gleiche unveränderte R2-EXE für alle Bedingungen. Fixer Weltsamen
20261226, identischer Anlage-/Kamera-Hash 20261226-e8994593983698a7.
Je Lauf tatsächliche 7 Bauten, 2 Fahrzeuge, 2 Roboter, 29 importierte
Modellslots, echte Gasübertragung und zugewiesener, tatsächlich fahrender Helfer und arbeitender Unimog.
Deterministischer Simulationsschritt 1/60 s, nur im isolierten Review.
Ohne VSync und ohne Screenshotstreifen während der Messung; 120 Frames
Aufwärmzeit nach echter Szenenbereitschaft und je 210 unterschiedliche
GPU-Zeitstempel. Sämtliche ersten Samples bei Leseframe 600, letzte bei
809–813 durch asynchrone Diagnosedaten; sichtbare Szene und Kamera gleich,
dynamische Spielfortschrittswerte entsprechend leicht unterschiedlich.

| Bedingung, balanciert 3× | Median p50, ms | Median p95, ms |
|---|---:|---:|
| old: ursprüngliche zehn Fahrzeug-GLBs, Wear aus | 1,219584 | 1,531392 |
| off: neue Fahrzeug-GLBs, Wear aus | 1,230080 | 1,540608 |
| on: neue Fahrzeug-GLBs, Wear an | 1,383552 | 1,799936 |

Median der **gepaarten prozentualen** Änderungen Off→On: +12,23 % p50,
+12,35 % p95. Absoluter Unterschied der medians p50: +0,153472 ms.
Old→On (Materialgruppensplit + Shader), gepaarter Median p50 +13,44 %,
p95 +17,54 %. Die Rohdaten zeigen keine fehlenden/ungültigen Zeitstempel.

Der Messwert ist ein **einziger umschließender RenderGraph-GPU-Span**
mit echten Vulkan-Timestamps, nicht CPU-Durchsatz, nicht die künstliche
Simulatortickzeit und nicht die Summe verschachtelter Pass-Timer.
Er enthält die gesamte sichtbare native Graph-Szene einschließlich Licht,
Schatten, Geometrie und UI; ausgeschlossen sind GPU-Uploads/Prepare vor
dem Graph, CPU-Arbeit, Swapchain-Present und Screenshot-/Readbacks nach
dem Graph. Der Old-Lauf verwendet ausschließlich die zehn exakten
Git-Blobs aus 8f870da1a2e8fa745c139ade2c14e3b869461839 in einer isolierten
Kopie des unveränderten Rest-Assetbaums. Dadurch bleibt die frühere
Stationsgeometrie **nicht** als separate Alt-EXE verglichen. Kein globaler
Spiel-FPS-/Performancegewinn behauptet; nur diese angegebene Szene auf
dieser Hardware.

## Reproduktion

Aus dem passenden Checkout mit einer selbst gebauten aktuellen nativen EXE;
alle Ausgabeordner müssen neu/nicht vorhanden sein. Keine normalen Saves
oder Netzwerkverbindungen. PowerShell, beispielhaft:

~~~powershell
$exe="C:\dev\eisplanet-graphics-target\build-e154\eisplanet-e154-r2.exe"
$work="C:\dev\eisplanet-e154"
$root="C:\dev\eisplanet-graphics-target"
$ff="C:\dev\socialmedia\YANN\studio\node_modules\@remotion\compositor-win32-x64-msvc\ffmpeg.exe"
Set-Location $work
$cases=@("tool-ego","tool-partner","vehicle-exterior","vehicle-cabin","pipe","network","station-roof","station-bench")
foreach($case in $cases) {
  python -B tools/review/e154_wear.py --exe $exe --cwd $work --out "$root\repeat-$case" --only $case --wear both --width 1920 --height 1080 --dpi 1.5 --ffmpeg $ff --execute
}
# Erst nach den Sichtprüfungen, ohne eigene gleichzeitige Builds/Renderer.
python -B tools/review/e154_wear.py --exe $exe --cwd $work --out "$root\repeat-gpu" --phase perf --baseline-ref 8f870da1a2e8fa745c139ade2c14e3b869461839 --width 1920 --height 1080 --dpi 1.5 --backend vulkan --execute
$visual=$cases|ForEach-Object {"$root\repeat-$_"}
python -B tools/review/e154_bundle.py --visual $visual --perf "$root\repeat-gpu" --out "$root\repeat-archive"
~~~

Der Runner ohne --execute gibt nur den Plan aus. Für Archivierung wird
Pillow verwendet, für das echte VFR-MP4 FFmpeg; im Spiel werden keine
zusätzlichen Modelle oder Spielfortschrittswerte zu Testzwecken eingeführt.
Das opt-in Testbudget, feste Welt-ID und Reviewkameras bleiben auf den
expliziten frischen Solo-Review begrenzt. Das Spielerurteil und eine
Netzwerk-Coop-Abnahme sind davon getrennt.
