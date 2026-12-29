# E249 – tatsächliche entfernte kanonische Dorfstütze und Host-Peer-Bewegungsgrenze

**Quellstand, noch nicht in die zentrale Native-Hostroute aktiviert. Keine Builds, CPU-/GPU-/Native-Tests, keine Migration.** Aufbauend auf der realen früheren E249-CPU-Dorfstütze (Seed 42/95, [existierende Belege](E249-global-peer-support.md)). Die neue Quellenarbeit erhält die historischen Tests; neu geschriebene Regressionen sind nicht ausgeführt. Alte Save-, Layout-/Gebäude-Rezeptbytes, originale Häuser, Native-Welt-/Renderer-, Host-/Guest-Transport- und Heat-/Mark-Owner bleiben unverändert.

Bisher war `GlobalPeerSupport` bereits die tatsächlich gleiche kanonische Dorfgeometrie (`place_village` + `WorldSupport::load_for_layout` + reale, stabile `SupportedBuilding`-Rahmen/Treppen/Tür-/Boden-Support). Sie wurde jedoch nur in einem CPU-Beispiel benutzt. Der normale Native-Controls-Pfad führt den entfernten Peer zuvor durch die Host-lokale Stütze, und die vorhandene native >10m-Nahregionsperre verhindert damit falsches Fernspiel. Wir ersetzen keine Originalgeometrie und lockern diese Sperre hier nicht.

## Neue enge tatsächliche Schnittstellen

- `GlobalPeerMovement` besitzt jetzt ein privates ephemeres Source-Token der **einen wirklichen** Movement-Autorität (nicht Teil von WorldIdentity, Save, Netz oder Gameplay-State). Eine zweite unabhängig erzeugte gleiche-Profil-Bewegungsinstanz kann nicht dieselbe Source vortäuschen. `support_read(binding)` liefert tatsächlich aktuelle PeerPoseSnapshot/Binding, echten Host-Owner-Tick (auch beim neutralen 0-dt-Poll), realen valid_pose-Status und den vorhandenen tatsächlich bestätigten trockenen Grounded-Checkpoint. Keine neue Pose/Kollisionsberechnung oder clientseitig gelieferte Position. `support_checkpoint_for_reconnect(new_binding)` liest den tatsächlichen retained Grounded-Checkpoint der früheren echten Session, nicht den letzten möglicherweise blockierten, nassen oder ungeprüft grounded aussehenden Snapshot.
- `GlobalPeerSupport::new_bound(world,Arc<ForestTerrain>,Arc<ForestLayout>,policy,&movement)` bindet exakt die tatsächlichen gemeinsamen Terrain/Layout-Arcs, die autoritative Movement-Quelle und Welt, vor aktiven Peers. `matches_actual_source` fordert die konkrete gemeinsame Terrain/Layout-Instanz und Source, nicht nur gleichen Seed oder rekonstruierte Daten. Die alten `new/prepare_connect/refresh`-Fixture-Schnittstellen bleiben, binden beim ersten tatsächlichen validierten Read dieselbe echte Movement-Quelle. Native muss den neuen ausdrücklich gebundenen Pfad verwenden.
- `prepare_authenticated_connect` prüft tatsächliche Source, Welt, Terrain/Layout und known/actual Sessionfront, lädt vor tatsächlichem `GlobalPeerMovement::connect` sowohl den echten Host-Fallback als auch den ggf. tatsächlichen retained Grounded-Checkpoint. `finish_connect` nur mit tatsächlicher frisch akzeptierter, validierter Grounded-Pose desselben Binding und ohne zwischenzeitlich simulierte/angenommene Bewegung; unvorbereitete Position/Dorf, falsche Quelle oder Session verweigert. Bei Connect-Fehler `cancel_connect`; bei einer unerwartet fehlgeschlagenen Finalisierung muss der zukünftige Caller aktuelle Session/Bewegung fail-closed stoppen, nicht auf bare Earth ausweichen. `disconnect_authenticated` erhält vor eigener tatsächlicher Disconnect-Operation den aktuellen echten retained Checkpoint und eviktiert nur unreferenzierte Originaldörfer desselben Binding. Keine neue persistierte Position, kein geratener Ersatzpunkt.
- `refresh` liest pro tatsächlichem authentifizierten Peer den vollständigen Owner-Snapshot und retained Checkpoint. Monotone Owner-/Sim-/Ingress-Front, exakte Bindings und matching Source, keine teilweise Join-Liste. `support_for` verweigert bei stale Owner-Tick/aktueller Pose-/Receipt-Front-Änderung, invalid_pose oder außerhalb der zertifizierten Richtung/Coverage (auch wenn die tatsächliche Pose nach einem Null-dt-Ownerpoll numerisch unverändert blieb). Das ist weiterhin **Stütz- und Kollisionsquelle**, kein optischer Receiver.
- `simulate_verified_frame` ist die spätere eine wirkliche Host-Peer-Tick-Grenze. Prüft zuerst echte monotone Host-Zeit und die von `GlobalPeerMovement` real verwendeten eingefrorenen maximalen trockenen und Schwimmgeschwindigkeiten × tatsächlich begrenztes Dt (Body-Space-Winkel = zurückgelegte Meter / festem Radius), kleine Coverage-Numerikreserve. Überschreitung verweigert vor einem Movement-Commit, auch bei ungünstig späterem Input. Reale aktuelle Originaldorfunion vor dem echten Tick, pro Binding tatsächliche aktuelle From-/To-Richtungen und Bodyhöhe innerhalb bestätigter Coverage; einzelne Ground-/Gravity-/Stationary-Endpoint-Checks weiterhin dieselben ursprünglichen Geometriefunktionen. Der zusätzliche Native-Observer muss seinerseits reale Baum-/Körper-/bezahlte Geometrie prüfen; eine unbekannte Quelle ist ein `Err`, nicht ein ausgedachter Wall-Hit oder leere Szene. Der neue `GlobalPeerMovement::tick_with_sweep_checked` sammelt einen solchen Coveragefehler innerhalb der vorhandenen staged Bewegung und verweigert **vor** Übernahme von Peer-States und Owner-Tick. Die bisherige Bool-Obstacle-Schnittstelle delegiert mit `Ok` und bleibt semantisch unverändert.
- Nach dem tatsächlichen erfolgreichen Tick sofort dieselbe Originalunion anhand tatsächlich akzeptierter neuer Snapshots refreshen; ein Fehlschlag ist eine wirkliche Blockade weiterer Simulation/Publikation, nie alte leere Coverage weiternutzen. Original-Geometrie-Ladevorgänge nur bei realen Residency-Änderungen; vorhandene Hartgrenzen und Hysterese, höchstens 128 tatsächlich verifizierte Dorfanker aus dem ausgewählten Layout, keine Weltmesh-/Autoritätskopie, keine neue Kamera oder Rasterdurchläufe. Mehrere Peers können dieselbe Dorfstütze gemeinsam nutzen; keine zweite Darstellung.

