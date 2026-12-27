# E174 · Geschützte LOD-Varianten

Diese Studio-Pipeline erzeugt bewusst konservative, prüfbare Kandidaten. **Sie ersetzt keine bestehenden Hand-LODs** und ändert weder Asset-Registry noch Spiel-/Physikzustand.

## Workflow

1. Original-GLB und seine Texturen lesen, lokale Hierarchie und tatsächliche Vertexdaten auswerten. Nur ausdrücklich freigegebene `object/material/mode`-Primitiven bearbeiten (siehe [Rezept](recipes.json)). Bewegliche Rad-/Lenk-/Kontroll-/Instrumenten-Joints, Rig/Morph-Daten, unbekannte Attribute, unklare Instanzen und alle nicht ausgewählten Primitive sind geschützt. `Joint_Chassis` ist beim Fahrzeug als benannter starrer Modellkörper ausdrücklich zulässig; seine Transformation und alle Nachfahren-Anker bleiben unangetastet.
2. Echter Blender-Hintergrundprozess: BMesh-Planar-Dissolve für UV-tragende Flächen, bei Farbflächen explizites Decimate-Collapse. Vorhandene Materialgrenzen, UV-/Normalen-Splits bleiben bei Planar-Dissolve strukturell getrennt. Nur neue reduzierte Teilgeometrie bekommt kleinere Indexdatentypen, sofern möglich. Kein pauschales Remesh, kein automatisches UV-Kleben, kein Ersetzen ganzer Kronen durch Kugeln.
3. Symmetrische BVH-Stichproben (alle Vertices und vier innere Samples pro Dreieck je Richtung), geometrische und UV-Abweichung, **genaue ursprüngliche UV-Rand-/Nahtkantenmenge**, Bodenkontaktpunkt-Gate, 7 geometrische Projektionsmasken mit IoU-Schwelle. Kandidaten einzeln ablehnen oder auf letzte geprüfte Variante/Original zurückgehen. Die Tests sind Näherungen und ersetzen keine visuelle Prüfung. In Masken werden Alpha-Texturen nur als durchgehende Mesh-Flächen betrachtet; beim Nadelbaum bleibt die vollständige texturierte Blattprimitive ohnehin exakt.
4. GLB neu packen, ausschließlich die ausgewählten, zulässigen Primitive austauschen. Byteidentische per-Primitive-Attribut-/Indexwerte aller übrigen Geometrie, Materialnamen/PBR-Faktoren, ursprüngliche Texturbytes samt KTX2-Mipketten, Animationen und gesamte Modell-Hierarchie erhalten. Kein Blender-Import/Neucodierung der KTX2-Bilder. Auf echter Ausgabedatei E167-Manifest-v1 neu erstellen, E173-Lint anwenden und die **Modellwurzel-bezogenen** Anker aller Varianten gegen das Original vergleichen. Nur monotone Dreieck- und Mesh-Payload-Einsparungen aufnehmen.
5. Native Bevy-Probe `examples/studio_e174.rs` zeigt alle tatsächlich geladenen Kandidaten bei **derselben** Kamera, dann heraus- und zurückfahrende Kamera mit Hysterese. Die Stufen werden vorher jeweils sichtbar warm gerendert, um Shader-/Texture-Pipeline-Anlauf nicht für eine Änderung der Modellgeometrie zu halten. Erst nach echter Sichtprüfung die Kandidaten mit `curate.py` explizit freigeben. Dieses Programm kopiert nur die ausgewählten reduzierten GLBs und tatsächlich benötigten Texturen in ein neues Studio-Verzeichnis und prüft das endgültige Paket erneut mit E173.

## Reproduktion (Windows/Python 3.14)

Blender 5.2.0 LTS als lokales Hintergrundprogramm, Pillow für Masken und Evidenz, Python 3.14 `compression.zstd` für E173-KTX2; kein neuer Cargo-Dependency-Eintrag. Bereits vorhandene Assetquellen genügen.

