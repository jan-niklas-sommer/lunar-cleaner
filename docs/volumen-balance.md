# E111 – Volumenwirtschaft und Spieltempo

## Rechenhilfe (aus zentralen Werten)

Reproduzierbar ohne Neukompilieren:
~~~
python tools/balancing.py --volumen-balance
python tools/balancing.py --schichten
python tools/balancing.py --volumen-balance --radius-m 12 --hex-ziel-m2 100
~~~

Die E111-Rechenhilfe nutzt E100-Formel (Nennflächenleistung × Referenztiefe × Wärmebedarf des Referenzmaterials), den jeweiligen Materialwirkungsgrad und Materiallohn. Sie zeigt **ideale** m³/min auf frischem homogenem Material, vollständige konfigurierte Beispielsäule statt bloß ihrer Oberfläche, Kaufzeiten Solo/Team ab leerem Konto nach vorherigem Kauf, frühesten wirksamen Handwerkzeugpreis und Bonus-/Automatikrestgrenzen. Die Verteilungsgewichte sind ausdrücklich keine gemessenen Volumenanteile. Die Rechenhilfe wurde mit der zentralen TOML ausgeführt; die bestehende E93-Ausgabe blieb funktionsfähig.

| Zentraler Wert / ideale Folgerung | Ergebnis |
|---|---:|
| Frischer Schnee: Atem | 0,012 m³/min, 0,6 Geld/min |
| Feuerstein-Kauf 0,30, ideal bei nur frischem Schnee | 30 s Solo / 15 s Team |
| Vollständige flache Startspezifikation (20 mm Schnee + 40 mm Eis) | 0,06 m³ und 2 Geld pro m² |
| Vollständige tiefe Gletscherspezifikation | 10,65 m³ und 850,25 Geld pro m² |
| Hartes Schwarz: früheste positive Familie | Feuerstein, 0,30 |
| Kristall/uraltes/Alien: früheste positive Familie | Feuerzeug, 2,40 |
| Alien-Materialtarif direkt | 900 Geld/m³ |
| Automatischer Rest mit aktuellem Schalter | maximal 25 Geld/m³, 2,78 % des Alien-Direkttarifs |

Der hypothetische Vollabtrag eines *komplett flachen Startfeldes* mittlerer E90-Größe wäre 20.762,28 Geld. Erster/letzter Bonus: 100/121.125, also 0,5 % bzw. 85,4 % Anteil bei angenommenem direktem Vollabtrag. Das ist ein relevantes Stress-Szenario, **nicht** das tatsächliche späte Feld: der flache Startkorridor ist lokal, und die restliche Welt hat andere Schichten. Beim hypothetischen tiefen Gletscherfeld wäre der gleiche letzte Bonus lediglich 1,4 %. Die exakten E96-Feldstichproben unten sollen die realen Größenordnungen überprüfen; ohne sie keine Aussage, dass die Langzeitbalance abschließend gelöst ist.

## Tatsächlicher CPU-Simulationsprüfpfad

~~~
cargo test --offline game::volume_balance_tests -- --nocapture
cargo test --offline game::volume_balance_tests::e90_multiseed_balance_probe -- --ignored --nocapture
~~~

Die E111-Tests verwenden echte zentral konfigurierte Werte und Produktionsschnittstellen:

- Kleine technische Welt (R=12 m, Zielfeld 100 m²) sowie E90 (R=2.000 m, Zielfeld 10.000 m²), tatsächliche Seeds 42/43/44. Normaler Startbetrag und wirklicher Atemkauf über `Ledger::buy`; echte E100-Wärmeangebote und E97-Formen in 30-Hz-Festschritten, ausschließlich E101-bestätigte Einnahmen finanzieren den nächsten Kauf. Kein Testgeld. Kontrollierte nicht überlappende Schneezielpunkte im flachen Startergebiet, nicht native Spielerbewegung/Navigation. Zeit wird in Simulationssekunden ab erstem bestätigten Impuls sowie separat als CPU-Wandzeit ausgegeben.
- Solo und Team bis zum ersten Feuerstein-Kauf. E90 danach weiter bis Feuerzeug, die erste für alle acht Materialien wirksame Familie. Feuerstein-Intervall entspricht 7/8 Fixed-Ticks im Wechsel. Keine Gratiswärme zwischen Schlägen. Gesonderte Kaufzeiten und Impulszahlen; Gastkauf wird in der Teamvariante über echte Ledger-Auftrags-ID ausgelöst. Doppelte Auftragsnummer abgewiesen.
- E97-Änderungspakete (absolute Kacheln und Feld-Ledger) in getrennten Gastzustand einbauen, tatsächliche bestehende Ledgerdaten per Postcard übertragen; exakte Kachelbytes, Feldvolumen, Kontostand und Auszahlungen vergleichen. Das prüft Host-/Gast-Datenkonsistenz, ausdrücklich **keine WebSocket-Laufzeit**, E103 übernimmt den realen Verbindungs-/Rejoin-Prüfpfad.
- E96 tatsächlich erzeugte Materialschichten an gleichmäßig ausgewählten Feldzentren pro Seed messen (coarse sample, keine exakte globale Massenstatistik); Pol/Temperaturzone getrennt. Anschließend tatsächliche gesamte Anfangsmasse in ausgewählten Starter-/Pol-/seltenkeitsreichen Feldern exakt integrieren, Direktwert, konservativen minimalen Direktwert bei maximal teurem 2%-Rest, Maximalvergütung Rest und ersten/letzten Bonus berechnen.
- Alle 14 Werkzeuge mit echter E100-Offer-Menge und E97-Schichtkernel über gleiche Zeit auf kontrolliertes 1-m²-Material anwenden. Exakte Festkommamengen, keine reine Spreadsheet-Simulation; kontrollierte Fläche soll keinen realen Strahlfußabdruck vortäuschen. Vollständige kalte/freigelegte Exemplarschicht berücksichtigt Grenzen. Spezialisierung für harte Materialien und günstigste notwendige Familie prüfen.
- Letzter seltener Rest: tatsächliches kleines PlanetGrid, genau 3 m Gletschereis über 40 mm Alien-Eis (kontrollierte Säule innerhalb konfigurierte Dicken), echte E100-Dauerleistung des großen Flammenwerfers für realen Disc, E97-98%-Abschluss und E101-Beleg. Restbezahlung an/aus: gleiche Tickzahl, gleiche Menge, gleicher Direktlohn/Bonus; Alien-Automatik maximal Basistarif. Erneute identische Sequenz wirkungslos, umetikettierte Wiederholung mit neuer Sequenz abgewiesen, kein Mehrgeld.

