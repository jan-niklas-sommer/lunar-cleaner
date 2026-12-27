# E227: Radiale Schale neuer Volumenwelten

**Produktionspfad, kein Rendertrick.** Das Bett blieb richtungsstetig und seedstabil. Bisher folgte jede Säule unabhängig dem Relief und ihren Adern; in der [E96-Baseline](../eisschichten-generator.md) springt die Außenhöhe entlang der drei 800-m-Schnitte jeweils um bis zu 4,108 / 4,341 / 4,455 m. Die garantierte Starterdecke beträgt dagegen nur 60 mm. Eine höhere Einstellungszahl allein glättet diese Unterschiede nicht.

## Profil und Wirkung

V4 enthält bereits die Generatorversion. V1 und der alte Flächenmodus ändern sich nicht. Für eine **neue** Testwelt in einer isolierten Kopie der zentralen TOML diese zwei vorhandenen Werte wählen:

| Abschnitt | Schlüssel | V1-Vergleich | V2-Probe |
|---|---|---:|---:|
| `[eisschichten]` | `generator_version` | 1 | 2 |
| `[eisschichten.materialien.eis]` | `dicke_max_m` | 1,600 m | 6,000 m |

Keine globale Ersetzung von `dicke_max_m`! Keine Änderung am alten Spielstand, am Netzformat, am Relief, am dekorativen Seed oder an Material-IDs. Alte Clients ohne V2-Unterstützung dürfen das neue Weltprofil nicht still als V1 behandeln. Beide Spielpartner brauchen den unterstützenden Stand.

V2 reserviert gewöhnliches Eis zwischen Schnee und den tiefen Lagerstätten. Nach Rundung der natürlich vorhandenen Schichten berechnet es, wie viel **gewöhnliches Eis** fehlt: In Senken strebt die Oberfläche Küstenhöhe + maximale Normaleisdicke an, auf Kuppen bleibt als Gesamtmantel mindestens die Mitte des normalen Dickenbereichs. Beispielsweise bedeutet das bei 0,040–6,000 m rund **3,02 m Mantel** und in Senken bis zu **6 m gewöhnliches Eis**; natürlich tiefe Gletscher dürfen dicker bleiben. Die vorhandenen seltenen Adern werden nicht überall nachgebaut. Gesamtlimit 24 m, Höchstwerte und Zahl der Schichten gelten vor dem Auffüllen. Der 40-m-Startbereich behält das Referenzniveau und genau 20 mm Schnee + 40 mm normales Eis; die 60 m Übergangsbreite bleiben erhalten. Es gibt keinen zusätzlichen Grafik- oder Auszahlungsbestand.

Kosten: wenige skalare Operationen und ein Durchgang über maximal die vorhandenen Schichten **pro neu generierter Makrosäule**. Unverändertes 8-m-Körperraster, begrenzter 4.096-Einträge-Cache, dieselben 25-mm-Simulationszellen. Keine Abfrage eines Naturmodells bei der Eisgenerierung, kein Aufbau aller Planetensäulen beim Start.

## Reproduzieren und Grenzen

```powershell
cargo test --locked --offline --bin eisplanet e227_shell_ -- --nocapture --test-threads=1
```

Der Seed-Test prüft je 4.096 annähernd flächengleiche Proberichtungen auf Seed 42, 43 und 44 vor/nach der Änderung. Er gibt Dickenverteilung, Außenradius relativ zur Referenzkugel, mittlere Tiefe und acht Materialmengen aus. `mean_m` ist **Stichprobenmittel der lokalen m³ je m²**, keine exakte Gesamtplanetmenge. Feldabrechnung und 98-Prozent-Abschluss benutzen weiterhin exakte Zell-mm. Ein eigener V4-Test nimmt wirklichen Abtrag außerhalb der Startkappe vor und stellt die Welt aus dem gespeicherten Profil neu her; er prüft den Produktionspfad für absolute Replica-Updates und doppelte Zustellung, nicht zwei physische Rechner.

