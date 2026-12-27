# E236 · sieben spätere Werkzeugmodelle

Vorher auf `922acf8`: ein älteres Modell unter `models/heavy/` für Ego und Partner, keine Partner-LOD. Nachher: sieben Originale aus `art/` als quellidentische Szenenhierarchie in drei neuen Darstellungsstufen unter `assets/models/e226/`. Die Egoansicht nutzt nur LOD0; Partner nutzen den vorhandenen ModelSlot mit Hysterese. Keine neuen Modellschlüssel, keine Änderung an Griffpose, dekorativen Austritten, Animation, Simulation oder Originaldateien.

| Spielschlüssel | Dreiecke nah / mittel / fern | Wechsel in m | Größte Konturverschiebung in Pixeln, 0→1 / 1→2 |
|---|---:|---:|---:|
| flammenwerfer | 14765 / 3938 / 925 | 8 / 24 | 0,35 / 1,00 |
| grosser_flammenwerfer | 14987 / 3740 / 900 | 12 / 36 | 0,25 / 0,50 |
| lava_gun | 14999 / 3958 / 963 | 10 / 30 | 0,25 / 1,27 |
| lavawerfer | 14977 / 3948 / 908 | 10 / 30 | 0,50 / 0,79 |
| plasmapistole | 14819 / 3943 / 960 | 6 / 18 | 0,50 / 1,03 |
| plasmagewehr | 14253 / 3254 / 879 | 11 / 33 | 0,50 / 0,75 |
| plasmawerfer | 14794 / 3898 / 818 | 12 / 36 | 0,71 / 0,79 |

Die Konturprüfung ist ein CPU-Vergleich, kein Bildschirmfoto aus Bevy. Orthografische Masken aus Front-, Seiten-, Auf- und Schrägsicht; Bildmaßstab wie 720 Pixel Höhe und 60° vertikales Sichtfeld am **näheren** Rand der Hysterese (0,85 × Wechselabstand). Gemessen ist der größte beidseitige Abstand zwischen den belegten Pixelmengen bei vierfacher Abtastung. Farben, Beleuchtung und Handkontakt werden so nicht abgenommen.

## Prüfbefehle und Befund

- `python -B tools/models/lod_e226.py --check --audit flammenwerfer grosser_flammenwerfer lava_gun lavawerfer plasmapistole plasmagewehr plasmawerfer`: 21 GLBs innerhalb der Dreiecksbudgets 15.000/4.000/1.000, identische Knoten, Materialien und Szenendefinition wie die jeweiligen Originale, keine doppelten Dreiecke oder verdächtigen Kantenrichtungen. Wiederholungsexport in ein leeres Verzeichnis mit `--out` war für alle 21 Dateien bytegleich. Die sechs Sekundärgriffe stimmen in der lokalen Translation mit den vorhandenen Modellposen überein; die Plasmapistole hat keinen Sekundärgriff.
- `python -B art/pruefen.py <GLB> 0.00001` auf allen 21 Dateien: 21 ohne fast koplanare Materialüberlagerung unter 0,01 mm. Im Rohexport von **Flammenwerfer LOD2** überlagerten zwei Cream-Dreiecke eine deckungsgleiche, größere Yellow-Oberfläche (zusammen 6,03 cm²). Die Flächen beider Dreiecke waren vollständig überdeckt. Der isolierte Nachschritt `python -B tools/models/e236_heavy_finish.py` entfernt nur die sechs zugehörigen Indizes und belässt alle Positions-, Normalen- und Materialdaten unverändert. Erwartete SHA256 vor/nach der Korrektur sind fixiert. Nach jedem Rohexport diesen Schritt anwenden; `--check` liest nur. Ein unveränderter zweiter Aufruf ist idempotent.
- Bei 0,8 mm Gruppentoleranz meldet der AABB-Test in LOD2 je nach Modell 2–5 statt einer Gruppe im Original. Das kann wegvereinfachte kleine Verbindungen anzeigen. Die Tabelle begrenzt nur die sichtbare Außenkontur der vier Stichproben, nicht offene Kanten oder Farbsprünge.
- `rustfmt --edition 2024 --check src/models/heavy.rs` und `git diff --check`. Die neue Regression prüft die tatsächliche produktive Modellauflösung und alle 21 GLB-Dateiköpfe: `cargo test --offline --locked --bin eisplanet -- models::heavy::tests::schwere_modelle_nutzen_drei_gelieferte_grafikstufen`. Der Rust-/GPU-Lauf erfolgt gesammelt auf dem Integrationsstand.

**Nicht ersetzt:** native Ego-/Partnerprüfung in Bewegung, reale Material- und Griffansicht, langsame Wechsel in beiden Richtungen und echter Zweitrechnervergleich. Diese Datei ist ein technischer Teilbeleg, keine Abnahme dieser offenen Punkte.
