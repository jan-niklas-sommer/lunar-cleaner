# E249 – V17 kombinierte statische Topologie, Wire-Quellphase B1

Noch keine produktive Menü-/Peer-/Topologie-Freigabe. Der V15-Wire-Vertrag
bleibt bytegleich. Er fordert weiterhin die exakte bisherige statische
FRINDVW1-Form und verweigert bezahlte Robot-Zeilen. Die neue eigens
versionierte V17-Lane ist ausschließlich für das neue kombinierte HD-Profil
vorgesehen; sie ist noch nicht im laufenden Socket-Owner registriert.

## Exakter begrenzter Vertrag

- Dasselbe authentifizierte Forest-Headerformat mit eigenständiger
  Wire-Version **17**; `Offer` / `Grant` / `Revoke` vom Host, `Ack` / `Revoke`
  vom Gast. Rollen, Größen, Version, aktuelle `SessionBinding` und
  vollständige Payload-Länge werden vor Dekodierung/innerer Allokation
  geprüft. Legacy-Host-/Guest-Decoder lehnen neue Frames ausdrücklich ab.
  Die zuverlässige Lane, monotoner Offer-Serial, aktuelle Challenge-Lease
  und authentifizierte Freigabe müssen noch im vorhandenen Peer-Owner
  implementiert werden; keine zusätzliche Verbindung oder Clock.
- `HdCombinedTopologyChallenge`: genau serial/source/frame/industry_revision/
  static_stamp, kein bezahlter Flächen- oder Bewegungsauftrag. Der
  sichtbare Stage-/Struktur-Stamp ist kein Kauf-/Asset-/Physikbeweis.
- Offer-Body `FRHDCST1`, Schema 1, feste 56-Byte-Kopfstruktur: exakter
  eingefrorener Station-Terms-Vergleichsstempel und Fleet-Modellbank-Tag,
  expliziter Stage Base/Workshop/Hangar, letzte bestätigte Stage-Purchase-
  Source/Frame (Base exakt ohne Kauf; bezahlte Stage benötigt existierenden
  positiven Frame innerhalb des aktuellen Source-/Frame-Frontiers), exakte
  eingebettete FRINDVW1-Body-Länge und expliziter tatsächlicher Robot-Count.
  Alle reservierten Bytes müssen null sein. Keine zusätzliche versteckte
  Zeile, beliebige neue Tags oder fremde Session.
- Der unveränderte eingebettete FRINDVW1-Body benutzt dasselbe vorhandene
  Wire-Preflight für Weltbindung, genaue Anzahl, `source`, `frame` und
  Obergrenze; `industry_revision` wird ebenfalls exakt verglichen. Der
  explizite Robot-Count muss genau mit den tatsächlichen eingebetteten
  Zeilen übereinstimmen und ist maximal 64. `requires_dynamic_robot_proof`
  meldet nichtleere tatsächliche Robot-Zeilen ausdrücklich. Solche
  Zeilen sind weder statische Leerfläche noch eine Freigabe; erst ein
  getrenntes tatsächliches aktuelles Dynamic-Proof kann damit umgehen.
  Die echte getypte Industry-Validierung muss weiterhin Prüfsumme, frozen
  Terms, Zeilenpreise, IDs, Referenzen, Quellen und echte Originalgeometrie
  bestätigen. Der rohe Wire-Codec beweist keine Native-, Wallet- oder
  Physikautorität und ersetzt keinen bestehenden Owner.

## Folgephasen

B2: V17-Challenge im tatsächlichen `PreviewCoop`-Host/Gast über vorhandene
zuverlässige Queue, eigener aktueller Binding-/Offer-/Proof-Fontier, Stage
und Paid-Frontier nur aus dem kanonischen vorhandenen Host-Ledger. Auf dem
Gast nur unabhängig validierte unveränderliche Profil-/Stage-/Topologie-
Reads; keine Industrie-/Garage-/Wallet-Autorität. Exakte `same_topology`,
nicht nur Hash-/Stamp-Gleichheit. Tatsächlicher alter V15 bleibt strikt.

