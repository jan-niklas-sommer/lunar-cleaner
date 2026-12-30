# Prüfprotokoll für Frostspuren

[Spielanleitung](README.md) · [Datenfluss und Budgets](technik.md) · [Übergabe](uebergabe.md)

**Prüfumgebung am 30.12.2026** · Windows, AMD Ryzen 9 3900X, GeForce RTX 2070 SUPER, Rust und Cargo 1.99.1, Bevy 0.20.1, Lunex laut Lockfile, Python 3.15.3. Verwendet wurde das optimierte Entwicklungsprofil des Projekts mit `CARGO_PROFILE_DEV_DEBUG=0`. Compiler und andere Teamaufträge konnten parallel laufen. Alle Zeitwerte sind einzelne Beobachtungen auf diesem Rechner.

## Technische Prüfungen

| Prüfung | Beobachtung |
| --- | --- |
| [Erster Stand mit 42 Scanner-Tests](belege/cpu.txt) | 42 bestanden, 0 fehlgeschlagen. Enthält echte Bodeneingriffe, Objektauflösung, Kartenprojektion, Interaktion, Bewegung, lokale Netzwerkverbindung und Wiedereinstieg. |
| [Vollständiger Lauf mit 50 Scanner-Tests](belege/cpu-abschluss.txt) | 50 bestanden, 0 fehlgeschlagen. Der Lauf umfasst die ersten 42 Tests sowie die erweiterte Auswahl, die vollständige Zielfolge zweier Gebiete, den echten Koop-Treffer, verdeckte Schneekanten und den unmittelbaren LOD-Wechsel am sichtbaren Ziel. |
| [Dieselben Tests im vollständigen E247-Beispiel](belege/cpu-e247.txt) | 50 bestanden, 0 fehlgeschlagen. Die Prüfung umfasst die tatsächlich eingebundenen Spielmodule des Entwicklungsbeispiels. Das sind dieselben Fälle wie im CPU-Testprogramm und keine weiteren 50 unabhängigen Fälle. |
| [Zusätzliche unveränderte Spieltests](belege/bestand.txt) | 108 bestanden, 0 fehlgeschlagen, 1 vom Projekt ausdrücklich für die kontrollierte Flottenprüfung E250 zurückgestellt. Darunter E248-Schwellen, Auszahlungen nach Laden, exakte Restüberträge, Regionen, gleichzeitige Treffer, E243-Masken, die bestehende Gastkarte, Kontakte, LODs und Bewegung. |
| [Speicherstände, echte Gastkarte und Werkzeugprofile](belege/spielstand.txt) | Weitere 27 bestehende Tests bestanden. Darunter gespeicherte Dach- und Baumspuren an geladenen Originalmodellen, Teilzahlungen, Hostzustand, die bestätigte Gastkarte und die Compact-Verbindung bei Wiederholung und Wiedereinstieg. Die Testnamen überschneiden sich nicht mit den 108 bereits bestandenen Spieltests. |
| [Starter und Aufnahme](belege/starter.txt) | 11 bestanden. Prüft die exakten Einhängepunkte, fremde Dateien, private Slots, die Bindung der Kontakt- und Zielproben an den Prüflauf und die Zeitachse der Aufnahme. |

Die Befehle laufen vom Wurzelverzeichnis des Feature-Branches aus. `--offline` setzt bereits vorhandene Abhängigkeiten voraus.

```powershell
python -B tools/restscanner/play.py --verify-hooks
python -B tools/restscanner/play.py --test
python -B -m unittest discover -s tools/restscanner -p "test_*.py" -v
cargo test --locked --offline -j1 --example forest_restscanner_cpu -- restscanner:: --nocapture --test-threads=1
cargo test --locked --offline -j1 --example forest_restscanner_cpu -- --test-threads=1 progression::tests:: receipt_regions::tests:: global_story_adapter::tests:: global_heat:: global_map_adapter:: global_movement:: global_object_frost:: global_vegetation_caps:: global_decor_render:: global_decor_stream:: preview_scene_contact:: preview_snow_coverage:: preview_world_support:: vegetation_cap_geometry:: thaw:: global_session_bridge::scene_display_tests:: global_session_bridge::session_story_wire::wire_tests:: replica::tests::concurrent_peers_overlap_and_retry_never_double_credit replica::compact_paid_area::tests::large_planet_frontier_preserves_centimetre_receipts_and_zero_is_noop
```

