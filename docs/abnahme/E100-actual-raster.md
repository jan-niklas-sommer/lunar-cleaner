# E100 — tatsächlich gerasterter Werkzeugvergleich bei 30 Hz

**Ausgeführt und bestanden:** zentraler Testlauf auf `19072b4` am 27.12.2026
(`cargo test tools::actual_qa -- --nocapture`, Ausgabedatei
`e112-actual-emitter-retest.log`): **2 bestanden, 0 fehlgeschlagen,
330 gefiltert, 2,06 s**. Die beiden Prüffälle stammen aus `6db02c7` und dem
korrigierten Naturstandort-Vorabtest `fd0f03b`; die später ergänzte
Hartmaterial-Sonderprobe ist nicht Teil dieser zwei Ergebnisse.

## Methode und Grenzen

- Für jedes Werkzeug neue unabhängige echte Volumenwelt mit eingefrorenem
  Produktionsprofil und Seed 42. Tatsächlicher `SessionPlugin`-Hostpfad:
  `Outbox`-Kauf/Wechsel und normale Walk-/UseTool-Aktionen, autoritative
  Fußbewegung, tatsächliche Atem-/Schlag-/Dauerwerkzeug-/Projektilsysteme,
  gewöhnlicher `IcePlugin`-Thaw, E97-Tiefenraster und E101-Beleg. Nur
  Grafik/Ton sind nicht installiert. Takt und Wärme kommen aus den
  Produktionssystemen; keine Nachbildung der Wärmeformel.
- **60 tatsächlich simulierte Halte-Ticks bei 30 Hz = 2 s** je Werkzeug.
  Danach echte Loslassaktion und nur Restflug bereits abgefeuerter
  Spielprojektile. In allen 18 ausgeführten Fällen genügte ein einziger
  Loslass-Tick. Kein zusätzliches Heizen.
- Einheitliche stationäre Zielsuchregel: 65 % der jeweiligen Reichweite,
  auf 0,10–6 m begrenzt; Zielradius bei jedem Tick aus der echten
  verbleibenden Oberfläche. Keine Bewegung zum Überstreichen der Fläche,
  keine maximale Strahlreichweitenmessung. Die Naturprobe sucht bewusst
  eine für den echten Atem erreichbare zusammenhängende Eisoberfläche,
  nicht nur ebenes Relief. Erstversuch war deshalb fehlgeschlagen:
  über 4 m Eis an den Füßen, am kurzen Ziel aber nur 3.493 mm, also reale
  vertikale Reichweitengrenze. Standortwahl per echter Fußauflage,
  Baseline-Spalte und Produktionsray korrigiert, keine Reichweiten-
  oder Abtragswerte gelockert.
- Effektives belegtes Teamkonto für den isolierten Testkauf über
  **Test-Startgeld** (höchster tatsächlicher Katalogpreis + 10) im
  Balancing-Klon; jede reguläre Abbuchung und Auswahl geprüft.
  Produktions-TOML, Preise, Reichweiten, Intervalle, Wirkungsgrade und
  eingefrorenes Welt-/Materialprofil unverändert; **kein Bezahlbarkeits-
  oder normales Spielfortschrittsurteil** aus dieser Kaufprobe.
- Quer-/Längsspanne = Begrenzung der tatsächlich um mindestens einen mm
  abgetragenen Zellen in der körperfesten Referenzmeter-Tangentialprojektion;
  ganze tatsächliche Zellrechtecke, kein nomineller Strahldurchmesser.
  Fläche = exakte Zahl dieser Zellen × tatsächliche Referenzfläche im
  jeweiligen Feld, max. Abtrag = tatsächliche mm-Tiefe aus dem
  Tiefenspeicher (FINISHED anhand der echten Ausgangsspalte aufgelöst).
  m³ nach Sorte ausschließlich aus bestätigten direkten E97-Deltas,
  gegen die echte Feldsumme und den E101-Kontostand abgeglichen. In keinem
  Vergleich Automatikrest oder Feldbonus. Unwirksame Restwärme allein
  zählt nicht als abgetragene Fläche.

## E90-Starterkorridor: alle 14 Werkzeuge

Realer 60-mm-Startaufbau (Schnee und Eis), außerhalb der Basis;
alle tatsächlich abgetragenen Zellen blieben im gemeinsamen
eingefrorenen Startkorridor. m³ = direkte bestätigte Menge;
die sechs anderen Sorten waren in allen Starterfällen exakt null.

