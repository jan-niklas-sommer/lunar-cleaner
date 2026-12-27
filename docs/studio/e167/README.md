# E167 — Blender-Roundtrip und echte native Bevy-Abnahme

Geprüfter Projektstand `d9bbde3` + E167-Studio-Dateien, Windows, Vulkan/RTX 5080, Bevy `0.20.1`, Blender **5.2.0 LTS, fbe6228777e7** (Build 14.07.2026). Kein Eingriff in Spiel, Balancing, Cargo, vorhandene Modell- oder Texturquellen. Es bestanden keine autoritativen .blend-Quellen im Repo; realer Roundtrip aus den bestehenden prozedural erzeugten GLB-Projektmodellen. Die native .blend-Eingabe wurde gesondert an einem neuen gepackten Ableger geprüft.

## Identische Kamera und echte Material-/Anker-Kontrakte

Aus jedem Original **zwei getrennte Blender-Prozesse** mit demselben Quellstand. Beide resultierenden GLBs und beide Originale in je eigener nativer Bevy-GPU-Szene geladen. Gleiche Kamera, Lichtsituation und Asset-Pose; kein Quellen-Rasterbild und keine angezeichnete Geometrie. Sechs Läufe mit jeweils vier echten 900×620 Renderbildern.

| Modell | Dreiecke | Anker | Benutzte Materialien | Texturrollen | A/B-GLB |
|---|---:|---:|---:|---:|---|
| Feuerzeug | 1.112 | 5 | 9 | 18 | identische Bytes |
| G-Klasse | 32.504 | 19 | 28 | 24 | identische Bytes |

Alle genutzten ursprünglichen PBR-Bildbytes blieben in den eingebetteten Exporttexturen SHA-256-identisch, alle Namen und lokalen/Weltmatrizen gleich innerhalb Floatpräzision. Größte GLB-Matrixabweichungen gegen Original 3,16e-9 / 1,15e-7; echter Bevy-Import bestätigt 0 / 5,96e-8. Die ursprünglichen GLB- und externen Trimtexturdateien waren nach allen Läufen SHA-256-identisch. Kein Anspruch auf binäre Identität gegenüber dem **Original**; Blender ordnet Geometrie und Knoten um und kann Tangenten neu generieren. In acht A/B-Rohbildpaaren RGB-pixelidentisch; kleine Differenzen Original/Export (mittlere absolute RGB-Abweichung 0,0296–0,780 auf 0–255). Nicht bloß den Ladeerfolg geprüft: Fassungen, Trim/ORM/Normal, warme Emissionsflächen, Fahrzeugglas, sichtbare Sitze, Radhäuser und Grille sowie Silhouetten in Fernsicht überprüft; kein erkennbarer verlorener Teil oder neuer Materialfehler. Sichtproben stammen aus vorhandenen Modellen, ohne dass E167 ihnen ein neues E226-Design zuschreibt.

### Vergleichstafeln (links Original · Mitte A · rechts B)

| | Vorderansicht | Rückansicht | Detail | Distanz |
|---|---|---|---|---|
| Feuerzeug | [Bild](tool-front.webp) | [Bild](tool-rear.webp) | [Ring/Metall](tool-detail.webp) | [Bild](tool-far.webp) |
| G-Klasse | [Bild](vehicle-front.webp) | [Bild](vehicle-rear.webp) | [Glas/Kabine/Grille](vehicle-detail.webp) | [Bild](vehicle-far.webp) |

Die Tafeln setzen 3×900×620 native PNGs nebeneinander (nur WebP-Kompression und Beschriftungsrand). [Pixelvergleich und Prüfsummen](view-comparison.json), [native Bevy-Logs](bevy-native.txt). EXE: SHA-256 `101831c6ab4b484b89fec73768de1920993dceda5eccbc5ae774fe716a5151f1`. Lokaler Rohordner `C:\dev\eisplanet-graphics-target\proof-e167-v2`; portabel gepackte GLB-Muster `tool-a/asset.glb`, `vehicle-a/asset.glb` dort, für die lokale E171-Paketprobe verfügbar. Rohmodelle und doppelte Texturen wurden nicht ins Repo kopiert.

- [Werkzeug A](tool-a-manifest.json) / [B](tool-b-manifest.json) / [Vertragsprüfung](tool-comparison.json)
- [Fahrzeug A](vehicle-a-manifest.json) / [B](vehicle-b-manifest.json) / [Vertragsprüfung](vehicle-comparison.json)