Der nächste zentrale Schritt muss die tatsächlichen Arcs in `NativeSessionPlay::from_pair`, den bestehenden `GlobalSessionControls`-Host-Peer-Tick und die vorhandenen authentifizierten Connect/Disconnect-Events ausschließlich über diese gebundene Quelle anbinden. Vor dem Entfernen der bestehenden Fernsperre separat den realen Original-HD-Baum-/Actor-/Homebase-/ggf. paid-Obstacle-Nachweis für jeden Peer inklusive Join/Fallback/retained Ground, tatsächliche dynamische Original-Sichtszene und sicherer aktuelle Pose-/Quellen-/Markfront für Heat fertigstellen. Der neue statische Original-Natur-Hüllgrenzenindex [E249-peer-open-ground](E249-peer-open-ground.md) ist eine Vorbereitung, ausdrücklich noch keine Fernwärmeautorität. Entfernte ObjectFrost-/Ground-/Configured-Pulse bleiben ohne vollständigen aktuellen positiven optischen Nachweis gesperrt. Kein `SceneContactQuery`-Missing-as-Clear oder Dummykontakt, kein zweiter Frost/Wallet, keine Konvertierung alter Wege.

## Neu geschriebene, nicht ausgeführte Regressionen

Die bisherigen tatsächlichen Seed42/95-Fernhaus-/Portal-/Treppen-, Retained-Checkpoint- und falsche Profile-/Capacity-Prüfungen im `forest_global_peer_support_cpu` bleiben. Neue Fälle: echte Quelle lehnt einen unabhängig gleichprofilierten Movement-Owner und eine separat rekonstruierte Terraininstanz ab; tatsächlicher unbestätigter Sweep-Callback führt ohne Commit/Owner-Tick/Poseänderung zu Err; gültige lokale Physik über neue Framegrenze; stale Query nach 0-dt-Ownerpoll (trotz gleicher Pose) verweigert; tatsächliche Disconnect/Rejoin-Checkpointbindung; über der bestätigten Coverage liegende eingefrorene Maximalbewegung vor Tick abgewiesen. Keine eigenen Cargo-/GPU-/CPU-Testläufe. Reale zwei-PC-Original-Portal-/Tree-/Spawn-/Jog-/Frost-/Save-/Rejoin-/Netz- und Profilabnahme erst mit zentraler tatsächlicher Integration.

## Explizite HD-Host-Bindung (Quellstand)

