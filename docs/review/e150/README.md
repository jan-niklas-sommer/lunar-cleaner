# E150 · Bunsenbrenner: Frostline-Trim

**Vergleichsgegenstand:** Frühes, spielbares Handwerkzeug `bunsenbrenner`, Basis a0a6e49. Der ursprüngliche weiße Gehäuseblock hatte eine einfarbige aufgesetzte Fläche, keine lesbaren Werkstoffdetails und zwischen Deckel und Auslass einen sichtbaren Spalt. Keine Änderung an Reichweite, Spielwerten, Spielerpose oder Ankerposition. [Editierbare Quelle und Konventionen](../../../assets/materials/trims/common/README.md).

[Studiovergleich: vorher oben, nachher unten, drei identische Kameras](studio-comparison.jpg). Das sind **nicht** Ingame-Aufnahmen. Fixe Blender-5.2-Kamera, flache Seitenbeleuchtung und 4,1× weiter zurückgenommene Orthoprojektion. Vorher und nachher dieselbe GlTF-Importmethode. Die Nahansicht führte zu vier Korrekturen: Bogenlängen-UV statt angeschnittener Mantelnaht; Serviceplakette aus dem Flanschbereich; eigenständig gefasster Lüftungsdeckel mit durchgehend ungestanzter Kante; abgeschwächte Glanzkämme am Schweißbund.

## Messung am exportierten GLB

| Größe | Vorher | Nachher |
|---|---:|---:|
| GLB | 104 452 B | 162 432 B |
| Tatsächlich verwendete unterschiedliche Materialien | 6 | 6 |
| Deklarierte glTF-Materialien, inkl. unbenutzter Generatorpalette | 9 | 10 |
| Mesh-Primitiven | 9 | 11 |
| Von diesem Modell benötigte Atlasmaps | 0 | 3, zusammen 104 468 B auf der Platte |
| Berechnete GPU-Texel-Nutzdaten (RGBA8, ohne Treiber-Overhead) | 0 | 4 190 208 B inkl. aller 5 Mips (3 145 728 B ohne Mips) |

Auf 512 Dreiecken von Body, InsetBand, VentCassette und RetainingFerrule wird **derselbe** glTF-Materialindex verwendet. Keine neuen Modell-/Texturkopien pro Instanz. Dekorative Schlitze, Schrauben und Naht erzeugen keine zusätzliche Decal-Zeichenpassage. Der kleine Deckel und der verbindende Bund sind dagegen zwei echte zusätzliche Mesh-Primitiven. Keine separate Geometrie-LOD für dieses bestehende Handwerkzeug behauptet: Die Fernprobe prüft die tatsächlich weiter entfernte Geometrie und Textur-Minifizierung.

`python assets/materials/trims/common/check.py`: 4/4 UV-Charts mit gültiger UV-Fläche, normierten orthogonalen Tangenten und korrektem Vorzeichen; 18,40 / 22,00 / 19,70 / 31,10 px minimaler Registerabstand. Mittlere repräsentative Texeldichten (Median über die zwei lokalen Hauptachsen) 740 / 1050 / 920 / 966 px/m; Fasen am Grundkörper bis 523, kleinster Umfang am konischen Bund bis 1413. Maximale UV-Verzerrung je Chart (Quotient der Singulärwerte): 1,415 / 1,416 / 1,458 / 1,442; unter 1,5, auch an Fasen. Normalkanal positiv Z, alle vier pro Register extrudierten Randstreifen der drei Bilder exakt geprüft. Die 5 mip-Ebenen speichern zusammen 1 396 736 B pro Bild. Die vier Register belegen beim kleinsten Mip noch je 8 Texel davon je 1 Randtexel pro Seite.

## Reproduktion

- Studio, im unveränderten Checkout und im E150-Checkout wiederholen: `blender --factory-startup -b -P tools/review_trim_blender.py -- <absoluter-glb-pfad> <absoluter-ausgabepraefix>`; anschließend `python tools/review_trim_proof.py <ordner-mit-before-und-after-pngs> <ausgabe.jpg>`. Der Prüfcode wird in beiden Fällen aus E150 geladen.
- Spiel, aus dem jeweiligen Checkout (für vorher ein unverändertes Binary/Asset-Set): `EISPLANET_REVIEW_CASE=tool:bunsenbrenner` oder `tool-partner:bunsenbrenner`, `EISPLANET_REVIEW_SIZE=1280x720`, `EISPLANET_REVIEW_FRAMES=480`, `EISPLANET_REVIEW_PNG=<neuer absoluter Pfad>`. Mit eigenem LOCALAPPDATA-Profil und `eisplanet --solo` starten. Ein Render des Einzelmodells ersetzt diesen Test nicht.
- Isolierter Zusatzcheck mit echten Bevy-Shadern und derselben Mip-Behandlung: `EISPLANET_REVIEW_TRIM=front` oder `rear` / `side` / `angle:145` setzen, dann `cargo run --example review_models -- models/early/bunsenbrenner.glb <neuer Präfix>`. Die zwei gleichzeitigen nativen Kameras liegen mit identischem Azimut auf 2,85 bzw. 14,25 Bounding-Radien Abstand.

## Nativer Abnahmenachweis

- [Aktive Werkzeugbenutzung im Spiel: Ego und Partner](gameplay-comparison.jpg). Links vorher, rechts nachher; in beiden Paaren gleiche Kamera, Bild 480. Das Spiel hat bei 1280×720 logischen Pixeln und 150 % Windows-Skalierung 1920×1080 Pixel gespeichert. Die Ausschnitte stammen aus dem jeweils gezeigten Bild. Der Partner ist der synthetische Gast im echten Solo-Spiel, kein Netzwerkverbindungstest. Zu frühe Testaufnahmen ohne sichtbares Werkzeug wurden verworfen.
- [Nativer PBR-Vergleich: vorne/hinten, nah im Streiflicht und fern](native-material.jpg). Die gefasste Lüftung bleibt aus der Distanz lesbar, der nahe Rand hat keine durchlaufenden Lochstreifen; kein sichtbarer Registerübergriff im Streiflicht. Zusammen mit dem [Studiovergleich](studio-comparison.jpg) sind dies die drei kompakten, aus Originalaufnahmen zusammengesetzten Bildnachweise. Kein Foto einer flachen Atlasvorschau ersetzt die Spielprobe.
- [Gekürztes Originalprotokoll der vier Spielläufe und der acht Modellsichten](native-log.txt): Vulkan, GeForce RTX 5080, Treiber 617.14. Auf allen drei neuen Materialbildern zur Laufzeit je 5 Mips: 512, 256, 128, 64, 32. Die vier Spieltests bestätigen den Werkzeugtreffer und frisch aufgetautes Eis. Die auf beiden Ständen gemeldete systemweite Vulkan-Overlay-Warnung blockierte keinen Lauf.
- `cargo test --locked --offline --example review_models trim_mips`: 2 bestanden; `cargo rustc --locked --offline --bin eisplanet -- --cfg eisplanet_e150_audit` und der entsprechende Build von `--example review_models` erfolgreich. Geprüfte Spiel-EXE SHA-256: `0d907f61b0baf74825bb3d7627e48c5afee52ff6d7aad02698dbbe3bbd47eb4c`.
- Zur Montage der echten Bildpaare `python tools/review_trim_proof.py <original-png-ordner> <vergleich.jpg> gameplay` bzw. `native`. Keine Rohbildduplikate im Repository. Laufzeit-, Modellsicht- und Blender-Nachweise sind ausdrücklich getrennt; die Fernsichten sind kein Beleg für neue reduzierte Geometrie-LODs.
