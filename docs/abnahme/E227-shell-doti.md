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
