# E227 R4 – echte kleine Lippe / echte hohe Wand: Native Bewegungsprobe

## Status / Umfang

Nur opt-in Review, getrennt vom normalen Spiel. Die normalen Gameplay-, Geometrie-, Kontakt-, Eingabe-, Render- und Speicherpfade sind unverändert. Kein eigener GPU- oder Cargo-Testlauf während der zentralen Integration. `cargo metadata` und Git-Diffprüfung sind keine Abnahme.

Bereits vorhandene echte CPU-Nachweise wiederverwenden: `e227_r4_step_assist_is_class_bounded_and_uses_actual_floor`, der Seed42-R4-Rekonstruktionsnachweis mit tatsächlicher Patchnaht und unverändertem E97-Massen-/Auszahlungszustand, sowie das bestandene R16/R17 `actual_partner_groove_four_axle_centers_clear_but_finite_tires_block`. Kein doppelter neuer Bench-/GPU-Lauf.

## Neue Native-Route

Fall `volume:r4-motion`, explizit Solo + Volume + markierte Review-Welt + `EISPLANET_E227_SMOOTH=1`, Seed42. Zwei getrennte echte Testflächen in derselben frischen Welt:

- Flache Starterzone mit der bereits eingefrorenen 60-mm-Startschicht: echte erklärte Review-Vorbereitung erzeugt ein freigelegtes Areal; außerhalb bleibt die echte Eisschicht. Der tatsächliche gemessene Höhensprung muss 2,5–15 cm betragen.
- Natürliche trockene relativ ebene Stelle außerhalb der Starterzone: die tatsächlich vorhandene dicke Eisschicht wird im Inneren freigelegt; der echte Rand muss mindestens 1,2 m höher liegen. Gewählt und bestätigt anhand des vorhandenen Reliefs und des E97-Receipts, nicht mit geschriebenen Testhöhen. Startkontakt für Mensch und tatsächlichen G-Klasse-Typ wird mit den vorhandenen Kontaktabfragen geprüft.

Vier **unabhängige** Takes, jeweils eine offen benannte Initialplatzierung vor der Messung. Kein Umschreiben der Position, der Fahrzeuggeschwindigkeit oder des Kontakts während irgendeines Takes. Kein Sprung, kein Jetpack. Das Spiel kauft das echte Fahrzeug mit den tatsächlichen Einnahmen der Fixture-Receipts; der normale Host-Fahrzeug-Ein-/Ausstieg wird abgewartet.

1. `walk-lip`: normaler Walk-Intent bis der Spieler den Rand um mindestens 0,65 m überquert hat.
2. `drive-lip`: normaler Drive-Intent, der gesamte Wagen samt Hinterachse (Zentrum mindestens 2,1 m jenseits der Lippe) muss überqueren.
3. `walk-wall`: tatsächlich an die steile Wand herangehen, mindestens 24 aufeinanderfolgende Fixed-Ticks trotz anliegendem Bewegungswunsch ohne Fortschritt, kein Überqueren.
4. `drive-wall`: normaler Drive-Intent bis nahe an die echte Wand, gleicher Stillstands-Nachweis. Nicht bloß den Wagen weit entfernt stehen lassen.

Der Observer erfasst echte FixedUpdate-Posen, Kontaktabstand, tatsächlichen Anstieg, Querabweichung, maximalen Weg pro Tick, Aktivierung und unveränderte Sprungfolge. Bei falscher Höhe, zu früher Blockierung, zu großer Drift, Kontaktlücke, unzulässigem Sprung/Bewegungssprung, unbestätigtem Kauf, fehlender Rendererbereitschaft oder Timeout bleibt der Take rot. Erfolg benötigt alle vier expliziten Ergebniszeilen und tatsächliche Screenshot-Dateien (nicht bloß Prozess-Exit).

## Ein gezielter Native-Lauf durch Hauptagenten

