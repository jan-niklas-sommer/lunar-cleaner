# Playtest und Stabilisierung (E30)

Stand: 26.12.2026, Windows 11 Pro (Build 26200), Ryzen 9 3900X (12 Kerne), 31,9 GiB RAM, RTX 2070 SUPER (Vulkan, Treiber 610.88), Rust 1.99.1 / Bevy 0.20. Diese Abnahme trennt automatische Fachtests, echte lokale Programmstarts, Rechenmodelle und noch offene menschliche Spieltests. Der Standard-Planet und die Standard-Wertedatei bleiben unverändert.

## 1. Tatsächlich ausgeführte Prüfungen

| Nachweis / Version | Resultat | Grenze |
|---|---|---|
| Paket aus Bundle-Stand 9620f24, EXE-SHA256 DB9C0AC2536FB5D25DC1EF884255996584F33A94DFA4D3734049DF3013F99E3D | Vorheriger Integrationslauf: Build erfolgreich; 42 Unit-Tests bestanden, 2 bewusst übersprungen; zwei echte lokale Spielinstanzen per WebSocket verbunden, Gast-Snapshot und Wiedereinstieg erfolgreich. | Kein externer Tunnel oder zweiter physischer Rechner. Keine manuelle gleichzeitige Bedienung. |
| E13 4f13ce5, `cargo test --offline erster_koop_feldabschluss_und_wiedereinstieg -- --nocapture` | 1/1 bestanden, 0,73 s Testlaufzeit. Zwei unabhängige fensterlose Bevy-Welten mit realer Loopback-WebSocket-Verbindung: erster Atemzug, überlappende Host-/Gast-Atemaktionen in demselben Tick, einmalige Vergütung, Feldabschluss bei 98 %, unveränderter Nachbar, Wiedereintritt und exakt gleicher Eis-/Kontostand. | Kleineres In-Memory-Raster und deterministische vorbereitende Treffer. Keine Echtzeit-Bedienung, GPU oder Internet-Latenzmessung. |
| E29 änderungen a200539, Fachtests Shop/Werkzeuge (`cargo test --offline shop::progression_tests:: -- --nocapture`) | 4/4 bestanden: 30 echte Atemtreffer ergeben 0,30 Teamgeld und Feuerstock-Kauf; Kaufduplikat, gleichzeitige Freischaltung, unabhängige Werkzeugwahl und Ausbaupfad abgesichert. | Ausbau über 14 Werkzeuge verwendet daneben ein ausdrücklich als solches markiertes Modell der Einnahmen: zwei Spieler bei je 50 % nomineller Frischflächenleistung ca. 27,17 Minuten bis zum Plasmawerfer und sechs abgeschlossene Felder. Kein menschliches Durchspiel. |
| E29 Integrationsfixture auf Basis 9620f24, `cargo test --offline game::progression::tests:: -- --nocapture` | Erster Lauf 2/2 bestanden (0,06 s): über echte Host-Ticks beide Spieler-IDs, fünf Fahrzeugkäufe, Roboter/Helferbewegung, Gas- und Solarbefüllung; Gast-Snapshot/Deltas sowie letzter Feldabschluss und Auszahlung identisch. | Skalierter Kontostand im Fixture, keine echten Kaufzeiten; Folgeprüfung der Helferarbeit/wartenden Maschinen im E29-Abschluss separat. |
| E30-Fahrzeugprüfung 9595e58, `cargo test --offline --bin eisplanet vehicle_supply_tests -- --nocapture` | 6/6 bestanden (0,01 s Testlaufzeit). Kauf, doppelte Eingaben, exklusiver Sitz, gültige Fahrt/Upgrades und Replikationsdaten; Gasfreilegung und gemeinsame Netzbudgets; Solar-Speichergrenzen und Netzzuordnung; Unimog trocken/tanken/tatsächliche Auftauspur, Wiederholung null neue Fläche; Raumschiff im Flug ohne Schmelzen/Laden, im Schwebemodus mit Laden und Spur. | Keine GUI, keine real verstrichene Tank-/Ladefahrt, keine zwei menschlichen Spieler. |
| E31 8d1c4fe, drei gezielte Save/Load-Fachtests und zwei UI-Parser-Tests | 5/5 bestanden: realer Host-Snapshot in einer neuen App bei geändertem konfiguriertem Radius mit neuem lokalen Einladungscode geladen; Eis, Konto, Bonus, Werkzeug- und Fahrzeugbestand erhalten. Version/Prüfsumme/unvollständiger Zustand verworfen, laufende Runde unverändert; Gast abgewiesen, vorhandener Slot nur bei autorisiertem Speichern ersetzt. | Kein realer Zwei-Rechner-/Tunneltest; siehe E31-Bedienung. |
| E30-Eis-/Darstellungsprobe, Basis 9620f24 + Fixture in 6a83775 | 1/1 bestanden (0,16 s Testlaufzeit). 90 Ticks, 28 Maschinenbahnen, bitgleicher Host-/Gast-Eisstand, keine neuen Deltas aus exakt wiederholter Spur, Snapshot exakt wiederhergestellt. Messwerte unten. | CPU-only: kein GPU-Draw, kein WebSocket, keine Routenentscheidung oder Fahrphysik unter dieser Last. |
| Paket aus 9620f24 erneut am 26.12. um 18:06 Uhr lokal mit `--solo` gestartet | Eigener Prozess 17 s beobachtet, bis zum geplanten Beenden aktiv. Vulkan/GPU-Pipeline und Spielfenster laut Log initialisiert. Keine ERROR-/Panik-/Shader-Meldung, ein gewöhnlicher Gamepad-Mapping-Hinweis. | Ruhe-/Startbild ohne Bedienung. Kein gemessener FPS-Wert (älteres Paket noch ohne Opt-in-Diagnose). |

