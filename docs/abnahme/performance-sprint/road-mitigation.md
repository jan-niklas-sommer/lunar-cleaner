# E353 — enge lokale Road-/Mouse-Mitigation (01.01.2027)

Basis 35c2748c; Board a5af2cc8, Kernelteam Slot 3. Gemeldeter echter
langsamer Fusslauf: helles kurzes Aufblitzen, langsameres Gehen, Blick
beim Laufen zeitweise blockiert; kein Crash. Alte A/B-Proben lieferten
keinen auswertbaren langsamen Lauf, daher KEIN bestätigter Ursachen-
oder Performance-Abnahmenachweis.

## Änderung

- Aktive tatsächliche kuratierte HD-Paged-Originalstation-Solo-Runde
  (V2 im gewählten Bridge-Profil UND echten Layout, lokaler Solo-Owner,
  originale Bank, kein Split, keine Sandbox, keine Quarantäne,
  echtes verstecktes Feldbuch und kein blockierender Ladebildschirm):
  ohne explizite Umgebungsvariable wird ein nötiger Road-Rebuild wieder
  im bestehenden exakten synchronen Transaktionspfad ausgeführt.
  Startup/Menu/andere Rollen behalten ihren bisherigen Async-Default.
  FOREST_ROAD_ASYNC=0 und =1 haben unverändert die höchste Priorität;
  alle anderen explizit gesetzten Werte haben weiterhin das historische
  Verhalten. Ohne tatsächlichen Taskpool bleibt der Pfad synchron.
  Ein früher bereits eingelassener Worker wird unverändert erst
  geordnet gepollt/geleert; kein zweiter physischer Auftrag.
- Keine geänderte Auswahl/Geometrie, kein alter oder fiktiver Ack,
  keine schwächere Terrain-/Object-/Snow-/Support-/Collision- oder
  Ladefreigabe. Synchroner build_exact und derselbe echte Painter/
  Mesh-/Habitat-Ack; kein Workload-Abbau behauptet. Eine verbleibende
  CPU-Spitze ist möglich und wird separat gemessen.
- Mouse-Guard: tatsächlicher Fokus/Capture/Locked-Cursor/Overlay/
  Modal/Device entscheidet wie bisher zwei OS-Capture-Settle-Frames
  bzw. Reset. Fehlende aktuelle Scene-Freigabe verwirft den echten Delta
  weiterhin ohne Bewegung, Wärme, Replay oder Nachholen, löst aber
  keine künstliche neue OS-Capture-Settlephase aus. Erstes echtes
  zulässiges Delta nach bereits abgeschlossener Capture-Phase wird
  akzeptiert, die aktuellen Controls-/Camera-/Authority-Gates bleiben.
- Separat äquivalenter ECS-Archetype-Filter beim bestehenden
  building-shell-only Unregistered-Scan: active_geometry prüft
  IceFrostAttachment VOR VegetationFrostAttachment. Reine
  VegetationFrostAttachment kann nur VegetationSnow oder Err liefern
  und wird ohnehin verworfen; sie jetzt bereits im Query überspringen.
  Ohne Plant-Attachment oder mit Ice-Attachment (auch beide) bleibt
  die exakte bisherige Prüfung. Keine Änderung von Frostkontakten,
  Kappen, Objektmarken, Meshes oder tatsächlichen Building-Shells.

## Prüfung und Restgates

Direkte isolierte Rustc-Testkompilation der exakt extrahierten produktiven
NativeMouseLook/Tests, RoadGeneration, road_async_requested und
classify_mesh/Tests gegen vorhandenes tatsächliches bevy_math-Rlib.
**8 bestanden, 0 fehlgeschlagen**: Capture-/Recenter- und Bounds/
Nichtfinit-Regression, neue Scene-Wait/kein Replay/Focus-loss-Rückkehr,
explizite 0/1/andere Overrides und Default-Scoping, A→B→A, Invalidierung,
Slotbesitz, echte leere Mesh-Klassifizierung. Der Hotspot-Filter basiert
auf der konkreten Reihenfolge und Return-Domain der unveränderten
active_geometry; kein separater vollständiger ECS-/Native-Nachweis.
Git diff --check grün. Kein Cargo/GPU/Nativprozess in diesem Worktree.

