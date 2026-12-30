# MP4-Prüfung für E311 und E321

Jeden fertigen Export einschließlich der Sprachvarianten einzeln prüfen. Das Werkzeug [check.py](check.py) arbeitet lokal auf der MP4. Der Bericht enthält Dateigröße und SHA-256 zur Zuordnung. Dateiname, Pfade, freie Metadaten und FFmpeg-Protokolle bleiben draußen.

```powershell
python -B check.py film.mp4 film.json --profile social
```

Der Aufruf benötigt Python ab 3.11, PyAV, NumPy, OpenCV und für den Ton FFmpeg mit `loudnorm`. Die Umgebungsvariable `FFMPEG` kann die lokale Programmdatei angeben. Sonst verwendet das Werkzeug die Studio-Installation oder die Version aus dem Suchpfad. Es erzeugt das Zielverzeichnis bei Bedarf und ersetzt eine vorhandene Berichtsdatei. Pro Export einen eigenen JSON-Namen verwenden.

| Profil | Technische Prüfung | Zeitfenster zur Nachsicht |
| --- | --- | --- |
| `social` | 1080 × 1920, H.264, AAC, 30 oder 60 fps | 15–35 s, konkrete Länge gemäß Einzelticket |
| `trailer` | 16:9 ab 1920 × 1080, H.264, AAC, 30 oder 60 fps | 15–25 s, 30 s oder 60–90 s |
| `loop` | H.264, AAC falls vorhanden, 30 oder 60 fps | 5–8 s |
| `reference` | Standard für kürzere Referenzaufnahmen, auch ohne Ton und in anderen Größen | frei |

## Bericht lesen

- `error` bedeutet technischen Fehler und liefert den Rückgabewert 1. `review` markiert einen Prüfpunkt für die Wiedergabe. `ok` bedeutet, dass die automatischen Prüfungen keinen Befund ergaben. Die letzten beiden liefern 0. Für die Abnahme immer auch `status`, `errors` und `review` lesen. Ein nicht erzeugter oder einer anderen Datei zugehöriger Bericht ist ungültig.
- **Zeitachse.** Das Werkzeug dekodiert genau eine Videospur und bis zu eine Tonspur bis zum Ende. Weitere Bild- oder Tonspuren sind ein Fehler. Die Prüfung vergleicht Bildzahl, Abmessungen, Trackdauer und sämtliche Präsentationszeitstempel. Maßstab ist der häufigste positive Abstand in der unveränderten Zeitbasis. Bei einem Sprung nennt `pts_errors` das erste tatsächlich vorhandene Bild nach der Lücke. Alle Indizes beginnen bei 0, Bereiche schließen beide Grenzen ein. Fehlende Originalbilder mit neu durchzählten Zeitstempeln lassen sich nur durch den Vergleich mit Aufnahme und Schnittliste feststellen.
- **Bild.** Pro Bild entsteht ein flächengemitteltes RGB-Prüfbild mit 96 × 54 oder 54 × 96 Pixeln. `black` und `white` markieren mindestens 99 % Grauwerte bis 12 bzw. ab 244. `flash` markiert einen deutlichen Helligkeits- oder Farbsprung mit sofortiger Rückkehr, auch lokal ab 5 % Bildfläche. `still` kennzeichnet mindestens 0,4 s nahezu gleicher Bilder. Die mittlere absolute RGB-Abweichung liegt bei höchstens 0,40 zum vorigen Bild und 1,0 zum Anfang der Reihe. Ein einzelner ruhiger Schluss nach Bewegung steht getrennt in `still_end` und bleibt zulässig. Sehr kleine Details, Randbilder ohne zwei Nachbarn, allmähliche Änderungen oder schnelle Schnitte benötigen eine eigene Sichtprüfung.
- **Ton.** `samples_decoded` zählt alle dekodierten Samples je Kanal. `decoded_minus_track_samples` zeigt den Überhang zum Track, etwa durch AAC-Blockfüllung. Bei einem Überhang misst FFmpeg die im Track ausgewiesene Länge. Der Bericht übernimmt ausschließlich `input_i` und `input_tp` der R128-Messung am dekodierten Export. Stille oder ein Wert unter der Messgrenze ergibt `null` und einen Prüfhinweis. Bei Social löst eine Abweichung von mehr als 1 LU vom Richtwert −14 LUFS-I eine Nachsicht aus. Über −1 dBTP ist dort ein Fehler. Bei mehr als einem Bild Zeitversatz am Anfang oder Ende die Synchronität nachprüfen.

Die [Kampagnenregeln](../../README.md) verlangen die vollständige Sicht- und Hörprüfung sowie die stumme Mobilansicht. Besonders Anfang, Schluss, Übergänge, kurze Blitze, Lesbarkeit, tatsächlichen Gameplay-Bezug, Tonbalance und Rechte separat beurteilen. Auch ein unauffälliger Bericht gibt keine Veröffentlichung frei.

## Reproduzierbare Funktionsprobe

[Selbsttest](selftest.py) aus demselben Ordner mit einem neuen, noch nicht vorhandenen Zielverzeichnis außerhalb des Repositorys starten. Der Test erzeugt dort bewegte Farbkarten und einen technischen 997-Hz-Prüfton. Sämtliche Testdateien bleiben außerhalb des Kampagnenmaterials.

```powershell
python -B selftest.py "$env:TEMP/eisplanet-check-01"
```

Am 30.12.2026 mit Python 3.11.18, PyAV 18.1.1, OpenCV 5.1.0, NumPy 2.4.6 und FFmpeg 9.0.2 geprüft. Acht Fälle lieferten das erwartete Ergebnis. Die Hochformatprobe enthielt 450 Bilder in 15,0 s und ergab −14,14 LUFS-I sowie −13,80 dBTP. Die kurze Referenz erkannte den erlaubten Schluss in Bild 54–71. Der Fehlertest lokalisierte Schwarzbild 6, Weißbild 12, Stillstand 22–38 und Zeitstempelsprung 48. Ein örtlicher Einzelblitz erschien separat bei Bild 15. Zusätzlich geprüft wurden eine stumme Schleife, die Ablehnung der falschen Hoch- und Querformatgröße sowie eine abgeschnittene MP4. Diese Messwerte gelten allein für die Testsignale.
