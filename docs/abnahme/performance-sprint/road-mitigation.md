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

#### Tatsächlicher normaler adaptiver Build d7fe5be8, erster Plasma-Schuss

`d7fe5be8fefb3818c2cf924adb628fe5ae5f9cfc` Opt2 normal Build Exit0 402.795 s, EXE SHA256 `0b9beec9d4fe662197301beb05ab362fa92ca6f0c4619a513e794585ddd35cf3`, `FOREST_SNOW_INTERIOR=adaptive-grid-8` ausdrücklich gewählt (kein Default). Gerichteter echter privater 500k Medium-V2-Solo-Lauf `road-walk-d7fe5be8-medium-heat-20270101-012403930`; lokaler tatsächlicher Chunk18186, ausdrücklich NICHT ursprünglicher Benutzerchunk18185, kein Teleport. Echte Kaufabsicht plasmagewehr, owned/supported,60m, tatsächliche25000 abgebucht; 60 stabile ausgerüstete Frames ohne Schmelzung/Source-/Frontier-Wechsel. Echte konfigurierte Launch serial1 und Ground-Quittung source1, 49.99824704379479m² kanonisch abgetragen, Kontakt in Chunk18186.

Alle 2686 beobachteten Spiel-Frames **0 blank**, Kamera/Layer/Center/Ground/actual pair/Road-ACK bleiben beim echten Pending-Übergang wahr; Snow/Foot/Heat bleiben bewusst strikt falsch. Vier echte 1280×800 Screenshots (before/equipped/gate/final) 4/4 inkl. final_saved, tatsächliche native Sichtprüfung gate und final zeigt die alte opake Szene und Homebase-Geländer, kein helles leeres Bild. Aber 2589 Physical-Wait-Frames; Recover-Deadline, nur 1 echte Quittung, native Exit1 normal, keine zweite Schuss- oder neue Schneebild-Abnahme. Alte sichtbare Geometrie im lokalen Chunk bleibt 1089V/6144I und built_tick27, daher kein Beweis neuer veröffentlichter Fläche.

Tatsächliche CPU-Kandidatengrenzen: Chunk18186 Frontier2 requested62/exact60, 8867V/38499I, ausschließlich statische Neighbor-IDs1811/1819; bei attempt81/no_progress64 geblockt, kein Mesh/Work/Complexity. Chunk18185 requested20/exact18,4309V/19749I, Neighbor1903/1911; attempt70/no_progress64 geblockt. Damit alte 262k-Cap- und Work-Blockade in diesem Versuch nicht mehr das Problem; der exakte grobe Außengrenzen-Vertrag verhindert zwei echte Übergänge. Keine falsche Freigabe und keine alte optische Geometrie als aktuelle Physik ausgegeben. Offene Abnahme: kompatible äußere Randtessellierung/konservative kompatible Übergänge und unabhängige echte physische Bewegungsbereitschaft bei laufender visueller Neuberechnung; anschließend zwei echte Quittungen + neue veröffentlichte Meshes und kein Flimmern/unterbrochene Bewegung. Beleg `E353-plasma-adaptive-d7fe5be8-native.log` und echter privater Ordner oben.

#### Tatsächlich bestandener normaler Zweischuss-/Bewegungstest 1c67b8dc

Normaler Opt2 Build `1c67b8dce0d755ebaff46075a879c35beea2ce41`, Exit0 390.696 s, EXE SHA256 `da5bfc6a02d82987a272ac27c22e98261cd8611d1fec296ff27f4d85655713d4`, private Medium V2 HD Solo 500k `road-walk-1c67b8dc-medium-heat-20270101-014146787`, ausdrücklicher visueller Modus `adaptive-grid-8`, normaler Async-Schnee und synchrone Straße (keine Chrome/Profiling-/Spielstandsimulation). Ausgang lokaler Chunk18186, ausdrücklich original_user_chunk18185/exact_original=false; erster echte Kontakt entspricht jedoch exakt vorheriger reproduzierter Kontakt/Quittung. Original-GLB, echtes Kaufangebot `plasmagewehr` 25000 abgebucht, owned/supported,60m. 60 stabile Auswahlframes ohne Heat-/Source-/Flächenänderung. Erstes echtes konfiguriertes Ground receipt serial1 source1, 49.99824704379479m²; zweites serial2 source2, weitere49.120356411921435m², Summe99.11860345571623m². Keine erfundene Fortschrittsänderung.

