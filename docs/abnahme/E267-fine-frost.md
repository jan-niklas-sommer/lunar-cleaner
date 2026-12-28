# E267 / E247 · Gemeinsame feine Frostmaske

**CPU-Teilpaket für die Kernintegration.** [Hauch und Fahrzeuggeräte](../../examples/forest_fine_fleet_budget_cpu.rs) bearbeiten dieselbe [FrostSurface](../../src/forest_planet/thaw.rs) mit 262.144 Zellen je Würfelflächenkante. Ein einzelner UFO-Arbeitsimpuls mit 40 m Durchmesser und 100 m² Angebot funktioniert auch über drei Würfelflächen. Die Release-Proben vom 28.12.2026 basieren auf `b0448f1c` mit den Git-Blobs `35468176` für den Frostkern und `8d3622c4` für das Beispiel. Beim Aktualisieren auf `edcb3eea` blieben die geprüften Quellen und Profile unverändert. E247, E267 und die gemeinsame Abnahme E250 bleiben offen.

**Vor einer Freigabe der gemeinsamen Flotte** sollte der Host die Arbeit in kleinen Schritten oder auf einem eigenen Thread ausführen. Die Regionsaufteilung braucht ebenfalls einen Platz in der Warteschlange des Hosts. Der [Langzeittest](#erweiterte-fahrten) reproduziert außerdem eine Grenze des bisherigen Wiedereinstiegs oberhalb einer Million gespeicherter Kacheln.

## Ausgangslage und Vertrag

Die [bisherige Flotte](E273.md) wählt im Einstieg das eigene 32.768er Profil. Beim feinen Raster veranschlagte der alte Kern für ein Teilbudget sämtliche noch nicht ganz freien Kacheln des Kegels zu je 256 Zellen. Über 4.000.000 Zellen wurde schon vor dem ersten Abtrag abgebrochen. Das traf auch einen einzelnen regulären UFO-Impuls. Bei zulässigen Teilbudgets kosteten das Sammeln und Sortieren der einzelnen Zellen viel Zeit und Speicher. Vollständig finanzierte Kegel litten besonders unter der rekursiven Prüfung der Randzellen.

- Die bestehende, dünn besetzte Kachelkarte hält den Frost. Fehlend bedeutet 255, `Clear` bedeutet 0, `Mixed` enthält die einzelnen Skalarwerte. Das Raster, die Zuordnung zu den sechs Würfelseiten, das Drahtformat, die Spielstandversionen und die Wirtschaft bleiben erhalten. Ein alter Spielstand behält seine Auflösung. Deltas fremder Geometrie werden abgewiesen.
- Ein unterbrechbarer Quadtree-Durchlauf zählt die Kacheln ganzer Teilbäume vor dem ersten Schreibzugriff. Das Limit von 400.000 Kacheln bleibt bestehen. `apply_disc` behält zusätzlich seine Zellgrenze. Bei Flächenbudgets bestimmt die bisherige Zellgrenze, welche Rechenreihenfolge ein altes Replay verlangen kann.
- Teilbudgets besuchen nahe Zellen zuerst. Eine untere Entfernungsschranke pro Kachel steuert ein gleitendes Fenster für die Kandidaten am Rand. Bei bisher zulässigen Befehlen gilt die Ordnung nach quadrierter Sehnenlänge und dann `FrostCell`. Ein vollständig bezahlbares Intervall darf die Sortierung nur überspringen, wenn alle Kosten und der bisherige Beleg exakt auf dem Zahlenraster der oberen Summenschranke liegen. Dann ist jede Addition bis zu dieser Schranke exakt. Bei einem Exponentenwechsel oder möglicher Rundung wird wie bisher sortiert. Voll finanzierte Kegel behalten die ursprüngliche Quadtree-Reihenfolge.
- Bei früher abgewiesenen Teilbudgets begrenzen die extremen Flächenfaktoren der Würfelprojektion den Preis aller näheren Kacheln nach oben. Nur sicher bezahlbare, vollständig getroffene Kacheln werden direkt zu `Clear`. Bei Mischkacheln zählt die exakte Kugelfläche des Markers abzüglich des bereits aufgetauten Anteils. Auch die letzte Restzelle einer solchen Kachel gleicht die Differenz zum Marker aus. Die Zahl veränderter Zellen zählt nur tatsächlich verringerte Werte. Die aufwendige Überdeckungsprüfung für Kandidaten am äußeren Rand erfolgt erst, wenn die Verarbeitung die Zelle erreicht.
- Eine monotone Zeilenprüfung zählt dieselben bestätigten Teilquadrate wie die bisherige Rekursion bis Tiefe 8. Bei numerisch knappen Grenzen, kleinen Kegeln oder fehlendem Monotoniebeweis läuft die ursprüngliche Rekursion. Ein erschöpfter Kegel darf bei unverändertem Ziel sofort null liefern. Der Hinweis ist flüchtig und auch bei monotonen Zusammenführungen gültig.
- `thawed_area_m2()` behält die bisherige Summenreihenfolge bei. Dicht belegte Mischkacheln verwenden ihre gemeinsamen Eckwinkel mehrfach. Der Ausgleich zum Marker erfolgt ausschließlich beim Schließen einer Kachel im zuvor abgewiesenen Fall. Gespeicherte Flächen, Zahlungen und die Toleranz aus [fleet/save.rs](../../src/forest_planet/fleet/save.rs) bleiben unverändert.

## Übergabe an die Laufzeit

[Work::pulse und ground_disc](../../src/forest_planet/fleet/work.rs) bleiben im Spiel synchron. Wer `apply_budgeted_disc_with_before` oder `apply_budgeted_disc` aufruft, wartet weiterhin auf die vollständige Operation. Für die spätere Anbindung an die Spielschleife gibt es auf genau derselben Oberfläche folgenden Ablauf.

1. Der Host reiht die autorisierten Impulse mit festem Ziel und Budget geordnet ein. Nur ein Schreiber ist aktiv. Die Front kommt zuerst, das Hauptgerät erhält danach das Impulsbudget abzüglich des tatsächlichen Frontbelegs.
2. `begin_budgeted_disc_with_before(center, radius_m, budget_m2)` einmal starten. `advance_budgeted_disc(max_work)` in kleinen Portionen bis zum Zeitlimit des Hosts aufrufen und den Rest in die nächste Aktualisierung verschieben. Im Prüfstand sind es 16 Arbeitseinheiten pro Aufruf. Alternativ kann ein einzelner Worker die autoritative Warteschlange verarbeiten.
3. `Ok(None)` erzeugt weder Quittung noch Auszahlung. `BeforeTiles` dient bis zum Abschluss zugleich als Journal. Normale Abfragen, Momentaufnahmen und Kopien sehen ausschließlich den letzten abgeschlossenen Stand. Weitere Schreibzugriffe, einschließlich `merge_delta`, werden abgewiesen. Fehler der Größenprüfung treten vor der ersten Änderung auf.
4. Erst bei `Ok(Some((delta, before)))` die neue Fläche genau einmal weiterreichen. Die Regionalabrechnung braucht den passenden Nachzustand und diesen Vorzustand **vor dem nächsten Schreibzugriff**. Erst danach den nächsten Befehl beginnen. Bei Abbruch `cancel_budgeted_disc(max_work)` bis `Ok(true)` fortsetzen. Dabei wird der Vorzustand ohne Beleg wiederhergestellt.
5. Speicherstand und Sequenzfrontier gemeinsam am letzten Abschluss sichern. Ein laufender Auftrag wird nicht serialisiert. Ungesicherte Aufträge geordnet wiederholen oder vor dem Speichern fertigstellen. Die Länge der Warteschlange begrenzen und dem Spieler keine unbestätigte Fläche gutschreiben.

Eine Arbeitseinheit behandelt beispielsweise einen Suchknoten, einen Marker, eine 16×16-Kachel, eine ungeklärte Randzelle, die Sortierung eines einzelnen Entfernungsintervalls, bis zu 128 Zahlungen oder bis zu 32 Einträge des geordneten Deltas. Die Übergabe kopiert keine Welt. Die Zahl der Arbeitseinheiten ist deterministisch. Sie garantiert keine feste Wandzeit auf einem ausgelasteten Rechner.

## Reproduktion

Die Messungen verwenden die Produktionsmodule und [balancing.toml](../../assets/balancing.toml) des Prüfstands. Neue Oberflächen werden ausschließlich im Arbeitsspeicher angelegt. `Work::pulse` selbst liefert die Kontakte und das Restbudget. Die Messung ruft den Frostkern direkt auf. Der CPU-Integrationstest nutzt zusätzlich `work::ground_disc` mit `ForestEconomy` auf trockenem Grund. Die CPU-Probe verwendet die Tangentenrechnung des Spieleinstiegs mit dem Radius aus der Konfiguration. Ein Test prüft die Höhe der Hovercraft-Schürze gegen die Kontaktfläche aus [art.rs](../../src/forest_planet/fleet/art.rs). Die G-Klasse und die Cessna sind im Profil von [Waldflotte 4](Waldflotte4.md) reine Transportfahrzeuge. Der CPU-Prüfstand gibt die Fahrtrichtung vor. Die automatische 3D-Zielsuche ist ausgeschlossen und würde im Prüfstand ausdrücklich abbrechen.

In PowerShell vom Projektverzeichnis aus ausführen. Die Archive stellen die Originalmodelle für die globalen Objekttests unter ihren Laufzeitpfaden bereit. Für das neue Beispiel allein genügen das vorhandene `assets/balancing.toml` und ein eigenes Buildverzeichnis.

```powershell
$probe = Join-Path $env:TEMP ("lc-e267-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $probe | Out-Null
$env:CARGO_TARGET_DIR = Join-Path $probe 'target'
$env:FOREST_OBJECT_MARK_ASSET_ROOT = Join-Path $probe 'models'
git archive --format=zip "--output=$probe/roof.zip" --prefix=forest/claude/ HEAD:art/claude-cozy 'villages/haeuser/huette_*_frost_lod0.glb'
git archive --format=zip "--output=$probe/trees.zip" --prefix=forest/nature/ HEAD:art/vegetation 'trees/*_lod0.glb' 'conifers/*_lod0.glb'
Expand-Archive "$probe/roof.zip" $env:FOREST_OBJECT_MARK_ASSET_ROOT
Expand-Archive "$probe/trees.zip" $env:FOREST_OBJECT_MARK_ASSET_ROOT
Copy-Item -LiteralPath 'assets/balancing.toml' -Destination $env:FOREST_OBJECT_MARK_ASSET_ROOT
$env:FOREST_ASSET_ROOT = $env:FOREST_OBJECT_MARK_ASSET_ROOT
$env:RUST_TEST_THREADS = '2'
cargo test --locked --release --no-fail-fast --example forest_fine_fleet_budget_cpu --example forest_tool_budget_cpu --example forest_global_coop_cpu --example forest_global_checkpoint_cpu --example forest_global_save_cpu
cargo test --locked --release --example forest_global_pose_wire_cpu --example forest_global_story_wire_cpu -- routed_host_and_authenticated_guest_actual_roof_ground_single_clock actual_host_wire_guest_map_replay_fault_and_rejoin --nocapture
cargo test --locked --release --example forest_fine_fleet_budget_cpu corner_receipts_partition_and_credit_each_region_once -- --nocapture
cargo test --locked --release --example forest_fine_fleet_budget_cpu ufo_long_rejoin_transport_boundary -- --ignored --nocapture
cargo run --locked --release --example forest_tool_budget_cpu
cargo run --locked --release --example forest_fine_fleet_budget_cpu
cargo run --locked --release --example forest_fine_fleet_budget_cpu -- --sync
cargo run --locked --release --example forest_fine_fleet_budget_cpu -- --sustain
cargo run --locked --release --example forest_fine_fleet_budget_cpu -- --long-track
```

Die Standardreihe startet mit Hauch und Wiederholung. Für jede heizende Stufe folgen ein frischer Treffer, dieselbe Position und ein Schritt mit Arbeitstempo. Danach kommen zusätzlich Kante und Ecke sowie vollständig finanzierte Kegel. `--sync` verwendet den synchronen Adapter. `--sustain` ergänzt zwei ruhende Kegel bis zur Erschöpfung und eine 24 Impulse lange Spur. `--long-track` fährt pro Ausrichtung 64 Impulse mit Flächenprüfung nach je vier Impulsen. Ein Wert von 0,000 ms bedeutet eine Zeit unterhalb der Ausgabeauflösung.

Für die alte Vergleichsreihe in einer isolierten Quellkopie nur `src/forest_planet/thaw.rs` durch den Stand `9a6e3644` ersetzen (Git-Blob `61ee68225eba61da32b2868745aa82c76963283e`). Im kopierten Beispiel in `run_disc` den noch unbekannten Abschnitt ab `surface.begin_budgeted_disc_with_before` bis zum Funktionsende durch `unreachable!()` ersetzen. Der synchrone Zweig bleibt unverändert. Mit `--sync --baseline` fortfahren, damit die Probe frühere Arbeitsgrenzen ausdrücklich als `rejected` ausweist. Die reguläre Probe bricht bei Fehlern ab.

## Funktionale Nachweise

- `slices_match_eager_partial_and_whole_across_faces` und `ordered_annuli_match_eager_receipt_bits_and_snapshot_on_repeat_overlap` vergleichen Teilbudgets mit der einfachen, vollständig sortierten Zellreferenz. Die Schrittgröße wechselt während eines Treffers. `scan_lines_match_depth_eight_at_corners_seams_and_tangencies` prüft 2.040 Randfälle und den Rückfall bei exakten Berührungen. `shared_vertex_areas_retain_scalar_bits` vergleicht die Flächen mit einzeln berechneten Kugelvierecken. `dense_and_sparse_snapshot_areas_keep_legacy_sum_bits` kontrolliert zusätzlich die Rekonstruktion nach dem Laden.
- `suspended_mixed_tiles_are_invisible_and_cancel_restores_previous_state` und `cancellation_during_receipt_drops_partial_delta_and_can_retry` prüfen Lesebarriere, Abbruch, erneute Ausführung, konkurrierende Schreibversuche und die Ablehnung eines planetengroßen Kegels.
- `actual_fleet_work_and_tool_share_one_fine_ledger` bucht Hauch und reale Fahrzeugimpulse auf derselben Oberfläche, prüft die Breite der Frontfächer und den Nullabtrag beider Transportfahrzeuge. `fine_fleet_replay_restart_and_duplicate_do_not_pay_twice` prüft bei drei UFO-Treffern an einer Würfelkante **jede** alte Zelle der geänderten Kacheln gegen den Gast. Hostbeleg, serialisiertes Delta, Gast, Neustart, Welcome-Paket, Wiedereinstieg und Duplikat werden verglichen. `separate_fleet_save_keeps_its_geometry` lädt einen 32.768er Froststand unverändert und weist sein Delta auf dem feinen Raster ab.
- `corner_receipts_partition_and_credit_each_region_once` prüft zwei UFO-Belege über drei Seiten mit einer Regionsgrenze im ersten Treffer. Der echte [Regionsadapter](../../src/forest_planet/receipt_regions.rs) akzeptiert die Zeugen, die gespeicherte Fortschrittsbilanz und das Duplikat ohne erneute Auszahlung.
- `moving_corner_track_closes_mixed_tiles_within_save_tolerance` sichert die vormals fehlerhafte Spur ab. In einer Zwischenfassung lag die Abweichung nach 20 bewegten Ecktreffern bei 5,20 × 10⁻⁹ m² und damit über der unveränderten Toleranz von 4,00 × 10⁻⁹ m². Nach dem Ausgleich gegen den Kachelmarker bleiben bei unveränderter Summenreihenfolge 9,71 × 10⁻¹¹ m². Der Test lädt an dieser Stelle den Froststand aus Postcard neu und setzt die Spur fort.

### Zusätzliche Vergleiche mit der Referenz

Die folgenden Vergleiche stammen aus temporären CPU-Prüfständen. Die Referenz ist der ursprüngliche `thaw.rs`-Blob, sofern die Tabelle keine andere Fassung nennt. Die im Repository enthaltene einfache Zellreferenz bleibt als Regressionstest verfügbar. Die Vergleichsprogramme und die temporären Kopien sind kein zusätzlicher Produktpfad.

| Reihe | Ergebnis |
| --- | --- |
| 64, 4.096, 32.768 und 262.144 Zellen je Kante, fünf Zielrichtungen, Hauch, Wiederholung, Überlappung, Front- und Hauptbudgets, Volltreffer | 449 bisher zulässige Operationen mit identischen Postcard-Deltas, Snapshots und Flächenbits. 1.762.415 verglichene Vorwerte stimmen überein. 21 weitere Operationen wies die Referenz ab. |
| 12 Zweierpotenzen von 1 bis 262.144 (Startwert 267247), gemischte Punkt- und Flächenbefehle, verschiedene Kugelradien, Budgets bis unmittelbar an die Kegelgrenze, Portionsgrößen 1 bis 13 | 2.184 identische Ergebnisse und 504.601 identische Vorwerte. |
| Altes Flottenraster, je 64 UFO-Impulse in vier Richtungen | Alle 256 Deltas stimmen mit der alten Berechnung überein. Die 64 nach je vier Impulsen vom alten Kern geschriebenen Froststände bleiben nach dem Laden bytegleich. Auch die rekonstruierte Fläche hat dasselbe Bitmuster. Die größte Abweichung der Rekonstruktion von der gebuchten Summe erreicht 36,44 % der zulässigen Toleranz. |
| Fünf Richtungen auf dem feinen Raster, jeweils erster UFO-Impuls, Wiederholung und 2,5 m Weiterflug | In einer separaten Referenzkopie nur den bisherigen Abbruch über vier Millionen Zellen für das Flächenbudget entfernt. Alle 15 Froststände und Zellzahlen stimmen überein. Größte Belegdifferenz 3,63 × 10⁻¹¹ m² durch andere Summation der zuvor abgewiesenen Fälle. |
| Vier feine 64er-Spuren gegen eine Fassung mit vollständig sortierter Reihenfolge bei den bisher erlaubten Teilbudgets | 256 identische Deltas über 306.187.270 geänderte Zellen, 1.318.615 gleiche Vorwerte und identische Snapshots alle 16 Impulse. |

Für den Fünf-Richtungs-Vergleich wurden die normierten Vektoren `(0,1,0)`, `(1,1,0)`, `(1,1,1)`, `(-1,0.9447,0.986)` und `(-0.2,0.9,-0.5)` verwendet. Die vier langen Vergleichsspuren entsprechen den drei Ausrichtungen von `--long-track` plus `(0,1,0)`. Nur die Referenzkopie für die 15 großen Treffer umgeht das alte Zelllimit. Die Kachelgrenze in der Produktion bleibt aktiv.

### Erweiterte Fahrten

Als zusätzliche Belastungsprobe lief dieselbe Schleife wie in `--long-track` mit 176 Impulsen schräg, 200 ab der Kante und 140 ab der Ecke. Für diesen Versuch die Schleifenlänge 64 im Beispiel je nach Ausrichtung durch diese Anzahl ersetzen. Die größte Abweichung an den 129 Kontrollpunkten nach je vier Impulsen erreichte 7,23 % der unveränderten Speichertoleranz. Am Ende lagen 948.599, 761.868 bzw. 886.814 Kacheln vor.

`ufo_long_rejoin_transport_boundary` verfolgt die Schrägfahrt mit dem echten Host, einem Gast, den serialisierten Deltas und dem Wirtschaftskonto. Bei jedem Impuls werden die Zahl der Kacheln im Vorzustand, die erneut gesendete Nachricht und die Fläche kontrolliert. Nach jeweils 32 Impulsen sowie nach 176, 186 und 187 Impulsen lädt der Host aus Postcard neu. Er prüft die alte Sequenz auf doppelte Bezahlung und sendet einen neuen Willkommensstand. Der Test läuft wegen seines Speicherbedarfs nur auf ausdrücklichen Aufruf.

| Impuls | Gespeicherte Kacheln | Größe des Welcome-Pakets | Ergebnis |
| ---: | ---: | ---: | --- |
| 64 | 342.903 | 3.103.980 Byte | Wiedereinstieg erfolgreich |
| 176 | 948.599 | 7.976.009 Byte | Wiedereinstieg erfolgreich |
| 186 | 998.769 | 8.383.325 Byte | Wiedereinstieg erfolgreich |
| 187 | 1.003.765 | `Oversize` vor der Kodierung | Host wiederhergestellt und bestehender Gast synchron. Neuer Wiedereinstieg abgewiesen. |

Die größte einzelne Deltanachricht dieser Fahrt umfasst 212.258 Byte einschließlich des Paketrahmens. Der Test verifiziert die gegenwärtige Grenze. Sein Bestehen ist keine Freigabe für einen Wiedereinstieg jenseits der Grenze.

### Release-Tests mit dem Projektmanifest

| Prüfstand | Ergebnis |
| --- | --- |
| `forest_fine_fleet_budget_cpu` | 73 von 73 bestanden, einschließlich der separat aktivierten Langfahrt |
| `forest_tool_budget_cpu` | 31 von 31 bestanden |
| `forest_global_save_cpu` | 100 von 100 bestanden |
| `forest_global_checkpoint_cpu` | 125 von 126 bestanden |
| `forest_global_coop_cpu` | 145 von 146 bestanden |
| `forest_global_pose_wire_cpu`, gezielter Test | Gast und Host teilen die Sperrzeit für Boden und Dach. Doppelte und veraltete Befehle ändern nichts. |
| `forest_global_story_wire_cpu`, gezielter Test | Fläche 0,019953408 m², bestätigte Gastkarte, Wiedereinstieg, Prüfung fremder Geometrie und keine erneute Auszahlung. |

Die zusätzliche Werkzeugprobe verarbeitet alle zehn freigegebenen Werkzeuge. Beim Hauch bringt die identische Wiederholung null, die Überlappung 0,00447780 m². Der erste Kauf gelingt nach 32 Impulsen. Verschiedene Zeitschritte ergeben für Hauch, Feuerstock und Feuerzeug identische Snapshots.

Die Gesamtzahlen pro Beispiel enthalten mehrfach eingebundene Modultests. Dieselbe fehlgeschlagene Prüfung erscheint in zwei Zeilen. Die beiden gezielten Transporttests laufen mit Host und Gast auf einem Rechner.

### Offener Fremdtest

In `forest_global_checkpoint_cpu` und `forest_global_coop_cpu` läuft derselbe Test `actual_seeded_roof_tree_marks_atomic_v1_v2_story_and_host_frontier` aus [global_checkpoint.rs](../../src/forest_planet/global_checkpoint.rs). Er sucht einen Mesh-Knoten mit `Laub` oder `Nadel` im Namen. Seit `e3ecc9a5` verwendet [global_decor_render.rs](../../src/forest_planet/global_decor_render.rs) die freigegebenen Originale aus `art/vegetation`. Die in Seed 42 gewählte `mountain_birch_lod0.glb` enthält genau einen Mesh-Knoten namens `mountain_birch`. In einem Sparse-Checkout fehlen zunächst die GLBs. Mit den oben bereitgestellten Originalen scheitert die Namenssuche vor dem ersten Frostzugriff. Derselbe Fehler wurde mit dem unveränderten Kern auf `2c83abc5` reproduziert.

Eine **separate Diagnose** auf derselben Basis mit dem neuen Frostkern und unveränderten Originalmodellen wählte für die Krone den höchsten Modellpunkt `(0.13488203, 1.88, 0.10519315)` aus den tatsächlichen Vertices. Nur diese Auswahl im temporären Test unterschied sich. Der übrige Test bestand für Baum 37814272 und Dach 353/1 mit 2.309 Byte für Schema 1 und 2.389 Byte für Schema 2, exakter Wiederherstellung und verweigertem Rollback. Die reguläre Prüfung bleibt bis zur Anpassung der Knotenauswahl durch das zuständige Paket offen. Im Repository wurde weder der Objekttest noch ein Modell geändert.

## Laufzeit und Speicher

Windows, AMD Ryzen 9 3900X, Rust 1.99.1 für x86_64-pc-windows-gnu, Bevy 0.20.1. Die nativen Release-Programme laufen einzeln in einem eigenen Buildverzeichnis. Basis `b0448f1c` mit den isolierten Änderungen. Die Vergleichsversion verwendet dieselben Fahrzeugprofile. Referenz, portionierte Verarbeitung und synchroner Aufruf wurden in drei Durchgängen mit wechselnder Reihenfolge gemessen. Die beiden längeren Programme liefen jeweils einmal für diese Messreihe. Andere Arbeiten auf demselben Rechner liefen weiter.

Pro Treffer steht der Median der verstrichenen Zeit in ms. Die Spalte „16er“ umfasst den Start und alle nötigen Aufrufe bis zum vollständigen Beleg. Die beiden letzten Spalten gelten für die Verarbeitung in 16er-Schritten. `peak_B` zählt den höchsten zusätzlichen, gleichzeitig angeforderten Rust-Heap einschließlich Knoten, Arbeitsdaten, Vorzustand und Delta. Stack, Allokatoraufschläge und interne Umkopien beim Vergrößern bleiben außen vor. `delta_B` ist die außerhalb des Zeitfensters gemessene Postcard-Größe des `ThawDelta` ohne Paketrahmen.

| Treffer | Alt in ms | 16er in ms | Synchron in ms | Geänderte Zellen | Spitze in Byte | Delta in Byte |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Hauch | 0,671 | 0,730 | 0,709 | 60 | 6.552 | 1.078 |
| Hauch, identisch | 0,000 | 0,001 | 0,000 | 0 | 392 | 22 |
| Unimog, Fächer 4,8 m | 7,195 | 2,730 | 2,498 | 23.194 | 317.400 | 12.072 |
| Unimog, Hauptgerät 12 m | 20,350 | 5,107 | 5,084 | 54.145 | 503.464 | 17.485 |
| Hovercraft, Fächer 6,4 m | 10,436 | 3,132 | 3,151 | 34.017 | 370.184 | 14.401 |
| Hovercraft, Hauptgerät 18 m | 46,844 | 12,452 | 10,697 | 120.694 | 825.288 | 26.917 |
| UFO, Mitte | abgewiesen | 7,049 | 6,850 | 429.500 | 1.890.424 | 54.985 |
| UFO, nochmals Mitte | abgewiesen | 10,374 | 9,800 | 429.505 | 2.289.424 | 72.193 |
| UFO, dann 2,5 m weiter | abgewiesen | 9,872 | 9,679 | 429.513 | 2.279.576 | 69.061 |
| UFO, Kante | abgewiesen | 16,698 | 16,278 | 1.210.459 | 4.471.336 | 106.705 |
| UFO, Ecke | abgewiesen | 27,487 | 26,758 | 2.217.093 | 7.251.656 | 140.896 |
| Vollbudget, Mitte | 251,595 | 31,637 | 31,114 | 5.402.372 | 4.089.096 | 296.595 |
| Vollbudget, Kante | 602,225 | 76,512 | 74,084 | 15.082.708 | 11.038.744 | 643.635 |
| Vollbudget, Ecke | 1.109,394 | 136,327 | 131,323 | 27.412.026 | 19.754.600 | 944.831 |
| Vollbudget, gleiche Ecke | 886,942 | 0,003 | 0,002 | 0 | 392 | 22 |

Der Hauch trägt 0,009977934 m² ab. Hier kostet die Aufteilung gegenüber der Referenz 0,059 ms zusätzlich. Das UFO bietet beim Arbeitsimpuls 100 m² je 0,1 s an. Der erste Treffer in der Mitte räumt 99,999999350 m². Bei erneutem Heizen wandert der Abtrag nach außen. Für den Belastungstest erhält der Kegel das volle Budget von π × 20² m² pro Aufruf. An der Ecke entfallen auf 1.256,619343058 m² insgesamt 107.730 gespeicherte Kacheln und 344.832 Byte reine Mischdaten. Beim Hovercraft-Hauptgerät sank der zusätzliche Spitzenbedarf von 10.193.824 auf 825.288 Byte.

Das Beispiel misst die Einzelzeiten mit `Instant`. Für die Prozesswerte unten das jeweilige fertige Programm direkt starten. Unter Windows `GetProcessTimes` für Benutzer- plus Kernelzeit und `GetProcessMemoryInfo` für den Spitzenwert des residenten Arbeitssatzes abfragen. Die Abtastung erfolgte alle 5 ms. Die Prozesswerte umfassen Laden, Bilanzkontrollen, Ausgaben und Freigabe. Die Referenz beendet nur 20 von 25 Operationen erfolgreich. Die neuen synchronen und portionierten Aufrufe liefern in allen 25 Fällen übereinstimmende Flächen, Zellzahlen, Kachelzahlen und Deltagrößen.

| Reihe | CPU in s | Verstrichen in s | Arbeitssatz in Byte | Portionen | Über 1 ms | Längste Portion in ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Alt | 4,016 | 4,147 | 37.933.056 | – | – | – |
| Synchron | 0,438 | 0,446 | 33.267.712 | – | – | – |
| 16er | 0,438 | 0,463 | 33.304.576 | 138.993 | 0 | 0,5043 |
| 16er mit `--sustain` | 2,906 | 2,934 | 34.570.240 | 424.655 | 0 | 0,4602 |
| 16er mit `--long-track` | 19,172 | 19,217 | 56.881.152 | 1.481.591 | 1 | 1,3844 |

Die Standardreihen zeigen die Mediane der drei Prozessläufe. Die Zahl der Portionen ist über alle drei Läufe summiert, die längste Portion ist das Maximum. Beide langen Programme enthalten auch die Standardfälle.

Beim ruhenden Eckkegel räumt Impuls 13 noch 56,619344129 m² in 150,204 ms. Impuls 14 erhält null. Die ersten 24 bewegten Ecktreffer kosten im Median 40,190 ms, höchstens 41,864 ms. Mit wachsender Überlappung sinkt die Zahl der noch aktiven Kacheln unter die frühere Zellgrenze. Hier muss die Verarbeitung auch bei großen Kegeln die Zellpreise und Rundung der früher zulässigen Teilbudgets erhalten.

| Fahrt mit je 64 Impulsen | Median in ms | Maximum in ms | Über 100 ms | Kacheln am Ende |
| --- | ---: | ---: | ---: | ---: |
| Schräg | 98,984 | 133,894 | 31 | 342.903 |
| Kante | 94,190 | 120,150 | 13 | 279.292 |
| Ecke | 128,428 | 150,579 | 39 | 472.406 |

**Kein garantierter 10-Hz-Durchsatz.** 83 von 192 vollständigen Impulsen überschreiten das Arbeitsintervall. Die Portionierung erlaubt dem Host, die Arbeit zu unterbrechen. Ein synchroner Aufruf im Spielthread könnte den Bildaufbau weiter spürbar anhalten.

Die 64 Eckimpulse hinterlassen 34.957.680 Byte zusätzliche Heap-Belegung nach Freigabe von Beleg und Vorzustand, davon 1.338.624 Byte Mischdaten. Pro Impuls kommen kurzzeitig bis zu 8.027.672 Byte hinzu. Das größte einzelne Delta dieser Spur umfasst 236.509 Byte. Den gebuchten 6.399,999993682657 m² stehen 6.399,999993682384 m² rekonstruierte Fläche gegenüber. Die größte Abweichung am Ende der drei Fahrten beträgt 2,73 × 10⁻¹⁰ m² bei einer Toleranz von 1,28 × 10⁻⁸ m².

## Grenzen und nächste Integrationsschritte

- Die [Laufzeit](../../examples/forest_planet_global_play.rs), die Profile und alle Speicherpfade sind unverändert. Die bisherige Flotte startet weiterhin mit `waldflotte.face_resolution = 32768`. Die Kernintegration muss neue gemeinsame Welten gezielt an die eine feine `FrostSurface` binden. Bestehende Welten behalten Profil, Version und Geometrie.
- Die Messung endet mit der Frostquittung. Die anschließende [Regionsaufteilung](../../src/forest_planet/receipt_regions.rs) prüft Zellen einzeln. In drei separaten Läufen des Ecktests brauchte `partition_delta` allein im Median 292,060 und 299,413 ms für 2.217.093 bzw. 2.205.070 geänderte Zellen. Diese Arbeit ebenfalls in der Hostwarteschlange einplanen und den Nachzustand bis zum Abschluss der Zuordnung festhalten. Aufwendige Kopien, Speichern, `merge_delta` und Transport laufen weiter synchron.
- Der [Transport](../../src/forest_planet/transport.rs) begrenzt Deltas auf 400.000 und Snapshots auf 1.000.000 Kacheln sowie eine Hostnachricht auf 64 MiB. Die Schrägfahrt überschreitet die Kachelgrenze nach 18,7 s ununterbrochener Arbeit gemäß Profilzeit. Vor langen gemeinsamen Fahrten braucht der Wiedereinstieg eine Lösung für größere Stände.
- Der vereinbarte Umfang endet beim CPU-Kern. Ein durchgängiger Fahrzeuglauf im Spieleinstieg mit Framezeiten, Darstellung, realer Netzwerkverbindung und Wiedereinstieg auf zwei Rechnern gehört noch zur Integration. Playtest-Feedback ausstehend.
