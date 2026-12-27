# E162 – echte isolierte Sandbox-Testwerkstatt

Stand 8b1dc42 + E162-Delta; keine reguläre Balancing-TOML, keine
Entwicklerkonsole für Gast/Normalwelt und kein separater Terrain- oder
Kaufbesitzer. Der echte E234-/E156-Kontext, native Spielaktionen und
vorhandene E97/E101-, E126/E127-, Bewegungs- und Fleet-Besitzer bleiben
alleinige Autorität. Kein tatsächlicher Spiel-/GPU-Test durch diesen
parallel arbeitenden Agenten.

## Markierte Welt und tatsächliche Null-Abbuchung

- game::sandbox::install_round(world, InstallKind::{Fresh,Loaded,Guest})
  **nach** validiertem tatsächlichem ModeRecord, FrozenCampaignProfile,
  VolumeRound, Inventory, Jetpacks, Research sowie finalem SnapshotEpoch.
  Genuine Origin::Sandbox, irreversible Sandbox-Sperre, tatsächlicher
  E234-Prozesslease mit exakt gleicher Root-/Profilidentität erforderlich.
  In normalen/Freeplay/Review/Demo/Legacy-/unbestätigten Welten keine
  Bindung, kein Zugriff. Bestehende reine E156-/Save-CPU-Fixtures ohne
  SandboxPlugin werden nicht heimlich umgebaut; echte E162-Fixture
  prüft denselben Kernel privat gegen seinen E234-Kontext.
- Host/Solo setzt aus den tatsächlichen Katalog-/Scan-IDs Inventory.tools,
  echte Jetpacks-Unlock-Flag + bisher fehlende persönliche Reserve und
  echte ResearchState::restore-Maximalränge gemäß bestehendem
  all_nodes-/Topologievertrag. Kein Kauf-/Erfolgsereignis, kein
  gefälschter Fortschritt oder rückwirkende Buchung, kein freier
  Bauzustand. Normale tatsächliche Maschinen, Garage, Bauten, Anbauten
  werden über bestehende Eigentümer und gesicherte Voraussetzungen
  platziert; Forschung/Grundausrüstung ist sofort freigeschaltet.
  Geladene echte bisherige Reserven werden nicht aufgefüllt oder Käufe
  erstattet. Gast übernimmt die tatsächlichen Host-Zustände, niemals
  lokale Freischaltungs-Mutation.
- Ledger.sandbox_unlimited() wird ausschließlich über den privaten
  BudgetPolicy des verifizierten Sandbox-Owners gesetzt. Transienter
  bool mit serde(skip), nicht in Postcard/Save/Netz. Nominalpreise
  müssen weiterhin endlich/nichtnegativ und das echte Konto gültig sein.
  Ledger::buy nutzt dieselbe OrderId-/Duplicateprüfung, zeichnet genau
  einmal auf, zieht im echten Sandbox-Modus exakt 0 ab. Kein Infinity,
  keine Billion Credits, keine Änderung an pay/earned/Volumenabrechnung.
  Normale Ledger-Validierung/Kaufbytes bytegleich, Guest-Neueinspielung
  setzt transienten Flag erneut nur aus geprüftem Modus/Context.
  Bestehende Shop-Quote nutzt diese echte affordability; im Testwerkstatt-
  Panel steht ausdrücklich Nullbelastung. Zentraler gewöhnlicher Shop/HUD
  kann Ledger::sandbox_unlimited() für "Sandbox · 0 Belastung (Nominalpreis
  ...)" und sandbox::local_vehicle_purchase_permitted(world) für die
  echte Hostbeschränkung verwenden. Kein Preis-Mutationstrick.
- Verifiziertes SandboxReplica enthält nur typisierte optionale transiente
  Daten (klein, kein Save, Konten, Adressen oder freier Text). Normalwelten
  None; bestehende ReplicateAppExt-Registrierung transient, niemals
  persistiert. E162 benötigt denselben aktualisierten Spielprotokollstand
  bei beiden E234-Loopback-Peers. Keine Aufhebung vorhandener Netzwerk-/
  Profilisolation, kein freigeschalteter externer Dev-Zugriff.

## Befehle und tatsächliche fachliche Pfade

