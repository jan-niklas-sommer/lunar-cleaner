# Zwei Spuren. Eine Hütte.

**Kurzfilm 03 · 24 Sekunden · interne Vorabexporte mit dem Arbeitstitel Eisplanet**

Die orange und die violette Kapuze sehen einander an. Der Blick geht hinunter. Vor beiden öffnet sich derselbe kleine Fleck. Der eine Weg führt zum Fischschild, der andere zur Tür. Im letzten Bild bleibt das Feuer mit der zweiten Figur im Rahmen.

![Die beiden echten Parkas vor der Fischerhütte](cover/kontakt.jpg)

Der zusätzliche [Porträtfilm „Nie ohne dich“](gegenlicht.md) erzählt in 17,7 Sekunden eine kleine Geschichte mit denselben beiden Spielfiguren. Seine drei Sprach- und Bildfassungen haben einen eigenen Schnitt.

## Die beiden Einstiege

| Zeit | [A · Siehst du’s auch?](schnitt/zusammen-a.json) | [B · Du zuerst.](schnitt/zusammen-b.json) |
| --- | --- | --- |
| 0–2 s | Zwei synchrone Kameras, Host links und Gast rechts. Der Kupferstreifen hält beide Parkas zusammen. | Ein Blick zum anderen, dann der Gegenschuss. Der erste Wechsel sitzt auf Bild 29. |
| 2–4,73 s | Gemeinsame Auftaustelle aus zwei Richtungen. | Dieselbe Sequenz. Nur die ersten 60 Bilder ändern sich. |
| 4,73–10,17 s | Der Blick hebt sich vom Gras zum orangefarbenen Parka. Wechsel zum Weg der violetten Figur. | Gleicher Hauptteil. |
| 10,17–17,13 s | Das geschnitzte Fischschild löst die Verabredung auf. Seitlicher Blick durch die offene Tür. | Gleicher Hauptteil. |
| 17,13–24 s | Gegenschuss und ruhiger gemeinsamer Blick zum Feuer. | Gleicher Hauptteil. |

A ist meine erste Wahl. Beide Gesichter erklären die Situation sofort und die beiden Hälften wechseln im selben Moment zum Grün. B lässt den einzelnen Gesichtern mehr Platz und zeigt, ob die kleine Aufforderung auf dem Telefon besser trägt. Es liegen keine Zuschauerzahlen vor.

## Öffnen und bearbeiten

Unter `F:/Eisplanet-Marketing-20261230/Eisplanet-Intern/05-short-coop/` stehen die sechs [indexierten MP4 des Hauptfilms](filme.csv) als `intern/zusammen-{a,b}-{de,en,clean}.mp4` bei 1080 × 1920, H.264, 30 fps und Stereo-AAC mit 48 kHz. Die SRT-Dateien sind für die separate Untertitelung der textfreien Fassungen vorgesehen. `standbilder/` enthält sechs echte Schlussbilder mit Quellzuordnung für die beiden Einstiege zusammen. [Titelbild und markenfreie Varianten](cover/README.md).

Die Ordner `projekte/zusammen-a` und `projekte/zusammen-b` enthalten Schnittliste, Timeline, Einzelbilderverweise, Sprachgrafiken und die Tonspuren. `gegenblick.json` enthält zusätzlich beide vollständigen Quellbezüge und die Trennlinie bei geteiltem Bild. Die EDL bildet die erste Spur ab. Für einen pixelgenauen Neuaufbau mit beiden Spuren die JSON-Fassung und den [Schnitt aus dem Aufnahmebuch](../02-capture/werkstatt.md) benutzen. In der lokalen `Sichtung.html` schaltet A oder B auf den jeweiligen Einstieg, 1 bis 3 wechseln die Ausgabe. Die Originalbilder liegen im benachbarten Ordner `02-capture/raw/`. Die Rollen lassen sich bildweise anhand der [PNG-Listen](../02-capture/rollen.csv) prüfen.

## Was beide wirklich sehen

Das Quartett der verwendeten Sitzungen läuft aus einem separaten, dokumentierten Kameraarchiv auf Main `546b4eb0`. Der Waldplanet mit V12-Kompaktprofil verwendet die Bank `wald`. Die Bevy-Kamera gibt echte 9:16-Bilder aus. Zwei Spielprozesse auf demselben Rechner öffnen Host und Einladung im Feldbuch und tauschen die Spieldaten über das Sitzungsprotokoll aus. Beide Rollen erhalten geskriptete Eingaben. Die externe Startmarke richtet nur die Filmbilder aus. In keiner Aufnahme sind eine Einladung, eine Adresse, ein persönlicher Name oder eine Debuganzeige zu sehen.

