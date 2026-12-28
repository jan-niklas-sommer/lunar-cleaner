# Lunex · Abschlussgeräusche

Die Bestätigungen 45–47 verwenden vier Aufnahmen von Freesound. Alle vier
stehen unter [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/).
Das gilt auch für eigene Rechte an den bearbeiteten Spielgeräuschen, soweit
solche Rechte bestehen. Quellen und Lizenzen geprüft am 28.12.2026.

| Aufnahme | Urheber | Ausschnitte in `foley/` |
| --- | --- | --- |
| [ice sounds 10.wav](https://freesound.org/people/creeeeak/sounds/437324/) | creeeeak | `jingle`, `split`, `shimmer`, `settle` |
| [footsteps ice snow melted surface lake ice crushing cracking wet.flac](https://freesound.org/people/kyles/sounds/452229/) | kyles | `crack`, `snap`, `crush`, `sheet` |
| [bubbles.wav](https://freesound.org/people/kultkat/sounds/184802/) | kultkat | `drop`, `bubbles` |
| [frozen lake](https://freesound.org/people/mentos987/sounds/818918/) | mentos987 | `ripple`, `lake` |

Jeder Klang verbindet Nahaufnahmen brechender Eiskanten und aufsteigender
Luftblasen mit dem tieferen Nachhall eines gefrorenen Sees. Eiswürfel im
Glas liefern die hellen Kontakte der Splitter.

- **45 – Feld** Ein einzelner Riss öffnet sich und Luft entweicht.
- **46 – Mehrfachabschluss** Zwei Kanten brechen zeitversetzt. Kleine
  Splitter treffen auf das Wasser.
- **47 – Sieg** Ein tiefer Bruch läuft über den See. Im ausklingenden
  Wassergeräusch bleibt ein letzter Tropfen hörbar.

## Offline erzeugen

Vom Projektstamm aus mit Python 3 und NumPy ausführen.

```sh
python -B assets/audio/rewards/foley.py
```

[Quellenverzeichnis](foley/sources.json) mit Link zur jeweiligen HQ-Vorschau,
erstem Frame, Länge und SHA-256 jedes Ausschnitts. Die `.pcm`-Dateien enthalten
die dekodierten Ausschnitte als Mono-PCM16, Little Endian, 48 kHz, ohne Header.
Start und Länge beziehen sich auf die in dieses Format umgerechnete Vorschau.
[foley.py](foley.py) hält die einzelnen Schnitte und Einsätze fest.
[foley_dsp.py](../menu/foley_dsp.py) prüft Länge und Prüfsumme, formt die
Spektren per FFT und verändert die Größe der einzelnen Klangquellen durch
Fourier-Interpolation. Die Eissplitter erhalten per FFT-Faltung längere
Reflexionen als die Wassertropfen im Vordergrund. Die fertigen WAVs bleiben
bei 48 kHz, Mono und 16 Bit.
