# E173 — Modell-Lint: technische und visuelle Belege

Geprüfter Startstand `1219ef7` + E173-Werkzeuge, Python 3.14.7/Pillow, Windows, Bevy 0.20.1. Tool-only, keine Spiel-, Cargo- oder Asset-Änderungen.

## Echter vollständiger Assetkatalog

**73/73 GLBs** ohne kritischen statischen Befund; **287.172 Dreiecke**, 8 existierende LOD-Paare mit identischen Ankerhierarchien und lokalen/Weltmatrizen. Die RGBA8-/Zstd-KTX2-Texturen des E92-Naturkatalogs (10 Dateien) vollständig dekodiert; PNG/JPEG-Texturen ebenso tatsächlich validiert. In den realen industriellen Trimmodellen **3.011** wiederholte exakte UV-Dreiecke unter dokumentierter Trim-Policy erkannt und nicht fälschlich als Fehler verworfen.

**Ehrliche Grenzen und Restbefunde:**
- 73 Legacy-Modelle ohne E167-Manifeste oder expliziten physischen Größenvertrag: Quellmaßstab nicht nachweisbar, jeweils 1 Warnung. Keines wird deswegen als falsch bezeichnet. Der positive E167-Export dagegen hat 0 Warnungen.
- 13 zusätzliche `UV_STACK_REVIEW`-Sichtflags (nicht als kaputte UVs ausgegeben).
- **1 echter Teilkollaps**: `nature/models/grass_a.glb`, `Ground/Grass_Large_Extruded`, Material `Grass / matte cool palette`, Primitive 0: 300/516 geometrisch nichtdegenerierte Dreiecke haben kollabierte UVs. Vorhandenes Altasset, möglicherweise absichtliche UV-Kante der Extrusion. Das ist **nicht** als behoben oder visuell korrekt bestätigt. E168/E188 bzw. künftiger Natur-/Art-Sichttest sollte in Streiflicht an den Kanten prüfen und nur bei sichtbarem Fehler das zuständige Asset revidieren. Keine fremde Modellarbeit ändern.
- Alle 73 Modelle enthalten bewusst außerdem `VISUAL_REQUIRED`: statisches Ergebnis ist keine Aussage über Clipping/Z-Fighting oder vollständige Visuell-/Bewegungsabnahme aller Altassets.

[Gesamter strukturierter Katalogbericht](catalog.json) mit pro Modell Objekt-, Material-, Anker- und Maßbefunden; [Integritätsbeleg](source-integrity.json) über **1.210** vor/nach unveränderte Assetdateien.

## Falsifizierbare Defektbeispiele und CLI

Reales aus E167 exportiertes Feuerzeug mit eingebetteten Texturen (1.112 Dreiecke, SHA-256 `59ad25e427428d327620cb7fb14354d2eb4d080ad3e9eb3d02d3f29b3d435017`) ist positiv. **70** exact gestapelte Trim-UV-Dreiecke korrekt akzeptiert, 0 kritische Befunde, 0 Warnungen.

[Reale Fixture-Prüfung](fixture-report.json): 14/14 Fälle erfüllt, davon ein echter positiver und 13 absichtlich fehlerhafte Modell- bzw. Manifestkopien. Zusammen mit 8/8 isolierten Decoder-/Ankertests.

| Fehlerkopie | E173 erkennt |
|---|---|
| Normalvektor Null / NaN | NORMAL_INVALID |
| Vollständig kollabierte / fehlende UV | UV_EMPTY / UV_MISSING_OR_INVALID |
| Fehlender Bildpfad / kaputter Bildinhalt | TEXTURE_INVALID |
| Ungültiger Materialindex | MATERIAL_REF |
| Fehlender Griffanker | ANCHOR_REQUIRED |
| Um Faktor 100 falscher Modellmaßstab | UNITS_DIMENSION |
| Falsche Authoring-Einheit / Achse | UNITS_MANIFEST / AXES_MANIFEST |
| Unpassender Artefakthash | MANIFEST_ARTIFACT |
| Falsche Ankerdaten im Manifest | MANIFEST_GLB |