| Werkzeug | Treffer / Belege | Quer × längs (m) | Fläche (m²) | max. mm | Schnee (m³) | Eis (m³) | gesamt m³ |
|---|---:|---:|---:|---:|---:|---:|---:|
| atem | 2 / 2 | 0.126832 × 0.134170 | 0.010000 | 25 | 0.000200000 | 0.000045000 | 0.000245000 |
| feuerstock | 8 / 7 | 0.180047 × 0.196630 | 0.023750 | 60 | 0.000475000 | 0.000949999 | 0.001424999 |
| feuerzeug | 60 / 11 | 0.220520 × 0.213207 | 0.031250 | 60 | 0.000625000 | 0.001249999 | 0.001874999 |
| sturmfeuerzeug | 60 / 6 | 0.268321 × 0.275667 | 0.050625 | 60 | 0.001012499 | 0.002024999 | 0.003037498 |
| bunsenbrenner | 60 / 13 | 0.380496 × 1.328970 | 0.455000 | 60 | 0.009099993 | 0.018199987 | 0.027299980 |
| unkrautbrenner | 60 / 4 | 0.829193 × 0.430259 | 0.320000 | 60 | 0.006399995 | 0.012799991 | 0.019199986 |
| doppel_unkrautbrenner | 120 / 4 | 1.630325 × 0.430620 | 0.640000 | 60 | 0.012799991 | 0.025599981 | 0.038399972 |
| flammenwerfer | 60 / 22 | 2.997708 × 5.989162 | 8.999368 | 60 | 0.179987368 | 0.359974736 | 0.539962104 |
| grosser_flammenwerfer | 60 / 16 | 5.006544 × 8.989110 | 22.501858 | 60 | 0.450037170 | 0.900074340 | 1.350111510 |
| lava_gun | 60 / 1 | 0.531088 × 6.029158 | 2.999373 | 60 | 0.059987456 | 0.119974912 | 0.179962368 |
| lavawerfer | 2 / 2 | 8.770711 × 8.788155 | 60.186206 | 60 | 1.203724117 | 2.407448234 | 3.611172351 |
| plasmapistole | 4 / 1 | 8.011620 × 8.007043 | 50.000588 | 60 | 1.000011766 | 2.000023533 | 3.000035299 |
| plasmagewehr | 8 / 1 | 8.011620 × 8.007043 | 50.000588 | 60 | 1.000011766 | 2.000023533 | 3.000035299 |
| plasmawerfer | 1 / 1 | 31.945605 × 31.946907 | 799.995575 | 60 | 15.999911506 | 31.999823013 | 47.999734519 |

Die Größenordnungen sind tatsächlich gerastert: großer Flammenwerfer
5,006544 m quer gegen Lava Gun 0,531088 m; der einmalige größte
Plasma-Einschlag hat 1.279.999 tatsächlich positive Zellen, 799,995575 m²
auf der Referenzfläche. Starke Werkzeuge erreichen in der kleinen
Starterspalte die vollständigen 60 mm; weitere stationäre Treffer
werden dort nicht erneut bezahlt (beispielsweise Plasmapistole vier
Treffer, ein vergüteter direkter Beleg). Deshalb sind dort gleiche
maximale Abtragstiefen **kein** Nachweis gleicher Tiefenspezialisierung.

## Echte unveränderte Naturspalten: vier repräsentative Werkzeuge

Gleicher generierter tiefer Standort mit vorheriger echter
Atem-/Reichweitenprüfung. Gleicher Fußpunkt und Ausrichtung; die
unterschiedlichen tatsächlichen Zieldistanzen nach obiger Regel führen
in der natürlichen Welt zu unterschiedlichen Ausgangsspalten. Kein
beschleunigter Vorabtrag, alle vier Fälle mit normaler Werkzeugwirkung:

| Werkzeug | Ausgang am Ziel (mm) | Treffer / Belege | Quer × längs (m) | Fläche (m²) | max. mm | Schnee (m³) | Eis (m³) | Gletscher (m³) | gesamt m³ |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| atem | 5059 | 2 / 2 | 0.100000 × 0.100000 | 0.010000 | 41 | 0.000394989 | 0.000000000 | 0.000000000 | 0.000394989 |
| grosser_flammenwerfer | 3493 | 60 / 60 | 4.999991 × 8.949973 | 22.499372 | 285 | 2.338823488 | 3.073525487 | 0.000000000 | 5.412348975 |
| lava_gun | 3493 | 60 / 60 | 0.500000 × 5.999992 | 2.999916 | 2913 | 0.310991322 | 1.739951449 | 6.656647380 | 8.707590151 |
| plasmagewehr | 3493 | 8 / 8 | 7.999992 × 7.999964 | 49.996105 | 1045 | 5.199594912 | 29.397709694 | 17.600191389 | 52.197495994 |

