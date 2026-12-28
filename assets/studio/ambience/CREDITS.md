# E180 · Klangquellen und Rechte

Vier lange Endlosschleifen aus Feldaufnahmen, räumlichen Reflexionen und Fourier-geformten Luftgeräuschen. `tools/studio/ambience/generate.py` erzeugt die WAVs. Das Manifest enthält PCM-Daten, Prüfsummen und die fünf abhängigen Spielklänge.

- Eiswind und Sturm verbinden Böen mit tieferem Druckrauschen. Eiswind nutzt zusätzlich den [Wind der Spielwelt](../../audio/world/CREDITS.md).
- Im Hangar ist der Ventilator über die Rückwürfe der geschlossenen Halle hörbar.
- Der Wald mischt die Äste und das obere Laub mit dem [Waldwind](../../audio/ice_layers/README.md). Vogelrufe bleiben separate Spielereignisse.
- Die Studio-Hörprobe nutzt auch G-Klasse und Warnung. [Motorquellen](../../audio/engines/CREDITS.md) und MIT-Hinweis in `tools/firing_order/upstream/LICENSE` gelten weiterhin. Die Generatoren und Rohschnitte werden nur zur Produktion benötigt.

## Verwendete Aufnahmen

Alle Einträge stehen unter [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Die Titel verweisen auf Freesound. Die Schnittgrenzen sind in Sekunden ab Beginn der jeweils verlinkten Vorschau angegeben. Im Quellprojekt enthält `foley/sources.json` die exakten Framepositionen und SHA-256-Werte der Mono-Ausschnitte mit 48 kHz und 16 Bit.

| Schnitt | Urheber | Aufnahme | Bereich in s |
| --- | --- | --- | --- |
| `gust` | crashoverride61088 | [Wind Gust](https://freesound.org/s/146932/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z7R0Y6F69SMXTEMTHG6T9E) | 0.410–7.070 |
| `wind` | thearxx08 | [Sound Of Strong Wind](https://freesound.org/s/344887/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z7QZD8E79VYR8RM36T5J68) | 1.650–13.250 |
| `howl` | Kodack | [Howling Wind](https://freesound.org/s/256862/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z6CVW8F769P06GMXHNM3AK) | 8.300–15.800 |
| `vent` | amy2018 | [Exhaust Fan](https://freesound.org/s/415925/) · [Vorschau](https://sample.cloud/sounds/ast_01M8Z7VGGVET7B6R252E0MCDED) | 0.770–6.700 |
| `trees` | Anya_Media | [Forest, close up of trees rustling in the wind.wav](https://freesound.org/people/Anya_Media/sounds/523389/) · [Vorschau](https://cdn.freesound.org/previews/523/523389_2010973-hq.mp3) | 17.400–29.640 |
| `leaves` | SamuelGremaud | [WIND AND LEAVES - 2](https://freesound.org/people/SamuelGremaud/sounds/546527/) · [Vorschau](https://cdn.freesound.org/previews/546/546527_8031303-hq.mp3) | 22.670–30.770 |
