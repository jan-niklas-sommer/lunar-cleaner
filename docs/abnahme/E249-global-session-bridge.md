# E249 — ein gemeinsamer Globe-Spielzustand

Dies ist ein Integrationsbaustein, kein neues Spiel, kein zweiter Desktop-Startpfad.
Der native Einstieg registriert **genau eine** `GlobalSessionBridge` Resource, neben
den bereits existierenden unveränderlichen Terrain-, Layout- und Support-Ressourcen.
Solo und Host besitzen je genau eine autoritative Frostfläche, eine Wallet und
einen Story-Adapter. Der Gast besitzt nur die vorhandene unveränderliche Replica;
eine abgelehnte/alte Sitzung zeigt keine veralteten Frostwerte und zahlt nichts aus.

## Native Anbindung

1. Das vorhandene Profil und die deterministische Homebase-Spawnposition in
   `SessionStart` übergeben. Normal/Sandbox explizit setzen. Neu:
   `fresh_solo`, `fresh_host` (IPv4-Bindadresse) oder `join_guest` (echtes Ticket).
   Fortsetzen: `resume_solo` / `resume_host` mit vertrauenswürdigem Mindest-Frontier;
   Host zusätzlich mit optional festgehaltener Netzwerkidentität.
2. Bestehende Eingabe, Shop-Zugriffsentscheidung, Geländekollision und
   Szenenblocker einmal pro Simulationsframe an `tick` übergeben. Solo verwendet
   den bestehenden Gameplay-Tick. Host/Gast verwenden dessen identische
   Bewegungsintegration mit tatsächlicher Bodenkontaktstrecke. Keine separate
   zweite Heat-/Wallet-/Story-Simulation mehr registrieren. Die Hostseite
   übergibt ausschließlich aus authentifizierter Peer-Simulation und
   Szenenabfrage abgeleitetes `trusted_guest`; die Gastseite kann mit dem
   vorhandenen Display-Rhythmus ein lokales Heat-Intent auslösen. Die Hostseite
   bleibt zuständig für Reichweite, Gerät, Aim und Takt. Authentifizierte
   Bewegungsnachrichten via send_guest_movement (vor passendem Heat-Intent, gleicher Fokus-/Shop-gefilterter Input) und die bestehende HostFrameResult-Dispatch-API sind
   im nativen Einstieg zu verdrahten; dieser Baustein ersetzt nicht den
   vorhandenen Peer-Gateway.
3. Render, Audio und HUD lesen `surface`, `area_m2`, `camera` sowie
   `SessionTick` inklusive realer Bodenkontaktstrecke und Story-Ausgaben.
   `economy`/`story_hud` liefern bei Gast absichtlich None. Kein erfundener
   Gast-Kontostand. Die Story-Ausgaben sind keine weitere Auszahlung.
4. F5 nach dem autoritativen Tick: `save_checkpoint(path, layout)`. Benutzt
   exakt denselben Frost-, Wallet-, Story- und Host-Frontier-Zustand, atomar über
   den existierenden Global-Checkpoint-Codec. Keine zweite Persistence.
   Gast schreibt keine Host-Saves. Wiederaufnahme validiert Modus, Profil,
   Netzwerkidentität, Frontier und Story und beginnt am vorhandenen Home-Spawn;
   kein erfundener gespeicherter Spielerpose-Checkpoint.
5. `authority_fault` bzw. `fault()` sichtbar behandeln: bereits bestätigte
   Receipts sind nicht rückgängig zu machen. Weitere Tick-/Save-Aufrufe werden
   danach blockiert; kein stillschweigender Fortschritt mit defektem Story-Ledger.

## Grenzen / Restabnahmen

- Dieses Profil nutzt die bestehende feine 262144-Face-Auflösung. Die
  separate 32768-Fahrzeug-Beta wird nicht stillschweigend migriert, und
  Fahrzeug-/Garage-State ist hier nicht eingebunden. Der bestehende
  Checkpoint-Validator verweigert nicht wiederherstellbare externe Fahrzeug-
  Ausgaben; erst die separat abgestimmte typisierte Garage-/Ledger-Integration
  kann diese korrekt speichern.
