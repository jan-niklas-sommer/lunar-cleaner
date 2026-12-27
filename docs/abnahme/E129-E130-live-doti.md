# E129/E130 – Produktiver Stationsowner, sichere Asset-/Fahrweg-Gates

Stand `94613cc`. Der vorhandene E80/E81-Homebase-Code und die freigegebene Cozy-Gestaltung bleiben erhalten. Es existiert **kein** freigegebenes Workshop-/Hangar-GLB in `assets/models/home_base/`; dieser Ordner enthält ausschließlich das ursprüngliche README und zwei Stationsschilder. Keine Gebäudemodelle neu erstellt oder fremde Claude-Assets ersetzt. Außerdem besitzt der tatsächliche E109 Fahrzeug-Contact-/Drive-Path im aktuellen Stand noch keinen HomeBase-Plattform-/Stationshindernisadapter (Bewegung der Spielfigur, Platzierung und Fahrzeugkauf nutzen den ursprünglichen Base-Owner). Deshalb sind Werkstatt und Hangar aktuell tatsächlich **nicht kaufbar**, auch wenn Forschung/Geld ausreichen. Das ist eine sichtbare, ehrliche Sperre, kein Erfolgsvorwand.

## Tatsächlich produktiv angeschlossen

- `game::station_runtime::StationRuntimePlugin` verbindet die bestehenden `WorkshopState`-/`HangarState`-Kerne, tatsächliche `FrozenCampaignProfile`-/Volume-/Homebase-/ResearchState-Instanz, echte `Ledger`-Kauftransaktion, `Fleet`, `Robots`, `Buildings`, `GasNetwork` und `PowerNetwork`. Authentifizierte vorhandene `TickActions` werden ausschließlich auf Host/Solo abgearbeitet, explizite Zielstufe statt „next“. Doppelte/konkurrierende Käufe bleiben idempotent, keine Geld-/Inventar-/Fahrzeug-/Bau-Duplikation. `StationView` ausschließlich transient mit validierender Dekodierung; begrenzte Bestands-ID-Anzeige und tatsächliche Speicher-kWh über `HangarState::stored_kwh` aus dem vorhandenen PowerNetwork (kein zweites Lager). `active_motion_goal(world,slot)` liefert nur für echte bestätigte freie Berths unter realer E109-Integration den vorhandenen `HangarState::motion_goal`; Cessna bleibt manuell gesteuert, bestehende Roboterarbeit bleibt autoritativ.
- `StationSave::{capture,required_paid_assets}` und `install_stations(world, Option<StationSave>)` validieren beide echten Stufensnapshots mit tatsächlichem eingefrorenen Profil, Seed, E80-Anker, Forschung, Preisen, tatsächlichen Besitz-IDs und berechneten Layouts, bevor beide Owner installiert werden. Normale alte Welten bleiben ohne Ausbau. Neue unpassende optionale Standorte bleiben base-only; gespeicherte inkonsistente Stufen werden abgelehnt. `HomeBase` besitzt ausschließlich `#[serde(skip)]` berechnete Stationskollision aus tatsächlich bezahltem und validiertem Layout; ursprüngliche HomeBase-Draht-/Save-Bytes unverändert. Rebuild nach bestätigtem Stage-Kauf/Restore/normalem Base-Replikat. `forget_player(world,id)` für bestätigten Netz-Disconnect auch bei Sequenzreset, normaler FixedTick erkennt fehlende Spieler.
- `StationCollision` ergänzt bestehende `HomeBase`-Abfragen um echte Deck-/Rampen-/Dach-/Werkbank-/Post-Solidverträge, getrennte reservierte Stellplatz-/Fahr-/Umbau-Hüllen (Hüllen sind nie solide Raumcollider). Vor Kauf/in historischer Welt keine Erweiterung. Spieler-Fußunterstützung, tatsächliche vertikale Unterseiten, horizontale Hindernisse und Platzierungsabfragen nutzen denselben Owner. `station_vehicle_floor(dir,previous_contact_height,terrain_height,max_step)` liefert echte geeignete Deck-/Rampenoberfläche ohne auf ein höheres Dach zu springen; `station_vehicle_clearance(from,to,hull_radius,height)` prüft konservative tatsächliche Sweeps gegen bezahlte Solidformen. Diese beiden APIs sind für die E109-Fahrtintegration vorbereitet; sie werden noch nicht fälschlich als im Fahrzeugcontroller aufgerufen ausgewiesen. `StationDriveIntegration::for_verified_drive_adapter(epoch,workshop,hangar)` ist ausdrücklich nur Registrierungsvertrag des **echten** kontrollierten E109-Fahrt-/Robotowners nach erfolgreichem realen Routennachweis; kein Aufrufer hier, keine Bool-Freigabe aus UI, Save oder Gast.
- `HomeBaseModelsPlugin` bindet tatsächliche vorhandene `ModelSlot`-/`ModelReady`-/sichtbar aktive importierte `WorldAssetRoot`-Instanz ein. Kandidat vorher verborgen, kein Blockout, keinerlei zusätzliche primitiven Baukörper/Modelle. Tatsächliche GLB-Knoten, lokale Transformketten, geladenes `Mesh::ATTRIBUTE_POSITION` und Triangleindices werden gemessen; die benannten Collider müssen reale exakte acht Eckpunkte, geschlossene Kanten und Volumen innerhalb konservativer 2cm/3% Maße aufweisen. Alle realen Bounds-Marker werden vor Verwendung der kanonischen stabilen Planwerte gegen die geladenen Positionen geprüft. Tatsächliche sichtbare Material-Meshes außerhalb der Collider sind notwendig; Collider-Hilfsmesh selbst bleibt verborgen. Garage- und Hangartore müssen in echter offenen, passierbaren Ruhestellung vorliegen, tatsächlicher Liftkörper in bündiger Ruhestellung. ModelReady allein oder ein bloßer Empty-/Anker-GLB ist ausdrücklich nicht ausreichend. Erst echte erfolgreiche Messung und passende Route erlauben Host-Kauf; erst bezahlte Stufe plus echter Import schaltet dessen vorhandenen Renderroot sichtbar. Native `GarageProof` aus E132/E133 wird nur nach exakt `GarageProof::from_measurement(epoch,plan,real_measurement)` und tatsächlichem gekauftem/realer Fahrintegration bereitgestellt, niemals aus einem Testmodell oder künstlichen Trigger. Fehlt der Import/Route/Stage, Ressource entfernen; der E132/E133-Owner kontrolliert außerdem den tatsächlichen Fahrzeugbestand, geparkte Hülle/Spieler/Belegung.
- `ui::workshop::{WorkshopUiPlugin,mount_station,refresh_station}` sind echte DE/EN Cozy-Feldbuchsektion auf dem EXISTIERENDEN Produktionsmenü (keine neue Kamera/InputMode/Modalroute). Native `Button`, `Activate`, `TabIndex`, `InteractionDisabled` und bestehende `UiSignals`; nur korrekte lokale Play/Menu-Epoch/Verbindung und tatsächliche Host-Quote erlauben eine bestehende Outbox-Action. Zeigt Preis, Forschungs-/Standort-/Asset-/Fahrweg-Gates, echte nachweisbare Buchungsantwort, vorhandene freie Cessna/Roboter/Speicher-ID-Auswahl, bestätigte Stellplatzphase, echte kWh, geöffnete Tür, Disposition/Abfahrt/Lösen. Keine fake Inventarpositionen. Native Fokus wird über denselben WidgetKey beim Refresh wiederhergestellt, alte gesperrte Aktion nicht übernommen. Fehlende Claude-Art bleibt klar als „Originalmodell fehlt – keine Abbuchung“ mit zusätzlicher offener Fahrweg-Anforderung sichtbar.