Details zu E13 und dem lokalen Host-/Gast-Fensterstart: [Koop-Abnahme](koop-test.md). Weiterführende E29-/E31-Teststände, Bedienung und finale Integrationsprüfung in den zugehörigen Tickets und dem finalen Integrationsprotokoll beachten; keine abgeleiteten Behauptungen über einen menschlichen vollständigen Durchlauf.

## 2. Reproduzierbare Lastprobe

Im Projektordner unter Windows mit vorhandenen Abhängigkeiten:

```powershell
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_INCREMENTAL='0'
cargo test --offline --bin eisplanet e30_ice_upload_load -- --ignored --nocapture
```

Der Test nutzt auf dem normalen 1.000-m-Radius/642-Felder-Planeten 90 aufeinanderfolgende 30-Hz-Ticks. 24 tatsächliche Roboter-klassige Bahnen (12 kleine, 12 große) und vier fahrzeugklassige Bahnen (Unimog, Hovercraft, Raumschiff Basis und ausgebaut) speisen dieselbe IceWorld-Berechnung wie im Spiel. Der Gast spielt dieselben Treffer/Deltas nach; das echte E09-System `update_ice` verarbeitet den Guest-Dirtystand in GPU-Upload-Aufträge. Die dargestellte GPU-Puffergröße entspricht der implementierten Reservierung; der Test legt die Puffer nicht auf einer GPU an. Es gibt keinen künstlichen Sleep und die gemessene Zeit ist Rechenzeit, nicht drei Sekunden reale Spielzeit.

| Messwert | Ergebnis |
|---|---:|
| Neue freie Fläche / Deltas | 4.704,000 m² / 2.520 |
| Host-Aufbereitung, Median / P95 / Maximum | 0,241 / 0,394 / 28,495 ms |
| Gast-Replay, Median / P95 / Maximum | 0,242 / 0,382 / 28,601 ms |
| E09-CPU-Uploadvorbereitung, Median / P95 / Maximum | 0,115 / 0,923 / 2,281 ms |
| GPU-Uploadaufträge, kumuliertes Volumen | 3.426.896 Byte (3,27 MiB) |
| Größter Bild-Upload / Anzahl einzelner Schreibaufträge | 143.632 Byte (140,3 KiB) / 364 |
| Größter Rückstau / zusätzliche Drain-Bilder | 0 / 0 |
| Reservierter Gesamtbereich der drei GPU-Puffer | 53.421.088 Byte (50,95 MiB) |
| Snapshot / Dekodierzeit | 9.653 Byte / 29,464 ms |
| Host↔Gast serialisierter Eiszustand; Dekodierung | Bytegenau gleich; Wiederholung erzeugt keine neue Fläche |

