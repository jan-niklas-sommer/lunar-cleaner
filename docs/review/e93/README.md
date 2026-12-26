# E93 – Abnahme Weltprofil & acht Eissorten

Die Konfigurationsschicht ist eigenständig und aktiviert noch keinen
Volumenspielmodus. `Balancing` (einschließlich bisheriger Postcard-Schemafelder)
bleibt unverändert. `Balancing::load_bundle(path)` liest eine Datei einmal,
`parse_with_strata` ergibt die bisherigen Werte und optional das neue
`StrataSettings`-Paket. Fehlt der gesamte Abschnitt in einer alten TOML,
bleibt der Tiefenmodus ausdrücklich abwesend. `freeze(WorldSeed, &WorldSettings)`
validiert und kopiert die vollständige Konfiguration in den serialisierbaren
`WorldProfile`, einschließlich Generatorversion, Radius, Rasterziel,
Abschlussschwelle, Gasfeldverteilung, Material-/Wärmeregeln und
Resttarif. Ein Gast darf bei der späteren E102/E103-Integration ausschließlich
das Hostprofil erhalten; alte Saves werden nicht nachträglich als Volumenwelt
erzeugt oder vergütet.

## Stabile Materialidentität

| u8 / Postcard-Variante | TOML-Key | Name |
|---:|---|---|
| 0 | schnee | Schnee |
| 1 | eis | Normales Eis |
| 2 | gletschereis | Gletschereis |
| 3 | blaueis | Blaueis |
| 4 | schwarzeis | Schwarzeis |
| 5 | kristalleis | Kristalleis |
| 6 | uralt_eis | Uraltes Eis |
| 7 | alien_eis | Alien-Eis |

Die IDs werden nicht umsortiert. Werkzeuge und Maschinen verwenden sieben
typisierte Familien: Atem, Funke, Flamme, Lava, Plasma, Gasmaschine, Roboter.
G-Klasse/Cessna erzeugen weiterhin keine Wärme; Fahrzeughelfer übernimmt
die Familie des gefahrenen Fahrzeugs. Wärme ist abstrakte SWE, nicht reale
thermische Physik. Die Wärmeäquivalenttiefe steht ebenfalls in der
zentralen TOML, nicht in der Werkzeugimplementierung. Nullwirkung auf
hartem Material ist zulässig; jede Sorte muss aber mit einer Handwerkzeugfamilie
abbaufähig sein. Beide Startschichten müssen Atemwirkung haben. Positive
Startpulse unterhalb der Mikro-SWE-Auflösung und unmögliche Starterlöse
werden seit dem E101-Folgecommit abgewiesen.

Der Starter besteht aus Schnee über normalem Eis. Beide Schichten
werden getrennt auf ganze Millimeter gerundet und dann summiert. Das
Starterbett liegt genau 60 mm unter der ursprünglichen Außenhaut am
definierten Basisanker. Der Übergang beginnt außerhalb des 40 m großen
inneren Korridors; die anschließende Breite beträgt 60 m. Root-E95/E96
verwenden dieselben eingefrorenen Werte, nicht Kamera oder lokalen Seed.
Die 10,65 m tiefe Beispielsäule verdeutlicht die Schichtung, erzwingt sie
aber nicht weltweit. Gewichte, Dicken, Werkzeugwirkungsgrade, fehlende
Material-/Familienzeilen, geometrische Grenzen und unterstützte
Generatorversion werden mit Schlüsselpfaden geprüft.

## E93-Rechenprobe: tatsächlich ohne Neukompilieren

Aufgerufen am 26.12.2026 (Feature-Basis 41491c5, E93-Code d82c3ea):

    python tools/balancing.py --schichten

Danach dieselbe Datei isoliert kopiert, zwei Werte geändert (Schneedicke
im `start`-Array 0,020 → 0,040 m und `schnee.erloes_pro_m3` 50 → 60),
und die alternative Datei mit aufgerufen:

    python tools/balancing.py --schichten --datei e93-variant-demo.toml

| Rechenwert | Zentrale TOML | Alternative |
|---|---:|---:|
| Acht Gewichte, Summe | 1,000 | 1,000 |
| Startdicke | 60 mm | 80 mm |
| Startvolumen pro Referenz-m² | 0,060 m³ | 0,080 m³ |
| Intrinsischer Wärmebedarf | 0,100 SWE | 0,120 SWE |
| Vollständiger direkter Startmaterialerlös/m² | 2,0000 | 3,4000 |
| Gletschersäule | 10,650 m³/m² | 10,650 m³/m² |
| Vollständiger direkter Gletschererlös/m² | 850,2500 | 851,4500 |
| Idealer erster Feuerstein-Kauf, solo | 30,0 s | 25,0 s |
| Idealer erster Feuerstein-Kauf, zwei getrennte Schnee-Arbeitsorte | 15,0 s | 12,5 s |

Beide Aufrufe Exit 0. Die alternative Datei wurde nach der Probe
entfernt; SHA256 der eigentlichen `assets/balancing.toml` vor und nach
der Probe war identisch. Der bisherige Flächenbericht
`python tools/balancing.py` lief danach unverändert (50,265 km²,
4.842 Felder bei E90-Geometrie).

Das sind **Modellwerte**, keine echte gemessene Freischaltzeit und keine
Seed-/Volumengenerierung. Neue automatische Restvergütung wird in E101
maximal zum eingefrorenen Basistarif (derzeit 25 Geld/m³), höchstens
aber zum tatsächlichen Materialtarif ausgeführt; die Altoption bleibt
unverändert.

## Technische Tests und Abgrenzung

Der Hauptagent meldete nach Integration des ursprünglichen E93-Commits
d82c3ea (gemeinsam mit E94/E95/E100) 174 bestandene Tests, 0 Fehler,
5 ignorierte. E93 prüft dort Postcard-ID-Reihenfolge, vollständiges
Profil-Roundtrip, reproduzierbare Seed-Domänen, Änderungsfestigkeit
eines eingefrorenen Profils, fehlende Zuordnung, ungültige Gewichte,
negative Dicke, nicht abbaubares Material, Starter-Anordnung,
Generator-/Relief-/Katalogkompatibilität und bytegleiche Legacy-Balancing-
Serialisierung mit/ohne optionalen Tiefenabschnitt. Der Folgecommit
88a24b5 ergänzt den eingefrorenen Resttarif, eine zusätzliche
Startpuls-Auflösungsprüfung sowie Negativfälle direkt am tatsächlichen
TOML-Ladepfad; dessen erneute zentrale Testausführung wird separat
integriert. Keine parallelen Cargo-Builds gestartet.

E93-Konfigurationsvertrag und Rechenprobe sind erfüllt. Sichtbare
Landschaft, generierte Schichten sowie echte Host/Gast-/Save-Rejoin-
Volumenrunden sind Abnahmen der abhängigen Tickets und werden durch
dieses Dokument nicht behauptet.