Die unveränderten Spieltests liefen direkt aus dem von Cargo erzeugten CPU-Testprogramm mit den angegebenen Filtern. Die Protokolle enthalten die Ausgabe ab dem Teststart ohne private Buildpfade.

Für die 27 weiteren Fälle wird die bereitgestellte Modellablage benötigt. Ohne `FOREST_OBJECT_MARK_ASSET_ROOT` fehlte dem Test `actual_seeded_roof_tree_marks_atomic_v1_v2_story_and_host_frontier` im normalen Quellordner die Datei `huette_foerster_frost_lod0.glb`. Im ersten Lauf bestanden deshalb 26 von 27 Tests. Nach [Einrichten des Originalpfads gemäß E249](../abnahme/E249-global-checkpoint.md) bestanden alle 27 im gleichen Testprogramm. Zum Wiederholen in einer eigenen PowerShell einen freien Zielordner verwenden.

```powershell
$ablage = Join-Path ([System.IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
python -B tools/forest_preview_assets.py --fieldbook --weather --out $ablage
$env:FOREST_OBJECT_MARK_ASSET_ROOT = $ablage
cargo test --locked --offline -j1 --example forest_restscanner_cpu -- --test-threads=1 global_checkpoint:: global_gameplay_runtime:: global_session_bridge::session_story_wire::wire_test_map:: preview_economy::tests:: replica::compact_replica_codec:: preview_coop::tests::actual_socket_observer_is_once_per_authority_sequence_not_recovery preview_coop::tests::compact_actual_socket_welcome_receipt_duplicate_resync_rejoin preview_coop::tests::persisted_exact_coop_checkpoint_rejects_mismatches_and_overlap_after_rejoin
```

## Boden auf allen drei E289-Profilen

### Vom fast freien Gebiet bis zur leeren Liste

Der [Test mit nachrückenden Zielen](../../src/forest_planet/restscanner/ground_tests.rs) verwendet die tatsächlichen Suchradien und startet jeweils mit einer unberührten Compact-Oberfläche. Überlappende, budgetierte E243-Kreise lassen an ihren Übergängen mehrere kleine Lücken stehen. Diese Anordnung ist eine reproduzierbare Prüfszene. Die Maske wird weder per Snapshot vorbereitet noch direkt geändert.

Der Test vergleicht den laufend aktualisierten Index mit einer separaten Neusuche. Dann nimmt **nur der CPU-Test** jeweils das erste Ziel der normalen Prioritätsliste. Ein Aufruf von `apply_budgeted_disc` verwendet Radius und Flächenbudget des ausgerüsteten Atems. Ein zweiter Aufruf prüft dieselbe Stelle. Nach jeder Änderung muss der Rückgang der regionalen Restmenge mit dem echten Flächenbeleg übereinstimmen. Zum Schluss prüft eine weitere unabhängige Suche das gesamte Fenster.

| [Messwerte](belege/cpu-abschluss.txt) | Nahbereich | Weitblick |
| --- | ---: | ---: |
| Weltradius und Suchradius | 1 000 m · 6 m | 6 250 m · 32 m |
| Fläche der geprüften Zellen | 113,096760 m² | 3 216,974125 m² |
| E243-Vorgänge zur Vorbereitung | 16 | 216 |
| Positive Zellen in Sektoren | 84 in 16 | 2 220 in 216 |
| Restmenge vor der Zielfolge | 0,005996773088 m² | 0,109192950965 m² |
| Treffer nach Priorität | 14 | 185 |
| Summe der echten Belege | 0,005996773088 m² | 0,109192950965 m² |
| Erneute Bearbeitungen mit je 0 geänderten Zellen | 14 | 185 |
| Gesamter zusätzlicher Zuwachs aus Wiederholungen | 0 m² | 0 m² |
| Höchste Zahl der Reparaturknoten je Treffer | 12 | 4 |
| Treffer bei der abschließenden Neusuche | 0 | 0 |

