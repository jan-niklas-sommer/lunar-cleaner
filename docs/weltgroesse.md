# E90 — Weltgröße und Langzeitfolgen

## Konfiguration und unabhängige Varianten

Nur die TOML-Schlüssel `welt.radius_m` (m) und `welt.hex_ziel_m2` (m²) ändern;
die Werte sind unabhängig. Beim nächsten Erstellen einer neuen Runde liest das
Spiel die Datei neu ein. Hostwerte gehören zum Snapshot, die gespeicherte
Geometrie zum Spielstand. Eine vorhandene Runde wird nicht vergrößert.
Die Oberfläche ist 4 π r², die Feldzahl 10 n² + 2; n ist die nächste ganzzahlige
Rasterfrequenz zur ungefähren Zielfläche. Zwölf Felder sind Fünfecke.

```powershell
python tools/balancing.py --weltvergleich
python tools/balancing.py --radius-m 2000 --hex-ziel-m2 20000
```

| Variante | Radius m | Ziel m² | Fläche km² | Felder | Tatsächlicher Mittelwert m² |
|---|---:|---:|---:|---:|---:|
| Bisher | 1000 | 20000 | 12,566 | 642 | 19573,8 |
| Nur Radius | 2000 | 20000 | 50,265 | 2562 | 19619,6 |
| Nur Zielfläche | 1000 | 10000 | 12,566 | 1212 | 10368,3 |
| Neuer Standard | 2000 | 10000 | 50,265 | 4842 | 10381,1 |

Neue Weltfläche exakt vierfach, Felder 7,54-mal so viele, tatsächliche
mittlere Feldfläche 53 % des alten Werts. Die Rust-Tests prüfen die Kugelfläche
bis auf relative Rundungsfehler < 1e-12, gemeinsame Feldkanten bitgleich,
alle Feldzentren, zwölf Fünfecke und 256 Stichproben pro Variante gegen die
exakte Vollsuche. Die Spiel-HUDs bestätigen alle vier Rasterzahlen.

## Auswirkung bei unveränderten Wirtschaftswerten

| Variante | Gesamtbonus | Gasquellen/km² (Erwartung) | Ideale reine Schmelzzeit, 1× Raumschiff max. |
|---|---:|---:|---:|
| Bisher | 5.208.225 | 4,16 | 3,42 h |
| Nur Radius | 82.272.225 | 4,10 | 13,68 h |
| Nur Zielfläche | 18.467.850 | 7,79 | 3,42 h |
| Neuer Standard | 293.485.725 | 7,72 | 13,68 h |

Mit unveränderten 100 Startbonus und +25 je erledigtem Feld steigt letzter
Bonus von 16.125 auf 121.125, kumulierter Bonus um Faktor 56,35. Erwartete
Gasquellen einschließlich garantierter Startquelle: 388,28 statt 52,28,
räumliche Dichte 1,86-mal so hoch. Tatsächlicher Seed streut.
Bei 98 % Abschluss werden ungefähr 49,26 Mio. m² direkt geschmolzen; bei
aktivierter Restflächenvergütung 50,27 Mio. Flächenlohn ohne Ausgaben.
Die ideale Zeit mit einem bereits vollständig ausgebauten Raumschiff
bei 1000 m²/s beträgt 13,68 Stunden, bei zwei solchen 6,84 Stunden.
Das ist lediglich der geometrische Unterwert für diese Ausstattung, kein
gemessener Siegzeitpunkt; Kauf und Upgrade, Überlappungen, Versorgung,
Bauten, Roboter und echte Spielsitzungen verändern die Zeit. Wirtschaft
separat abstimmen; keine versteckten Größe- oder Preismultiplikatoren.

## Gemessene Spielstarts (vor E69/E70)

