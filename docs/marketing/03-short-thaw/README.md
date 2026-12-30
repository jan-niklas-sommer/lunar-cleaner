# Der Frühling fängt klein an

**Kurzfilm 01 · 24 Sekunden · interne Vorabexporte mit dem Arbeitstitel Eisplanet**

Ein einzelner Eiszapfen gibt nach. Zwischen den Nadeln zeigt sich Grün. Die Kamera gleitet über den Weg bis dicht ans erleuchtete Fenster. Unten im Schnee kommt Halm für Halm ein kleines Herz zum Vorschein.

![Eis am Ast und Titelvarianten](cover/kontakt.jpg)

## Schnitt und Material

| Zeit | Bild und Regie | Prüfung |
| --- | --- | --- |
| 0–2 s | [A](schnitt/tau-a.json) bleibt am Zweig. [B](schnitt/tau-b.json) beginnt unter der Traufe. Beide lassen zuerst das Bild sprechen. | `ast04` 266–325 mit erstem Kontakt in 295. Im Gegenentwurf `licht01` 222–281 mit Treffern in 248 und 263. |
| 2–4,90 s | Das Grün im Ast bricht durch. A führt die Einstellung ohne Unterbrechung fort. | `ast04` 326–412 mit weiteren 15 Zustandsänderungen. |
| 4,90–18 s | Eine Fahrt auf den kleinen Schuppen zu, vorbei an der grünen Tür bis zum Eis im Licht. Die Schrift verschwindet vor dem zweiten Kontakt am Fenster. | `holzweg01` 120–512, 393 Originalbilder am Stück, beide Kontakte in 472 und 487. |
| 18–24 s | Fester Blick senkrecht auf den Schnee. Die beiden Bögen und die Spitze entstehen im Spiel. Der Titel sitzt über der fertigen Spur. | `herz10` 502–630, danach bleibt das letzte Bild 51 weitere Bilder stehen. |

Mit A trägt bereits der erste Takt die ganze Idee. Beim zweiten Blick kann man den Umriss am Zweig verfolgen. B legt das warme Fenster gleich am Anfang an und greift es am Ende der Fahrt wieder auf. Die beiden Einstiege wechseln Bild und Geräusch in den ersten zwei Sekunden. Keine Interpolation, künstliche Schneemaske oder nachgemalte Vegetation. Das Herz ist eine kleine Geste aus fünfzehn gezielten Wärmeeinsätzen, keine Belohnung oder vorgefertigte Funktion des Spiels.

## Der erste grüne Weg · zweite Geschichte

Ein Kontakt lässt zunächst einen einzigen Zapfen am Zweig schrumpfen. Wer im Fenster mitzählt, entdeckt noch zwei. Doch die große Veränderung geschieht vor der Tür. Während die Kamera quer über den verschneiten Hang wandert, wird zwischen zwei aufeinanderfolgenden Bildern der tatsächliche Fortschritt sichtbar. Die Kamera gleitet über grünes Gras und die erdige Spur.

- [Einstieg A](schnitt/tauweg-a.json) zeigt von Anfang an die Schneelast des ganzen Zweigs. In [B](schnitt/tauweg-b.json) taucht die Spitze des Eiszapfens hinter einem schrägen Ast auf. Eine neue [Nahfahrt](../02-capture/scenes/tropfenblick/rail.tsv) auf `546b4eb0` ersetzt die frühere Wiederholung des Fensters. In beiden Einstellungen ist der erste wirksame Kontakt Bild 295 der Quelle, Bild 29 im Film. Ab der zweiten Sekunde laufen die Bilder gleich.
- Nach `ast04` 326–412 folgen die zwei Schmelzstellen in `holzweg01` 407–509. Dann `morgen06` 202–327. Der Wechsel zu `morgen05` 328–590 fällt exakt auf Filmbild 376. Eingaben und Kameradaten beider Fahrten sind bytegleich. Die Schlussansicht hält 81 weitere Bilder. Zwei Sekunden für den Einstieg, 24 Sekunden pro Film, normale Geschwindigkeit.
- [Elf bestätigte Arbeitsschritte im Dorf](../04-short-incremental/schnitt/feierabend-beleg.json) trennen die Aufnahmen auf `cb182690`. Die Zeile „624 m² später …“ rundet 624,08589974 m² Gutschriften seit `eisern16` bis `wohn04`. Die Fläche bezieht sich auf den gesamten Spielabschnitt. Ein Teil der Umgebung bleibt unter Schnee. Beide Spielstände und die [Kamerafahrt](../02-capture/fahrten.md) sind in der Ablage nachprüfbar.
- Sechs zusätzliche [Exporte](filme.csv) unter `intern/tauweg-{a,b}-{de,en,clean}.mp4`, einschließlich der zugehörigen DE/EN-SRT, der beiden Schnittprojekte mit EDL und Stems und der sechs Schlussbilder. Alle mit −14,28 LUFS-I und −2,05 dBTP. Die A- und B-Durchläufe nutzen absichtlich dieselbe Tonmischung. Nur der Blickwinkel variiert. Der hohe Glaston landet knapp vor dem Freiwerden der Spitze. Die Geige trägt über den Wechsel zum Grün.
- Chronologische Sichtung der 720 Bilder und des zweiten Einstiegs, gesonderte Kontrolle der Schrift in beiden Sprachen und Abhören der kompletten identischen AAC-Spur. Die Filmdateien sind vollständig dekodiert und im Browser am Desktop sowie in der simulierten Telefonansicht zu Ende gespielt. Auf `pruefung/player/` liegen die Belege.