Append-only ActionKind::Sandbox{command: game::sandbox::Command}. Actor
und seq stammen ausschließlich aus der vorhandenen authentifizierten Action,
kein PlayerId im Payload. Welt-ID, Gastrechte-Revision, aktuelle verbundene
Person, Rolle, NetStatus, Mode/Scenario/Leasing und Wiederholung prüfen.
SandboxPlugin prepare_actions läuft nach SimSet::Input vor Movement. Native
UI verwendet vorhandenen Outbox; Solo-Pause hält bestätigte begrenzte
Befehle lokal bis Resume statt sie in pausierten Tick zu verlieren.
Host/Gast im laufenden Spiel tatsächliche gemeinsame Authority.

- Host verwaltet Gastrechte einzeln: Fahrzeuge, eigener Teleport,
  gemeinsames Wetter/Tagphase, eigene lokale Schmelzprobe. Neue Gäste und
  Verbindungsabbruch entziehen alte Rechte; forget_guest(world) beim
  tatsächlichen Peer-Release zusätzlich zum Host-Tick, keine alten seq
  oder Rechte nach Rejoin. Host alleine setzt Rechte/Reset. Normale
  Gast-Fahrzeugkäufe im Sandbox-Shop werden ebenfalls abgelehnt, solange
  Fahrzeugrecht nicht explizit bestätigt wurde. Keine freie administrative
  Positions-/Inventar-/Kontobefehle.
- Fahrzeugplatzierung übersetzt den bestätigten Sandbox-Wunsch in **genau
  dieselbe vorhandene ActionKind::Buy für Category::Fahrzeug**, gleiche
  echte Actor/Seq, aktuelles eigenes Ziel und reguläre Fleet-Suche nach
  Parkplatz/Kollision/Support/ID. Keine direkt gespawnte Fahrzeugattrappe
  und keine Zusage bei ungeprüftem Parkplatz. VehicleQueued unterscheidet
  eingequeued von echter PurchaseFeedback-Quittung. Begrenztes technisches
  Sandbox-Platzierungsbudget.
- Eigener Teleport nur Feld-ID des tatsächlichen Grids, nie frei gesetzte
  Meterkoordinate. E115 realer SupportQuery/VolumeContact, kein Wasser,
  reservierte Basis, andere Players/Fleet/Robots/Buildings; kein Sitz-
  oder Flugausstieg. Autoritativer PlayerPose, Reset Motion/Walk/Jetpack,
  keine alte Pose-/Hitzewünsche im selben Tick. Nur lokale echte Person
  erhält review_snap, Gast erhält diese lokale Prediction-Korrektur
  erst nach echtem gemeinsamen Pose- und Sandbox-Receiptpfad; Rejoin
  archivierte Receiptseq nicht erneut abspielen.
- Bounded fiktionale Schmelzprobe an realem nahen, sicherem Terrain vor
  eigener Person. Zwei feste Kreisgrößen, maximal eine Probe pro 30
  tatsächliche Ticks, echter eingefrorener Breath-Umwelthitzewert aus
  bestehendem Thermal-Profil, Cause::Dev, TickHits → gewöhnliche
  VolumeRound/E97/E101. Kein Treffer auf andere Spieler oder Fahrzeug,
  kein eigener Ledger-Kredit, keine physische Waffe oder reale
  Projektilmechanik, keine freie Energiewerteingabe. Normale echte
  Materialantwort und Bezahlung folgen gemeinsamem Spielpfad; bestehende
  Geologie-/Achievement-Gates behandeln Dev nicht als offizielle Leistung.
- Wetter: E115s tatsächlich vorhandener E127-Front-Algorithmus als reine
  WeatherField::sandbox_override(profile,radial,start_tick,preset)
  wiederverwendet; gleiche seeded front, Wind, Amplitude, Phase und
  Licht-/Ton-Adapter, kein zweiter Wetterzustand in Simulation.
  Host bestätigt endliche Auswahl und tatsächlichen radialen Anchor +
  gemeinsames start/end tick (60 s); Gast rekonstruiert dieselbe
  bestätigte Front. Auto entfernt Override. Native E235 CampWeather-/
  Kamera-/Audio-/VFX-Pfad liest nur validierten SandboxGate, Cache pro
  realem WorldProfile/WeatherRecord. E115 lokaler dev-only Override
  bleibt intern und normal unverändert, E162-Auswahl entfernt ihn.
