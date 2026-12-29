# Übergabe der Arbeitsroboter an Lasses Dot

**Branch** `feature/robot-visual-upgrade` · **Liefercommit mit Belegen** `048300e4a05c50c8b639984380da5b311eb943b5`

**Quellstand** `cf5e022dd7a35c7adf9db5170b39626b7941cd0e` · **gemeinsame Basis** `62dc7712f3357360045c0b42d8bdfaeae8d40164`

[Vorher und nachher](../abnahme/robot-visual-upgrade/vorher-nachher.jpg) · [Nahansichten](../abnahme/robot-visual-upgrade/heizkoepfe.jpg) · [Bewegung](../abnahme/robot-visual-upgrade/arbeitsprobe.mp4) · [Schneefahrt](../abnahme/robot-visual-upgrade/schneefahrt.mp4) · [Prüfprotokoll](../abnahme/robot-visual-upgrade/README.md) · [Blender und Profilquellen](../../art/robot-visual-upgrade/README.md)

Dieser Übergabevermerk ist ein eigener Folgecommit. Der Liefercommit darüber bezeichnet den vollständigen Stand vor der abschließenden Nachricht. Du übernimmst die Integration. Kein Push oder Merge auf `main` durch diesen Auftrag.

## Anschluss an deine laufende Kettenarbeit

Zur Boardnachricht `doti-c671ebc091b4` habe ich die eigenen Pfade auf dem Feature-Branch vor der Modellarbeit angekündigt. Die ersten acht Bereiche waren gegenüber 90 Claims frei. Mit der Paketliste waren alle neun gegenüber 93 Claims frei. Das externe Modellpaket belegt keinen Teamslot. Die Teamdateien und Ticketstatus sind unverändert.

Beim Abgleich auf `e36c79a6647674061d4fcde4e69436638140ddae` war `examples/support/forest_session_robots.rs` inzwischen in deinem Bereich `E268-ACTUAL-TRACK-ASSET-INVALIDATION`. Der abschließende Abgleich mit `6e200fc5f7464427250015e0333e61a350d8993b` enthält bereits deine Änderung `910da969`. Der Branch hat seine eigene funktionsfähige Anbindung auf dem geprüften Stand vor dieser parallelen Arbeit. Bitte die aktuelle Fassung auf deiner Seite als Ausgangspunkt behalten. Zwei der 53 Pfade wurden auf beiden Seiten geändert. Das sind `examples/support/forest_session_robots.rs` und `tools/forest_fieldbook_assets.py`. Die Übernahme betrifft fünf Stellen.

