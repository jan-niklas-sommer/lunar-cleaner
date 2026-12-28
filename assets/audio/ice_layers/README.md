# E110 – Materialkontakt, Schritte und Wald

Die 44 nichtmusikalischen Geräusche sind Mono-WAVs mit 48 kHz und 16 Bit.
Sie verwenden 41 Ausschnitte aus 16 frei veröffentlichten Feldaufnahmen.
Für die Aufnahmen und, soweit eigene Rechte bestehen, die Bearbeitungen
gilt [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/).
Eine Namensnennung ist freiwillig. Die Liste unten dokumentiert alle
Urheber und Fundstellen auch in Paketen ohne die Produktionsdateien.

## Verwendung

- `contact_*.wav` begleitet den Abtrag als Schleife. Je nach Material hört
  man mehr Dampf, feine Risse im See oder Luftblasen im Schmelzwasser.
- `break_*_0.wav` bis `break_*_2.wav` wechseln zwischen drei Schnitten je
  Material. Schnee verdichtet sich kurz, eine Gletscherplatte bricht in
  mehreren Stufen und Kristalleis splittert im oberen Frequenzbereich.
  Bei Alieneis verzögert ein Phasenfilter die tiefen Anteile des Bruchs.
- `step_*.wav` bildet den Kontakt der Sohle mit dem jeweiligen Untergrund ab.
- `forest_wind.wav` verbindet Baumkronen und feines Laubrascheln.
  `forest_call_0.wav` bis `forest_call_2.wav` sind drei einzelne Vogelrufe.

Die Waldplanet-Vorschau nutzt unter anderem `step_schnee.wav` und
`forest_wind.wav`. Die vorhandenen Dateinamen, Laufzeiten und
Schleifenzuordnungen bleiben erhalten. Die acht Materialgruppen der
älteren Volumenwelt gehören weiterhin zu deren bestehendem Audiobestand.

## Quellen der Feldaufnahmen

Alle Links führen zur jeweiligen Freesound-Seite mit Urheber und Lizenz.
Die Zeitangaben in `foley/index.json` beziehen sich auf die dort verlinkte
HQ-Vorschau. Für jeden Schnitt sind Start und Dauer in Millisekunden
sowie die Startposition im lokalen PCM-Archiv in Frames verzeichnet.

