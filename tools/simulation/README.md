# E192: Spielstunden als wiederholbare Szenarien

Der Simulator untersucht die frühe Werkzeugleiter und Roboterentscheidungen, nicht echte menschliche Spielzeit. Er liest **eine vollständige balancing.toml** (kein Save-/Export-Weltprofil) und nutzt die vorhandenen Leistungs- und Rasterformeln aus [tools/balancing.py](../balancing.py). Alle Änderungen sind nur CLI-Parameter oder Rechenzustand. Die Original-TOML und die Rechenhilfe werden nie geschrieben. Keine Abhängigkeiten über Python 3.11+ hinaus.

## Loslegen

Aus dem Repository-Stamm, PowerShell oder Shell:

~~~sh
python -B tools/simulation/progression.py --players 1 --duration-s 7200 --strategy instant --seed 42
python -B tools/simulation/progression.py --players 2 --duration-s 7200 --strategy save --activity .65 --duo-overlap .18 --seed 42
python -B tools/simulation/progression.py --players 2 --duration-s 7200 --strategy automation --seed 42
python -B tools/simulation/progression.py --profile assets/balancing.toml --strategy automation --format json --summary-only
python -B tools/simulation/progression.py --activity 1 --hand-overlap 0 --variation 0 --setup-s 0 --start-walk-m 0 --purchase-delay-s 0 --target feuerstock
~~~

`--help` listet alle Annahmen. JSON mit `--format json` enthält den Profil-SHA-256, alle Replay-Parameter, tatsächlich angewandte Seed-Werte, Startbudget, Erwerbspreise, Kaufzeitpunkte, Arbeits-/Reise-/Bedienzeiten, direkte und automatisch bezahlte Fläche, Hexbonus, Endkonto und Abbruchgrund. `--summary-only` lässt nur die allgemeine Ereignisliste weg; die Käufe und aggregierten Ergebnisse bleiben vollständig. Ein Wert 0 beim Kaufzeitpunkt „atem“ bedeutet: beim Teamstart bereits bezahlt. `--target` beendet bei einem tatsächlich getätigten Kauf; es zwingt die gewählte Strategie nicht zu diesem Kauf.

## Das Modell

- **Gleicher Start für Solo/Duo:** einmal Atempreis abziehen, ein gemeinsames Teamkonto. Werkzeuge sind einmalige Teamfreischaltungen; beide Spieler wählen nach Kauf das leistungsstärkste bereits freigeschaltete Werkzeug. Breite und Reichweite sind Formatparameter, keine real simulierten Treffer.
- **Arbeitsrate:** nominelle Werkzeugleistung × aktiv genutzter Zeitanteil × (1 − persönliche Trefferüberlappung). Beim Duo trägt der zweite zusätzlich den Faktor (1 − Duo-Überlappung). Seed-Variation multipliziert den angegebenen Aktivitätsgrad beider Spieler und der Roboter jeweils mit unabhängigem Faktor in [1 − variation, 1 + variation], begrenzt auf 0..1. Pro Verlauf bleiben diese Faktoren konstant. Spieler 1 und Roboter behalten für gleichen Seed die gleiche Zufallsziehung bei Wechsel Solo↔Duo. Das sind Szenarien, kein geschätztes Bevölkerungsmodell.
- **Wege:** Stationsspawn aus Rampen- und Deckmaßen abgeleitet (Spawn Z = Decklänge/7; zur Deckkante, schräge Rampe, ein Meter offenes Eis). `--start-walk-m` ersetzt nur die angenommene Distanz. `--setup-s` für Orientierung und Anlauf vor Beginn. Zwischen gemeinsamen Arbeitsfeldern standardmäßig 10 % der Wurzel aus mittlerer Hexfläche als lokaler Transfer; `--field-travel-m` ändert die Annahme. Während Weg, Kaufdialog und Zuweisung arbeitet niemand. `--activity` gilt zusätzlich für die vor Ort verbrachte Arbeitsphase. Keine Weg- oder Weltteleportation.
- **Hexe:** `feldzahl` aus bestehender Rechenhilfe, Oberfläche 4πr², gleich große mittlere Hexfläche. Alle arbeiten gemeinsam an einem Feld, Überschneidungen werden durch die Raten modelliert. Beim eingestellten Prozentwert wird das verbleibende Feld automatisch frei; nur vergüten, falls TOML dies erlaubt. Bonus Nr. n = Grundwert + (n−1) × Anstieg. Kein Überlauf zur Nachbarschaft und keine doppelte Bezahlung; getrenntes Konto für direkte Fläche, Rest, Bonus. Reale Polygonflächen, Rasterzellen, geschossweise Einschläge und zufällige Navigationsstrecken sind abstrahiert.
- **Roboter:** Preis und Breite × Tempo aus TOML. Aktuelle Platzierung muss im Spiel in Reichweite, außerhalb der Homebase erfolgen; im Modell erst nach Ankunft am offenen Eis. Nach Kauf Zuweisung (Dauer `--robot-assignment-s`), Arbeit mit eigener Aktivität/Überlappung; nach Feldabschluss inaktiv bis nächster Ankunft und Zuweisung. Kein freier unbegrenzter Roboterbestand: `--robot-limit-per-kind` (Standard 1, 0 deaktiviert). Das Spiel hat für diese beiden Roboter keine Tank-/Akku- oder Verbrauchsparameter; dem Fahrzeughelfer wird nicht einfach kostenfreie Leistung angerechnet. Bedienpausen aller Beteiligten sind konservative Teamannahmen.
- **Ereigniszeit:** exakt bis Kauferschwinglichkeit, Feldabschluss oder Horizont; keine 60-Hz-Schleife. Physik-Impulse werden als durchschnittliche Rate integriert, deshalb kann erster Atemkauf bis ca. ein Atemintervall später erscheinen als im Spiel.
- **Fahrzeuge, Ausbau, Jetpack, Netz, Helfer:** bewusst *nicht* modelliert, da Fahrerwahl, Tanks, Versorgung, Bauvoraussetzungen und Verkehrswege nicht ohne separate Zustands-/Versorgungsrechnung validaussagbar sind. Diese Artikel werden als `not_modelled` getrennt geführt, niemals fälschlich als unerreichbar oder unattraktiv. Wegen dieser Grenze besonders die späteren Stunden nur als Hypothese zur Werkzeug-/Roboterkurve verwenden. Der Simulator verändert keine Spielregeln.