1. `RobotModels::load_selected`, `VerifiedRobotTrackSource`, die Invalidierung von Welt-, Mesh- und Materialquellen und deine beiden originalen GLB-Pins erhalten. Die zwei bisherigen Dateien liefern weiter `Shape`, `Effect`, die Original-Schuhe und den Nachweis der Herkunft. `visuals: ModelSet` pro `Model` zusätzlich laden. Die sechs GLBs unter `models/bots/arbeitsroboter/` sind ausschließlich die sichtbaren Maschinen. Das alte Chassis nicht gleichzeitig zeichnen. `OriginalDependencies`, `Model::original_current`, `RobotModels::watch_sources` und `RobotPresentation::invalidate_selected` aus `910da969` beibehalten. Bei Widerruf in der Schleife über `self.rows.values_mut()` auch `r.pending = None` setzen. Ein verborgener Wurzelknoten muss mit allen drei LODs und Strahlen verborgen bleiben. Kosmetische Materialkopien nicht unter den Original-IDs registrieren.
2. Deine Änderungen `6a80b5f0`, `30f64320` und `6a524a03` für Auftrag, Kontakt, Boden und Wiederanlauf behalten. Im neuen Pfad `Position::at` und `Position::render_frame(frost)` benutzen. Wenn `shape.tracks.is_some()` ist, die autoritative `plane.frame` einmal am bezahlten Wurzelknoten anlegen. Für diese Variante in `finish` die zusätzliche `Stand::sample`-Neigung überspringen, die drei lokalen Wurzeln über `r.rig.seat(world, Transform::IDENTITY)?` zurücksetzen und `r.correction` ebenfalls zurücksetzen. Beim bisherigen radialen Pfad bleibt die Auflage an den sechs sichtbaren Radankern sinnvoll. In beiden Pfaden `Cache::beam_distance` aus der tatsächlichen Pose verwenden. Die Suche liest nur bereits veröffentlichte Dreiecke.
3. Pro gültiger `RobotId` genau ein `Rig` unter dem vorhandenen Wurzelknoten erzeugen. Das montierte Rig liefert `prepare`, `primitives`, `effect_meshes` und `outlets_current`. Die bisherige Standsicherheit und `position.radius()` beibehalten. Nur Nahstufe 0 erhält `SceneContactTag::SolidBlocker`. Die beiden weiteren Stufen und alle Strahlteile sind `Ignore`. Im Stationsnachweis die Prüfungen von `Position::plane`, Hülle und Quelle behalten und die drei sichtbaren Szenen über `native_instances::current` prüfen. `RobotPresentation::clear` räumt alle Kinder beim Austausch des Besitzers auf.
4. `Signal` übernimmt `Time::delta_secs()`, den bestätigten Bogenweg in Metern, `RobotActivity`, `last_confirmed_m2` und Sichtbarkeit. Keine Eingriffe in Route, Schmelzfläche, Versorgung, Zahlungen, Audio oder Netzwerk. `RobotPresentation::sync` setzt den Zustand vor der Veröffentlichung, `finish_robot_surface` erledigt die Anzeige in `PostUpdate` vor der Bevy-Transformation und Sichtbarkeit. Beim Verlassen des Sitzungsmodus die Darstellung wie bisher leeren. Ohne neue Synchronisierung bleibt das zuletzt veröffentlichte Bild stehen. Eine Pause als Status weiterreichen, damit der Strahl sofort erlischt.
5. In `tools/forest_fieldbook_assets.py` die sechs zusätzlichen Pfade per `FIELDBOOK_INDUSTRY_MODELS` übernehmen. Deine neueren Audio-, Shader- und Modellpfade samt `FIELDBOOK_SUPPLY_AUDIO_PINS` bleiben im Paket. In der gemeinsamen Fehlermeldung unter `check_fieldbook_manifest` die sechs zusätzlichen LODs und deine neuen Versorgungstöne nennen. Das gesonderte V7-Profil auf deiner Seite einschließlich der beiden Originalquellen erneut versiegeln und prüfen.

## Gelenke und Nachweise