Der Bedeckungszähler vergleicht intakte Säulen mit E107-Manifesthöhen bei Maximalskalierung: Basaltspitze **2,582 m**, Jungkiefer **2,818 m**, große Kiefer **8,295 m**. Das ist nur ein Höhenvergleich am Lot, keine Behauptung über jede geneigte Krone an tatsächlich gewählten Spawnorten. Deren Platzierungs- und Konturprüfung, Nahtgeometrie, visuelle Abnahme, Fahrt, realer Zweirechner-Koop und GPU-Kosten gehören zu den koordinierten Nachweisen. Der Starterpreis, Materialmix und die Schichtdicke am Deck bleiben exakt unverändert; zur Zeit bis zum ersten/dritten Kauf und späteren Feldabschluss folgt daraus noch kein Spielergebnis.

Technischer Vorabcheck: Unveränderte E228-Golden-Fixture, 70.877 Bytes, Dateifingerabdruck `48d9f7c1d44ac5d2` identisch mit ihrem ursprünglichen Prüfmanifest. Eigener V2-Feldtest vergleicht den hierarchischen Nenner gegen jede einzelne Referenzzelle und unabhängig gegen E94-DepthStore-Masken.

## Gemessene CPU-Werte im zentralen integrierten Testbuild

Quelle: `eisplanet-graphics-target/e227-combined-cpu-20261227.log` (E227-Ausgabe Zeilen 451–480). Drei Tests bestanden: Höhenvergleich mehrerer Seeds, Verlust von Schichtplätzen, V4-Replay/Absolutreplikation. Der vierte neuere Einzelzelltest lag noch nicht in diesem Testbuild.

| Seed | Version | P10 / Median / P90 Dicke (m) | P05–P95 Außenradius über R (m) | Mittel (m³/m²) | Fels / Jungkiefer / hoher Baum (von 4.096) |
|---|---:|---|---|---:|---|
| 42 | V1 | 0,790 / 1,854 / 9,702 | 0,718–15,653 | 3,7032 | 1759 / 1684 / 559 |
| 42 | V2 | 3,020 / 3,227 / 8,861 | 4,220–14,921 | 4,7462 | 4094 / 4094 / 456 |
| 43 | V1 | 0,778 / 1,905 / 9,837 | 0,817–15,680 | 3,7042 | 1754 / 1674 / 574 |
| 43 | V2 | 3,020 / 3,098 / 9,079 | 4,261–14,876 | 4,7433 | 4095 / 4095 / 479 |
| 44 | V1 | 0,765 / 1,848 / 9,740 | 0,529–15,391 | 3,6453 | 1738 / 1658 / 543 |
| 44 | V2 | 3,020 / 3,199 / 8,957 | 4,204–14,592 | 4,7355 | 4094 / 4094 / 466 |

Die niedrige Schichtdicke verbessert sich deutlich; der 90-%-Streuabstand der Außenhöhe sinkt von ca. 14,86 auf 10,55 m. Gewöhnliches Eis steigt an, sämtliche Stichprobenmengen der sechs tieferen Materialsorten bleiben je Seed exakt gleich. Die mittlere Dicke steigt um ca. 28–30 %. **Das ist keine unveränderte globale Spielökonomie:** späterer Feldabschluss benötigt zusätzliches Normaleis, dessen Lohn und Wärmewiderstand entsprechend schon aus dem Profil folgen. Große Kiefern sind sogar an weniger Proberichtungen vollständig höhenbedeckt (456–479 statt 543–574); die Deckung von Fels und Jungkiefer nahe 100 % beweist keine vollständige Waldschale oder kreisrunde Orbitdarstellung. Das Schalenprofil bleibt daher opt-in; Abdeckung hoher Assets und vollständige globale Schale bleiben offen. Kein "fertig" aus drei CPU-Tests ableiten.

## V3 – vollständiger radialer Mantel als opt-in Testprofil

Das erste native E227-Lookreview hat die bisherige Form nicht abgenommen. V2 ließ hohe Bäume überwiegend unbedeckt. Ein echter, deutlich dickerer radialer Mantel ist eine neue **eingefrorene Generationsversion**, keine Änderung bereits existierender V1/V2-Welten oder ein neues Grafikvolumen. Für eine isolierte **neue** Testwelt:

- `[eisschichten] generator_version = 3`
- `[eisschichten.materialien.eis] dicke_max_m = 34.0`
- `[eisschichten.verteilung] max_saeule_m = 34.0`
- `[eisschichten.relief] start_uebergang_m = 240.0`

