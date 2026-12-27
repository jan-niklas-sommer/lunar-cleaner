# E111 · Was der Volumenrechner belegt

Die Vorschau aus `tools/balancing.py --volumen-balance` liest die zentrale TOML. Sie belegt **keine Spieldauer** und verwendet weder den alten Flächenlohn noch E193-Flächenläufe als Ersatz für Volumenmessungen.

| Vorher reproduziert | Korrektur im Bericht |
| --- | --- |
| Tiefgletscher: Atem und Funke standen beide mit `0.00` Geld/min da. Das sah nach wertlosen Werkzeugen aus. | Der **Vollabtrag** ist gesperrt. Schichtweise, ohne die Sperre zu überspringen, sind pro 1 m² ideal **8,17 m³ / 282,25 Geld** vor Schwarzeis (Atem) bzw. **9,37 m³ / 402,25 Geld** vor Kristalleis (Funke) erreichbar. Es handelt sich um den Bestand einer Beispielsäule ohne Feldautomatik, nicht um eine unbegrenzte Einkommensrate. |
| Bei einer abweichenden Kalibrierung mit 1,5 Mikro-SWE je Feuerstein-Schlag alle 0,25 s sagte die Vorschau 6 Mikro-SWE/s vorher. | Wie `src/tools/thermal.rs::tool_emission`: je Schlag bzw. Geschoss runden, erst danach durch das Intervall teilen. Hier **2 × 4 = 8 Mikro-SWE/s**. Dauerwerkzeuge runden die Sekundenleistung; zu kleine positive Angebote werden nicht als nutzbare Leistung verkauft. Kein Spielwert geändert. |
| Prozent und Wirkungsgrad wurden als kontinuierliche Werte behandelt, obwohl die Spielschwellen gerastert sind. | Wie `src/planet/excavation.rs`: Effizienz und Abschluss mit Millionstel-Auflösung. Beispiel: 99,99996 % runden auf vollständigen Abtrag, daher kein Automatikrest. Zelltreffer, Laufwege, Überlappungen und das tatsächliche lokalspezifische Restmaterial sind ausdrücklich **nicht** modelliert. |

## Gezielt nachprüfen (Python 3.11+, keine GPU)

~~~text
python -B -m unittest discover -s tools -p test_volume_balance.py -v
python -B tools/balancing.py --schichten
python -B tools/balancing.py --volumen-balance
python -B tools/balancing.py --volumen-balance --radius-m 12 --hex-ziel-m2 100
~~~

Alle sechs isolierten CPU-Fälle und alle drei Berichtsaufrufe liefen erfolgreich. Die Fingerprints von `feldzahl` und `leistung` stimmen mit `spec.calculator_formula_hashes` im [E232-Manifest](../../tools/simulation/out/e232/E193-Manifest.json) überein. Kein Sweep neu generiert. Gegen die vom Kernteam in `195e2ef` geprüften E232-Feldgrenzen verglichen: bei 99.004,49 idealen Feldern 98.012 reale, bei 99.004,50 bereits 100.002 und daher oberhalb des Limits.

## Übergabe und offene Grenzen

- **Frischer Schnee:** Unter optimalen getrennten Zielen 30,0 s Solo / 15,0 s Duo bis Feuerstein. Das ist eine Idealrate, keine Hochrechnung der Zeit an der Werkbank. **Gemessen** im E90-CPU-Prüfpfad (Seeds 42–44): 30,033 / 15,033 s. Die [native Einzelspielprobe](../review/e111/a1fe00d/README.md) zahlte nach 36,390 s; weitere 33,584 s bis zum wirklich bezahlten Feuerzeug. Kassenbeleg mit Dezimalrechnung nachgeprüft: 0,00224978 + 2,40515511 − 2,40 = 0,00740489. Nur das ist hier eine native Messung; kein neuer GPU-Lauf.
- **Spezialisierung/Pflichtzugang:** Der bezahlte Feuerzeugpfad erreicht alle acht Materialsorten im aktuellen Profil. Bloß positive Rate ist kein Nachweis einer angenehmen Spielzeit. Weitere Werkzeuge, Maschinen, Scanner und Versorgung sind nicht automatisch für **jeden** Seed vor ihrem ersten Missionsbedarf bewiesen. [E111-Rustprüfungen und Matrix](../volumen-balance.md) berichten tatsächlichen Schichtabtrag und Restabrechnung.
- **Flotte/V4:** [E112 bei `83c6e48`](../e112-midgame.md) belegt auf Seed 42 vier tatsächlich arbeitende, bezahlte Maschinen und konsistente V4-Wiederherstellung (57.272,52 erwirtschaftet, 44.418 ausgegeben). Die beschleunigte QA-Vorbereitung dort ist kein natürliches Kaufzeitmaß. Als weiterer konkreter Vertragsnachweis für das Kernteam eignet sich je **neuer Pflichttechnologie** der früheste sie voraussetzende Auftrag plus vorheriges normales Guthaben, Preis, Quittung und ein kontrollierter Seed, nicht ein theoretischer Verkauf des ganzen Planeten.
- **Offen:** E107/E109 und deren fachliche Integrationsgates; normal gespieltes Echtzeit-Duo nicht mit zwei disjunkten CPU-Zielstreifen gleichsetzen. E111 hier nicht schließen. Keine Preis- oder Regleränderung, kein erzwungener zusätzlicher GPU-Lauf.

## Gemeinsamer erneuter CPU-Nachweis

Kernstand `195e2ef` mit neuen E107/E108/E111-Prüfpfaden: reguläre E111-Tests **3/3 bestanden**, ignorierter `e90_multiseed_balance_probe` gezielt **1/1 bestanden**. Der Mehrseed-Lauf hat in 1,70 s CPU-Testdauer auf Seeds 42/43/44 in jeweils 4.842 Feldern Solo/Duo-Erstkauf, zweiten Kauf, identische replizierte Zustände und reale seltene Materialabträge mit dem bezahlten Feuerzeug bestätigt. In allen drei Seeds wurde je eine echte, erzeugte Kristall-, Uralt- und Alien-Eis-Säule im kontrollierten E97-Prüfpfad direkt abgebaut und ihre Zahlung bestätigt (neun direkte Belege; kein natives Such-/Steuerungszeitmaß). Die tatsächliche 98-%-Restprüfung ergab mit/ohne Restvergütung 246,88688491 / 245,42520283 Geld bei identischem Direktlohn 145,42520283 und Bonus 100,00; mit Restzahlung 1,46168208, ohne Restzahlung 0,00. Gleiche Abschluss-Tickzahl, keine erneute Vergütung alter Sequenzen. Dies ergänzt, ersetzt aber nicht die noch ausstehenden fachlichen Integrationsgates.

Reproduzieren:
~~~text
cargo test --locked --offline --bin eisplanet game::volume_balance_tests -- --nocapture
cargo test --locked --offline --bin eisplanet game::volume_balance_tests::e90_multiseed_balance_probe -- --ignored --exact --nocapture
~~~
