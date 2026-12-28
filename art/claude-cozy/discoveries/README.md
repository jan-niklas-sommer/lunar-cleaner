# Fundstücke im Cozy-Stil

Neue Fassungen der sieben Fundfamilien (Fossil, Dinosaurier, Riesenkreatur, Schatz, Wrack, Forschungsstation, Alien-Technik), je drei LOD-Stufen. Eigene prozedurale Geometrie, eigene Texturen aus `../texturen`. **Noch nicht ins Spiel eingebaut**, die Dateien in `assets/models/discoveries/` sind unverändert.

![Übersicht](review/uebersicht.jpg)

## Dateien

- `<familie>_lod0..2.glb`, Namen wie im Spiel. `masken/<familie>_silhouette.png`: Aufsicht-Maske im gleichen Rahmen wie bisher (256 px, Kante = 2 × Radius, ohne Untergrund).
- `manifest.json`: Prüfsummen, Dreiecke, gemessene und erlaubte Hülle.
- `review/`: vier Ansichten je Fund und LOD-Vergleich.

## Vertrag

- Meter, +Y oben, −Z vorn, einzige Wurzel `Ground` in der Bodenmitte ohne Verschiebung, tiefster Punkt 0.
- Radius und Höhe bleiben in allen Stufen unter den Werten aus `src/models/discoveries.rs` und `assets/balancing.toml`. An beiden ist nichts zu ändern.
- Gestein, Erde, Podest und Sockel hängen unter `Untergrund` und fehlen in der Maske.
- Bewegliche Knoten: `Deckel` (Truhe, Scharnier an der X-Achse, steht 40° offen), `Windrad` (Messposten, dreht um Y), `Ring_innen` und `Kern` (Alien-Technik, Clip `Resonanz`, 8 s, Schleife).

## Einbau

GLB und Maske immer gemeinsam ersetzen. Die Texturen sind externe Dateien mit relativem Pfad `../texturen/`; beim Kopieren nach `assets/` müssen die Pfade mit (siehe `../texturen/umpfaden.py`). Das Spiel lädt bisher nur eine Datei je Fund, LOD-Umschaltung ist dort noch nicht vorgesehen. `assets/studio/discoveries/verify_models.py` prüft die alten Dateien und deren Manifest und muss beim Einbau angepasst werden.

## Neu bauen und prüfen

```
python -B funde.py [filter] [--lod N]
python -B pruefen.py            # Prüfung, Masken, Manifest
python -B pruefen.py --gleich   # Dateien gegen das Manifest
python -B belege.py             # Bilder
```

Prüfung und Bilder brauchen numpy und Pillow (Ordner über `E240_DEPS`/`PYTHONPATH`). Nicht geprüft: Ansicht in Bevy, Schmelzübergang, Bergung, Koop, Leistung.
