# E193 · Balance Lab

**[Interaktiven Bericht öffnen](out/e193/E193-Report.html)** · [Alle Läufe als CSV](out/e193/E193-Runs.csv) · [Maschinenlesbarer Bericht](out/e193/E193-Summary.json) · [Manifest / SHA-256](out/e193/E193-Manifest.json)

Den HTML-Bericht lokal im Browser öffnen; Bilder, Schriftgestaltung, Diagramme, JavaScript und sämtliche Daten sind in einer Datei. Kein CDN, Server, Login oder Internet. Eingebaute Filter: Profil A/B, Solo/Duo, Strategie, Aktivitätsgruppe, Aktivitätsgrenzen, Seed, Ende-Grund; Sortierung/Pagination, Einzelverlauf, markierbarer Replay-Befehl und Download der **gefilterten** CSV. Zeitquantile sind bedingte Quantile ausschließlich erworbener Artikel. Die Anzahl erfolgloser Käufe wird separat ausgewiesen.

## Eingefrorene Profile und Versuchsaufbau

- A: [baseline-8733283.toml](profiles/baseline-8733283.toml), exakter Git-Blob von Commit `873328333fe494e74afc15a2ac1f2235596641b1`. SHA-256 `ca169b099c895c0de8e570dd9d20f4bdb45cb8617ecb4a3cf40e40f987b2d1a0`.
- B: [what-if-feuerstock.toml](profiles/what-if-feuerstock.toml), exakt gleicher Blob, einzige Änderung: `werkzeuge.feuerstock.preis` von **0,30 auf 0,24** (−20 %). SHA-256 `00c57aae7c8e387a1c7319ab210c56535626fa9692b0cc806cc286e387f4e039`. Reine Szenariovariante, **keine Änderungsempfehlung oder tatsächliche Spielkonfiguration**.
- Der Freeze enthält bereits die zusätzlich eingeführten `eisschichten`-Abschnitte, die im E192-**Flächenmodell** ausdrücklich nicht verwendet werden. E194-Volumenrechnung, Fahrzeuge, Fahrzeug-Ausbau, Fahrzeughelfer, Betriebsmittelnetze und Jetpack nicht in diesen Einkaufsmöglichkeiten; 30+ konkrete IDs als „nicht modelliert“ (nie als angeblich unfinanzierbar).
- 60 gemeinsame Seeds je nicht blockierter Gruppe × vier Aktivitätsgruppen (15/45/72/95 %) × 2 Profile × 2 Teamgrößen × 3 Kaufregeln = **2.880 produktive Szenarioläufe**. Dazu jeweils 4 Seeds in zwei ausdrücklich künstlichen Stressgruppen (vollständig inaktiv bzw. 100 % wirksame Überlappung) × 12 Kombinationen = **96 Stressläufe**. Insgesamt **2.976**. Jedes A/B-Paar hat exakt dieselben Annahmen und Seed; 1.440 produktive Vergleichspaare, keine Stichprobe realer Spieler.
- Horizont 7.200 s (2 h). Kaufzeit-Werte zu keinem Erwerb sind leer/null, nicht 0 s. Atem steht im Erwerbsstatus mit Zeit 0, weil er beim Teamstart bereits bezahlt ist.

## Beobachtetes Szenarioergebnis

Produktiv: 2.880/2.880 erster Kauf und Zeithorizont erreicht, **0** als festgefahren abgebrochen. Erster bezahlter Kauf nach Atem (alle Profile/Strategien/Teamgrößen) P50 **78,862 s**, P90 **295,052 s**, P95 **353,561 s**. Die absichtlich blockierten 96 Stressfälle enden separat mit `stalled_no_productive_rate`, keinem weiteren Kauf und 0 Einnahmen; keine falsche Vermischung mit langsamem Fortschritt bis Horizont.

