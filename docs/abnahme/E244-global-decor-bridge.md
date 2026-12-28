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