Der normale Standard bleibt V1. Alle Einstellungen und Version gehören wie bisher in das eingefrorene WorldProfile; alte Versionen werden vollständig beibehalten, kein neues Save-Schema. Die unveränderten Relief-Grenzen -8 bis +14 m ergeben den Ziel-Außenradius `R + hoehe_min_m + gewoehnliches_eis.dicke_max_m = R + 26 m`. Außerhalb des Starterübergangs ist am erzeugten Makropunkt mindestens **12 m echter, bis auf 1 mm quantisierter Mantel** vorgesehen; tiefere Täler bekommen mehr Eis. Die 40-m-Starterkappe und Basis-/Rampenanker halten den realen 60-mm-Beginn am Referenzradius fest. Die sanfte 240-m-Übergangskurve senkt die Zielsteigung gegenüber einer abrupten dicken 60-m-Stufe. Sie beweist noch nicht, dass die diskreten physischen Makrogrenzen in Bewegung stets befahrbar sind. Hohe natürlich erzeugte Aderstapel werden nicht auf die theoretische Kugelhaut abgeschnitten: die vorhandenen echten Gletscher/seltenen Schichten bleiben erhalten, soweit das eingestellte Gesamt-/Schichtlimit sie erlaubt. Ausschließlich ein eventuell fehlender Rest am Nominalradius wird mit gewöhnlichem Eis gefüllt. Reale Überhöhungen werden gemessen, nicht durch eine zweite virtuelle Haut verschleiert.

Die Referenzzellen und das bestehende 8-m-Baseline-Lattice bleiben exakt dasselbe technische Maß. Der Zielradius gilt daher am entsprechenden Makrosäulen-Abtastpunkt, **nicht mathematisch an jedem kontinuierlichen Bodenpunkt**. Mit den erhaltenen abgetauten Reliefdetails können innerhalb/zwischen Makrobereichen physische Restabweichungen entstehen. V3 löst das globale Radialprofil und die Bedeckungsreserve; E227-Mesh-R2 bleibt für tatsächliche visuelle Übergänge zuständig. Kein Render-/Treffergefühl aus der Formel allein ableiten. Es entstehen weder globale Voxelmengen-Allokationen noch Abfragen eines Baum-Modells pro Säule.

### CPU-Prüfungen V3

`cargo test --locked --offline --bin eisplanet e227_v3_ -- --nocapture --test-threads=1`

- Reale äußere Radien über den produktiven `VolumeRound::outer_radius` und E97-Referenzzellen, 3 x 4.096 annähernd flächengleiche Seed-Abfragen außerhalb der vollständigen Starteröffnung. Rand-P05/P95 und Extremwerte getrennt vom tatsächlichen Dickenverlauf, mittleren lokalen Volumen und acht Materialmengen zählen. Natürliche tiefe Materialmengen pro verglichener Richtung nicht reduzieren. Zusätzlich 8 x 600 echte Ein-Meter-Abfragen getrennt nach Startkappe+10m, Übergang und natürlichen Makrokanten.
- E107-Originalmodellmanifest, tatsächlich deterministisch ausgewählte Kandidaten, Habitat, Variante, Bodenanker, Normalen, Maßstab und Yaw aus `RegrowthEvaluator::review_site` sowie E108-Wasser-Ausschluss. Je untersuchtem Feld die drei **höchsten realen Modell-Radialhüllen** (einschließlich Hochrelief-Felder); der bereits nativ geprüfte Seed-42-Pine-B-Kandidat (Hex 852, Face 4 / 668 / 1157) muss enthalten sein. V2/V3 vergleichen identische tatsächlich stabile Transformationen außerhalb des Starterübergangs.
- Konservative Modellhülle: Jeder skalierte Vertex ist höchstens `hypot(modellhoehe, footprint_radius)` vom realen Anker entfernt. Den maximal möglichen radialen Vertexabstand gegen 65 Abtastungen der gesamten projizierten Winkelhülle vergleichen (nicht nur Dicke am Baumfuß). Positive kleinste Reserve ist ein konservativer **Stichprobennachweis an echten Seed-Assets**, kein globaler mathematischer Einschlussbeweis und keine native GLB-Sichtprobe. Bewusst vorgesehene Starterkappe/Übergang nicht als vollständig eingefrorener Bereich testen.
- Exaktes kleines Feldintegral gegen jede tatsächliche 25-mm-Referenzzelle und E94-Masken; Unmöglichkeitsprofil (zu wenig Normaleis, um Relief und Oberflächenschichten zu decken) validiert scheitern lassen. Echter vorhandener E97→E101→V4-Save→detached Replikationsregression mit V3, nicht ein zweites Volumenmodul.

