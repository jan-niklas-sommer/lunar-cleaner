# E192 · überprüfte Rechenfälle und Referenz

Basis: feature/e192, Ausgangsstand `43872f2`. Originalprofil `assets/balancing.toml`, SHA256 `d3b588cb4d2fc5ec761422293648fe13c3e7515577fce6c1375ac84f98049636`. 50.265.482,46 m², 4.842 Felder, mittlere Feldfläche 10.381,140532 m², davon 98 % direkte Arbeit bis Autoabschluss. Keine Anpassung der Spielwerte.

## Handrechnung

Startbudget 0,01, Atempreis 0,01 ⇒ verbleibend 0,00. Preis Feuerstein/Stahl = 0,30, Atemrate 0,01 m²/s, Erlös 1/m². Ohne Weg, Pausen, Überschneidung, Bonus und Zufall:

- Solo 0,30 / (0,01 × 1) = **30 s**, 0,30 m², 0,00 Endkonto, 0,31 Gesamtausgaben inkl. Atem.
- Duo dieselbe einmalige Freischaltung, zwei Spieler, keine Überschneidung ⇒ **15 s**, gleiche 0,30 m²/Geld/Ausgaben. Bei 50 % Überschneidung des zweiten Spielers ⇒ **20 s**, bei 100 % ⇒ 30 s.
- Solo 20 m Weg bei 4 m/s, 1 s Einrichten, Aktivität 50 %, persönliche Überlappung 20 %, Kaufpause 0,4 s ⇒ **81,4 s**: 5+1+0,30/(0,01×0,5×0,8)+0,4.
- Separater synthetischer Rechenfall: 1 m² exakt pro Feld, 0,5 m² direkt, 4/6/8 Bonus, 2 vollendete Felder, je 1 s Transfer, 120 s Zeit ⇒ 1,18 m² direkte und 1 m² automatische Fläche, 10 Bonus, 12,18 Endkonto bei bezahltem Rest / 11,18 ohne. Am dritten Feldabschluss erfolgte genau einmal der Bonus 8. Alle Werte über Unit-Tests geprüft.

## Vergleich gegen echte Spielmessung

[Original E77-Protokoll](../../docs/abnahme/e77-polish/first-minute.txt), [E88-Aufnahme](../../docs/review/e88/normal-first-minute.md), [E91 inklusive Fehlversuch](../../docs/review/e91/progression/review.txt). E77 native Soloaktion, normale Weg-/Mauseingabe, echter erster Atem und Kauf am normalen mobilen Katalog. Teamgeld **0,30000** bei 35,009 s, Kauf aus echtem Einkommen bestätigt bei **35,364 s**. Vor dem Kauf keine Hexboni und keine künstliche Finanzspritze.

`python -B tools/simulation/verify_first_minute.py` liest Zeitstempel und Kontobeträge aus diesem Log. Prüfung 26.12.2026:

| Rechnung | Kaufzeit s |
| --- | ---: |
| Ideal ohne Weg/Kaufdauer | 30,000 |
| Aus Stationsmaßen, 1,5 s Setup, 0,35 s Kaufdialog, volle Aktivität, ohne Überlappung | 36,946 |
| Fixture-Eingangsgrößen: gemessene Zeit bis zum ersten Atem 5,927934 s und Kaufverzögerung 0,355 s, kontinuierliche mittlere Atemrate | 36,283 |
| Tatsächlicher E77-Kauf | **35,364** |

Die **0,919 s** Differenz liegt innerhalb des 1-s-Impulsintervalls (der erste Impuls erfolgt unmittelbar, das Modell integriert die mittlere Rate). Weg und Dialog aus dem Log sind **kalibrierte** Inputs, keine unabhängige Prognose. Der aus Geometrie abgeleitete, nicht angepasste Lauf weicht um 1,582 s ab. E88 und zwei erfolgreich ausgeführte E91-Läufe meldeten Kauf bei 36,211 / 36,233 / 36,203 s. E91 `0201-first-attempt` endete ohne kaufbaren/kaufgetätigten Fortschritt nach 66,005 s; das belegt eine reale Grenze: Ziel-/Bedien-/Trefferfehler werden vom aggregierten Modell nicht vorhergesagt. Keine Extrapolationsvalidierung für spätere Mechaniken, menschliche Aktivität, Fahrzeuge oder Koop.

## Szenario- und Runtime-Check

Gleicher Seed 0, 7.200 s, übrige CLI-Standardannahmen:

| Spieler | Regel | Erster Kauf s | Kleiner Roboter s | Abgeschlossene Hexe |
| --- | --- | ---: | ---: | ---: |
| 1 | instant | 42,837 | 1956,339 | 163 |
| 1 | save | 42,837 | 895,998 | 154 |
| 1 | automation | 42,837 | 841,812 | 149 |
| 2 | instant | 26,183 | 1065,701 | 307 |
| 2 | save | 160,839 | 976,748 | 292 |
| 2 | automation | 160,839 | 813,444 | 261 |

Sparen/Automation-Duo überspringen den Feuerstein in diesem Modell zugunsten einer späteren Freischaltung. Ein früher Roboter ist hier nicht automatisch die beste Entscheidung: die aufgegebene Handwerkzeug-Leistung und Zuweisungszeit zahlen sich im angenommenen Horizont nicht aus. Das ist ein Anlass für Spieltests, keine Empfehlung zur Änderung der Originalpreise.

1000 getrennte Szenarien (abwechselnd Solo/Duo, alle drei Kaufregeln, Seed 0–999, Aktivität = .4+.6×(Seed mod 11)/10, `include_events=False`) in **0,792 s** auf dem lokalen Windows-Rechner; alle endeten am vorgegebenen 2h-Horizont. Kein isolierter Benchmark und keine Aussage über Bevy-Spielperformance. E193 muss zusätzlich Szenarien ohne Aktivität / mit massiver Überlappung untersuchen, damit echte Modellblockaden separat sichtbar werden.

Regressionen: **9 Tests erfolgreich** (`python -B -m unittest discover -s tools/simulation -p test_progression.py -v`), einschließlich einmaliger Teamfreischaltung, 0/50/100 % Duo-Überlappung, Autoabschluss mit/ohne Restlohn, Bot-Zuweisung und -Inaktivität, Abbruch am exakten Kaufgrenzpunkt, Ankunftsvoraussetzung, deterministische Wiederholung, Shop-Pause, Kontobilanz, fehlende/inkonsistente/unbekannte Profile, nicht modellierte Kandidaten. Keinen Spielbuild geändert: standalone Rechenwerkzeug. Spielnachweis durch bereits vorhandenen echten Input-Lauf; kein neuer Spieltest als solcher ausgegeben.
