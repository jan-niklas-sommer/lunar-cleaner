# E244 — vorhandener nativer Terrain-Stream, stabile Dekoration

Der echte Spiel-Einstieg `forest_planet_global_play` und die Flotte behalten
unveraendert genau **eine** GlobalStreamRender-Resource mit deren existierendem
Plugin, Observern, Terrain, Frostarbeit, Chunks und Frame. Der neue
`GlobalDecorBridge` besitzt nur eine `GlobalDecorRuntime` (stabile DecorIds,
GLB-LOD-Roots, Support, vorbereitete Stufen und Selektion). Er erzeugt keine
zweite Terrain-Stream-Resource und fuehrt keinen Stream-Tick aus. Bestehende
`GlobalDecorEntry`-Exklusivform und der neue Bridge duerfen nicht parallel
laufen; die vorhandene Stream-Exklusivclaim bzw. zweiten Runtime-/Decor-Owner
werden verweigert.

## Anbindung im bestehenden Spiel

1. Nach der bereits vorhandenen Stream-Installation, einmal:
   `GlobalDecorBridge::install(world, &layout, &terrain, settings, materials)`.
   Die existierenden `refresh_decor`/`rebase_decor`-Systeme bzw. alten
   Decor-Roots nicht parallel registrieren. Die eigentliche Layout-/Terrain-
   Instanz wird vom Spiel als geliehene Referenz uebergeben; keine separate
   prozedurale Welt. Der Stream muss zum exakten Profil passen.
2. Nach `GlobalStreamingRenderSet` im aktuellen Pilot-/Kamera-Frame:
   `GlobalDecorBridge::tick_existing(world, &layout, &terrain, observer, frame, gate)`.
   Der Gate-Callback prueft die tatsaechlich vorbereiteten Scene-/Material-/
   Snow-/Contact-Kinder (bestehende Asset-Abhaengigkeits- und WorldInstance-
   Pruefung zusaetzlich im Runtime). Keine erfundene Sichtbarkeit. Der Bridge
   verweigert falschen Frame, nicht getickten Stream und konkurrierende Owner.
   Ein aktueller Stream-Tick und erst dann Sichtbarkeit/Support gelten.
3. Bewegung und Kontakt lesen `bridge.support()` und `bridge.decor().woody_directions()`
   direkt aus demselben erfolgreich publizierten Runtime, nicht aus alten
   WorldView-Kopien. `bridge.decor()` liefert den existierenden Runtime fuer
   die getrennte Frost-/Objekt-Scene-Schicht mit stabilen IDs und LOD-Praesenz.
   `local_ready(observer, frame, reach_plus_body)` verlangt aktuelle View,
   tatsaechliches sichtbares Earth, nahe vorbereitete GLBs, publizierten
   Support und bestaetigten Road-/Habitat-Key; exklusive Aufrufstelle kann
   `local_ready_current(world, ...)` fuer zusaetzliche ECS-/Stream-Tick-
   Verifikation benutzen. Kein Remote-Support aus einem Terrain-Observer
   ableiten.
4. `pending_presentation(&layout,&terrain)` gibt genau die projizierte aktuelle
   publizierte Auswahl/Chart und stabilen Road-/Habitat-Key zurueck. Der native
   Caller ruft wie bisher `preview_global_roads::road_mesh` und
   `global_materials::Painter::habitat/road` auf. Nur wenn **beide** tatsaechlich
   installiert sind, `acknowledge_presentation(key, frame)`. Stale Key/Frame
   wird verweigert. Fehlgeschlagene Installation ACKt nicht, alte Road-/Habitat-
   Darstellung bleibt Caller-Eigentum. Bei Frame-Rebase ohne Revision werden
   nur vorhandene Transform/Pose aktualisiert; keine neue Strasse/Habitat-
   Geometrie erforderlich. Road-Entity bleibt Caller-Eigentum.
5. `uninstall(world,&layout,&terrain)` entfernt ausschliesslich die eigenen
   stabilen GLB-Roots und eigenen Stufen-Meshes. Kein Stream-Stopp, keine
   Stream-Aktivierung, kein fremdes Mesh/Material/Resource loeschen.

## Bounded CPU/ECS-Test

`cargo test --locked --offline --example forest_global_decor_bridge_cpu integration::actual_existing_stream -- --nocapture --test-threads=1`

Mit `FOREST_DECOR_ASSET_ROOT` auf echte gestagte Original-GLBs. Test verwendet
realen vorhandenen GlobalStreamingRenderPlugin, zwei Terrain-Observer, 80
Chunk-Budget, 12 Vegetations-/1 Village-/24 Road-Grenzen, echtes StandardMaterial-
GLB-Loading (headless Bevy-GLTF-Extension), bewusst geschlossenen und anschliessend
geoeffneten Geometry-Gate. Er baut reale zusammenhaengende Road-Geometrie ueber
`preview_global_roads`, schreibt die echte Habitat-Bildmaske und Road-Material
ueber `global_materials::Painter`, installiert die Road-Entity und bestaetigt
erst dann den Key. Rebase testet unveraenderte publizierte DecorIds und Mesh-
Handles, keinen Terrain-Neubau, keinen zweiten Stream-Tick. Weiterer Ortswechsel
verlangt neuen Key und blockiert die alte Bestaetigung, Deinstallation erhaelt
Caller-/Terrain-Meshes und entfernt nur eigene Step-Meshes. Keine GPU- oder
native Spielbedienungsabnahme aus diesem CPU-Gate ableiten.
**Tatsaechlicher Nachweis: 1/1 bestanden in 9,73 s** (direkter Link gegen
E:\lunar-cleaner-cache\target-run, echte Assets aus runtime-assets-showcase-4e008803).
`E244_EXISTING_STREAM_BRIDGE roots=16 steps=7 active_chunks=77 stream_tick=24
real_glb=true habitat=true joined_road=true stable_rebase=true stale_ack_refused=true`.
Keine neue Terrain-/Stream-Resource, kein zusaetzlicher Terrain-Tick;
Deinstallation erhaelt vorhandene 77 Stream-Chunks und die Caller-Road-Entity.
## 01.01.2027 – exakte Single-Chart-Projektion aus publizierten E244-Ankern

