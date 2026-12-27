# E232: Simulator-Teilabnahme (kein Volumen-Playtest)

**Ergebnis:** Die Heuristik bewertet die Kaufpause gegenüber einem Team, das weiterarbeitet. Einzel-CLI, Batch, Offline-HTML und CSV teilen sich dieselbe Einstufung für ungekaufte Werkzeuge und Roboter. Diese Prüfung deckt **nur das Simulationswerkzeug** ab. Sie ändert keine Preise und schließt E232 nicht: UI/Host-Preisvergleich und exakte Weltprofilgrenzen gehören zum Kernteam, E194 zur späteren Kalibrierung der Volumenwirtschaft.

## Was vorher falsch war

Bei 100 Geldeinheiten/s Bestandsleistung, +10/s neuer Leistung, Preis 20, Planung 10 s und 2 s Kauf-/Zuweisungspause ergab die alte Heuristik **+60**. Tatsächlich gewinnt der Kauf 8 × 10, kostet aber 2 × 100 Bestandsumsatz und den Preis 20: **−140** gegenüber Weiterarbeiten. Ohne Pause sind es **+80**. Die Regression vergleicht geschätzten Nettowert mit den Kontoständen zweier echter Ereignisläufe für Solo und Duo, inklusive Teilpausen und Transaktionen genau am Horizont.

Der Einzelreplay konnte einen per Limit gesperrten Roboter als nie bezahlbar ausweisen; der Sweep hat das separat korrigiert und zusätzlich Null-Arbeitsrate als Kaufverbot ausgelegt. Jetzt kommt der Status ausschließlich aus `simulate()`: **Limit 0** ist deaktiviert, auch wenn zu wenig Geld vorhanden ist. **Limit > 0** mit zu wenig Einkommen ist nicht das gleiche wie ein Kaufverbot. Ob ein Produkt für ein Profil überhaupt modelliert ist, wird weiterhin getrennt ausgewiesen.

## Gezielter A/B-Gegencheck

Ausgangsprofil A, Kohorte N72, 2 Spieler, Automation, Seed 0. Bei gleicher Dauer ändert sich ausschließlich das Mengenlimit pro Robotertyp. Der beobachtete Status ist jeweils für kleinen und großen Roboter identisch:

| Laufzeit | Limit 0 | Limit 1 |
| --- | --- | --- |
| 5 s | deaktiviert | nie bezahlbar |
| 7.200 s | deaktiviert | beide gekauft |

~~~sh
python -B tools/simulation/sweep.py --replay A-N72-P2-automation-S000 --seeds 1 --stress-seeds 1 --duration-s 5 --robot-limit-per-kind 0
~~~

Für die anderen Zellen nur Dauer oder Limit ersetzen. Jeder Replay enthält die kanonischen Zustände in `result.candidate_status`, die nach Produktreihenfolge angeordneten Werte in `row.status` und einen eigenständig ausführbaren `progression.py`-Befehl. Der automatische Regressionstest erzeugt je Limit einen vollständigen 5-s-Bericht mit 72 Läufen, vergleicht HTML mit CSV und ruft die Einzel-CLI als eigenen Prozess auf.

## Reproduzierter Gesamtbericht

[Offline-Balance-Lab](out/e232/E193-Report.html) · [CSV](out/e232/E193-Runs.csv) · [Manifest mit Profil- und Implementierungshashes](out/e232/E193-Manifest.json) · [Prüfergebnis](out/e232/verification.json) · [Browserprüfung](out/e232/proof/browser-smoke.json).

2.976 Lauf-IDs wie beim [historischen E193-Bericht](out/e193/E193-Report.html), darunter 2.880 produktive und 96 gezielt stillstehende Szenarien; 16 Kontostände je Lauf. HTML-/CSV-Zustände und finales Ledger wurden für jeden Lauf geprüft; vollständige Neuerzeugung liefert identische Bytes für HTML, CSV, Summary und Manifest. Zwei Gegenprofile für den langsamsten Erstkauf und ein echter Stillstand wurden zusätzlich per Einzel-CLI wiederholt.

Bei gleichen IDs und Eingangsprofilen ändern sich gegenüber E193 genau **zwei** Kaufprotokolle (`A-N95-P1-save-S030`, `B-N95-P1-save-S030`), nicht die übrigen 2.974. Die Kategorisierung ändert sich in **96 Stressläufen**: Stillstand allein ist keine Deaktivierung durch das Mengenlimit. Die neue Rechnung ist keine allgemeine Einkommensoptimierung. Sie schätzt den lokalen Kaufvorteil innerhalb des Planungshorizonts, ohne kommende Feldboni oder weitere Entscheidungen vorwegzunehmen.

Chrome hat den echten lokalen Report bei 1440 × 1080 und 390 × 844 geöffnet. Kaufleiter, Filter, Charts, Einzel-Replay und gefilterter CSV-Download bestanden; kein horizontaler Seitenüberlauf. [Kaufleiter](out/e232/proof/desktop-upgrades.png) und [mobile Ansicht](out/e232/proof/mobile-overview.png). Die E193-Präfixe benennen das unveränderte Dateiformat; nur `out/e232/` enthält die neuen Ergebnisse.

### Wiederholen (Repository-Stamm)

~~~sh
python -B -m unittest discover -s tools/simulation -p "test_*.py" -v
python -B tools/simulation/sweep.py --out tools/simulation/out/e232
python -B tools/simulation/verify_sweep.py --out tools/simulation/out/e232 --proof tools/simulation/out/e232/verification.json
python -B tools/simulation/browser_smoke.py --chrome "C:/Program Files/Google/Chrome/Application/chrome.exe" --report tools/simulation/out/e232/E193-Report.html --out tools/simulation/out/e232/proof
~~~

Beide TOMLs sind eingefrorene Modellprofile, keine geänderte Spielkonfiguration. Weder alte noch neue Ergebnisse ersetzen einen Test im Spiel. E193 bleibt als damalige Abnahme unverändert.
