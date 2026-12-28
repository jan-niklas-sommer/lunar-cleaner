# Weltgeräusche und Jetpack

Alle 20 WAVs sind Mono-PCM mit 48 kHz und 16 Bit. Mit Python und NumPy erzeugt
der folgende Aufruf sie offline aus [recordings.npz](recordings.npz). Geprüft mit
Python 3.15.3 und NumPy 2.5.5.

```sh
python -B assets/audio/world/foley.py
```

[foley.py](foley.py) baut Schritte, Sprung, Landung, Maschinen, Werkzeuge,
Versorgung, Blattgeräusch und Umgebung. Für die fünf Fahrt- und Warnsignale
ruft es [generate_motion_sfx.py](generate_motion_sfx.py) auf, für die drei
Jetpack-Effekte [generate_jetpack_sfx.py](../generate_jetpack_sfx.py).
Beide Untergruppen lassen sich auch direkt neu bauen.

## Aufnahmen und Rechte

Die 17 unten aufgeführten Aufnahmen sind als
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) ausgewiesen.
Sie dürfen auch für ein kommerzielles Spiel bearbeitet und weitergegeben werden.
Die neuen Effekte stehen ebenfalls unter CC0 1.0, soweit eigene Rechte bestehen.
Weder Musik noch Stimmen sind enthalten. Die Motoraufnahmen in
[`engines/`](../engines/CREDITS.md) bleiben separat.

Die Titel führen zur Freesound-Quelle, die MP3-Links zur verwendeten Vorschau.
Bei über sample.cloud bezogenen Aufnahmen führt ein zusätzlicher Link zum
dortigen Lizenzeintrag. OfItAll ist bei Freesound als SyntaxSeed geführt.
Die SHA-256-Werte bezeichnen die MP3-Dateien vor dem Schnitt.

