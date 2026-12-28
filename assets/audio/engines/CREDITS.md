# Fahrzeugantriebe und Fahrproben

Die Basis bildet die von Meenic veröffentlichte [Firing-Order-Simulation](https://github.com/Meenic/firing-order/tree/1ac83c18551f7cf099feefebb1ff24f5e97ce1d9) unter MIT. Der vollständige Hinweis bleibt in `tools/firing_order/upstream/LICENSE`. Das Spiel nutzt fertig gerenderte PCM16-Dateien.

`tools/firing_order/render.ps1` rendert die fünf Antriebe zunächst in ein frisches Verzeichnis. `foley.py` verbindet die Druckverläufe mit gemessenen spektralen Hüllkurven und mechanischen Kontakten. Motorbank, Ansaugung und Ventile erhalten unterschiedliche Schallwege für Außenansicht und Kabine. Die WAV-Begleitdateien beschreiben weiterhin die Referenzpunkte und Messzeiten des Prüfstands.

- Die G-Klasse verwendet die Klangfarbe eines V8 und unterschiedlich gewichtete Auspuffimpulse. Der Unimog erhält eine tiefere Verbrennung und kurze Einspritzgeräusche. Die Schaltimpulse enthalten eine Lenksäulenschaltung.
- Die Cessna verbindet den simulierten Boxer und den zweiblättrigen Propeller mit Luftgeräuschen eines kleinen Flugzeugs und der Resonanz einer Cessna-414-Kabine.
- Das Hovercraft hat einen getrennten Luftstrom unter der Schürze. Das fiktive Raumschiff verwendet ein gefiltertes Turbinengeräusch und elektrische Resonanzen für Schweben und Flug.
- Die Aufnahmen von qubodup verarbeiten öffentliches US-Regierungsmaterial. Die Originalbeiträge erläutern die Herkunft. Alle Aufnahmen sind Gestaltungsquellen, keine Behauptung über die Originalgeräusche der abgebildeten Fahrzeuge.
- Die sechs Dateien unter `probes/` entstehen durch `render_probe.py` aus der neuen Bank und simulieren Lastwechsel und Perspektiven. Im laufenden Spiel sind weitere Fahrzeug- und Umgebungsstimmen hörbar.

## Verwendete Aufnahmen

Alle Einträge stehen unter [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Die Titel verweisen auf Freesound. Die Schnittgrenzen sind in Sekunden ab Beginn der jeweils verlinkten Vorschau angegeben. Im Quellprojekt enthält `foley/sources.json` die exakten Framepositionen und SHA-256-Werte der Mono-Ausschnitte mit 48 kHz und 16 Bit.

| Schnitt | Urheber | Aufnahme | Bereich in s |
| --- | --- | --- | --- |
| `v8` | Henaway | [Big Block V8 Rev](https://freesound.org/s/127980/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z7N7Z8EC7VKRVJETSMY33T) | 0.066–1.836 |
| `rev` | soundman9826 | [Engine revving starter side](https://freesound.org/s/410143/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z7N6VDE72SHZ63VX9CSHQQ) | 2.390–4.140 |
| `start` | soundman9826 | [Car start starter side](https://freesound.org/s/410139/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z769TSE39SYNKE3NGMHNKS) | 2.095–3.695 |
| `crank` | ElGeorgia | [Diesel engine start](https://freesound.org/s/241756/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z68FT4FN0SJSNKB5V2NCHJ) | 0.216–2.316 |
| `tick` | RichieMcMullen | [Engine idle loop 2](https://freesound.org/s/386792/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z76GFQEQZARSP7RDFCQRER) | 1.681–6.331 |
| `diesel` | Sandermotions | [Diesel engine 1](https://freesound.org/s/328615/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z7JN3RFPZBW2XTRTDNWDNN) | 1.460–6.660 |
| `shift` | E-Audio | [Column Gear Select Down (mono)](https://freesound.org/s/118242/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z76DZSEDJV48N8DFCG2ECG) | 0.003–0.373 |
| `lever` | E-Audio | [Column Gear Select Up (mono)](https://freesound.org/s/118243/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z76E0JF3PVZDSE6D05GCK9) | 0.012–0.692 |
| `prop` | straget | [A small propeller plane](https://freesound.org/s/403316/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z7JHAJFYPAB9RKTBNFQ88P) | 3.320–7.920 |
| `fuselage` | Daveshu88 | [Airplane inside ambient- cessna 414. condenser](https://freesound.org/s/325845/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z7RXYGFW3BSENDMVDX2R57) | 1.000–5.730 |
| `fan` | amy2018 | [Exhaust Fan](https://freesound.org/s/415925/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z7VGGVET7B6R252E0MCDED) | 0.860–5.610 |
| `cushion` | qubodup | [Hovercraft Loop](https://freesound.org/s/187684/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z76PKCF22BEK3073KYNDX3) | 1.110–6.390 |
| `turbine` | qubodup | [Idle F-22 Jet Plane](https://freesound.org/s/187734/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z7JCE2EEYV6DFSVPRGT8SZ) | 2.220–7.590 |
| `relay` | PureAudioNinja | [Electricity 1](https://freesound.org/s/341609/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z7G0GCFH9VWXF6EV7H0P0P) | 0.540–2.460 |
