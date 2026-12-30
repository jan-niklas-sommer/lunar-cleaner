# E311 · Zwei lokale V12-Sitzungen für E314

**Belegt sind gemeinsame Spielzustände und bezahlte Arbeit beider Rollen.** Die Rohbilder zeigen die beiden bearbeiteten Stellen vor der Hütte in den geprüften Bodeneinstellungen nicht deutlich. Der sichtbare Nachweis für E314 bleibt offen.

## Messung

Jeder Dreh lief mit einem eigenen Weltfingerabdruck. Beide Instanzen verwendeten Seed 42, Radius 2 000 m und 30 Bilder pro Spielsekunde. Die [Regie](../director/duo.rs) wählte auf beiden Seiten aus vier identischen Gebäudeeinträgen die Fischerhütte in Slot 3. Die gemeinsame Dateiablage übermittelte leere Zeitmarken. Das Feldbuch protokollierte die Host- bzw. Einladungsseite.

| Sitzung | Hostbilder | Gastbilder | Positive Buchungen Host / Gast | Davon vor der Hütte | Gemeinsamer Endstand |
| --- | --- | --- | --- | --- | --- |
| [zwei02](duo-zwei02.json) · 1080 × 1920 | 475–1453 · 979 | 289–1269 · 981 | 6 / 4 | 4 / 3 | 0,0953160973 m² |
| [zwei03](duo-zwei03.json) · 1920 × 1080 | 481–1457 · 977 | 282–1268 · 987 | 6 / 4 | 4 / 4 | 0,0953173140 m² |

Alle 3 924 PNGs von Start bis Ende einschließlich lagen in der angegebenen Größe vor und ließen sich dekodieren. Jede Rolle hat ihre eigene Bildnummerierung. An allen acht gemeinsamen Marken je Sitzung stimmen Welt- und Frostfingerabdruck, Fläche, Sequenz und die wechselseitigen Positionsangaben in der protokollierten Genauigkeit überein. Je Dreh wurden drei verschiedene Froststände an diesen Marken beobachtet. Beide enden bei Sequenz 13.

Die [Hostprotokollierung](../director/mod.rs) schreibt nur bestätigte direkte Buchungen mit positiver Fläche. Die zehn Einträge je Sitzung enthalten positive Gutschriften für Akteur 0 (Host) und 1 (Gast), jeweils mit Hauch. Die Summen stimmen mit der protokollierten Fläche und dem Hostkonto innerhalb der Rundung überein. Der Gast hat keine eigene Kontoanzeige.

Jedes Protokoll enthält eine Warnung zum fehlenden Gamepad-Mapping mit anschließender Standardbelegung. Keine explizite Rückstau-, Abbruch- oder Fehlermeldung im ausgewerteten Text. Die Logs erlauben keine Aussage über jedes einzelne Netzwerkpaket. Beim Anmarsch in zwei02 wiederholten sich beim Gast 140 von 221 aufeinanderfolgenden Bildpaaren bytegleich, beim Host 7 von 225. In zwei03 waren es 135 von 227 und 3 von 221.

## Bildstichproben

- **zwei02.** Der kleine grüne Bodendurchbruch auf Hostbild 475 vergrößert sich bei 506. Gastbild 592 zeigt das Feuer durch die offene Tür. Auf Gastbild 696 steht die orange Figur vor dem Dorf, auf Hostbild 1392 die violette Figur vollständig vor der Hütte.
- **zwei03.** Gastbild 314 zeigt neben der orangefarbenen Figur eine kleine Vertiefung. Auf Hostbild 1315 sind die violette Figur und der Kamin zu sehen. Unter der linken Treppenkante liegt ein dunkles Dreieck im Schnee. Ein ähnliches Detail zeigt zwei02 auf Hostbild 875.
- **Blick zum Boden.** Während `two_patches` zeigen auch die jeweils kontrastreichsten Bildmitten der untersuchten Abschnitte weitgehend gleichförmigen Schnee. Geprüft wurden unter anderem zwei02 Host 990 und Gast 787 sowie zwei03 Host 1020 und Gast 900.
- **Schluss.** Ab `doorway` sind je 125 Hostbilder bytegleich. Die 122 Gastbilder je Sitzung ergeben fünf verschiedene Dateiwerte. Die größte mittlere Grauwertänderung zwischen zwei Nachbarbildern beträgt weniger als 0,000024 von 255. In den Schlussstichproben keine auffällige Zitterbewegung oder T-Pose.

## Wiederholen

```powershell
python -B duo_proof.py $env:FILM_ROOT --take zwei02 zwei03
```

[Prüfskript](duo_proof.py) mit Python 3.11, OpenCV und NumPy. Das lokale Wurzelverzeichnis enthält `logs` und `captures`. Die Ausgabedateien entstehen neben dem Skript oder im angegebenen Verzeichnis `--out`. Für die Bildreihe wird je Bild die Nummer als vier Bytes in Big-Endian-Reihenfolge mit dem binären SHA-256 der PNG-Datei verkettet und die vollständige Folge erneut mit SHA-256 geprüft. Welt- und Frostwerte im JSON sind SHA-256 der bereits anonymisierten hexadezimalen Vergleichswerte des Spiels. Die Bildstatistik verwendet Graustufen bei einem Viertel der Breite und Höhe. Für den Bodenvergleich zählt die mittlere Hälfte beider Achsen zwischen erstem und letztem protokollierten Blick unter −60° in der Einstellung.

Die Nachweise betreffen zwei Prozesse auf einem Rechner mit V12-Standardvegetation. HD-Baumprofil, Zwei-Rechner-Abnahme und die vollständige Sicht- und Hörprüfung des Exports bleiben getrennt.

## Zweiter Dreh für den Film

Die nächste Kamerafassung hat den Blick auf die **erste gemeinsame Stelle** vorgezogen. In [zwei08](duo-zwei08.json) sind aus den beiden echten Kameras zuerst Weiß (Host 459, Gast 293), dann ein kleiner grüner Kreis (460, 294) und danach eine längere Form (491, 325) erkennbar. Die Startwerte der Spielmessung stehen noch auf null. Bei `lift` sind 0,0254842845 m² bestätigt, bei der letzten Marke 0,1052918976 m². Die beiden späteren Stellen vor der Hütte sind weiterhin nur über die übereinstimmenden Spielwerte und die acht Vergütungen vor der Hütte belegt. Keine Behauptung, beide Flecken dort im Bild zu sehen.

[Tag und Gegenschuss](duo-zwei06.json), [Abend](duo-zwei09.json), [Fischschild](duo-zwei10.json) und [Querformat](duo-zwei11.json) sind getrennte Sitzungen. Jede hat eine eigene Tabelle der gemeinsamen Welt, bestätigten Fläche, Maskenstände und über Kreuz gelesenen Positionen. Die Synchronisation bezieht sich nur auf die zwei Perspektiven **eines** Paars. Die Montage über mehrere Sitzungen verwendet keinen gemeinsamen Gesamtzähler.
