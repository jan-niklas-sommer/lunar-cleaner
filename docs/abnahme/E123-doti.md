# E123 · Produktionsdaten aus bestätigten Hostereignissen

Teilstand ab bab6ff2. Keine zusätzliche Wallet, Spielmasse, Simulationsuhr, Netzwerk- oder Save-Schemaänderung. Zentraler Anschluss: `mod stats;` und `stats::ProductionStatsPlugin` einmalig mit bestehendem Session-, Ice- und Ledger-Plugin registrieren. Die Ressource `stats::production::ProductionStats` bietet die tatsächlichen Auswertungen für künftige UI/Graphen.

## Datengrundlage

- Momentaufnahme im produktiven, autoritäts-/pausengefilterten `SimSet::Tools` vor Abtrag; Auswertung einmal in `SimSet::AfterThaw` nach verbuchter Wirtschaft. Nur eine Vorfassung je realem Simulationsschritt. Solo-Pause und Gast laufen nicht in diese Sammlung; ein pausierender Koop-Host simuliert weiter, wie zuvor.
- Volumen: Nur neue korrespondierende E101-`VolumeReceipt.seq` + identischer gespeicherter Buchungsbeleg + tatsächlich bestätigte `VolumeDelta` akzeptieren. Echte Gesamtvolumina/Materialbeträge aus der Quittung; die einzelnen bestätigten Cause-Materialmengen verteilen diese Beträge. Abschlussbonus folgt dem tatsächlichen letzten Abschluss-Cause. Unbezahlter Rest bleibt als Volumen erkennbar. Keine Rasterzelle nochmals schätzen oder auszahlen. Unterschied zwischen Quittung und tatsächlich repräsentierbarem Kontozuwachs/Carry wird explizit angezeigt, nicht künstlich durch Buchung korrigiert.
- Flächenaltwelt: m², tatsächliche `TickThaw`, vorhandene eingefrorene Economy-Parameter. Bestätigung gegen wirkliche Ledger-Erhöhung, Abschlusszähler und Eisflächenänderung. Kein Umschreiben in m³.
- `actors` ist disjunkt (Player, Vehicle-ID, Robot-ID, Dev). Persönliche Sicht `players` enthält zusätzlich die von einem Spieler tatsächlich gefahrene Maschine **im betreffenden Quittungstick**, nicht deren früheren Output. Maschinenidentität bleibt beim Helfer-/Fahrerwechsel stabil. Teamwerte addieren persönliche Sicht nicht nochmals. Größter Treffer bedeutet hier ausdrücklich größter bestätigter Cause-Tick-Batch, da die Physikquittung mehrere ursprüngliche Angebote in einem Tick zusammenfasst. Kein erfundener exakter einzelner Projektiltreffer.
- Arbeitszeit = Tick mit tatsächlichem bestätigtem Abtrag; Stillstand = beobachteter Simulations-Tick ohne Abtrag für Team bzw. verbundenen Spieler/vorhandene Maschine. Kein Offline-Idle für getrennte Spieler. Blockierte oder thermisch angesammelte Aufheizung ohne neues Volumen gilt in dieser Anzeige als nicht produktiv. Teamkonto und Baseline stets klar getrennt von beobachteten Einnahmen: nach Laden startet der lokale Zeitverlauf ohne Wiederholung alter Belege, und der vorhandene Gesamtverdienst bleibt als Baseline/Bilanz erhalten. Keine ungeprüfte Lifetime-Zurechnung unter neuer Save-/Wire-Schema.
- 512 explizite Cause-Konten, Mehrmengen im sichtbaren Overflow-Konto; Teammengen bleiben vollständig. Keine erfundenen Zeitwerte für nicht einzeln erfasste Maschinen. Letzte volle Simulationssekunde pro Konto; Teamhistorie 120 Sekundenspalten, ältere Spalten zu höchstens 120 Minutenfenstern verdichtet. Keine wachsende Liste aller Ereignisse; kumulative Werte kompensiert summiert. Keine dauerhaften Netzwerk-/Savelaständerungen.

## Regressionspfade und offene Abnahme

`cargo test --locked e123_`:
1. Produktions-IcePlugin/E101 mit tatsächlichen gleichzeitig wirkenden Wärmeangeboten von zwei Personen, echter Quittung, Wiederholung, Gast-/Solo-Pausengrenze, Verbunden-Flag-Wechsel, gezielte tatsächliche Maschinenquittungen bei verändertem Fahrersitz und Snapshot-Baseline. Test benutzt reale Spiel-Buchung und kleine synthetische Szene, kein tatsächlicher Zweitrechner-Transport und keine Fahrphysik-Abnahme.
2. Tatsächlicher V1-Flächenpfad IcePlugin→LedgerPlugin; erneutes Auftauen derselben Stelle, m², begrenzte Zeitverdichtung.
3. Reale E101-Buchung auf modellierten bestätigten mm×Zellen-Deltas: Bonus-Eigentümer, Restzahlung an/aus, Ablehnung unvollständiger Ursachenaufteilung.
4. Sekundenspalten/kompensierte Summierung kleiner Beträge.

Der gemeinsame Cargo-Lauf und Anmeldung in main.rs gehören zum zentralen integrativen Buildslot. Physischer/live Zwei-Spieler-Rejoin, tatsächliche längerfristige Belastungsmessung und spätere Stats-UI sind nicht hierdurch nachgewiesen. Keine Native-/GPU-Abnahmeserie gestartet. E114-Abhängigkeit bleibt bestehen; Produktionscode vorbereitet, die formale Erledigung nicht vorweggenommen.
