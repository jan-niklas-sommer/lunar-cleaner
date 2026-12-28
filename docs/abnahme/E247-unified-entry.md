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

## Native Objekt-Frost-Anschluss (gemeinsamer Foot-/Fleet-GlobePlay)

Der aktuelle tatsächlich gestartete Solo-/Fleet-Einstieg besitzt genau ein
`GlobePlay.object_marks: GlobalObjectMarks` neben der bisherigen FrostSurface
und ForestEconomy. Kein zweiter Marks-Resource und noch kein paralleler
GlobalSessionBridge im nativen Einstieg. Die bestehenden Fleet-Save-Dateien
und Ledger bleiben unverändert; dauerhafte gemeinsame Object-Mark-/Session-
Koop-Persistenz ist damit **nicht** behauptet.

Die bisherige `pilot_control`-Eingabeentscheidung (Focus, Shop, Besitz, Snow-
Ready, Fahrzeugpfad) bleibt erhalten. Der Fleet-Control-Branch kehrt wie zuvor
zurück, bevor ein Foot-Frame in `GlobePlay.queued_foot` eingereiht wird. Nur
Foot stellt das tatsächliche freigegebene RuntimeInput/dt bereit; der unmittelbar
verkettete exklusive `native_foot_dispatch` verbraucht diesen Queue-Slot genau
einmal vor dem einen vorhandenen Stream-Tick. Vorhandene Ressourcen werden
kurz scoped, die SceneContactQuery liest tatsächliche ECS-Meshes/World und
verwendet deren bereits propagierten LocalFrame. Die echte post-movement
Body-Kamera wird in diesen Frame projiziert, nicht in eine zukünftige Kamera-
Matrix. Der autoritative `tick_dispatched` taktet **einmal** den vorhandenen
ForestEconomy-Clock. `resolve_heat_target`/`dispatch_consumed_pulse` entscheiden
mit echtem Collider/Ray/GroundWitness und echter Reach; nur Ground führt zu
kanonischer bezahlter Area, Object nur zu bestätigten lokalen Marks.
Blocked/Exposed/Miss erlauben keine zweite Auszahlung. Objektänderungen dürfen
frische visuelle/Audio-Cues mit eigener Präsentationssequenz auslösen, niemals
einen Ground-Receipt, DirtyGround oder weiteres Geld. Der stationäre Native-
Proof zählt echte Zero-Receipts getrennt von bereits freiliegenden Ground-
Frames ohne verbrauchten Pulse; in beiden Fällen muss Area exakt gleich bleiben.

`native_object_scene` läuft nach tatsächlicher Transform- und Visibility-
Propagation und vor Sichtbarkeitsprüfung, nach bestehender Decor-Aktivierung.
Die bestehende `GlobalFrostScene` liest bestätigte Marks auf derselben aktiven
Globe-DecorRuntime. `GlobalVegetationCaps` erzeugt die tatsächlichen
Baumschneekappen; `GlobalBuildingFrostDeform` übernimmt bestätigte Roof-/Icicle-
Mesh-Reads, unveränderliche Source-Vertices und deren opake lokale geometrische
Normal-Schrumpfung; `GlobalVegetationIcicles` verkürzt die echten Kronenzapfen
entsprechend derselben bestätigten Marks. Unvorbereitete/unsupported Roof-
Primitives bleiben vor dem Picker SolidBlocker, bis der Deform-Owner einen
unveränderlichen Vertex-Witness besitzt. Base-GLBs bleiben unverändert echte
Blocker. Es wird kein Solid-Blocker maskiert, um einen Hit hinter der Fassade
oder am Boden zu erzwingen. Fehlgeschlagene Scene-Aktualisierung setzt den
aktuellen ObjectSceneFrame nicht bereit; Foot-Heat wartet auf den tatsächlichen
aktuellen propagierten SceneFrame. Die separate autoritative wiederholte
Kontaktabbildung auf bereits geschrumpftem Mesh und gemeinsamer Save/Koop-
Anschluss bleiben getrennte Integrationsgates.

Exact native check auf Main 43376730 (shared dispatch, Roof-Deform und
Kronen-Icicle-Module): `cargo check --locked --offline --example forest_planet_global_play -j 1`
**Exit 0, 11,18 s**, E-Cache, ein Job/Debug0/kein Inkremental. Bestehende
Warnungen in tool_vfx/runtime und global_vegetation_caps; keine Fremddatei
repariert. Separates natives CPU-Minimalfixture verwendet den wirklich
registrierten exklusiven Foot-Queue-Consumer, echtes Terrain und echten ECS-
Triangle-Blocker; die realen GLB-Roof-/Tree-Contact- und Presenter-Gates bleiben
in den jeweils bereits abgenommenen E245/E281-Modulen. Kein GPU-Lauf.

### Synchroner Fahrzeug-Witness

`GlobePlay::notice_vehicle_delta(delta, before, stream)` ist ausschließlich ein
synchroner Host-Read- und Render-Notice-Hook unmittelbar nach jedem echten
Disc. Er validiert Rasterprofil, geänderte Tiles gegen den tatsächlichen
Nachzustand, monotone alte Skalare, Zellanzahl und kanonische Flächenbilanz.
Ungültige Witnesses führen nicht zu `notice_delta`. Die letzte echte Delta-
und BeforeTiles-Kopie bleibt lokal für den späteren Story-Anschluss erhalten;
ein Story-Observer muss hier jeden Empfang synchron verarbeiten. Keine
Wiederholungs-/Persistenzhistorie, keine neue Auszahlung, keine Fleet- oder
Story-Save-Migration. Ein zukünftiges exklusives Fleet-System muss nach
`native_foot_dispatch` und vor `GlobalStreamingRenderSet` laufen; die bisherige
Fleet-Control-Invocation muss dazu explizit übertragen und nicht zusätzlich
registriert werden. Fahrzeugsteuerung stellt weiterhin keinen Foot-Queue-Slot.

