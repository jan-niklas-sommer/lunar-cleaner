# E311 · Lokale Filmsichtung

Die Sichtungsseite bündelt die internen Vorabexporte im Medienordner. Sie enthält eine deutsche und eine englische Oberfläche. Die MP4-Dateien bleiben an ihrem Platz. Die Seite startet pausiert und stumm, benötigt keinen Server und lädt weder externe Schriften noch Netzinhalte. **Eisplanet ist ein Arbeitstitel. Es besteht keine Freigabe zur Veröffentlichung oder für Werbeausgaben.**

## Erzeugen

Im Ordner dieser Datei mit Python ab 3.11 ausführen. Die ersten beiden Befehle setzen den Pfad zum vollständigen lokalen Medienordner und den Namen der Seite. Das Beispiel erzeugt die Übergabefassung.

```powershell
$medien = 'F:/Eisplanet-Marketing-20261230/Eisplanet-Intern'
$seite = Join-Path $medien 'Sichtung.html'
python -B sichtung.py --root $medien --ausgabe $seite
python -B sichtung.py --root $medien --ausgabe $seite --pruefen
python -B pruefung.py $seite --node
```

Der erste Aufruf schreibt genau die angegebene HTML-Datei. Der zweite liest die aktuellen Exporte neu ein und vergleicht das erwartete Ergebnis byteweise mit der Seite. Der dritte prüft die Seite und ihre lokalen Medien. Für die zusätzliche Bedienprobe mit `--node` wird Node.js benötigt. Ohne Node genügt für den Struktur- und Medienabgleich `python -B pruefung.py $seite`.

Die HTML-Datei direkt im Browser öffnen und das Fenster breit genug für die Schnittliste halten. Auf schmalen Geräten steht das Filmregal oben, die Schnittliste unter dem Film. Die Medien müssen neben der Seite unter den ursprünglichen relativen Pfaden erreichbar bleiben. Bei neuen Exporten, geänderten Untertiteln oder neu hinzugekommenen Prüfberichten die Seite erneut erzeugen. Das vermeidet einen Server, eine lokale Datenbank und Zugriffe des Browsers auf Verzeichnislisten.

## Sichten

| Bedienung | Wirkung |
| --- | --- |
| English oder Deutsch im Kopfbereich | Wechselt allein die Oberfläche. |
| A und B | Öffnen den jeweiligen Schnitt pausiert am Anfang. |
| 1, 2 und 3 | Wechseln zwischen Deutsch, Englisch und Clean am selben Bild. Jede Auswahl pausiert. |
| 9:16 und 16:9 | Öffnen das separat exportierte Bildformat ab Anfang. |
| Leertaste | Start oder Pause. Ein fokussierter Knopf bleibt mit der Leertaste direkt bedienbar. |
| Pfeile links und rechts | Ein Bild zurück oder vor. Pos1 und Ende zeigen das erste und letzte Bild. |
| M, P und S | Stumm, Telefonansicht und Titelmaske. Die Telefonansicht bleibt stumm. Nach dem Verlassen den Ton bei Bedarf bewusst aktivieren. |
| Titel und Schnitte | Die Zeile springt zum Anfang des Abschnitts. Clean zeigt nur die Schnittfolge. |
| ? | Öffnet die zweisprachige Tastenhilfe. |

Die Zeitangabe zählt Minuten, Sekunden und Einzelbilder ab Null. Der Bildzähler beginnt bei eins. Die Schnittliste arbeitet mit 30 Bildern pro Sekunde. Eine Bewegung der Leiste und die Einzelbildknöpfe setzen die Zielzeit innerhalb des jeweiligen Bildintervalls. Die Maskengrenzen entsprechen [post/titel.py](../post/titel.py) und gelten ausschließlich für die interne Titelprüfung.

| Natives Bild | Links / oben | Rechts / unten | Maximale Telefonvorschau in CSS-Pixeln |
| --- | --- | --- | --- |
| 1080 × 1920 | 66 / 269 | 902 / 1248 | 180 × 320 |
| 1920 × 1080 | 96 / 54 | 1824 / 1026 | 320 × 180 |

Die Vorschau verändert weder die MP4-Datei noch ihre Bildkomposition. Die Zeitleiste zeigt Schnittgrenzen und die Intervalle der jeweils eingebrannten Titel. Die SRT-Dateien liefern die anwählbaren Zeilen im Schnittbuch. Bei fehlender oder abweichender SRT ist die Schnittliste als Ersatz markiert. Es wird keine zweite Untertitelspur über das Video gelegt.

## Daten und Grenzen

