# E96 – Eisschichten und Adern: Generator und exakte Feldbilanz

## Ausführung

E96-Implementierung `5615777`, exakter E97-Feldsummenadapter `9b2eed0`, sichtbare Überarbeitung `54114a0`. Geprüft mit Bevy 0.20.1 und dem eingefrorenen E93-Profil, nativem Windows/Rust 1.99.1 auf Ryzen 9 3900X. **Keine globale Tiefenmatrix und keine gerenderten Spielaufnahmen**: die Belege sind tatsächliche CPU-Abfragen aus dem integrierten Testbuild. Laufzeit-, Kamera-, Kollisions- und Koopbildprüfung erfolgen in E98/E99/E105.

```powershell
$env:EISPLANET_E96_REVIEW_DIR="e96-strata-review"
cargo test --locked --offline --bin eisplanet planet::strata::tests:: -- --nocapture
python tools/strata_section_image.py e96-strata-review docs/review/e96/strata-cross-sections.png -5 25
```

Der gleiche immutable E95 Bodenradius, Feuchte und Startgewicht werden verwendet. FastNoise Lite OpenSimplex2/FBm, dreidimensionale Koordinaten in Körpermetern auch entlang der radialen Ablagerungstiefe, zweistufiger Domain Warp aus dem frozen profile, unabhängige Seeds pro Material. Schnee und normales Eis an der Oberfläche, Gletscher durch kohärente breite Rauschbänder mit polarem Dicken-/Flächenfaktor, andere seltene Materialien in schmaleren, tiefer liegenden Rauschbändern; tatsächliche Schichten unten nach oben Alien/Uralt/Kristall/Schwarz/Blau/Gletscher/Eis/Schnee. Gewichte steuern Vorkommen der tieferen Bänder, nicht eine garantierte globale Massenquote. Oberflächenmaterialien sichern bei positiven Gewichten einen Einstieg; Startschichten explizit eingefroren. Ein fehlendes Band erzeugt keine überlappende oder negative Dicke. Pro Material einmal auf Millimeter runden, Nullschichten entfernen, konfigurierte Maximaldicke und Schichtzahl einhalten; das tiefste Material tritt nötigenfalls zugunsten der oberen Schichten zurück. Polar-Mehrdicke wächst oberhalb der jeweiligen Material-Minimumdicke. Kein Ersatz durch Bildschirm- oder Hex-RNG.

### Exakte, adaptive Referenzzellbilanz

8-m-kartesisches technisches Generator-v1-Ablagerungsgitter = fünf volle 1,6-m-Kacheln. Diese Auflösung ist Teil des technischen Generatorformats, wie die 2,5-cm-Wärmezelle; keine LOD oder nachträglich veränderliche Spielkonstante. Jede unveränderte Referenzzelle fragt den normierten Mittelpunkt **ihres globalen Körperswürfels** ab, nicht den Mittelpunkt ihres Hexfeldes. Deshalb identische Spuren und Schichten über Feldgrenzen. Gewollt sind nur die quantisierten Änderungen an Grenzen der globalen Ablagerungswürfel. Der Boden bleibt richtungsstetig. Die exakte Starter-Kappe wird unabhängig von der Würfelmittelpunktlage erzwungen, damit auch eine enge konfigurierte Rampe passt.

Die Initialmenge je Feld wird aus gültigen `Rows::of_hex`-Zeilenspannen gezählt. `Baseline.uniform` darf nur dann eine gemeinsame Baseline liefern, wenn die inverse Lambert-Abbildung analytisch beweist, dass **alle** entsprechenden Zellmittelpunkte in derselben globalen Würfelzelle (oder vollständig in der Starter-Kappe) liegen. Herleitung: größte Singularzahl der inversen Lambert-Abbildung in Metern ist 1/sqrt(1−|p|²/(4R²)); der maximale Abstand zur Rechteckmitte liefert eine konservative XYZ-Hülle einschließlich Rundungstoleranz und Chord-Abstand zur Starter-Kappe. Andernfalls weiter unterteilen bis zur tatsächlich einzelnen Referenzzelle. Hierarchischen exakten Zähler mit Feldrandspanne schneiden, Material-mm pro Zelle × Anzahl der gültigen Zellen summieren in u128. E97 weist danach die Referenzfläche pro Zelle zu. Weder Approximation durch Stichprobe noch über die Kamera verfeinerter, veränderlicher Nenner. Bounded Cache von 4.096 tatsächlich abgefragten Würfelsäulen; lokaler Schlüssel-Cache beim Feldintegral; keine Allokation pro Weltzelle.

## Tatsächliche CPU-Prüfungen

Vier E96-Tests im integrierten Build **4/4 bestanden**, gesamtes Foundation-Paket **193 bestanden, 5 ignoriert, 0 fehlgeschlagen** (Root-Abnahme dieses Standes). 97 nachgewiesen einheitliche 64×64-Regionen jeweils **jede Zelle** gegen den Originalsampler geprüft, 78 zu Recht nicht einheitliche Regionen; alle 72.600 Kantenabfragen über zwei unabhängige Hexprojektionen inklusive aller Fünfecke ohne Schichtabweichung. Das kleine Feld mit 241.260 realen geklippten Zellen: identische Zählung und alle acht Materialmengen zwischen analytischer Hierarchie, vollständiger expliziter Zellschleife und E94 DepthStore-Maskenmessung. Die normale 2-km-Welt hat 4.842 Felder, aber es wurde bewusst **kein globaler Startlauf aller Felder** behauptet.