Gleiche unveränderte veröffentlichte v3 EXE, gleiche 1600×900 Startkamera,
jeweils eigene TOML, Aufruf `--solo`, `EISPLANET_PERF=1`,
`EISPLANET_REVIEW_PNG` (Screenshot nach 100 Frames, regulärer AppExit).
Windows 11 Pro, Ryzen 9 3900X (12 Kerne), RTX 2070 SUPER Vulkan,
Treiber 610.88, 31,9 GiB RAM. Samples alle 50 ms; Start bis Exit enthält
Initialisierung, Screenshot und Beenden, ist keine reine Rasteraufbauzeit.
Je ein Messlauf, Startdiagnostik des Spiels, kein FPS-Benchmark und kein p95.
Bei der Baseline trat ein einzelner Atemzug von ca. 0,01 m² auf; beide
Startbilder zeigen dennoch praktisch dieselbe Szene.
Varianten wurden neben einem Rust-Compile aufgenommen und sind nur
Geometriebelege, nicht belastbare Leistungs-Vergleiche.

| Variante | Start → Exit s | Working Set Spitze MiB | Private Bytes Spitze MiB | Bevy Frame Sample ms | Startup-Mittel ms |
|---|---:|---:|---:|---:|---:|
| Alt | 3,602 | 628,09 | 1097,59 | 13,010 | 20,552 |
| Nur Radius | 3,656 | 645,91 | 1117,70 | 13,631 | 21,329 |
| Nur Zielfläche | 3,679 | 631,79 | 1104,53 | 13,544 | 20,519 |
| Neuer Standard | 3,865 | 664,00 | 1144,13 | 13,147 | 23,426 |

[Vorher](weltgroesse-review/alt.png) · [Nachher](weltgroesse-review/neu.png) ·
[nur Radius, HUD](weltgroesse-review/nur-radius.png) ·
[nur Zielfläche, HUD](weltgroesse-review/nur-zielflaeche.png).

## Speichern, Laden und Wiederbeitritt

Mit derselben EXE isolierte Saves durch `--solo --demo --save-and-exit`
erstellt. Alte TOML: 46.229 Bytes; neue TOML: 40.299 Bytes. Jeweils
anschließend bei der **neuen TOML** geladen. Alt bleibt 642 Felder,
18.077 m² frei, Geld 18.076,95; neu bleibt 4842 Felder, 9.459,0 m² frei,
Geld 9.459,03. Beide reale Schmelzmasken bei 97,99 %, nächster Bonus
100,00, keine ungewollte Vervollständigung beim Laden.

| Save geladen | Zeit bis Screenshot und Exit | RSS Spitze MiB | Frame Sample ms |
|---|---:|---:|---:|
| Alt unter neuer lokaler TOML | 3,571 s | 614,54 | 13,272 |
| Neu | 3,683 s | 668,39 | 13,109 |

[Alter Save, HUD-Ausschnitt](weltgroesse-review/alter-save.png) ·
[Neuer Save, HUD-Ausschnitt](weltgroesse-review/neuer-save.png).
Die HUD-Ausschnitte lassen den lokalen Dateipfad des Lade-Toasts weg;
keine Farbkorrektur.

`e90_gast_uebernimmt_hostgeometrie_abschluss_und_rejoin`: echte WebSocket-
Verbindung localhost, separate Bevy-Host-/Gast-Welten. Gast hat zunächst
1000/20000 lokal; Host beginnt 2000/10000. 4842 Zentren und Flächen stimmen
bitgleich. Echter erster Join 18,196 ms, vorbereitetes Feld 19 Ticks/119,846 ms
(inklusive Transport-Polling), Snapshot der fortgeschrittenen Maske 26.691
Bytes, erneuter Join 28,246 ms und bitgleiche Maske. Simultane Atemzüge von
Host/Gast schließen exakt dieses Feld ab, Nachbar bleibt unberührt, Geld und
Bonus werden einmal gebucht; erneuter Treffer erzeugt keine Zahlung und
zweiter Join übernimmt den bereits ausgezahlten Bonus. Kein Lauf auf zwei
physisch getrennten Rechnern.

## Identischer CPU-Lastpfad

```powershell
cargo test --offline e90_ -- --nocapture
cargo test --offline e90_world_load_compare -- --ignored --nocapture
```

Vier normale Regressionstests bestanden (0,50 s), zusätzlicher Opt-in
Lasttest bestanden (0,32 s), optimiertes Dev-Testprofil, kein GPU-Rendering
im CPU-Test. Identische 90 Ticks, 28 Roboter-/Fahrzeugspuren, je 2520 Deltas
und 4704 m² real freigelegt; doppelte Spur ohne weitere Auszahlung,
Host/Gast-Maske unabhängig bitgleich, Snapshot 9653 Bytes. E30-Pfad verwendet,
kein künstlicher Schlaf oder Dummy-Zeit.