Eine Werkzeugspur kann mehrere Sektoren schneiden. Deshalb kann die Zahl der erfolgreichen Treffer kleiner als die Zahl der ersten Sektoren sein. In beiden Gebieten gab es mehr Ziele als die zwölf Plätze der Übersicht. Die Liste rückte bis zum letzten bestätigten Fund nach. Die in der Rohdatei angegebenen Gesamtlaufzeiten dieses Tests enthalten auch die Vorbereitung, alle Schmelzoperationen, Kontrollen und Neusuchen.

### Einzelzellen und Grenzfälle

**Kleine Reststelle mit realen Schmelzoperationen.** Vier überlappende Aufrufe von `apply_budgeted_disc` lassen in einem Suchfenster von 10 cm Radius genau eine Zelle stehen. Ein weiterer begrenzter Treffer reduziert sie auf den Frostwert 1. Nach dem letzten Treffer verschwindet sie aus dem Index. Eine Wiederholung trifft bereits freie Fläche.

| Kantenauflösung | Frostwert der Restzelle | Letzter Zuwachs in m² | Wiederholung in m² |
| ---: | --- | ---: | ---: |
| 131 072 | 146 → 1 → 0 | 0,000000913061 | 0 |
| 262 144 | 146 → 1 → 0 | 0,000000913061 | 0 |
| 1 048 576 | 150 → 1 → 0 | 0,000000557288 | 0 |

**Dreifache Flächengrenze mit 32 m Radius.** Ein Atemstoß mit echtem Budget trifft die Naht der drei Flächen. Der Test vergleicht die untersuchte Kappe mit der Kugelfläche unter Berücksichtigung der Randzellen. Der erste Aufbau verteilt sich auf mehrere Schritte. Jeder Schritt prüft selbst das Limit von 512 Einheiten und 64 teuren Blättern.

| Weltradius | Besuchte Knoten | Gelesene Zellplätze | Sektoren | Schritte | Nutzdaten in Byte | Gesamte Suche |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 000 m | 9 990 | 505 344 | 1 089 | 47 | 293 296 | 22,02 ms |
| 2 000 m | 10 170 | 506 880 | 1 119 | 47 | 297 136 | 23,30 ms |
| 6 250 m | 13 722 | 669 696 | 1 869 | 63 | 441 520 | 30,67 ms |

Die größte Kappe repräsentiert 116 233 827 positive Zellen. Die Nutzdaten zählen die gespeicherten Schlüssel, Sektoren, Reparaturblöcke, Suchgrenzen und Gruppen. Verwaltungsaufwand von Allokator und Baumknoten, die vorhandene Maske, Karte und Renderer sind separat. Die Zeit umfasst die gestaffelte Bodensuche insgesamt.

**[Sieben Wiederholungen](belege/serienmessung.txt)** des identischen Tests `local_budget_at_thirty_two_metres_on_real_profiles` ergaben pro Profil stets dieselben Knotenzahlen, Zellplätze und Nutzdaten. Der Median der gesamten gestaffelten Suche betrug in aufsteigender Profilgröße 26,04 ms, 27,03 ms und 31,12 ms. Der langsamste Einzellauf lag beim ersten kleinen Profil mit 74,04 ms. Die Messung enthält ihn vollständig. Es wurde keine garantierte Bildzeit daraus abgeleitet.

**Künstlich vorbereiteter Endzustand, echte E243-Datenstruktur.** Die Compact-Maske enthält nur noch den Wert 1 in der letzten Morton-Kachel. Diese Ausgangslage wurde aus einem gültigen Snapshot hergestellt. Das abschließende Schmelzen und die erneute Bearbeitung benutzen die echte Budgetoperation. Der Gast sieht die Zelle bis zum Eintreffen des Deltas. Das zweite Anwenden desselben Deltas bleibt wirkungslos.

| Mögliche Kacheln weltweit | Besuchte Knoten | Zellplätze | Rest in m² | Reparaturknoten |
| ---: | ---: | ---: | ---: | ---: |
| 402 653 184 | 66 | 256 | 0,000000175721 | 1 |
| 1 610 612 736 | 70 | 256 | 0,000000175720 | 1 |
| 25 769 803 776 | 78 | 256 | 0,000000107264 | 1 |