B3: Originale Station-Flügel und bezahlte statische Industrieobjekte
beidseitig in derselben echten HD-Szene und demselben korrekten Startplan
prüfen, neutrale veröffentlichte Originalroots, aktuelle Frost-/Terrain-
Support-Geometrie und echte lokale/ferne Hindernisunion. Keine V16-Fuß-
oder V15-Teilfreigabe als V17. Guest-ACK/Host-Grant nur nach tatsächlichem
Originalnachweis; separater gegenwärtiger dynamischer Proof für vorhandene
Robot-, Fleet- und Jetpack-Körper. Keine aktive V17-Registrierung bis zur
realen vollständigen zusammengesetzten Native-Integration.

## Prüfstatus

Statische Quelle und Diff-Check. Neue synthetische Wire-Regression
(geschrieben, **nicht ausgeführt**) für exakte Binding, bezahlte Stage und
abweichenden Robot-Count sowie fremde Richtungen/Legacy. Keine echte
Industry-Domain-/Native-/CPU-/GPU-Prüfung, kein lokaler Build. Gemeinsame
Prüfungen auf dem Kollegen-PC bleiben E250.


## B2 – tatsächliche gebundene Relay-/Owner-Quellphase

Der getrennt ausgewählte V17-Host und -Gast installieren jetzt tatsächlich
jeweils ihren eigenen kombinierten Challenge-Zustand am vorhandenen
zuverlässigen Forest-TCP-Link. Keine zweite Netzwerkverbindung oder
neue Simulation. Die Worker-Größenprüfung unterscheidet V17 von V15.
Die bestehende V15-Auswahl installiert nur die alte Lane; der exakte
V17-Profilmarker installiert ausschließlich die neue.

- Host-Offer nur für dieselbe aktuelle authentifizierte Binding, tatsächlichen
  aktuellen Frost-Source, bereits gesendeten echten V5-Owner-Clock-Frame und
  monotonen Offer-Serial. Ein tatsächliches ACK wird als _pending_ für genau
  die aktuelle Binding/Challenge gelesen, niemals als Freigabe. Revoke
  widerruft den ausgewählten aktuellen Challenge vor dem zuverlässigen Send.
  Wechsel der Socket-Lifetime, Resync und Close verwerfen die jeweilige
  kombinierte Frontier/Packet; ein alter ACK/Grant wird nicht wiederbelebt.
- `station_topology_frontier` liefert den tatsächlichen durch die vorhandenen
  getypten SharedExternalLedger-Stationkäufe rekonstruierten Stage und letzte
  bestätigte Kauf-Source/Frame. `confirmed_hd_combined_topology` erfasst
  genau das echte vollständige geschlossene IndustryView und denselben
  tatsächlichen bestätigten Frost-/Clock-Owner-Frame. `HdCombinedStaticRead`
  vergleicht stationäre Felder/Gebäude mit exakten Positions-Bits, IDs,
  Link-Kinds und unveränderlicher Station-Auswahl/Paid-Frontier; bezahlte
  dynamische Roboter-IDs/Kinds sind explizite Teilmenge, keine körperliche
  Freigabe. Mutable Stocks/Bewegungspositionen sind nicht in diesem statischen
  Gleichheitsbeweis. Exakte Gleichheitsprüfung zusätzlich zum Stamp. Der
  Host behält die tatsächlichen ausgesandten Zeilen und liest auf ein ACK
  die tatsächlichen aktuellen Zeilen neu; ein abweichender Satz bleibt Fehler.
- `GuestHdCombinedTopologyRead` besitzt ausschließlich unabhängig bestätigte
  immutable `HdCombinedGuestTerms`, tatsächliche aktuelle Session-Lease,
  erhaltenen echten V17-Challenge und mit `IndustryView::decode` überprüfte
  eingefrorene tatsächliche Zeilen. Station-Terms und Fleet-Bank-Tag müssen
  der unabhängig geprüften Originalauswahl entsprechen; der tatsächliche
  Robot-Count muss exakt passen. Kein Guest-Industry-/Frost-/Wallet-Owner.
  Fehler widerrufen den aktuellen tatsächlichen Challenge. Kein ACK- oder
  Grant-Producer im Bridge-/Owner-Vertrag dieser Phase. Bei einem rohen
  behaupteten Grant bleibt die kombinierte Guest-Control-Sperre erhalten.
