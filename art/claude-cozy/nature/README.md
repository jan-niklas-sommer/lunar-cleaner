# Bäume, Pflanzen, Pilze und Steine

Neue Fassungen aller 44 Naturmodelle aus `art/vegetation`, mit echtem Volumen und dem Detailgrad der Häuser und Fahrzeuge. Farben, Höhe, Radius und grobe Form stammen von den Originalen. Eigene prozedurale Geometrie, Texturen aus `../texturen`. Im Waldplaneten eingebaut, siehe [Abnahme](../../../docs/abnahme/natur-einbau/README.md). `art/vegetation` ist unverändert.

- **Stämme:** Rinde als Relief mit Rippen oder Platten, Wurzelanläufe, Astlöcher, abgebrochene Aststummel, Birkenmale.
- **Laub:** Jedes Blatt und jeder Nadeltrieb ist ein geschlossener, gewölbter Körper mit Dicke. Dichte Kronen ohne Durchblick.
- **Pilze** haben Lamellen und Ringe, **Steine** runde Bruchkanten und Moospolster.

## Vertrag

- Pfade und Namen wie in `art/vegetation`: `<gruppe>/<name>_lod0..2.glb`. Meter, +Y oben, Wurzel `Ground` in der Bodenmitte.
- Kindknoten `Holz` (starr) und `Laub` (für Wind) statt bisher eines Knotens je Modell (`Canopy` bei Nadelbäumen).
- LOD0 trifft Höhe und Radius des Originals auf 0,2 %. LOD1 und LOD2 weichen bis 15 % ab, Moosfläche in der Höhe bis 26 %.
- Der Fuß steckt bis 0,28 m im Boden.

## Im Spiel

- **Dreiecke:** Bäume in LOD0 24 000 bis 80 000, LOD1 5 000 bis 23 000, LOD2 800 bis 4 100. `preview_nature_lod.rs` wählt die Stufe nach Kameraabstand, LOD0 nur im Nahbereich.
- **Schneekappen** entstehen in `preview_vegetation_snow.rs` je Stufe aus den nach oben zeigenden Dreiecken.
- **Eiszapfen:** `TREES` in `preview_layout.rs` übernimmt die Punkte `eiszapfen`/`lod0` aus `manifest.json`. Nach Änderungen an den Bäumen dort nachziehen.
- Die GLBs verweisen auf `../texturen`. `tools/forest_preview_assets.py` erhält diese Lage unter `forest/claude/`.

## Neu bauen und prüfen

```
python -B bauen.py             # alles, oder bauen.py birch --lod 0
python -B pruefen.py           # Netz, Maße, Z-Fighting, schwebende Teile, manifest.json
python -B pruefen.py --gleich  # Neubau bytegleich?
python -B belege.py            # Bilder nach review/, auch Vergleich mit den Originalen
```

Z-Fighting und schwebende Teile werden an LOD0 geprüft. Im Spiel geprüft sind Ansicht, Schnee, Eis und Leistung. Wind fehlt noch.