Im vollständig freien Zustand genügen anschließend sechs Wurzelprüfungen. Dieser günstige Fall profitiert von den vorhandenen kompakten Freiflächen. Bei absichtlich starker Fragmentierung weist die Suche auf ihre Grenze hin. Die [Bodentests](../../src/forest_planet/restscanner/ground_tests.rs) prüfen zusätzlich die Übereinstimmung mit einer vollständigen Referenz auf kleinen Masken, Kanten, Polen, Änderungen während laufender Arbeit und die Unterscheidung zwischen „begrenzt“ und „fertig“.

## Weitere Nachweise

- [Objektkontakt](../../src/forest_planet/restscanner/object_tests.rs) findet Dachflächen der echten Weberhütte und den generierten Schnee einer Birke auch abseits des zentralen Blickstrahls. Auf dem Dach überlebt ein kontinuierlicher Rest von 0,000024422148, obwohl die Byte-Darstellung schon 0 liefert. Nach Freilegung bleibt der erneute Flächenzuwachs 0. Verdeckung, LOD-Tausch, lokaler Ursprung, fehlende Autorität, Objekt-Delta und Wiedereinstieg werden getrennt geprüft.
- **Sichtbares Ziel beim LOD-Wechsel.** Die Kamera wendet sich nach dem ersten Fund vom Dach ab. Die Prüfung tauscht das echte Dach der Weberhütte jeweils in einer von acht Phasen der Objektsuche zwischen LOD0 und LOD1 aus. Im [Vergleich vor der Korrektur](belege/lod-vorher.txt) fehlte in Phase 0 die Peilung, in den Phasen 3 und 7 sprang sie um bis zu 34,22°. Im [erneuten Lauf](belege/cpu-abschluss.txt) ergaben alle acht Phasen sofort einen echten Ersttreffer auf dem neuen Mesh, jeweils mit genau einem Strahl. Die größte Winkelabweichung betrug 0,00008633°. Eine gleichzeitig eingesetzte blockierende Fläche entzieht die Peilung sofort. Das sind geometrische CPU-Prüfungen an geladenen Originalmodellen. Die Bildkontinuität aller HD-Streamingübergänge ist damit noch offen.
- [Koop](../../src/forest_planet/restscanner/session_tests.rs) verbindet Host und Gast über die lokale Compact-Verbindung. Vor der Bestätigung bleibt die alte Hilfe sichtbar. Gültiges Delta, wiederholte Eingabe mit ACK, ausgelassene Änderung, unveränderter Folgestand, Checkpoint und Wiedereinstieg prüfen die tatsächliche Sequenz. Eine fremde Sitzung mit gleichem Seed und gleicher Sequenz darf keinen alten Treffer übernehmen. Bei einem zweiten echten Treffer des Hosts blieb die angepeilte Gastzelle bis zur Zustellung bei 255. Danach war der bestätigte Wert 1. Die ID blieb während der lokalen Reparatur erhalten und die zweite Zelle mit Wert 0 verschwand sofort. Ein entfernter Kartenbereich samt Lupe behält nach einem lokalen Eingriff seinen Änderungsstand.
- **E249-Seiten.** Für [die Gegenprobe auf 12d2b174](uebergabe.md) durchlaufen 1 153 gemischte Originalkacheln der Compact-Maske die echte `PagedReplicaSender`- und `PagedReplicaReceiver`-Strecke. Nach dem Festhalten von Stand 8 entfernt der Host die letzte lokale 1/255-Zelle. Jeder der beiden Stände liefert zwei Datenseiten. Jede wird zweimal zugestellt. Vor dem endgültigen Abschluss ist keine Maske lesbar. Erst danach erhält der Scanner das bestätigte Fenster. Stand 8 zeigt weiter die einzelne Zelle. Die gültige Wiederholung desselben Host-Befehls ändert keinen Beleg. Stand 9 ist lokal frei. [Quelltest](../../src/forest_planet/restscanner/paged_tests.rs) und [Laufprotokoll](belege/cpu-12d2-mit-adaptern.txt) betreffen die Bodenübertragung im Speicher. Die zusätzlichen temporären Compilerkorrekturen und die ausstehende native Prüfung dieses Profils sind in der Übergabe ausgewiesen.
- [Wegprüfung](../../src/forest_planet/restscanner/route_tests.rs) deckt Wasser zwischen trockenen Endpunkten, echte Hauswände und Zugänge, fehlende Hindernisabdeckung, Kugelnähte und ausgeschöpftes Schrittbudget ab.
- [Bedienung](../../src/forest_planet/restscanner/page.rs) prüft vier Fenstergrößen bei vier Skalierungen. Die [Zellwahl](../../src/forest_planet/restscanner/tests.rs) liest über alle drei Flächen einer Ecke die korrekte Zelle bei zwei Fenstergrößen und vier Skalierungen. Ein Klick auf eine freie Zelle wird unmittelbar nach dem Delta und nach der Reparatur abgewiesen.