## Exakter Bedarf an Claude / reale Art-Vertragsdateien

Nur die ursprünglichen bearbeitbaren, vom Projekt autorisierten Modelle. Der tatsächliche Profil-/Standortplan ist `WorkshopState::plan()` / `HangarState::plan()` (in Metern im bestehenden E80-Frame +X rechts, +Y oben, +Z hinten). Je nach wirklich gewählter Seite erwartete Pfade `models/home_base/workshop_right.glb` oder `workshop_left.glb`; Hangar `hangar_left.glb`, `hangar_right.glb`, `hangar_rear_left.glb`, `hangar_rear_right.glb`. Kein automatisches Spiegeln/Skalieren beliebiger Geometrie, insbesondere kein falsches Schriftbild, verzogener Lift oder abweichende Pin-Zentren. Exakte `plan.anchors` vollständig als **eindeutige GLB-Knoten**. Werkstatt: `Zone_{WorkshopZone:?}_Min/Max`, `COL_Deck`, `COL_Ramp` (echte geneigte Ober-/Unterflächen), `COL_Roof`, `COL_Workbench`, `COL_Post_0..3` gemäß `StationCollision::workshop(plan)`, sichtbarer `Joint_Lift` in bündiger Ruhestellung, sichtbarer `Joint_GarageDoor` wirklich außerhalb des Tür-Fahrwegs. Hangar: `Zone_Roof_Min/Max`, `Bay_{BerthId:?}_{Corridor,Berth,DoorSweep}_Min/Max` (DoorSweep nur fahrbare Buchten), `COL_Roof`, `COL_Post_0..7` nach `StationCollision::hangar(plan)`, tatsächliche `Joint_Door_Aircraft`, `Joint_Door_RobotLeft`, `Joint_Door_RobotRight` mit realer Meshgeometrie in offener Ruhestellung. Kollisionskörper ohne doppelte/fehlende Flächen, keine Hülle über gesamter begeh-/befahrbarer Raumfläche. Sichtbare tragende Geometrie, Anker, reale Mechanik und Stil durch Modellteam; die echten beweglichen Lift-/Tor-Kollisionszustände und deren Steuerung müssen vor endgültiger Abnahme mit genau diesen nativen Meshes geprüft/ergänzt werden. Der Adapter zeichnet keine geschlossene Tür auf, durch die Fahrzeuge anschließend unbemerkt hindurchfahren könnten.

