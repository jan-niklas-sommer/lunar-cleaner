# E225 · Zweite Hörprobe

[Offline-Vergleich](Klangvergleich.html) lokal im Browser öffnen. A entspricht bei den 20 markierten Geräuschen der ersten Überarbeitung, B der zweiten. Mit `python tools/audio/gallery.py --after 3abfa75` neu erzeugen.

## Einzelklänge

Die Konsole hat eine geriffelte Führung, einen gefederten Stift und eine Glasabdeckung. Beim Zurückgehen läuft die Führung gegen einen Anschlag. Beim Kauf schwingt das Glas länger nach. Im ersten Durchlauf ähnelten sich Einzel- und Mehrfachabschluss zu stark. Die zweite Bruchkante setzt nun beim Mehrfachabschluss deutlich später ein. Die Hörprobe fand an Einzeldateien statt.

## Technik

PCM16 mono, 48 kHz. Die Länge blieb gleich, keine Datei clippt. Der Randübergang liegt höchstens beim 99,9. Perzentil der internen Sampledifferenzen. Die erneute Synthese mit NumPy 2.5.5 war bytegleich. Die Pegel sind RMS-Werte der Dateien.

| Nr. | Geräusch | Dauer in ms | Runde 1 in dBFS | Runde 2 in dBFS |
| --- | --- | ---: | ---: | ---: |
| 01 | Atem | 520 | -12.8 | -13.5 |
| 02 | Feuerstock | 190 | -17.8 | -17.8 |
| 03 | Feuerzeug | 1300 | -12.4 | -12.5 |
| 14 | Plasmagewehr | 170 | -13.6 | -13.8 |
| 15 | Plasma · Treffer | 260 | -14.1 | -13.6 |
| 18 | Schmelzendes Eis | 850 | -15.7 | -15.8 |
| 19 | Schritt auf Eis | 180 | -18.6 | -18.6 |
| 23 | Jetpack · Zündung | 280 | -15.9 | -15.9 |
| 25 | Jetpack · Abkühlen | 380 | -17.1 | -17.1 |
| 32 | Maschinenbrenner | 1600 | -13.2 | -12.8 |
| 34 | Gas nachfüllen | 1200 | -13.9 | -13.8 |
| 38 | Fokuswechsel | 64 | -22.4 | -22.2 |
| 39 | Bestätigen | 112 | -20.1 | -19.7 |
| 40 | Zurück | 90 | -21.2 | -21.3 |
| 41 | Abgelehnt | 145 | -22.1 | -22.0 |
| 42 | Kauf | 236 | -21.4 | -20.9 |
| 43 | Verbindungsfehler | 193 | -24.2 | -24.2 |
| 45 | Feld abgeschlossen | 520 | -23.9 | -23.9 |
| 46 | Mehrfachabschluss | 580 | -22.6 | -22.6 |
| 47 | Sieg | 920 | -22.6 | -22.6 |

## Solotest

Gleicher E112-Build und gleiche Testparameter wie im Ticket. In einem separaten Ordner die Assets aus `f3c9387` mit exakt den 20 neuen WAVs aus `3abfa75` kombiniert. Der Build akzeptiert das inzwischen geänderte Balancing-Schema von `f94a059` nicht. Die Ereignisse bestätigen den Spielablauf. Hörabnahme auf aktuellem Build und im Koop offen.

```text
tool result active=true confirmed_hit=true new_thaw=true switched=true native_or_synthetic_fixture
case=tool:feuerstock frames=319 p50_ms=13.344 p95_ms=14.367 elapsed_s=5.462 focus=None
tool result active=true confirmed_hit=true new_thaw=true switched=true native_or_synthetic_fixture
case=tool:feuerzeug frames=320 p50_ms=13.296 p95_ms=14.089 elapsed_s=5.108 focus=None
tool result active=true confirmed_hit=true new_thaw=true switched=true native_or_synthetic_fixture
case=tool:plasmagewehr frames=320 p50_ms=13.268 p95_ms=15.075 elapsed_s=6.187 focus=None
jetpack result ignition=true coast=true landing=true fuel_start=Some(5.0) min_fuel=4.133s max_height=7.733m
case=jetpack:ego frames=339 p50_ms=13.329 p95_ms=14.121 elapsed_s=5.307 focus=None
```
