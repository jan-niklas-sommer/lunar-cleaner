# E311 · HD-Start und Wohnszene

**Stand 30.12.2026.** Für eine reguläre Partie mit der HD-Bank, der Katze im Wohnraum und der neuen Versorgung ist kein freigegebener Einstieg nachgewiesen. Die [Aufnahmeanfrage an das Kernteam](../kernteam.md) bleibt bestehen. Für die Kampagne sind die belegten Kompaktpartien und die [getrennte Wohnstudie](../director/home.md) unterschiedlich zu kennzeichnen.

## Tatsächliche Versuche

Die Aufnahmevorbereitung basiert auf `546b4eb0593f4ee735841e65fee639b0b3eb05a2` mit der [externen Kamera](../prepare.py). Alle sechs Startprotokolle nennen dasselbe Manifest `0a6a24b2edb3d0ffc860ec2120198bb5e2a2d8f87c7e24e70e19c2ab71b0c8eb`. Der Name der generatorfähigen Bank sagt noch nichts über die Rolle aus. Angefordert waren **Solo mit Generator, Roboterspuren, E288 und HD-Station**. Für eine V19-Verbindung von Host und Gast liefern diese Versuche keinen Nachweis.

| Versuch | Geometrie | Seed | Ergebnis |
| --- | --- | --- | --- |
| winter01 | Klein, Radius 1.000 m | 42 | Startabbruch 101 |
| winter02 | Standard ohne Größenwahl, Radius 2.000 m | 42 | Startabbruch 101 |
| winter03 | Mittel, Radius 2.000 m | 42 | Startabbruch 101 |
| winter04 | Groß, Radius 6.250 m | 42 | Startabbruch 101 |
| waldcheck01 | Klein | 1–600 | 600 Ablehnungen, 235,907 s mit sieben Arbeitsthreads |
| waldcheck02 | Mittel | 1–700 | 700 Ablehnungen, 1.731,308 s mit vier Arbeitsthreads |

Keine Bilder. In beiden Suchprotokollen ist jede Nummer des jeweiligen Bereichs genau einmal enthalten. Die 1.300 Kombinationen decken 700 verschiedene Seednummern ab. Alle Meldungen enthalten `no fully verified normal Homebase + dry coherent side-wing yard on frozen seed`. Der Exitcode 0 der beiden CPU-Läufe bedeutet nur, dass die Auswertung endete. Die vier Startversuche sind kein zusätzlicher unabhängiger Stichprobenumfang für diese beiden Reihen.

## Wo die Suche endet

Die Platzierungsquellen wurden gegen Main `9933a6cf` geprüft. Die untersuchten Routinen für Terrain, Layout, Größenprofil, Heimatdorf, Stationsplatz und der Größenblock von `assets/balancing.toml` sind gegenüber dem Aufnahmestand unverändert. Die neueren Einstiegs- und Speicherpfade sind separat zu beurteilen.

- `src/forest_planet/global_homebase.rs`, `NormalHomebasePlan::place`, erzeugt vor der Suche das Dorf und die lokale Vegetationsliste. Deren Fehler würden getrennt gemeldet. Die beobachtete Meldung fasst die Fehler aus `GlobalHomebase::place_where` zusammen.
- 20 Radien von 24 bis 100 m, 32 Richtungen und sieben Orientierungen ergeben bis zu 4.480 Ansätze. Nach der Grobauswahl wird die detaillierte Prüfung für höchstens 128 passende Kandidaten aufgerufen. Ein Fund muss für den Sockel, die Rampe und eine trockene, freie Anbindung an eine vorhandene Straße passen. Pflanzen bleiben erhalten. Bei Bäumen zählt ein Schutzabstand von 7,5 m mal Skalierung plus 0,15 m an den reservierten Rechtecken.
- Bereits vor einem Kauf müssen sich gegenüberliegende Seiten für beide Anbauten eignen. Die Werkstatt reserviert rund 629 m² mit 330 Bodenproben und höchstens 1,35 m Höhenspanne. Der Hangar reserviert rund 871 m² mit 462 Proben und höchstens 0,85 m Höhenspanne. Diese Spanne begrenzt die mittlere Neigung zwischen seinen diagonal gegenüberliegenden Ecken auf rund 1,17°. Daneben gelten Grenzwerte für lokale Neigung, absolute Höhe und den Rampenanschluss.
- Die Protokolle enthalten keine Zähler je Bedingung. Ob bereits die Grobauswahl leer blieb oder welche zusätzliche Bedingung scheiterte, ist offen. Die Daten schließen einen anderen passenden Seed nicht aus. Die früheren CPU-Erfolge 42, 95 und 237 in `docs/abnahme/E246-global-homebase-contract.md` gelten für die separate Vorführung ohne diese Flügel- und Wegeprüfung.

## Reguläre Wege und Grenzen

