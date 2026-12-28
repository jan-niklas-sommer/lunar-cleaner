
# E81 Homebase – isolierte Cozy-Bauformreferenz

**Neuer visueller Autoren-Kandidat**, keine bisherige Standalone-GLB ersetzen. Die produktive Station entsteht weiterhin aus der autoritativen E80/E81-Geometrie in `src/game/home_base.rs` und `src/models/home_base.rs`. Diese drei GLBs dürfen noch nicht als universeller Boden, Kollisionsmodell oder neue Spielstation bereitgestellt werden. Keine Änderung an Laufzeit, Animationen, Save/Netz, anderen Assetpaketen oder Ticketstatus.

## Reale Konstruktionsmaße und Referenz

Die Maße werden aus `docs/abnahme/E129-E130-station-authoring.toml`, metadata.e81_home_settings, gelesen. Basis: tatsächliche eingefrorene Standardwelt Seed 42, Radius 2000 m. Achsen +X rechts, +Y radial oben, -Z Rampenausgang, Ursprung kanonischer E81 Homebase-Root:

- Deck 12,0 × 14,0 m, Oberkante +2,8 m, 0,25 m vertikale Dicke.
- Dachplatte 12,0 × 14,0 m, Unterkante +5,25 m, Oberkante +5,45 m; nominelle freie Deckhöhe 2,45 m. Seitlich offen.
- Ausgangsrampe Breite 4,0 m, Z -17,0 bis -7,0 m, vertikal 0,25 m dick. Fußhöhe aus exakt gleicher Radius-/Sehnenformel wie E81: sqrt(R² - 17² - 2²) - R - 0,03 ≈ -0,10325 m. Die Rampe ist eine echte lineare Fläche, keine gedrehte Flachplatte; Anschluss Deck/Rampe gemeinsame Kontur ohne innere doppelte Abschlussflächen.
- Vier quadratische durchgehende Stahlstützen, Zentren (±5,65, ±6,65) m, maßgebender Körper 0,30 m. Fußplatten 0,405 m Quadrat, Fußanpassung an die nominale Radialkrümmung und unveränderter Auflagerbereich im Eis. Unter Deck 2,55 m nominell freie Höhe.
- Geländer wie E81 auf Außenkante bzw. Rampenachse x = ±2,10 m, Handlaufkote lokal +1,05 m, Dicke 0,10 m. Keine Querverbindung in den 4-m-Zugangsweg. Die tatsächliche Startkrümmung und dynamische Tau-/Bodenhöhe bleiben ausschließlich produktiv.
- Werkbank am ursprünglichen Zentrum (-4,4; +4,5), 2,0 × 0,8 × 1,1 m. Statisch offenes Servicefach ist visueller Modellzustand, die tatsächliche Serviceklappe bleibt Runtime-Vertrag.

Projektreferenz: vorhandene `assets/models/home_base/README.md`, `docs/review/e81/menu-after.jpg` und Cozy-Oberflächenstudie `docs/studio/cozy/trims-station/Station-Vergleich.jpg` / `cozy-detail.jpg`, zusätzlich die genehmigte Vegetations-Feldbuch-Probe. Keine Kopie der Studio-Texturen: eigenständige verformungsfreie Geometrie im gleichen Elfenbein/Mineralmint/Petrol/Apricot-Familienstil und unveränderter Raum-/Funktionsbezug.

## Gestaltungsentscheid

