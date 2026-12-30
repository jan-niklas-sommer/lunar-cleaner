# Drinnen und draußen

**Kurzfilme 05 und 06 · interne Vorabexporte mit dem Arbeitstitel Eisplanet**

Die eine Kamera bleibt auf Pfotenhöhe, die andere geht vom winzigen Pilz zur Silhouette des Dorfes. Ein warmer Kupferton in der Schrift verbindet beide. Die letzte Bewegung im Haus ist ein Atemzug. Draußen geht der Blick über den Kamm.

![Titelbild der Wohnraumstudie und Titelbild des Waldplaneten](cover/kontakt.jpg)

## 05 · Ein Platz am Ofen

**Wohnraumstudie aus der separaten Gesamtprobe. Für Store, Gameplay-Trailer, öffentliche Shorts und Presse gesperrt.** Das vorhandene Modell der roten Katze putzt sich selbst und legt sich schlafen. In diesem Einstieg laufen die Originalanimationen im bewohnten Haus. Im normalen Feldbuch fehlt die entsprechende Anbindung. Die [Quellenprüfung](../02-capture/director/home.md) grenzt beides ab. Keine Hand im Fell, keine erfundene Interaktion, kein Haus als Kaufversprechen.

| 20 Sekunden | Handlung | Originale |
| --- | --- | --- |
| 0–2 s | [A · Noch fünf Minuten.](schnitt/wohnstudie-ofen-a.json) zeigt gleich die Pfote an der Wange. [B · Bleib noch kurz.](schnitt/wohnstudie-ofen-b.json) kommt aus dem Licht des Feuers. | `cat-wash-p02` 344–403 oder `cat-fire-p02` 194–253 |
| 2–8,70 s | Schnee vor der Tür, ein Topf auf dem Feuer. Der Dampf gibt den Blick auf das Holz dahinter frei. | `cat-door-p02` 225–344 und `cat-soup-p02` 313–393 |
| 8,70–16,37 s | Leises Knacken im Ofen. Die Pfote kommt wieder hoch. | `cat-fire-p02` 270–397 und `cat-wash-p02` 205–306 |
| 16,37–20 s | Die Katze rollt sich im Korb ein. Die Kamera lässt ihr Platz. | `cat-nap-p02` 328–436 |

A macht das kleine Tier auf dem Telefon sofort erkennbar. B schenkt dem späteren Blick zur Katze eine Überraschung. Der Ton bleibt bis auf die Geräusche an der Tür ganz nah. Die Gitarre spielt eine kurze Frage und Antwort. Ein zu hartes Ende der Phrase haben wir um 8,8 dB zurückgenommen. Das tiefe Knacken liegt unter der Gitarre. Für die Katze ist im Spiel kein eigener Laut hinterlegt. Sie bleibt auch hier still.

Die separat gekennzeichnete Reihe steht unter `internal/homebase-study/`. Dort liegen sechs Filme als `intern/wohnstudie-ofen-{a,b}-{de,en,clean}.mp4`, jeweils 600 Bilder. Alle sechs messen −14,35 LUFS-I und −2,72 dBTP. Aufnahmen und Modellzustände tragen die Herkunft `complete_internal`. Das [Titelbild 05](cover/README.md) und seine Varianten unter `cover/intern/05-ofen-*.png` unterliegen derselben Sperre.

## 05 · Bei uns brennt noch Licht

**Eigenständige Dorfversion aus Feldbuch-Partien.** Für die Kampagnenvorschau ist diese Fassung vorgesehen. Die Putzszene oben bleibt davon getrennt. Das Feuer brennt bereits bei der Ankunft. Die Aufnahme verspricht weder Bewohner noch ein Entzünden des Kamins.

![Blick über den frisch freigelegten Weg zum runden Fenster der Fischerhütte](heimlicht/kontakt-b.jpg)

| Filmbilder | Szene |
| --- | --- |
| 0–59 | [A · Bei uns brennt noch Licht.](schnitt/heimlicht-a.json) eröffnet dicht am Kamin, `zwei10-guest` 963–1022. [B · Das Licht da hinten.](schnitt/heimlicht-b.json) zeigt dieselbe Fischerhütte von draußen, `glimmenp1` 150–209. |
| 60–244 | `holzweg01` 322–506 führt in einem Zug um den Fensterrahmen. Erst verschwindet der linke Zapfen, dann der rechte. Das feine Knirschen kommt vor dem hellen Zischen. |
| 245–379 | `spurabend1` 283–347 und `spurabend2` 348–417. Bei der zweiten Klavierphrase wechselt der Blick vom Schnee auf den braunen Weg zwischen den Grasflächen. Das ist ein Schnitt zwischen zwei Ständen der [Dorfstrecke](../04-short-incremental/nachweis/anschluss/dorf/kette.md). |
| 380–569 | `zwei10-host` 746–814 und `zwei10-guest` 923–1043 wechseln zeitlich versetzt vom Fischschild über der Tür zum Kamin. Beide Kameras gehören zur selben V12-Partie. |