- Tag/Nacht: sandbox_day_settings verschiebt nur bestehende E126-
  Darstellungsphase an gemeinsamem bestätigten Tick; keine Änderung
  tatsächlicher simulation_tick, FrozenCampaignProfile oder Uhrzeit
  des Saves. E235 Sky sowie exakt dieselben sieben Stationlicht-
  Leuchten konsumieren die tatsächlichen effektiven Einstellungen.
  Auto setzt normalen eingefrorenen Zyklus zurück. Wetter/Phase
  bewusst transient; nach Reset/Neuladen keine alten Rechte oder
  gezwungene Stimmung. Fahrzeuge/Schmelzstand über echten normalen
  Sandbox-Save getrennt erhalten.

## Zentraler Anschluss / fehlende echte Prüfungen

GamePlugins registriert SandboxPlugin; root in menu.rs pub mod sandbox;
menu::sandbox::install(app) aus bestehender Menü-Registrierung. Native
Testwerkstatt nur menu::sandbox::available(world), mount(parent) in
vorhandene exklusive Pause-Lunex-Shell/TabGroup, reguläre Back-/Save-
Navigation. Eigene Buttons, tatsächliche TextInput/Activate/TabIndex,
keine zweite Kamera, kein CSS-Ersatz, keine synthetische Eingabe.
Cozy Paper/Apricot/Mint, DE/EN, wirksames eigenes Guest-Recht, echte
Quittung; Reset erfordert zwei eindeutige Schritte.

Root besitzt central session/save/net: InstallKind::Fresh nach echter
Weltanlage, Loaded nach tatsächlicher Modus-/Profilinstallation und
SnapshotEpoch-Fortschreibung; Guest nach vollständiger bestätigter
SandboxReplica und aktualisiertem Epoch. SandboxReplica::validate_for
(mode.as_ref(),actual_tick) an detached Snapshot-/Delta-Validierung
koppeln. clear_round beim Verlassen/Wechsel, forget_guest unmittelbar
bei Peer-Release, sync_ledger_policy nach bestätigter guest Ledger-
Ersetzung (zusätzlich bereits in Update/FixedUpdate). Normale Saves
dürfen weder Rechte noch Sandbox-Protokoll einlesen. Append-only
Sandbox-Action hinter den gleichzeitig neuen WorkshopPurchase-/Hangar-
Tags integrieren; keine alten Enumordinals ändern. Kein direkter
Main-Push durch diesen Agenten.

ResetCapability nur vom echten zentralen Sitzungsadapter einfügen, wenn
er ResetIntent{world_id,epoch} nach erneuter Host/Lease/WorldID-
Validierung am sicheren Sitzungswechsel konsumiert. Neuer tatsächlicher
LocalRoundPlan mit identischen aktuellen eingefrorenen Regeln/Seed,
ModeRecord::reset für neue ID mit unverlierbarer Sperre und Abstammung,
neue sichere Sandbox-Speicherstelle, alter Save bleibt unangetastet,
aktiver Gast echter neuer Snapshot/rejoin; keine pauschale Löschung.
Ohne diesen Anschluss bleibt Reset im UI ausdrücklich deaktiviert.
Keine Umdeutung als erledigtes vollständiges Ticket.

## CPU-Belege und Tests

Neue reale Testquellen:
- e162_actual_marked_mode_zero_debit_once_and_normal_ledger_bytes_unchanged
  echter E234-Fixture-Kontext/ModeRecord, echte aktuelle Inventory-/
  Research-/Jetpacks-Zustände, Ledger-Postcard vor/nach Policy exakt,
  0 Debit, echter Duplicate/NaN/Inf/Negativpreis, Normalprofil sperrt.
- e162_real_host_guest_permission_teleport_and_actual_vehicle_buy
  echter generierter 100-m-TinyWorld-Host, Guest-Grant/Verweigerung,
  echtes Boden-/Players-Poseziel, original authentifizierter Order per
  TickActions an reguläre FleetPlugin-Kaufsysteme und wirkliche
  PurchaseFeedback-Quittung, keine Geldänderung, Rejoin-Rechte entzogen.
- e162_actual_shared_weather_daytime_and_environmental_melt_on_volume
  reale OnlyBreath-VolumeRound, identischer typisierter transienter
  WeatherRecord und rekonstruierter WeatherField, bestätigte echte
  E126-Solarphase ohne Tick-Sprung, nahe echte Eisprobe und E97-Abtrag,
  Cause::Dev/Drossel, kein Erfolgsstatus.