## Native Bedienung und Darstellung

Der spielbare [Funktionsstand 815fb636](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/815fb6369c14bf2ecbf2aff2c7a0808b9cc37b4e) verwendet die E247-Compact-Solositzung. Der [Starter](../../tools/restscanner/play.py) hält die zwei notwendigen Compileranpassungen im temporären Entwicklungsbeispiel. Die betroffenen Stellen des regulären Einstiegs stehen in der [Übergabe](uebergabe.md).

**Zielszene** · Start im geladenen Dorf mit dem regulär bezahlten Atem. Bei gleicher Kameraposition einen einzigen echten Impuls abgeben, die sichtbare Kante durch den Puls finden, im Feldbuch ein einzelnes Pixel prüfen und anschließend die lokale Route und die Dorfansicht öffnen. Das Spiel soll bei diesen Schritten genau einen bestätigten Bodenvorgang behalten.

| Beleg aus dem Spiel | Beobachteter Zustand |
| --- | --- |
| [Einstieg](belege/00-einstieg.png) · [Vorher](belege/01-vorher.png) · [Nachher](belege/02-hauch.png) | Mit unveränderter Kamera beim Treffer fällt die kontrollierte Zelle von 255 auf 0. Der bestätigte Stand wechselt von Sequenz 0 auf 1. Der Flächenzuwachs beträgt 0,009977006407 m² bei 0,01 m² Budget. |
| [Puls](belege/03-puls.png) · [Weltkarte](belege/03-weltkarte.png) | Ein einzelner Ring liegt auf der schmalen Kante. Die Weltkarte behält ihre ursprünglichen Belegungen und bietet den zusätzlichen Reiter. |
| [Feldbuch](belege/04-feldbuch.png) · [Lupe](belege/05-lupe.png) · [Zielzelle](belege/05-ziel.png) | 543 positive Sektoren im 32-m-Fenster, zwölf Vorschläge, vier sichtbare Nummern. Die Auswahl wechselt von einem Ausschnitt mit 199,4 cm² auf eine Zelle mit 5/255 Frost und 1,98 mm² verbleibender Arbeitsmenge. Ein Klick auf die freie Stelle bleibt wirkungslos. Kein Klick setzt einen E265-Ping. |
| [Route](belege/06-route.png) · [Nähe](belege/07-nah.png) · [Dorf](belege/08-gebiet.png) | Vier nummerierte Stationen, zusammen 21,8 m, sichtbar als unsicher markiert. Im 6-m-Fenster bleiben 29 Sektoren. Die Fernansicht führt nur Bodenziele und deaktiviert die Wegfunktion. |
| [Ablaufprotokoll](belege/spiel-de-aufnahme.txt) · [Bedienclip](belege/bedienung.mp4) | Nach dem Schließen ist die Sequenz weiterhin 1 und der Flächenwert bitgleich. Keine Speicherung im privaten Slot. 201 zeitgestempelte Bevy-Bilder über 15,192 s ergeben ein stummes 720p-Video mit 366 Ausgabebildern bei 24 Hz. Der Film wurde bis zum Ende dekodiert. |

Der [Prüftreiber](../../src/forest_planet/restscanner/proof.rs) verwendet ausschließlich im expliziten Prüflauf das normale Startsignal, Eingaben in Bevy und logische Zeigerpositionen im eigenen Fenster. Er prüft die tatsächliche Bestätigung und die beobachtete Kamera. Die Spielfläche wird weder durch den Testtreiber geschrieben noch aus den Screenshots geschätzt. Betriebssystemzeiger und Desktop werden nicht aufgezeichnet.

### Vom Klick zum freien Einzelziel