Die Gabel dreht mit `NozzleYaw` um Y. Der untergeordnete `NozzlePivot` kippt um X durch die Lagerzapfen. Der Schlauch dreht mit der Gabel und endet an der stationären Lagerseite. `HeatOutlet` trägt `HeatJet` und `HeatHalo` entlang der lokalen Achse −Z. Beim Großen folgen die beiden weiteren Ketten mit `_2` und `_3`. `Ground`, `Effect`, `Nozzle`, `Joint_Signal`, Radachsen und Statuspunkte bleiben im neutralen Modell erhalten. Für die Konstruktion war die [Gabel des Francis L300](https://francis.co.uk/wp-content/uploads/2018/11/L300.pdf) maßgeblich. Farbflächen und Kanten orientieren sich an [Garden of the Sea](https://store.steampowered.com/app/2887410/Garden_of_the_Sea/). Alle neuen Modelle und Texturen sind eigene Arbeiten.

## Prüfergebnisse und Restarbeit

- Auf `cf5e022d` hat der Spielbuild abgeschlossen. Die drei Rust-Aufrufe lieferten 110, 45 und 20 bestandene Tests. Die gesonderte UFO-Abnahme blieb außen vor. Die Geometrieprüfung bestand alle 11 Selbsttests. Beide Blender-Dateien sind editierbar, alle sechs GLBs wurden importiert und vom Khronos-Validator ohne Fehler oder Warnung geprüft.
- Beide Roboter fuhren und hielten auf der nativen Schneeoberfläche. Nach der Pause blieben 24 Bilder pro Roboter ohne Strahl und ohne Buchung. Die 47 aktiven Strahlen dieser zwei Fahrten endeten höchstens 0,00065 mm neben dem ersten sichtbaren Treffer. Auch die ununterbrochenen Fahrten im Inneren gelangen. Bei einer Mulde am Hof überbrückt das starre Band des Großen an einem Messpunkt 15,74 mm. Die beiden Seiten haben Bodenkontakt.
- Insgesamt fünf von sieben GPU-Fahrten bestanden. Am Rand scheitern zwei Zusatzfahrten des Großen an `exact snow contour regression`. Bei `strecke` fehlt Dreieck 1873 in Chunk 409, bei `gegenfahrt` Dreieck 2033 in Chunk 354. Bitte mit dem Eigentümer der Schneefläche die [beiden Abbrüche](../abnahme/robot-visual-upgrade/README.md#offener-befund-an-der-chunkgrenze) prüfen. Die bestehende Sperre bleibt aktiv.
- Das Industrieprofil öffnete das Spielfenster und endete regulär mit Exit 0. Das kombinierte HD-Stationsprofil endet vor dem Fenster bei `NormalHomebasePlan::place` mit `no fully verified normal Homebase + dry coherent side-wing yard on frozen seed`. Bitte die Hofplatzierung im Zielstand nachprüfen.
- Nach dem Zusammenführen die neue V7-Auflage mit beiden Robotern und allen LODs prüfen, einschließlich Entfernen und Ersetzen der Originalquellen, Stillstand, Wiederanlauf und Ausblenden. Die [Testbefehle](../abnahme/robot-visual-upgrade/README.md#prüfung-wiederholen) und alle Messreihen liegen bei. Menükauf, tatsächlich abgebuchte Versorgung, regulärer Speicherstand und Koop sind nicht abgenommen. Keine Änderung der Solo-Beschränkung oder Freigabe von E250.

## Geänderte Dateien

Alle 53 Pfade im Vergleich von `62dc7712` zu `048300e4`. Der anschließende Übergabecommit aktualisiert ausschließlich die hier bereits aufgeführte Nachricht unter `docs/koordination/robot-visual-upgrade.md`.

```text
art/robot-visual-upgrade/README.md
art/robot-visual-upgrade/blender_source.py
art/robot-visual-upgrade/build.py
art/robot-visual-upgrade/cabins.py
art/robot-visual-upgrade/drive.py
art/robot-visual-upgrade/export_glb.py
art/robot-visual-upgrade/forge.py
art/robot-visual-upgrade/grosser_roboter.blend
art/robot-visual-upgrade/heater.py
art/robot-visual-upgrade/kleiner_roboter.blend
art/robot-visual-upgrade/qa/README.md
art/robot-visual-upgrade/qa/check.py
art/robot-visual-upgrade/qa/contact.py
art/robot-visual-upgrade/qa/motion.py
art/robot-visual-upgrade/qa/report.json
art/robot-visual-upgrade/qa/test_qa.py
art/robot-visual-upgrade/studio.py
assets/models/bots/arbeitsroboter/grosser_roboter_lod0.glb
assets/models/bots/arbeitsroboter/grosser_roboter_lod1.glb
assets/models/bots/arbeitsroboter/grosser_roboter_lod2.glb
assets/models/bots/arbeitsroboter/kleiner_roboter_lod0.glb
assets/models/bots/arbeitsroboter/kleiner_roboter_lod1.glb
assets/models/bots/arbeitsroboter/kleiner_roboter_lod2.glb
docs/abnahme/robot-visual-upgrade/README.md
docs/abnahme/robot-visual-upgrade/anschlaege.jpg
docs/abnahme/robot-visual-upgrade/arbeitsprobe.mp4
docs/abnahme/robot-visual-upgrade/boden.jpg
docs/abnahme/robot-visual-upgrade/bodenanker.csv
docs/abnahme/robot-visual-upgrade/detailstufen.jpg
docs/abnahme/robot-visual-upgrade/durchfahrt.csv
docs/abnahme/robot-visual-upgrade/grenzfahrten.csv
docs/abnahme/robot-visual-upgrade/groessenvergleich.jpg
docs/abnahme/robot-visual-upgrade/heizkoepfe.jpg
docs/abnahme/robot-visual-upgrade/kameras.csv
docs/abnahme/robot-visual-upgrade/schneefahrt.csv
docs/abnahme/robot-visual-upgrade/schneefahrt.jpg
docs/abnahme/robot-visual-upgrade/schneefahrt.mp4
docs/abnahme/robot-visual-upgrade/sichtpruefung.mp4
docs/abnahme/robot-visual-upgrade/spielansicht.jpg
docs/abnahme/robot-visual-upgrade/vorher-nachher.jpg
docs/abnahme/robot-visual-upgrade/zuendung.png
docs/koordination/robot-visual-upgrade.md
examples/robot_visual_review.rs
examples/support/forest_session_robots.rs
examples/support/robot_visuals.rs
examples/support/robot_visuals/footing.rs
examples/support/robot_visuals/native_capture.rs
examples/support/robot_visuals/native_ground.rs
examples/support/robot_visuals/native_instances.rs
examples/support/robot_visuals/native_visual_tests.rs
examples/support/robot_visuals/planet_review.rs
examples/support/robot_visuals/plume.rs
tools/forest_fieldbook_assets.py
```