## Zentrale Integration (Root)

1. `pub mod station_runtime;` unter game, `pub mod workshop;` unter ui. `StationRuntimePlugin` im echten GamePlugin/Spielbesitzer einmal registrieren; `WorkshopUiPlugin` im echten UI-Plugin einmal registrieren. Bestehende ActionKind Varianten am Ende ergänzen: `WorkshopPurchase { target: crate::models::base_workshop::StationStage }`, `Hangar { command: crate::game::base_hangar::HangarCommand }` (nicht kontinuierlich). Bestehende authentifizierte Action/OrderId-Sequence/Host-Queue bleibt alleiniger Besitzer. Auf tatsächlichen Netz-Disconnect `station_runtime::forget_player(world,id)`.
2. In bestehendem `ui::production::mount_page(p,...)` neben GarageBody `crate::ui::workshop::mount_station(p)`; am Anfang desselben `refresh_page(world)` `crate::ui::workshop::refresh_station(world)`. Keine Änderung am Production- oder E132/E133-Garage-Code in diesem Branch. GarageProof-Typ kommt vom E132/E133-Agenten (`vehicles::upgrade_runtime`).
3. Save/Net-Versionierung: StationSave explizit nur für Kampagne erfassen. Beim echten staged Save-/Join-Validation `install_stations(world,saved)` **nach** installierter/readback-validierter VolumeRound, FrozenCampaignProfile, ResearchState, HomeBase, Gas/Power/Fleet/Robots/Buildings. `StationSave::required_paid_assets()` in aktuellem Contentpack validieren, fehlende bezahlte Originalassets nicht still als spielbare Leergeometrie laden. Autoritativ bestätigte Stufensnapshots bei Kauf/Disposition an Gast über denselben bestehenden kampagnenspezifischen Statepfad zuführen, kein Guest-Default für bezahlte Zustände. `StationView` ist nur O-Ton/Quote/Anzeige transient; keine Ersatz-Save-Autorität. `sync_paid_collision` auch nach tatsächlichem Snapshot-/Base-Install bevor Bewegung. Legacy HomeBase-Drahtbytes bleiben bytegleich.
4. Tatsächliche E109-Drive-/robot route integration: bei E109 realen Rad-/Footprint-Samples dort, wo tatsächlicher Terrain-Contact Eigentümer ist, `HomeBase::station_vehicle_floor` mit altem Kontakt, tatsächlicher Terrainhöhe und bestehender Fahrzeugklasse Schrittgrenze; reale Hull-Sweeps über `station_vehicle_clearance`, auch Rampenübergang/unter dem Deck/Roof-/post cases. Existing `active_motion_goal` nur für bestätigte Einheit/Route konsumieren; keine direkte Position setzen, keinen bestehenden Robotjob überschreiben. Nach tatsächlichem Native-/CPU-Route-Beleg `StationDriveIntegration` mit aktuellem Epoch und echten Planidentitäten registrieren. Ohne diesen Anschluss BLEIBT DIE KAUF-/GARAGE-FREIGABE AUS.

## Prüfung und offene Gates