Der erste verlinkte Native-CPU-Lauf zeigte einen unterdrückten bestätigten
Bodeneffekt: die Oberfläche sank beim echten Puls aus der alten Punkt-
Distanz-Toleranz. Cues vergleichen deshalb die kanonische radiale Adresse
statt der veränderlichen Höhe, niemals einen erfundenen Receipt. Erneuter
exakter Native-Cargo-Check inklusive des Fahrzeug-Witness: Exit 0 (10,85 s).

Der korrigierte tatsächliche native CPU-Test
`cargo test --locked --offline --example forest_planet_global_play -j1 native_foot_dispatch_consumes_queue_once_and_respects_blocker -- --nocapture --test-threads=1`
war **1/1 grün** (8,19 s, 176 andere Tests gefiltert, E-Cache). Marker:

```text
E245_NATIVE_FOOT_DISPATCH paid_m2=0.009976857 visual_seq=1 blocker=true queue_once=true repeat_no_pay=true object_marks=0
E245_NATIVE_VEHICLE_WITNESS fresh=true malformed_rejected=true no_extra_pay=true
```

Das Testfixture verwendet echte FrostSurface, ForestEconomy, Terrain und
ECS-Blocker; die tatsächliche Vehicle-Disc-Witness-Bilanz wird ohne zusätzliche
Auszahlung bestätigt und ein manipuliertes Delta vor Render-Notice verworfen.
Dies ersetzt keine live GPU-/Objekt-Playtest-Abnahme.

### Native Live-Kontakt nach Gebäude-Deformation

Der native `ToolContact::Object` übernimmt `hit.live_body_point` (tatsächlicher
gerenderter Schnittpunkt) und die Live-Normale. VFX-Endpunkte bleiben deshalb
beim Schrumpfen auf dem sichtbaren Mesh; `hit.site` bleibt für stabile lokale
Marks, Coverage und Bestätigung in den unveränderlichen Restkoordinaten.
Blocker-Feedback liest bereits die echte SceneContact-Oberfläche. Das globale
Audio verwendet unverändert die bestätigte Cue-Sequenz (kein eigener
Restkoordinaten-Endpunkt). Kein zusätzlicher Kontakt-/Payout-Pfad und keine
Änderung am alten Fleet-Restore-API vor der abgestimmten Übergabe.

Exakter Native-Check auf a432ad66: `cargo check --locked --offline --example forest_planet_global_play -j1` Exit 0 (1m 35s inkl. Cache-Lock). Nur zwei bereits bestehende Importwarnungen, kein GPU-Lauf.

## Gemeinsame native Gesamtprobe

`forest_planet_global_play.exe --gesamtprobe --fahrzeuge --probefahrt` nutzt
**einen** bestehenden GlobePlay, kanonische FrostSurface, ForestEconomy, Fleet,
Terrain/DecorStream und lokal autorisierte Object-Marks. Gesamtprobe impliziert
Sandbox (unbegrenzter Einkauf/all echte Fahrzeuge, keine Migration oder
Überschreibung regulärer Saves), beginnt tatsächlich zu Fuß neben dem
geparkten Startfahrzeug und richtet die Kamera zur Homebase. Die separaten
bisherigen Proof-/Review-/Normalmodi bleiben unverändert.

Die neueste echte Homebase-GLB wird direkt als WorldAssetRoot aus dem
abgenommenen festen Gebäudeframe geladen, bei Rebase nachgeführt, und
WorldSupport nutzt deren echte Rampen/Innenraum-Unterstützung sowohl initial
als auch nach Decor-Supportwechsel. Der bestehende HomebaseLifePlugin bindet
Katze, Körbchen, Feuer und Dampf an dasselbe echte Haus, kein Proxy. Die
Eingabe-Freigabe wartet auf dessen echte WorldInstance-Bereitschaft. Die
bestehende freigegebene Natur-Asset-Quelle und die stabilen lokalen
Schnee-/Objekt-Coverage-Owner bleiben aktiv.

F6 schaltet auf Fuß zwischen echter Egoperspektive und einer Chase-Ansicht mit
neuester vollständiger Winterfigur in der tatsächlichen Body-Space-Pose um.
Bei Chase-/Fahrzeugansicht ist die Ego-Hand-/Werkzeugdarstellung verborgen;
Auftauen auf Fuß ist nur bei echtem First-Person-Aim freigegeben. G bleibt
Fahrzeugmenü, F Ein-/Aussteigen, V reale Fahrzeugkamera, B tatsächlicher
Werkzeugkauf. Die native Cozy-Feldtasche erhält echtes Wallet, kanonische
Fläche, tatsächlich ausgewähltes Werkzeug und realen Ground-Scan, nicht einen
zweiten Economy-/Story-Owner. Fleet behält seine eigenen Instrumente und
Garage; der alte Debug-Text ist verborgen, außer beim noch real textbasierten
Werkzeugshop. Kein erfundener Story- oder Koop-Status in dieser Sandbox.

Exakter Native-Check auf ecb2b6d8: `cargo check --locked --offline --example forest_planet_global_play -j1` Exit 0 (37,64 s, E-Cache, ein Job, Debug0, kein Inkremental). Nur zwei bereits vorhandene Importwarnungen.
Der endgültige native Paket-/GPU-Start und visuelle gemeinsame Playtest sind
separate Gates des Kernteams; diese Bindung startet keine weitere Spielprobe.
