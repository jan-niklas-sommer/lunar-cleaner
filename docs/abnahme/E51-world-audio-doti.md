# E51 – Schritte/Sprünge, Roboter und echte Versorgung

Scope: `src/audio/world.rs`, Basis `4c59cee`, keine Bewegungs-, Terrain-, Wärme-, Inventar-, Balancing-, Netzwerk- oder Materialbearbeitung. Kein neuer Soundtreiber, keine Musik, keine neuen Fremdassets. Bisherige E63–E68 Antriebsschicht, E87 realer Fahrtwind und E180/E191 leises aktuelles Umgebungsbett gehören weiterhin ihren tatsächlichen Eigentümern; eine zweite permanente `wind.wav`-Schleife wäre eine unnötige Doppelung.

## Konkrete vorherige Probleme und produktive Lösung

- Autoritative `player/locomotion.rs` zählt tatsächliche zurückgelegte Bodenstrecke; `player/jump.rs` bestätigt physische Kontaktflanke und Aufprallgeschwindigkeit. Früher wertete `world.rs` jeden veränderten Zähler (auch rückwärts/Packetwiederholung) aus, akzeptierte mögliche unbestätigte lokale `AudioEvent`-Doppelungen, ließ Sitz-/Einstiegssituationen ohne echte Grenze zu. Der Audio-Consumer akzeptiert jetzt monotone wrap-sichere Zähler; erster Blick, tatsächlicher Rejoin, Sitzungsepochen-, Sitz- und Freikamerawechsel sind Baselines. Ein echtes Landegeräusch hat Vorrang vor coalesced Walk-/Jump-Cues im selben Paket, Lautheit und Pitch stammen aus realer bestätigter Landegeschwindigkeit. Wiederholte bzw. ältere Pakete und bloßes `grounded=true` sind nicht neue Geräusche. Bei zusammengefassten Netzwerkereignissen maximal ein aktuelles Kontaktsignal pro Spieler, keine nachgeholte Maschinengewehr-Serie. Der bestehende reale E110-Volumenmaterial-/Deck-Support-Pfad und die historische Eis-/Bodenstufe werden wiederverwendet; kein zweiter Terrain-Query. `AudioEvent::Step/Jump/Land` hat gegenwärtig keinen produktiven Erzeuger (`git grep` fand nur den alten Consumer). Nicht bestätigte/veraltete Motion-Hints werden verworfen, UI-Events bleiben erhalten.
- Zugewiesene aber feststeckende Roboter hatten bisher permanent Motorsound. Jetzt tatsächliche tangentiale Pose gegen letzten sinnvollen Anker: 5 mm minimale Distanz, 240 ms reine Audio-Hold-Zeit über die vorhandenen bestätigten Render-/Netzsamples hinweg. Radiale Boden-Nachsetzung erzeugt keinen Motor, erste Sicht/Zielwechsel baseline, Rückruf und Ende der tatsächlichen Bewegung nehmen Loop aus dem aktiven Satz; echter `working`-Status bleibt unabhängig. Keine Route, Rechnung oder Bewegung aus Audio abgeleitet. Lokale absolute Quellposition und vorhandenes Small-/Large-Sample; tatsächliches Arbeitsgerät zusätzlich nur bei `working=true`.
- Fahrzeug-Arbeitsschleife nur beim realen Worker-Typ und bestätigtem besetztem Fahrersitz (`Players.connected && vehicle==id`) bzw. echter `Helpers.assigned`-Zuweisung. Kein verwaister Effekt von altem besetztem Sitz oder zurückgerufenem Helfer. Der Fahrzeugantrieb selbst bleibt ausschließlich im vorhandenen `vehicle_mix`.
- Tanken und Laden sind ausschließlich `MachineSupply.transferred` des bestätigten letzten Hostticks, numerisch endlich und positiv; Gas nur für tatsächliche entsprechende Maschinen, Charge für tatsächliches Energiemodell. Automatisches reales Nachfüllen unbesetzter stationärer Maschine bleibt ausdrücklich hörbar; kein Signal wegen gedrückter Taste, Leerlauf oder Nähe zur Station. Bei 0, fehlender Zuteilung, ungültigem Betrag oder fehlender Maschine expliziter Stop. Im Solo-Pausemodus steht die Simulation tatsächlich (im Hostmodus nicht), ebenso wird ein getrennter/noch nicht bereiter Gast nicht aus seinen nur visuell beibehaltenen Ständen weiter vertont. Eine 750-ms Audio-Lease auf echte monoton bestätigte Gast-Volumenticks verhindert dauerhafte alte Versorgung/Arbeit bei ausbleibender Datenbestätigung. Bei stillem Host bleiben die Spieler-Cursor erhalten, sodass nach Idle der erste neue echte Distanzimpuls nicht verschluckt wird. Alte Quellen werden bei Rundengrenze, Epochwechsel und tatsächlichem Ende gelöst; Mixer behält seine bestehenden Fades, Phase, Stimmenbudgets und Entfernungshorizonte.
- Außenquellen erhalten reale absolute f64-Position; keine neue Raumklangrechnung oder zweite Stimme. Bestehende Mixer-Horizont- und Pooltests (E118/E119) gelten weiter. Das separat dokumentierte frühere E118-Rod.io-Richtungsproblem ist **kein Beleg für richtige Richtung**. Keine subjektive Hörabnahme behauptet. E63–E68/E87-Collector lesen bislang bei Gastverlust ggf. alten Fleetstand: enger Lifecycle-Anschluss getrennt, falls bestätigt/koordiniert, keine Änderung der Motormodellierung.