| Messwert | Alt | Neu |
|---|---:|---:|
| Rasteraufbau ms | 0,490 | 3,903 |
| Host Median / p95 ms | 0,260 / 0,378 | 0,291 / 0,426 |
| Gast Median / p95 ms | 0,253 / 0,380 | 0,280 / 0,407 |
| View CPU Median / p95 ms | 0,128 / 1,417 | 0,214 / 0,965 |
| Snapshot-Dekodierung ms | 29,247 | 21,871 |
| Feste GPU-Puffer Bytes | 53.421.088 | 46.212.960 |
| Upload Bytes gesamt | 3.426.896 | 4.025.920 |
| Upload Spitze Bytes je Update | 143.632 | 119.696 |
| Warteschlange Spitze / Nachlauf | 0 / 0 | 0 / 0 |

Erster Tick (Neuaufbau der betroffenen Schmelzmasken) war wesentlich höher
als die regelmäßig gemessenen p95-Werte: Host 28,669 → 20,103 ms, Gast
28,206 → 20,573 ms. Weltaufbau, reale Startspeicherbelegung und Frame-Sample
zeigen keine dramatische Verschlechterung; kleine Felder benötigen weniger
Pufferspeicher. Kein Grund, die Zellauflösung oder sichtbare Qualität zu
reduzieren. Sehr lange Läufe und eine vollständig weit fortgeschrittene
Welt bleiben separat zu prüfen.

## Restflächensuche, Karte und Sieg

Der Wegweiser sucht ab dem örtlichen Zentrum best-first über das
Delaunay-Netz. Ist das lokale Feld offen, ist keine globale Suche nötig.
Nach höchstens 96 besuchten Kandidaten wird auf exakte lineare Vollsuche
umgeschaltet; diese vermeidet einen großen Heap bei fast komplett
geschmolzenem Planeten. Gleichstände wählen die kleinere Feld-ID.
Ungültige alte Kartenauswahl wird ignoriert, bei vollständig freier Welt
sofort beendet. Tests vergleichen verschiedene Dichten und Richtungen
gegen exakte Vollsuche; Endspiel-Fixture setzt 4841 Felder mittels Replay
wie aus einem Snapshot, weist auf den richtigen verbliebenen Eisrest und
schmilzt das letzte Feld durch eine reale geometrische Trefferform.
Erst danach meldet der produktive Siegescheck den Sieg. Der Fenstername
zeigt beim Start/Laden die tatsächliche Radius- und Feldzahl der Runde.

## Zum Zeitpunkt der ersten Messreihe noch abzunehmen

Karte (M) visuell auf 4842 Feldern, Spielstart/Spielstand mit neuem
E69/E75/E90 integrierten Build, gezieltes Laden eines alten Saves mit
bereits ausgezahltem Bonus (Koop-Rejoin mit Bonus ist getestet).
Separate Langzeitbalance sowie der 2-PC-Koop-Plan bleiben offen.


## Integrierter E90-Nachweis

Integrierter Nachweis ergänzt: [4.842-Feld-Planetenkarte](../docs/review/e88/final/map-1280x720.png)
mit Homebase-Marke und Restflächensuche; tatsächliche zwei lokale
Spielprozesse Host/Gast/Rejoin sehen 4.842 Felder. Vier geometrische
Varianten, Messwerte, Ladeaufnahmen alt/neu mit fortgeschrittener
Schmelzmaske, 98-%-Feldabschluss, bitgleiche Netzmaske und einmaliger
Bonus einschließlich Rejoin dokumentiert. Hauptagent bestätigt echte
isolierte v1/v2→v3-Spielstandmigration; die integrierten Save-Tests
prüfen alter Radius/Zielfläche, Tempo, Kontostand und Eisbitmaske,
der E90-Netztest die übernommene bereits bezahlte Auszahlung.
Integrierte Regression 149/149 aktiv, 4 ignoriert; E90 separater
28-Spuren-CPU-Lasttest bestanden. [Qualitätsrunde](../docs/qualitaetsrunde.md)
hält tatsächliche externe 2-PC-/Langzeitbalance und humanen Sieg
ausdrücklich offen.
