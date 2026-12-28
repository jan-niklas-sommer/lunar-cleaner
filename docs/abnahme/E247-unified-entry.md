# E247 — produktiver Waldplanet: stabiler Decor-Anschluss

## Eine Terrain-Resource, ein Gameplay-Einstieg

Der bestehende native Einstieg `examples/forest_planet_global_play.rs` behält
seinen vorhandenen `GlobalStreamRender` inklusive Fleet-Zugriff, Terrain-
Observern, Gameplay, Kameraframe, Schneeshell, Audio und Fahrzeugnachweisen.
Die bestehende `GlobalDecorBridge` wird in PostStartup auf genau diese eine
Resource installiert. Gameplay (einschließlich Flotte und Gameplay-Proof)
ruft nach dem bisherigen `GlobalStreamingRenderSet` die stabile Dekoration
auf, vor dem bestehenden Terrain-Schneeshell-/HUD-/Gameplay-Proof-Pfad.
Kein zweiter Stream-Tick, keine zweite globale Welt, keine alte parallele
`refresh_decor`/`rebase_decor`/`open_doors`-Registrierung. Ausschließlich der
explizite historische E244-/Material-Review-Proof (`FOREST_GLOBAL_PROOF`)
behält diesen bisherigen Pfad. Fleet-Dateien bleiben unverändert.

## Reale Assets und synchroner Support

- Die bestehenden Original-GLBs und `global_decor_render` wählen die
  abgenommenen `forest/nature`-Modelle ab 64182ea9. Keine zweite Asset-Auswahl
  oder Änderung des freigegebenen Asset-Inhalts. Stabile DecorIds, aktuelle
  und wartende LOD-Welten sowie Türöffnungen und authored Stufen gehören dem
  vorhandenen DecorRuntime.
- Echte geladene WorldInstance-Kinder werden vor Aktivierung vorbereitet:
  gültiger Mesh/Vertex-Asset, StandardMaterial und vorhandene Image-
  Abhängigkeiten, explizite Kontaktklassifizierung als SolidBlocker. Nur
  eigene DecorScene-Kinder/Stufen; Fleet-Kontaktvorbereitung bleibt bestehen.
  Bereits erfolgreich vorbereitete LOD-Szenen werden nicht pro Frame erneut
  traversiert. Pending bleibt verborgen, bis die bestehenden Runtime- und
  zusätzlichen Material-/Contact-Gates erfolgreich sind. Die gesonderte
  autoritative Objektfrost-/Caps-Bindung kann die entsprechenden spezifischen
  Kontakte später ersetzen; hier nicht parallel eine zweite Marks-Resource
  erzeugen. Kein Objekt-Heat/Schmelzbudget vorgetäuscht.
- Bestehendes `WorldView` ist für Foot/Fleet ein Compatibility-Readcache, kein
  zweiter Placement-/Residency-Owner: Nur die veröffentlichten Dorf-IDs werden
  bei Änderung über `place_village`/`load_for_layout` deterministisch aufgebaut.
  Alle Gebäude-IDs, Modell, Basisframe, Wegpunkte und Stufengeometrie müssen
  dem live Bridge-Support exakt entsprechen. Die Holz-Hindernisse stammen
  direkt aus dessen veröffentlichten realen Ankern.
- `WorldView.center` ist erst gesetzt, wenn tatsächlich sichtbares Terrain,
  aktuelle vorbereitete Near-GLBs/Support und der bestätigte Road-/Habitat-
  Key für den aktuellen Observer/Frame bereit sind. Der Radius berücksichtigt
  Körperumfeld und aktuelle Werkzeugreichweite. Fehler setzen die alte
  Ready-Flag nicht fort und erscheinen im vorhandenen HUD.

## Verbundene Straße/Habitat

Der eine existierende Material-Painter erhält `DecorPresentationPatch` aus der
real veröffentlichten Dekor-Selektion. Neue Road-Mesh-Geometrie wird vor der
Materialinstallation geprüft; nur geänderte Road-/Habitat-Revisionen werden
installiert. Die alte Road-Entity wird durch die neue eine Entity ersetzt,
der alte Mesh-Handle freigegeben. Erst nach echter Installation beider
Revisionsbestandteile ACK des stabilen Keys im aktuellen Frame. Rebase bewegt
die vorhandene Road-Entity anhand ihres ursprünglichen PatchFrames, ohne
Road-Mesh-Neubau; auch während einer fehlgeschlagenen nächsten Dekor-Transaktion
bleibt die alte Darstellung in ihrem korrekten BodySpace. Freie Kamera und
Spielerposition benutzen unverändert den vorhandenen Terrain-Frame.

## Nachweis / Restgates

- Native Syntax-/Typprüfung: `cargo check --locked --offline --example forest_planet_global_play -j 1`, E-Cache, ein Job, Debug 0, Inkremental aus. Der native Pfad enthält weiter die tatsächliche Fleet-Quelle; keine separate Stub-Fleet.
- Relevanter realer Bevy CPU/ECS-Gate `forest_global_decor_bridge_cpu integration::actual_existing_stream` erneut gegen die freigegebene gestagte Natur `E:\lc-stage-approved-nature-fix-5f482755`: **1/1 bestanden in 10,21 s**. 16 echte GLB-Roots, sieben authored Steps, zwei Terrain-Observer, 77 aktive Chunks; echte Habitat-Bildmaske und verbundene Road-Mesh-/Materialinstallation; stabiler Rebase, kein zweiter Terrain-Tick und stale ACK verweigert. `E244_EXISTING_STREAM_BRIDGE roots=16 steps=7 active_chunks=77 stream_tick=34 real_glb=true habitat=true joined_road=true stable_rebase=true stale_ack_refused=true`.
- Der CPU-Gate prüft den eingebundenen Runtime/Bridge und echte genehmigte Assets, nicht einen neuen nativen GPU-Playtest. Full-game native Sicht-/Kontroll-/Fleet-Probe bleibt bei der übergeordneten Integration. Session-Koop-/Save-/Objekt-Mark-/Cap-/Normal-Shrink-Anschluss ist getrennte offene Main-Integration; keine zweite Marks- oder Wallet-Authority eingeführt.
**Finale native Typprüfung erfolgreich:** Main-Basis e5bd6fa6 (einschließlich
freigegebener Naturwahl und aktuellem Fleet-Stand), obiger exakter Check Exit 0,
1m 51s einschließlich Wartezeit am gemeinsamen Build-Lock. Einzige Warnung:
bereits vorhandener ungenutzter Import `volume::melt_mesh` in tool_vfx/runtime.rs.
Kein GPU-Prozess gestartet, CPU-Proof-EXE entfernt. Native Bedienungs-/Visuallauf
als eigenständige Abnahme ausstehend.