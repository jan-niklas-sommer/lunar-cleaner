# E249 – Autoritativer Welt-Support für entfernte Koop-Beobachter

**Status:** Host-Adapter bereit zur Integration. Alle drei fokussierten tatsächlichen CPU-Tests erfolgreich, vollständige CPU-Metadaten kompiliert. Nativer Koop-Test bleibt offen. Kein zweiter Renderer, kein Szenen-/Frost-/Assetbesitzer, keine alternative Physik oder Client-Posenautorität.

## Tatsächlicher Vertrag

`GlobalPeerSupport` besitzt einen gemeinsamen `WorldSupport` mit der Vereinigungsmenge benötigter tatsächlicher Dorfgruppen. Er verwendet **dieselben** `Arc<ForestTerrain>` / `Arc<ForestLayout>` des Host-Weltbesitzers und überprüft `matches_terrain`; bei Hinzufügen eines Dorfes werden aus der eingefrorenen Layoutidentität die Originalplatzierungen über `place_village` und `WorldSupport::load_for_layout` erzeugt. Dadurch werden originale `PlacementId`, Boden-/Fundamentprofil, Fels, Wand-/Türgeometrie, Treppen und exakte Portalverbindung zum gespeicherten `RoadId` genutzt. Terrain, Straßenrezept, Türen und Gebäude werden nicht umgebaut. Straßen sind kanonische feste Erde, kein neues Kollisionsmesh. Die vorhandene `GlobalPeerMovement` verwendet unverändert die Boden-/Wasser-, Treppen- und Blockierungsregeln von `WorldSupport`.

- Authentifizierte `SessionBinding` aus bestehender Transportverbindung; keine Netzwerknachricht kann einen Beobachter/Ort selbst setzen. Der Host-Fallback zur Verbindung ist vorhandener `HostSpawn`. Während des regulären Ticks stammen Richtungen ausschließlich aus `GlobalPeerMovement::snapshot(binding)`; Anzahl und vollständige Bindings werden abgeglichen. Fehler blockieren den Simulationstick statt leeren oder alten Support einzusetzen.
- Standardgrenzen: bis vier aktive Remote-Beobachter, höchstens 64 bekannte Peer-IDs, pro Beobachter höchstens vier notwendige Dorfgruppen, höchstens 24 publizierte gemeinsame Dorfgruppen (temporäre Staging-Obergrenze 2×24, alte Geometrie bleibt bis zum Erfolg). Radius 120 m plus tatsächlicher Siedlungsfreiraum und 20 m konservativer Portal-/Treppen-/Körperpuffer, optionaler 150-m-Haltebereich. Abfragegrenze nach der letzten akzeptierten Hostposition 24 m. Alle Pflichtgruppen werden geladen; wenn ein Profil/Lage die Grenze überschreitet, wird vor Veröffentlichung abgebrochen, niemals das nötige nächste Dorf still verworfen. Optionale alte Gruppen können vor Pflichtgruppen entfallen.
- Dorfgruppen desselben stabilen `VillageId` werden bei mehreren Beobachtern genau einmal gehalten. Neue Gruppen werden vor dem Entfernen alter aufgebaut; bei Fehler werden nur vorbereitete neue Gruppen entfernt und der publizierte Support bleibt intakt. Kein kompletter Planet-Scan der Gebäudemodelle pro Tick, nur die begrenzte Liste tatsächlicher Dorfanker; Geometrieaufbau nur beim Eintritt.
- Host-Join lädt vor `GlobalPeerMovement::connect` sowohl vertrauenswürdigen Fallback als auch den beim letzten bestätigten Grounded-Snapshot gemerkten Checkpoint-Ort. Nach erfolgreicher Verbindung prüft `finish_connect` den tatsächlichen akzeptierten Host-Snapshot gegen die vorbereiteten Positionen und übernimmt nur dessen notwendige Gruppen. Dadurch kann das alte erhöhte Innenraum-Fundament auch nach Disconnect/Entladen korrekt wieder bereitstehen. Die Checkpoint-Lage ist nur Host-eigene Laufzeitinformation, kein neues Save-Schema.
- Bei Disconnect wird genau die authentifizierte Session entfernt, nur nicht mehr referenzierte Gruppen werden entladen. Gleichzeitige/stale Socket-Close-Ereignisse einer alten Session können keine neue Session oder gemeinsam benötigte Dorfgruppe entsorgen. `clear()` am Ende der Welt beseitigt alle Support-Gruppen und Identitäten; nicht zum Wiederverwenden derselben World-Epoch verwenden.
- `support_for(&movement, binding, q)` prüft aktuelle authentifizierte Host-Position (bei neuer akzeptierter Bewegung zuerst `refresh`) und Abfrageabstand. Bei nassem Terrain bleibt `WorldSupport::walkable_ground` `None`. Ein leerer Support ist nur dann legitim, wenn die aus dem vollständigen Weltlayout geprüfte Umgebung tatsächlich kein Dorf enthält. Externe Sicht-/Baum-/Fahrzeug-/Objekt-Frost-Kollisionen und Werkzeugreichweite bleiben separat bei bestehenden Host-Gameplay-Aufrufern; diese Schnittstelle macht dazu keine falsche Freigabe.

