# E132/E133 – Produktiver Fahrzeugausbau und Originallackierung

Ergänzung der echten E113/E129-/E28-Verträge. `FleetPlugin` verarbeitet `ActionKind::VehicleCustomization{command}` nach bestehenden Fleet-Käufen/Einsteigen/Legacy-Upgrades und vor der regulären Sitzdarstellung. `VehicleCustomizationCommand::{BuyPart(Target), Paint{vehicle,paint}}`; Zielrang absolut, authentifizierter OrderId unverändert, Solo nur Host. `apply_host` prüft pro Auftrag echte Spieler-/Stations-/Welt-/Bay-/Fahrzustände und genau eingefrorenes Profil, dann den bisherigen Ledger. Wiederholungen erhalten den exakten ersten Receipt; anderer Command derselben Order wird ohne Mutation abgelehnt. Eine kostenlose kosmetische Lackierung wird mit exakt Null im gemeinsamen Ledger gebucht, damit ein alter Paint-Order nie eine jüngere Auswahl überschreibt. Kein Gratisnachfüllen, keine zweite Währung, kein Überschreiben des bisherigen E28 Tempo-/Breitenrangs oder der Fleet. Physische Wechselköpfe samt Hit-/Versorgungsart bleiben bewusst **nicht käuflich** und unverändert, bis echte Claude-Art und tatsächliche Spielintegration vorliegen.

## Werkstatt und tatsächliche Vorschau

`GarageProof::from_measurement(epoch, WorkshopPlan, InstalledWorkshopMeasurement)` erzwingt echte `ReadyWorkshop::verify`-Anker/Kollisionsprüfung. `garage_gate(&World, vehicle, actor)` validiert bezahlte Workshop-Stufe, identische aktuelle LayoutIdentity/Welt/Epoch, Fahrzeug im tatsächlichen Parkplatz mit Platz für den ganzen Rumpf, abgestellt/neutral/kein Sitz, keine Kollisionsbelegung und erreichbaren verbundenen zu Fuß stehenden Käufer. Größere Fahrzeuge, die in E129 noch nicht hineinpassen, werden abgelehnt. **E129-GLB noch nicht geliefert:** kein echter Proof, keine Buchung; E129-Agent liefert später tatsächlich gemessene Daten. Keine synthetische Werkstattabnahme.

`ProductionUiPlugin` bestehende native Cozy/Lunex-Produktionsseite besitzt ein separates kampagnenspezifisches Garage-Subpanel mit echten eingefrorenen Motor-/Turbo-/Speicher-Angeboten, Kompatibilitäts- und Sperrerklärung, Ist/Soll-Tempo bzw. Speicher/realer Restfüllung, theoretischer bestehender Arbeitsdauer, akustischer bestehender Kategorie, tatsächlichem Team-Preis und 6 Lackvorschau-Farben. Keyboard-/Pad-native Activate, WidgetKey, DE/EN, disabled und autoritatives Pending/Receipt. Preview ist ausschließlich lokal sichtbar; Cancel/Menü schließen/Snapshot entfernt sie. Regelmäßige Berichtserneuerung ersetzt diese Controls nicht. Solo-Pause kommuniziert ausdrücklich, dass der gebuchte Auftrag bei Fortsetzen an den echten Host-Tick geht; kein zweiter Simulations-/Kaufpfad.

`VehicleCustomizationPlugin` bindet tatsächliche `GltfMaterialName("Paint")` aus dem Bevy-GLTF-Importer und die tatsächlichen Mesh-/Material-Asset-Pfade an den nächsten `VehicleModel` + richtigen Modellslot. Nur der exakte Paint-Material-Handle wird durch vorhandenen gemeinsam gecachten Varianten-Handle ersetzt, ursprünglicher Source bleibt erhalten. Alle LODs, auch pending Scene-Nodes, werden vor Renderer-Extraktion geprüft; Factory restauriert den ursprünglichen Handle. Weder Lack-Texturen noch Originalmaterial noch GLBs geändert. Tatsächlich ausgeführter Python-GLB-JSON-Audit: 15/15 Originale (alle 5 Fahrzeuge × LOD0/1/2), genau 33 Paint-Primitiven, pro GLB genau 1 Material dieses Namens, **keine** baseColorTexture oder Vertex COLOR_0 auf Paint. Keine native visuelle LOD-/Rejoin-Abnahme behauptet.

## Zentrale Anschlüsse (Hauptagent)

