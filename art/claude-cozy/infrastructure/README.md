# E240 · Cozy-Fassung der 25 Infrastrukturmodelle

![Homebase, Geländewagen, Roboter, Spieler und Versorgung](review/gemeinsam.jpg)

75 GLBs (25 Modelle in LOD0/1/2), vollständig durch Python erzeugt. Ausgangskandidaten in `art/infrastructure/` bleiben unverändert und liefern beim Export die Vertragsdaten. Noch **nicht** im Spiel registriert.

- [Freigabekatalog](review/katalog.html) mit Vorher/Nachher, LOD-Reihen und Bewegungen
- [Manifest](manifest.json) mit Pfaden, SHA-256, Ausgangshashes, Dreiecken und Clips
- [Abnahme und Übergabe](../../../docs/abnahme/E240.md)

## Bauen und prüfen

Bauen braucht nur die Standardbibliothek. Prüfen braucht `numpy`, die Bilder zusätzlich `Pillow`, Chrome oder Edge und Netz (three.js vom CDN).

```
python -B alles.py [gruppe ...]   # alle GLBs, wiederholbar bytegleich
python -B modellpruefung.py       # Verträge, Geometrie, Z-Fighting, schwebende Teile, LOD
python -B bewegung.py             # Gelenke, Tore, Lift, Dauerbewegungen, Freizonen
python -B masse.py                # Handfläche, Rohrweiten, Anzeigen, Hüllen
python -B kollision.py            # Kollisionskörper, Türen, freie Wege im Blockhaus (kollision.json)
python -B belege.py [filter]      # Bilder
python -B katalog.py              # Manifest und Katalog
```

Gebäude und Versorgung bekommen in `alles.py` nach dem Bau UVs, Tangenten und PBR-Texturen aus [../texturen](../texturen/README.md). Kollision und Türen stehen in [KOLLISION.md](KOLLISION.md).

Gemeinsame Bausteine: `cozykit.py` (Material, Export, LOD), `bau.py` (Gebäude und Bewegungen), `haus.py` (Blockhaus und Möbel), `figur.py` (Spieler, Hände).

## Eigentum

Eigene prozedurale Geometrie und eigene Texturen, ohne Fremdmodelle oder fremde Marken. Stilreferenz sind E226 und die eigenen Fahrzeuge unter `art/`. Die lebendigen Gebäudedetails folgen einem Wunsch des Auftraggebers, es wurde kein fremdes Design übernommen.
