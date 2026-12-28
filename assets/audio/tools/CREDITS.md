# Werkzeuge, Wärme und Einschläge

`python -B assets/audio/generate_sfx.py --tools-only` erzeugt diese 19 WAVs aus den unten genannten Aufnahmen. `field_dsp.py` filtert die Ausschnitte per Fourier-Transformation, formt das Spektrum und führt die Anteile per inverser Transformation wieder zusammen. Die Schleifen werden innerhalb laufender Aufnahmen überblendet.

- 01 verbindet einen Ausatmer mit dem kurzen Luftstrom an den Lippen.
- 02 verwendet Stein, Stahl, einen Schaber und einen Funken.
- 03 und 48 trennen die leise Flamme vom einmaligen Reibrad.
- 04 bis 09 schichten unterschiedlich große Brenner, einzelne Düsen und Holzknistern.
- 10 bis 12 verbinden siedendes Wasser, Luftblasen, die Zündung eines Brenners und den Treffer auf einer harten Fläche.
- 13 bis 17 verwenden Schaltmechanik, Lichtbogen, Funkenspritzer und eigene dispersive Impulse. Die Treffer enthalten kurze Splitter und Dampf.
- 18 verwendet Eis und verdampfendes Wasser bei reduziertem Pegel.

Die Plasmaeffekte sind eigens entworfen. Film- und Spielton wurden nicht übernommen.

## Verwendete Aufnahmen

Alle Einträge stehen unter [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Die Titel verweisen auf Freesound. Die Schnittgrenzen sind in Sekunden ab Beginn der jeweils verlinkten Vorschau angegeben. Im Quellprojekt enthält `foley/sources.json` die exakten Framepositionen und SHA-256-Werte der Mono-Ausschnitte mit 48 kHz und 16 Bit.

| Schnitt | Urheber | Aufnahme | Bereich in s |
| --- | --- | --- | --- |
| `breath` | SoundsAreGr8 | [Exhale](https://freesound.org/s/340985/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z73NB4EVF8RFBQ9T4G1Z79) | 0.045–0.445 |
| `blow` | Reitanna | [Blowing out candle](https://freesound.org/s/242867/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z760EMF8DBH1A3TAFNW194) | 0.205–0.552 |
| `chert` | meggiepie | [Tiny Hammer on Stone](https://freesound.org/s/389692/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z7AFDHES491XHV70G9CC79) | 1.480–1.630 |
| `steel` | mickyman5000 | [Steel On Steel Impacts Many](https://freesound.org/s/340493/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z7MB41E3H9KSK1ZGYQY7PK) | 0.790–1.020 |
| `striker` | ldezem | [Torch - Ignition tool scratch](https://freesound.org/s/386381/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z7MN78FQYSTP25MJD2S6J8) | 0.005–0.252 |
| `lighter` | Kodack | [Lighter](https://freesound.org/s/256308/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z6NTSKEE6VQ5A4DCGE7WQ8) | 0.326–1.006 |
| `catch` | lifehappenedtome | [Start a fire](https://freesound.org/s/434537/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z6NV17FJ5REXN9Z6JNE0ZA) | 0.370–1.720 |
| `gas` | derjuli | [Gas stove](https://freesound.org/s/426225/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z6NTRKE38A1EWRMT9GH0H3) | 3.920–6.370 |
| `burn` | SyntaxSeed (OfItAll) | [Gas Torch Burn](https://freesound.org/s/244230/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z6NWVDF4GVV3P0B3V67TBP) | 3.180–7.680 |
| `torch` | SyntaxSeed (OfItAll) | [Gas Torch Light](https://freesound.org/s/244229/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z6NWSQFKGBTRT0CZ84N16G) | 8.440–12.590 |
| `flare` | SyntaxSeed (OfItAll) | [Gas Torch Light](https://freesound.org/s/244229/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z6NWSQFKGBTRT0CZ84N16G) | 4.300–4.830 |
| `wood` | 29chaza | [Fire Wood Crackle Dry](https://freesound.org/s/418274/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z6NWA2EYJACXG3NKKWSH5X) | 9.170–12.170 |
| `boiling` | xenognosis | [Boiling water](https://freesound.org/s/137229/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z6ATTAF47SJTE09H1GPY27) | 3.600–7.000 |
| `bubbles` | kultkat | [bubbles.wav](https://freesound.org/people/kultkat/sounds/184802/) · [Vorschau](https://cdn.freesound.org/previews/184/184802_168486-hq.mp3) | 0.310–2.760 |
| `coil` | PureAudioNinja | [Electricity 1](https://freesound.org/s/341609/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z7G0GCFH9VWXF6EV7H0P0P) | 1.822–3.142 |
| `arc` | weaveofkev | [Welding Electric Sparks](https://freesound.org/s/396240/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z7MF89EEP9XMNZTG3ZDY8Z) | 0.710–2.400 |
| `melt` | cgero88 | [Melting Ice.wav](https://freesound.org/people/cgero88/sounds/108239/) · [Vorschau](https://cdn.freesound.org/previews/108/108239_555193-hq.mp3) | 1.330–2.580 |
| `steam` | domrodrig | [Water sizzling_1-2.aif](https://freesound.org/people/domrodrig/sounds/119116/) · [Vorschau](https://cdn.freesound.org/previews/119/119116_1550701-hq.mp3) | 0.690–2.790 |