CLI tatsächlich aufgerufen: [Positivfall](cli-valid.json) Exit 0; [UV-Defekt](cli-invalid.json) Exit 1; gleicher Berichtspfad Exit 2, vorheriger Report-Hash unverändert. Separate reale Fahrzeugkopie: Fahreranker um **0,10 m** verschoben; der Vergleich mit Referenz ergibt [LOD_ANCHOR_CONTRACT](cli-shifted.json) (Pfad `Ground/Joint_Chassis/Seat_Driver`, Exit 1). Weder Fahrzeugquelle noch Griff-/Trim-Materialien geändert. Alle manipulierten GLBs lokal außerhalb des Repositories, aus `fixtures.py` reproduzierbar.

## Native Probe der tatsächlich statisch bestandenen, texturierten Trim-Geometrie

Eigenständiger neuer nativer Bevy-Lauf bei E173 mit dem bereits geprüften `examples/studio_e167.rs`-Programm (EXE-SHA256 `101831c6ab4b484b89fec73768de1920993dceda5eccbc5ae774fe716a5151f1`, erneut verifiziert). **E167_NATIVE_PASS**, 5 echte Anker, 0 Matrixabweichung, 9 Materialnamen, 18 geladene Texturrollen, 4 GPU-Bilder nach 35 Warm-up-Frames. [Native Log-Auszüge](bevy-native.txt). Die [Ansichtstafel](native-trim.webp) setzt echte 900×620 Renderbilder mit Beschriftung zusammen; nur WebP-Codierung. [Bildherkunft](native-proof.json) mit SHA-256 der Rohbilder.

Gesehen: optische Ringfassung, Metall-/Normalmap-Streifen, der warme Einsatz, UV-Materialwechsel an Vorder-/Rückseite und die Gesamtsilhouette in Distanz sind im echten Renderer vorhanden. Keine neu hinzugekommene offensichtliche Durchdringung oder sichtbare Lücke in diesen vier Ansichten. **Diese statischen Kameraansichten ersetzen keine zeitliche Prüfung auf Flimmern und kollisionsfreie Bewegungsbahnen.** Der Linter dokumentiert dies auch bei Pass. Bestehende E148/E154/E155-Material- und Bewegungsproben sowie [E167-Vergleich](../e167/README.md) bleiben zusätzliche Evidenz.

## Reproduzieren

```powershell
python -B -m unittest discover -s tools/studio/lint -p test_*.py -v
python -B tools/studio/lint/lint.py --catalog assets --report C:\temp\e173-new-catalog.json

# Zuerst ein neues echtes E167-Exportartefakt erzeugen (nicht aus einem Screenshot):
$b='C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'
python -B tools/studio/export/export.py --blender $b --source assets/models/early/feuerzeug.glb --out C:\temp\e173-new-tool --anchor Grip_R
python -B tools/studio/lint/fixtures.py --source C:\temp\e173-new-tool\asset.glb --manifest C:\temp\e173-new-tool\manifest.json --out C:\temp\e173-new-fixtures
python -B tools/studio/lint/lint.py --glb C:\temp\e173-new-tool\asset.glb --manifest C:\temp\e173-new-tool\manifest.json --report C:\temp\e173-new-valid.json
python -B tools/studio/lint/lint.py --glb C:\temp\e173-new-fixtures\collapsed_uv.glb --require-anchor Grip_R --report C:\temp\e173-new-invalid.json
# Erwartet: Exit 1 bei letzter Zeile.
cargo rustc --locked --offline --example studio_e167 -j4 -- --cfg eisplanet_e167_audit
$target=(cargo metadata --offline --locked --no-deps --format-version 1 | ConvertFrom-Json).target_directory
$exe=Join-Path $target 'debug/examples/studio_e167.exe'
& $exe tool C:\temp\e173-new-tool asset.glb docs/studio/e167/tool-expected.toml C:\temp\e173-new-native
```

Neue Pfade nutzen. `studio_e167` ist das bestehende echte Renderer-Beispiel, bewusst nicht dupliziert. Der lokale Rohbelegordner ist `C:\dev\eisplanet-graphics-target\proof-e173-v3`; die reproduzierbaren Fixture-Kopien sind unter `proof-e173-v2/fixtures`. Schnittstelle und Grenzen: [Werkzeug-README](../../../tools/studio/lint/README.md).