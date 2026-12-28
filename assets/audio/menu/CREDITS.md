# Lunex · Stationskonsole

Die Menügeräusche 38–43 verwenden fünf Aufnahmen von Freesound. Alle fünf
stehen unter [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/).
Das gilt auch für eigene Rechte an den bearbeiteten Spielgeräuschen, soweit
solche Rechte bestehen. Quellen und Lizenzen geprüft am 28.12.2026.

| Aufnahme | Urheber | Ausschnitte in `foley/` | Verwendung |
| --- | --- | --- | --- |
| [Trigger switch](https://freesound.org/people/Breviceps/sounds/457036/) | Breviceps | `trigger` | 38, 39, 41, 42, 43 |
| [Push Toggle Switch 1](https://freesound.org/people/cookies%2Bpolicy/sounds/556630/) | cookies+policy | `toggle` | 39, 41, 43 |
| [Boombox cassette buttons](https://freesound.org/people/DSAron/sounds/796610/) | DSAron | `latch`, `reset`, `eject`, `relay` | 38–43 |
| [Coin_Drop_With_Coins](https://freesound.org/people/Mediasaur/sounds/788073/) | Mediasaur | `coin` | 42 |
| [ice sounds 10.wav](https://freesound.org/people/creeeeak/sounds/437324/) | creeeeak | `tick` | 38, 39, 40, 42 |

Die kurze Glasberührung beim Fokuswechsel geht beim Bestätigen in die
Rastung der Kassettentaste über. Zurück löst den Schieber. Eine gesperrte
Aktion federt am Anschlag zurück. Beim Kauf fällt eine Münze in die Schale.
Beim Verbindungsfehler flattert der Kontakt, bevor der Schalter abfällt.

## Offline erzeugen

Vom Projektstamm aus mit Python 3 und NumPy ausführen.

```sh
python -B assets/audio/menu/generate_menu_sfx.py
```

[Quellenverzeichnis](foley/sources.json) mit Link zur jeweiligen HQ-Vorschau,
erstem Frame, Länge und SHA-256 jedes Ausschnitts. Die `.pcm`-Dateien enthalten
die dekodierten Ausschnitte als Mono-PCM16, Little Endian, 48 kHz, ohne Header.
Start und Länge beziehen sich auf die in dieses Format umgerechnete Vorschau.
Bei jedem Lauf prüft [foley_dsp.py](foley_dsp.py) Länge und Prüfsumme. Die
WAVs im Menüordner sind die fertigen Spielgeräusche.

Der Generator schneidet die Anschläge einzeln zu. Die Fourier-Transformation
trennt Störgeräusche im Bass von den Resonanzen des Gehäuses. Die Bearbeitung
behält die Phase der realen Kontakte bei, hebt gezielt Materialresonanzen an
und verändert die Abspielgeschwindigkeit durch Fourier-Interpolation. Eine
FFT-Faltung ergänzt kurze, frequenzabhängig gedämpfte Reflexionen.