## Assets – unverändert, verifiziert dekodierbare Originaldateien

`assets/audio/world/CREDITS.md`: originale nichtmusikalische deterministische Projekt-SFX, keine fremden Samples, CC0-1.0 soweit eigene Rechte bestehen. Asset `assets/audio/world` bleibt bytegleich; python `wave` las tatsächlich alle zwölf Masterdateien, jeweils **PCM16 mono 48 kHz**:

| WAV | Dauer s | SHA256-Präfix |
|---|---:|---|
| step_ice | 0.310 | 7bb60b6481e2 |
| step_ground | 0.200 | fca8c4532b94 |
| jump | 0.180 | 2c431c30ea13 |
| land | 0.270 | 90b36503f7de |
| robot_small | 1.000 | f9e90df70636 |
| robot_large | 1.400 | 04a68f3bb0e7 |
| burner | 1.600 | 151f02b42c51 |
| plasmabeam | 1.600 | b760b3e42bb5 |
| gas | 1.200 | bee4b90bf30c |
| charge | 1.500 | 6b5c328ba485 |
| wind (bestehende Hörprobe) | 3.000 | ee90d872d36b |
| motion_wind (E87) | 2.615 | ba42e2e53a31 |

## Prüfnachweis und verbleibende Restgates

`rustfmt --edition 2024 --config skip_children=true src/audio/world.rs` und `git diff --check` erfolgreich. Sieben neue E51-CPU-Tests verwenden die tatsächlich produktiven Funktionen, nicht eine separate Ersatzsimulation: echter Jump-Integrator, bestätigte monotone/Wrap-/Sitz-/Flug-/Reconnect-Ereigniszähler, tatsächlicher Bereichs-IceWorld-Eis/Boden-Übergang, echte Bot-Pose, Helfer-/Sitz-/Versorgungszustände und absoluter Mixer-Horizont, tatsächlicher `collect`-Systemaufruf mit erhaltenem aber stummen Gast-Fleet/Supply bei Verlust, Gast-Lease und UI-Abgrenzung. Der vorhandene echte Volumen-/Plattform-Support-Test `supported_volume_step_is_actual_layer_and_platform_not_ice` in E110 bleibt Voraussetzung für volumenbezogene Schrittklassifikation. Zentral `cargo test --lib --bins e51_` plus vorhandene E39/E87/E110/E118/E119/E191. **Keine konkurrierende Kompilierung/GPU-/Replayprobe in diesem Worktree**; zentrale CPU-Ausführung und ein tatsächlicher Native-Hörnachweis im finalen Mix stehen aus. Frühere `docs/audio/E225-Spieltest.txt` enthält einen echten Jetpack-Landungs- und generischen Werkzeug-Spieltest, aber keine neue E51-Abnahme und kein Ersatz für die konkrete neue Schritt/Versorgung/Entfernungsroute. Mit E238 gezielt eine kurze tatsächliche Lauf-/Sprung-/Stop-/Nahfern-/Gast-Disconnect-Szene abnehmen; zwei reale Computer und vollständige Stereo-Richtung nur aufgrund tatsächlich vorhandener Nachweise bestätigen.
