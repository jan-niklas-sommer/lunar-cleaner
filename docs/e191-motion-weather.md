# E191 – produktive Schneeabdrücke und nicht belegtes Wetter

## E178: ein lokaler Produktionsadapter

`src/surface_tracks.rs`, `SurfaceTrackPlugin`, durch Hauptagenten **einmal**
nach der existierenden World-/Session-/Bevy-Registrierung einbinden. Verwendet
unverändert Studio `TrackPool`, `TrackCursor`, `MarkStyle`, `material`.
Keine neue Kamera, Terrainmaske, simulierte Bewegung, Netzwerk-/Save-Daten,
Ledgerbuchung oder zusätzliche physische Kollision. E87-Verwehungswolken sind
kurze sekundäre Partikel und keine zweite dauerhaft gezeichnete Spur.

- Fußkontakt ausschließlich neuer tatsächlicher replizierter `MotionState.step_seq`
  bei durchgehend am Boden, unbesetzt, ohne Jump-/Land-Wechsel. Seitenwechsel des
  Stiefelmusters aus der bestätigten Schrittparität und tatsächlichem Fußpunkt
  (±9 cm seitlicher sichtbarer Schrittansatz; **kein** gemessener IK-Sohlenanker).
  Keine Rekonstruktion übersprungener/koaleszierter Zwischenpositionen. Kein
  Stempeln pro Renderbild, beim Sitzen, Springen, Jetpack, auf Plattformen.
- E109 `confirmed_treads` nutzt dieselbe vorhandene starre Rad-/Aufstandsebene,
  tatsächliche Tiefen-/Wasserabfrage, gemessene GLB-Reifenbreiten und Lenkwinkel.
  Keine Spur bei Flug, Schweben, Wasser, abgelöster Mitte oder Einsinken; Cessna
  nur bei tatsächlich vollständig gestütztem Rollzustand. `last_pos` bestätigt
  Folgetick-Kontinuität; bei koalesziertem Gaststand kein erfundener Zwischenpfad.
  Bewegte Räder im Nahbereich prüfen **ganzen** Kontaktpfad im halben 2,5-cm-
  Raster und jede reale Studio-Stempelvertex/Innenprobe, nicht nur Endpunkte.
  Ein konservativer fehlender Stempel ist besser als optisches Überbrücken eines
  offenen Grabens. Gewählte Musterausprägung ist lokal nur Darstellung.
- Nur tatsächlich exponiertes Material `Snow`, echte verbleibende Schicht +
  Relief als Höhenstütze, lokale Oberflächennormale aus realen benachbarten
  Außenhöhen. Kein künstlicher Schnee auf normalem Eis/freiem Boden oder Wasser.
  Nur in aktuell vorhandenem sichtbarem Detailfeld; stabiles Feld-ID-Support-
  Token stammt aus dem PlanetGrid/authoritativem DepthSample. E101 absolute
  `paid_mm_cells` pro betroffenen Feld und tatsächliche Receipt-Sequenz dienen
  als konservatives Änderungsmerkmal in Host/Gast. Jeder betroffene Stempel
  (auch mehrfeldübergreifend) wird verworfen; keine konkurrierende Entnahme
  von Render-, Regrowth- oder Netzwerk-Dirty-Queues. Bei Unload, Snapshot-
  Epoch-/Rundenwechsel und entferntem Bereich ebenfalls lokale Löschung.
- Cursoremmission auf höchstens vier nächstliegende Fahrzeuge und 65 m lokale
  Sichtnähe, Ring exakt 384 Stempel, eine dynamische Mesh-Asset-ID/Entity,
  cap 128 beobachtete Feld-IDs. Floating-Origin: gemeinsam rebased Stempel,
  Wheel-Cursor und Poolanker bei 80 m lokalem Abstand; `AbsolutePosition`
  wird vom bestehenden WorldOrigin gerendert. Keine Spur-Entity-Sammlung.

Root-Integration/Review: `mod surface_tracks;` und
`SurfaceTrackPlugin`. `SurfaceTrackStats` liefert `pool` (aktiv/accepted/
invalidated/overwritten/Slotcap/CPU-Bytes) sowie tatsächliche `foot_marks` und
`tire_marks`; durch die vorhandene native Review-Szene protokollieren,
kein zweites Renderer-/Debug-UI. Regressionstest
`actual_snow_mark_discarded_on_authoritative_field_melt_and_no_mass_from_mark`
verwendet echtes generiertes Schnee-/Reliefprofil und prüft tatsächliche
E97-Abtragung, optische Erzeugung ohne Mengen-/Walletänderung und das
anschließende Entfernen. Native Gang/Sprint/Rad/Graben/Flug/Host-Gast-Rejoin,
Schmelze und Performance bleiben vor endgültiger E191-Abnahme zu prüfen.

## E176: ausdrücklich nicht aktiviert