- Vorhandene Host-/Guest-Heat/Movement/Equipment-Autoritätsgates prüfen nun
  auch tatsächlich die neue kombinierte Sperre. Bezahlte Station-Topologie
  darf während der authentifizierten obligatorischen Peer-Lifetime nicht
  geändert werden. V17 verweigert bewusst den neuen Generator (selektierter
  Generator-Owner oder GasGenerator-/fremde Building-Kinds) bis zur echten
  separaten Network-Generator-Topologie. Keine alte V15-Relaxation.

B2 enthält bewusst weder einen V17-native Activation-Proof noch echten
ACK-/Grant-Sender. Host bleibt derzeit komplett quarantänisiert; ein späterer
Host-Offer setzt den tatsächlichen künftigen abgeschlossenen lokalen
Combined-Scene-Start voraus. Der reine Guest-Offer-Read darf während der
Guest-Quarantäne die dortigen Originale vorbereiten. Erst B3 kann Original-
Terrain/Station-/Industry-Physical-Proof und den separaten aktuellen
Dynamic-Proof mit dem echten typisierten Challenge verbinden. Keine
Koop-Ready-Meldung, kein Body-/Physics-/Payout-Fallback, keine Ausführung
von Build/Tests/GPU; statische Quell-/Diff-Prüfung.


## B3 – echter Original-Base-/Station-Szenenteil (Quellstand)

- `forest_session_homebase.rs`: eigener V17-Selektionszweig anhand der
  tatsaechlich gefrorenen Plan-/Station-Terms und desselben HD-Tree-/Fleet-
  Originalbanks. Host benutzt den vorhandenen echten ExtendedOwner, Guest
  weder lokalen Fleet-Owner noch Wallet. V16 behaelt seinen reinen Fuss-
  Base-Pfad. Tatsaechlich gemessene Original-Base-Fahrzeugoberflaeche auch
  bei V17; eine Base-Ready-Aussage alleine ist keine Koop-Freigabe.
- `forest_session_station.rs`: derselbe gepruefte neutrale Original-Import,
  identische Mesh-/Material-/COL- und sichtbare Propagation-Pruefung fuer
  alle Rollen. Historischer Solo-Aufruf behaelt seinen bestehenden echten
  Owner/Paid/Quote-Check. `forest_session_hd_combined_station.rs` nutzt nur
  diese Geometrie, nie einen erfundenen Guest-`StationAuthorityRead`.
- `CombinedStationScene::prepare_host/prepare_guest` erwartet den echten
  ausgewaehlten Bridge/Owner bzw. typisierten `HdCombinedGuestTerms`,
  Original-Plan und derselben Root mit den verifizierten Originalbanks.
  `sync_host_pending` liest die tatsaechlich schon bezahlte wiederhergestellte
  Stage vor dem Ticket; `sync_host_request` verarbeitet spaeter den echten
  Pending-Host-Challenge-Read. `sync_guest` verwendet ausschliesslich den
  aktuell authentifizierten `GuestHdCombinedTopologyRead::candidate`, seine
  Bindung, Challenge, Lease und den wirklich angewandten Frost/Clock.
- Werkstatt/Hangar nur in der tatsaechlich bezahlten Closure; Originaldichte,
  Neutral-Geometrie, Terrainfit, echte konservative volle Frost-Footprint-
  Tiles, tatsaechliche sichtbare Root/GlobalTransforms und dieselbe reale
  Support-Installation. Kein sichtbarer unbezahlter Fluegel und kein
  unsichtbarer COL-Rayblocker. Vollflaechen-Frostpruefung einmal pro exakter
  Stage/Lease mit monotoner Frost-Folge; neue/revoked Guest-Lease entfernt
  eigene Wings und deren Support und erzwingt neue Pruefung. Der vorhandene
  Base-Owner bindet dieselbe Basis danach erneut; keine zweite Basis.