| Profil / Regel (Solo+Duo gepoolt) | Median erster Kauf | Median direkte Fläche nach 2 h |
| --- | ---: | ---: |
| A / Sofortkauf | 58,6 s | 1.064.197 m² |
| A / Sparen | 103,9 s | 1.018.429 m² |
| A / Automation | 103,9 s | 966.936 m² |
| B / Sofortkauf | 48,3 s | 1.066.692 m² |
| B / Sparen | 83,5 s | 1.020.836 m² |
| B / Automation | 83,5 s | 968.882 m² |

Median der **gepaarten Differenzen B − A**: erster Kauf **−10,368 s**, direkt aufgetaut **+1.658,43 m²**, Einnahmen **+2.434,88**. Der Preishebel betrifft im Modell sichtbar vor allem den Einstieg, nicht einen gigantischen langfristigen Flächengewinn. Keine Retention-Aussage oder automatische Balancing-Änderung daraus ableiten.

Konkrete Engpässe: 720 produktive Verläufe erreichten im Horizont niemals genug Geld für den Plasmawerfer und den großen Roboter; 306 nicht für den kleinen Roboter, 90 nicht für den großen Flammenwerfer. Dagegen wurde beispielsweise der bezahlbare Feuerstein **468×** übersprungen (B/Strategie/Szenarien getrennt filterbar), Bunsenbrenner **692×**, Sturmfeuerzeug **472×**. In der produktiven Kohorte ist nicht ein kompletter Artikel global nie gewählt; innerhalb bestimmter Filtergruppen durchaus. Frühautomatisierung kann hier Fläche kosten, weil Handverbesserungen zurückgestellt und Zuweisungspausen gezählt werden. Im echten Spiel besonders diese Opportunitätskosten testen, bevor Preise/Kurven angepasst werden.

## Reale Zeitachsen (Modellstände, keine Spielmessung)

16 Kontostandsproben je Verlauf: 0/1/2/5/10 min, dann 10-minütig bis 120 min. Die vorhandene E192-Ereignisrechnung beobachtet ihre echten Zustände während Arbeits- und Pausenintervallen ohne Änderung der Ereigniszeiten. Reine Direktfläche wächst kontinuierlich in Arbeitsintervallen; Hexbonus/Restbezahlung erst exakt am Abschluss; Kauf kostet erst im Buchungsmoment. Rechte Stetigkeit: eine Probe am Ereigniszeitpunkt enthält die dort abgeschlossenen Buchungen. Nach frühem Ende letzter Stand unverändert, als fortgetragen markiert. Alle **2.976** finalen Stichproben stimmen mit den tatsächlichen Ergebniswerten exakt überein.

HTML: Median der kumulierten Einnahmen je Profil/Strategie über reale Zeit, gepaarte Δ-Kurve für kleine überlappende Unterschiede, Einzellauf Einnahmen/Ausgaben/Saldo mit exakten Vor-/Nach-Kaufsprüngen ergänzt. Verbindungslinien sind visuelle Interpolation zwischen echten Zustandsproben; vollständiges CLI-Replay ohne `--summary-only` listet Ereignisse (inkl. Feldbonuszeitpunkte). Die CSV enthält sämtliche Proben in `sampled_ledger_json`: Zeit, Einnahmen, Ausgaben, Konto, direkt m², Hexe, fortgetragen nach Ende.

## Reproduzierbarkeit und technische Abnahme

~~~sh
python -B tools/simulation/sweep.py
python -B tools/simulation/sweep.py --replay A-N15-P1-automation-S031
python -B tools/simulation/sweep.py --replay B-N15-P1-automation-S031
python -B tools/simulation/verify_sweep.py
python -B -m unittest discover -s tools/simulation -p "test_*.py" -v
python -B tools/simulation/browser_smoke.py --chrome "C:/Program Files/Google/Chrome/Application/chrome.exe"
~~~