Der bestätigte E190-Stand `4340938` enthält **keine produktive E127-
Wetterautorität**: `tickets/E127.md` offen, `src/planet/weather.rs` existiert
nicht; UI-Wetterstatussymbole und Studio-Demos sind keine Wetterzustände.
E126-Weltzeit und E127-Wetterzonen bleiben ausschließlich beim Kernteam.
`src/studio_weather_adapter.rs::presentation` ist ein reiner, read-only
Konverter für eine künftig ausdrücklich gelieferte echte E127-Probe plus
vorhandene Kamera und lokale Grafik-/Motion-/Blitzoptionen. Kein Resource,
Weltclock, Fake-Schneesturm, Zufallsblitz, unangemessene Niederschlagsmasse
oder zusätzliche Sky-/Licht-/Fog-Hoheit. Bei fehlender oder ungültiger
Autorität/Kamera Rückgabe `None`; daher bleibt `StudioInputs.weather=None`
im laufenden Spiel und Studio deaktiviert den Wetterpfad selbst. Keine
Wetterlayer-/Kamera-/Fog-Aktivierung bis E127 existiert und echte Daten liefert.
Der Konverter bildet dann lokale Low/High/Off-Obergrenzen, Innenraum und
Blitzreduktion ab. Über E127 später echte Host/Gast-Landungs-/Frontprobe und
E180-Wind/Storm-Zugriff verbinden. Keine E191-Sturmabnahme aus Studio-Probe
oder Unit-Contract-Test vortäuschen.

**Status dieser Adapter:** Implementierung und vorbereitete Tests, keine
Cargo-/GPU-Abnahme in diesem Feature-Worktree. Hauptagent integriert und
prüft mit exaktem nativen Build. E191 bleibt offen bis alle Verbindungen
und tatsächlichen Qualitätsnachweise abgeschlossen sind.

### Native E178-Review-Fall `tracks:native`

Der Hauptagent kann den neuen Fall ohne eigenen Review-Dispatcher starten;
`SurfaceTrackPlugin` installiert die isolierte Prüfszene ausschließlich bei
`EISPLANET_REVIEW_CASE=tracks:native`, `EISPLANET_REVIEW_FRAMES=6000`,
frischem `EISPLANET_REVIEW_PNG` (`view.png`), 1280×720 und explizitem
`--solo --volume`. Neue isolierte APPDATA/LOCALAPPDATA verwenden,
kein zweites laufendes Eisplanet. Der normale Benutzerspielstand bleibt
unangetastet. 75-s reale Fixture-Zeitgrenze und sinnvoll überprüfbare
Fehlermeldungen, kein Fake-Bild oder durchgespielter Stand ohne Messwerte.

1. Seed42, echtes breites Schneefeld aus E97/Relief/Materialabfrage suchen,
   tatsächliche E109-Parkstützung prüfen; abseits der Messroute ausschließlich
   echte verbuchte beschleunigte Finanzierung für Katalogfahrzeug und
   Werkzeug. Einmalige Test-Ortssetzung auf der realen Oberfläche.
2. Tatsächlicher `Outbox::Walk`, danach tatsächlicher Sprint (`motion.sprinting`)
   und tatsächlicher Sprung (`Outbox::Jump`) mit realer Luftbewegung; die
   Produktionsspurstatistik muss echte Footmarks liefern und während der
   Luftphase unverändert bleiben. Unveränderte passive Volumen-/Ertragsbilanz.
   `view-walk.png` ist eine auf dem bestehenden lokalen Freiflug-View
   aufgenommene reale Übersicht nach den bestätigten Schritten, keine
   Teleport-/Animationssimulation der Bewegung.
3. Echter Katalogkauf G-Klasse, echter Einstieg, Renderer-/Modellwartezeit,
   reale gebogene Fahrt über `Outbox::Drive`, echte Bremsung. Mindestens acht
   zusätzliche Produktions-Reifenstempel, >3 m tatsächlicher Fahrweg,
   tatsächlich veränderte Fahrzeugrichtung und bewegte native
   `view-drive-active.png`; `view-drive.png` ist nach dem Stopp eine reale
   Übersicht der bestehenden Welt. Tatsächlicher Ausstieg.
4. Echter Kauf Sturmfeuerzeug, real zu einem nahen vorhandenen tatsächlichen
   Spurenmittelpunkt laufen, identische lokale Kamera vor/nach tatsächlichem
   Abtrag: `view-melt-before.png` und `view.png`. Normale autoritative
   `Outbox::UseTool`-Aktion, positive bestätigte Snow-Menge aus TickVolume
   von wirklichem lokalem Spieler, danach aktive Spuren deutlich weniger und
   `invalidated` tatsächlich höher. Nach Loslassen echter Abtrag und keine
   erfundene Buchung durch Präsentation; tatsächliche Katalogpreise wurden
   beim passiven Lauf/Fahrzeugkauf gegen den vorbereiteten Ledger geprüft.
5. Logs `E178_NATIVE_WALK`, `_SPRINT`, `_JUMP`, `_DRIVE`, `_MELT` und
   `_COMPLETE` enthalten tatsächliche Wegstrecken, Schritt-/Reifenstatistik,
   Luftphase, bestätigte Materialmenge, Invalidierungen und Kapazitätsgrenze.
   Alle fünf PNGs direkt ansehen; ein erzeugtes Bild/Stats sind kein
   garantierter Sichtnachweis. Ein reproduzierbarer Blocker beendet den
   Lauf ausdrücklich als `_FAILED` und wird anschließend ursächlich behoben.

Diese zusätzliche Fixture ist **lokaler Solo-Nachweis**, kein Host/Gast-
oder echter Zwei-Rechner-Nachweis. Letzterer kann auf einem nachgewiesenen
bewegten Koop-Schneefeld dieselbe Produktionsstatistik und tatsächlichen
Stempeln vor/nach Snapshot-Wechsel prüfen; nicht aus Solo-Probe ableiten.
