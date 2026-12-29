# E265 – Native echte Cozy-HUD-/Kartenanbindung

**Quellstand, nicht ausgeführt.** Kein Build, keine Tests, keine GPU, keine
zusätzlich erstellte Welt, kein geänderter normaler Produktstart. Nur im
bereits expliziten `FOREST_FIELDBOOK=1`-Entwicklungspfad.

## Anschluss

- `examples/forest_planet_global_play.rs` installiert auf dem Feldbuchpfad
  kein altes Text-HUD-Update. `examples/support/forest_fieldbook_session.rs`
  verbirgt dort Textpanel und primitive Raw-Crosshair vollständig. Der
  vorhandene `GlobalCamera` bleibt der einzige UI-/Spielkamera-Owner.
- `examples/support/forest_session_interface.rs` installiert den bereits
  vorhandenen und separat technisch geprüften `FieldHudPlugin` einmal nach
  den bestehenden Lunex-Plugins. `FieldHudContentSet` ermöglicht lediglich,
  den aktuellen Read vor dem unveränderten HUD-Presentation-Chain zu setzen.
  Kein zweiter Shader-, Layout-, Shop-, Geld-, Eingabe- oder Story-Owner.
- `GlobalHudRead` erhält echten bestätigten E249-`SessionHud`, kanonisches
  Frost-Surface, Authority-Economy, echten E248-Story-HUD/Heimatabstand und
  tatsächlich bestätigte Körperposition. Der Scanner zeigt das echte
  Frost-Sample unter dem bestätigten Fuß (kein erfundenes Aim). Reticle nur
  bei echtem Cursorfang und Fensterfokus. Kein Gast-Wallet, keine behauptete
  Gast-Tool-Eigentümerschaft oder Gast-Story; vorhandene bestätigte Gast-Fläche
  wird als Notice gezeigt, fehlende Daten bleiben leer.
- Aktives Feldbuch, Kartenmodal, Ausgabe-Ladevorgang, unbestätigte Pose,
  nicht bereite Szene/Schnee oder Authority-Fault verbergen HUD. Vor dem
  Native-Tick wird das aktuelle präsentierte Frontiersignal gelesen; nach
  dessen einzigem Receipt-/Bewegungs-Tick sowie Schnee-/Book-Sync werden die
  tatsächlichen neuen Werte veröffentlicht. Rebase allein erzeugt keine
  Geld-/Frost-Mutation. Bei Session-Clear wird der HUD-Snapshot gelöscht.
- HUD logical viewport folgt dem echten Fenster; reduzierte Bewegung aus
  `FieldState.quiet` wie die native Wasseroptik.

## Karte, einmaliger Controller, echtes Modal

- Beim akzeptierten Solo-/Host-Start wird der vorhandene `GlobalMapAdapter`
  genau einmal aus dem exakt validierten StorySettings, derselben
  kanonischen FrostSurface und demselben Layout erstellt (Probe-Side 17).
  `GlobalMapUi::spawn` installiert einmal die getestete echte UI-Textur und
  Icons; `GlobalMapController` bleibt einziger Offen-/Capture-/Heat-Rearm-
  Vermittlungspfad. Gast ohne veröffentlichte validierte Story bleibt bei
  M sicher geschlossen; keine Default-Story oder Map-Wallet.
- Zentraler Input vor dem nativen Dispatcher nach InputSystems und
  Feldbuch-Intents liest die echten M/Esc-Flanken und echten gehaltenen
  Maustaster. Controller-Konsum entfernt ausschließlich die tatsächlich
  konsumierte Just-Pressed-Flanke, bevor das vorhandene Feldbuch-Escape sie
  sieht. Native Mouse-Capture und Werkbank-B werden im Kartenmodal blockiert.
- Öffnen/offen/schließen sperrt lokale Bewegung/Wärme/Shop-Aktionen mittels
  `MapControlDecision::filter_runtime_input`; Heat-Rearm erfordert echtes
  Loslassen nach der Karte. M/Esc schließen, die Karte konsumiert Escape
  statt zusätzlich Pause zu öffnen. Nur ausdrücklich geschlossen und noch
  fokussiert wird vorherige Cursor-Capture wiederhergestellt; Fehler,
  Fokusverlust, Session-Clear und fehlender Read schließen ohne Auto-Fang.
  Das Controller-Ergebnis setzt nicht den globalen Simulation-Pause-Schalter:
  lokale Kartenbedienung unterbricht die tatsächliche Host-Replikation nicht.
- `GlobalMapUi` bleibt 4-Hz-Limiter für die bestehende echte Map-Projektion;
  kein neues Raster beim geschlossenen Modal, kein globaler Frost-Scan im
  HUD. Bounded Map/Texture-Assets und Fonts aus bisheriger Staging-Closure.

## Noch offen

- Kein nativer Bild-/Eingabe-/GPU- oder Mehrspieler-Nachweis in dieser Runde.
  Gemeinsamer späterer Test: Solo/Host, M/Esc/B, gehaltene Maustaste vor/nach
  Overlay, Fokusverlust, fehlende Gast-Story, erfolgreiche/fehlende Icons,
  Pause/Leave/Continue, Scan/HUD echte positive Fläche, 720p/Ultrawide,
  Controller und tatsächliche zwei-PC-Gast-Publikation.
- Guest-Story-Wire, Mikro-/Gameplay-Pings, ausgebaute Setting-Lokalisierung,
  Fahrzeug-/Forschung-/Wetter-/Audioadapter und produktiver normaler Start
  bleiben separate echte Integrationsgates. Der vorhandene direkte Session-
  Entwicklungsweg und historische Fleet-/Proof-Routen sind nicht umgebaut.
- Vorhandene separate CPU-Nachweise in E265-full-cozy-hud-native.md,
  E265-global-map-controller.md und E265-global-map-ui.md wiederverwenden;
  sie belegen die Bausteine, nicht diese neue zentrale native Einbindung.