**Einordnung:** Die typische CPU-Arbeit dieser künstlichen Last liegt weit unter 33,33 ms pro Simulations-Tick. Die gemessenen Maxima der Eisberechnung liegen dagegen nahe am Tickbudget; mehrere erstmals berührte Felder bzw. höhere Maschinenzahlen sollten gesondert profiliert werden. Der Gast-CPU-Replay und Darstellungs-Upload liefen in der Probe im gleichen Testschritt ohne Queue-Rückstau. Daraus folgen keine gemessenen GPU-FPS, Netzwerk-Latenzen oder visuell beobachteten Bilder des Gasts.

### Prozessspeicher, Solo-Ruheprobe am alten Paket

Nach fünf Sekunden Aufwärmzeit zwölf Stichproben im Abstand von etwa einer Sekunde (11,22 s zwischen erster und letzter Messung). Working Set 584,8 → 587,6 MiB, privater Prozessspeicher 1.057,5 → 1.059,6 MiB, 69 Threads, CPU-Zuwachs 12,750 s bzw. 1,14 CPU-Kernäquivalente über das Messintervall. Kein Wachstum über diese kurze Stichprobe hinaus nachgewiesen; keine Aussage über Langzeitlecks, dedizierten GPU-Speicher oder vollständige Maschinenflotte.

Für den nächsten integrierten Build ist die Bevy-Frame-Diagnose optional verfügbar:

```powershell
$env:EISPLANET_PERF='1'
.eisplanet.exe --solo
# Oder: .eisplanet.exe --host 7777 (nur Loopback)
# Nach Test: Remove-Item Env:EISPLANET_PERF
```

Ohne Opt-in keine FPS-Logausgabe. Host- und Gast-Log getrennt sammeln; Fenster-/GPU-Einstellungen, Warm-up, Bildrate, Framezeit und Prozessspeicher je Instanz notieren. Sichtbare Änderung mit einer definierten Auftauaktion und Zeitmarken aufzeichnen, nicht aus Replay-CPU-Zeiten als Netzwerkverzögerung schätzen.

## 3. Reproduktion kritischer Spielzustände

Die automatisierten E13-/E29-/Fahrzeugtests oben belegen die folgenden Kernfälle. Für die spätere menschliche Wiederholung den integrierten Build normal starten und [Spielablauf](spielablauf.md) benutzen:

1. **Doppelte Vergütung:** Solo einen frischen Fleck bearbeiten, Geldstand notieren; denselben Fleck nochmals bearbeiten. Im Koop gleichzeitig auf dieselbe, danach auf zwei unterschiedliche Stellen zielen. Nur geometrisch neu freigelegte Fläche wird vergütet. Ein Kaufduplikat darf das Konto nicht erneut belasten. Fahrzeugspur auf bereits freiem Boden ebenfalls null.
2. **Feldabschluss und verschwundener Fortschritt:** Feld A knapp unter 98 %, Nachbar B bereits teilweise angetaut. Bei Abschluss nur A auf 100 %, ein Bonus, B unverändert; die Host-/Gast-Eis- und Kontoressourcen bleiben identisch. Bei erneuter Anmeldung während einer weiterlaufenden Host-Runde müssen die dazwischen erzeugten Flächen, Maschinen und Eigentum erhalten sein, ohne erneute Auszahlung. Bei E31 zusätzlich Save/Load separat prüfen, nicht mit laufendem Host verwechseln.
3. **Verbindung:** Host und Gast über localhost verbinden, Gast beenden, Host weiterarbeiten lassen und wieder beitreten. Bei Ausfall oder Replay-Abweichung Commit, betroffener Tick, Snapshot-Übernahme und Log beider Rollen sichern. Keine Einladungscodes oder Tunneladressen ins Protokoll. Lokale automatische Wiederverbindung bestanden; tatsächlicher Zwei-Rechner-/Tunneltest offen.
4. **Versorgung:** Fahrzeug bis leer betreiben, anhalten in Reichweite des Gases/Speichers, unterhalb bzw. außerhalb des Radius testen. Eine leere Maschine darf kein Eis schmelzen. Flugmodus beim Schiff darf weder laden noch Plasma-Spur freigeben. Zwei gleichzeitig ladende/tankende Maschinen teilen die verfügbare Gesamtleistung. Automatische Helfer warten bei leerem Vorrat; keine automatische Rückfahrt voraussetzen.
5. **Restflächen:** Karte öffnen, Teilfeld auswählen, Restflächen suchen und gemeinsam das letzte Feld abschließen. Solange keine manuelle Prüfung der Marker, Navigation und Fern-/Nahdarstellung stattgefunden hat, wird die optische Abnahme als offen geführt.