- Die Story-Spiegelung folgt jedem real akzeptierten Receipt (auch Null-Receipt
  im Host-Frontier) vor dem nächsten Receipt. Es gibt keine zweite Auszahlung.
  Host/Gast-Verbindung, Retry und Rejoin benutzen die bestehenden Adapter.
- Test: `cargo test --example forest_global_session_cpu global_session_tests -- --nocapture --test-threads=1`
  isoliert, echte localhost TCP/WebSocket-Worker, temporäre eigene Save-Dateien,
  echtes versioniertes Balancing aus Git. Kein produktiver Save, kein GPU.
- Native Einbindung der einen Resource, authentifizierte Bewegung im
  produktiven Hostframe, sichtbare Gast-Story-/Wallet-Projektion, Garage/Vehicle
  und gemeinsamer Zwei-Rechner-Playtest bleiben separate Integrationsabnahmen.
CPU-Nachweis (isolierter rustc-Link gegen gemeinsamen Dependency-Cache und die
zugeordneten Runtime-/Coop-Schnittstellen): 2/2 bestanden, 20,77 s. Solo: 31
Receipts, 0,30926445761296906 m², Feuerstock 0,3 bezahlt, 24225 Byte atomarer
Checkpoint, identische Wiederholung und Restore. Host: 31 Receipts,
0,3092618592618052 m², dasselbe Upgrade bezahlt, kalter Host-Neustart erhöht
Peer-Sitzung, die neue Gastsitzung 2 erhält dieselben Frost-/Area-Daten.
Story, Frost und Wallet stimmen exakt, kein zusätzlicher Fortschritt; Gast
kann keine Datei erzeugen. Native GPU-/Zwei-Rechner-Probe ausstehend.

## Stabile Objektmarken im selben Spielzustand

Solo und Host besitzen je **eine** GlobalObjectMarks-Instanz in ihrer bestehenden
SessionAuthority. Fresh startet leer. Resume installiert ausschliesslich den
vollstaendig validierten `LoadedGlobalCheckpoint.object_marks`-Zustand. F5 und
read-after-tick-Capture verwenden `capture_global_checkpoint_with_objects` mit
demselben live Frost-/Wallet-/Story-/Host-Frontier; Schema 1 bleibt fuer leere
Marks exakt, Schema 2 speichert den typisierten Markabschnitt atomar.

`object_marks() -> Option<&GlobalObjectMarks>` ist die rein lesende
Renderer-Schnittstelle. Guest liefert None, auch nach Rejoin: kein lokal
erratener/alter autoritativer Objektzustand. `confirm_object_reachable` ist
nur fuer Solo/Host zugaenglich und verweigert bei einem Session-Fault. Uebergeben
werden tatsaechliche World-/Scene-Query, Frame, AimRay, GroundWitness, Radius
und bereits vom **bestehenden autoritativen Heat-Takt konsumiertes positives
visuelles Budget**. Es wird kein zweiter Heat-Takt, kein Ground-Pulse-Replay,
keine Wallet-Aenderung und keine Area-/Story-Fortschreibung erzeugt. Die native
Aufrufstelle muss den Budgetverbrauch und die exklusive Objekt-/Ground-Wahl
vorher korrekt binden; der Bridge selbst startet keine separaten Pulse.

Session-Lifecycle-Fixture erweitert den echten Upgrade-/Solo-/Host-Rejoin-Test
um den typisierten Markzustand eines real erzeugten Cabin-IDs. Dieser wird aus
dem echten bereits bezahlten Checkpoint als kontrollierte Persistenzfixture
gebildet, nicht als vorgetaeuschter live Heat-Hit. Das separate E249-Checkpoint-
Gate 3793641d prueft echte GLB-Dach-/Baumkoordinaten, monotone Nachfolger und
malformed/foreign rejection. Installierte Marks muessen aus der Session gelesen
und nach Resume neu gerendert werden; Gast-Mark-Replikation bleibt ausstehend.
Aktueller Nachweis: rustc --test --emit metadata fuer die drei betroffenen
Beispiel-Einstiege forest_global_session_cpu, forest_global_coop_cpu und
forest_global_session_controls_cpu: 3/3 Exit 0. Vollstaendiger erneuter Link/
Lauf der erweiterten Session-Tests wegen freiem Datentraegerplatz zurueckgestellt;
keine native Aufnahme und keine vorgetaeuschte CPU-Laufabnahme.
## Authentifizierte Pose-Weiterleitung (separater Anschluss)