Warm matte Isolier-Dachkassetten, weiche mintfarbene Lauf-/Parkflächen und apricotfarbene Ränder, deutlich lesbare offene Fahr-/Laufachse, geschlossene dunkle Deckunterseite. Materialsegmente sind tatsächliche gemeinsam begrenzte Dreiecksflächen und nicht überlagerte, coplanare Decals. Farblich integrierte umlaufende Stützenkanten und sichtbare Auflager. Handlauf und Knieholm sitzen an durchgehenden posts; die gesamte Rampe bleibt zugänglich. Eigene enamelartige Homebase-Plakette an der hinteren Geländerinnenseite (zwischen zwei Posts und baulich im oberen Handlauf), Frontplakette sitzt wenige Millimeter in der Dachfaszie. Schrift aus originalen einfachen geometrischen Glyphen direkt in der sichtbaren Plakettenmaterie, kein schwebendes Alpha-Quad, keine externe Schrift. Das tiefe Gehäuse der warmweißen Leuchten sitzt in der Dachhaut und die Linse ist in ihrer Halterung eingesetzt; reine emissive Darstellung im GLB, keine zusätzliche Spiellichtquelle. Der Werkbankkörper besitzt echte Fachböden und offenen Servicebereich, robuste eingerahmte Schubladen und statusfarbigen Tisch-Inset.

LOD0/1/2 behalten sämtliche tragenden Teile, Maßgrenzen, Markierungen, Laufwege, Materialkonturen und Plaketten. Sie reduzieren echte Detailgeometrie durch Chamfer-Tessellation und Weglassen kleiner Fuß-/Tischfastener (keine Änderung von Gameplay oder Kontaktflächen). Absoluter Modell-AABB ist in allen drei LODs identisch. Native Crossfade- und Performanceprüfung ausstehend.

## Reproduzieren und unabhängig prüfen

```powershell
python -B art/infrastructure/base/build.py
$env:PYTHONPATH = '<isolierte Umgebung mit numpy und Pillow>'
python -B art/infrastructure/base/verify.py
```

Der Generator nutzt ausschließlich Python-Standardbibliothek und den projektinternen `tools/model_art.py`-Baukasten. Der Prüfer liest anschließend die tatsächlich exportierten GLB-Dateien (nicht die Generator-Objekte), inklusive Chunk/Buffer/Accessor-Grenzen, Flächen-/Normalen-/Indexvalidierung, globalen Triangeldubletten und quantisierter 10-µm-Kantenprüfung der gemeinsamen geschlossenen Deck-/Rampen-, Dach-, Stützen-, Schilder-/Arbeitsplatten-Konturen. Exakte Deck-/Dach-/Fußplatten-/Stützenmaße, Rampenober-/Unterkanten, Handlaufhöhe; konservative Dreiecks-AABB-Prüfung aller exportierten Geometrien gegen tatsächlich offene zentrale Deck-, Unterdeck- und rampenrelative Laufvolumen. Das ist **Nominalgeometrieprüfung**, nicht universelle Kollisions- oder Bewegungsfreigabe. Die bei der ersten Prüfung erkannte offene Plakettenkante nach Rundung der Glyphenrasterpunkte wurde korrigiert und die finale gesamte Prüfung wiederholt.

`manifest.json` enthält einzelne Datei-SHA256 und gemeinsamen geordneten Triplet-Hash, gemessene Maße, Dreiecke und Prüfergebnisse. `review/overview.png`, `front.png`, `rear.png`, `underdeck.png`, `entry.png`, `bench.png` sind unabhängige Tiefenpuffer-Darstellungen der tatsächlichen exportierten GLB-Daten; `lod_compare.png` zeigt alle drei LODs bei gleicher Kamera. Keine nachgebaute Ingame-Aufnahme oder erfundener echter Beleuchtungs-/Schattennachweis.

Offene native Gates: E81-Import-/Material-/Lichtprüfung, Weg über echten Planeten-/Rampenfuß und unter Deck bei variablen Radien, freier tatsächlicher Spielkontakt an Dachüberhang, Geländern, Werkbank und Bewegung der realen Serviceklappe, Native Koop, Import und E239-LOD-Crossfade. Die Produktivstation erzeugt Höhe und Form aus der tatsächlich gespeicherten Runde und behält deswegen das Original-Runtime-Modell; diese Variante ist reine visuelle Referenz für eine künftige koordinierte Integration.

Alle Geometrien und Farben original aus dem projektinternen Modellbaukasten, keine Drittassets/zusätzliche externe Lizenz.