| Exakte normale Feldsumme (lazy) | Vorher | Nach Überarbeitung |
| --- | ---: | ---: |
| Seed 42, echtes Startfeld, 15.443.336 Zellen | 35,540 ms | 34,786 ms |
| Seed 43, Hex 20, 15.676.033 Zellen | 60,822 ms | 53,341 ms |
| Seed 44, Hex 20, 15.676.033 Zellen | 53,686 ms | 53,118 ms |

Einmalige Nenner je berührtes Feld; Startfeld kann vorgeladen werden. Nicht auf alle Felder beim Start multiplizieren. Kein vorgeblicher globaler Volumenprozentsatz ohne vollständigen globalen Nenner. Das optionale Testexport-Skript lief in einer isolierten CPU-Probe, keine Spielersaves.

3 Seeds × 4.096 annähernd flächengleiche Proberichtungen; alle acht Materialien insgesamt vorhanden, keine negativen oder überlappenden Schichten, Gesamt-/Schichtgrenzen eingehalten, frischer Generator liefert gleiche Abfrage. Mittlere Gletscherdicke in polarer Probe ca. 8.123–8.302 mm gegenüber äquatorial 989–1.002 mm je Seed. Separate reale Schnitte ab der Basis über 801 richtungsabhängige Meterpunkte:

| Summe Schicht-mm über 801 Schnittabfragen (keine Flächen- oder Gesamtplanetmenge) | Seed 42 | Seed 43 | Seed 44 |
|---|---:|---:|---:|
| Schnee | 95.632 | 98.117 | 85.787 |
| Eis | 636.520 | 517.955 | 535.508 |
| Gletscher | 1.077.071 | 1.868.257 | 2.134.276 |
| Blau | 195.231 | 198.493 | 150.073 |
| Schwarz | 56.054 | 100.645 | 39.714 |
| Kristall | 8.944 | 22.457 | 6.694 |
| Uraltes | 1.384 | 55.358 | 6.673 |
| Alien | 360 | 2.912 | 257 |

Startboden −60 mm, 40 mm normales Eis plus 20 mm Schnee, genau Referenzaußenradius bis 40 m. Erreichbar im tatsächlichen Basis-/Rampenanker ohne zusätzliche Schicht oder Stufe. Die Seed-43-Kristallader zeigt aufeinanderfolgende reale Samples bei 602/603 m in **Hex 894/895**; Schwarz-Eis bei 655/656 m in **Hex 895/913**, ohne Feldwechsel als Materialgrenze. Beide sind aus derselben globalen Koordinatenfunktion, keine dekorativen Ader-Texturen.

## Bildkritik und Überarbeitung

Vorher – binärer Cellular-Gletscher: technisch nahtfrei, sichtbare unnatürliche hohe Abbruchwände an Ablagerungsblöcken.

![E96 ursprüngliche tatsächliche CPU-Schnitte](review/e96/strata-cross-sections-before.png)

Nachher – breite domain-warped Simplex-Schicht mit weicher Ausdünnung der Dicke zur Bandkante, polare Mehrdicke nur oberhalb Material-Minimum; seltene Bänder ebenfalls geglättet.

![E96 überarbeitete tatsächliche CPU-Schnitte](review/e96/strata-cross-sections.png)

Gleicher Maßstab −5..25 m, 0..800 m Weg. Anwesenheitsstreifen unter dem jeweiligen Schnitt markieren auch sehr dünne Lagen, ohne deren Dicke im eigentlichen Schnitt zu verfälschen; gestrichelte Linien sind tatsächliche Hexwechsel. Die Ausgangskappe ist in allen drei Seeds exakt flach. Größte 1-m-Außenhaut-Höhendifferenz im gesamten Schnitt 8,305 / 3,535 / 10,614 m vorher gegenüber **4,108 / 4,341 / 4,455 m** nachher. Glättung hilft insbesondere Seed 42 und 44; Seed 43 besitzt durch die neue kontinuierliche Verteilung mehr zusammenhängenden Gletscher und damit höhere lokale Sprünge (ehrlicher Tradeoff). Kein Maximalsprung im verglichenen Pfad liegt an einer Hexkante. Die sichtbaren würfelbedingten Stufen sind verbleibende technische Ablagerungsdiskretisierung, nicht geheilte oder vorgetäuschte Hexnähte. Im 40..100-m-Übergang bleiben lokale Abstände bis 2,274 / 3,260 / 2,672 m pro 1-m-Sample möglich; **keine geglättete Physik oder unbewiesene Durchgehbarkeit** behauptet. E98/E99 müssen die tatsächliche, auch steile Außenhaut abbilden und E105 den Übergang spielerisch kontrollieren. Weitere Generatoränderung erfordert nach Auslieferung einen neuen Generatorversionsvertrag.

## Ergebnis

E96 technische Kriterien erfüllt: reproduzierbare Schnittbilder und Mengen mehrerer Seeds, exakter Starteranker, polare Gletscher und über Feldkanten fortlaufende Adern, keine chart-bedingte Diskontinuität, und invariant exakte Initialmengen bei Detailwechsel. Der Spielerblick/Überflug, sichtbare Wände, Kollision (auch an hohen globalen Schichtstufen) und zwei physische Koop-Rechner sind Folgeabnahme E98/E99/E105 und werden nicht aus diesem CPU-Test abgeleitet.