- [sichtung.py](sichtung.py) sucht im Medienordner nach `**/projekte/<film>/export.json` und dem zugehörigen `schnitt.json`. Es prüft Länge, Bildformat, gegebenenfalls `lineage.json`, Dateigröße und SHA-256 jedes in der Exportliste genannten Videos. Es bindet ausschließlich geprüfte Einträge aus dem zugehörigen Ordner `intern/` ein. Fehlt eine genannte Variante oder weicht ihr Hash ab, wird sie ausgelassen und der Befund angezeigt. Ohne verwendbare MP4-Datei bricht der Aufbau dieses Katalogs ab.
- Die Dateiendungen des Schnittnamens `-a`, `-b`, `-hoch` und `-quer` bestimmen die Umschalter. Ein Beispiel ist `zusammen-a-de.mp4` neben `zusammen-b-de.mp4`. Nur tatsächlich vorliegende Fassungen sind auswählbar. Der Arbeitsname des Motivs stammt aus der lokalen Zuordnung oder der letzten kurzen zweisprachigen Titelzeile.
- Die Wohnraumstudie in `07-shorts-cozy/internal/homebase-study` ist getrennt von den regulären Filmen angeordnet. Auch `internal_only = complete_internal` oder ein Name mit `wohnstudie-` erzwingt diese Trennung. Die Studie wird niemals automatisch ausgewählt. Sie zeigt den Heim-Innenraum der separaten `--gesamtprobe`. Sie belegt keine bezahlte Runde, ist nicht für den Store bestimmt und trägt einen eigenen Warnhinweis.
- Die Anzeige „Lokale Prüfung“ übernimmt Werte aus `pruefung/<film>-gleichlauf.json`. Ein vorhandener Bericht wird auf passende Länge und Sprachfassungen geprüft. „Ruhiges Bild prüfen“ entspricht dem Hinweis `still`. Ein fehlender oder widersprüchlicher Bericht bleibt ausdrücklich sichtbar. Der Status beschreibt ausschließlich den abgelegten technischen Nachweis. Die Freigabe eines Films lässt sich daraus nicht ableiten.
- [rahmen.html](rahmen.html), [sichtung.css](sichtung.css) und [sichtung.js](sichtung.js) sind die editierbaren Quellen. Sie werden zusammen mit dem Katalog eingebettet. Eine lokale Sicherheitsrichtlinie erlaubt nur die per SHA-256 festgelegten Stil- und Programmblöcke und die lokale Medienwiedergabe. Die Startseite enthält keine ausgehenden Links.

## Nachweis am ersten vollständigen Muster

Die temporäre `Sichtung-Test.html` lag eine Ebene über dem Medienordner. Die spätere Zielposition direkt im Medienordner wurde zusätzlich im Arbeitsspeicher auf relative Pfade geprüft. Die Abnahmeseite im Medienordner ist nach Abschluss der Exporte neu zu erzeugen.

- Beim Prüflauf lagen zwei Formate der Atemreferenz, beide Koop-Einstiege und beide Einleitungen der Wohnraumstudie vor. Das ergab sechs Schnitte mit 18 bestätigten MP4-Dateien und zwölf passenden SRT-Dateien. Die vier Referenz- und Koop-Schnitte trugen den Hinweis `still`. Bei beiden Wohnstudien enthielt der Gleichlaufbericht keine Befunde.
- [pruefung.py](pruefung.py) prüfte die HTML-Struktur, die Prüfsummen der eingebetteten Programme, das Ausbleiben externer Bezüge, die SRT-Zeitrundung, alle eingebundenen Medien und die sichere Einbettung von Text. Die erneute Erzeugung aus demselben Bestand war bytegleich.
- [bedienung.cjs](bedienung.cjs) prüfte mit Node.js 24 und einem kleinen lokalen Ersatz für die Browserelemente alle 18 Medienpfade. Geprüft wurden unter anderem Sprachwechsel, Bildposition, A/B-Neustart, Titel- und Schnittnavigation, Stummschaltung, Maske, fehlender Prüfbericht und die isolierte Wohnraumstudie.
- Der strukturelle Test arbeitet ohne Browser. Bei der anschließenden Prüfung im echten Chrome verdeckte der Hinweis zur Wohnraumstudie in der schmalen Navigation teilweise die Filmknöpfe. Nach der Korrektur behalten die Filmgruppen ihre Inhaltsbreite. Ein weiterer Test konnte im mobilen Fenster alle fünf Gruppen erreichen und den Auftaufilm mit Maske aufrufen.

## Wiedergabe in Chrome

[Browserprüfung](browser.py) mit Python 3.11, Playwright 1.66.1 und lokal installiertem Chrome. Ein neuer Offline-Kontext öffnet die Datei direkt. Browserdaten des Anwenders werden dabei nicht verwendet. Das Programm testet die Schalter und Bildgrenzen und hinterlegt die erreichten Bilder in einem neuen Prüfverzeichnis außerhalb des Repositorys. Das Telefonfenster ist eine Emulation bei 390 × 844 CSS-Pixeln. Das Desktopfenster hat 1440 × 900 Pixel.

```powershell
python -B browser.py $seite F:/Eisplanet-Marketing-20261230/qa/neuer-lauf --play
```

Mit `--play` läuft jede ausgewählte Fassung bis zum Ende in Echtzeit. Der Desktop-Player decodiert den Ton. Die Browserausgabe an den Systemlautsprecher bleibt stumm. Die Telefonansicht prüft stumm mit Titelmaske. Hörurteile erfolgen separat anhand des wirklichen Filmtons. Der Qualitätszähler des Browsers enthält auch die vorangegangenen Sprünge. Für die exakte Bildzahl dienen die PTS- und Vollbildprüfungen in [check](../check/README.md).