In der ersten Fassung sprang der Blick mitten im Fenster auf einen anderen Winkel. Jetzt bleibt er am Holz, bis beide Zapfen geschmolzen sind. Das trockene Knacken war im ersten Mix zu hart. Drei Mischungen später lässt das Klavier lange Pausen für die beiden Schrittebenen, den Wind und die Vögel. Der Klavieranschlag und das Knistern behalten ihre eigene Lautstärkekurve. Eine gemeinsame Hüllkurve fängt nur die Spitzen der Stereosumme ab.

Die sechs `intern/heimlicht-{a,b}-{de,en,clean}.mp4` dauern jeweils 19 Sekunden und messen −14,31 LUFS-I bei −2,05 dBTP. Die Ruhe am Fenster und bei der Hütte ist kein verlorenes Bild. Der Blick läuft auf der originalen Kameraachse weiter. Die beiden [Cover](heimlicht/README.md) verwenden das echte Feuer und die freigelegte Erde am Abend. `music/fenster.wav` und `geraeusche/glut.wav` sind eigens mit Sound erzeugt. Schritte, Wind, Vogelrufe und Werkzeug stammen aus dem Projekt. Die Dorfaufnahmen vor und nach dem Aufwärmen entstanden mit der Bank `bots` auf `cb182690`, die Fenster- und V12-Aufnahmen mit `wald` auf `546b4eb0`. Keine Montage der Katze ins Dorf.

## 06 · Eine ganze kleine Welt

| 21 Sekunden | Blick | Originale |
| --- | --- | --- |
| 0–2 s | [A · Ein winziger Hut.](schnitt/welt-a.json) Ein Pilz ragt aus dem Schnee. [B · Und draußen?](schnitt/welt-b.json) Der letzte Blick von der Feuerstelle aus dem Haus. | `fund02` 438–497 oder `zwei10-guest` 889–948 |
| 2–6,90 s | Hinter der weißen Rinde öffnen sich die Zweige. | `birke02` 496–642 |
| 6,90–10,80 s | Der See liegt unter Eis. Schritte tragen über die Fläche. | `nadeln01` 1088–1204 |
| 10,80–14,80 s | Kontakt am Zweig. Zwischen dem Weiß wird es grün. | `spitze01` 284–403 |
| 14,80–21 s | Über den Kamm ins warme Licht des Dorfes. | `giebel02` 675–860 |

A trägt den Maßstabswechsel vom Pilzhut zur ganzen Welt am besten. Der Herd in B schlägt eine Brücke zur vorigen Szene. Das Originalbild dafür stammt aus der echten Gastperspektive an der Fischerhütte. Der Film enthält keine Aufnahme aus der Wohnraumstudie.

Die Bassflöte hält einen Ton über das Seeufer. Der Wind ist in der überarbeiteten Mischung 4,1 dB leiser, die Schritte 2,1 dB. Das Eis trägt keinen offenen Bachlauf, deshalb bleibt das Plätschern aus. Die kurzen Momente mit wenig Bewegung am See und um die beiden Wärmekontakte in den Filmbildern 335 und 366 sind echte fortlaufende Einstellungen. Das Laden ferner Bäume war im breiteren Kontrollblick sichtbar. Der verwendete Hochformatausschnitt wurde auf diesen Wechsel gesondert geprüft.

Sechs Filme unter `intern/welt-{a,b}-{de,en,clean}.mp4`, jeweils 630 Bilder. A misst −14,36 LUFS-I und −2,77 dBTP, B −14,34 und −2,76. Das [Titelbild 06](cover/README.md) zeigt den Ausblick in der Abendsonne. Die Wahl der Einstiege ist ein Gestaltungsurteil. Publikumsdaten liegen nicht vor.

## Dorfpost · Hier fehlst nur du

Eine langsame Runde durch drei Häuser, 20,2 Sekunden lang. Das geschnitzte Schneeflockenschild am Försterhaus führt zur Laterne. Hinter der nächsten Tür stehen schon die Tassen bereit. Die Schneeflocke kehrt am Kamin der Fischerhütte wieder. Zum letzten Klavierton hebt sich der Blick über die Dächer.

