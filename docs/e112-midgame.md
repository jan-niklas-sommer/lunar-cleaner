# E112 – Native Zwischenstand-Lastprobe

## Prüfziel & Status

Diese optionale, begrenzte QA prüft einen realen mittleren Spielstand auf dem eingefrorenen E90-Profil (Radius 2000 m, 4842 Felder, Seed 42). Sie ist weder Vollkampagne noch Ausdauer-/Mehrspielertest. **Noch nicht nativ ausgeführt:** Messwerte, Screenshots, Akzeptanz und Vergleich mit E105/Endspiel erst nach tatsächlichem Lauf eintragen. Keine Änderung an Produktionssimulation, Assets, Studio, Ökonomie oder normalem Spielstand.

## Start

`review_midgame::install(&mut app)` nach den gewöhnlichen Plugins in `main.rs` registrieren. Die eigenständige Opt-in-Route greift ausschließlich bei `EISPLANET_REVIEW_CASE=volume:midgame` und explizitem `--solo --volume`; kein generisches `EISPLANET_REVIEW_PNG` setzen. Den normalen Produktions-EXE-Build mitsamt dem dazugehörenden Assetverzeichnis in einer eingefrorenen Fassung verwenden. Nur mit freiem GPU-Slot und ohne bereits laufendes Spiel:

```powershell
& tools/review_midgame.ps1 -Exe <frozen>/eisplanet.exe -ExpectedSha <64hex> -Commit <commit> -RunDir <new-empty-name>
```

Das Skript prüft EXE-/Balancing-Hashes, isoliert AppData/LocalAppData und startet ausschließlich diesen Solo-Prozess in 1280×720. Es zeichnet tatsächliche Prozesswerte alle 500 ms auf und beendet ausschließlich seinen eigenen Prozess bei Timeout/fremdem Spiel. Kein Audio-/Systemzustand wird verändert. Normale Spielstarts ohne Opt-in bleiben unverändert.

## Aussage der Probe

1. Betriebsszene unveränderten Starts: sechs Sekunden echte Frame-Zeiten (nicht die E105-Spielerroute).
2. Beschleunigte Vorbereitung klar als QA ausgewiesen: reguläre TickHits → E97 → E101 mit echter Materialmenge/Vergütung; Cause::Dev ausschließlich für die vorbereitenden thermischen Testtreffer, nicht für das Arbeitsfenster. E109-Geländevermessung bestimmt reale Gas-/Rohr-/Solarpositionen; Startergas und weitere natürliche Felder liefern tatsächliche Freilegung und Finanzierung. Kein direkt gesetztes Geld, keine erfundenen Quellen.
3. Dieselbe Kameraposition ohne Flotte, nach tatsächlicher Detailoberfläche, sieben Sekunden Baseline. Anschließend reguläre bezahlte Place-/Buy-/Assign-/Enter-Actions: zwei Unimogs, ein Fahrzeughelfer, kleiner und großer Roboter, zwei Gasanschlüsse, Pipeline, Speicher und Solarzelle.
4. 30 tatsächliche Sekunden regulärer Arbeit. Host fährt mit normalen Drive-Actions; Helfer und Roboter folgen wirklichen Arbeitsplänen. Nachweis durch tatsächlich beobachtete Bewegung/Arbeitszustand **und** E97-Abrechnungsdeltas pro Ursache/Material (kein vorbereitender Dev-Treffer zählt); echte positive Unimog-Gastankung, Gasfluss, Solarfluss und Speicherzuwachs. Mindestumfang 600 Simulationsticks, mindestens 30 mit positiver Arbeit; vier konkrete Arbeiter mit jeweils >0,5 m tatsächlicher Bewegung und positivem Arbeitsdelta. Aufnahme nur bei sichtbereiter Oberfläche und tatsächlichem fahrenden/arbeitenden Host. Ein fehlender Nachweis erzeugt ausdrücklich FAILED.
5. Fahrzeug durch echte Gegenpedal- (Betriebsbrems-) Drive-Actions bremsen, bei Stillstand neutralen Drive-Befehl autoritativ bestätigen. Tatsächlicher V4-Save in isolierter Beweismappe; validiertes Laden und Installieren. Volumen-/Profil-/Ledger-Gleichheit, kanonischer Depth-Patch-Fingerprint und persistente Ressourcen bytegenau prüfen; lediglich normalisierte transiente Spieler-Eingaben aus dem Ressourcenvergleich ausnehmen. Historische Tick-Receipt muss leer bleiben. Anschließend Szene erneut tatsächlich zeichnen.

