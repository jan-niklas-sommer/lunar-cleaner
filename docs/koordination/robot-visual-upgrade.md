# Arbeitsroboter im Hauptzweig · Übergabe an Lasses Dot

**Modell-Branch** `feature/robot-visual-upgrade` · **Feature-Stand** `33a0c9a61ae17a87166ab0c3be26463841323d8c`

**Integrationscommit** `31b82a876f8f46f7ef58a2a0c3b8e2bc0b322ce4` auf `480c0922db10af64e728dd8244944e9f4661e07e` · **Native GPU-Prüfung** `5622f588d9652b2ee6f90789f60b0db7af46e554`

[Vorher und nachher](../abnahme/robot-visual-upgrade/vorher-nachher.jpg) · [Nahansichten](../abnahme/robot-visual-upgrade/heizkoepfe.jpg) · [Bewegung](../abnahme/robot-visual-upgrade/arbeitsprobe.mp4) · [Schneefahrt](../abnahme/robot-visual-upgrade/schneefahrt.mp4) · [Prüfprotokoll](../abnahme/robot-visual-upgrade/README.md) · [Blender und Profilquellen](../../art/robot-visual-upgrade/README.md)

Der Folgeauftrag umfasst die Integration auf `main`. Der frühere Hinweis auf eine noch durchzuführende Übernahme in `33a0c9a6` ist damit überholt. Die ursprüngliche Nachricht bezog sich auf `doti-c671ebc091b4`. Die Teamdateien und der Ticketstatus bleiben unverändert.

## Zusammenspiel mit E268

- `RobotModels::load_selected` prüft weiterhin beide Originalmodelle. `Shape`, die zehn gemessenen Kettenschuhe, `Effect`, die Hülle und die Quellüberwachung aus `910da969` bleiben maßgeblich. `ModelSet` lädt zusätzlich die drei sichtbaren Stufen je Roboter. Die frühere Karosserie wird nicht mitgezeichnet.
- Pro bezahlter `RobotId` gibt es genau ein `Rig` unter der bisherigen Wurzel. `Position::at` und `Position::render_frame` liefern im V7-Profil die gemessene Ebene einschließlich Schnee. Die drei lokalen Wurzeln bleiben dabei auf `Transform::IDENTITY`. Nur die radiale Variante bekommt eine zusätzliche sichtbare Neigung aus den sechs Radankern.
- `Position::heat_reach` liefert die bisherige Reichweite für Kontakt und Strahlprüfung. `Cache::beam_distance` liest ausschließlich veröffentlichte Dreiecke. `Signal` führt die Bilddauer, den bestätigten Weg, die Aktivität, `last_confirmed_m2` und die Sichtbarkeit. `finish_robot_surface` aktualisiert die Darstellung in `PostUpdate` vor Transformation und Sichtbarkeit. Der vorhandene Eigentümer entscheidet allein über Route, Schmelzfläche, Versorgung und Zahlungen.
- Nur die Nahstufe ist ein `SolidBlocker`. Die weiteren Stufen und alle Strahlteile sind `Ignore`. `combined_rows_current` prüft die Position, den Körper und die drei Instanzen. `Resident::revoke` verwirft bei Verlust der Originalquelle auch einen ausstehenden Darstellungsauftrag. Der bezahlte Datensatz bleibt erhalten.
- `FIELDBOOK_INDUSTRY_ORIGINALS` umfasst weiterhin 19 Originaldateien. `FIELDBOOK_ROBOT_VISUALS` macht die sechs zusätzlichen GLBs im Paket verpflichtend. `tools/forest_candidate_assets.py` meldet beide Zahlen getrennt. Die Audioquellen der Versorgung und die Original-Pins bleiben erhalten.

## Gelenke und Nachweise

Die Gabel dreht mit `NozzleYaw` um Y. Der untergeordnete `NozzlePivot` kippt um X durch die Lagerzapfen. Der Schlauch dreht mit der Gabel und endet an der stationären Lagerseite. `HeatOutlet` trägt `HeatJet` und `HeatHalo` entlang der lokalen Achse −Z. Beim Großen folgen die beiden weiteren Ketten mit `_2` und `_3`. `Ground`, `Effect`, `Nozzle`, `Joint_Signal`, Radachsen und Statuspunkte bleiben im neutralen Modell erhalten. Für die Konstruktion war die [Gabel des Francis L300](https://francis.co.uk/wp-content/uploads/2018/11/L300.pdf) maßgeblich. Farbflächen und Kanten orientieren sich an [Garden of the Sea](https://store.steampowered.com/app/2887410/Garden_of_the_Sea/). Alle neuen Modelle und Texturen sind eigene Arbeiten.

## Prüfstand nach der Integration

Auf `31b82a87` liefen der Spielbuild sowie 111 Modell- und 46 Automationstests erfolgreich. Die Prüfung mit `5622f588` ergänzt 21 native Robotertests. Sie umfasst zwei unterschiedliche geneigte Auflagen, beide Modelle gleichzeitig, die sechs LOD-Wurzeln, die private Kettenmaterialkopie und den Widerruf beider Darstellungen durch eine Änderungsmeldung an einem Originalmesh.

[Die neue V7-Fahrt](../abnahme/robot-visual-upgrade/v7-schneefahrt.mp4) zeigt beide Roboter in einer kontrollierten Szene auf echter Spieloberfläche. Bei 54 aktiven Strahlen lag der Endpunkt maximal 0,00068 mm neben dem ersten sichtbaren Treffer. Die [144 Messungen](../abnahme/robot-visual-upgrade/v7-schneefahrt.csv) enthalten auch je 24 Bilder Stillstand ohne weitere Buchung. Im Industrieprofil öffnete sich das Spiel und endete regulär. Die beiden Paketprüfungen bestätigen 754 bzw. 769 Dateien. Das Profil `normal-station-hd-tracks` bestätigt alle 20 Originalbindungen von Station und Flotte sowie beide zusätzlichen Kettenquellen.

Die [ursprünglichen Belege und offenen Befunde](../abnahme/robot-visual-upgrade/README.md#offener-befund-an-der-chunkgrenze) bleiben nachvollziehbar. Die Schneeschutzprüfung des Großen brach bei zwei zusätzlichen Grenzfahrten in den Chunks 409 und 354 ab. Die Platzierung des kombinierten HD-Hofs scheitert noch vor der Roboterszene. Die [Testbefehle](../abnahme/robot-visual-upgrade/README.md#prüfung-wiederholen) sind dokumentiert. Menükauf, tatsächlich abgebuchte Versorgung, regulärer Speicherstand und Koop sind nicht abgenommen. Keine Änderung der Solo-Beschränkung oder Freigabe von E250.

## Geänderte Dateien

56 eigene Pfade gegenüber dem Hauptstand `480c0922`. Weitere zeitgleiche Hauptzweigänderungen gehören zu ihren jeweiligen Aufträgen.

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
docs/abnahme/robot-visual-upgrade/v7-schneefahrt.csv
docs/abnahme/robot-visual-upgrade/v7-schneefahrt.mp4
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
tools/forest_candidate_assets.py
tools/forest_fieldbook_assets.py
```
