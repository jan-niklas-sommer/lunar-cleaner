# Landschaftsfelsen und Vulkanobjekte

Drei große Basaltformationen und zwei kleine Vulkanobjekte im Cozy-Stil. Eigene prozedurale Geometrie, Texturen aus `../texturen`. **Noch nicht ins Spiel eingebaut**, `assets/` ist unverändert.

| Datei | Ersetzt | Inhalt |
|---|---|---|
| `twin` | `assets/models/terrain/twin.glb` | Zwei Basalttürme, dazwischen ein Durchgang unter umgestürzten Säulen |
| `ridge` | `assets/models/terrain/ridge.glb` | Basaltwand, deren Säulen als Treppe zu einer Plattform in 3,2 m Höhe führen |
| `crescent` | `assets/models/terrain/crescent.glb` | Säulenbogen um einen bemoosten Rastplatz mit Kristallen |
| `natural_geothermal_vent` | `assets/nature/reactions/…` | Krater aus Basaltsäulchen, Glut, Schwefel, kleiner Lavafluss |
| `natural_exposed_lava_pool` | `assets/nature/reactions/…` | Flaches Lavabecken im Steinkranz mit Krustenschollen |

Die kleine Basaltgruppe `basalt_cluster` ist nicht dabei: Dafür gibt es bereits `art/vegetation` (`rocks-deadwood/basalt_cluster`), das der Waldplanet verwendet.

## Vertrag

- Meter, +Y oben, −Z vorn. Je Modell `_lod0` bis `_lod2`, gleiche Ankerknoten in allen Stufen.
- Formationen: Wurzel `Ground` in der Bodenmitte, Fuß 0,5 m im Boden, Radius und Höhe innerhalb der bisherigen Modelle bzw. der Spielreserve von 6,5 m (`FOOTPRINT_M`).
- `*_frost_lodN.glb`: Schnee und Eiszapfen getrennt vom Fels, deckungsgleich darüberlegen. Knoten `Frost_*` und `Eiszapfen_*` schmelzen durch Skalieren der lokalen Y-Achse, Angaben in `extras` wie bei den Dorfmodellen.
- `daten/<name>.json`: einfache Kollisionskörper (Zylinder je Säule, Kästen) und Zielpunkte. Bisher haben die Formationen im Spiel keine Kollision.
- Vulkanobjekte: Wurzel `GroundAnchor`, Kind `EnvironmentSource` in unveränderter Höhe (45 mm / 12 mm), Maße innerhalb von `NATURAL_SOURCE_ART`.

## Beim Einbau beachten

- `src/planet/reaction_runtime.rs` und `assets/nature/reactions/manifest.json` halten SHA-256 und Maße der Vulkanobjekte fest. Beim Austausch beide anpassen; bestehende gespeicherte Quellen berücksichtigen.
- LOD0 hat je Formation rund 40 000 bis 50 000 Dreiecke (bisher 720). `src/models/terrain.rs` kennt nur zwei Stufen mit Wechsel bei 95 bis 130 m und bis zu 180 Formationen. Dafür LOD0 nur im Nahbereich, dann LOD1 und LOD2 nutzen und die Leistung messen.
- Die Treppenstufen sind 0,32 m hoch. Ob die Spielfigur sie ohne Sprung steigt, ist nicht geprüft.

## Neu bauen und prüfen

```
python -B felsen.py            # alle GLBs, oder felsen.py twin --lod 0
python -B pruefen.py           # Netz, Vertrag, manifest.json
python -B pruefen.py --gleich  # Neubau bytegleich?
python -B belege.py            # Bilder nach review/
```

Nicht geprüft: Ansicht in Bevy, Schmelzablauf, Begehbarkeit, Koop, Leistung. Der Waldplanet verwendet derzeit weder die Formationen noch die Vulkanobjekte.
