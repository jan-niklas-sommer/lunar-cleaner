# E173 · Modell-Lint (nur Prüfungen, keine Reparatur)

`lint.py` liest reale glTF-2.0-Binärdateien und E167-Manifeste. Fehler enthalten Dateiname, Objekt bzw. Hierarchiepfad, Materialname, Primitive-Index und Ursache. Ausgaben sind reproduzierbare JSON-Berichte. **Keine Datei des Modells oder der Texturen wird verändert.**

## Installation und Benutzung

Python 3.14 mit `compression.zstd` (für E92-KTX2; as-of Buildstand), Pillow im lokalen Python für PNG-/JPEG-Dekodierung. Keine neue Rust- oder Cargo-Abhängigkeit, keine Downloads durch das Werkzeug.

```powershell
# Den gesamten aktuellen Projektkatalog, einschließlich Nature, prüfen:
python -B tools/studio/lint/lint.py --catalog assets --report C:\temp\e173-catalog.json

# Bestehendes Spielasset inklusive relativer Trim-Texturen:
python -B tools/studio/lint/lint.py --glb assets/models/early/feuerzeug.glb --asset-root assets --report C:\temp\e173-tool.json

# Tatsächlicher E167-Export, samt Einheiten-/Achsen-/Hashvertrag:
python -B tools/studio/lint/lint.py --glb C:\temp\tool\asset.glb --manifest C:\temp\tool\manifest.json --require-anchor Grip_R --report C:\temp\e173-export.json

# Unveränderte bestehende LODs oder neue E174-Varianten vergleichen:
python -B tools/studio/lint/lint.py --glb assets/models/transport/g_klasse_lod.glb --reference assets/models/transport/g_klasse.glb --asset-root assets --report C:\temp\e173-lod.json
```

- **Exitcode 0** = keine kritischen statischen Befunde; **1** = mindestens ein struktureller, Textur-, Einheiten-, UV-, Normalen- oder Anschlussfehler; **2** = ungültiger CLI-Aufruf oder vorhandener Bericht. Berichtspfad muss neu sein (kein Überschreiben).
- Externe Bild-URIs nur lokal und relativ, innerhalb `--asset-root`. Bei einem Einzel-GLB standardmäßig dessen Ordner, beim Katalog dessen Wurzel; beim aktuellen Modellbestand `--asset-root assets` setzen. Keine Netzwerk-URIs. Keine fremden .blend-/glTF-Dateien ausführen.
- Das passende adjacent E167-`manifest.json` neben `asset.glb` wird sonst automatisch benutzt. Immer explizit nutzbar mit `--manifest`.
- `--profile auto` nutzt bekannte Eisplanet-Familien und deren benannte Anschlüsse. Mit `--profile none` neue neutrale Modelle prüfen. `--require-anchor NAME` ist wiederholbar; vorhandene E167-Anker müssen eindeutig sein und zu echten GLB-Knoten passen. `--span-m MIN MAX` prüft größte reale AABB-Ausdehnung in Metern (also ein **expliziter** Größenvertrag, kein geratener Maßstab aus Objektname).
- `--trim-material NAME` erlaubt bewusstes Stacken für ein zusätzliches Material. Bestehende Trimtexturen/Materialnamen aus E150–E154 werden erkannt. Die Toleranz gilt **nicht** für degenerierte UVs: ein kompletter Kollaps ist Fehler, Teilkollaps Warnung. Exakt übereinandergelegte Dreiecke zählen; keine teure, geometrisch allgemeine UV-Polygon-Schnittanalyse.
- Ein fehlender UV-Kanal ist beim texturlosen Standardmaterial zulässig, nicht bei einer verwendeten Texturrolle. Explizite Materialindex-/Faktorprüfung, vollständige PNG/JPEG-Dekodierung, validierte eingebettete/relative Texturpfade; normale KTX2-Dateien des E92-Profils RGBA8/Zstd werden bis zum letzten Mip dekodiert. Andere KTX2-/Draco-/Meshopt-Profile müssen vor der Auditierung decodiert werden (Diagnose statt fälschlicher Freigabe).

## Was geprüft wird

