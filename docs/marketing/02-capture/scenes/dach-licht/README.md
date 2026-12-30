# Zwei Zapfen vor dem warmen Fenster

Die Vorschau `dach02` und die hochaufgelöste Aufnahme `dach03` verwenden dieselben [Spielereingaben](controls.tsv) und denselben [Kamerazug](rail.tsv). In beiden Aufnahmen schmelzen die Zapfen der linken Schuppentraufe vollständig. Beim Umsetzen über das Fenster ist die Wärme aus. Die Wand bleibt intakt.

## Schnitt

Bilder 230–275 aus `dach03` zeigen beide Bewegungen vor dem Fenster. Die unruhige, scharf gezackte Dachkante im späteren Teil des Versuchs ist für einen Schluss auf der freigelegten Fläche ungeeignet. Der Nachweis der lokalen Dachschmelze bleibt unabhängig von der Bildauswahl erhalten. Die [erste Probe](../dach-schuppen/) erklärt Spielstand, Messverfahren und Zählweisen.

## Aufnahme

```text
--exe korn --compact --slot-copy first02 --mode rail --fps 30 --clean
--setting TRAUFE 9999 --mood apricot-evening --recipe <Szenenordner>/dach-licht
--resolution 1080 1920 --frames 182 328 1 --max 357
```

Der [Starter](../../launch.py) benötigt zusätzlich einen unbenutzten Aufnahmenamen im privaten Aufnahmebereich. In `dach02` dienten `--setting TRAUFE 6 --resolution 540 960 --frames 228 360 3 --max 370` zur Vermessung. Beide Durchläufe begannen in Dateibild 53.

| Dateibild | Echte Objektänderung in `dach03` |
| --- | --- |
| 248 | `Eiszapfen_005`, 0,784158 m, 93 von 93 Eckpunkten bewegt. Restlänge null bei aktivem Bild 207. |
| 263 | `Eiszapfen_004`, 0,808946 m, 93 von 93 Eckpunkten bewegt. Restlänge null bei aktivem Bild 222. |
| 276–330 | `Frost_Dach_00.Snow`, 28 wirksame Impulse. Von den 993 Eckpunkten der verfeinerten Geometrie sind 310 verschoben. Die letzten zwei Simulationsbilder dieser Spanne liegen nach dem Ende des Bildexports. |

Beide Aufnahmen ergeben die gleichen 30 wirksamen Objektänderungen und keine weitere Objektinstanz im Trefferprotokoll. Die Bodenfläche bleibt bei 11,709399427 m². Die ursprüngliche Buchung von 11,71 € einschließlich Atem und aller bezahlten Stufen bis zum Sturmfeuerzeug bleibt bestehen. Für die Zählung dienen `TRAUFE HIT … changed=true` und `TRAUFE LIVE`. Instanznummern dürfen zwischen Aufnahmen wechseln.

| Externer Beleg | SHA-256 |
| --- | --- |
| `logs/dach02.log` | `443931081af79062e41ec86f244acd1dd503926430e0b5eb6b42564d7f1ebd10` |
| `logs/dach03.log` | `2acd20c1fca14c6d06bd391e4269e043e46159f67fbe6ac8694c935b63bd24a7` |
| `controls.tsv` | `1c899eab56dc4b1401ab68c3feba681d7bdfdb959aba506133c9edc92445ce5d` |
| `rail.tsv` | `e348bc982e1fcb53a97b3621c9441675750e70a573bb943b9d18d30f8f7aacdb` |