| Dreh | Aussage | Grenze |
| --- | --- | --- |
| [06](../02-capture/check/duo-zwei06.json) | Gast 311–339 und Host 494–524 liefern den Wechsel für B. | Zwei aufeinanderfolgende Einstellungen. |
| [08](../02-capture/check/duo-zwei08.json) | Aufnahmen links 448–529 und rechts 282–363. Weiß bei 459/293, rundes Grün bei 460/294 und die längere Form bei 491/325. Dieselbe Paarung trägt A ab 1226/1060. | Der erste Moment im Film ist eine Vorschau auf das spätere Treffen. |
| [09](../02-capture/check/duo-zwei09.json) | Warmes Gegenlicht, zwei Blickrichtungen und der letzte Blick zur Hütte. | Eigener Abenddurchlauf. Die Zuordnung des jeweiligen Empfangs bleibt erhalten. |
| [10](../02-capture/check/duo-zwei10.json) | Nahaufnahme der echten Hütte mit Fischschild und Eingang. | Eigene Sitzung. Das dunkle Dreieck unter der Stufe ist außerhalb der benutzten Einstellungen. |

Bei Dreh 08 stimmen an acht gemeinsamen Marken die Weltkennung, Maskenstände, Sequenz, Fläche und die gegenseitig gelesenen Positionen überein. Weltfingerabdruck `f8065bcb444c1efe518155b529c021474b97fc93df53f4a014e869acdd80da15`. Sechs positive Buchungen des Hosts ergeben 0,0554123753 m², fünf des Gastes 0,0498795222 m². Am Ende zeigen beide 0,1052918976 m². Darin enthalten sind je vier Bestätigungen an den beiden Stellen nahe der Hütte. Das Bild belegt die **erste** gemeinsame Öffnung deutlich. Die beiden späteren Stellen bleiben im Nahbild fast weiß. Der Film verwendet dort die Begegnung und behauptet keine sichtbar aufgetauten zwei Wege. Keine Addition über verschiedene Partien.

Für die Überprüfung gibt es vier stumme [Vergleiche](beleg.json) unter `beleg/zwei08.mp4` bis `beleg/zwei11.mp4`. Jeder enthält 971 synchrone Paare relativ zur Startmarke. In 08 bis 10 steht der Host links, im zusätzlichen Querformat [11](../02-capture/check/duo-zwei11.json) oben. [beleg.py](beleg.py) prüft beide Seiten gegen die eingefrorenen Originale, alle Zeitstempel und die acht gemeinsamen Meldungen. Wiederholung mit `python -B beleg.py <Pfad-zu-Eisplanet-Intern> <neuer-Bericht.json>`. Die Vergleichsfilme sind reine Prüfansichten, einschließlich der verworfenen Einstellungen.

## Sichtung, Ton und Rechte

Im ersten Versuch stolperte der Blick vom Schuh in die Nahaufnahme. Beim Laufen gleiten die Füße der zweiten Figur kurz über den Schnee. Die längeren Ganzkörpergänge entfielen. Der Wechsel zur [Fassade](../02-capture/scenes/see-paar-fisch/README.md) beginnt erst mit Host 710. Die gemeinsame [Bodenkamera](../02-capture/scenes/see-paar-keim/README.md) bleibt bis zum zweiten Impuls stehen. Die Stillstandshinweise um die Bilder 60–71, 82–97 und 114–135 im deutschen A-Schnitt entsprechen dieser ruhigen Aufnahme. Sie enthält keine eingefrorenen oder erfundenen Zwischenbilder.

Beide Bildfolgen samt beiden Einstiegen wurden in zeitlicher Folge geprüft. Zusätzlich wurden Gesichter, Schrift und Schluss in verkleinerter Ansicht kontrolliert. Alle sechs MP4 sind vollständig dekodiert, Bildzahl, Zeitstempel, mobile Textgrenzen und Sprachfassungen abgeglichen. Alle sechs Dateien liefen zusätzlich im lokalen Browser vom ersten bis zum letzten Bild, am Desktop und stumm im simulierten Telefonfenster mit 390 × 844 Pixeln. Kein verlorenes oder beschädigtes Bild im Browserbericht unter `pruefung/player/`. Die Prüfung erfolgte am Rechner. Der Exportton wurde bis zum Ausklang gehört. Der Wind ist am Eingang zurückgenommen, links und rechts liegen versetzte leise Schneeschritte. Ein testweise eingesetzter Vogelruf entfiel. Alle sechs Ausgaben enthalten dieselben AAC-Pakete bei −14,22 LUFS-I und −2,67 dBTP.

Das Pizzicato antwortet auf die Flöte wie die andere Person auf die erste. `music/zwei-schritte.wav` und der Auftrag in `music/zwei-schritte.json` stammen aus einer eigenen Sound-Generierung für diesen Film. Die Ereignisse und Quellprüfsummen des Nachtons stehen in `ton/session.json`. [Originalgeräusche](../02-capture/audio/README.md), [Spielassets](../02-capture/herkunft/README.md), Schriften Fira Sans und Fira Mono unter SIL OFL in `02-capture/fonts/`, eigene abnehmbare [Wortmarke](../09-key-art/README.md). Rechte- und Inhaltsprüfung vor externer Verwendung. Keine Aussage über andere Plattformen, Spielerlimit oder Crossplay.

**Offen** bleiben der geprüfte reguläre HD-Start, die sichtbare Auflösung beider späterer Stellen, der integrierte Spielton und separat die Produktabnahme auf zwei Rechnern. Die interne Aufnahme ersetzt keine Abnahme von E249 oder E250. Playtest-Feedback ausstehend.