- e162_native_typed_permission_action_and_disabled_button reale native
  Activate/-disabled-Widget-Events, ausschließlich typisierte Absicht.

Komplette Rust-Metadatenprüfung (actual game crate + Bevy dependency
cache + native Menümodul nur temporär registriert) fand keine E162-
eigenen Typfehler, nur 4 schon auf Basis 8b1dc42 vorhandene E191-Review-
Fehler (SplitString und r.next-Borrow), vom Hauptagenten in af4e9a3
bereits behoben. Keine parallele Cargo-/GPU-Kompilierung. Vollständigen
integrierten E162-Testfilter tatsächlich ausführen; Native UI/Controller,
echte Fahr-/Teleport-/Melt-Sichtprobe, gemeinsam bestätigtes Wetter/
Tagphase und Host/Gast Replay/Save/Reset sowie Rückkehr Normalwelt
bleiben echte Gates. Fehlende zentrale Integration ist nicht
abnahmebereit. Keine persönlichen Playtest-Freigaben verlangen.

## Produktiver Anschluss (Zentraldelta)
- Die Werkstatt ist eine eigene native Pausen-Modalroute. Back ist einheitlich; normale Welten, Review/Demo und alte nicht verifizierte Profile haben keinen E162-Werkstattzugang. Erstellung erfordert die tatsaechliche isolierte E234-Prozesslease.
- Fresh/Load installiert die Budget-/Inventar-/Forschungspolicy erst nach dem echten Modus, dem eingefrorenen Volumen, dem E199-Anschluss und der letzten SnapshotEpoch; normale Sessionwechsel entfernen die Policy. Laden bewahrt vorhandene Forschungsquittungen, Gast-Snapshot und Delta uebernehmen ausschliesslich den bestaetigten Hoststand. Gastabgang/Rejoin entfernt unmittelbar die Gastrechte und bisherigen Eingabenummern.
- Statt einer allgemeinen Registry-Erweiterung wird ausschliesslich bei echter Sandbox ein eigenes begrenztes Host-Blob __sandbox_v1 (max 1024 Bytes) im bestehenden Volumensnapshot/-delta gefuehrt. Duplikate, falscher Modus/Identitaet, unbekannte Version, Restbytes, zukuenftige Ticks und veraltete Rechtequittungen werden vor der eigentlichen E199-Sparse-Transaktion verworfen. Normale Registry-/Savebytes bleiben unveraendert. Rechte/Wetter/Tagesphase sind fluechtig und werden nicht in einen Spielstand geschrieben.
- Solo-Reset: bestehende explizite zweistufige Bestaetigung, bestaetigter lokaler Host-Auftrag, aktuelle identische Welt-ID/Epoch/Offline-Rolle, derselbe eingefrorene Regel-/Seed-/Generatorstand, neue abgeleitete Welt-ID mit unveraenderbarer Abstammungssperre. Vor Freigabe echte Generator-/E199-Vorbereitung; alte gespeicherte Datei bleibt erhalten und der neue Slot wird niemals unter alter ID geschrieben. Laufende Speicherung nutzt den vorhandenen Abbruchpfad. Laufender Koop-Reset bleibt bewusst deaktiviert, bis echter Neuverbindungs-/Zustimmungsablauf fuer eine neue Welt eingerichtet wird.
- Zusatztest e162_optional_wire_codec_actual_mode_identity_no_normal_bytes prueft den produktiven Codec mit echtem ModeRecord, nicht nur einen JSON/Fake-Transport. Zentrale gemeinsame CPU-/native und Zwei-Rechner-Abnahme stehen weiterhin aus; kein erfundener Sichtnachweis.