Host-Adapter und Controls liefern die tatsaechlich simulierten BodyPose/
PeerPoseSnapshot-Daten an `publish_host_pose` (nur Host, kein Wallet-Zugriff).
Native Gast-Session aktiviert `enable_guest_pose_replication`; lesen erfolgt
ueber `confirmed_guest_poses`. Der bestehende Gast-Heat-Intent benutzt bei
Opt-in ausschliesslich die bestaetigte aktuelle Gastkamera. Vor erster oder
nach verlorener bestaetigter Pose wird kein Heat-Intent ausgegeben; lokale
Bewegungsvorhersage bleibt rein visuell. Legacy-Fixtures ohne Opt-in behalten
ihre bisherige CPU-Verhaltensweise. Dieser Anschluss setzt die getrennten
Transport-/Coop-Aenderungen voraus; metadata/link nach gemeinsamer
Cache-Verlagerung und Integration erneut pruefen.
Gekoppelter CPU-Lauf nach Cache-Verlagerung (E:\lunar-cleaner-cache\target-run;
Coop-Adapter/Transport 3c47ddc0, Session-Bridge 982e5a10): **2/2 bestanden,
45,41 s**. Solo: 31 echte Receipts, bezahlter Feuerstock, 24225-Byte-v1-Slot,
exakte Marken nach v2-Restore/F5. Host: Gast-Opt-in ohne bestaetigte Pose erzeugt
keinen Heat-Intent, Source bleibt 0; danach 31 echte Host-Receipts,
0,3092618592618052 m2, Feuerstock 0,3 bezahlt, Cold-Resume mit Marken exakt,
Peer-Sitzung 2, identischer Frost/Story/Wallet/Source; Gast hat keine lokale
Objekt-Autoritaet. Kein GPU-Lauf. Die real empfangenen bestaetigten Host-/Gast-
Posen/Expiry-Rejoin sind im separaten Coop-Pose-Wire-Test zu belegen.
## Gemeinsame Szenen-Objektmarken und authentifizierte Gast-Lesefrontier

`tick_solo_scene` verwendet denselben `GlobalGameplayRuntime::tick_dispatched`
mit der einzigen Solo-Autoritaet fuer FrostSurface, ForestEconomy, Story und
GlobalObjectMarks. Der jeweils aktuelle Bewegungskamera-/Standkontakt geht
in den bestehenden SceneContactQuery/Objekt-Dispatcher, nicht in eine zweite
Heat-Uhr. Ausschliesslich Ground-Receipts gehen in die Story-Frontier;
Objekt-Treffer liefern lokalisierte visuelle Marks ohne Flaechen-/Wallet-Bonus.
`tick` bleibt als bisheriger Ground-only Einstieg erhalten. Host-Szenen-Heat
benoetigt den separaten akzeptierten Host-Pulse-Anschluss; es wird hier kein
Host-Objekttreffer simuliert.

Die Host-Session liefert auf v4-Opt-in vom authentifizierten Binding genau den
bestehenden kanonischen Mark-Snapshot und monotone Delta-Nachfolger. Der Cache
enthaelt nur die zuletzt erfolgreich eingereihte Frontier, keine neue
Autoritaet. Guest-Opt-in verwendet die bereits vorhandenen Arc-Terrain/Layout
und denselben `GuestObjectReplica`, bindet beim Ready und rebindet beim Rejoin;
`confirmed_object_read`/`confirmed_object_snapshot` sind nur bei aktuell
akzeptierter Frontier sichtbar. Legacy `object_marks` bleibt Guest-None.
Ungueltige Daten werden nicht als lokale Marks installiert.