Aus eingefrorenem echten ausführbarem Build, mit dem vorhandenen markierten Testworld-Harness (`tools/test_world.ps1`), neuer Review-Root und eigenem Profil. SHA256 des EXE und der produktiven Assets vor/nach unverändert, physische PNG-Abmessung prüfen (DPI beachten). Verwende:

- `EISPLANET_REVIEW_CASE=volume:r4-motion`
- `EISPLANET_REVIEW_SEED=42`
- `EISPLANET_REVIEW_FRAMES=6000` (oberes Sicherheitsnetz; Probe beendet sich selbst sobald der letzte geprüfte Screenshot vorliegt)
- `EISPLANET_VOLUME=1`, `EISPLANET_E227_SMOOTH=1`
- `EISPLANET_REVIEW_PNG=<frischer markierter Root>/.../view.png`
- `--solo --volume`

Eigene 8 gezielte Before/After-PNGs (`r4-walk-lip-before.png` usw.) im selben geprüften markierten Verzeichnis; kein breiter optionaler Screenshot-Strip nötig, kein `EISPLANET_REVIEW_SEQUENCE`. Finale PNG nach letztem Take, Exit Success **nur** wenn alle vier Resultate true und alle Dateien existieren. Logs: vier `REVIEW R4 MOTION TAKE_START`, zwei echte `REVIEW R4 MOTION RECEIPT`, Fixed-Tick `SAMPLE`, vier `RESULT`, abschließend `COMPLETE ... all_pass=true`. Jeder Take darf scheitern, das Protokoll darf nicht als bestanden umgedeutet werden.

## Sichtbefund verbleibender Makro-Artefakt (nur Analyse)

Native `e227-native-329ab2a-smooth/thin/view.png`: Die mehrere Meter lange diagonale Naht und oben stehende dreieckige dunkle Fläche unterscheiden sich deutlich von den echten konzentrischen Terrassen der vorbereiteten E97-Beckenform. Die Makro-Fläche schneidet sogar kreisförmige Binnenkonturen. Das kann nicht allein aus der 2,5-cm-Rasterkante stammen. Plausibler Pfad: absichtlich konservativer Chart-Rand-Fallback (`smooth_surface::is_fan_cell` verlangt 3×3 gleiche Chart-ID) trifft in `volume_view.rs` auf meterweite grobe Dreiecke/Center-Fans (`far_field_mesh`, `coarse_rect_with_edge`), gemeinsamen Randchord sowie gegebenenfalls feine/grobe Stitch-Fläche (`stitch_profiles`, `boundary_skirt`). Der bestehende neuere CPU-Test der Hex881/899-Randpunkte beweist kanonisch gleiche Randpositionen, nicht die tatsächlichen Radialhöhen der angrenzenden mehrmeterweiten Innenflächen und nicht fehlende überlappende Skirts im Native-LOD-Wechsel. Dieser konkrete Rendererpfad ist eine begründete Hypothese, kein reproduzierter neuer Root-Cause-Nachweis.

Empfehlung: kleine adaptive **gemeinsam deterministische** radiale Innenrandstreifen der beiden Charts; identische kanonische Randknoten + echte benachbarte Innen-Sample-Knoten, begrenzte Dreiecksgröße am tatsächlichen Tiefengradienten und genau ein Besitzer für die Übergangsfläche. Beide LODs an denselben aktuellen Publikationsstand koppeln. Keine versteckten überlappenden Curtains mit ungültiger Höhenzuordnung. CPU-Trace der nativ sichtbaren Diagonale über Rand *und angrenzenden Innenstreifen* gegen die reale gemeinsame Radialfläche, dann ein einziger gezielter Native-Bildvergleich. Die tatsächlichen größeren konzentrischen Terrassen sind dagegen der echte erzeugte Tiefenverlauf: weiteres visuelles Abrunden nur mit einer gemeinsam von Darstellung und Bewegung verwendeten konservativen Kontur, keine unabhängig weichgezeichnete Oberfläche und keine größere Kollisionsvergebung für echte Wände.

Dieser Branch verändert weder Renderer noch Simulation. Noch keine neue visuelle Abnahme, kein neues Verhalten in normalen Saves.