| Bilder | Blick | Original |
| --- | --- | --- |
| 0–176 | Schild, Laterne und Bett | `wimpel03` 77–253 |
| 177–330 | Kräuterbündel und Küche | `wimpel03` 264–417 |
| 331–452 | Kamin aus der Gastperspektive | `zwei10-guest` 764–885 |
| 453–605 | Rückseite des Kräuterhauses und Blick über das Dorf | `wimpel03` 445–597 |

Die [Schnittliste](schnitt/dorfpost.json) verknüpft zwei Sitzungen in der Abendstimmung `apricot-evening`. Die Außenfahrt folgt der [Kamera im Dorf](../02-capture/scenes/dorfabend/rail.tsv) auf `cb182690` mit einer Kopie von `eisern16`. Der Gast blickt in einer normalen verbundenen Feldbuchpartie auf `546b4eb0` auf das Feuer. Die Regiekamera zeigt das Dorf. Aus der Fahrt ergibt sich keine Aussage über Hausbesitz oder frei steuerbare Flugkameras.

Bei der ersten Anfahrt störte eine dunkle Spitze an der Tür. In der zweiten Fassung bleibt die Schwelle am unteren Bildrand. Die Musik aus `08-trailers/music/weg-im-schnee.wav` lässt dem Knistern im Türrahmen Platz und nimmt sich für den letzten Ton über den Dächern zurück. Alle 606 Bilder bei einfacher Spielgeschwindigkeit, Schrift beider Sprachen und Mischung in voller Länge geprüft. `intern/dorfpost-{de,en,clean}.mp4` mit je −14,27 LUFS-I und −2,06 dBTP. Drei vollständige Desktop-Wiedergaben und drei im simulierten Telefonfenster ohne verlorenes Bild. Die beiden Katzenfilme sind unverändert.

## Quellen, Schnitt und Prüfung

- Ab `F:/Eisplanet-Marketing-20261230/Eisplanet-Intern/07-shorts-cozy/` öffnen. Die [Dateiliste](filme.csv) nennt Messungen, Berichte und Prüfsummen. Beide Pakete enthalten `projekte/` mit Bildzuordnung, EDL, Titelgrafiken und Tonspuren, `standbilder/` mit den Schlussbildern, SRT in Deutsch und Englisch neben den H.264-Filmen und `pruefung/` mit technischen Belegen. Jede Fassung ist 1080 × 1920 groß bei 30 fps mit Stereo-AAC bei 48 kHz. Die SRT sind für die textfreie Ausgabe bestimmt.
- [Aufnahmebuch](../02-capture/README.md) und [Schnittanleitung](../02-capture/werkstatt.md). Originale in `02-capture/raw/` aus dem isolierten Kameraarchiv zu den genannten Main-Ständen, für 06 und die Wohnraumstudie `546b4eb0`. Getrennte Aufnahmesitzungen. [Modelle und Materialien](../02-capture/herkunft/README.md), [Originalgeräusche](../02-capture/audio/README.md), Fira Sans und Fira Mono unter SIL OFL in `02-capture/fonts/`, [eigene Wortmarke](../09-key-art/README.md).
- Eigene Sound-Generierungen für diese Filme. `music/koerbchen.wav` trägt die Wohnstudie, `music/ufer.wav` trägt 06. `geraeusche/glut.wav` liefert das zusätzliche Kaminfeuer für 05 und den Einstieg B von 06. Die Aufträge stehen in den gleichnamigen JSON-Dateien. Die Nachvertonung kombiniert diese Quellen mit den Spiellauten. Jeder Einsatz ist im jeweiligen `ton/session.json` verzeichnet.
- Die sechs Bildfolgen der drei A/B-Paare wurden in zeitlicher Folge gesichtet, der Exportton jeder eigenen Mischung bis zum Ende gehört. Die drei Sprachfassungen jedes Einstiegs verwenden die gleichen AAC-Pakete. Zusätzliche Sichtprüfung von Schrift, Wange, Korbrand, Pilz und Schlussbild in verkleinerter Ansicht. Alle einundzwanzig Filme vollständig dekodiert und im lokalen Browser in voller Länge am Desktop sowie stumm im simulierten Telefonfenster mit 390 × 844 Pixeln abgespielt. Kein verlorenes oder beschädigtes Bild im Browserbericht unter `pruefung/player/`. Keine Messung auf einem physischen Telefon.

**Offen** bleiben der [reguläre HD-Start](../02-capture/kernteam.md), integrierter Spielton, aktuelle Wald- und Wasserdarstellung und die tatsächliche Begegnung mit der Katze in einem wieder freigelegten Dorf im normalen Spiel. Vor jeder Produktverwendung neu drehen. Playtest-Feedback ausstehend.
