# WORLD-VILLAGE-LAYOUT-CORE — neue organische Dorfrezeptur V2

Basis 7613b688, Reservierung 986009f6. Neue, **explizit zu wählende** Rezeptur. Bestehende `place_village`-Implementierung, alte `PlacementId`-Slots, bestehende Layout-/Terrain-Version, Saves und Replikas bleiben unverändert. Kein Asset-/Collider-/Terrainumbau; kein stiller Auswahlwechsel durch eine Umgebungsvariable.

## Öffentliche Schnittstelle

`preview_world_placements::place_village_v2(layout, terrain, id) -> Result<VillageLayoutV2,String>`, `VILLAGE_LAYOUT_V2_VERSION = 2`. Rückgabe `VillageLayoutV2 { version, buildings: VillageBuildings, archetype: VillageArchetype, plaza: Option<VillagePlaza>, decor_anchors: Vec<VillageDecorAnchor> }`. Terrain und bestehende Villages/echte Roads bleiben die autoritativen Eingangsdaten.

- Archetypen `Courtyard` (lockere Reihe um Dorfplatz), `LaneHamlet` (versetzte Häuser entlang Straßen), `ForkMarket` (Platz bei wirklicher Wegegabel). Reale Straßenstruktur, Seed und VillageId bestimmen die Variante. Unregelmäßige Polarringe, Golden-Angle-Sektoren, kleine deterministische Rasterabweichungen, unterschiedliche Setbacks, gemessene reale Hausabmessungen und moderate Yaw-Variation. Straßenzugang bleibt verbindlich, Ausrichtung auf den Platz wenn kompatibel.
- Ziel vier unterschiedliche Wohnhäuser plus tatsächliche Scheune oder Schuppen. Familien-IDs sind nicht von Suchreihenfolge abhängig. V2-Hausfamilien Slots 32–37, V2-Nebengebäude Slots 48–49, disjunkt zu alten Slots. Keine neuen GLBs, keine erfundenen Collider. Platzierung verwendet exakt vorhandene E246 Box-/Zylinder-/Türschwenk-Envelopes und authored Front/Stufe/Zielpunkte. Generierte `preview_building_data.rs` unverändert.
- Klare Bausicherheit: original SAT-Abstand zwischen Gebäudeplots, Straßen- und Zugangskorridore mit originalen Abständen, Dry/Slope und Relief in demselben 0,8m-Ground-Sampling, Türzugang bis zum echten `layout.road_near`-Nachweis; Zugang bleibt innerhalb der tatsächlichen Clearing-Grenze. Max. drei echte Platz-Sitings und bei Bedarf alternative Packreihenfolge; Layout kann ehrlich weniger Häuser oder `None`-Platz zurückgeben, nie neue Erde, gefälschte Straße oder Überlappung erzwingen.
- `VillagePlaza { center_direction, ground_position, radius_m, max_well_radius_m, road, road_approach }`: trockenes, geprüftes off-road Areal mit Radius 4,4 / 4,0 / 3,6m, getrennt von tatsächlicher befahrener Straße. Weg von Platzrand zur nachgewiesenen Straße, nicht quer durch Brunnen. Zentraler Brunnen-Pad-Radius 2,0m (echte GLB-/Frost-Union 1,916m gemessen von Dekor-Team), freier begehbarer Ring mindestens 1,6m. Keine Gebäude oder Wege blockieren den zentralen Padding-/Brunnenbereich oder Platz-Gate. Keine eigene RoadId für erfundenen Weg.
- `VillageDecorAnchor { slot:u8, kind:VillageDecorKind, direction, ground_position, heading, max_radius_m }`: Slot0 Well 2,0m, 1/2 Bench 0,95m, 3 Sign 0,95m, 4 Planter 1,10m, 5 Lantern 0,90m, 6 Woodpile 1,75m, 7 Mailbox 0,40m, 8 Fence 1,20m. Maße sind **zulässige horizontale Hüllradien**, keine Behauptung über erfundene Modelle. Optionaler Pad wird nur bei geprüftem trockenem Platz außerhalb des begehbaren Rings und mit Abstand zu Straße, Häusern, Zugängen, anderen Pads und Platz-Gate geliefert. Fehlendes Pad explizit weglassen. Heading tangent, gewünschte Vorderseite -Z nach authored Transform, Brunnen Richtung Gate, sonst zum Platz. Dekor-Team berücksichtigt tatsächliche Model-/Frost-Union, Native-Collision, Platzierung; getrennte spätere Dekor-Slots 128 + Anchor.slot. Fence nur gemessener Panel+Post-Verbund, kein Fantasiezaun/Gate. Kein FirePit-Pad ohne gemessenen tatsächlichen Asset-/Collider-Nachweis.