| ID | Aufnahme | Urheber | Bezug | SHA-256 |
| --- | --- | --- | --- | --- |
| 611277 | [Footsteps on snow (clean)](https://freesound.org/people/xkeril/sounds/611277/) | xkeril | [MP3](https://cdn.freesound.org/previews/611/611277_13504080-hq.mp3) | `9b36865a7e69f5d2cab94102a36ac2f66a6b16dee8727dfe58c75f9d49154dd5` |
| 521590 | [Hiking Boot Footsteps on Stone](https://freesound.org/people/Fission9/sounds/521590/) | Fission9 | [MP3](https://cdn.freesound.org/previews/521/521590_9395330-hq.mp3) | `62a89ab50b329495d917a553846795f967c76391aaed5a28419781adcd41efdf` |
| 521588 | [Hiking Boot Footsteps on Gravel](https://freesound.org/people/Fission9/sounds/521588/) | Fission9 | [MP3](https://cdn.freesound.org/previews/521/521588_9395330-hq.mp3) | `085013ce436bc00838d28cf18bc90ac797c65db2aa49869f728c7dd10f3ded17` |
| 554738 | [jumps on floor.wav](https://freesound.org/people/dynamique/sounds/554738/) | dynamique | [MP3](https://cdn.freesound.org/previews/554/554738_456862-hq.mp3) | `9824b2962201057fb61e9ac3ecacf883cc3bbf5ea380ddc6a8c7e6346a4df991` |
| 163164 | [heavy cloth rustle.wav](https://freesound.org/people/jacobzeier/sounds/163164/) | jacobzeier | [MP3](https://cdn.freesound.org/previews/163/163164_2841386-hq.mp3) | `cff57ce92253d93350c0ddd0c0c9e23c0b073bd552a28e53c3ee1d2c9c527dfc` |
| 686064 | [Cold wind blowing outside](https://freesound.org/people/Lewisounds/sounds/686064/) | Lewisounds | [MP3](https://cdn.freesound.org/previews/686/686064_9267630-hq.mp3) | `69f33ccb7b8bad0c051b04644f78efd9ac9b325f37b0e5973de088607df7c3a7` |
| 136251 | [Office Air-Con unit (Wind)](https://freesound.org/s/136251/) | JaimeLopes | [MP3](https://files.sample.cloud/p/a/ast_01M8Z6CMPFECJAA166FSB2E6S1/r1/preview.mp3) [Lizenz](https://sample.cloud/sounds/ast_01M8Z6CMPFECJAA166FSB2E6S1) | `c4cc6f175dcb525a1adf588b2844fc48dc7365ffb19e237b5af24291d342de88` |
| 406177 | [Auto real pass fast rattly bumpy dirt](https://freesound.org/s/406177/) | kyles | [MP3](https://files.sample.cloud/p/a/ast_01M8Z68GZZF5YBWCXNVVD933X2/r1/preview.mp3) [Lizenz](https://sample.cloud/sounds/ast_01M8Z68GZZF5YBWCXNVVD933X2) | `4a09dc3e2113db6d39b65f381296fe7ae4a14dfb72c934236604902f07ab0860` |
| 249931 | [Pressing a light toggle switch](https://freesound.org/s/249931/) | hintringer | [MP3](https://files.sample.cloud/p/a/ast_01M8Z6ABP0FKZ8KMMJ0GWPN83M/r1/preview.mp3) [Lizenz](https://sample.cloud/sounds/ast_01M8Z6ABP0FKZ8KMMJ0GWPN83M) | `1a7cebbea8b3fb46661b536de27c3ba5c1f4a6c952377df87c1d465b3fda4314` |
| 136767 | [MECH 008](https://freesound.org/s/136767/) | mitchelk | [MP3](https://files.sample.cloud/p/a/ast_01M8Z6WW3TF96A7AEH2JPE6096/r1/preview.mp3) [Lizenz](https://sample.cloud/sounds/ast_01M8Z6WW3TF96A7AEH2JPE6096) | `2b89a4cb26c6bb305ba54bd549ecc0b4c9a7182a633602dc5e1ae5b66d66cb60` |
| 136730 | [Machine Loop 004](https://freesound.org/s/136730/) | mitchelk | [MP3](https://files.sample.cloud/p/a/ast_01M8Z6WVPHEZEV6B3DK2SGFX3Q/r1/preview.mp3) [Lizenz](https://sample.cloud/sounds/ast_01M8Z6WVPHEZEV6B3DK2SGFX3Q) | `3484a5245a7a9bb836127a4f0592c9ea6212e5724e7d0ed6a7cdd791927a44fc` |
| 325845 | [Airplane inside ambient- cessna 414. condenser](https://freesound.org/s/325845/) | Daveshu88 | [MP3](https://files.sample.cloud/p/a/ast_01M8Z7RXYGFW3BSENDMVDX2R57/r1/preview.mp3) [Lizenz](https://sample.cloud/sounds/ast_01M8Z7RXYGFW3BSENDMVDX2R57) | `0dead4192511d4c612a34768b7bd395fbded0bb91b6268ae6f8f531fa25fe0a8` |
| 244229 | [Gas Torch Light](https://freesound.org/s/244229/) | OfItAll / SyntaxSeed | [MP3](https://files.sample.cloud/p/a/ast_01M8Z6NWSQFKGBTRT0CZ84N16G/r1/preview.mp3) [Lizenz](https://sample.cloud/sounds/ast_01M8Z6NWSQFKGBTRT0CZ84N16G) | `58fce630399eb81388f4bc84741aa0580f5c1d923e6e6b094374b12b7650654c` |
| 244230 | [Gas Torch Burn](https://freesound.org/s/244230/) | OfItAll / SyntaxSeed | [MP3](https://files.sample.cloud/p/a/ast_01M8Z6NWVDF4GVV3P0B3V67TBP/r1/preview.mp3) [Lizenz](https://sample.cloud/sounds/ast_01M8Z6NWVDF4GVV3P0B3V67TBP) | `06909b59f7eb069768883dc9041a60c7308d48b9afe06450e8e4b1b6c57bcdaf` |
| 376837 | [13GBernard D jiskry](https://freesound.org/s/376837/) | 13GPanska_Bernard_David | [MP3](https://files.sample.cloud/p/a/ast_01M8Z6NSHZF56B797W9352TD0X/r1/preview.mp3) [Lizenz](https://sample.cloud/sounds/ast_01M8Z6NSHZF56B797W9352TD0X) | `448e90d60cd286227411badb99d78c2904ff0bf50a8fd4bf9b7a82bcd6a14b76` |
| 396240 | [Welding Electric Sparks](https://freesound.org/s/396240/) | weaveofkev | [MP3](https://files.sample.cloud/p/a/ast_01M8Z7MF89EEP9XMNZTG3ZDY8Z/r1/preview.mp3) [Lizenz](https://sample.cloud/sounds/ast_01M8Z7MF89EEP9XMNZTG3ZDY8Z) | `4bf6b5e10577ced702d8aed7117b586ee5e8b2a3b34d6fd101c92fec6f87c44b` |
| 341609 | [Electricity 1](https://freesound.org/s/341609/) | PureAudioNinja | [MP3](https://files.sample.cloud/p/a/ast_01M8Z7G0GCFH9VWXF6EV7H0P0P/r1/preview.mp3) [Lizenz](https://sample.cloud/sounds/ast_01M8Z7G0GCFH9VWXF6EV7H0P0P) | `fa9c3c7993a03748cb0f61b07e8bc1874c6a65e172aecbf1854a7d0848467bb9` |

## Schnitte

Das Archiv enthält 23 Ausschnitte mit insgesamt 22,101 Sekunden Audiomaterial.
Start und Länge zählen Samples ab null nach der Decodierung der MP3-Vorschau.
Für den ursprünglichen Import las FFmpeg 9.0.2 jede MP3 über die Standardeingabe.

```sh
ffmpeg -loglevel error -i pipe:0 -t 22 -ar 48000 -ac 1 -f s16le pipe:1
```

Jeder Ausschnitt entspricht `np.frombuffer(pcm, '<i2')[start:start + länge]`.
Die Schlüssel in der Tabelle sind die Namen der Arrays in `np.savez_compressed`.
Die letzte Spalte nennt die erzeugten Dateien ohne `.wav`.

| ID | Schlüssel | Start | Länge | Verwendung |
| --- | --- | ---: | ---: | --- |
| 611277 | `snow` | 4800 | 18240 | step_ice, motion_tire_ice |
| 611277 | `snow_back` | 76992 | 18720 | land, motion_tire_ice |
| 521590 | `sole` | 4512 | 8160 | step_ground, step_ice |
| 521590 | `toe` | 32064 | 7680 | jump, land |
| 521588 | `gravel` | 4416 | 12960 | step_ground, motion_tire_rock |
| 521588 | `grit` | 40320 | 11040 | motion_tire_rock |
| 554738 | `heel` | 414240 | 15360 | step_ice, land |
| 554738 | `heel_l` | 443520 | 15360 | land, step_ground |
| 163164 | `coat` | 432 | 11520 | jump, land |
| 686064 | `wind` | 145920 | 169920 | wind, motion_wind |
| 136251 | `vent` | 53760 | 72960 | wind, motion_wind, cessna_prop |
| 406177 | `street` | 54960 | 95040 | motion_tire_ice, motion_tire_rock |
| 249931 | `on` | 33552 | 6048 | motion_reserve, motion_empty |
| 249931 | `off` | 50352 | 6480 | motion_reserve, motion_empty |
| 136767 | `gear` | 0 | 39360 | robot_small, robot_large |
| 136730 | `ratchet` | 2784 | 45120 | robot_small, robot_large |
| 325845 | `prop` | 302400 | 77760 | cessna_prop |
| 244229 | `gas` | 54720 | 81600 | gas, charge |
| 244229 | `flame` | 331392 | 33600 | jetpack_ignite |
| 244230 | `blow` | 50880 | 81600 | burner, jetpack_ignite, jetpack_thrust, jetpack_cool |
| 376837 | `spark` | 2880 | 49920 | burner |
| 396240 | `arc` | 73968 | 102720 | charge, plasmabeam |
| 341609 | `buzz` | 59520 | 79680 | charge, plasmabeam |

## Bearbeitung

- [foley_dsp.py](foley_dsp.py) trennt Frequenzbereiche mit reeller FFT und
  inverser FFT. Es entfernt beim Wind die starken Resonanzen des Aufnahmeorts,
  verteilt einzelne Störspitzen über die Phase und passt Schleifen per
  Fourier-Interpolation an die Zieldauer an. Überlappende Ausschnitte bilden
  zusammen mit synthetischen Frequenzbändern die Reifen- und Windgeräusche.
- Beim Schneeschritt trägt die Ferse das Gewicht. Der zweite Knirschimpuls
  stammt aus derselben Schneeschrittaufnahme. Die Landung enthält zwei zeitlich
  versetzte Auftritte. Der Absprung kombiniert Stiefelspitze und Kleidung.
- Für den Propeller wird das Raumgeräusch der Cessna oberhalb von 328 Hz mit
  einem Blattimpuls von 75 Hz kombiniert. Die Fahrgeschwindigkeit steuert die
  Tonhöhe der Reifen, die Propellerdrehzahl steuert den Blattimpuls.
- Die Warnungen verwenden zwei Schalterkontakte bei Reserve und drei bei leerem
  Tank oder Jetpack. Das Gehäuse klingt nach dem letzten Kontakt tiefer aus.
- Beim Jetpack folgt auf das Öffnen des Gasbrenners der Druckstoß. Der Schub
  erhält ein eigenes Flammengeräusch. Das Erlöschen dauert 175 ms.
  Für die tiefe Druckwelle und das anschwellende Rauschen dienten
  [Discovery STS-131](https://www.nasa.gov/wp-content/uploads/2015/01/590189main_ringtone_131_launchNats.mp3)
  und [Atlas V](https://www.nasa.gov/wp-content/uploads/2015/01/590329main_ringtone_SDO_launchNats.mp3)
  aus [NASA Historical Sounds](https://www.nasa.gov/historical-sounds/)
  ausschließlich als Hörreferenzen. Kein Teil dieser Aufnahmen ist in den
  Dateien oder im Archiv enthalten.
