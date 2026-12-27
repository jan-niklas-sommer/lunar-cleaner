# Modellpipeline – Export bis native Sichtprüfung (E188)

**Abgenommen als eigenständiger Studio-Workflow, nicht als produktiver Modelltausch.** Zwei vollständige, voneinander unabhängige Durchläufe aus neuen Arbeits-/Ausgabeordnern mit tatsächlichen Blender-Exporten, E173-Prüfung, E174-LOD-Berechnung und nativen E175/E174-Bevy-Aufnahmen. Keine alten Modelle, Hand-LODs, Texturen, Materialbibliotheken oder Spiel-Dateien überschrieben. E191 bleibt beim Kernteam.

## Werkzeuge und Materialvertrag

| Schritt | Wiederverwendetes Werkzeug | Gate / Ergebnis |
| --- | --- | --- |
| 1. Quellen | [E92 Natur-Manifest](../../assets/nature/manifest.toml), [E168 Gruppenkatalog](../../assets/studio/nature/groups.toml), [E152 Fahrzeug-Trim-Bibliothek](../../assets/materials/trims/vehicles/README.md) | 55 Original-/Hilfsdateien und ihre SHA-256 vor/nach beiden Läufen kontrolliert. Kopien nur in isolierten Arbeitsordnern. |
| 2. Authoring | [E167 Export](../../tools/studio/export/README.md) / `export.py` | Blender 5.2.0 LTS (Background, factory-startup, no autoexec), `.blend` bzw. bestehende GLB, Meter/-Z vorwärts/+Y oben, tatsächliche Anker, GLB + Manifest. |
| 3. Prüfung | [E173 Lint](e173/README.md), E188 `contract.py` | E173 auf Quelle, tatsächlichem E167-GLB und fertig aufgebautem Runtime-GLB. E188 vergleicht zusätzlich orientierte Welt-Dreiecke unabhängig von Vertex-/Indexreihenfolge, Normalen an Ecken, verwendete UVs, PBR-Rollen, exakte RGBA-Bildpixel, Alpha-Cutoff, Sampler und Welt-/Lokalanker. |
| 4. Runtime-Material | [E188 `portable.py`](../../tools/studio/pipeline/portable.py) + `pipeline.py` | E92 KTX2 ist ausdrücklich Bevy-spezifisch. Jede originale RGBA8/Zstd-Mipkette mit E173 validieren, nur Mip0 als pixelidentisches PNG für Blender temporär bereitstellen. Auf der tatsächlich exportierten Geometrie werden danach die unveränderten kanonischen Materialien, Sampler, Textur-URIs und Originalmips wieder gebunden. E167- und Runtime-Manifest speichern die tatsächlichen Artefakt-SHAs; keine verlorenen Mips und keine wiederverwendete Originalgeometrie unter falschem Exportnamen. |
| 5. Detail | [E174 Generator/Curate](../../tools/studio/lod/README.md) | E174 verarbeitet exakt die aus Schritt 4 erzeugte Runtime-SHA. Originale Anker, Texturhashes, Fläche, Kontakt, UVs und Silhouette erneut kontrollieren; Kandidat ohne monotone Dreieck-/Mesh-Payload-Einsparung fällt heraus. `curate.py --kind` erlaubt nun eine explizite Teilmenge, ursprüngliches Default-Verhalten bleibt gleich. |
| 6. Native Sichtprüfung | [E175 Studio Viewer](e175/README.md) + [E174 Ansicht](e174/README.md) | E175 echte native Hero-, Front-, Rück-, Seiten-, Unterboden-, Streiflicht- und Materialkanalansichten; E174 gleicher Stufenwinkel plus native Kamera-Raus-/Reinfahrt mit Hysterese. Nie nur auf grüne statische Checks vertrauen. |
| 7. Korrektur/Übergabe | [E188 Python-Pipeline](../../tools/studio/pipeline/pipeline.py), [Review](../../tools/studio/pipeline/review.py) | Sichtfehler tatsächlich abwählen, nachprüfen, nur native-reviewed Kandidaten als isolierte Studio-Lieferung kuratieren. Keine produktive Integration/Registry. |

