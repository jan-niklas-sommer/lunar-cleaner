# Fischerhütte im Querformat

Die Perspektiven von [Host](host/rail.tsv) und [Gast](guest/rail.tsv) verwenden die Startmarken und die regulären Compact-Eingaben der [vorangegangenen Aufnahme](../see-paar-fisch/README.md). Für den neuen Paarstart bei [pair.py](../../pair.py) `--compact --clean --fps 30 --setting ON_SLATE 1 --recipe scenes/see-paar-abend --resolution 1920 1080 --mood apricot-evening` verwenden. Beide Seiten nutzen die unveränderte Spielwelt mit Seed 42.

- Der Host beginnt gegenüber der Fassade. Der Bildausschnitt fasst die Tür mit Blick auf den Kamin, das Fenster und das Fischschild. Die Kamera steigt zum Schild auf, während die Tür den Bildrand verlässt. Später senkt sich der Blick über das Fenster zurück zum Feuer. Durchgehende Kamerafahrt ohne Schnitt.
- Der Gast sieht den orangenen Parka vor dem kleineren Giebel. Bei +172 relativ zu `CAMERA SLATE` wechselt der Blick hinter die Figur und folgt dem Weg zur Fischerhütte. Bei der Auswahl die natürliche Bewegung des Gegenübers und die Sicht auf Tür und Schild prüfen.

Die Auflösung und der Bildwinkel sind auf 16:9 abgestimmt. Das [Vergleichswerkzeug](../see-paar-keim/vergleich.py) stellt mit `--wide` zwei Quellen in 1.920 × 1.080 Pixeln übereinander. Die obere Hälfte zeigt den Host, die untere den Gast. Die MP4 ist eine stumme Arbeitsprobe mit 960 × 1.080 Pixeln.

## Zwei11 und Trailerprobe

Die Startmarken in `zwei11` sind H429/G287. Die Spielrevision `546b4eb0`, der Build `korn` und das Assetmanifest `wald` entsprechen den [dokumentierten Quellen](../see-wege/sichtung.md). Beide Tabellen wurden mit den Aufnahmeordnern abgeglichen. Der gemeinsame Flächenstand am Ende beträgt 0,0953162759 m². Die Fassadenaufnahmen zeigen keine eigene Heizaktion.

Der stumme Vergleich `qa/duo8/zwei11.mp4` enthält H409–1379 oben und G267–1237 unten, jeweils von −20 bis +950. Alle 971 Bildpaare sind mit den erwarteten Zeitstempeln dekodierbar. SHA-256 `a77eac253ed8603cc5d9f8539fad7045d0042a7ccc88a66f08892f0432c134eb`. Im späten Gastblick ist an der Verandastufe wieder das kleine dunkle Dreieck erkennbar. Für das Ergebnis nur den ersten Blick auf den Parka verwenden. Die Hostkamera hält den problematischen Bodenbereich während der Annäherung außerhalb des Bildes.

Die [Schnittquelle](abend.py) verbindet folgende Originale bei 30 fps. Die Nummern schließen die Endbilder ein, die Zählung im Film beginnt bei null.

| Clipbild | Quelle | Einstellung |
| --- | --- | --- |
| 0–46 | G357–403 | Parka und Nebengebäude im Abendlicht |
| 47–215 | H626–794 | Von der Öffnung mit Feuer am beleuchteten Fenster vorbei zum Fischschild |
| 216–299 | H1218–1301 | Vom Fenster auf den Kamin und die kleine Schneeflocke |

Aus diesem Ordner mit Python und FFmpeg ausführen. Für die stumme Referenz einen neuen Zielpfad wählen.

```powershell
python abend.py $Medienordner $NeueMP4
python ../../check/check.py $NeueMP4 $NeuePruefdatei --profile reference
```

Der geprüfte Vorschlag `qa/duo8/abend-bt709.mp4` umfasst 300 Bilder in 1.920 × 1.080 Pixeln, zehn Sekunden und zwei direkte Schnitte. Keine Schrift oder Tonspur. Als Arbeitsmaterial für den längeren Trailer gedacht. SHA-256 `e4f5467a3710de0d0b11f162e144f7a5e32cfaf1c667fb0e8efd9ecbb23ec887`. SHA-256 der in Schnittfolge verketteten binären PNG-Prüfsummen `dfbb349e7222332f86995cbc8402a9dfca8ba6edb8718c8e124ada323a6f4376`. Der erste Versuch `abend.mp4` enthielt nur die BT.709-Matrix. Die korrigierte Ausgabe kennzeichnet auch Primärfarben und Übertragungsfunktion. Die dekodierten YUV-Bilder beider MP4 sind bytegleich.

`qa/duo8/abend-bt709.json` meldet keine technischen Fehler oder Warnstellen. Alle Zeitabstände stimmen. Die beiden größten Bildänderungen entsprechen den Schnitten bei 47 und 216. Bildprüfung anhand von Originalen, Doppelansicht und Exportübersicht einschließlich beider Schnittgrenzen. Kein Abschlussnachweis für den später vertonten Trailer.
