# Bäume, Pflanzen, Pilze und Steine

Neue Fassungen aller 44 Naturmodelle aus `art/vegetation`, mit echtem Volumen und dem Detailgrad der Häuser und Fahrzeuge. Farben, Höhe, Radius und grobe Form stammen von den Originalen. Eigene prozedurale Geometrie, Texturen aus `../texturen`. **Noch nicht ins Spiel eingebaut**, `art/vegetation` und `assets/` sind unverändert.

- **Stämme:** Rinde als Relief mit Rippen oder Platten, Wurzelanläufe, Astlöcher, abgebrochene Aststummel, Birkenmale.
- **Laub:** Jedes Blatt und jeder Nadeltrieb ist ein geschlossener, gewölbter Körper mit Dicke. Dichte Kronen ohne Durchblick.
- **Pilze** haben Lamellen und Ringe, **Steine** runde Bruchkanten und Moospolster.

## Vertrag

- Pfade und Namen wie in `art/vegetation`: `<gruppe>/<name>_lod0..2.glb`. Meter, +Y oben, Wurzel `Ground` in der Bodenmitte.
- Kindknoten `Holz` (starr) und `Laub` (für Wind) statt bisher eines Knotens je Modell (`Canopy` bei Nadelbäumen).
- LOD0 trifft Höhe und Radius des Originals auf 0,2 %. LOD1 und LOD2 weichen bis 15 % ab, Moosfläche in der Höhe bis 26 %.
- Der Fuß steckt bis 0,28 m im Boden.

## Beim Einbau beachten

- **Dreiecke:** Bäume in LOD0 24 000 bis 80 000 (bisher 1 100 bis 10 400), LOD1 5 000 bis 23 000, LOD2 800 bis 4 100 (bisher 440 bis 2 700). Genaue Werte im Manifest. LOD0 nur im Nahbereich nutzen und die Leistung messen.
- **Schneekappen:** `preview_vegetation_snow.rs` erzeugt sie aus nach oben zeigenden Dreiecken mit festem Budget. Mehr Dreiecke belasten es stärker, am besten die Kappen aus LOD2 ableiten.
- **Eiszapfen:** Die festen Punkte in `preview_layout.rs` (`TREES`, `TREE_ANCHORS_LOD0`) passen nicht mehr. Neue Vorschläge stehen je Baum unter `eiszapfen` in `manifest.json`.
- Die GLBs verweisen auf `../texturen`. Beim Kopieren nach `assets/` die Pfade anpassen.

## Neu bauen und prüfen

```
python -B bauen.py             # alles, oder bauen.py birch --lod 0
python -B pruefen.py           # Netz, Maße, Z-Fighting, schwebende Teile, manifest.json
python -B pruefen.py --gleich  # Neubau bytegleich?
python -B belege.py            # Bilder nach review/, auch Vergleich mit den Originalen
```

Z-Fighting und schwebende Teile werden an LOD0 geprüft. Nicht geprüft: Ansicht in Bevy, Wind, Schnee und Eis, Leistung.
