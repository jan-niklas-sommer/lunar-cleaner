# E244 – Eine gemeinsame native Präsentationspipeline für Kugelwelt und Fahrzeuge

**Status:** isolierter CPU/ECS-Adapter. Kein zweiter Weltgenerator, keine zweite Gameplay-/Save- oder Kollisionsautorität. Die produktive Registrierung im Kugelspiel liegt beim dortigen Eigentümer; keine Änderung am gesondert reservierten Spielbeispiel. Keine GPU-Abnahme in diesem Paket.

## Konkreter Anschluss

- `GlobalDecorEntry` enthält exakt einen vorhandenen `GlobalStreamRender` und einen vorhandenen `GlobalDecorRuntime`, beide auf den vom Session-/Weltbesitzer übergebenen `Arc<ForestTerrain>` und `Arc<ForestLayout>`. `install` verweigert Fremdprofil, falsche Chunk-Graphauflösung, fehlende Mesh-/Asset-Registry, bestehende Renderer oder übriggebliebene alte Roots. Es lädt keine zweite Welt und ändert keine Naturassetbank.
- `GlobalDecorEntryPlugin` plant genau einen exklusiven `global_decor_entry_tick` in `Update`/`GlobalDecorEntrySet`. Die bestehende Standalone-Stream-Schnittstelle bleibt mit ihren alten Tests kompatibel. Der neue Entry akzeptiert derzeit bewusst nur `inline_builds=true` mit begrenzten Jobbudgets; externe Worker bleiben im separaten, bisherigen Stream-Vertrag, statt einen nicht angebundenen Modus zu akzeptieren. Ein exklusiver Claim verhindert, dass ein versehentlich parallel hinzugefügter Standalone-Renderer die Eintrags-Meshes als alte Orphans räumt. Der Entry meldet eine konkurrierende Resource als Fehler.
- Der Pilot/Vehicle-/Sessionadapter setzt vor `GlobalDecorEntrySet` einen `GlobalEntryView::new(local_direction, remote_direction_or_none, actual_local_frame)`. Beide Richtungen werden normalisiert, nicht-finite und Nullwerte abgewiesen; identische Peerbeobachter dedupliziert. `set_view` macht die bisherige Ready-Aussage sofort ungültig. Der Entry wendet denselben Frame zuerst auf den Terrain-Stream, dann auf den örtlichen Dekor-Adapter an. Die geänderte Kameraposition selbst baut bei konstantem Observer keine neue Geometrie.
- **Koop-Grenze:** Bis zu zwei Beobachter reservieren Terrain in EINEM bestehenden globalen Chunk-Budget; für die entfernte Gegenstelle ist `peer_terrain_ready()` nur die tatsächliche aktive sichtbare Earth-Mesh-Präsenz. Sie ist ausdrücklich kein Nachweis ferner Häuser, Natur oder Fern-Kollision. Lokaler Avatar und lokales Fahrzeug verwenden denselben örtlichen Dekor-/WorldSupport-Runtime, nicht zwei Besitzer. Der Fernspieler erhält auf seiner eigenen Instanz den eigenen örtlichen Entry; die kanonische Host-Simulation nutzt ihre eigene autoritative Welt-/Supportlogik.
- `local_ready(radius_m)` verweigert veralteten Frame, fehlendes aktives ECS-Earth-Mesh, fehlendes Asset, nicht vorbereitete nahe echte Dekorszenen, nicht angewandte externe Road-/Habitatrevision oder Fehler. Es handelt sich um lokale Präsentations-/Kontaktbereitschaft, nicht Server-Autorisierung für Fahrzeuge oder Bewegung. Der Radius ist der tatsächliche Gameplay-/Kontaktbedarf des Aufrufers; die örtliche Residency ist begrenzt, nicht die gesamte Welt.
- Die bestehende Render-Selektion erhält die aktuelle Szene erst, wenn Bevy `AssetServer.is_loaded_with_dependencies` und `WorldInstanceSpawner.instance_is_ready` für das jeweilige Basis-/Frost-Paar melden **und** das beim Install übergebene `ScenePreparationGate` echte Material-/Schnee-/Kontaktvorbereitung bestätigt. Kein pauschales `true` verwenden. Alte vollständige sichtbare Szene bleibt bei noch nicht vorbereiteter Ersatz-LOD erhalten. Die lokale Bereitschaft verwechselt nie eine bloße logische Reservierung mit einem anwesenden ECS-Earth-Asset.
- Stufen kommen aus unveränderten `WorldSupport`-Bounds und dem vorhandenen authored UV-Mesh `global_masonry::step_mesh`. Der Entry hält die erzeugten Mesh-Handles exakt bis zum Ende ihrer aktiven Stufenentity-Lebensdauer und entfernt nur eigene, nicht mehr verwendete Assets. Kein altes generated mesh nach Unload; kein Mesh-Neubau nur wegen Rebase. Shared Cube-/StandardMaterial-/GLB-Assets bleiben beim vorhandenen Besitzer.