```powershell
$blender = 'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'
python -B -m unittest discover -s tools/studio/lod -p test_*.py -v
$raw = 'C:\temp\e174-new-proof' # neuer Ordner AUSSERHALB der Assetquelle
python -B tools/studio/lod/generate.py --asset-root assets --out $raw --blender $blender
python -B tools/studio/lod/regression.py --vehicle "$raw/vehicle" --original assets/models/transport/g_klasse.glb
New-Item -ItemType Directory "$raw/vehicle/qa"
Copy-Item assets/models/player/host_seated.glb "$raw/vehicle/qa/host_seated.glb"
cargo rustc --locked --offline --example studio_e174 -j4 -- --cfg eisplanet_e174_audit
cargo test --locked --offline --example studio_e174
$target = (cargo metadata --offline --locked --no-deps --format-version 1 | ConvertFrom-Json).target_directory
$exe=Join-Path $target 'debug/examples/studio_e174.exe'
$native='C:\temp\e174-new-native' # ebenfalls neu
New-Item -ItemType Directory $native
foreach ($model in @('vehicle','tree','machine')) {
  & $exe "$raw/$model" "$raw/$model/viewer.toml" "$native/$model" *> "$native/$model.log"
  if ($LASTEXITCODE) {throw 'Native proof failed'}
}
```

`generate.py --kind vehicle --kind tree` beschränkt die Aufträge; `--recipe` gibt ein selbst geschriebenes JSON mit denselben Feldern vor. Ausgabepfade werden nie überschrieben. `lod.json` enthält alle Entscheidungen, auch abgelehnte Einzelprimitiven bzw. ganze Stufen, SHA-256, native Stufenvorschläge und tatsächliche Fehler. Rohdaten liegen ausschließlich im isolierten Ausgabeverzeichnis. `probe_candidates.py` ist ein optionaler technischer Explorationshelfer (nicht automatisch zugelassene Kandidaten).

Für die dokumentierte Reproduktion dieses Standes `pack_proof.py --data <finaler SHA-gleicher Lauf> --previous <tatsächlich gerenderter Lauf> --native <Nativeordner> --dest <Dossier>`. Dieses Belegskript erwartet bereits den absichtlich schlechten Elternanker-Gegenbeleg unter `vehicle/bad-parent-r2` (mit `regression.py --bad-dir bad-parent-r2` erzeugbar). Dossier anschauen; **nur** dann lokal kuratieren:
```powershell
python -B tools/studio/lod/curate.py --data $raw --native-proof C:\temp\e174-reviewed\native-proof.json --asset-root assets --out assets/studio/e174-new --report C:\temp\e174-package-lint.json --approve-reviewed-native
```

## Übergabe

- [Fünf tatsächlich abgenommene Varianten im Studio-Katalog](../../../assets/studio/e174/catalog.json); Original-URLs bleiben kanonisch, reduzierte Stufen sind direkt adressierbare Bevy-Asset-URLs. E188 und E189 können die Version-1-Daten lesen. Schwellwerte sind Vorschauregeln in **projizierter längster Modellausdehnung in Pixeln**, Rückwechsel bei 125 % des Hinwerts. Aus Maximal-Stichprobenfehler (e), Spanne (s) wird 0,8 Pixel tolerierter Fehler über (0,8s/e) begrenzt, zusätzlich durch konservative Rezeptobergrenzen. Kein fester Spielabstand, keine neue Balance-Variable.
- Mesh-Speicher = Summe real belegter, eindeutig verwendeter Geometrie-/Index-BufferViews in der GLB. GLB-Dateigröße und gemeinsame Bildbytes zusätzlich in Berichten. **Kein** gemessener GPU-VRAM-Wert, Drawcall-/FPS-Gewinn oder LOD-Streaming-Nachweis. Display-Auflösung und Kamera berücksichtigen; produktive Registrierung/Ladevorgänge implementiert das Kernteam.
- Der Modellwurzel-Ankervergleich nutzt E173 `compare_anchors`, nicht nur einen zu sich selbst passenden E167-Manifestvergleich. Der echte Regressionstest zeigt, dass ein billigerer LOD mit identischer lokaler Sitzmatrix und passendem eigenem Manifest trotzdem abgelehnt wird, wenn der Elternknoten die Weltpose verschiebt.
- [Native Abnahme, Kosten- und Regressionsergebnisse](../../../docs/studio/e174/README.md).