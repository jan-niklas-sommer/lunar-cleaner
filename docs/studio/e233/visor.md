# E233: Atemrückstand an der Recenter-Grenze

**Studio-Teilbeleg, keine Registrierung im Spiel.** Korrigiert wird der lokale E177-Visor und der E189-Eingangsadapter. Das Kernteam behält E191, die echten Kamera-, Render-Origin- und Netzbesitzer sowie die produktive Abnahme mit Host/Gast. Die sechs gepoolten Rückstände sind nur kosmetisch: kein neuer Treffer, kein zweiter Strahl und keine Simulation.

## Vertrag für E191

1. Vor `StudioSet::ApplyInputs` die Kamera als zusammengehörigen Snapshot liefern: `CameraFeed.render_origin` ist der absolute f64-Ursprung, `authoritative.translation` die bestätigte lokale Renderposition. `VisorFeed.event.contact` ist relativ **zu genau diesem Ursprung**. Bei eintreffenden älteren Rückmeldungen vor dem Submit aus deren ursprünglichem Koordinatenrahmen/absoluter Position in den aktuellen Rahmen umrechnen. `radial_up` bleibt ein Richtungsvektor, nicht ebenfalls verschieben. `camera.absolute_position` ist kein Ersatz für den Renderursprung.
2. Gleicher Join/Rundenkontext = gleiche `epoch`, auch nach 1 km Recenter oder Kameraverlust. Monotone `sequence` einer autoritativen Bestätigung beibehalten, einschließlich über wiederholte Netzwerk-Snapshots hinweg. `receipt_floor` ist der bereits konsumierte Stand **vor** einer gleichzeitig neu angebotenen Bestätigung. Neue Runde = neue Epoche, auch wenn Sequenzen wieder bei null beginnen. Nach Feed-Ausfall in derselben Epoche kann ein älterer Floor den letzten lokal verbrauchten Beleg nicht mehr zurücksetzen.
3. `VisorInput.viewer_in_frame(local_eye, render_origin)` aktualisiert die Referenz, ohne eine neue Wirkung auszulösen. Noch nicht verbrauchte Bestätigungen, verzögert erscheinende und sichtbare Rückstände behalten ihren eigenen Bezugsrahmen. Zur Darstellung gilt `(alter_ursprung - neuer_ursprung) + lokaler_punkt`, zuerst f64, erst dann f32. Alter, optischer Roll, Kondensation und Entdoppelung starten bei einem Origin-Wechsel nicht neu.
4. **Wichtig für den Wechsel-Frame**: `WorldOriginPlugin` rezentriert erst im **PostUpdate** vor der Transform-Propagation. Jede der sechs unparented Renderwurzeln liefert deshalb `VisorWorldAnchor(DVec3)`. Im produktiven Adapter nach `VisorSystems::Draw` noch in **Update** diesen Wert in die bestehende `AbsolutePosition` der Wurzel spiegeln (erstmalig einfügen, danach nur bei Änderung). Der vorhandene Core-Recenter bewegt diese Roots dann in demselben dargestellten Frame wie Kamera und Welt. Nicht selbst `WorldOrigin` verschieben, nicht den WorldOriginPlugin ein zweites Mal registrieren. Die eigenständige Probe zeigt das komplette Binding in `bind_anchors`.
5. Fehlt die gültige Kamera, bleibt das Feedback aus; bei Rückkehr originale IDs nicht neu nummerieren. Keine alten Ereignisse zur Kompensation der Pause abspielen. Die übrigen E233-Themen (Mixer/Reconnect) und E191 sind durch diesen Beleg nicht erledigt.

## Vergleich reproduzieren

`cargo test --locked --offline --example studio` enthält die getrennten CPU-Regressionsprüfungen für Warteschlange, bereits sichtbare Rückstände, mehrere Ursprungssprünge, Alters-/Sequenzkontinuität sowie Wiederanschluss derselben Epoche. Das Standalone-Beispiel `examples/studio_e233_visor.rs` benutzt den unveränderten tatsächlichen `src/world_origin.rs`-Plugin, die echten E177-Dampf- und Projekteistexturen und eine lokale abgeschirmte Kalibrierwand. Es registriert kein Modul in der Spiellogik.

Jeweils einem **neuen** Zielordner übergeben:

```powershell
cargo run --locked --offline --example studio_e233_visor -- legacy <neuer_Vorher_Ordner>
cargo run --locked --offline --example studio_e233_visor -- fixed <neuer_Nachher_Ordner>
```

`legacy` reproduziert gezielt das frühere Verhalten (nur lokale Kamera, kein Weltanker), nicht ein separates historisches Spiel-Binary. Identische 60-Hz-Festzeit, Kamerafahrt und Dauer, dieselbe Bestätigung als wiederholter Snapshot, dasselbe Licht und Material. Mit 18 m/s überquert die Kamera die tatsächliche 1.000-m-Schwelle, während alle drei Endpartikel sichtbar sein sollen. Die Bildprüfung verwirft ungezeichnete/monochrome Frames; jeder Lauf zeichnet außerdem die Abweichung zwischen tatsächlicher GlobalTransform und f64-Anker nach der realen PostUpdate-Propagation auf. Eine Anzahl aktiver Slots allein ist kein Sichtbeleg.

## Ergebnis der nativen Studio-Teilprobe, 27.12.2026

Basis `9a7e1f7` plus E233-Änderungen. Windows 11 / Ryzen 7 9800X3D / RTX 5080, Vulkan 617.14; 960 × 540, Bevy 0.20.1. Beide Durchläufe und alle 89 Tests des Studio-Beispiels bestanden. Eine erste, zu früh erstellte Reihe zeigte ausschließlich die Hintergrundfarbe und **wurde verworfen**. Die hier verlinkte Wiederholung wartet auf ein tatsächlich gezeichnetes Bild und prüft auch jede gespeicherte Aufnahme.

| Identische Kamera und Zeitpunkt | Vorher (Legacy-Pfad) | Jetzt (Studio + Probe-Bindung) | Bildvergleich |
|---|---|---|---|
| Tick 50, vor Wechsel | [vorher](visor-proof/legacy/before.png) | [jetzt](visor-proof/fixed/before.png) | Alle 518.400 RGB-Pixel identisch, Dampf sichtbar. |
| Tick 52, echte Rezentrierung bei X = 1000,1 m | [vorher](visor-proof/legacy/crossing.png) | [jetzt](visor-proof/fixed/crossing.png) | Links fehlt der Dampf, rechts bleibt er über den beiden orangefarbenen Winkeln. Genau 1.405 Pixel unterscheiden sich um mehr als 8 RGB-Stufen (nur x=444–492, y=233–267). |
| Tick 54, nach Wechsel | [vorher](visor-proof/legacy/after.png) | [jetzt](visor-proof/fixed/after.png) | 1.500 Pixel im Bereich des Dampfes über der Marke; außerhalb für diese Schwelle kein Unterschied. |

[CSV vorher](visor-proof/legacy/trajectory.csv) / [CSV jetzt](visor-proof/fixed/trajectory.csv). Größter gemessener Fehler über sieben aufeinanderfolgende Ticks: 1.000,10215582 m vor der Korrektur gegenüber 0,00000003 m danach. Jeder Lauf akzeptiert trotz wiederholt vorgelegtem Snapshot genau einen bestätigten Atemstoß. Drei im internen Zähler aktive Slots in **beiden** Läufen: Ein reiner Counter-Test hätte den ursprünglichen Fehler übersehen. Diese Bilder prüfen nur den Standalone-Adapter, nicht das reale Spiel oder einen verteilten Host/Gast.