## Integrationsgates

Die Wahl V2 muss Bestandteil eines **neuen, gespeicherten und authentifizierten Weltprofils** sein. Alte Welten verwenden V1 weiter; kein Mischbetrieb gleicher `PlacementId`-Owner. Erst bei koordiniertem Anschluss aktivieren. Vorhandenes `VillageBuildings` wird von V2 zurückgegeben, sodass Original-GLB-/WorldSupport-/Foundation-/Door-/Snow-Systeme weiter dieselbe Geometrie benutzen.

- Produktive Welt-Generation/Stream: `global_decor_stream.rs` beim ersten Dorf-Load, `preview_world_support.rs::WorldSupport::load_for_layout` und echte Support-/Visibility-Publisher. Bereits vorhandene `GlobalDecorBridge`-, Material-, Object-Frost- und Rendering-Pfade weiterverwenden. Square/Anker nicht einfach als zweite Welt oder automatische Spawn-Schleife erzeugen; das Dekor-Team liefert separat geprüfte native Prop-/Collision-Adapter. Plaza-Ground/Wege-Art innerhalb des verifizierten Pads/Approach, nicht in der befahrenen Lane.
- `global_homebase.rs` muss neue Dorfplots/Plaza/Prop-Pads gegen tatsächlichen Homebase-Bauraum und Zugang prüfen, bevor die neuen Bauten reserviert werden. Keine Übernahme der alten Homebase-Resultate mit abweichenden Häusern.
- Persistente Building-ID-/World-Frost-/Koop-Validatoren: `global_object_frost.rs`, `global_object_replica.rs`, `global_checkpoint.rs`, `global_peer_support.rs`, `global_peer_open_ground_patch.rs`, ursprüngliches Layout-/Save-Profil und authentifizierter WorldIdentity-Vertrag. Alle müssen dieselbe gewählte Rezeptur sehen, nicht unabhängig V2 berechnen. Bestehende Slot-u8-Codec unverändert; alte V1 IDs bewusst nicht gleich neuen V2 IDs. Andere Aufrufe (Museum, Tests/Proofs) dürfen weiterhin V1 verwenden je gespeicherten Profilvertrag.
- Living-world/habitat: Einwohner, Katzen, Koch-/Dorfplatz-/Deko-Anker an die tatsächlichen V2 Building/Plaza-Rows anbinden, keine zweite Geometrie oder fiktive Straßen. Alte vegetation-exclusion gilt weiterhin für tatsächliche Clearing-Radien.

## Tatsächliche isolierte Quellen-/CPU-Belege

Kein Cargo-/GPU-/Native-Lauf auf dem Rechner. Rustfmt Parser Rust 2024 und Diff-Check; metadata-only mit echter Bevy-0.20.1-Math- und FastNoiseLite-Metadata, tatsächlichen `terrain.rs`, `layout.rs`, `preview_world_placements.rs` und neuem Modul erfolgreich. Direkter isolierter rustc `--test -C opt-level=2 -C debuginfo=0` mit bereits kompilierten Bevy-Math/FastNoiseLite-Abhängigkeiten (Alias nur `bevy::math`, keine Renderer-/Asset-Dummies) erfolgreich.

| Fixture | Tatsächliche Sites | 4 Häuser + Nebengebäude | Platz | validierte Prop-Pads |
|---|---:|---:|---:|---:|
| Seed 42, Legacy-Terrain als V2 Testeingabe | 10 | 10 | 10 | 70 |
| Seed 95, Legacy-Terrain als V2 Testeingabe | 7 | 7 | 7 | 49 |
| Typed Small Seed 42 | 3 | 3 | 3 | 21 |
| Typed Medium Seed 42 | 3 | 3 | 3 | 21 |
| Gesamt | 23 | 23 | 23 | 161 |

3/3 erste Tests einschließlich Fremdterrain/Unknown-ID (21,77s); 1/1 tatsächlich ausgewählter Small/Medium-Test (11,93s). Alle drei Archetypen beobachtet. Gemessene ausgewählte V2-Site-Builds ca. 2,167–5,048ms in diesem isolierten CPU-Test (ohne Weltaufbau/Nachweise/Rendering, kein Ingame-FPS-Messwert). Tests validieren wiederholtes deterministisches Ergebnis, alte Platzierung vorher/nachher unverändert, disjunkte Slots/Original-Modelle, tatsächliche Straßen/gleiche Bodenposition, Dry/Slope/Relief/Plots und Zugangs-Korridor, offenen Platz-/Dekor-Freiraum. Keine behauptete vollständige Large-World-Abnahme; echte große Profile zusätzlich prüfen.

