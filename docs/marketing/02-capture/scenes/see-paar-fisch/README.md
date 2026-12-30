# Die Fischerhütte am Abend

[Host](host/rail.tsv) und [Gast](guest/rail.tsv) beginnen über dem [ersten Fleck](../see-paar-keim/README.md) und nehmen den [Aufblick](../see-paar-blick/README.md) aus dem vorigen Versuch auf. Für beide Clients denselben neuen Paarstart verwenden. Aufruf über [pair.py](../../pair.py) mit `--compact --clean --fps 30 --setting ON_SLATE 1 --recipe scenes/see-paar-fisch --resolution 1080 1920 --mood apricot-evening`. Das Rezept besteht nur aus Filmkameras. Der reguläre Lauf zur Fischerhütte und die bezahlten Aktionen bleiben bei den beiden Clients.

Beide Seiten wechseln bei +71 und +172 relativ zu ihrer Startmarke. Bei einem Objektivwechsel die ersten beiden Bilder auslassen. Danach fahren die Kameras ohne weiteren Schnitt zur Fassade.

| Sollmotiv | Host | Gast |
| --- | --- | --- |
| +180 bis +410 | Vom Weg über die Veranda zum Fischschild | Von der Stufe zum offenen Durchblick auf Feuer und Fenster |
| Ab +530 | Vom Schild zum Fenster | Engerer Ausschnitt auf den Kamin durch den Eingang |

Maße aus `art/claude-cozy/villages/daten/huette_fischer.json` und `art/claude-cozy/villages/haeuser/huette_fischer_lod0.glb` der gepinnten Spielrevision. Die Ausrichtung folgt dem tatsächlich protokollierten Gebäudeanker der beiden Clients. Die Schildmitte liegt im Modell ungefähr bei (−0,75 / 3,62 / −4,35) m. Das Fenster liegt auf der linken Seite der Modellachse, das Feuer bei (0 / 0,40 / 2,20) m. Für die Orientierung standen die Originalbilder 1.230 und 1.364 des Hosts aus `zwei08` zur Verfügung. Beide geplanten Kamerabahnen bleiben vor der Veranda.

## Sichtung von zwei10

Beide Rollen wurden im regulären Compact-V12 auf `546b4eb0` aufgenommen. Assetpaket `wald` und Build `korn` stimmen mit den [hinterlegten Prüfsummen](../see-wege/sichtung.md) überein. Die Kamera entspricht in beiden Fällen der archivierten Tabelle. `CAMERA SLATE` und `DUO START` liegen beim Host auf 453 und beim Gast auf 285. Die bestätigte Fläche beträgt am Ende bei beiden 0,0953165394 m².

Die Öffnung im Schnee entsteht in H453/G286 und vergrößert sich in H484/G319. Die sichtbare Änderung kommt im Bild des Gasts um ein bzw. drei Bilder später an. Der Direktvergleich behält diesen zeitlichen Verlauf bei. Für den helleren Grünton eignet sich [die Tagesaufnahme](../see-paar-keim/README.md).

| Quelle | Bereich einschließlich Endbilder | Beobachtung |
| --- | --- | --- |
| Gast | 360–453 | Von der Stelle im Schnee zum orangenen Parka und der Hütte im Hintergrund. |
| Host | 705–865 | 5,37 s vom Vorbau zum Fischschild. Im Original 813 sind die Konturen und das Eis über dem Fisch deutlich zu erkennen. |
| Gast | 680–761 | Ofenfeuer mit Fensterkante, Laterne und verschneiter Stufe. |
| Gast | 809–973 | 5,50 s bis zum Blick auf den Kamin, durch die Tür gefilmt. Die Kamera bleibt vor der Veranda. In 975 sind zusätzlich die Kerze, der Schneestern und eine kleine Tasse zu sehen. |
| Host | 1.005–1.170 | Der Blick senkt sich vom Schild zum Fenster und seinem verschneiten Kasten. |

**Auslassen.** Beim Schnitt auf die Hütte sind H625 und G457 zu eng. Anschließend fällt links unterhalb der Verandastufe ein dunkles Dreieck auf. Die Sichtprüfung in Originalgröße zeigt es etwa in H645 und G612. Ab H700 bzw. G674 liegt es außerhalb des Bildes. Zwischen G768 und G797 berührt ein kleiner Teil nochmals den linken Bildrand. Die Wahl der Ausschnitte oben vermeidet diese Stellen ohne Retusche.

**Interne Probe.** `qa/duo8/zwei10.mp4` zeigt H433–1403 neben G265–1235. Alle 971 Bildpaare sind mit den erwarteten Zeitstempeln dekodierbar. SHA-256 `30b0ee03cee6ba54fdad6ee0d07c4e8532e38bef5dacfcebc1e76724721367d5`. Geprüft wurden Übersichten, einzelne Rohbilder und die auffälligen Bildränder. Kein Tonnachweis.
