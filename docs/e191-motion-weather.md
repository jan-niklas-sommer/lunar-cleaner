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
