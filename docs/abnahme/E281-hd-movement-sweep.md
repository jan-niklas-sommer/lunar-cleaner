# E281 – HD V3: echte Bewegungs-Kapsel-Schnittstelle

**Implementierter Quellstand; noch nicht kompiliert oder nativ abgenommen.** Kein
zweiter Integrator, keine Auswahl der HD-Bank und keine separate Szene.

- `global_movement::GlobalMovement::step_with_sweep` übergibt die tatsächlichen
  bisherigen und vorgeschlagenen Body-Fußkoordinaten plus Körperhöhe an einen
  vertrauenswürdigen Read-only-Callback. Aufrichten/Bestandsprüfung sind
  stationär; Support-Radialkorrektur, horizontaler Kandidat und Sprung/Fall/
  Landung verwenden den unmittelbar vor dem jeweiligen Kandidaten gültigen
  Fuß. Abgelehnte Kandidaten werden nie der nächste Start. Die ursprüngliche
  WorldSupport-Blockierung bleibt exakt wie zuvor; der zusätzliche Collider
  besitzt weder Support noch Bewegung.
- `global_gameplay_runtime`: bisherige einheitliche Slicing-/Heat-/Shop-Cadence
  bleibt erhalten. Neue Methoden `step_movement_only_with_evidence_and_sweep`,
  `tick_with_sweep`, `tick_dispatched_with_sweep` und
  `tick_dispatched_configured_with_sweep` führen dieselbe Bewegung aus.
  E278-Standreichweite ist ein stationärer Query, kein fiktiver Sweep.
  Movement-only behält Copy/Rollback, Heat bereits akzeptierte Quittungen.
- `global_peer_movement::tick_with_sweep` übergibt das echte authentifizierte
  Binding und die jeweiligen Foot-Kandidaten für aktive sowie passive
  Host-Slices. Stage/Commit, Zeitgrenzen, pose-valid-/Grounded-Checkpoint
  und Kamera bleiben identisch. Connect/Spawn und abschließende Poseprüfung
  sind statische Überlappungsprüfungen, keine Teleportpfade.
- Alle bisherigen Endpunkt-APIs adaptieren `|_,to,h| old(to,h)`; kein
  zusätzlicher Callback oder Wechsel der Reihenfolge. Alte Bank-/Save-/
  Transportidentitäten unverändert. Kein Eingriff in native Entry, Bridge,
  Controls, Decor, Terrain, Economy, Netzwerk oder Legacy-Beweise.

Der tatsächliche spätere native Caller muss die vorhandene V3-Oberfläche mit
authentischen Body-Füßen, Radius .30 m, tatsächlicher Körperhöhe und belegter
radialer Orientierungs-/Kurvenmarge nutzen. Kein Zustand aus früheren
Callback-Aufrufen raten; echte Stationär-/Overlap-Prüfungen mit from == to.
Die Host/Guest-Scene-Reichweite/LOD0/Bank-Readiness bleiben echte Gates.
Ohne diesen Anschluss ist E281 HD-Kollision noch kein Produkt-PASS.

Source-Regressions (Lasses gebündelte QA, nicht auf Jans Rechner ausgeführt):
Endpunktadapter identische Callback-Folge/Resultat/Körperzustand; Dünnbarriere
zwischen freien Endpunkten, Wiederholung vom gleichen tatsächlich sicheren
Fuß; radialer Sprungblock und sichere Landung; runtime gesperrte Distanz und
Rollback bei ungültigem Input; echter autorisierter Peer-Kandidat ohne
vorgezogenen Fußpunkt. Genaue vorhandene Example-Targets bei der gemeinsamen
Abnahme wählen; keine neuen Build-Caches oder GPU-Läufe.

## Session-/Controls-Anschluss (Quellstand, noch keine HD-Aktivierung)

- `GlobalSessionBridge::{tick,tick_solo_scene,tick_host_scene,tick_guest_scene}_with_sweep`:
  dieselbe vorhandene Authority und Runtime, tatsächlicher From-/To-Pfad bis zur
  einzigen Bewegungsintegration. Move-only, konfiguriertes Heat und normaler
  Solo-Heat-Pfad verwenden die vorigen Sweep-Methoden. E278-Standreichweite
  und bestätigte Gast-Fuß-Höhenermittlung bleiben stationäre Abfragen.
- `GlobalSessionControls::tick_scene_with_sweep` nimmt
  `FnMut(ControlObstacleActor,DVec3,DVec3,f64)->bool`. Der Actor ist entweder
  `Local(SessionRole)` (Gast lokal ist lediglich Prediction) oder
  `AuthenticatedPeer(SessionBinding)` aus der echten Host-Peer-Simulation.
  Die bestätigte Peer-Standhöhe sowie Connect/Spawn/Rejoin verwenden denselben
  authentifizierten Actor und eine stationäre Abfrage. Keine künstliche
  Sweep-Strecke bei einem Spawn oder zweite Simulation.
- Native konkrete nächste Verbindung: bestehende Paid/Robot/WorldSupport-
  Hindernisse weiter mit ihren bisherigen Endpunkten prüfen, geprüfte HD-Bäume
  mit echten From-/To-Füßen und tatsächlicher Körperhöhe. Unbekannte Actor-
  bzw. Nahregion-/Assetbereitschaft darf keine Freigabe erfinden. Sitz-Exit bleibt
  eigener stationärer Alt-API-Call; bei tatsächlicher HD-Aktivierung ebenfalls
  denselben realen Baum-Overlap-Provider nutzen. Legacy-Entry bislang unverändert.
- Zusätzliche Source-Regression im bestehenden
  `forest_global_session_controls_cpu`: tatsächliche Solo-Controls legacy
  vs Sweep (Callbackfolge, Move-Resultat und Körperzustand), dann abgelehnte
  echte Kandidaten vom selben sicheren Fuß mit Null-Metern/Null-Fläche und
  ohne Autoritätsfehler. Keine Ausführung/Builds auf Jans Rechner.