- `vehicles::upgrade_runtime` und `models::vehicle_customization` registrieren. `VehicleUpgradeRuntimePlugin` (lokaler Request/Outcome/Feedback/Preview) und `VehicleCustomizationPlugin` hinzufügen. Neue `ActionKind::VehicleCustomization { command: VehicleCustomizationCommand }` am **Ende** der bestehenden Enum ergänzen, bestehende Ordinalwerte erhalten; im tatsächlichen zuverlässigen Outbox-Kauf-/Transportpfad zulassen. Autoritativer FleetPlugin-Pfad wird in diesem Commit bereits aufgerufen. `VehicleUpgradeFeedback` ist ein begrenzter Order-/Status-Cache: `receipts()` für bestätigte tatsächliche Host-Receipts, `insert_confirmed` auf verifiziertem Gast, `forget_player_orders` beim bestehenden authentifizierten Verbindungswechsel; gleicher Epoch/Feedback/State in tatsächlichem Snapshot übertragen. Keine erfundenen lokalen Erfolgsmeldungen.
- Kampagnenstart erzeugt exakte `PowertrainState::from_frozen` und `AttachmentState::from_frozen`, alte Profile ohne Erweiterung unverändert. VU01 `encode_bundle` / `decode_bundle(settings, bytes, fleet, values, machine_factors(research))` enthält bestehende begrenzte PT01/AT01-Snapshots exakt. Beide gemeinsam nach dem Fleet-/Research-Readback validieren und installieren; alte CP-Formate ohne VU01 bekommen leere passende States, nicht nullen bereits gespeicherter Upgrades. Ordinary/alte Nichtkampagnen entfernen Erweiterungsressourcen. Zentrale Speicherung und Host/Gast-Verbindung noch anzuschließen.
- Tatsächliche Transport-/Road-Verbraucher verwenden `Vehicle::max_speed_upgraded(values,parts.as_deref())`, `flight_speed_upgraded`, `road_settings_upgraded` (Cow bestehender unveränderter Base oder effektiver Gearbox-Torque wie bestehender E85 Solver). Gas-/Akku-**Kapazitäts**-Verbraucher verwenden `capacity_upgraded(values,research,parts)` (identischer berechneter Wert aus E132 Quote). Der bestehende gefüllte absolute Betrag bleibt unverändert. Nicht doppelt multiplizieren, nicht Balancing mutieren und bei ungültigem bezahltem Zustand Fehler sauber behandeln. Legacy/keine Kampagne liefert ursprüngliche Werte. Bestehende Firing-Order-Telemetry weiter aus tatsächlichem Solver speisen; E134 HUD kann denselben Verbraucher lesen. Keine Veränderung an Wärme-/Waffen-/Zielsystemen. Actual shared movement/storage/UI hooks outside fleet.rs bleiben beim Hauptagenten.
- E129-Agent erstellt nur bei realer Messung `GarageProof`, neue Welt/Snapshot macht vorherigen Proof ungültig. E130 größere reale Berths werden künftig aus tatsächlicher Art-/Collider-Bestätigung ergänzt, kein erfundener Parkplatz. Falls getrennte Werkstattseite am echten Shop statt Solo-Pause gewünscht: `ui::production::mount_garage` / `refresh_garage` innerhalb existierender UI-Shell nutzen.

## Regressionen und Rest-Gates

Vorbereitet `cargo test --locked e132_e133_`: echte gerundete Volumenrunde auf Base-Seed 42, echtes Teamkonto und Engineering-/Workshop-Kauf mittels explizit **nur CPU** strukturgeprüfter Mess-Fixture (kein echter Workshop-Assetnachweis), fehlender Proof blockiert Kauf trotz bezahlter Stufe; echter Order bucht exakt einmal, unveränderte Fleet, Consumer-Tempo/Torque cross-checked gegen Angebot, kostenfreie Farbe und Replay-/Order-Konflikt, exakter VU01 Roundtrip und kaputter Tail abgelehnt, Epoch-Wechsel sperrt. Native UI-Baumtest mit echten Quotes und disabled Buttons bei fehlender Werkstattmessung in DE/EN. Zentrale CPU-Ausführung nach ActionKind/Modul-Integration, gezielte native Sicht- und Hörprobe desselben Fahrwegs vor/nach Umbau (kein Gratisnachfüllen), Original-Paint-Look über LOD und tatsächlicher Gast-/Rejoin, E129-/E130-Art/Gates noch offen. Keine vollständige Abnahme ohne diese Belege.

### Zentrale Lebensdauer / Save / authentifiziertes Depth (Doti)