## Strategien (keine optimale Lösung garantiert)

| Regel | Entscheidung | Konsequenz |
| --- | --- | --- |
| `instant` | Günstigstes strikt leistungssteigerndes ungekauftes Handwerkzeug, sofort bei Budgetdeckung. Danach verfügbare Roboter. | Regelmäßige kleine Verbesserungen, kein gezieltes Überspringen. |
| `save` | Bei jeder Entscheidung prognostizierten Mehrerlös über `planning_s` minus Preis berechnen. Finanzierung über aktuelle Direktflächenrate; Kosten der Kauf-/Zuweisungspause abziehen. Beste positive Option zurücklegen, sonst nächste erreichbare wirksame Option. | Zwischenstufen können absichtlich ausgelassen werden. |
| `automation` | Bevorzugt ersten Roboter je Typ, wenn er innerhalb `planning_s` bezahlbar wird. Sonst gleiche Heuristik wie save. | Früher selbständige Arbeit, kann teure Zwischenzeit und Zuweisungskosten bedeuten. |

Die Heuristik kennt zukünftige Bonuszahlungen absichtlich nicht; tatsächliche Hexbonus-Einnahmen fließen beim Abschluss normal ins Konto. Sie rechnet für Kauf-Rangfolge mit dem momentan angenäherten Direktflächenlohn; keine Vollspiel-Optimierung. Die Parameter sind sichtbar. Kaufprotokoll nennt Preis, monetäre Restmittel, marginale effektive m²/s und die theoretische reine Arbeits-Amortisation in Sekunden (ohne Reise und zukünftige Boni). Für Engpässe siehe `time_working_towards_s`, `end_goal.gap`, `candidate_status`. `never_affordable` bedeutet nur, dass das beobachtete Teamkonto in diesem konkreten Lauf niemals den betreffenden Modellpreis erreichte; nicht, dass der Kauf in einem anderen Verlauf unmöglich wäre.

## Abnahme / Erweiterung

[Mess- und Handvergleich](E192-acceptance.md) · `python -B -m unittest discover -s tools/simulation -p test_progression.py -v` · `python -B tools/simulation/verify_first_minute.py`.

E193-Schnittstelle: `from progression import load_profile, Assumptions, simulate, STRATEGIES` (direkt aus `tools/simulation`, oder den Ordner zum Importpfad hinzufügen). Profil je Datei einmal laden, wiederverwenden. `simulate(profile, Assumptions(...), include_events=False)` liefert ein JSON-kompatibles dict mit stabilen Schlüsseln. Inputhash und Parameter vollständig speichern; Ausreißer exakt mit demselben TOML-Hash und den Replay-Parametern wiederholen. Keine Änderungen an Profilen durch E192.

## E193: Balance Lab (Batch und visuelle Auswertung)

[Offline-Balance-Lab öffnen](out/e193/E193-Report.html) · [CSV](out/e193/E193-Runs.csv) · [Methodik und Abnahme](E193-acceptance.md).

`python -B tools/simulation/sweep.py` vergleicht 2.976 Szenarien aus den beiden eingefrorenen Profilen unter `profiles/`, darunter 96 klar getrennte Stressläufe. Der Report filtert alle Charts und Kaufstatistiken, zeigt Zeitachsen, gepaarte Einkommensdifferenzen, Einzellauf-Replay und kann die Auswahl als CSV herunterladen. E193 bleibt das Flächenmodell: neue `eisschichten`-/Volumenabschnitte sind ausdrücklich nicht modelliert. `--sample-times 0,60,120` in `progression.py` ergänzt exakte beobachtete Kontostände, ohne Szenariobuchungen zu verändern.

## E232: Korrigierter Simulatorbericht

[Aktueller Bericht](out/e232/E193-Report.html) · [Änderungen, A/B-Belege und Prüfkommandos](E232-acceptance.md). Neue Ausgaben landen standardmäßig in `out/e232/`, nicht im historischen E193-Ordner. Für eigene Parameter `--out <eigener-ordner>` verwenden.

Während einer Kauf-/Zuweisungspause entfällt im Modell der Umsatz des **gesamten Teams**, inklusive bereits aktiver Roboter. Für eine Kaufentscheidung zählt deshalb der Kontounterschied zum unveränderten Weiterarbeiten. Ein Roboter ist bei `--robot-limit-per-kind 0` durch Annahme deaktiviert; ein nicht erreichter Preis ist ein eigener Status, ebenso ein in diesem Profil nicht modellierter Artikel. Der Sweep übernimmt den Einzelstatus ohne Nachkorrektur. Damit bleibt die Bedeutung im Einzelreplay, CSV und HTML gleich.