**Restnachweis:** Rezept-Dispatch/Save-/Host-Guest-Autorität, echte Homebase-Reservierung, native Collision-/Door-/Ground-/Roof-/Snow-/Deko-Art und visuelle Begehung im echten Spiel; weder Renderqualität noch FPS-PASS aus den CPU-Tests ableiten. Neue Dorfplatz- und Wegtexturen später auf den validierten Geometrieankern, nur tatsächliche Assets.


## Physischer V2-Zugangsgate nach Vollglobusbefund

Der erste Vollglobus-Nachweis (V2, Seed 42) fand 14 fehlerhafte Zugänge bei 750 geladenen Gebäuden: direkte Höhenwechsel bis 0,728389 m, zwei blockierte Weber-Zugänge. Alle Support-Loads waren erfolgreich; der alte Terrain-only-Gate bewies deshalb noch keinen tatsächlich begehbaren Eingang. Die authored Asset-Daten, V1-Platzierung und die originale Schrittgrenze bleiben unverändert.

V2 prüft nun **vor der Kandidatenannahme** über den produktiven `WorldSupport::load_for_layout` und `walkable_ground` jede echte Route von der Straße durch die generierte Treppe, Tür und bis zum authored Innenziel. Abtastung höchstens 0,05 m im selben Body-Space wie der Vollglobus-Nachweis; absoluter Radial-Schritt höchstens 0,25 m (+ numerische Toleranz 1e-8). Kein Ersatzcollider, kein höherer Spielerschritt, kein angehobener oder ummodellierter Boden. Bei Fehlschlag wird der nächste deterministische Kandidat aus dem bestehenden Suchraum geprüft. Die schon bewiesenen exakten Fußpositionen früherer Gebäude bleiben nur während einer Arrangement-Suche im Speicher; neue Gebäude dürfen sie weder materiell erhöhen noch blockieren. So werden bereits geprüfte Bodenproben nicht erneut abgefragt. Laufzeit nach Annahme eines Dorfes: keine zusätzliche pro-Frame-Prüfung. Das bestehende CPU-Testmodul prüft zusätzlich die vollständigen finalen physischen Routen unabhängig von diesem Cache.

Gezielter tatsächlicher isolierter Regressionstest: derselbe ausgewählte V2 Seed42, alle elf vorher fehlerhaften Dörfer, unabhängiger Replay über deren vollständig geladenen Endzustand (nicht nur Einzelkandidat). Direkter `rustc` mit tatsächlich vorhandenen Rust-Abhängigkeiten, opt-level=2, kein Cargo-/GPU-/Native-Spiel-Run; Original-Harness aus `tools/world_design/large/probe_v2.rs`, gezielt auf folgende VillageIds gefiltert, Atlas-Prüfung entfernt (separater Nachweis), 55 reale Gebäude geprüft. Jede Site behielt 4 Wohnhäuser, ein Nebengebäude, einen Platz. Fehlgeschlagene Support-Loads und Routen jeweils 0.

| Profil | Geprüfte IDs | Geprüfte Gebäude / PASS | Größter gemessener Schritt | Kandidatengenerierung (gemessen, CPU) |
|---|---|---:|---:|---:|
| Small | 1950 | 5 / 5 | 0,182487 m | 15,446 ms |
| Medium | 14536, 4234, 166, 15831 | 20 / 20 | 0,210767 m | 15,284–32,927 ms |
| Large | 98085, 59613, 89829, 63474, 98176, 2698 | 30 / 30 | 0,223734 m | 14,674–44,760 ms |
| Gesamt | 11 | **55 / 55** | **0,223734 m** | 14,674–44,760 ms |

Die übrigen 139 Dörfer wurden in diesem *gezielten* Lauf nicht erneut platziert; die Profil-Weltgeneration selbst generierte wieder alle 6/24/120 echten Anker. Der Vollglobus-Nachweis muss nach kombinierter Homebase-/Layout-Integration erneut durchgeführt werden, ebenso native Bewegungs-, Deko-/Homebase-, Save-/Koop- und Performance-Gates. Die neuen CPU-Platzierungskosten sind nicht mit Ingame-Frametime gleichzusetzen; Stream-Cache/Threading und Weltstart messen. V2 ist noch eine Entwicklungskandidaten-Rezeptur: keine bereits extern gespeicherte V2-Welt still mit geänderten Placement-Posen umdeuten. Wenn V2 bereits ausgeliefert wird, vor Änderung eine neue explizite Rezeptversion bzw. nachweislich eingefrorene Identität abstimmen. V1-Funktion und generierte Asset-Daten sind byte-identisch.