## Integration des vorhandenen Host-Simulators

```rust
let mut remote = GlobalPeerSupport::new(world_id, terrain.clone(), layout.clone(), PeerSupportPolicy::default())?;
// Authentifiziertes Connect-Ereignis, niemals Guest-Position akzeptieren:
let candidate_support = remote.prepare_connect(binding, host_fallback)?;
match movement.connect(binding, &terrain, candidate_support, host_fallback, existing_host_obstacle) {
    Ok(_) => remote.finish_connect(binding, &movement)?,
    Err(error) => { remote.cancel_connect(binding)?; /* Connect ablehnen */ }
}
// Für jeden Host-Bewegungstick: diese gemeinsame Support-Instanz statt der
// lokalen DecorRuntime oder WorldSupport::default() verwenden:
let supported = remote.refresh(&movement)?;
let updates = movement.tick(&terrain, supported, host_tick, host_dt, existing_host_obstacle)?;
// Immer nach erfolgreichem Tick und vor dem Disconnect, damit der gespeicherte
// Support-Checkpoint mit dem tatsächlichen grounded Host-Checkpoint übereinstimmt.
remote.refresh(&movement)?;
// Einzelne Host-Supportabfragen (z. B. remote Körpersupport in Reichweite):
let supported = remote.support_for(&movement, binding, host_sample_direction)?;
// Verbindungsende exakt gleicher Binding:
movement.disconnect(binding)?;
remote.disconnect(binding)?;
```

Falls `finish_connect` fehlschlägt, den soeben erzeugten Bewegungsteilnehmer nicht veröffentlichen, seine exakte Session wieder disconnecten, vorbereiteten Support canceln und ggf. auch die ersetzte/inaktive alte Support-Session abräumen. Bei `refresh`-Fehler Bewegung stoppen und erneut mit gültigem Umfang prüfen. Der lokale Spieler/sein DecorRuntime bleibt eigenständig; diese gemeinsame Instanz dient ausschließlich dem vorhandenen **Host-Tick aller entfernten Peers**, niemals als neuer Sicht-Renderer. Beim Weltwechsel wird der alte Remote-Support geleert und eine neue Instanz mit neuer World-Identity erzeugt.

## CPU-Abnahme / Rest-Gates

`examples/forest_global_peer_support_cpu.rs` enthält zwei vollständige tatsächliche Seed-42-/Seed-95-Fern-/Antipodal-Dorfabläufe und einen Profil-/Kapazitäts-Test. Verglichen werden exakte `WorldSupport`-Frames/Stufen/IDs, erhöhte Innenräume gegenüber leerem Support, tatsächliche Straßen-/Portalrouten und über diese gesampelte Treppenhöhen, echte Host-Movement-Connect/Tick/Disconnect und Retained-Grounded-Rejoin bei weit entferntem Fallback. Ein realer nasser Spawn wird vom vorhandenen Simulator abgewiesen; unreferenzierte Gruppen werden nach Disconnect entfernt und stale Session-Close abgewiesen.

Direkter `rustc --test --emit=metadata` mit den bereits vorhandenen Rust-Abhängigkeiten erfolgreich; der zunächst fehlgeschlagene separate Link (fehlende Windows-Library-Suchpfade) wurde nach erfolgreicher Cache-Verlagerung nicht erneut benötigt. Finaler `cargo test --locked --offline --example forest_global_peer_support_cpu -j 1 integration:: -- --test-threads=1 --nocapture` ausschließlich auf dem vorhandenen E:-Cache, Debug=0, incremental=false: **3/3 bestanden**, 33,34 s, 42 andere Tests ausgefiltert. Tatsächlicher Seed 42: Fern-Dorf 6268,445 m entfernt, erhöhte Innenraumfläche 0,679201 m, 803 Portalsamples, maximaler Schritt 0,179899 m. Seed 95: 6268,599 m entfernt, Innenraum 0,540618 m erhöht, 1018 Portalsamples, maximaler Schritt 0,179902 m. Beide Läufe: drei tatsächlich geladene und drei entladene Dorfgruppen, erhaltene stabile Placement-ID/Frame/Approach-Stufen, echte Host-Movement-Verbindung, Tick, Disconnect und Retained-Grounded-Rejoin zum erhöhten entfernten Innenraum, nasser Spawn abgewiesen, stale Session/Profil/Kapazitätsgrenze fehlerfrei. Kein GPU-Lauf. Produktive Registrierung und echte Zwei-Instanz-Koop-Abnahme bleiben separat offen.
