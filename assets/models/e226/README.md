# E226 · Modelle im Spiel

Vom Repository aus mit Python 3.11+ und Node 22+ ausführen. Namen entsprechen den GLBs unter art/. Der Export verwendet [meshoptimizer 1.0.1](https://www.npmjs.com/package/meshoptimizer/v/1.0.1) von Arseny Kapoulkine (MIT), beim ersten Lauf aus npm geladen und per SHA-256 geprüft. Im Spiel ist keine zusätzliche Bibliothek nötig.

```
python tools/models/lod_e226.py gelaendewagen feuerstock feuerzeug
python tools/models/lod_e226.py --check --audit gelaendewagen feuerstock feuerzeug
```

Der Export erhält die Materialgruppen je Gelenk, Knotennamen, Anker und Hierarchie. Mesh-Namen mit Joint_ erhalten den Präfix Surface_, damit Bevy die Mesh-Kinder nicht als weitere Gelenke bewegt. Bei Exporten der ersten Generatorversion vor dem Einbau erneut erzeugen. Die Prüfung kontrolliert Budgets, Referenzdaten, doppelte Dreiecke und Normalen. Der Topologiebericht gibt Hinweise auf offene Kanten und Abstände. Durchdringungen, beabsichtigte Öffnungen und bewegte Anschlüsse im Spiel prüfen.

## Rust

- Fahrzeuge mit `ModelSlot::new(key, lod0).with_lod(lod1, d1).with_lod(lod2, d2)` registrieren. Bestehende Aufrufe mit null oder einem Wechsel bleiben gültig. Abstände in Metern, positiv und aufsteigend. Beim Entfernen gilt jeweils 115 %, bei Annäherung 85 %. Der sichtbare Import bleibt bis zum fertigen Ersatz erhalten.
- Werkzeuge mit `asset: "models/e226/<name>_lod0.glb"` und `partner_lods: Some([(lod1, d1), (lod2, d2)])` oder der Methode `with_partner_lods` registrieren. Alle Pfade relativ zu assets/. Am eigenen Spieler bleibt LOD0 aktiv. Der Schlüssel verliert nur den Dateisuffix _lod0.glb.
- Unter models/e226/ erhalten Paint und Cream am Fahrzeug Kratzer, Staub und Frost, an Werkzeugen Kratzer und Ruß. Am Feuerstock nutzt Iron die Abriebmaske. Die Projektion im E154-Shader arbeitet mit lokalen Positionen und Normalen ohne UVs oder Tangenten. Aktive Werkzeuge verstärken Glow, Lava und Plasma in der vorgegebenen Farbe. Lampen am Fahrzeug behalten das Eigenlicht aus dem GLB.
