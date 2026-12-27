# E167 · Isolierter Blender-Export für Bevy

Der vorhandene Modellvertrag bleibt erhalten. Das Werkzeug ist **kein Modellgenerator und keine automatische Reparatur**. E167 setzt den vorhandenen Projektmodellen bewusst keinen neuen Look auf. Dazu dienen die späteren Gestaltungstickets (insb. E226).

## Benutzung

Python 3.10+ (CLI nur Standardbibliothek), Blender 5.2.0 LTS als lokales Hintergrundprogramm; mit `--blender` oder der Umgebungsvariable `BLENDER` den Pfad konfigurieren. Der CLI-Worker deaktiviert automatisches Ausführen von .blend-Python, lädt die Quelldatei nicht in der offenen Blender-GUI und verändert keine Originaldateien. Es werden ausschließlich neue Ausgabeordner verwendet.

```powershell
$blender = 'C:\Program Files\Blender Foundation\Blender 5.2\blender.exe'
python -B tools/studio/export/export.py --blender $blender --source assets/models/early/feuerzeug.glb --out C:\temp\e167-example --anchor Grip_R --anchor Nozzle
# Native Author-Datei (Beispiel mit eigener .blend):
python -B tools/studio/export/export.py --blender $blender --source C:\art\heater.blend --out C:\temp\heater-export --collection Export --animation all
```

- `--scene NAME`, `--collection NAME`, wiederholbares `--object NAME`: ohne Einschränkung alle exportierbaren Objekte der aktiven Szene. Benannte Objekte einschließlich Nachfahren, notwendiger Vorfahren und gebundener Armature werden eingeschlossen; Kamera/Licht werden nicht exportiert. Anker sind benannte Empty- oder Mesh-Knoten des [Modellvertrags](../../../assets/models/registry/README.md), etwa `Ground`, `Seat_Driver`, `Grip_R`, `NozzlePivot`, `Camera`, `Joint_*`. Mit `--anchor NAME` fehlenden Vertragsanker als Fehler behandeln.
- Szene muss 1 Blender-Einheit = 1 m benutzen. Maßstab ungleich 1 bzw. Imperial wird ausdrücklich abgelehnt, nicht heimlich umgerechnet. Blender X rechts/Z oben/Y vorwärts wird zu glTF X rechts/Y oben/-Z vorwärts (rechtshändig). Eine beliebige künstlerische Fahrzeugorientierung wird nicht erkannt oder korrigiert.
- PBR GLB 2.0: vorhandene UVs, Normale, Tangenten, Materialien, eingebettete Texturen; keine Import-Neumodellierung, keine automatische UV-Reparatur. Externe .blend-Bilddateien müssen vorhanden sein; gepackte .blend-Quellen empfohlen. GLB-Eingänge dürfen die lokalen relativen Textur-URIs wie im bestehenden Assetbestand verwenden. Ausgaben sind eigenständige GLBs ohne externe Bildpfade.
- `--animation all|none`: Übernahme bzw. Ausschluss glTF-kompatibler Animation, keine automatische Rig-Konvertierung oder Zusage beliebiger Blender-Treiber/Simulationen; Manifest protokolliert tatsächlich exportierte Animationen, Kanäle, Zeitbereich. Blender-Constraints und Materialgraphen außerhalb glTF/PBR sind gegebenenfalls vorab zu backen.
- `--snapshot-blend` erstellt optional eine **neue** gepackte `authoring_snapshot.blend` im Ausgabepfad (z. B. Migration aus bestehendem GLB); die eigentlichen Modelle im Repo bleiben unverändert.
- `--timeout` Sekunden (Standard 300). Vorhandene Ausgabe niemals weiterverwenden. Exit 2 bei Vorbedingung/fehlender Quelle/Ausgabe schon vorhanden; 17 bei Blender-Python-Fehler, 3 bei GLB-/Manifest-/Vertragsfehler; 124 bei Timeout; sonst Blender-Prozessstatus. Die Meldung enthält die Quelldatei und Exitcode. Bei gestarteter, aber fehlgeschlagener Arbeit existiert `failure.json`, jedoch **kein gültiges manifest.json**. Fehlgeschlagene Artefakte nicht in ein Spielpaket übernehmen.

## Vertrag v1 für E173/E174/E171

Der Abschluss eines erfolgreichen Exports ist `manifest.json`. Zusammen mit `asset.glb` bildet es die minimale Weitergabe. `authoring.json` und `blender.log` dienen Fehlersuche; sie müssen nicht in ein Spielpaket.

- `schema: "eisplanet.studio.export"`, `schema_version: 1`
- `source`: Dateiname, Format, SHA-256 im Ausgangszustand, GLB-Texturabhängigkeiten `external_images` URI→SHA-256. Der CLI prüft Quelle und diese GLB-Texturdateien auch am Ende. Externe, ungebündelte .blend-Texturen werden auf Vorhandensein geprüft, nicht vollständig als Dependency-Lock archiviert. Dafür bei Weitergabe gepackten Snapshot verwenden.
- `artifact`: relativer Pfad `asset.glb`, SHA-256, Größe in Bytes. E171 kann dieses Paar unabhängig von Blender als bereits geprüftes Runtimeasset übernehmen. E171 muss trotzdem den vollständigen Spielassetbestand und Lizenzen separat behandeln.
- `request`: Auswahl und erforderliche Anker; `authoring`: echte Blender-Version, Szene, effektive Auswahl mit Name/Objekttyp/Parent/Weltmatrix (Blender-Reihenformat), Einheiten, Achsen, FPS, Exportparameter und Materialnamen.
- `glb`: vom tatsächlich geschriebenen GLB unabhängig ausgelesene glTF-Version, Generator, Dreieckszahl (einschließlich Instanzen je Szene), Anker nach eindeutigem Namen mit Parent, Knoten-ID, lokalen/weltweiten **spaltenweisen** 4×4-Matrizen (glTF, Meter) und Welttranslation. Materialdatensätze enthalten benutzte Namen, Basalfarbe, Metall/Rauheit, Emission, Alpha und beidseitiges Rendering sowie PBR-Texturrollen einschließlich Bildbytes-SHA und UV-Kanal. Animationen enthalten Namen, Zielknoten/Kanal und gemeldete Dauer.
- E173 kann `glb_manifest.read_glb` / `inspect` und `manifest.json` verwenden; selbst GLB/Puffer, UVs, Normale und Bildhashes erneut prüfen. Unbekannte Schemaversion nicht akzeptieren. E174 prüft die Anker-/Materialverträge aus `glb.anchors` / `materials` zwischen Original und LOD; die neue Variante erhält ihre eigene Manifestdatei. `compare.py` ist für **verlustfreien Roundtrip** gedacht, nicht als LOD-Regel (Dreieckszahl muss dort ausdrücklich variieren dürfen). Keine produktive Registrierung in main.rs vorgenommen.

## Realitätsgrenzen

Blender kann Vertex-/Knotenreihenfolge und Tangenten ändern, daher gibt es keine universelle Garantie binärer Identität einer beliebigen .blend über Blender-Versionen hinweg. Anker-Welt- und Lokalmatrizen vergleichen, konkrete Materialtexturen prüfen, die LOD-/Rig-Animationen visuell im Bevy-Import prüfen. CLIs mit lokalen vertrauten Projekt-Assets verwenden; kein Sandboxing beliebiger heruntergeladener .blend/.glb-Fremddateien. Keine neue Bibliothek oder Fremdtextur in den Repo-Bestand aufgenommen.

Abnahme mit echten Projektdateien und Repro: [docs/studio/e167](../../../docs/studio/e167/README.md).