**Offene Wirtschaft:** Die notwendige echte Mantelmasse steigt deutlich. Hier wird weder ein neuer Preis noch Heiztempo oder Abschlussbonus versteckt angepasst. E194 und ein tatsächlicher erster Spieldurchlauf müssen die Auswirkungen untersuchen, bevor dieses Opt-in-Profil allgemeiner Standard werden kann. Vollständige Naht-/LOD-/Kollisions-, native Sicht-, Klang- und Koop-Abnahme verbleibt offen.

### V3 integrierter CPU-Lauf R6 (240-m-Startübergang)

Quelle: zentraler tatsächlicher Testlog `e227-combined-cpu-r6-20261227.log`. Die Radialhülle, der E94-Referenzzellenvergleich und neuer V4/Absolut-Replikationspfad bestanden. Pro Seed 4.074 annähernd flächengleiche natürliche Proberichtungen (bewusste Starterausnahme und Makrorand ausgeschlossen):

| Seed | R+ Außenradius P05 / Median / P95 (m) | Äußerste Radien (m über R) | Mindestdicke / Median / maximale Dicke (m) | Mittlere tatsächliche Dicke V1 → V2 → V3 (m) |
|---|---|---|---|---|
| 42 | 25,365 / 25,999 / 26,632 | 24,233 – 27,586 | 15,357 / 23,021 / 31,178 | 3,713 → 4,755 → **22,953** |
| 43 | 25,378 / 25,995 / 26,645 | 24,534 – 27,591 | 15,999 / 23,018 / 30,739 | 3,714 → 4,751 → **22,970** |
| 44 | 25,381 / 26,009 / 26,643 | 24,432 – 28,302 | 15,654 / 23,083 / 30,154 | 3,652 → 4,740 → **23,065** |

Die 90-%-Streuspanne der natürlichen Außenhöhe ist von 10,38–10,70 m in V2 auf **1,26–1,27 m** gesunken. Bei allen 3 x 4.074 Proberichtungen lieferte V3 dieselben tatsächlichen sechs tieferen Materialmengen wie V2; die gemessene tiefere Materialsumme wurde nicht geopfert. Mehrmasse gegenüber V1 etwa **6,18× bis 6,32×**, gegenüber V2 etwa **4,83× bis 4,87×** in dieser natürlichen Stichprobe. Kein universeller Spielzeitfaktor, da zugängliche Startermasse und Wärmebedarf sich separat verhalten. Das ist eine große echte Wirtschaftsauswirkung: **kein automatischer Defaultwechsel**.

An acht tatsächlichen 1-m-Schnittwegen je Seed beträgt der größte gemessene Schritt unmittelbar im Start-/ersten 10-m-Rampenteil von V3 0,156–0,175 m (vorher V1 bis 0,707 m). Im längeren Übergang verbleiben 2,155–2,558 m, außerhalb 1,570–2,430 m. Diese echten Makrokanten sind noch nicht dynamisch durchgehend befahrbar; die E227-Geometrie-/Kollisionsabnahme bleibt offen. Das kleine exakte Feld mit 241.260 realen Referenzzellen stimmte materialgenau beim expliziten Summenzähler und DepthStore überein; analytische Prüfungssumme 0,802 ms in diesem Testlauf. Der 3-Seed-Envelope-/Pfadtest meldete pro Seed etwa 51–53 ms, kein vollständiger Performance-Benchmark.

R6 war insgesamt **652 pass, 1 fail**: Die frühere generische Naturprüfung hatte den obligatorischen früher nativ verifizierten Pine-B-Kandidaten vor Setzen des Witness-Flags mit der pauschalen Starterübergangsgrenze verworfen. Seine dokumentierte originale E104-Bodenposition liegt ungefähr 132 m von der kanonischen Basis entfernt, tatsächlich **innerhalb** des verlängerten V3-Übergangs. Die korrigierte Prüfung behandelt ihn separat: originale V2-Eignung, real gleiche CandidateId und Original-Anker prüfen, tatsächliche V3-Eignung getrennt prüfen, beide vollständigen konservativen Modellhüllen je 65-mal an der tatsächlichen Oberfläche abtasten. Außerhalb der Starterausnahme bleibt die Hochbaumwertung unverändert. Kein behauptetes bestandenes Witness vor diesem neuen Messlauf.