**Materialbibliothek:** G-Klasse benutzt die originale E150/E152-Vertragstexturen `materials/trims/vehicles/base_color.png`, `normal.png`, `orm.png` samt originalen Materialfaktoren, UV-Kanälen, Alpha und Samplern. Natur benutzt das autoritative E92-Manifest mit KTX2-Mips, sRGB-Albedo und linearen Normalen, Blätter-Alpha-Maskierung. Die temporären PNGs sind **nur Authoring-Adapter**; der native Runtime- und LOD-Nachweis nutzt wieder die exakten kanonischen Bildbytes. E188 baut keine eigene Material- oder Modellregistry.

**Lizenzen:** Projektintern erstellte G-Klasse und E152-Trims; [E168 Quellen-/Lizenzledger](../../assets/studio/nature/README.md) und [E92 Importvertrag](../../assets/nature/README.md) mit Quaternius/Ultimate Stylized Nature, CC0 1.0, verweisen auf die Publisher-Quellen, Original-SHAs, Modellknoten und konvertierten lokalen Assets. Die 14 in dieser Gruppe möglichen Naturvarianten sind bereits autorisierte lokale CC0-Assets. Das neue [prepare.json](e188/proof/prepare.json) enthält Quell-ID/Creator/Lizenz/Lizenzbeleg und jedes wiedergebundene Texturhash. Keine neuen Modell-/Bilddownloads, keine externe Vorlage als E226-Fertigmodell ausgegeben. Fira-Schriften in Studio-HUD gemäß bestehenden SIL-OFL-Lizenzdateien.

## Befehle: zwei frische Durchläufe ohne Pfadänderung

Python 3.14.7 (E173 `compression.zstd`), Pillow 12.3.0, Blender 5.2.0 LTS, Bevy =0.20.1 laut Cargo.lock. Unter Windows können die bestehenden nativen E175-/E174-EXEs verwendet werden oder jeweils aus dem unveränderten Repository gebaut werden:

```powershell
$repo = 'C:\dev\lunar-cleaner'
$blender = 'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'
Set-Location $repo
python -B -m unittest discover -s tools/studio/pipeline -p test_*.py -v
cargo build --locked --offline --example studio_viewer --example studio_e174
$target = (cargo metadata --locked --offline --no-deps --format-version 1 | ConvertFrom-Json).target_directory
$view = Join-Path $target 'debug/examples/studio_viewer.exe'
$lodview = Join-Path $target 'debug/examples/studio_e174.exe'
$tool = Join-Path $repo 'tools/studio/pipeline/pipeline.py'
# Jeweils wirklich neuer Arbeitsordner und Ausgabeordner außerhalb des Repo.
foreach ($run in @('A','B')) {
    New-Item -ItemType Directory "C:/temp/e188-cwd-$run" | Out-Null
    Set-Location "C:/temp/e188-cwd-$run"
    $out = "C:/temp/e188-$run"
    python -B $tool prepare --out $out --blender $blender
    if ($LASTEXITCODE) {throw 'Export-/Material-/LOD-Gate fehlgeschlagen'}
    python -B $tool render --out $out --viewer $view --lod-viewer $lodview
    if ($LASTEXITCODE) {throw 'Native Kandidatenprüfung fehlgeschlagen'}
    # Jetzt native Vorher-/Nachherbilder, LODs, Sitzanker und Fahrt prüfen!
    # Bei visuellem Fehler nicht blind die folgenden Befehle ausführen. Für
    # den hier geprüften Stand ist die Korrektur in curate() dokumentiert:
    # nur pine_b LOD in die sonst kanonische Gruppe einsetzen; kein Fahrzeugtausch.
    python -B $tool curate --out $out --approve-reviewed-native
    if ($LASTEXITCODE) {throw 'Kuratierung fehlgeschlagen'}
    python -B $tool final-view --out $out --viewer $view
    if ($LASTEXITCODE) {throw 'Finale native Gruppenprüfung fehlgeschlagen'}
}
python -B "$repo/tools/studio/pipeline/review.py" --a C:/temp/e188-A --b C:/temp/e188-B --dest C:/temp/e188-reviewed-new
```