## Tatsächlicher Shop (E162, DE/EN)
Der produktive Katalog zeigt bei aktiver, autoritativ bestaetigter Ledger-Policy einen Sandbox-Marker im Kontostand sowie auf Kauf-/Bau-/Upgrade-Schaltflaechen und im exakten Angebotsfeld. Zahlbar ist null, der normale Preis/Preis pro Meter bleibt ausdruecklich sichtbar und die regulaeren Stellplatz-, Geometrie-, Mengen- und Auftragspruefungen bleiben wirksam. Kein Aendern des globalen Katalogs, keine erfundenen Geldwerte, keine neuen Zahlungsquittungs-Wirebytes. Nur der exakt korrelierte erfolgreiche Host-Auftrag in der aktuellen SnapshotEpoch erhaelt den Null-Abbuchungszusatz (kein Zusatz bei Ablehnung/unbekanntem Ausgang); Bau-Erfolg und Sandbox-Fahrzeuganfrage zeigen ebenfalls die bestaetigte Abbuchung. Gast-Fahrzeugkauf wird in der echten Shop-Zeile und noch einmal bei nativer Aktivierung nach den aktuellen Host-Rechten gesperrt; Host prueft unveraendert selbst.
Regression e162_actual_sandbox_catalogue_free_and_guest_permission_both_locales verwendet die echte Sandbox-Mode-/Ledger-Installation, einen tatsaechlich hostseitig erteilten Gast-Fahrzeuggrant und den produktiven Stock/Quote/Caption-Pfad. DE/EN, regulaerer Nominalpreis, Guthaben null, zahlbar null/zugelassen und danach normal unzureichendes Budget; die bestehenden E120-IDs und Kaufquittungen bleiben unveraendert.

## Absichtlicher Host-Reset mit neuer Koop-Einladung
Die frühere bewusste Solo-Beschränkung ist durch eine echte neue Host-Session ersetzt, nicht durch einen Identitätswechsel innerhalb desselben Peer-Transports. Die native Host-Bestätigung nennt den tatsächlichen Verlust ungespeicherter Änderungen, das Trennen des Gasts, den Erhalt des bisherigen gespeicherten Slots und das nötige erneute Beitreten. Bestätigung bindet sichtbare Welt-ID, Epoch, Rolle und die tatsächliche E234-Lease. Vorbereitung der vollständigen neuen Welt aus denselben eingefrorenen Regeln und Seed sowie ein separat vorgebundener lokaler Listener mit neuer Port-/Code-Kombination finden vor jeder alten Verbindungsänderung statt. Nach erfolgreicher tatsächlicher Weltinstallation wird die alte Verbindung über die etablierte Transport-close/Replace-Logik beendet, alter Verbindungs-/Input-/Replikationsstand verworfen und die neue Einladung im bestehenden Pause-Invite-Screen angeboten; alter gespeicherter Slot bleibt unverändert. Kein automatischer Rejoin: Retry ist weiterhin für exakt dieselbe alte Welt, für die neue Welt muss der Gast nach Verlassen ins Hauptmenü mit neuer Einladung und der bestehenden E161-Regelprüfung bewusst beitreten. Die Sandbox bleibt entsprechend E234 auf erlaubte Loopback-Verbindungen beschränkt.
Neue CPU-Regressionen: e162_reset_transport_prebind_disconnect_and_explicit_new_invitation (echte lokale WebSocket-Verbindung, alter Peer bleibt bis vorbereiteter Austausch verbunden, Disconnect, alter Code am neuen Listener abgewiesen, bewusstes neues Join und saubere Transfergeneration); e162_reset_actual_frozen_world_new_slot_keeps_saved_predecessor_bytes (echte isolierte V4/CP02-Welt, echter gespeicherter Slot, originale Bytes nach Reset, neuer ID/Slot/Epoch, gleicher eingefrorener Generator/Balance, unverlierbare Sperre, Produktion verweigert ohne echte Lease). Native gemeinsame Sandbox-/Rejoin-Abnahme mit echten geleasten Testprozessen und später gemeinsamer Endabnahme bleibt offen, keine erfundenen GPU-/Zwei-Rechner-Ergebnisse.

Zusaetzlicher CPU-Regressionsfall e162_same_seed_actual_campaign_discards_sandbox_rights_budget_and_unlocks: echter isolierter Sandbox-Testspielstand mit Host-Fahrzeuggrant und Null-Abbuchung, anschliessend normale tatsaechliche Kampagnenwelt im selben ECS mit exakt gleichem Seed 42 und eigener neuer ID. Sandbox-Replica, Gastrechte, Reset-Berechtigung, Jetpack-/Forschungsfreischaltung und Gratis-Kauf verschwinden, alte Sandbox-Metadaten werden verweigert, regulaerer Katalog verlangt wieder echten Preis. Keine normale Speicherdaten-/Kontodatei wird gelesen oder geschrieben. Gemeinsame CPU-Ausfuehrung und native Sichtabnahme weiterhin beim Hauptagenten.
