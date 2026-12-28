# E245 – Globaler Frost-Szenenadapter

Der Adapter `global_frost_scene.rs` verbindet die **eine** tatsächlich publizierte DecorRuntime, bestehende GlobalObjectMarks-Autorität und das bereits implementierte GlobalVegetationCaps-Presentation. Kein zweiter Welt-/Frostgenerator, keine lokale Patch-Kopie, kein zusätzlicher Heat-/Economy-Pfad, kein neues GPU-Material, keine neue Ressource.

## Einbindung

Nach DecorRuntime-Tick und tatsächlicher Transform-/Sichtbarkeitspropagation, vor der nächsten Szenenabfrage:

```rust
let result = sync_frost_scene(
    world, &decor_runtime, &mut existing_caps, &confirmed_marks,
    FrostSceneInput {
        frame, observer_body, dt_s,
        building_vertex_budget,
    },
    &existing_cap_snow_material,
    |id, mesh, revision| needs_original_mesh_read(id, mesh, revision),
    opaque_building_coverage,
)?;
```

Der Aufrufer behält die bestehenden Materialien, Cap-Ressource und autoritativen Marken; auf keinen Fall eine zweite Ressource installieren. Die Reihenfolge ist wichtig: echte dekorative Root-/LOD-Aktivierung und Sichtbarkeitspropagation, dann Rebase und Cap-Synchronisierung im aktuellen LocalFrame, dann Kontakt. Hidden/pending GLB-Instanzen bleiben bis zur bisherigen ScenePreparationGate unsichtbar und werden nicht als aktive Schneefläche gelesen.

- Preflight bindet aktive und pending Scene-Entities an die publizierte stabile DecorId, tatsächliche Root/Slot-Zuordnung, active/requested LOD und Frost-/Base-Rolle. Fremde/duplizierte Scene-Entities, ungültige Mesh-/Materialressourcen oder ungültiger Input werden abgelehnt; der vorhandene rein visuelle Cap-Cache wird geleert, keine Autorität verändert. Bei Fehler darf die native Eingabesimulation keinen vorherigen Frostkontakt verwenden.
- `GlobalVegetationCaps::sync` ist weiterhin der einzige Cap-Generator; unveränderte World-Space-Rebase-, LOD-/Source-Revision-, Mesh- und Animationslogik. Dieselben bestätigten Marken steuern die bestehende tatsächliche Cap-Dicke.
- Nur tatsächlich aktive sichtbare BuildingShell-Meshes werden über das vorhandene `active_geometry` und `read_visual_mesh` verarbeitet. Die Ausgabe enthält pro extrem lokalem tatsächlichem Quellvertex den bestätigten Scalar und die stabile Geometrieidentität. Kein Gebäudecentroid, keine projizierte Bodenfrost-Maske. Die Reads sind auf die bestehende Vertizesgrenze bzw. das kleinere Caller-Budget und maximal 512 Mesh-Reads je Tick begrenzt; Request-Funktion erlaubt ausschließlich tatsächlich neue/dirty Quellen und verhindert dauernde Kopien. Deferred- und unavailable-Zähler beachten; niemals eine gesamte Gebäuderevision nach Teilbatch als fertig markieren.
- `opaque_building_coverage` akzeptiert ausschließlich echte opaque StandardMaterial-Authoring-GLBs. Ein bestehender normal-shrink/shader Presenter kann die tatsächliche Coverage-Policy als Callback liefern (ShaderVertexAlpha nur bei echtem registriertem Alpha-Mesh). Sonst wird das Mesh konservativ SolidBlocker, nie ein erfundener SnowSurface. Bestehende Basis-/Wandklassifikation und pending ScenePreparationGate bleiben beim zentralen Decor-Owner.

## Ehrliche Restgrenzen

Es existiert keine isolierte globale Gebäude-Normal-Shrink-Presentation im Ausgangsstand. `preview_local_frost` ist privat an die lokale Patch-Geometrie, Shader-Buffer und TreeMelt gekoppelt; sie ist nicht direkt für beliebige sphärische Renderframes wiederverwendbar. Daher liefert der Adapter die bereits existierenden echten `ObjectVisualRead`-Daten an den jeweiligen tatsächlichen Gebäudepräsentationsowner, er erfindet keinen zweiten Building-Snow-Renderer und deformiert keine GLB-Quellmeshes. Für native Gebäudedeformation müssen ursprüngliche, unveränderliche Vertex-/Supportanker und Reihenfolge erhalten bleiben; niemals bereits deformierte Vertizes als Ausgangsdicke neu interpretieren. Ausstehende native Einbindung/Shader- und GPU-Qualitätsabnahme explizit offen.

## Verifikation

`examples/forest_global_frost_scene_cpu.rs` direct rustc im vorhandenen E:-Bevy-Cache, ein Codegen-Worker, debug=0, ohne GPU: **67/67 Tests grün**, 166,48 s. Reales seed42-R2000-Layout, tatsächlicher Bevy AssetServer/GLTF-Loader und WorldInstance-Aktivierung mit dem vorhandenen Asset-Stage. Headless-fixture propagiert Sichtbarkeitsflags ausdrücklich nach tatsächlicher Aktivierung; kein gerenderter Pixel-Nachweis.

- Vier reale publizierte Gebäude, **216 aktive Frost-Primitive / 28.415 bestätigte Quellvertex-Samples**, acht bestehende pro-Plant-SnowCaps. Hidden pending produziert null Reads/Caps.
- Authentifizierte vorhandene Markensnapshot-Konstruktion (kein neuer Heat-/Receipt-Pfad) auf je einem tatsächlichen Gebäudevertex und generiertem Cap: lokal clear/frozen zugleich, andere Gebäude unverändert, identische Quellmeshpositionen, 8 Caps weiterhin stabil. Revision 2 exakt; Bodenfrostsnapshot unverändert, keine Auszahlung.
- Budget 0 delegiert exakt 216 Reads; Skip-Request liest null Vertizes. Nicht deklarierte Coverage setzt den Meshkontakt auf SolidBlocker. Tatsächlicher 17/8/12m Rebase behält dieselben Gebäude-Samples, identische Cap-Geometrie und Entity-ID; kein zweites Cap. Fremde nicht publizierte DecorScene erkannt und abgelehnt, abgeleitete Caps entfernt, Markensnapshot unverändert.
- Bestehende DecorRuntime-/Placement-/Support-/Coverage-/Kontakt-/Terrain-/Frost-Regressionen ebenfalls grün, u.a. 288 Gebäude mit maximaler Step-Höhe 0,227067 m und stabiler Root-Lifecycle.

Temporäre Test-EXE im E:-Cache wurde nach dem Lauf entfernt. Keine native visuelle Gebäude-Deformation/Shader-/Multiplayer-Abnahme behauptet.