Die Kommandos arbeiten mit absoluten Pfaden und lokaler neuer Asset-Wurzel; kein `cwd`-abhängiger Import, kein manuelles TOML-Umhängen, kein Zugriff auf eine laufende Blender-GUI. Das Rezept wählt die E168-Gruppe `forest_clearing` mit Seed 168 und deren **14 mögliche** Varianten. Die 13 im konkreten Seed tatsächlich sichtbaren Modelle bilden 111 Instanzen. Für andere Quellen/Gruppen muss das Rezept/der konservative Auswahlvertrag bewusst angepasst und neu visuell abgenommen werden; nicht eine pauschale Vereinfachungsquote oder eine bisherige Freigabe auf andere Modelle übertragen. Ausgabefehler stoppen mit genauer Datei/Phase und bewahren bestehende Dateien. Akzeptierte temporäre Studio-Kandidaten liegen je Durchlauf unter `runtime/assets/studio/e188-review/`; die endgültige isolierte Gruppe unter `group-lod/assets/`. Keine neue Produktionskopie im Repo.

## Ergebnis der zwei echten frischen Läufe (27.12.2026)

A aus `C:\Users\jns99`, B aus neuem unabhängigen Arbeitsverzeichnis. Basis `f7e59c8`, Ryzen 7 9800X3D, RTX 5080/Vulkan, Windows 11. Die vorhandenen unveränderlichen E175 R3 / E174 R2 Executables hatten die SHA256 `136e05e8981eedb6e5ef7b7531e9aeb4d601396d680753230e552b3b7b36c413` bzw. `ed912fca84a003e8d4466561aedfa9739a2169849c7fdfdc254a7bbe35bbac14`. Kein Neubau der bereits akzeptierten Viewer nötig. Beide Läufe erzeugten jeweils **15 echte E167-Exporte** (1 Fahrzeug, sämtliche 14 möglichen Naturvarianten), 15 Quellen-/15 Export-/15 Runtime-Gates, 51 Materialtexturrollen und 27 geprüfte KTX2→PNG-Mip0-Zuordnungen. 51.612 orientierte Quelldreiecke je Lauf entsprachen dem jeweiligen Export ohne unmatched faces. Max Weltposition 5,72e-8 m, max Anker-Matrixabweichung 1,14e-7, max Corner-Normalenabweichung 0,0009264, max verwendete UV-Abweichung 2,98e-8. Die statisch akzeptierte Geometrie hat keine Produktionsfreigabe ohne Blickprüfung.

`prepare.json`, `final.json` sind A/B inhaltlich und byteidentisch. Alle Export-, Runtime- und E174-Stufen-SHAs sind gleich. **99/99 native PNGs pro Lauf byteidentisch** (198 echte Bilder insgesamt), gleiche Kamera-Logs: 13+13 Fahrzeugansichten E175, 3 komplette Gruppenbilder und 36+34 E174-Bewegungs-/Stufenbilder. 4 echte native Fahrzeug- und 2 Baum-LOD-Wechsel (Raus/Rein); Sitzankerfehler im echten Bevy-Import exakt 0. Die vorhandene Host-Sitzpose bleibt an der originalen Modellwurzelverankerung, kein neuer produktiver Fahrwerks-/IK-Test. Alle finalen 3 kuratierten Varianten pro Lauf bestehen das E173-Paket-Lint und den Originalanker-/Materialvergleich. Die 55 kanonischen Quell-/Hilfsdateien in der gelesenen Closure sind SHA-identisch vor und nach jedem Lauf.

[SHA-/Kosten-/Quellprotokoll](e188/proof/prepare.json) · [Finale Katalog- und Kostenentscheidung inkl. ausgeschlossener Varianten](e188/proof/final.json) · [Exakte Kameras, native PNG-SHAs, Binary-SHAs und Pixelvergleich](e188/proof/proof-manifest.json) · [Originale native Capture-/Switch-Logs](e188/proof/native-log.txt).

### Fahrzeug: echte gleiche Blickwinkel, Kosten ehrlich bewerten

[Hero/Front/Rückseite/Seite/Unterboden/Streiflicht Original vs Export-Runtime](e188/proof/vehicle-before-after.webp) · [echte PBR-Kanalansichten](e188/proof/vehicle-channels.webp) · [LOD-Stufen bei derselben Kamera](e188/proof/vehicle-lod-comparison.webp) · [tatsächliche native Sweep-Stichproben in Bewegung](e188/proof/vehicle-lod-motion.webp). Exportierte Formen, Kamera, Räder/Steuerung, Glaseinfassung und Anker sind lesbar; die geprüfte Sweepfahrt zeigt keinen erkennbaren Modellzerfall oder Fahrersitzsprung. Diese Variante testet die gesamte Toolkette, ist **kein besseres Produktionsmodell** als der vorhandene kanonische E174-Bestand.

