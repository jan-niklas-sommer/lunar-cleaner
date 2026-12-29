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