## CLI- und Fehlerprüfung

4/4 Standardbibliothekstests (Matrixkonvention, Ankernamen, inkompletter GLB-Header, fehlender Anker bei Wiederholungsvergleich). Reale .blend-Auswahl: [Manifest](tool-native-blend-manifest.json) belegt drei explizite Objekte inklusive zweier Vertragsanker, nur diese exportiert. Separate projektbasierte Dial-Animationsdatei: [Animation an](anim-all-manifest.json) mit Clip `E167_Dial_Check`, einem Rotation-Kanal am echten `Joint_Dial`, exportierter Dauer 1,03333 s; [Animation aus](anim-none-manifest.json) mit 0 Clips. Kein produktiver neuer Bewegungsablauf, keine Behauptung der abgenommenen Animation anderer Fahrzeuge.

Tatsächliche Negativaufrufe: [unbekanntes Objekt](bad-selection-failure.json) Exit 17, [fehlender Pflichtanker](bad-anchor-failure.json) Exit 3; bestehender Ausgabepfad Exit 2 ohne Überschreibung. Beide Fehlerberichte bestätigen unveränderte Quelle. Details und Übergabevertrag [Export-README](../../../tools/studio/export/README.md).

## Repro auf frischem Ausgabepfad (PowerShell)

```powershell
python -B -m unittest discover -s tools/studio/export -p test_*.py -v
$b = 'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'
$raw = 'C:\temp\e167-new-proof' # neuer Ordner
foreach ($kind in @('tool','vehicle')) {
  $model = if ($kind -eq 'tool') {'early/feuerzeug.glb'} else {'transport/g_klasse.glb'}
  $src = Join-Path (Join-Path $PWD 'assets/models') $model
  foreach ($id in @('a','b')) {
    python -B tools/studio/export/export.py --blender $b --source $src --out "$raw/$kind-$id"
    if ($LASTEXITCODE) {throw 'Export failed'}
  }
  python -B tools/studio/export/compare.py --source $src --a "$raw/$kind-a" --b "$raw/$kind-b" --out "$raw/$kind-comparison"
  if ($LASTEXITCODE) {throw 'Contract comparison failed'}
}
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_INCREMENTAL='0'
cargo rustc --locked --offline --example studio_e167 -j4 -- --cfg eisplanet_e167_audit
if ($LASTEXITCODE) {throw 'Native build failed'}
$target=(cargo metadata --offline --locked --no-deps --format-version 1 | ConvertFrom-Json).target_directory
$exe=Join-Path $target 'debug/examples/studio_e167.exe'
New-Item -ItemType Directory "$raw/bevy-r1"
foreach ($kind in @('tool','vehicle')) {
  $model = if ($kind -eq 'tool') {'models/early/feuerzeug.glb'} else {'models/transport/g_klasse.glb'}
  $exp="$raw/$kind-comparison/expected.toml"
  foreach ($id in @('original','a','b')) {
    $assets=if ($id -eq 'original') {Join-Path $PWD 'assets'} else {"$raw/$kind-$id"}
    $asset=if ($id -eq 'original') {$model} else {'asset.glb'}
    & $exe $kind $assets $asset $exp "$raw/bevy-r1/$kind-$id" *> "$raw/bevy-r1/$kind-$id.log"
    if ($LASTEXITCODE) {throw 'Native proof failed'}
  }
}
```

Für den separat geprüften .blend-Workflow das Projektwerkzeug noch einmal mit `--snapshot-blend` in einen neuen Ordner ausgeben; `fixture_animation.py` mit Blender CLI (`--background --disable-autoexec --python-exit-code 17 --python ... -- <snapshot> <neue .blend>`) erzeugt die optionale Animationstestdatei. Mit `--animation all` und `none` in neue Outputs exportieren. Mit `--object NOT_AN_OBJECT` und `--anchor NOT_AN_ANCHOR` die Fehlerpfade separat auslösen. Keine vorhandene Ausgabe überschreiben.

`pack_evidence.py` ist der optionale Pillow-basierte Belegpacker für die oben verwendeten Originalnamen, inklusive der drei zusätzlichen .blend-Manifestordner und Negativfälle; diese liegen im Originalbelegordner vor.