```rust
// Nur Module registrieren, die im eigentlichen Spiel noch fehlen.
app.add_plugins(GlobalDecorEntryPlugin);
// In der nativen Welt-Erzeugung, nach Material-/Asset-Erstellung:
GlobalDecorEntry::install(
    world, epoch, terrain.clone(), layout.clone(), streaming_settings,
    DecorSettings::globe_preview(), GlobalStreamBudget::default(),
    GlobalEntryView::new(pilot_dir, peer_dir, pilot_frame)?,
    GlobalStreamMaterials { earth, water }, decor_materials,
    existing_scene_preparation_is_complete, // vorhandenes produktives Gate
)?;
// In der akzeptierten Pilot-/Vehicle-Frame-Aktualisierung:
entry.set_view(GlobalEntryView::new(pilot_dir, peer_dir, pilot_frame)?)?;
// Nach GlobalDecorEntrySet, in den vorhandenen verbundenen Straßen-/Habitat-Systemen:
if let Some(patch) = entry.pending_presentation()? {
    // Revisionsschlüssel + stabiler lokaler Patch-Frame; vorhandene Geometrie und
    // Materialpainter gemeinsam erfolgreich anwenden. Alte Revision erhalten,
    // falls Aufbereitung noch nicht erfolgreich war. Kein zweiter Road-Renderer.
    existing_apply_road_habitat(&patch)?;
    entry.acknowledge_presentation(patch.key);
}
```

Doti ersetzt den bisherigen globalen manuell-spawnenden Dekor-/Terrainpfad, er installiert nicht zusätzlich `GlobalStreamingRenderPlugin` oder einen zweiten `GlobalDecorRuntime`. Externe Frost-/Habitat-/Road-Meshes behalten ihre bestehenden Besitzer; beim Weltwechsel deren Handles und angewandten Revisionsstand zurücksetzen und `GlobalDecorEntry::uninstall(world)` ausführen. Die nächste Welt darf erst nach erfolgreicher Entfernung der alten Roots installiert werden. Rebase der existierenden externen Mesh-Transforms weiterhin aus `patch.frame` in `entry.view().frame()`, unabhängig von Revisionsneubau. Bei Fahr-/Toolkontakt ausschließlich publizierten `entry.decor().support()` und aktive Scene-Slots verwenden; niemals Kopf-/Kamera-Position mit Body-Space verwechseln.

## CPU-Abnahme und verbleibende Gate

`cargo test --locked --offline --example forest_global_streaming_cpu -j 2` mit `FOREST_DECOR_ASSET_ROOT` auf dem vorhandenen verifizierten Staging `runtime-assets-beta-4815edf4`. Der eigene Harness startet CPU-only Bevy Asset-/GLB-/WorldInstance-Plugins, nutzt unveränderte native GLB-Pfade und dekodiert tatsächliche Mesh-/Materialdaten. Er registriert die für GLBs notwendigen Animation-/Reflection-Typen und den öffentlichen Bevy-StandardMaterial-Konverter mit echten GLB-Labels anstelle des GPU-PbrPlugin. Keine GPU und kein künstlicher Asset-Lader. Die auf 12 Pflanzen, eine Dorfgruppe und 80 Chunks reduzierte Prüfung testet begrenzte Residency statt einer Lastmessung. Das echte produktive Material-/Frost-/Kontaktgate, tatsächliche Straßen-/Habitat-Publikation, Fahrzeug-/Coop-Simulation und Pixelabnahme im laufenden Spiel bleiben offen; CPU-Harness bestätigt Asset- und API-Vertrag, nicht Release-Abnahme.


**Finales Ergebnis:** 1/1 neuer kombinierter CPU-Test bestanden (7,48 s), zusätzlich 48/48 bestehende Route-/Terrain-/LOD-/Streaming-/ECS-Regressionen (93,21 s, zwei Testthreads im vorigen Binary). Der neue Test beobachtet 80 aktive Chunks, 16 tatsächlich sichtbare Roots (12 Pflanzen und vier vollständige Basis-/Frost-Häuserpaare), sieben authored Mauerwerkstufen. Mindestens eine echte geladene WorldInstance blieb bei bewusst geschlossenem Caller-Gate unsichtbar; danach alle Mesh-, StandardMaterial- und tatsächlich referenzierten Image-Assets geladen, bevor die echte Aktivierung erfolgt. Reiner Frame-Rebase behält Mesh-ID, Root-IDs, Meshanzahl und Gesamtbuildzahl unverändert. Antipodaler Wechsel entlädt alte Roots und alte generierte Mesh-Assets, veraltete Revisionsbestätigung wird abgewiesen, Uninstall entfernt alle eigenen markierten Roots und erhält den fremden Sentinel-Mesh-Handle.

Der ursprüngliche Testbefund (19 texturierte WorldInstances rekursiv Loading, nur untexturierte Flechte sichtbar) war **kein Produktionsfehler**: Bevy 0.20.1 ImagePlugin preregistriert den ImageLoader nur, der tatsächliche Loader wird normalerweise im RenderPlugin registriert. Die CPU-only Prüfung registriert explizit denselben `ImageLoader::new(CompressedImageFormats::NONE)` für vorhandene externe relative PNGs. Das bestehende strenge produktive rekursive Asset-Gate wurde nicht geändert oder umgangen. Der echte produktive Material-/Frost-/Kontakt-/GPU-Gate bleibt offen.