| Modellstand | Dreiecke | Mesh-Payload in Bytes | LOD-Schwellwert hin/zurück px |
| --- | ---: | ---: | ---: |
| G-Klasse kanonisches Original | 32.504 | 1.783.008 | – |
| Wirklicher E167-Export + Runtime-Rebind Full | 32.504 | 2.541.768 | – |
| E188 exportbasiert LOD1 | 29.825 | 2.533.782 | 180/225 |
| E188 exportbasiert LOD2 | 27.593 | 2.365.254 | 65/81,25 |
| Bereits abgenommener E174 kanonischer LOD1 | 27.888 | 1.719.912 | 180/225 |
| Bereits abgenommener E174 kanonischer LOD2 | 24.651 | 1.482.978 | 65/81,25 |

Bei Blender-Roundtrip entstehen auf einigen ursprünglich reinfarbigen Chassis-Primitiven zusätzliche ungenutzte UV/Tangenten; der Full-Mesh-Payload wächst beträchtlich. Deshalb werden `Joint_Chassis`-Frame/Steel/Dial-Label **nicht** manipuliert, UVs nicht entfernt und Reduktionsgrenzen nicht gelockert. E188 reduziert nur `Ground/steel` per konservativem E174-Rezept; der Rest bleibt in der echten Exportgeometrie geschützt. Der exportierte LOD2 spart 15,1 % Dreiecke und 6,9 % Mesh-Payload gegenüber *seinem eigenen* Full-Export, bleibt aber teurer als das kanonische Original und die vorhandenen E174-LODs. Produktiv deshalb **das bisherige E174-Paket behalten**. Die E188-Stufen sind native-reviewed Studio-Referenzen der Exportpipeline, nicht freigegebene Produktionsersetzungen.

### Naturgruppe: tatsächlicher Rückschritt erkannt und behoben

[Original / verworfener voller Roundtrip / korrigierte Gruppe mit demselben Winkel + identischem Bildausschnitt](e188/proof/forest-correction.webp). **Der grüne statische Lint allein hätte hier nicht gereicht.** In beiden unabhängigen nativen Renders sind die Birkenkronen (`birch_b`, zehn Instanzen) nach dem vollständigen Roundtrip deutlich heller/flächiger und verlieren Teile der ursprünglichen fleckigen Tiefen-/Schattenwirkung, obwohl kanonische Texturbytes, UV-Rollen und Materialfaktoren korrekt rückgebunden sind. Ursache wurde nicht abschließend isoliert; Blender-Vertex-/Normalen-/Tangenten-/Topologieorganisation ist verändert und die native Wirkung reproduzierbar anders. Keinen unbekannten Shade-Fix behaupten. Vollgruppen-Roundtrip verworfen. Gegenüber Originalbild verändern sich 8.141 native RGB-Pixel mit sichtbarem Kronenunterschied.

**Korrektur:** Nur der eigenständig nativ geprüfte, tatsächliche aus E167→rebound Runtime→E174 erzeugte `pine_b/LOD1` wird in eine neue kanonische E168-Gruppenwurzel unter exakt gleichem Key, Anker und Seed eingesetzt. Alle anderen Modelle bleiben original byteidentisch. `birch_a` kommt in Seed 168 nicht vor; `birch_b` wegen nachgewiesenen Lookfehlers ausgeschlossen; `bush_a`, `bush_flowering`, `grass_sparse`, `moss_patch_a`, `pine_a`, `pine_sapling`, `pine_sparse`, `plant_flowering`, `stone_a`, `stone_b`, `stone_cluster` bleiben kanonisch, da es keine über diese Pipeline separat nativ zugelassenen Detailstufen für sie gibt und viele der Roundtrips zusätzliche Meshbytes kosten. Der isolierte finale Katalog hat den tatsächlichen Baum-Hash `5e6c014a22acb22844104eca28faa57d301fbf5f5ac66631e6edec9d82011710`; alle abgewählten Modelle sowie deren Originaltextur-Hashes sind geprüft. [Baum-Stufen gleiche Kamera](e188/proof/tree-lod-comparison.webp) · [native Baum-Fahrt](e188/proof/tree-lod-motion.webp). Keine erzwungene zweite Baumstufe mit sichtbarer Kronen-/Geometrieeinbuße.