- Opaquer `CombinedStationPhysicalRead` mit Welt, Stage, Source, Clock und
  exakten Terms, `matches_host_pending`, `matches_host_request` und
  `matches_guest` pruefen den jeweils tatsaechlichen aktuellen Frontier.
  Native muss diese Readiness unmittelbar beim spaeteren gemeinsamen
  Aktivierungs-/Topology-Proof konsumieren, nicht speichern oder als
  dauerhafte Erlaubnis verwenden. Separater Industry-/Robot-/Fleet-/
  Jetpack-/beweglicher Peer-Support sowie echter ACK/Grant und zentrale
  Registrierung sind weiterhin erforderlich. Hier gibt es keinen neuen
  ACK/Grant/Owner-Tick, keine V17-Aktivierung und kein Ready-Versprechen.

Nur statische Quell-/Diff-Pruefung. Keine lokalen Builds, Tests oder GPU.


## B4 – echter gemeinsamer Autoritaets-/ACK-/Grant-Kern (Quellstand)

- V17 besitzt jetzt echte getrennte Host-/Guest-ACK-/Grant-Frontier auf
  derselben verlaesslichen authentifizierten Verbindung; eine Grant-Nachricht
  darf nur auf exakt aktuelle vorher gesendete native ACK folgen, erst der
  erfolgreiche Send verschiebt die Host-Freigabe. Disconnect/Resume/Revoke
  entfernen Offer, ACK und Grant, kein altes V15/V16-Frame entsperrt V17.
- `GlobalSessionBridge::matches_hd_combined_activation` separater V17
  Native-Witness mit exakten Original-Station-Terms und tatsaechlicher
  Paid-Closure; alter V16-Witness allein bleibt unzureichend. Realer
  Host-Start: `ExtendedSessionOwner::release_hd_combined_host_activation`
  konsumiert konkrete `CombinedStationPhysicalRead` + aktuelle originale
  native Composite-Scene + echten lokalen Foot/Spawn-Frontier und bindet
  denselben kanonischen Peer-Support mit tatsaechlich bereits bezahlter
  Original-Wing- und Base-Fahrzeugoberflaeche. Erst danach die eine Bridge-
  Freigabe und derselbe Owner aus Quarantaene. Kein zweiter Welt-/Wallet-
  Owner, kein separat angenommener Guest-Spawn, kein neuer Save-Fallback.
- `WorldSupport::mirror_normal_station_from` uebertraegt nur die echten
  bereits gebundenen begrenzten statischen Station-Kontaktdaten (inkl.
  bereits gemessener Base-Arc); keine Dorf-/Frost-/Door-/Ledger-Kopie.
  `GlobalPeerSupport` behaelt diesen Satz ueber seine regulare Residency.
- `ExtendedSessionOwner::grant_hd_combined_topology` revalidiert den echten
  aktuellen typisierten Pending-Host-ACK/-Request und native Original-
  Station/Industry-Read. `GuestHdCombinedTopologyRead::acknowledge` und
  `release_hd_combined_guest_activation` pruefen exakt dieselbe aktuelle
  Bindung, Lease, Source/Clock, native Originale und beim lokalen Release
  zusaetzlich die echte authentifizierte Grant-Nachricht. Keine dynamische
  Robot-Paid-Row kann mit dem statischen Proof freigegeben werden. Aktuell
  weiter separate echte Robot-/Fleet-/Jetpack-Dynamic-Proofs und native
  Composite-Scene-Registrierung notwendig; kein vollstaendiger Koop-Pass.
- Nur explizite `tick_scene_with_verified_combined_peer_support`-Route
  nimmt den neuen kombinierten lokalen Original-Tree-/Station-/Industry-
  Blocker und Spawn-Callback entgegen. Alter V16 remote tree-only Patch
  darf V17 nicht freigeben. Ferner Peer bleibt bis zu einer echten
  kombinierten Remote-Coverage stehen, Host bleibt lokal handlungsfaehig;
  ausserhalb tatsaechlicher Nahszene kein Heat-/Movement-Fallback. Geraet-
  Pose-/Clock-Transport bleibt vorhandene echte V6-Owner-Frame-Publikation.
- `station_read` fuer einen exakt selektierten geschlossenen live V17 Host
  ist ausschliesslich aktuelle kanonische Paid-Stage-/Source-Lesung fuer
  rebasierte physische Originale/Checkpoint; keine neue Host-
  PreparedStationPublication oder Kaufberechtigung dadurch.

Nur statische Quell-/Diff-Pruefung. Keine lokalen Builds, Tests oder GPU.
