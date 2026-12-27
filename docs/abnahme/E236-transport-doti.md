# E236: Buschflugzeug (Transport)

Das Original `art/buschflugzeug/buschflugzeug.glb` (SHA-256 `0c44ac4376f76bce92416183687a4149b8d69fedea390dc14efe93f7a579c3d1`) bleibt unverändert. Der produktive Transport-Slot in `src/models/transport.rs` verwendet ab sofort drei `assets/models/e226/buschflugzeug_lod*.glb`. Spielkennung `cessna`, Fahrzeug-ID, Kamera-/Sitzlogik und der G-Klasse-Slot bleiben erhalten. Die visuelle Raddrehung nutzt die echten Radien (Haupt/Bug: 0,37/0,30 m).

| Stufe | Dreiecke | Primitive | Bytes | SHA-256 |
|---|---:|---:|---:|---|
| LOD0 | 44.848 | 39 | 1.276.440 | `5fad820738775c59734cb5f0d87bf28477c4c64d44a6dd68fdadae05d153c72` |
| LOD1 | 11.919 | 39 | 419.392 | `8f547284935941d67902433ee9a453ef2355f2a29cc717df7ff34d1d20659fda` |
| LOD2 | 2.885 | 29 | 143.496 | `0c8ff9dee764ddc3da4aa15585f17a16a81cc2b344700570f975e8025f6f2e58` |

**Prüfungen im Transportpaket:**

- `python -B tools/models/lod_e226.py buschflugzeug` und erneuter Export in ein leeres temporäres Verzeichnis: alle drei Resultate bytegleich. `python -B tools/models/lod_e226.py --check --audit buschflugzeug`: Budgets eingehalten, 38 deckungsgleiche Dreiecke der Quelle in allen Ausgaben beseitigt, null verdächtige Kantenrichtungen. Szenen, Knoten/Anker und Materialdefinitionen entsprechen dem Original.
- `python -B art/pruefen.py assets/models/e226/buschflugzeug_lod0.glb 0.00001` (ebenfalls für LOD1 und LOD2): keine gemeldete Materialüberlagerung unter 0,01 mm oder Reifenkollision bei den diskreten Lenkwinkeln bis ±0,42 rad. Nicht mit einem Fahrtest verwechseln.
- Kopplung am Modell: Sitz Fahrer/Helfer `(-0.32, 1.55, -0.65)`, Kamera `(-0.32, 2.30, -0.80)`, Steuerhorn `(-0.32, 1.68, -1.12)`, Propellernabe `(0, 1.44, -3.16)`; Bugradlenkung `(0, 0.30, -2.44)`; Hauptachsen `(±1.24, 0.37, 0.23)`. Bodentiefpunkte der Gummigeometrie beim neutralen Stand, Haupt/Bug: 3,7/3,0 mm nah, 9,3/7,5 mm mittel, 10,6/19,3 mm fern über der Bezugsebene. Die polygonalen Reifen sind nicht mathematisch exakt kreisförmig.
- Nominale Modellwechsel 72/215 m, mit bestehender Registry-Hysterese. CPU-Silhouettenvergleich der Dreiecke (1280×720, 60° vertikales Sichtfeld, zweifache Abtastung, acht Richtungen pro Abstand): Überdeckung als Schnitt-/Vereinigungsfläche 97,1–98,7 % nah/mittel bei 72 m und 91,4–97,8 % mittel/fern bei 215 m. Nur algebraischer Umrissvergleich, kein Bevy-/GPU-Beleg. Der AABB-Audit meldet beim Gruppieren mit 8 mm Toleranz 1/1/25 räumliche Gruppen, Original 1: besonders ferne Fahrwerks-, Streben- und Propellerdetails beim echten Wechsel kontrollieren. Die offene Kantenlänge allein belegt keine geschlossene Hülle.
- `rustfmt --edition 2024 --check src/models/transport.rs`. Neuer ausführbarer Registry-Regressionstest: `cargo test --locked --offline --bin eisplanet -- models::transport::cockpit_tests::plane_uses_three_authored_lods_and_keeps_its_game_id`. Rust-Ausführung, nativer Wechsel, Sitz/Steuerung in Bewegung und echter Host/Gast sind **nicht** Teil der obigen CPU-Nachweise; integrierte Abnahme zentral.

**Grenzen/Übergabe:** Das bestehende Fahrwerk tastet im Volumen den Hauptkontakt weiter bei x=±1,22 m statt ±1,24 m und Reifenprofile Radius/Halbbreite 0,26/0,09 m hinten, 0,23/0,075 m vorn ab. Das Modell hat 0,37/0,15 und 0,30/0,115 m. Auf unebenem Untergrund nicht als deckungsgleich abgenommen; Balancing und Terrain-Kollision wurden nicht stillschweigend verändert. Der Work-/FX-Verantwortliche ist über Sitzfallback (x von −0,12 auf −0,32) und Auspuffmündung (y von 0,93 auf 0,69; x/z unverändert) informiert. Die Cockpitkamera folgt ohne Konstantenänderung dem geladenen Kamera-Anker. Diese Dokumentation ist kein Abschluss des Gesamttickets.