`game.out`, `game.err`, `midgame.log`, `process.csv`, `result.json` und `evidence/view-{start,baseline,midgame,reloaded}.png`, `evidence/midgame.eisplanet` werden aus dem echten Lauf erstellt und gehasht. `E112_MIDGAME_FRAMES` berichtet p50/p95/p99/Max/Mittel der echten Frame-Deltas und vorhandene Bevy-Prozessdiagnostik; fehlende GPU-Timestamp-Diagnostik als None, nicht Null. `process.csv` und `result.json` enthalten tatsächliche abgetastete Working-Set-/Private-Bytes- sowie kumulierte CPU-Werte; Stichproben sind keine garantierten kurzzeitigen Maxima. `E112_MIDGAME_ACTOR`, `_LOAD`, `_SAVE`, `_RELOAD` belegen Ursache/Material/Bewegung, Durchsatz, Speicher und wirkliche Save-Wiederaufnahme. Abschlussmarker plus korrekte Dateien sind für technischen Erfolg erforderlich; die PNGs separat visuell beurteilen.

Vergleich: Derselbe Blick und dieselbe Auflösung zwischen vorbereiteten leeren und arbeitenden Szenen sind das kontrollierte Paar. E105-Startspiel und E112-Nah-am-Sieg-Belege mit exakter Hardware-/Build-/Auflösungszuordnung separat gegenüberstellen; unterschiedliche Renderwege und Arbeitsszenen nicht als identischen Benchmark ausgeben. Kein künstlicher Netzwerkpartner und keine geschätzten Netzwerklasten: `None_local_solo`. Mehrspielerübertragung separat mit echter E103-Verbindung messen. Dieser kurze Lauf belegt noch keine stundenlange Stabilität, breite Flotte über viele Regionen, Speicherentladung/Schiffsladung oder tatsächliches vollständiges Midgame-Spiel ohne beschleunigte Vorbereitung.

## CPU-Funktionspfad ohne native Aufnahme

Vor dem aufwendigen Grafik-/Performance-Lauf steht zusätzlich der gezielte, standardmäßig ignorierte Vollmaßstab-Funktionstest zur Verfügung:

```powershell
cargo test --locked --offline actual_paid_midgame_fleet_automation_resources_v4 -- --ignored --nocapture
```

Die echten Produktions-FixedUpdate-Systeme von Session, E97/E101, Fuhrpark, Helfer/Robotern, Versorgung und Verkauf/Platzierung werden ohne Startup/Renderer in derselben E90-Welt betrieben. Derselbe echte Vorbereitungs-/Kaufpfad, manuelle 30-Hz-Fixed-Ticks (höchstens 480 für das Arbeitsfenster), mindestens 90 vor dem erfolgreichen Frühabbruch. Alle vier bezahlten Arbeiter müssen tatsächlich fahren und neue Materialmenge abrechnen, Gas/Solar müssen tatsächlich liefern. Kontostand wird gegen den aus tatsächlich platzierten Bauten und Katalogkäufen berechneten Preis vor/nach laufendem E97-Ertrag und nach validiertem V4-Load geprüft. Kein GPU-Lauf, keine Frame-/Langzeit-Performance- oder menschliche Spielabnahme aus CPU-Testwerten ableiten. Der isolierte CPU-Funktionspfad ist auf `83c6e48` vollständig bestanden; der native Grafik-/Performancepfad bleibt offen.

**Erster gezielter CPU-Lauf 34df669:** 480 echte Ticks, beide Unimogs und großer Roboter lieferten tatsächliche Bewegung/Material; 7,833333255 l Tankfluss, 208 Gas-/480 Solarticks. Kleiner Roboter bewegte sich 15,0284 m ohne Arbeits- oder Abtragstick. Technischer Test deshalb korrekt fehlgeschlagen (2,76 s), keine Vollabnahme. Die Produktionsroute beginnt an einer äußeren Feldbahn mit inaktivem Werkzeug; ein gültiger Stellplatz belegt noch keine erreichbare erste Arbeitsbahn. Die folgende reine QA-Standortvermessung prüft die tatsächliche initiale SweepRoute, Materialeignung und deterministische Bodenstützung im unveränderten Profil: kurzer Anlauf (max. 4,5 m), mindestens 1 m voraussichtlich unterstützte Arbeitsbahn, vom übrigen Fuhrpark getrennt, maximal 90 m vom Host. Keine Route, Position, Abrechnung oder Bewegung wird dadurch installiert; der spätere reale Kauf und alle vier echten Arbeits-/Materialbedingungen bleiben unverändert. Die nachfolgende Wiederholung belegt die Standortkorrektur.