## 4. Balancing-Ausgangspunkt (berechnet, nicht gemessene Wartezeiten)

`python tools/balancing.py` mit unverändertem `assets/balancing.toml`: 12,57 km², 642 Felder. Erste Feldprämie 100, letzte 16.125. Geld 1 je neuem m².

| Etappe | Solo-Ideal | Koop-Ideal (zwei getrennte, frische Spuren) |
|---|---:|---:|
| Atem → Feuerstock (0,30 bei 0,01 m²/s) | 30 s / 30 Impulse | 15 s / insgesamt 30 Impulse |
| Feuerstock → Feuerzeug (2,40 bei 0,06 m²/s) | 40 s | 20 s |
| Erster Transport G-Klasse (300), Beispiel mit 2,5 m²/s Unkrautbrenner und leerem Konto | 120 s zusätzlich | 60 s |
| Erster Unimog (2.000), Beispiel mit 20 m²/s großem Flammenwerfer und leerem Konto | 100 s zusätzlich | 50 s |

Die beiden ersten Zahlen sind Idealfälle unterbrechungsfreier Arbeit; 30 echte Atemtreffer mit dem Standardpreis wurden in E29 geprüft, jedoch nicht die verstrichene Zeit eines Spielers beim Zielen, Suchen, Laufen oder Einkaufen. Für G-Klasse und Unimog wurden die Käufe fachlich getestet, aber die Zeit bis zur echten Anschaffung nicht mit einer normalen menschlichen Runde gemessen. Boni, frühere Käufe, overlap, Gasvorrat und Umwege ändern die Zahlen.

Versorgungsmengen aus der Wertedatei, noch keine gemessenen Tank-/Ladezeiten: Unimog 40–96 m²/s, 120 L/0,5 L/s = 240 s Arbeitszeit, bei 2 L/s mindestens 60 s Nachfüllzeit. Hovercraft 160–384 m²/s, 200 L/1 L/s = 200 s Arbeitszeit, mindestens 100 s Nachfüllzeit. Schiff 200–1.000 m²/s, 100 kWh/1.200 kW = 300 s Arbeitszeit. Ein 3.600-kW-Speicher kann die 100 kWh in mindestens 100 s abgeben, sofern vorhanden. Eine 100-kW-Solarzelle erzeugt 100 kWh in 60 Minuten; 12 Zellen erreichen rechnerisch die kontinuierliche Arbeitsleistung des Schiffs ohne Transfer-/Transitverlust. Das sind Test-Hypothesen für die Energiekette; reale Auslastung und Helferwartezeit beobachten.

## 5. Korrekturen und nächste Durchläufe

Die lokalen Tests haben einen WESL-Parserfehler in der Oberflächen-Hashfunktion aufgedeckt und korrigiert (8d37509); danach lokaler Vulkan-Spielstart ohne Shaderfehler. Aktuelle Nah-/Fern-LOD-Suche nutzt lokale Nachbarn statt alle Felder pro Bild, Snapshot-Uploads sind zusammengefasst (d28d9a7). In E30 wurde eine opt-in FPS-Diagnose und gezielte realitätsnahe CPU-Lastroutine ergänzt (6a83775). Fahrzeugtests beseitigten einen veralteten Aussteigebefehl, der einen neuen Fahrer freisetzen konnte, und eine missverständliche Schiff-Tastenhilfe (9595e58).