Beim ersten Versuch führte der Ring direkt zur tiefer liegenden Zelle. Der Werkzeugstrahl schnitt bereits vorher die noch hohe Schneekante. Trotz eines zusätzlichen Flächenzuwachses von 0,008284871677 m² blieb genau das gewählte Ziel bei 5/255. [Das Bild vor der Korrektur](belege/zelle/vorher.png) und [der fehlgeschlagene Lauf](belege/zelle/vorher.txt) zeigen, weshalb ein bloßer Anstieg der Gesamtfläche kein Nachweis für das Einzelziel ist.

Der [Stand 0ab0e476](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/0ab0e476e7ff0cfc9bbb9b13e125b5007db0bee4) sucht mit der echten Ersttrefferprüfung einen Ansatz, bei dem die Arbeitsfläche des ausgerüsteten Werkzeugs die ganze Zielzelle erreicht. Im normalen Spiel bleiben Ausrichtung und Auslösen manuell. Der Prüflauf `--cell` bewegt den Blick über die reguläre Mauseingabe in Bevy zum sichtbaren Ansatz und löst den zweiten Atemstoß über die normale Taste aus.

| Beleg | Ergebnis |
| --- | --- |
| [Peilung](belege/zelle/12-peilung.png) · [Im Visier](belege/zelle/13-zelle-im-visier.png) · [Frei](belege/zelle/14-zelle-frei.png) · [Messwerte](belege/zelle/spiel.txt) | Dieselbe Zelle `PosX/233205/82213` hat 1,978587 mm² verbleibende Arbeitsmenge. Der geprüfte Ansatz liegt 12,917 mm daneben. Bei unveränderter Kamera während des Treffers wechselt die Sequenz von 1 auf 2. Der bestätigte Wert fällt von 5 auf 0. Die Peilung endet. |
| [Bedienclip zum Einzelziel](belege/zelle/zielen.mp4) · [Protokoll der Aufnahme](belege/zelle/aufnahme.txt) | Die Wiederholung bestätigt dieselbe Position und dieselben Flächenwerte. 129 native Bevy-Bilder über 10,803 s. Die letzte Ansicht bleibt zum Lesen 1,5 s länger stehen. 302 H.264-Ausgabebilder bei 24 Hz, stumm und bis zum Ende dekodiert. |
| [Englische Peilung](belege/en/13-zelle-im-visier.png) · [Bestätigung](belege/en/14-zelle-frei.png) · [Messwerte](belege/en/zelle.txt) | Auch in 1 720 × 720 verschwindet der Ring nach dem bestätigten Treffer. Beide Hinweise sind vollständig lesbar. |
| [CPU-Gegenprobe](../../src/forest_planet/restscanner/sight_tests.rs) | Bei einer einzelnen 1/255-Zelle weicht der ursprüngliche Treffer um 89,085 mm ab. Der verifizierte Ansatz liegt 7,629 mm daneben, bei 56,419 mm Werkzeugradius. Der echte Verbrauch eines Atemstoßes entfernt den Rest. Ein massives Hindernis sperrt den Ansatz. Ohne bestätigte Standhöhe entfällt die zusätzliche Bodenreichweite. |

Der Zuwachs des zweiten Atemstoßes von 0,006202653257 m² umfasst auch getroffene Nachbarzellen. Der Gesamtstand beträgt danach 0,016179659663 m². Die Erfolgsmeldung liest allein den bestätigten Frostwert der gewählten Zelle. Sie trifft keine Aussage über den Sektor oder das Dorf.

### Objektkontakte in der laufenden Sitzung

Der [zweite Funktionsstand d206127f](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/d206127ff1eee80c1567c3f5ddb41aabfec15983) ergänzt die [Kontaktprüfung](../../src/forest_planet/restscanner/approach.rs). Im privaten Prüflauf wählt sie eine Ansicht aus der geladenen Geometrie, dreht die Kamera durch relative Mausbewegung und läuft mit der normalen Vorwärtstaste dorthin. Die Position und der Frost werden ausschließlich durch die Spielsysteme bestimmt. Der Puls braucht einen tatsächlich gemeldeten Ersttreffer und einen aktuellen positiven Belag am gleichen E281-Punkt. Die Auswahl der Prüfperspektive ist im normalen Spiel abgeschaltet.