**Zweiter gezielter CPU-Lauf 864ba09:** Die reale Standortvermessung fand für den kleinen Roboter Feld 642 mit 0,75 m Anlauf und 1,0667 m unterstützter Arbeitsvorschau. Tatsächlicher Nachweis aller vier bezahlten Arbeiter gelungen: kleiner Roboter 4,755 m Bewegung, 61 bewegte Arbeitsticks, 0,319 m³ direkt; 309 Ticks, 132 Gas-/309 Solarticks und 3,9167 l Tankfluss. Gesamttest blieb beim anschließenden Anhalten korrekt rot: Nullpedal ist beim E85-Unimog Ausrollen mit Motorbremsung (maximal 0,8 m/s² zusätzlich zum Rollwiderstand), nicht die echte Betriebsbremse (6,0 m/s² bei vollständigem Gegenpedal). QA sendet deshalb jetzt reguläres Gegenpedal, bei niedriger tatsächlicher Geschwindigkeit entsprechend dosiert, und erst bei Stillstand Neutral. Bestehende <0,05 m/s-Grenze, Werkzeug aus und zusätzlich autoritativ bestätigter neutraler Intent sind notwendige Voraussetzungen für Save. Keine direkte Tempo-/Zustandsänderung. Die nachfolgende Wiederholung belegt die Brems- und Save/Load-Korrektur.

**Tatsächlich bestandener Vollmaßstab-CPU-Funktionslauf `83c6e48`:** gezielter Test `actual_paid_midgame_fleet_automation_resources_v4`, **1/1 bestanden in 2,90 s**; gesamter integrierter CPU-Teststand 479 bestanden, 0 fehlgeschlagen, 11 ignoriert (dieser gezielte Test zusätzlich einzeln ausgeführt). Seed 42, echtes eingefrorenes E90-Profil R2000, 4.842 Felder, tatsächliche Vorbereitung durch E97/E101, reguläre bezahlte Käufe und Zuweisungen. Alle vier Maschinen (zwei Unimogs mit Spieler und Fahrzeughelfer, kleiner und großer Roboter) haben wirkliche Bewegung, bewegte Arbeitszustände und positive Materialabträge nachgewiesen. Gas-/Solarübertragungen und Speicherzuwachs sind nicht aus Nähe oder Knopfdruck abgeleitet, sondern aus den tatsächlichen Fachsystemzuständen. Normales Gegenpedal bremste den tatsächlich rückwärts fahrenden Unimog, danach wurde Neutral autoritativ bestätigt. Validierter V4-Save und erneutes Installieren derselben Welt erfolgreich; exakte kanonische Depth-Patch-Werte, eingefrorenes Profil, persistente Ressourcen (normalisierter Spielereingang ausgenommen), Konto, direkter Fortschritt und historischer Tick-Receipt-Floor geprüft. Kein wiederholter historischer TickVolume-Beleg.

| Tatsächlich gemessene CPU-Funktionsdaten | Ergebnis |
|---|---:|
| Reale Fixed-Ticks im Arbeitsfenster / mit positiver Arbeit | 309 / 227 |
| Gasfluss-Ticks / Solarfluss-Ticks | 132 / 309 |
| Tatsächliche Unimog-Tankübertragung | 3,9167 l |
| Betriebsbremse: Anfangs- → Endgeschwindigkeit | −5,1001371 → −0,0363674 m/s |
| Betriebsbrems-Ticks / bestätigter Zustand | 29 / Neutral, Werkzeug aus |
| Tatsächlich aus Katalog und platzierten Bauten gebuchte Kosten | 44.418,000000 |
| Kumulierte tatsächliche E97/E101-Einnahmen einschließlich QA-Vorbereitung | 57.272,523909 |
| Kumuliertes abgetragenes Volumen einschließlich QA-Vorbereitung | 1.475,665308 m³ |
| Tatsächliche validierte V4-Dateigröße | 386.691 B |

Die 309 simulierten Festticks und 2,90 s Testlaufzeit stellen **keine** Aussage über Echtzeitbildrate, Prozessspeicher, Netzwerkverkehr, Langzeitverhalten oder eine normale ohne beschleunigte Vorbereitung gespielte Kampagne dar. Der native 30-s-Grafiklastvergleich gegen E105 und die externe E112-Abnahme bleiben ausdrücklich offen beziehungsweise gemäß Nutzervorgabe bis zur abschließenden Performance-/Qualitätsrunde zurückgestellt. Der funktionale lokale Midgame-Pfad mit realer Flotte, Automation, Konto und Save/Load ist technisch bestätigt.