Direkter bestehender E-Cache Rust-Link Exit 0; bisherige Session-Tests **2/2**
(39,02 s): Solo und tatsaechlicher TCP-Host/Gast inkl. Opt-in leerer Snapshot,
bezahlter Bodenfolge (31 Receipts), Host-Save mit stabiler kanonischer
Checkpunkt-Fixture-Mark, kalter Host-Neustart, Guest-Rejoin, Read-Gating und
exakte wiederhergestellte Marks ohne Gast-Autoritaet. Live Host-Szenenhit und
produktiv-native Session-Migration bleiben offen. Der neue reale GLB-Solo-Test
installiert tatsaechliche Blockhuette/Frost-Geometrie (66094/8350 Vertices),
prueft unbezahlte wiederholte Dach-Marks und exakten Save/Restore; der
nachfolgende reale Stand-Atem-Bodenpfad deckte eine offene Regression auf:
Story `validate_pulse` verwirft den erlaubten effektiven Stand-Reach weil
Receipt bisher nur den nominalen Tool-Reach enthaelt. **Nicht als gruen
gewertet**; gemeinsamer expliziter Ground-Reach-Zeuge muss vor Gesamt-Abnahme
integriert und der Test erneut ausgefuehrt werden. Kein GPU-Lauf.

### Nachpruefung mit gemeinsamem Stand-Reach und akzeptierter Host-Szene

Die oben offene Stand-Reach-Regression ist mit dem separat geprueften
Receipt-Zeugen (9f482fe3 / Main d60bb1d9) behoben. Der Host-Szenenanschluss
`tick_host_scene` benutzt den exakt einmal akzeptierenden Transport-Router
(fa7ba0f9 / Main f66c1909), echte Kamera plus Stand-Support und kontextgebundene
Remote-Zeugen. Nur bereits akzeptierte Objektpulse erhalten eine aktuelle
strikte Nominal-Reach-/GroundWitness-/Rest-Site-Nachpruefung; die bereits
vorhandenen Host-Marks werden direkt beschrieben, kein zweiter Takt/Wallet.
Die Host-Story-Transport-Frontier zaehlt akzeptierte leere Kommandos, nicht
als Flaechen-/Wallet-Fortschritt; Gast-Objekte bleiben read-only.

**Realer kombinierter Session-CPU/TCP-Nachweis 1/1 gruen, 31,78 s** mit
tatsaechlicher Foersterhuette und Frostmesh: Solo 28 Pulse, 20 Mark-Revisionen,
Objekt bezahlt 0, gesaettigte Wiederholung unveraendert, atomarer Checkpoint
exakt, anschliessend Bewegung und erlaubter stehender Atem auf Boden:
0,029926723 m2, Story-Frontier 3, erneuter atomarer Restore exakt. Host im
selben echten GLB-Szenenfixture: 14 angenommene Objektpulse, Mark-Revision 14,
Source 14, Boden-/Wallet-Verbrauch 0, tatsaechlicher authentifizierter
nichtleerer Objekt-Delta an Guest, kalter Host-Restore und Guest-Rejoin mit
exaktem Snapshot, alter Read vor Rejoin verborgen, keine Gast-Schreibautoritaet.
Die bisherigen Legacy-Session-Tests waren zuvor 2/2 gruen (siehe oben).
Checkpoint-Envelope delegiert nun an den gemeinsamen seeded Restore-Validator
(5c4fd131); direkter Checkpoint-Metadata-Test Exit 0, `Some(empty)` bleibt
nichtkanonisch. Ein spaeter hinzugefuegter rein defensiver Fail-closed-Guard
bei einem nach akzeptierter Host-Sequenz gemeldeten Szenenfehler (0d7bc6b3)
war nach Codegen dieses kombinierten Tests geschrieben: separat typechecken.
Keine native Zweirechner-/GPU-/Renderer-Abnahme behauptet; native Session-
Migration und Gast-Display-Intent-Gating bleiben eigene Anschluss-Gates.