| Bereich | Kritischer statischer Befund |
|---|---|
| GLB / Accessor | Header/Chunk/Pufferränder, Indizes, gültige Typen/Counts/Stride, endliche Positionen, Sparse-Indices |
| UV | von Material geforderter Kanal fehlt, falsche Länge/Dimension, Nichtendlichkeit, vollständiger UV-Kollaps |
| Normalen / Tangenten | fehlen im Normalfall, falsche Vektorzahl, Nullvektoren, NaN, nicht annähernd normiert, falsches Tangenten-Vorzeichen |
| Material | ungültiger Index/Faktor; fehlende oder tatsächlich undekodierbare referenzierte Textur |
| Anker | erforderlicher Knoten fehlt oder ist mehrdeutig, ungültige/singuläre Matrix, falscher Bodenkontakt-Ursprung für Ground-Vertrag |
| E167-Manifest | falsche Version, Artefaktname/Größe/SHA, Maßeinheit/Achse, echte Anker-/Material-/Animationsmetadaten weichen ab |
| LOD | vorhandene `*_lod.glb` gegen gleichnamige Basis: vollständige benannte Ankerhierarchie und lokale/Weltmatrizen stabil (Toleranz 5e-5), keine künstlich gleiche Dreieckszahl gefordert |

Die Welt-AABB kommt aus den tatsächlichen Vertexpositionen und Weltmatrizen, nicht nur aus deklarierter Accessor-Min/Max. Bei Legacy-GLBs ohne E167-Manifest bzw. expliziten Größenvertrag ist die Quellmaßeinheit **nicht belegbar**. Das ist eine sichtbare Warnung, keine automatische Behauptung, dass ein Modell falsche Einheiten habe. Das glTF-Format selbst ist in Metern definiert.

### Warnungen und Sichtprüfungen sind separat

`UV_PARTIAL_COLLAPSE`: Einzelne echte Dreiecke haben degenerierte UVs. Das kann bei Blattkanten/Trim-Rändern intentional sein, verlangt aber eine begründete Sichtkontrolle. `UV_STACK_REVIEW` kennzeichnet unbestätigtes UV-Stacking; `TRIM_STACK_ALLOWED` dokumentiert erlaubtes Trim-Stacking. Der Validator ersetzt **nie** das Betrachten einer echten Bevy-Szene. Z-Fighting, Clipping, Winding-/Normalenrichtung bei komplexer Schattierung, Kontaktflächen, fehlerfreie Bewegungswege, Haut-/Riggeometrie, LOD-Silhouette und Texturstauchung müssen zusätzlich in Nah-, Spiel- und Fernansicht und in Bewegung geprüft werden. Keine automatische Retopologie, UV-Umschreibung, Materialkorrektur, Modellreparatur oder Spielintegration.

## Wiederverwendbare API und E174-Handoff

`Audit(path, root, manifest, required=(), profile=True, span_range=None, trim_names=(), image_cache=None).run()` liefert das Modellobjekt der JSON-Schema-v1-Ausgabe `eisplanet.studio.lint`: `static_pass`, Counts, stabile Diagnosecodes, tatsächliche Weltbounds, lokale und Weltmatrizen je erkanntem/erforderlichem Anker, Material-/Dreieck-/Meshzählung. `attachments.compare_anchors(reference_report, variant_report)` liefert Liste (Objektpfad, konkreter Befund); `attach_result()` ergänzt den Bericht. E174 prüft Original + Variante mit derselben Asset-Wurzel und verwendet diese Funktion, ohne die Dreieckszahl künstlich konstant zu halten. E189/E190 können den read-only Exitcode und die Berichte als Werkzeug-Gates verwenden. Keine Abhängigkeit von produktiver Spiellogik.

## Tests

`python -B -m unittest discover -s tools/studio/lint -p test_*.py -v`

`fixtures.py --source <geprüfter E167 asset.glb> --manifest <manifest.json> --out <NEUER_ORDNER>` erstellt neue, absichtlich defekte Kopien; nicht ins produktive Assets-Verzeichnis legen. Prüft echte Diagnosecodes, positiven Trim-Fall und bytegleiche Eingänge. Keine großen kaputten Test-GLBs im Repo. [Native Abnahme, reale Katalogbefunde und Repro](../../../docs/studio/e173/README.md).