Der komplette tatsächliche Neuaufbau (alle 2.976 Zeilen, CSV, HTML, JSON, Manifest) war **byteidentisch**, gemessene Neuaufbauzeit **14,04 s** während parallel laufender Arbeiten. [Reproduktionsprotokoll einschließlich Dateihashes](out/e193/proof/reproducibility.json). Der langsamste erste Kauf `A-N15-P1-automation-S031` 409,887 s, gepaart `B-N15-P1-automation-S031` 329,299 s; `A-Z00-P1-instant-S000` bewusst blockiert. Alle drei separat über die eigenständige progression-CLI neu berechnet: komplette Kauf- und Sample-Historie exakt identisch zu den CSV-Läufen. Die Reports verwenden die eingefrorenen Profile, nicht eine später geänderte Live-TOML. Eingefrorene Profilbytes mit scoped `.gitattributes` von Checkout-Zeilenendungen geschützt.

**16 Unit-Tests erfolgreich**, inklusive aller 9 E192-Tests, gepaarte Identitäten, echte / absichtliche Hänger, Quantile, nicht modellierte Kategorien, Profilvergleich auf einen Preiswert, Datei- und Replay-Reproduzierbarkeit, Stichproben an Kauf/Bonusschwelle, identische Buchungen mit und ohne Sampling, finale Sample-Werte und Fortschreibung nach frühem Ende. Keine Rust-/Spieländerung erforderlich; E192s vorhandener echter E77-Erstkaufvergleich bleibt die einzige Live-Spielvalidierung (35,364 s versus kontinuierliches Modell mit gemessenen Eingangsgrößen 36,283 s, Differenz innerhalb eines Atemimpulses).

**Browser-Abnahme**: [Protokoll](out/e193/proof/browser-smoke.json). Tatsächlich gerenderte lokale Chromium-Datei im isolierten Profil; 1440 px Desktop und 390 px schlankes Mobilformat ohne horizontalen Seitenoverflow (breite Tabellen intern scrollbar). Startfilter zeigt ausschließlich 2.880 produktive Läufe; kombinierter Filter A/Duo/Automation/N15/Seed 0/15 % liefert exakt einen; Klick öffnet Detail mit korrektem Profilhash und reproduzierbarem CLI-Text. CSV-Download enthält exakt diese eine Zeile inkl. Ledger-Samples; Pagination, Stress 96/96 blockiert, leeres Ergebnis und Reset geprüft.

[Desktop Übersicht](out/e193/proof/desktop-overview.png) · [Diagramme](out/e193/proof/desktop-charts.png) · [Einkommensverlauf](out/e193/proof/desktop-income-timeline.png) · [gepaarte Δ-Kurve](out/e193/proof/desktop-income-delta.png) · [Kaufleiter](out/e193/proof/desktop-upgrades.png) · [Einzellauf](out/e193/proof/desktop-replay.png) · [Kontoverlauf und gebuchte Kaufsprünge](out/e193/proof/desktop-replay-timeline.png) · [Mobil Übersicht](out/e193/proof/mobile-overview.png) · [Mobil Diagramme](out/e193/proof/mobile-charts.png).

Unverändert in Feature-Worktree: ursprüngliche Live-`assets/balancing.toml` SHA `d3b588cb4d2fc5ec761422293648fe13c3e7515577fce6c1375ac84f98049636`, gemeinsam benutzte `tools/balancing.py` SHA `02a03f6ef0f17601113b99563b729c8babe652f10606865322712242830ab615` (Groß-/Kleinschreibung des Hexwerts ohne Bedeutung). Die Manifest-Fingerprints der tatsächlich importierten Rechenfunktionen `leistung`/`feldzahl` beziehen sich separat auf deren LF-normalisierte Quelltexte; zusätzliche unabhängige Core-Rechenhilfen beeinflussen die Berichtsidentität nicht. Alle E193-eigenen Berichtsquellen als vollständige SHA-256 im Manifest erfasst. Datenartefakte ca. 24,65 MB roh, grob 3,81 MB mit zlib komprimierbar. Keine Internet-Abhängigkeit, keine fremden Dateien geschrieben, keine Änderung an Spielwerten.