## Die Spitze bleibt im Bild

![Grün im Schnee, kleine und große Lesart](cover/herz/kontakt.jpg)

Beim ersten Versuch lag die Kontur im Halbschatten. Bei der sonnigen Fassung `herz07` geriet die Spitze in den Platz der Bedienleiste. Die [neue Kamera](../02-capture/scenes/ernte-herzspur-hoch/rail.tsv) hat mehr Abstand. Die Eingaben blieben gleich. Über alle 122 Bilder ab dem ersten Treffer liegt der erfasste Grünbereich nun zwischen x 165 und 824 sowie y 614 und 1229. In der vorigen Einstellung waren über alle Bilder 1.380.744 grüne Bildpunkte außerhalb des sicheren Felds, jetzt keiner der 22.877.406 erkannten Punkte. Der Farbtest erfasst dieses Motiv vor Schnee und ersetzt kein Flächenmaß.

Das Flächenmaß kommt aus dem Spiel. Alle vier Wiederholungen tragen dieselben Buchungen 1200 bis 1214. Sie geben 0,3114136908 m² frei, der Zähler endet bei 12,0208131183 m². Die 4K-Gegenprobe `herz08` hält exakt denselben Blick für Bild 480 und 600. Bei 1.430.345 Bildpunkten ändert sich mindestens ein Farbkanal um mehr als 32 von 255 Stufen. Die [Messung](messung.json) lässt sich mit `python -B messung.py <Pfad-zu-Eisplanet-Intern> <neuer-Bericht.json>` aus dem [Quellmaterial](../02-capture/rollen.csv) nachvollziehen. Prüfsummen, Detektor und Grenzen stehen in [messung.py](messung.py).

## Abspielen und nachschneiden

Ab `F:/Eisplanet-Marketing-20261230/Eisplanet-Intern/03-short-thaw/`. Unter `intern/` liegen [sechs Filme](filme.csv) als `tau-{a,b}-{de,en,clean}.mp4`, H.264 in 1080 × 1920 mit 30 Bildern pro Sekunde, AAC in Stereo bei 48 kHz. Für den textfreien Film stehen separate deutsche und englische SRT bereit. `standbilder/` enthält die Schlussbilder. [Ast](cover/README.md) und [Herz](cover/herz/README.md) sind separat bearbeitete Hochformatmotive. Die zweite Bildserie nutzt für das Einzelmotiv die frühere größere Einstellung mit eigener Platzierung.

In `projekte/tau-a` und `projekte/tau-b` liegen EDL, Bildzuordnung, Titel, digitale Tonspuren und Mischung. Die JSON-Schnitte oben sind die editierbaren Vorgaben für die [Werkstatt](../02-capture/werkstatt.md). Die Originale unter `02-capture/raw/` kommen aus dem Kameraarchiv zu Main `546b4eb0`, Profil Waldplanet, Feldbuch und Bank `wald`. Die Partien sind getrennte Kopien. Der Filmschnitt führt die Motive zusammen. Es gibt keinen durchgehenden Spielweg vom Baum bis zum Herz.

## Sichtung und Ton

Beide Abfolgen wurden Bild für Bild in zeitlicher Folge gesichtet, besonders der schrumpfende Zapfen in 294–302 und die neue Herzspitze. Die Hinweise auf wenig Bewegung im Schnee vor dem Fenster und am Ende stimmen mit ruhiger Kamera, kleinen Veränderungen im Eis und dem gewollten Standbild überein. Alle Sprachvarianten wurden vollständig dekodiert und im lokalen Browser in voller Länge abgespielt, am Desktop und stumm im simulierten Telefonfenster mit 390 × 844 Pixeln. Kein verlorenes oder beschädigtes Bild im Browserbericht. Die Verweise unter `pruefung/player/` gehören zu den protokollierten Dateifassungen. Ein Telefon in der Hand wurde damit nicht geprüft.

Die hellen Glastöne am Anfang geben dem Zapfen Raum. Nach der Gitarre hebt sich am Fenster die Geige. Der Wind wird leiser, damit jeder einzelne Kontakt lesbar bleibt. Beide Tonfassungen wurden vom ersten Ton bis zum Ausklang gehört. A misst −14,24 LUFS-I und −2,65 dBTP, B −14,22 und −2,64. Das je Einstieg paketgleiche AAC der drei Sprachvarianten enthält eine Nachvertonung mit [Originalgeräuschen des Spiels](../02-capture/audio/README.md) und der eigens über Sound erzeugten Instrumentalmusik `music/schneesaum.wav` samt Auftrag in der benachbarten JSON-Datei. Einzelereignisse und Prüfsummen stehen in `ton/session.json`. [Bildquellen](../02-capture/herkunft/README.md), Fira Sans und Fira Mono unter SIL OFL in `02-capture/fonts/`, [eigene Wortmarke](../09-key-art/README.md).

**Offen** bleiben der [reguläre HD-Start](../02-capture/kernteam.md), der native Gesamtmix und eine vollständig freigelegte warme Dorfecke mit deckender, normal zur Fläche abnehmender Schneehaube im selben Blick. Die reale Verwandlung hier ist lokal. Weiß bleibt auf dem Dach und Teilen des Asts sichtbar. Keine Produkt- oder Veröffentlichungsfreigabe. Playtest-Feedback ausstehend.