Die fünf nicht getroffenen Sorten (Blau, Schwarz, Kristall, Uralt, Alien)
sind in diesen vier bestimmten unberührten Naturfällen tatsächlich null.
Hier zeigt sich reale Spezialisierung statt der Starter-Sättigung:
5 m breiter Flammenkorridor bis 285 mm, 0,50 m schmale Lava-Rinne bis
2.913 mm, Plasma-Gewehr mit acht tatsächlichen Treffern über fast 50 m²
und 52,197495994 m³. Dies ist ein stationärer Vergleich für genau
diesen Standort, kein Versprechen über überall homogene Maximalrates.

## Zusätzliche Abnahme

Die bereits ausgeführte [14 × 8 Material-Kernel-Tabelle](E100-E101-kern.md)
liefert separat die quantisierten Volumina für jede der acht Sorten;
dieser neue Test misst statt der früheren nominellen Breiten nun die
wirklichen Produktions-Emitter auf der echten Kugel. E111 behandelt
tatsächliche Bezahlbarkeit/Progression, E106 die verständliche
Schwachwerkzeug-/Materialrückmeldung. Die ergänzende tatsächliche
Kristallprobe auf demselben geprüften E110-Freilegungsstand vergleicht
unter unveränderten Produktionsraten Atem mit Plasma; ihr Ausführungs-
ergebnis folgt getrennt. Keine GPU-, Ton-, Zwei-PC- oder subjektive
Spielabnahme allein aus diesen zwei CPU-Prüfungen ableiten.

## Harter Kristall: tatsächliche normale Atem-/Plasma-Gegenprobe

Auf dem integrierten Stand `7fd1680` sind anschließend **3 von 3
E100-Emitterprüfungen** bestanden (0 Fehler, 330 gefiltert, 2,27 s,
`e112-crystal-emitter-tests.log`). Beide früheren Vergleiche wurden dabei
erneut erfolgreich ausgeführt.

Aus dem unveränderten Seed 42 wählt die E110-Vorbereitung ein tatsächlich
generiertes, einheitliches lokales Kristallvorkommen. Der obere Aufbau
wurde pro unabhängiger Welt über den geprüften E97/E101-Vorgang gezielt
entfernt: gleicher Mittelpunkt, exakt 4.000 mm am Zentrum und
16,620007714 m³ tatsächlicher Vorabtrag. **Diese beschleunigte
Materialfreilegung ist nur Testaufbau; sie zählt nicht zum
Werkzeugvergleich.** Anschließend identischer tatsächlicher
Fußpunkt in 0,30 m Abstand und zwei Sekunden (60 Ticks bei 30 Hz)
normale Host-Aktionen mit unveränderter Werkzeugwirkung. Ein echter
Loslass-Tick, kein zusätzlicher beschleunigter Wärmeeintrag.

| Werkzeug | normaler Kaufpreis | tatsächliche Wärmeangebote / Belege | angebotene µ-Wärmeeinheiten | zusätzlicher Abtrag Mitte (mm) | direkt Kristall (m³) | gesamt zusätzlich (m³) | tatsächlich zusätzlich verdient |
|---|---:|---:|---:|---:|---:|---:|---:|
| atem | 0 | 2 / 0 | 400 | 0 | 0 | 0 | 0 |
| plasmapistole | 12.000 | 4 / 4 | 100.000.000 | 82 | 0,340710158 | 23,343828960 | 842,882413096 |

Der **Atem trifft tatsächlich**, bringt auf dem exponierten Kristall
aber keinen Abtrag, keinen vergüteten Beleg und kein Geld. Die normale
Plasmapistole löst Kristall direkt; ihr größerer Einschlagsbereich
erfasst zusätzlich die umliegenden nicht vollständig freigelegten
anderen Sorten. Deshalb ist nur 0,340710158 m³ der direkte
Kristallanteil, nicht die gesamte 23,343828960 m³. Geprüft sind die
Einzelbelege, exakte Differenz des Weltvolumens, direkte
sortenspezifische Vergütung und tatsächlicher gültiger Kontostand;
kein Automatikrest. Dieses Ergebnis ergänzt die tatsächliche
Spezialisierungsprobe. Die normale Bezahlbarkeit und sichtbare
Rückmeldung bleiben separat E111/E106, nicht durch Test-Startgeld
oder diesen CPU-Test ersetzt.