| Szene | Beobachtung |
| --- | --- |
| [Hütte](belege/haus/09-ansatz.png) · [Puls am Eiszapfen](belege/haus/10-objektpuls.png) · [Einzelziel](belege/haus/11-objektkarte.png) · [Protokoll](belege/haus/spiel.txt) | 1 280 × 720, deutsch. Die Position verändert sich zu Fuß um 8,6892 m. E245 erkennt `BuildingShell` in 0,443724 m Entfernung bei 0,5 m Atemreichweite. Ein Objekt mit vollem Belag am Kontaktpunkt. |
| [Nadelbaum](belege/baum/09-ansatz.png) · [Puls am Ast](belege/baum/10-objektpuls.png) · [Einzelziel](belege/baum/11-objektkarte.png) · [Protokoll](belege/baum/spiel.txt) | 1 720 × 720, deutsch. Die Position verändert sich zu Fuß um 18,6339 m. E245 erkennt `VegetationSnow` in 0,360408 m Entfernung. Der Typ aus der zugehörigen E244-Instanz ist auf dem Puls und in der Liste identisch. |
| [Bewegung zur Hütte](belege/objekt.mp4) | 83 zeitgestempelte Bevy-Bilder über 9,829 s. Der stumme H.264-Clip umfasst 240 Ausgabebilder bei 24 Hz, vollständig dekodiert. |

In beiden Sitzungen blieb der Stand von Sequenz 0 und 0 m² erhalten. Die Steuerung schaltete auf den Objektfilter, ohne das Werkzeug auszulösen. Die Aufnahmen zeigen den vollständigen Belag an zwei Kontaktpunkten. Für dünnste Objektbeläge ist der separate CPU-Versuch auf der Weberhütte maßgeblich.

Eine weitere Probe mit [49511140](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/495111408a0e307936da5c407dc6c20533a09429) nach der LOD-Korrektur erreicht zu Fuß die Hütte. Der [Puls am Eiszapfen](belege/haus-lod/10-objektpuls.png) und die [Kartenzeile](belege/haus-lod/11-objektkarte.png) zeigen beide 46 cm zum selben Gebäude. Gemessen wurden 0,459508 m bei 0,5 m Reichweite. [Das Protokoll](belege/haus-lod/spiel.txt) bestätigt den unveränderten Stand. Den eigentlichen Modellwechsel erzwingt der oben beschriebene CPU-Test.

### Zeitmessung und eigene Sichtprüfung

| Separater Durchlauf ohne Filmaufnahme | Aufrufe | Median | 95. Perzentil | Maximum |
| --- | ---: | ---: | ---: | ---: |
| [Deutsch, 1 280 × 720](belege/spiel-de.txt) | 269 | 465 µs | 1 124 µs | 1 625 µs |
| [Englisch, 1 720 × 720](belege/en/spiel.txt) | 267 | 469 µs | 1 137 µs | 1 462 µs |
| [Einzelziel, deutsch, 1 280 × 720](belege/zelle/spiel.txt) | 161 | 433 µs | 1 089 µs | 1 965 µs |
| [Einzelziel, englisch, 1 720 × 720](belege/en/zelle.txt) | 159 | 441 µs | 1 066 µs | 1 800 µs |
| [Lokaler Starter, deutsch, 1 280 × 720](belege/laufzeit/start.txt) | 262 | 501 µs | 1 131 µs | **48 150 µs** |
| [Erste Wiederholung](belege/laufzeit/wiederholung-1.txt) | 270 | 474 µs | 1 111 µs | 1 556 µs |
| [Zweite Wiederholung](belege/laufzeit/wiederholung-2.txt) | 270 | 482 µs | 1 171 µs | 1 839 µs |

Die Werte messen ausschließlich die Laufzeit von `Scanner::project` im aktiven Puls oder Feldbuch einschließlich der dabei tatsächlich angesetzten Abfragen. Ausgenommen sind Eingabe, Zustellung von Deltas, normale Spielsimulation, UI-Layout, Upload und Rendering. Die Zeigerproben liefen innerhalb von Bevy. Es wurde keine physische Maus, kein Controller und keine zweite Maschine bedient. Das Spiel meldete bei der Gerätesuche über `gilrs` eine fehlende Gamepad-Zuordnung.

