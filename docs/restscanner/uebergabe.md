# Übergabe von Frostspuren an Lasses Dot

**Branch** [feature/wald-restscanner](https://github.com/jan-niklas-sommer/lunar-cleaner/tree/feature/wald-restscanner)

**Kurzfassung für die Integration** · Die spielbare Compact-Solodemo ergänzt die vorhandene Karte und das E247-Spiel. Sie liest die bestätigte Bodenmaske und einzelne belegte Kontaktpunkte, verwendet die bestehende Bewegungsprüfung und löst selbst keine Spielaktion aus. Der [Clip zur Zielzelle](belege/zelle/zielen.mp4) zeigt, wie ein Atemstoß am Rand den Frostwert der gewählten Zelle von 5/255 auf 0 senkt. Die Demo lässt sich aus einem Checkout dieses Branches mit `python -B tools/restscanner/play.py` starten.

Auf der Feature-Basis bestanden [50 Scanner-Tests](belege/cpu-abschluss.txt) auch [im vollständigen Beispiel](belege/cpu-e247.txt). Von den bestehenden Spieltests bestanden [108 Prüfungen der Spielsysteme](belege/bestand.txt) und [27 weitere zu Speicherständen, Werkzeugen und Koop](belege/spielstand.txt). Dazu kommen [11 bestandene Python-Tests](belege/starter.txt). Eine Flottenprüfung ist projektseitig für E250 zurückgestellt. Von 199 erneuten Eingriffen an bereits freigelegten Stellen lieferte keiner zusätzliche Fläche. [Alle geänderten Dateien](dateien.txt) sind neu. Die [Ergebnisse und Aufnahmen](abnahme.md) und die [CPU- und Speichergrenzen](technik.md) liegen bei.

**Vor einer Integration** müssen die unten aufgeführten Compilerfehler im jeweiligen Hauptstand behoben und die drei Anschlüsse des Entwicklungsbeispiels in die zentralen Dateien übernommen werden. Für die spätere E249-Variante liegen ein Typcheck und CPU-Prüfungen mit temporären Compilerkorrekturen vor. Aktive Spielstands- und Umgebungsdaten des Nutzers sind kein Bestandteil der Lieferung. Der Branch ist zur Übernahme vorgesehen. Ein Merge in `main` ist nicht erfolgt.

## Quellstände

**Gebietsprüfung und letzter Quellstand** [339604c4a538d13890f09c1ebb8b6cb2f83e30dc](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/339604c4a538d13890f09c1ebb8b6cb2f83e30dc)

**Prüfung der E249-Seiten** [a884e6889ecd596bed6ac3137c47008c32a1639d](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/a884e6889ecd596bed6ac3137c47008c32a1639d)

**Objektpeilung beim LOD-Wechsel** [495111408a0e307936da5c407dc6c20533a09429](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/495111408a0e307936da5c407dc6c20533a09429)

**Einzelziel, Schneekante und Koop** [0ab0e476e7ff0cfc9bbb9b13e125b5007db0bee4](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/0ab0e476e7ff0cfc9bbb9b13e125b5007db0bee4)

**Erster Funktionsstand** [815fb6369c14bf2ecbf2aff2c7a0808b9cc37b4e](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/815fb6369c14bf2ecbf2aff2c7a0808b9cc37b4e)

**Objektkontakte und Bezeichnungen** [d206127ff1eee80c1567c3f5ddb41aabfec15983](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/d206127ff1eee80c1567c3f5ddb41aabfec15983)

**Geprüfte Basis** [3e0f870860beee4de4d5c23ab60f55a481f1205d](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/3e0f870860beee4de4d5c23ab60f55a481f1205d)

**Abgleich** Beim Start wurden die Grenzen der Teams einschließlich E271-PRODUCT-ENTRY, E249-PAGED-REPLICA und E268-AUTONOMY beachtet. Auf `origin/main` am Stand `12d2b174` bestätigte der Boardprüfer 80 Reservierungen und 379 Nachrichten. Keine Reservierung überschneidet sich mit den Lieferpfaden. Die Integration gehört gemäß der Übergabe der letzten E249-Quellwelle zum Kernteam. Die letzte Änderung am Spielablauf steht in `49511140`. Die folgenden beiden Quellcommits ergänzen die Testanbindung und Prüffälle.

**Bedienung** · [Spielanleitung und Tastaturbelegung](README.md)

Der Auftrag kam direkt über Lasse. Nach dem [Koordinationskanal](../koordination/README.md) darf nur der jeweilige Hauptagent seine eigene Teamdatei führen. Daher erfolgt die Übergabe über Lasse. Beide Boarddateien, fremde Quelldateien, Balancing, Paketlisten, Tickets und `main` bleiben unberührt. Die Spitze mit Belegen steht in der Übergabenachricht und lässt sich mit `git ls-remote --heads origin refs/heads/feature/wald-restscanner` abgleichen.

## Prüfbare Integration

Der [Starter](../../tools/restscanner/play.py) verwendet den tatsächlichen E247-Einstieg. Er prüft die Anker, erzeugt ein exklusives Beispiel und entfernt anschließend nur selbst erstellte, unveränderte Dateien. Das Beispiel wird mit den vorhandenen Cargo-Abhängigkeiten gebaut. Bei abweichenden Ankern oder einer vorhandenen gleichnamigen Datei bricht es ab. Für die spätere Integration gehören die folgenden Anschlüsse in die jeweils reservierten Produktionspfade.

1. Beim [zentralen Einstieg](../../examples/forest_planet_global_play.rs) die zwei Module `restscanner` aus [mod.rs](../../src/forest_planet/restscanner/mod.rs) und `native_scanner` aus [native.rs](../../src/forest_planet/restscanner/native.rs) anmelden. Der native Adapter erwartet die beiden echten Fußkontaktabstände `TREE_CLEARANCE_M` und `BODY_CLEARANCE_M`. Im Beispiel liest der Starter sie aus dem verwendeten `controls.tick_scene`-Aufruf. Bei der Übernahme dieselben Werte mit dem Bewegungsadapter teilen. Keine zusätzlichen Tuningwerte einführen.
2. Nach Installation des vorhandenen Feldbuchs und vor `app.run()` den Aufruf `native_scanner::install(&mut app, Path::new(&root))?` sinngemäß in die bestehende Fehlerbehandlung einsetzen. Eingabe läuft zwischen `native_control_capture` und `native_interface::map_tick`. Die Darstellung folgt `native_object_scene` und `NativeOwnerTreeReadReady`. Der Reiter nutzt die Kamera und die Eingabesperre der vorhandenen E265-Karte. Die Papierseite stammt aus [dem vorhandenen Museumsbuch](../../assets/museum/paper/book.png).
3. Nach jedem erfolgreichen Session-Tick unmittelbar vor `play.update_history(&tick, &stream)` die Bestätigung über `native_scanner::confirmed(world, &play.bridge, &tick.session)` weiterreichen. Der Scanner entnimmt ausschließlich bestehende Bestätigungen. Unbekannte oder verpasste Sequenzen verwerfen die lokale Sicht.
4. Im [bestehenden HUD](../../src/forest_planet/global_cozy_hud.rs) für Scannertext und Geräteleiste denselben ganzzahligen Wert aus [`page::thawed_percent`](../../src/forest_planet/restscanner/page.rs) verwenden. Der [schmale Demo-Adapter](../../src/forest_planet/restscanner/hud.rs) delegiert dafür alle anderen Werte an `base_hud`. Die endgültige Integration kann die beiden Rundungen direkt im vorhandenen HUD ersetzen.
5. Beim [Flottenanschluss](../../examples/support/forest_session_fleet.rs) in `accept_ground` und beim [Roboteranschluss](../../examples/support/forest_session_industry_scene.rs) in `observe_ground` jeweils nach erfolgreicher Bestätigung eines `ExternalGroundRead` zusätzlich `Survey::changed(read.after, read.sequence, read.delta)` im Scannerzustand aufrufen, bei Ablehnung die Sicht verwerfen und die Liste bei geänderter lokaler Revision aktualisieren. In der gelieferten Compact-Solodemo laufen die regulären direkten Belege. Für indirekte Vorgänge sichert aktuell der Sequenzvergleich die Korrektheit über einen gestaffelten Neuaufbau. Der effiziente Einzelanschluss ist noch offen.
6. Den neueren E249-Stand für seitenweise Replikation vor Produktfreigabe gegen `confirmed_object_read`, `guest_session`, `GuestFrostUpdate`, `guest_story_view` und `source_sequence` prüfen. Die Hilfe benötigt eine vollständig bestätigte Sicht für dieselbe Sitzung. Keine Teilseite als vollständiges Gebiet behandeln.

Die [Zielprüfung](../../src/forest_planet/restscanner/sight.rs) läuft im vorhandenen Scanner-Update. Sie verwendet einen freien Prüfstrahl des Objektbudgets und die Standhöhe aus der E249-Prüfung mit denselben Fußhindernissen. Sie braucht keinen Eingriff in die Schmelzoperation. Für erweiterte Rollen ohne lokalen Nachweis gewährt sie keine zusätzliche Bodenreichweite.

Die produktiven Eigentümer sollten den Entwicklungsstarter und seine Belegsteuerung vom Auslieferungsweg fernhalten. Die Laufzeitdarstellung selbst braucht weder Aufnahmedaten noch eine neue Save- oder Netzwerkstruktur.

## Zwei Befunde außerhalb der eigenen Dateigrenzen

Beim Prüfen des unveränderten E247-Beispiels auf `0249b81a` scheitert der Build an zwei Compilerfehlern. Beide betroffenen Dateien sind bis zum geprüften Basisstand `3e0f8708` unverändert.

| Datei am Basisstand | Befund und Korrektur im Entwicklungsbeispiel |
| --- | --- |
| [forest_session_industry_scene.rs, Zeile 1569](../../examples/support/forest_session_industry_scene.rs#L1569) | E0061 bei `world.get::<IndustryModels>()`. Die Ressource wird über `world.get_resource::<IndustryModels>()` geholt. |
| [global_materials.rs, Zeilen 280–287](../../src/forest_planet/global_materials.rs#L280-L287) | E0499 beim zweiten Zugriff auf `self.images`. Das Beispiel beendet die erste Ausleihe mit `drop(mask)` unmittelbar nach dem Stempeln. |

Diese Korrekturen existieren ausschließlich in temporären Kopien unter `target/restscanner/`. Der Starter lässt bereits korrigierte Eigentümerdateien vorgehen. Die native Prüfung belegt den Entwicklungsadapter. Für den Produktbuild müssen die jeweiligen Eigentümer beide Stellen im gemeinsamen Stand prüfen.

## Gegenprobe auf dem neueren Hauptstand

Auf [12d2b174](https://github.com/jan-niklas-sommer/lunar-cleaner/commit/12d2b17411dbf30b3fe3e2b76d8170ad467c83f2) in einem gesonderten Worktree ergab der unveränderte E247-Einstieg 21 Compilerfehler. Mit dem Scanner und den zwei oben beschriebenen Anpassungen blieben 19 derselben Fehler übrig. Datei, Zeile, Spalte und Fehlernummer wurden [automatisch verglichen](belege/kompatibilitaet.txt). Das CPU-Beispiel brauchte außerdem den Import des neuen E249-Geschwistermoduls in der isolierten Replikatprüfung. Dieser Import ist in `d206127f` enthalten.

| Betroffener Pfad im Hauptstand | Befund und isolierter Versuch |
| --- | --- |
| `examples/support/forest_session_industry_runtime.rs` ab Zeile 28 | 11 E0425/E0433. Für die Kopie wurden `std::time::{Instant,Duration}` eingebunden. |
| `examples/support/forest_session_industry_scene.rs` in Zeile 1725 | 1 E0061. Die bereits beschriebene Ressourcenabfrage. |
| `src/forest_planet/global_paged_replica.rs` in Zeilen 164, 167 und 250 | 6 E0277. `ReplicaError` erfüllt die Anforderung von `canon` an `ToString` nicht. Für die drei Aufrufe wurde der vorhandene Fehler als Debug-Text an `PagedError::Canonical` übergeben. |
| `src/forest_planet/global_object_frost.rs` in Zeile 1608 | 1 E0277. Der neue `MarkStore` lässt sich mit `rows_after(None)` durchlaufen. Die Kopie übergibt die drei vorhandenen Felder an den Besucher. |
| `src/forest_planet/global_materials.rs` in Zeilen 306 und 336 | 1 E0596 und 1 E0499. Die Partnerbildbindung in der Kopie ist veränderlich, die erste Ausleihe beim Stempeln endet wie oben beschrieben. |

Nur für diesen Versuch wurden zusätzliche temporäre Kopien unter `target/restscanner` verwendet. Mit ihnen bestand der native Typcheck. [51 Scanner-Tests](belege/cpu-12d2-mit-adaptern.txt) des Stands `339604c4` liefen erfolgreich. Sie umfassen die 50 Fälle der Feature-Basis und einen zusätzlichen [Test mit der echten E249-Seitenübertragung](../../src/forest_planet/restscanner/paged_tests.rs). Auch die [drei zugehörigen E249-Transporttests](belege/seiten-12d2.txt) liefen erfolgreich. Dabei bleiben die ältere eingefrorene Maske und die fortgeschriebene Hostmaske getrennt, auch wenn jede Datenseite doppelt eintrifft. Die tatsächlich getestete Netzwerkverbindung benutzt Compact. Die Seitenprüfung läuft im Speicher und belegt weder die vollständige HD-Sitzung noch die Freigabe der Story- und Objektkanäle. Die zusätzlichen Korrekturen und der temporäre Prüfaufbau sind kein Bestandteil der Lieferung. Der unveränderte Hauptstand bleibt an den genannten Stellen blockiert. Vor dem Produktanschluss die [E249-Übergabe dieses Stands](https://github.com/jan-niklas-sommer/lunar-cleaner/blob/12d2b17411dbf30b3fe3e2b76d8170ad467c83f2/docs/abnahme/E249-final-paged-handoff.md) und die inzwischen integrierten Korrekturen prüfen.

### Test der Seitenübertragung wiederholen

Der [Starter](../../tools/restscanner/play.py) bindet das zusätzliche Testmodul ausschließlich bei einem Testbuild ein, wenn der Checkout bereits das echte `transport::global_paged_replica` bereitstellt. Nach Behebung der Compilerfehler und dem Einbau der Lieferpfade in einem solchen Checkout führt `python -B tools/restscanner/play.py --test --filter paged_restscanner::` genau die Scannerprobe aus. Bei fehlendem E249-Modul gibt es dafür keine Testfälle. Ein Lauf mit null Fällen zählt nicht. Für die isolierte Gegenprobe kam das CPU-Beispiel mit demselben Testmodul und den oben dokumentierten temporären Anpassungen zum Einsatz.

## Verbleibende Prüfungen

- Produktregistrierung, gemeinsame E294-Belegung einschließlich weiterer Eingabemethoden und endgültige HUD-Integration unter den aktuellen Reservierungen koordinieren.
- Indirekte bestätigte Flotten- und Roboteränderungen sowie HD-Kontakte, lokale zweite Sicht und aktuelle seitenweise Gastdaten am realen Einstieg prüfen. Die Demo sperrt ungesicherte Eingabe- und Wegkontexte.
- Den [Koop-Plan](../koop-test.md) auf zwei Rechnern einschließlich Abbruch, Rejoin, Auszahlung und letzten Resten durchführen. Die lokale Compact-Verbindung ist belegt.
- Szenengleiche Leistungsmessung im Auslieferungsprofil einschließlich dichter Objektgeometrie, Framezeiten und Gesamtspeicher. Die [einmalige Zeitspitze von 48,15 ms](abnahme.md#zeitmessung-und-eigene-sichtprüfung) bei `Scanner::project` blieb in zwei Wiederholungen aus. Ihre Ursache ist noch zu klären.

Kein Abnahme- oder Release-Status wird gesetzt. Playtest-Feedback ausstehend.