Die Controls halten in der ausgewählten originalen HD-Host-Rolle genau eine
vorhandene `GlobalPeerMovement` und deren explizit gebundene
`GlobalPeerSupport`. Keine zusätzliche Bewegung, Frostfläche, Weltuhr,
Wallet oder Netzwerk-Poll. Vor der ersten Host-Aktivierung/Ticketübergabe
verlangt `bind_hd_peer_support` den **gleichen aktuellen tatsächlichen
nativen Aktivierungszeugen**, gewählten, bereits real geprüften
`NormalHomebasePlan`, dieselben Terrain/Layout-Arcs, die vorhandene lokale
Stütze und den tatsächlich geprüften separaten Spawn. Der vorherige
Bridge-Lifetime-/Quellfrontier muss bei Release noch identisch sein.
Die lokale originale Basis und die kanonische Dorfstütze werden aus genau
diesem eingefrorenen Plan in der gebundenen Peer-Union verwendet; vor
der Host-Freigabe wird derselbe tatsächliche Spawn bereits gegen die
kanonische Original-Basis und den relevanten Dorf-Support geprüft.
Kein flacher Ersatzspawn und keine Übernahme beweglicher Solo-Türen oder
bezahlter Stationen in dieses Netzwerkprofil.

`tick_scene_with_verified_peer_support` ist der einzige ausgewählte
HD-Host-Controls-Einstieg. Die aktuelle echte Szene muss die getrennten
Sweep- und Erst-/Wiederverbindungsabfragen liefern. Vor jeder tatsächlichen
Peer-Bewegung wird die vorhandene union refresh/coverage-Transaktion
verwendet; Unknown ist ein Fehler, kein geometrisches Clear. Der bisherige
maximale Abstand von 10 m wird nicht erweitert: vor der Bewegung bleibt
ein zu weit entfernter Peer pausiert, jeder Kandidat muss in derselben
Nahszene bleiben. Jeder tatsächliche Peer-Kandidat verlangt an beiden
Endpunkten dieselbe Bodenhöhe und denselben Strukturblocker wie der
aktuelle lokale Original-Support; die lokale Host-Bewegung wird danach
auch gegen den wirklich neu bestätigten Peer-Abstand begrenzt. Ein
Neuspawn muss innerhalb der Nahregion sowohl vor
als auch nach der eigenen Host-Bewegung liegen. Vor jedem tatsächlichen
Spawn/Retained-Checkpoint wird dessen Bodenhöhe und Freiraum gegen
die aktuelle originale lokale Stütze gegengeprüft. Ein bekannter außerhalb
der Nahregion liegender Kandidat darf einem anderen unabhängig geprüften
Fallback weichen. Ein unbekannter Szenezeuge bricht die Verbindungsaufnahme
vor ihrer Veröffentlichung ab. Der tatsächliche stehende Ziel-/Augenbeweis
liest nach der Bewegung die gebundene Union und verlangt weiterhin
Übereinstimmung mit der aktuellen lokalen Nahszene.

Der bestehende `HostFrameResult` verarbeitet weiterhin genau eine geordnete
authentifizierte Ereignisfolge. Die neue Lifecycle-Route führt für
`Connected` prepare / tatsächliches connect / finish aus und rollt
fehlgeschlagene Aufnahme mit cancel zurück; `Disconnected` verwendet vorher
den echten letzten gültigen trockenen Movement-Checkpoint. Nach demselben
Poll muss der tatsächlich gehaltene Movement-Binding-Stand mit dem
authentifizierten Socket-Binding übereinstimmen. Reale Fehler sperren weitere
Controls-Frames und deren Checkpoints; eine teilweise bereits angenommene,
aber nicht verifizierte Bewegung wird nicht veröffentlicht. Legacy-Controls,
alte Tests und alte Spielstände behalten ihre bisherigen Pfade und Formate.

Die Native-Anbindung muss im tatsächlichen ausgewählten HD-Start/Dispatch
den aktuellen originalen Modell-/Support-Zeugen, die geprüfte vorbereitete
Arena sowie reale aktuelle Baum-/Körperabfragen passend zur tatsächlich
simulierten Bindung liefern. Diese Quelle ist eine vorbereitete
Kontrollintegration, **kein** Nachweis für eine funktionierende
Netzwerk-Aktivierung oder unabhängige Fernsicht. Insbesondere keine
Fernwärmefreigabe, keine „fehlende Szene = freier Strahl“ und keine
Spielstandsmigration. Alle echten Native-/Zwei-Rechner-/Rejoin-/Bild- und
Leistungsnachweise bleiben bei E250/Kernteam; für diesen Quellschritt
wurden keine Tests, Kompilationen oder Native-Läufe ausgeführt.