Original tatsächlich sichtbare lokale Schneegeometrie 1089V/6144I built_tick21. Erstes echtes Shared-Pair begin 00:42:10.482765 UTC 18186/18185 UMin/UMax, frontiers2/2; atomar published 00:42:11.079162 `actual_witness=true`, lokaler tatsächlicher fertiger Mesh built_tick547, 62 Originalrefinements, 9637V/41889I. Zwei beide ursprüngliche Chunk18186/18185-Retry-Zeilen actual recovered; zweite Pair begin 00:42:12.272147 frontiers3/3, published 00:42:13.939425 `actual_witness=true`, lokaler fertiger Mesh built_tick802, 116 refinements, 17242V/75003I. Beide Male 30 stabile tatsächliche Recovery-Frames, lokales pending=false und realer Pair=true. Drei andere Dirty-Chunks zu Ende noch ausstehend; kein gesamter Planet oder anderer LOD/Koop abgenommen.

Reine Bewegung während tatsächlich ausstehendem Schnee nach erster Quittung: fünf echte zugelassene Bewegungseingaben, 0.20m angeboten, **0.2009007657m** tatsächliche kumulative Bewegung, Look **0.05804894757 rad**, jede der fünf Messungen echte Kamera und Layer=true/pending=true; kanonischer Source1/49.998m², Balance und echte WorldTime unverändert, missing_clock0. Keine falsche Freigabe anderer Aktionen. 152 Pending-Motion-Frames, fünf gezielt angebotene/überprüfte Eingaben, keine Dauerbewegungs- oder FPS-Freigabe extrapolieren. Gesamt **534 echte Gameplayframes, 0 blank**, 808 Proof-Frames, 308 strikte Physical-Wait-Frames (separater reiner Bewegungsweg nicht dadurch negiert), Scope `pass=true`, normaler nativer Exit0 ohne externen Abbruch, 12.770s gesamte Probe. Sechs 1280×800 Screenshots6/6 inkl final_saved. Tatsächliches Finale visuell geprüft: freiliegender grüner Boden hinter dem Geländer, zusammenhängende opake runde Kante ohne auffällige Dreieckslöcher/Weißbild; Final PNG SHA256 `d951d1d4f7bcccd9e721fb2d02feb8a81f10ed8cdf112230fec1c022f91df988`. Beleg `E353-plasma-seam-1c67b8dc-native.log` und privater Lauf oben. Nicht behauptet: dauerhafte Freigabe bei allen Chunk-/LOD-Wechseln, gesamter Planet, weitere Tool-/Save-/Koop-/Audio-/Performance-Abnahme. Adaptiver Modus nur explizite verifizierte lokale Testkonfiguration, Standard anderer Routen unverändert. Zwei echte Schüsse und begrenzte Bewegung ohne Weißbild sind dagegen konkret nachgewiesen.

Separater normaler screenshotfreier Bewegungs-Präfix nach Plasmareparatur (gleiche gepinnte EXE1c67b8dc, adaptive-grid-8; kein Chrome/Trace-Feature): tatsächlicher Arm477/Cutoff1233, 756 lückenlose Play-App-Intervalle 478–1233, 1280×800 fokussiert AutoNoVsync, 10.0049853s, Mittel75.56 App-FPS (keine Display-/GPU-FPS), p50 12.543/p95 14.463/p99 28.405/max120.519ms, 4 >50ms und 2 >100ms. 21.350m Weg/17.850m netto,694 Bewegungsofferten/1 initial blockiert, 12 Road-Key-Wechsel, 0 Gate-Wechsel/0 inaktive Weltframes, kein manueller Eingriff, tatsächlicher normaler Exit0. Keine vollständige Route-/Bildfreigabe. Rohdaten `road-walk-1c67b8dc-medium-trace-20270101-014757027/frames.csv` SHA256 `9ac56b18e0e5d9ccb7e5c8a3b91fac2c43a1bfc1c7e9304cffc9cf19e87d62c6`, Aggregate `E353-post-plasma-walk-1c67b8dc-native.log`. Auswertung direkt anhand echter Arm-/Cutoff-Zeilen und CSV-Intervalle; strikter vorhandener Archivparser verweigert wegen fehlendem `walk-launch.json` (keine nachträglich erfundene Startdatei). Vergleich normale ältere3959 p95 13.989/p99 28.115/max87.581: keine allgemein nachgewiesene FPS-Beschleunigung; verbliebene Tail-CPU-Spitzen separat offen.

Interaktiver reproduzierbarer Start des tatsächlich geprüften Stands: `tools/world_design/fleet/launch.py` mit `--generation-v2 --station-qa --station-final-art-preview --adaptive-snow --budget500k --detach --launch`, Medium und exakter 1c67b8dc Build-/SHA-Pin oben, echter geprüfter Asset-Stage. Neuer expliziter Modus 36/36 Launcher-Tests, tatsächlicher Preflight Exit0 mit `adaptive_snow=true`, `FOREST_SNOW_INTERIOR=adaptive-grid-8`; keine unaufgeforderte native Benutzerinstanz gestartet. Kein Release-Default anderer Routen, kein Ersatz der echten weiteren E250-Prüfungen.