Die echten optionalen VU01-Ressourcen werden nun in RoundSetup aus dem vorhandenen
eingefrorenen Kampagnenprofil angelegt (ohne eigenes Profil oder Wallet).
V4/CP02 speichert ausschließlich nichtleere PT01/AT01-Bundles; alte leere
Werkslackierung/Rang-0-Daten behalten unveränderte Bytes. CP02 validiert die
tatsächliche Werkstatt, den vorhandenen Fahrzeugbestand und den bestätigten
Forschungsstand vor Wiederaufnahme. Bereits bezahlte Ränge der weiter vorhandenen
Fahrzeuge dürfen beim Überschreiben des gleichen Planeten nicht sinken.
HostDepth überträgt optional dieselben Ränge/Lackierung plus begrenzte
authentifizierte Kaufantworten; Duplikat/Unbekannt/ungültige Belege werden vor
Installation verworfen. Ein explizit leeres Delta entfernt beispielsweise
Gastbelege nach bestätigtem Verbindungsende. E97/E199-Sparse-Transaktion behält
ihren Rückrollpfad, wenn die neue staged Upgrade-Prüfung fehlschlägt.
Die drei optionalen Tags ändern weder alte V4-Positionaldaten noch das
bestehende ActionKind-Format.

Keine künstliche Werkstatt-Freigabe: Die eigentliche E129-Originalmodell-
/Fahrweg-Liste ist leer. Ein kaufbares Upgrade oder Wiederherstellung bezahlter
Upgrades setzt daher weiterhin die echte abgenommene Station voraus.
Das CPU-Fixture mit hypothetisch tätiger Werkstatt verwendet actual Ledger/Fleet
und VU01-Kodierung, ist ausdrücklich kein Produktions-Assetnachweis. Die
Testfälle `e132_e133_live_host_real_station_gate_receipt_consumers_and_bundle`
und `e132_e133_empty_default_is_legacy_exact_and_denials_are_confirmed` prüfen
Bündel, rank/paint-Rekonstruktion, Bestandsmonotonie, kaputte Werte,
Doppel-Tags, kein Transfer ohne Änderung, alte leere Bytes, echte negative
Kaufbelege und Beleg-Löschung. Zentrale Cargo-Abnahme erfolgt gemeinsam;
kein eigenständiger GPU-Lauf oder Kauf auf einem veröffentlichten Spielstand.

### Zentrale tatsächliche Consumer, zweiter Delta

Der gewöhnliche E85-Radmoment-Solver (G-Klasse/Unimog) liest denselben
bestätigten Motor-/Turbo-Effekt wie die Vorschau, einmal in Kraft und Cap,
mit unveränderten Übersetzungen. Kontakt-RPM aus der tatsächlich akzeptierten
Bodenbewegung verwendet denselben Cap. Cessna, Hovercraft, Raumschiff und
bestehende Helfer-Wege lesen den bestätigten lokalen/Flug-Tempo-Cap. Kein
zweiter Fahrcontroller und keine Änderung an Kartengeometrie. Die bestehenden
Gas-/Akku-Transfers lesen die bestätigte Speichergröße; ein Upgrade lässt
die vorhandene absolute Füllung unverändert und erzeugt keinen Nachfüllbetrag.
Die alten leeren Ränge/Paint behalten frühere Werte bitgenau. Keine Änderung
an Wärmemenge, Schichtwiderstand, Wirkfläche, Preisprofil oder Modellart.
Bestehende HUD-, Fahrzeugdetail-, physische Instrument- und
Audio-RPM-/Reserve-Anzeigen lesen ebenfalls dieselben bestätigten Werte;
Firing-Order benutzt weiterhin die tatsächlich bestätigte E85-Telemetrie.
Nur die Flug/Schwebe-Grenze der vorhandenen Geschwindigkeitsverriegelung
verwendet den aktuell aufgemotzten Hover-Cap statt der nicht mehr passenden
Basisgeschwindigkeit.

Zusätzlicher CPU-Regressionsfall
`e132_actual_drive_storage_and_instrument_consumers_use_confirmed_ranks_once`:
wirklicher alter/neuer normaler Road-Solver inkl. Rank0-Identität, gekaufte
Motor+Turbo-Ränge, tatsächliche Gas-/Akkubedarfsfunktion und existierendes
CockpitSample, unveränderte gespeicherte Energie/gekaufter Bestand. Er nutzt
das bestehende CPU-Kauf-Fixture, nicht die noch fehlende bezahlbare native
Werkstatt. Zentrale Ausführung des Tests zusammen mit den übrigen Regressionen.