| Zuständig | Folgeauftrag / Entscheidungskriterium |
|---|---|
| E06 Eis | Der Hochlast-Maximalwert 28,5 ms liegt nahe dem 33,3-ms-Tickbudget. Kalte erste Berührung vs. warme Wiederholung größerer Maschinenzahlen getrennt messen. Erst bei reproduzierbarer Überschreitung Rasteraufbau/Maskenerzeugung profilieren und ggf. inkrementell aufteilen. |
| E09 Grafik | Mit Opt-in-Diagnose drei Minuten Ruhe + echte Maschinenflotte messen, Host/Gast-Bildrate, Speicher, Kaltstart sowie sichtbaren Änderungseingang aufzeichnen. Rendering mit 28 echten Maschinen und menschlicher Sichtprüfung bleiben offen; CPU-Probe ist keine GPU-Abnahme. |
| E13/E11 Netzwerk | Zwei Geräte mit ausdrücklich gewünschtem Tunnel und kontrolliertem Verbindungsabbruch; Wiedereintritt, identischer Kontostand, tatsächliche Verzögerung der sichtbaren Änderungen, kein erneuter Bonus. |
| E03/E29 Balancing | Den Zeitpunkt des ersten Feuerstocks ab erstem gezielten Atemimpuls solo/koop messen. Das fachlich geprüfte Soll sind 30 Treffer; keine Preisänderung allein auf Basis einer Rechenhilfe. Wenn Solo wiederholt deutlich über 60 s braucht, den Startpreis des Feuerstocks als einzige A/B-Änderung von 0,30 auf 0,20 setzen (20 statt 30 notwendige Idealimpulse) und erneut vergleichen. Energie-/Ladeleistung erst nach dokumentierter Flottenwartezeit ändern; besonders die rechnerisch einstündige Solar-Nachladung prüfen. |
| E17/E18 Karte / Sieg | Einen Restfleck über Karte/Marker tatsächlich ansteuern; beim letzten Feld beide Ansichten, Bonus und Sieg vergleichen. |

Offene externe/menschliche Fälle sind keine bestandenen Tests. Das Stabilisierungsticket dokumentiert ausführbare Fachtests, reproduzierbare Regressionen und konkrete Folgetests, nicht den Nachweis, dass das Spiel in einer regulären kompletten Runde auf zwei physischen Rechnern bereits abgenommen wurde.

## Finaler integrierter Lauf (26.12.2026)

- Alle 31 Tickets als erledigt markiert; 60 Standardtests bestanden, keine Fehler, drei bewusst übersprungen (externer Zertifikatstest, separater Rasterbenchmark und Opt-in-Stresstest). Der 28-Spuren-Stresstest wurde anschließend auf demselben integrierten Test-Binary separat erfolgreich ausgeführt: 90 Ticks, 4.704 m², 2.520 Deltas; Host/Gast/Snapshot exakt gleich. Host CPU median 0,257 ms, p95 0,422 ms, max 28,889 ms; Uploadqueue ohne Rückstau. Somit 61 ausgeführte Tests bestanden; zwei optionale Prüfungen nicht ausgeführt.
- EXE-Build erfolgreich. Eine echte Demo wurde mit `--demo --solo --save-and-exit` in eine isolierte Testdatei gespeichert, nach Neustart mittels `--load-save ... --solo --save-and-exit` erneut geschrieben (beide Dateien 46.167 Bytes, beide Programme mit Exitcode 0). Dieselbe gespeicherte Runde als Host auf localhost geladen, ein neuer Gast übernahm den Snapshot erfolgreich. Beide Prozesse blieben aktiv; alle vier Protokolle enthalten keine ERROR-, Panic- oder Shaderfehler. Der persönliche Save-Slot blieb unberührt.
- Opt-in-Diagnose auf Ryzen 9 3900X + RTX 2070 SUPER (Vulkan): Host und Gast gleichzeitig im ruhenden geladenen Demo-Spiel auf demselben Rechner, zuletzt gleitender Mittelwert 75,07 bzw. 75,03 FPS (~13,3 ms). Keine belastbare GPU-Maschinenflotten-FPS; normales VSYNC ist aktiv.
- Die nicht durchgeführten menschlichen Langzeit-/Balancing- und physischen Zwei-Rechner-/Tunnel-Abnahmen bleiben als Folgeprüfungen bestehen. Kein öffentlicher Tunnel gestartet.