Rest: zentraler Typecheck und aktueller tatsächlicher langsamer gewöhnlicher
Fusslauf mit gehaltenen Blickdeltas, mindestens mehrere 1,5m Decor-
Refreshes, echte Kameras/Scene-Gates/Frame-Posen/Worker-Pending/Ack/
Framezeit beobachten; Bilder vor/während/nach einer eventuellen weiteren
Aufhellung. Gemessene Vergleichsmodi mit explizitem Async 0/1 und
Default; keine absichtliche künstliche Pause oder umgangene Kollision.
Fokus/Menu/Recapture, identische echte Heat-Receipts/Wallet und Save/
Rejoin-Grenzen separat. Rückkehr zu Async bei Live-Gameplay künftig nur
mit tatsächlichem neuem aktuellen lokalen Physik-/Retained-Chart-
Nachweis, nicht durch alten Ack oder abgeschwächte Scene-Freigabe.

### 2027-01-01: tatsächlicher zweiter Plasma-Schuss im Benutzer-Spieltest

Originales geprüftes normales Opt2 `3959b136`, Medium V2, tatsächlich gestartet im privaten 500k-Testlauf `user-test-final-ring-3959b136-20270101-003821476`. Lasse meldete zunächst einen hellen Bildschirm beim Herausnehmen des Plasmagewehrs, präzisierte, dass das Bild nach kurzer Wartezeit zurückkam, und bestätigte anschließend, dass nach dem zweiten Schuss das Spiel beinahe vollständig stockte. Er wünscht ausdrücklich eine deutlich einfachere visuelle Schneetessellierung mit weniger Dreiecken; die bestehende weiche, opake Schmelzkante soll möglichst erhalten bleiben.

Reale `native-err.log` (UTC): Chunk18185 Frontier2 um 23:39:23.521, 776 angefordert/4 exakt; 23:39:41.302 Retry60 nur237 exakt/539 offen (2 Mesh,537 Work), 262188 Vertices/1432848 Indizes, Warnung BLOCKED 23:39:42.002. Vier protokollierte `scene_wait_drop` zwischen Start und Blockade. Frontier3 23:39:44.802, 1024 angefordert; 23:40:01.620 Retry60 nur238/786 offen (2 Mesh,784 Work), 262929 Vertices/1432845 Indizes, BLOCKED 23:40:02.322. Weitere angrenzende Chunks18186/18242/18241 liefen in Work-/Neighbor-Grenzen. Normales Fensterende 23:41:03.752; kein nachgewiesener Prozesscrash. Log enthält keinen unabhängigen genauen Auswahlzeitpunkt oder Waffennamen; zweiter tatsächlicher Schuss vom Nutzer bestätigt. Separat kann die Auswahl längerer Werkzeuge die Decor-Readiness-Reichweite von 40m auf 76m/116m anheben; ursprüngliche GLB-Werkzeugmodelle sind vorab montiert und ihre Sichtbarkeit selbst sperrt keine Weltkamera. Deshalb getrennte Auswahl-ohne-Schuss und zwei bestätigte konfigurierte Schmelzquittungen im echten Spiel prüfen.

Die vorherige Null-Flimmer-Abnahme beim bloßen Laufen bleibt als exakt begrenzte Beobachtung gültig, nicht als Waffen-/Schmelzfreigabe. Geplante Korrektur: adaptiv weniger visuelle Dreiecke mit überprüfbarem tatsächlichem Schulter-/Randfehler und ohne Änderung kanonischer Frostbytes/Collider/Fortschritt; alte tatsächlich gehaltene opake Darstellung nur bei exakt gleicher lokaler Szene als optische Überbrückung, keine falsche Terrain-/Heat-Freigabe. Native wiederholte Plasma-Probe und tatsächliche Performance-/Bild-Nachmessung bleiben offen.