1. Im Main-Stand verlangt `src/forest_planet/product_startup.rs` eine genehmigte Kombination aus Größe, Seed und Rollenprofil. `APPROVED_PRODUCT` steht auf `None`. Der Entwicklungsstart in `examples/forest_planet_global_play.rs` verwendet bei Größenwahl für Solo und Host den Seed 42. Nur eine echte V2-Gasteinladung übernimmt den Seed eines Hosts. Die Standardroute `world_source()` verwendet ebenfalls 42. `tools/studio/build/Start-ForestCandidate.ps1` bietet die Größenwahl. `FILM_SEED` gehört ausschließlich zur externen Regie.
2. Die reguläre HD-Baumbank ist an die normale Homebase gebunden. Der Kandidat und `examples/support/forest_session_product.rs` verlangen den erfolgreichen Plan bereits vor der eigentlichen Partie und ihrer Wiederaufnahme. Für E288 verlangt `examples/support/forest_fieldbook_session.rs` die passenden separaten Rollenprofile für Generator-Solo oder kombinierten HD-Koop. Auch der neue paginierte Speicher setzt den tatsächlichen Standort voraus. GPU, Wetter, ein anderer Blickwinkel oder ein privater Slot heben diese Pflicht nicht auf.
3. Im geprüften Archivstand enthielt keiner der 123 Takes die aktiven Profilmerkmale `FIELDBOOK_NORMAL_WORLD`, `OWNER_TREE_BANK` oder `FIELDBOOK_ROBOT_POWER`. Alle 23 Solo-Kopien unter `02-capture/solo` stimmten per SHA-256 mit der zugehörigen `02-capture/raw/<Take>/take.json` überein. 20 waren `FRGLBCEX` auf `cb182690`, drei `FRGLBCM1` auf `546b4eb0`. Auch im Git-Bestand war kein geeignetes Slotfile belegt. Persönliche Speicherorte blieben unberührt.
4. Eine gültige Station allein würde die Katze noch nicht ins Feldbuch bringen. `examples/forest_planet_global_play.rs` registriert `HomebaseLifePlugin` nur im Zweig `if complete`. Die Gesamtprobe schließt das Feldbuch aus. Die weiteren Registrierungen in `forest_asset_testfield` und der lokalen Vorschau `forest_planet_play` erfüllen den Auftrag ebenfalls nicht. Die Katze, das Feuer und der Suppentopf der Wohnstudie bleiben gesperrt.

## Was ein weiterer CPU-Lauf leisten könnte

Der [externe Scout](../director/mod.rs) prüft nur Weltquelle und Standort. Er beendet den Lauf vor Grafik, Feldbuch, tatsächlichem Kauf und Spielstand. Er prüft keine fertige HD-Szene und keine Freigabe. Ein positiver Seed wäre ein Vorschlag für das Kernteam. Für eine Ursachenanalyse wären getrennte Zähler der einzelnen Ablehnungsstufen an den vier Ausgangswelten nützlicher als eine Wiederholung derselben Suche. Es wurden für diese Zweitprüfung weder ein Build noch ein neuer Spiel- oder Suchlauf gestartet.

## Zuordnung der lokalen Diagnose

Abgeglichen wurden `captures/<Versuch>/take.json` und `logs/<Versuch>.log` im getrennten Aufnahmebereich. Die fehlgeschlagenen Starts gehören nicht zu den versiegelten Rohbildserien. Die SHA-256-Werte dienen der lokalen Wiedererkennung. Die ungekürzten Laufzeitprotokolle bleiben außerhalb des Medienpakets.

| Versuch | take.json | Log |
| --- | --- | --- |
| winter01 | `0c6804e780def8c65dcee66974cfc102facf989823406f93e5b2057c444a0af9` | `966420811c40001dbb1d002459263dcc02144981d2ec3dd12c858458d5b6770b` |
| winter02 | `f638fd447bb154c0b42bd11fa22fbd8a67ec6a3acccee8d6ab6f006e96c63186` | `f2150b0ef60c86e440bd4987d53334ae0ae7b4c7b73bb4a20de61388ebaf1931` |
| winter03 | `50f5e4b5eabeb81919d5ec42e52073d4f4637049cb8f3da2c3eac921db8b05e9` | `9ce6c982c31c697070475b341a571111a790bd5b5b230c5d66159fe265550bfa` |
| winter04 | `d24589ae55b130637eb09cace3d181a26dc83fbdc24fe824167d38af0d15c374` | `15bc476f504b8461a6ad0ba372623788a039085daa23663649736d7c6aa6c010` |
| waldcheck01 | `e806746ec062c7abd1a8517779f7e4aae16cdee75f7af744bb58c869c1276610` | `ca7133a75629b2a9ff5316dd95b138394345fc9292304636330fab3624c93674` |
| waldcheck02 | `924833ec0debbc6281881a292bd86a336db0c0027c46f56439cdbe20df617c85` | `7df20fdc46ffebcacf1c379a88d15e21a8202f46e2a9384d4c0a5a7c7a068b03` |