Alle Dateien `rustfmt --edition 2024`, `git diff --check`; keine eigene parallele Cargo-/GPU-Reihe. Zusätzliche CPU-Regressionsprüfungen: `e129_e130_live_missing_original_assets_do_not_charge_actual_host_ledger` (echte Seed42 Campaign/Research/Host+Guest Orders/Ledger, kein Debit, kein Ghost Collider, StationSave Readback und ungültige Transient-Dekodierung), `e129_live_canonical_collider_contract_matches_actual_seed_and_old_homebase_save_bytes` (deterministische bezahlte Geometrie-Vertragsprüfung am echten Seed, Fahrzeug-Boden/Rampe/Post, Legacy-Bytes exakt unverändert; **kein** vorgetäuschter nativer Bau), `e129_station_controls_fail_closed_on_missing_art_or_drive` (native Button-Aktionsberechtigung). Zentral kompilieren/testen `cargo test --locked e129_ -- --nocapture` + `cargo test --locked e130_ -- --nocapture`. Vorherige Kern-Tests E129/E130 R19 grün; neue Adaptertests noch nicht ausgeführt. Tatsächliche drei Native-Gates bleiben ausdrücklich offen: Claude-Originalausbau/Hangar-GLBs inkl. echter Kollisions- und beweglicher Baugruppen; echte integrierte E109 Fahrzeug-/Robotroute/Mechanik; Vorher/Nachher-Sichtbeleg, zwei Spieler parallel hinaus, echtes Cessna/Roboter getrennt ausfahren, Save/Rejoin. Keine falsche Abnahme, kein neues Art-Asset, kein Voll-GPU-Lauf.

## Zentrale Integration (R25, echte vorhandene Pfade)

Ausgang `4c59cee`: die drei isolierten Vorarbeiten `7e1debe`, `b535a13`,
`04b27b7` enthalten echten StationOwner, Modellimport *und* den bereits
geschützten E126-StationDaylightPlugin, realen E109-Support/Swept-Adapter aller
fünf Fahrzeuge sowie E211-Helfer-/Roboterbewegung. Keine neue Modell-/Texturdatei.

- `GamePlugins` und `UiPlugins` registrieren StationRuntime/WorkshopUi.
  Bisherige ActionKind-Ordinalwerte bleiben, nach Dispatch zwei diskrete
  WorkshopPurchase/Hangar-Varianten. Bestehende authenticated Guest-Orderlimit,
  HOST/Solo/Actor-/Ledgerprüfung, dieselbe Produktionsseite, gleiche nativen
  Bedienelemente. Confirmed guest_joined/guest_left rufen exakt einmal die
  transienten Station-Orderbereinigungen auf (E211 unverändert).
- Keine neue Pflicht-Registry-Spalte: StationView bleibt gewöhnliche lokale
  Resource. Save `__station_save_v1` ist **nur bei tatsächlich bezahltem Ausbau**
  vorhanden, sonst identische alte Speicherbytes. Der ungekaufte Layoutowner
  entsteht erneut deterministisch aus bereits existierendem eingefrorenem
  Profil, E80-Anker, realer Relief-/Gasplatzierung. Host Snapshot/Delta nutzt
  separaten optionalen `__station_host_v1` nur bei aktiver produktiver
  Kampagnenstation (Ownerzustand plus begrenzter transienter Quote/Receipt).
  Unveränderte Stationsdaten nicht pro Tick kopieren; Host erkennt Änderungen
  auch im Idle, Refresh vor tatsächlichem Output. Normale Alt-/Nichtkampagnen-
  Runde ohne Station behält exakt vorherige Snapshot-/Delta-Tags. Unbekannte,
  doppelte, zu große (128 KiB) oder überzählige Daten werden abgelehnt.
- Detachtes Save-/CP02-/Net-Prepare prüft tatsächliche eingefrorene Station-
  Regeln/ResearchState aus dem bereits validierten CP02-Außenprofil,
  tatsächlichen VolumeRound, HomeBase, Fleet, Robots, Gas, Buildings und Power
  gegen identische Workshop-/Hangar-Layouts, bezahlte Stufe und vorhandene
  eindeutige IDs. `prepare_cancellable_profile` erhält nun die tatsächliche
  optionale **bestätigte** Forschung vom bestehenden Archiv (kein lokal
  nachgeladenes Profil, kein hypothetischer Rank). Keine bezahlte Stufe/Identität
  bei Same-Planet-Save-/Rejoin- oder Delta-Nachfolger verlieren. Ungekaufte
  Stufen lassen keine Ersatzgeometrie entstehen.