Native E175-Gruppenlogs beider Läufe: **111 Anker** konstant; Original und endgültige Gruppe identische Kamera yaw 4,013186, pitch 0,400000, distance 59,056835, target (-0,18248558, 3,2295854, -1,6957483). Korrigierter Frame vs Original nur **145 verschiedene RGB-Pixel** (BBox x576–596/y394–501 im Originalrender 1280×720, genau im Bereich der einen Kiefer). Die restlichen Kronen sind wieder unverändert zu sehen. Der HUD-Text „Original (kein LOD)“ bezeichnet in E175 die gewählte Kataloggruppe, nicht die Geometrie der enthaltenen Instanzen; die wirkliche native Aggregat-Zahl und Hashes belegen die aktive reduzierte Stufe.

| Modell / Gruppe | Dreiecke | Mesh-Payload Bytes (einzigartige Geometrie) |
| --- | ---: | ---: |
| `pine_b` kanonisches Original | 2.716 | 110.544 |
| `pine_b` exportbasierter Runtime-Full | 2.716 | 109.800 |
| `pine_b` exportbasiert LOD1 | 2.210 | 94.620 |
| 111er-Gruppe kanonisch | 87.722 | 746.376 |
| 111er-Gruppe kompletter Roundtrip, abgelehnt | 87.722 | 822.348 |
| 111er-Gruppe korrigiert, ein echter `pine_b/LOD1` | 87.216 | 730.452 |

Tatsächliche GLB-Accessor-/BufferView-Kosten, keine geschätzten Polygonquoten. Native Gruppe hat 1× `pine_b`, daher 506 Dreiecke und 15.924 einzigartige Meshbytes eingespart; absichtlich keine künstlich hohe LOD-Gruppenquote. Summe pro sichtbarer Instanz 4.529.080 → 4.513.156 Bytes bei identischen anderen Modellen (nur konzeptionelle Instanzsumme, **kein** gemessener GPU-VRAM-Wert, Drawcall-/Frame-Time-Gewinn oder produktive Streamingmessung). Das bestehende kanonische E174-`pine_b`-LOD hat 2.210 Dreiecke / 85.764 Bytes und bleibt die günstigere produktive Kandidatenfamilie, E188 behält die tatsächliche exportbasierte Variante nur als Beleg.

### Prüfungen und offene Integration

- Vier E188-Regressionsprüfungen grün: vollständige deterministische Gruppenvarianten/Seed-Zahlen, genaue KTX2-Mip0-Pixel und no-overwrite, mutierter Alpha-Cutoff wird vor Runtime-Promotion abgelehnt, verschobener Ground-Anker wird abgelehnt. Ausgeführte reale E167/E173/E174-Gates in beiden kompletten Durchläufen; keine neuen Cargo-Abhängigkeiten.
- E174 Native-PASS und E175 Native-Capture in beiden Läufen. Bereits bekannte fehlende Epic-Vulkan-Overlay-JSON unabhängig vom Renderer; keine neuen fehlenden Asset-/Shader-Abbruchmeldungen. E175 neutraler QA-Boden und E174 Sweep-Bühne sind absichtliche Diagnoseumgebungen, kein vorgetäuschtes produktives Spiel.
- Die gezeigten Bildtafeln bestehen aus nativ gerenderten Pixeln (skalierte Originalbilder, die Natur-Korrektur zusätzlich mit identischem Ausschnitt), die animierten WebPs enthalten tatsächliche Screenshot-Stellungen des E174-Kamerapfades (50 ms je logischem Schritt, keine synthetischen Zwischenbilder). Vollständige Rohdaten außerhalb Repo. Keine Modell-/Asset-Duplikate eingecheckt, nur Toolcode und kompakte Proofs.
- **Nicht produktiv registrieren:** E189/E190 können die Schnittstellen nutzen, E191 übernimmt das eigentliche Spiel und Koop. Die vorhandenen E174-Kanonvarianten bleiben der geprüfte Ausgangskatalog. E226 bleibt eigenständige Art-Direction-Verbesserung. Offene Birken-Roundtrip-Lookursache nicht verdecken; bei künftig notwendiger Neumodellierung/Export dieser Kronen separate Detailprobe und visuelle Regression verlangen. Persönliches Playtest-Feedback ausstehend; keine Behauptung eines vollständigen Spiel-/GPU-Performance-Reviews.