Basis `6e603f1e`. Die native Profilaufnahme zeigte 194.22/196.50/198.11 ms
im Road-Patch innerhalb 204–207 ms Update; die genaue native Verbesserung
muss dieselbe Szene nach integrierter Neuaufnahme belegen.

Die alte Präsentation generierte sämtliche Pflanzen der Chart-Quellzellen
erneut und behielt anschließend nur die bereits publizierten IDs. Der
Bridge-Pfad verwendet nun unveränderliche tatsächliche Resident-Anker.
Die ursprünglichen Chart-Quellzellen, Begrenzungen, Pflanzen-Heading,
Village-Position/Heading, Road-Clip und exakten Terrain-Samples der
publizierten Straßen bleiben dieselben. Nicht publizierte Straßen
durchlaufen weiterhin die ursprüngliche Clip-/Work-Bound-Prüfung;
ausschließlich im bereits bewiesenen radialen Samplerbereich entfällt
ihre nicht genutzte Punktmaterialisierung. Exotische Charts behalten
deren volle defensive Samples.

Bridge-Installation friert wie Runtime-Profile Seed, Radiusbits, Layout-
und Terrain-Settings und SelectedPlanetRecipe ein; zudem wird die bereits
reservierte Homebase-Ausschlussmenge exakt festgehalten. Jeder Tick und
jede Projektion lehnt einen Vergleichsfehler ab. Keine zweite Auswahl,
keine neue Weltidentität oder Fortschrittsrechnung. Tatsächlicher
Single-Chart-Output muss dieselben publizierten Pflanzen-, Road- und
Village-IDs vollständig enthalten; fremde Road-Anker und ungültige
Pflanzenprovenienz werden abgelehnt. Split verwendet unverändert die
bestehende Bundle-API. Key, Frame, Ack, Sicht-/Collision-Gates bleiben
unverändert. Neue Initial-API: `GlobalDecorBridge::project_current_single`;
`pending_presentation` delegiert an denselben Pfad. Optionaler
`perf-chrome-trace` zeichnet Collection, Village, Road und Vegetation getrennt
auf; normaler Build enthält diese Zusatzspans nicht.

### Tatsächlicher CPU-Beleg
Direkter Rustc opt-level=2 mit aktuellem Originalterrain, Originallayout,
WorldSupport, Produktions-`GlobalDecorStream` und gecachten Rlibs,
kein Cargo/GPU. Persistierte Probe
`actual_selected_residents_match_old_filtered_chart`: Seed42, Medium
R=2000, tatsächlicher markerloser und ausgewählter V2-Recipe, Home, 18m
versetzt, Nordpol, Würfelnaht. Jeweils drei Paarmessungen, **24/24**
vollständige LocalLayout-Gleichheiten einschließlich Road-Punkte,
Vegetation-Anchor/Position/Heading, Village-Posen, Basis, Grenzen und
Source-Cells; ungültige Richtung und fremdes Terrain in allen acht
Chart-Fällen abgelehnt. Median je Chart, keine Zeit-Grenzwertassertion:

| Recipe/Chart | Alt Pflanzen generiert | Publiziert | Alt ms | Neu ms |
| --- | ---: | ---: | ---: | ---: |
| legacy/Home | 1681 | 500 | 7.891 | 0.554 |
| legacy/18m | 1729 | 500 | 8.328 | 0.595 |
| legacy/Pol | 717 | 370 | 3.647 | 0.091 |
| legacy/Naht | 2324 | 500 | 12.437 | 0.133 |
| V2/Home | 1366 | 500 | 11.112 | 0.685 |
| V2/18m | 1411 | 500 | 11.577 | 0.707 |
| V2/Pol | 306 | 157 | 3.829 | 0.040 |
| V2/Naht | 2192 | 500 | 16.633 | 0.133 |

Home/18m je 13 exakte Straßen, 1 Village, 69/73 Quellzellen;
Pol/Naht keine Straßen/Villages, 36/129 Quellzellen. Der alte Pfad
durchläuft die Subslots aller Quellzellen (C × 8² hier), der neue
O(P + C + R) plus ursprüngliche erforderliche Straßen-Samples und
Chart-Zellenabfrage, P bereits resident, R Road-Kandidaten. BTreeMaps
und IDs liefern deterministische Reihenfolge mit O(P log P) Aufbau/
Prüfung; kein neuer persistenter Cache.

Die bestehende echte headless ECS/GLB-Integration vergleicht zusätzlich
initialen und geänderten Bridge-Key/Frame/Volloutput mit dem unveränderten
Runtime-Referenzpfad und prüft fremdes Moisture-Profil. Der erweiterte
ECS-Test ist noch nicht neu gelinkt/ausgeführt; zentraler Cargo-/Native-
Build, native exakte Visuals/Ack, gemessene identische Fahrroute,
echte Split-/Koop-Prüfung bleiben Gates. CPU-Werte sind keine native
Frame-Abnahme.