**Einmalige Zeitspitze.** Die letzten drei Läufe verwendeten denselben lokalen Starter und dasselbe Entwicklungsprogramm beim Dokumentationsstand [ee1a3728](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/ee1a3728b9b45d0029274514301dae706884fec7). Alle drei zeigten nach dem ersten Atemstoß den [Puls mit Randhinweis](belege/laufzeit/03-puls.png), ignorierten die freie Stelle, wählten eine Zelle mit Frostwert 5 und ermittelten vier Wegstationen. Der Flächenstand blieb jeweils bei 0,009977006407 m². Ein Aufruf dauerte im ersten Lauf 48,15 ms. Die beiden Wiederholungen erreichten maximal 1,56 und 1,84 ms. Die Messung erfasst verstrichene Zeit. Sie trennt Rechenarbeit und mögliche Unterbrechungen nicht. Die Ursache bleibt offen. Zur Leistungsprüfung im Auslieferungsprofil die Abschnitte von `Scanner::project` einzeln erfassen und mit den Bildzeiten abgleichen.

**Eigenurteil zur Ansicht.** Bei 720p bleibt die kleine Bodenkante im Ring erkennbar. Der bernsteinfarbene Mittelpunkt deckt sich vor dem Treffer mit dem Fadenkreuz. Nach dem Treffer liegt die Bestätigung über dem Blickfeld und der freie Punkt ist auch während der Atemwolke ohne Ring zu sehen. Auf der Buchseite lassen sich die vier nummerierten Stationen mit ihrer Reihenfolge abgleichen. Auch in der englischen Ultrawide-Ansicht sind [Einzelwert](belege/en/05-ziel.png) und [Wegwarnung](belege/en/06-route.png) vollständig lesbar. Die zweite Gestaltung der Objektzeile nennt den Nadelbaum und zeigt bei einem Treffer den Singular. Die bestehende Werkbankhilfe oben am Bildschirmrand ist bereits im Ausgangs-HUD mit Auslassungspunkten gekürzt. Sie gehört zum übergeordneten UI. Die automatisch erzeugten Protokolle enthalten `visual_review=pending`, weil der Aufnahmetreiber selbst kein Bildurteil fällt. Die hier beschriebene Sichtprüfung erfolgte danach an den gespeicherten Bildern.

**Statische Diagnose.** Die unveränderte Clippy-Prüfung des CPU-Beispiels scheitert an zwei bestehenden `approx_constant`-Meldungen in `preview_building_data.rs:169` und `terrain.rs:301`. Für die reine Fehlersuche lief dieselbe Prüfung mit `-- -W clippy::approx_constant` durch. 248 Warnungen im Beispiel, davon 24 doppelte Meldungen, blieben bestehen. Es gab in dieser Diagnose keinen eigenen Dateitreffer. Die [Auszüge mit den Compilerbefunden](belege/kompatibilitaet.txt) und die [Gegenprobe auf dem neueren Hauptstand](uebergabe.md) sind getrennt aufgeführt.

Playtest-Feedback ausstehend. E250 und die Freigabe des Produktstarts bleiben offen.

### Wiederholung

Unter einem bestehenden Elternordner jeweils einen neuen, leeren Zielpfad wählen. Das Spielfenster muss während des Laufs fokussiert bleiben. Der Starter prüft das Assetmanifest gegen den ausgecheckten Commit. Bei einem neuen Commit wird ein passender Assetordner benötigt. Ohne `--assets` übernimmt das der Starter.

```powershell
python -B tools/restscanner/play.py --build
python -B tools/restscanner/play.py --proof ziel-de
python -B tools/restscanner/play.py --proof ziel-en --wide --english
python -B tools/restscanner/play.py --proof zelle --cell --record
python -B tools/restscanner/clip.py zelle zielen.mp4 --hold-last
python -B tools/restscanner/play.py --proof haus --contact building --record
python -B tools/restscanner/play.py --proof baum --contact plant --wide
python -B tools/restscanner/play.py --proof aufnahme --record
python -B tools/restscanner/clip.py aufnahme bedienung.mp4
```

Das Erzeugen der Filme braucht FFmpeg mit libx264. Optional kann `--ffmpeg` den lokalen Programmpfad angeben. Mit `--built <Pfad zum gebauten Beispiel>` lässt sich ein geprüftes Entwicklungsprogramm ohne erneuten Cargo-Build verwenden. Für die Aufnahmen wurden 736 Dateien mit 44 freigegebenen Naturfamilien und 132 exakten LODs bereitgestellt und geprüft.