- Gastdelta prüft den optionalen Stationowner innerhalb desselben E97/E199
  Sparse-Checkpoints mit eingehenden tatsächlichen Registry-/E161-
  Balancing-/Research-Kandidaten. Bei falschem Stationsstatus rollt unverändert
  einmal derselbe Checkpoint zurück: weder Abtrag, Ledger, Expedition, Regeln
  noch Station werden veröffentlicht. Erst nach allen echten Prüfungen
  `install_prepared_station`; danach baut die vorhandene HomeBase die aus
  tatsächlicher bezahlter Stufe abgeleitete, serde-skipped Kollision neu.
  Kein konkurrierender Gelände-/Eiskollisionsowner.
- **Paid content ist gegenwärtig bewusst nicht freigegeben.** Feste Liste
  `APPROVED_PAID_CONTENT` bleibt leer, bis die echten Claude-Station-GLBs,
  exakten importierten beweglichen Collider und native Route abgenommen sind.
  Kauf prüft zusätzlich zur vorhandenen tatsächlichen StationAssets-Messung
  und StationDriveIntegration den exakt freigegebenen Assetinhalt (festes
  Repo-GLB, Länge und bestehende Build-/Save-Prüfsumme). Kein Modellpfad allein,
  kein an den Gast gesendeter Bool erzeugt eine freigegebene Route. Bezahlte
  Snapshots ohne freigegebenes Original bleiben bewusst nicht ladbar, statt
  mit unsichtbarer Geometrie zu spielen. Fehlende/noch nicht geprüfte Claude-
  Assets werden ausdrücklich mit tatsächlichem Pfad genannt. Das ist eine
  verbleibende Kunst-/Native-Freigabe, nicht fertige zahlbare Spielstufe.

### Regressionen

`e129_e130_live_missing_original_assets_do_not_charge_actual_host_ledger`:
zusätzlich typed StationSave/HostPurchase-Nichteinkauf, unveränderte optionale
Savebytes ohne Ownerausbau, manipulierten bezahlten Stand vor Installation
abweisen. `e129_e130_actual_depth_station_snapshot_and_atomic_bad_route_rejection`:
realer Seed42-VolumeRound, tatsächlicher Ledger/E128-Research-Kauf,
Host/Gast vollständiger echtes DepthSnapshot inkl. Stationowner, falschen
doppelten Tag verwerfen, vorhandene echte Gastorder ohne Modell nicht abbuchen,
realer E97-Wärmeabtrag im tatsächlichen Folgeangebot. Falsche behauptete
Fahrbereitschaft innerhalb der vorhandenen Sparse-Transaktion muss Abtrag,
Kontobytes und StationView unverändert lassen. Richtiger Original-Delta
übernimmt echte Tiefe und exakt bestätigte StationView; keine bezahlte
Station/Kollisionsform. Diese zentralen Regressionen sind vorbereitet für
`cargo test --locked e129_` und `e130_`, plus E109/E161/E199/E211/Save.
Branch nur Diff-/Parserprüfung, keine parallele Cargo oder GPU.

### E132/E133 noch separate tatsächliche Consumer-Gates

Der bestehende unveränderte E132/E133-`GarageProof` erhält nur dauerhaft
bezahlte, tatsächlich gemessene Stationsmodelle plus echte E109-Route.
Ohne Modell kein Ausbau/Lackkauf, kein Preis- oder Research-Umgehungspfad.
Die schon bereitliegende `upgrade_runtime::encode_bundle/decode_bundle`
ist ein optionaler VU01-Vertrag; Fahrzeugausbau-Owner `PowertrainState` und
`AttachmentState` aus dem echten eingefrorenen CampaignSettings initialisieren,
bei persistiertem Bundle gegen aktuellen Fleet/Balancing/Research-MachineFactors
validieren, erst mit echter Save-/Net-Transaktion publizieren (keine neue
Registry-Pflichtspalte für Altspielstände). Sie werden hier nicht fälschlich
als bereits in normaler Bewegungs-/Kraftstoff-/Firing-Order-Kette verwendet
behauptet: tatsächliche Consumer `PowertrainState::drive_factor/factors`,
`factors().road_settings`/`firing_order_input`, tatsächliche Motor-/Tank-
Kapa/Verbrauch aus denselben Faktoren und bestätigte AttachmentState-
Materialvariante an bestehender GLB-Scene. Bei `None` oder Rang null die
historischen Fahrwerte exakt erhalten; keine physische Wechselkopf-Geometrie,
Hit-/Versorgungsart oder Garage-Messung simulieren. Separaten E132/E133-
Integrationsauftrag nach dem echten Stationsnachweis beibehalten, inklusive
reiner CPU-Tests und gezieltem Original-Look-/Fahr-/Hörvergleich.