| Urheber | Aufnahme | Ausschnitte |
| --- | --- | --- |
| xkeril | [Schritte im Schnee](https://freesound.org/people/xkeril/sounds/611277/) | `powder_*`, `boot_*` |
| kyles | [Nasse Eisdecke unter den Füßen](https://freesound.org/people/kyles/sounds/452229/) | `crust_*`, `slush_*` |
| DogOmlet | [Einbrechende Eisdecke](https://freesound.org/people/DogOmlet/sounds/209818/) | `creak_*` |
| PhilllChabbb | [Langsam brechendes Eis](https://freesound.org/people/PhilllChabbb/sounds/268862/) | `shatter` |
| Mooe | [Eisrisse](https://freesound.org/people/Mooe/sounds/169897/) | `snap_*` |
| mentos987 | [Zugefrorener See](https://freesound.org/people/mentos987/sounds/818918/) | `lake_*` |
| creeeeak | [Eiswürfel im Glas](https://freesound.org/people/creeeeak/sounds/437324/) | `splinter_*` |
| cgero88 | [Schmelzendes Eis](https://freesound.org/people/cgero88/sounds/108239/) | `melt` |
| domrodrig | [Zischendes Wasser](https://freesound.org/people/domrodrig/sounds/119116/) | `steam` |
| felix.blume | [Tauende Seeoberfläche in Graubünden](https://freesound.org/people/felix.blume/sounds/133754/) | `fizz` |
| kultkat | [Luftblasen](https://freesound.org/people/kultkat/sounds/184802/) | `bubbles` |
| Anya_Media | [Wind in den Bäumen](https://freesound.org/people/Anya_Media/sounds/523389/) | `trees` |
| SamuelGremaud | [Wind und Blätter](https://freesound.org/people/SamuelGremaud/sounds/546527/) | `leaves` |
| alegemaate | [Einzelner Ruf](https://freesound.org/people/alegemaate/sounds/233255/) | `bird` |
| JohnsonBrandEditing | [Bird, Robin Isolated](https://freesound.org/people/JohnsonBrandEditing/sounds/434024/) | `robin` |
| hmoosher | [Vogelruf](https://freesound.org/people/hmoosher/sounds/393655/) | `call` |

## Bearbeitung und Reproduktion

Die ausgewählten Stellen wurden mit FFmpeg auf Mono und 48 kHz dekodiert
und als vorzeichenbehaftete 16-Bit-Werte in Little-Endian-Reihenfolge
verlustfrei mit zlib in `foley/field.pcm.zlib` verpackt. Der Generator
arbeitet direkt mit diesen Ausschnitten. Die FFT ändert Abspieltempo und
Frequenzverteilung. Bei Impulsen verhindert ein Rand aus Nullwerten das
Übergreifen des Nachhalls auf den Anfang. Die Schleifen überblenden zwei
Abschnitte mit konstanter Leistung und filtern genau eine ganze Periode.
Ein weicher Begrenzer fängt einzelne sehr hohe Eisimpulse ab. Das
Energiemittel der drei alten Varianten je Material aus `7adb44e1` dient
als gemeinsamer Zielpegel für die neuen Brüche.

Offline mit Python und NumPy neu erzeugen, geprüft mit Python 3.15.3
und NumPy 2.5.5. Mit `--out` lässt sich ein eigener Ausgabeordner angeben.
Ohne diese Option aktualisiert der Generator die Dateien neben dem Skript.

```sh
python -B assets/audio/ice_layers/generate_ice_layers.py --out ice-render
python -B assets/audio/ice_layers/audit_ice_layers.py
```

Der zweite Befehl prüft die eingecheckten Dateien neben dem Skript mit
der Python-Standardbibliothek. Er vergleicht SHA-256-Prüfsummen von
Quellindex, Archiv, Rohdaten, Generator und WAVs mit den Angaben in
`manifest.json` und `foley/index.json`. Er prüft außerdem PCM-Format,
Dauer, Pegel, Schleifenübergänge, Null-Endpunkte und die Spektren aller
drei Varianten von Schnee, Gletscher- und Kristalleis. Textprüfsummen
verwenden UTF-8 und LF, Binärdaten bleiben unverändert.

Mit `--blind vergleich.wav` schreibt das Audit einen anonymisierten
Vergleich dieser drei Materialien auf gleichem RMS-Pegel und legt die
Reihenfolge separat ab. Das ist eine Offline-Hörprobe. Die Wiedergabe
über die Spielmischung erfordert eine eigene Prüfung.

## Bestehende Ansteuerung der Volumenwelt

Nur bestätigte positive Abtragsmengen aus `TickVolume` und
`VolumeReceipt` lösen Kontakte aus. Für jedes Material und jede Ursache
liefert E97 einen repräsentativen entfernten Zellpunkt und die exakte Menge.
Restwärme ohne Abtrag, die automatische Restmenge ab 98 Prozent, ein
älterer Beleg, die Werkzeugbedienung allein und Kameranähe bleiben stumm.

Der Host übermittelt bis zu 24 Kontaktproben. Der Gast spielt nur die zum
neuen bestätigten Beleg passenden Kontakte ab. `SnapshotEpoch` verwirft
alte Ereignisse. Zwischenstände dürfen zusammengefasst werden, ohne Töne
nachzuholen. Bis zu fünf Kontaktschleifen klingen kurz aus. Für Knacken
gelten ein Mindestabstand von 0,26 bzw. 0,58 Sekunden, eine Mengenschwelle
und eine gemeinsame Begrenzung der Impulse.

Der frühere Flächenmodus behält die bisherige Klangsteuerung. Freigegebene
Bäume lösen den Waldwind aus. Vogelrufe sind nur gelegentlich bei freier
Bewegung zu hören. Die lokalen Lautstärkeregler und die bestehende Grenze
gleichzeitig aktiver Stimmen bleiben wirksam.