## Abnahme / Grenzen

Python-Rechenhilfe und integrierte Rust-Prüfungen einschließlich E90-Mehrseed-Messung bestanden (Messwerte unten). Die kontrollierten Zielpunkte prüfen Wärme, geometrisches Raster, Konto und Datenkonsistenz, nicht Zeit zum tatsächlichen Erreichen dieser Punkte mit Steuerung, Fahrzeugbewegung, Energieversorgung oder menschliche Ausnutzung. Vollständige E109/E107-Integration sowie E105/E112-Langzeitspielprobe bleiben Voraussetzung für endgültige Balanceabnahme. Keine erfundenen Zeiten, globalen Materialanteile oder externe Spielabnahme.

## Integrierte reale E90-CPU-Messung, 26.12.2026 (0cd134c)
`cargo test --locked --offline --bin eisplanet e90_multiseed_balance_probe -- --ignored --nocapture`: 1/1 bestanden, 2.21s Gesamtlauf. Alle drei Seeds 42/43/44, jeweils 4842 Felder:

| Arbeitsweise | Erster Kauf | Einkunft/Volumen | Weiter bis Feuerzeug | Einkunft |
| --- | ---: | --- | ---: | ---: |
| Solo | 30.033s | 0.30224978 aus 0.006044996 m³ | 31.533s | 2.40559217 |
| Duo | 15.033s | 0.31199977 aus 0.006239995 m³ | 15.800s | 2.42490467 |

Alle sechs Host-/Gast-Simulationen exakt gleich; 5 geänderte Kacheln zum ersten Kauf, laufende CPU-Arbeit 84.6–100.0 ms gesamt. Echte einzelne Starterfelder 4191.59–5932.33 m³, Polfelder 65763.76–87001.10 m³. Später Bonus im Starterfeld 34.47–39.98% bei voller direkter Zahlung, bis 53.27% konservative obere Schranke bei seltenstem Auto-Rest; Polfelder 3.96–5.24%. Keine globale vollständige Ökonomie-Simulation behauptet. Der ursprüngliche native Solo-Reviewpfad im E90-Renderer erzielte 0.11700, stagnierte jedoch bei 34m vom Hangar und verfehlte den Kauf (Routen-Nacharbeit E105). **Die korrigierte native Route hat den ersten Kauf tatsächlich geschafft**: im Build `e233d5c` mit E99-Shader `27fb9f0`, frisches normales Solo über Menü, Gehen/Rampe, Blick, Atem, Shop-Fokus/Enter ohne Testgeld. `first tool purchase confirmed from normal income 36.368s ledger=0.00225`, kompletter Review 38.454 s / 2.640 gerenderte Bilder, [echte Kaufquittung im 720p-Spielbild](review/e105/first-purchase.png). 0,30225 tatsächlich verdient, davon 0,30 bezahlt. Der Unterschied zu den kontrollierten 30,033 CPU-Simulationssekunden umfasst tatsächliche Bewegung/Anvisieren/Shop; keine Behauptung über menschliche Spielzeit.

## E111 native zweite Pflicht-Werkzeugfamilie

Mit Feuerzeug (2,40) ist in der aktuellen zentralen Konfiguration jede der acht Schichten mit positiver Wirkung erreichbar. Der kontrollierte echte Mehrseed-Kauf oben hat den Pfad bereits nachgewiesen; `src/review_progression.rs` ergänzt bewusst dieselbe normale native Route bis zur zweiten tatsächlich bezahlten Freischaltung. Keine Testwärme/Spielgeld/Teleports, sondern reale Bewegung und Spark-Impulse nach erstem Kauf, neuer Arbeitsstreifen, nativer Shop und Enter. Vor Auszahlung wird geprüft, dass ohne Feldbonus tatsächlich neues Volumen und Einkommen entstanden sind und das Teamkonto exakt um den konfigurierten Preis belastet wurde. Dieser zweite native Lauf ist zum Zeitpunkt des Commits noch nicht durchgeführt. Maschinen, Fahrzeuge und Scanner sind Spezialisierungs-/Komfortfortschritt, keine Materialzugangsschranke für den bereits nachgewiesenen günstigen Hand-Wärmepfad. Ihre reale Erreichbarkeit und Zusammenspiel in E109/E107 bleiben zu prüfen. E111 bleibt wegen E109/E107 und tatsächlicher zweiter Spielprogression offen; kein persönliches Feedback als Abschlussblocker.
