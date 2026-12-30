# Eine Spur im Schnee · Aufnahmebuch

**Interne Vorabexporte mit dem Arbeitstitel Eisplanet.** Die Filmcrew hat auf zwei getrennten Main-Ständen im Waldplaneten gespielt. Die Aufnahmen zeigen das Spiel mit einer extern vorbereiteten Regie für Kamera, Eingaben, Bildausgabe und Protokollierung. Die Freigabe als Produktbeleg bleibt offen. Stand 30.12.2026.

![Drei echte Vergleiche bei gleicher Kamera, mit Host und Gast](check/paar.jpg)

## Erste Sichtung

Ab `F:/Eisplanet-Marketing-20261230/Eisplanet-Intern/02-capture/` öffnen. Die Pfade innerhalb der Übergabe sind relativ. Falls der Speicherort wechselt, das gesamte Verzeichnis `Eisplanet-Intern` zusammenhalten.

| Material | Relativer Pfad | Aussage |
| --- | --- | --- |
| Die erste Stelle, im Bild stehen bleiben und auf den Boden sehen | `referenz/` | Drei Paare im Originalformat. Eine Stelle öffnet sich erst rund und wird beim zweiten Atemzug länger. Die Kamera kippt zwischen den Bildern nicht. |
| Anlauf zur Fischerhütte | `intern/atem-hoch-de.mp4` und `intern/atem-quer-de.mp4` | 237 Bilder pro Fassung bei 30 fps. 1080 × 1920 und 1920 × 1080 nativ. Daneben jeweils Englisch und textfrei. |
| Neue Montage | `projekte/atem-hoch/` bzw. `projekte/atem-quer/` | Bildliste, Schnitt, Titel, Musik, einzelne Tonspuren und Aussteuerung. Die erste Arbeitsgrundlage für den Hoch- und Querformatschnitt. |
| Quellen | `raw/<Take>/`, `banken/`, `build/`, `solo/` | Original-PNGs, Listen der Prüfsummen, Aufnahmebedingungen, Bankmanifest, exakte Regiefassungen und isolierte Solo-Speicherpunkte. Keine Einladungen oder fremden Spielstände. |
| Abnahme | `pruefung/` und `herkunft/` | Vollständige technische Dekodierung, Vergleich der Sprachfassungen, Zuordnung der Spielbilder. |

Die [Herkunftsmatrix](herkunft/README.md) trennt wirklich gesehene Motive vom bloßen Inventar. [Aufbau und Wiederholung](werkstatt.md), [Ton](audio/README.md), [Zweispielerprüfung](check/duo-pruefung.md) und [Exportprüfung](check/README.md) ergänzen das Aufnahmebuch. Für das technische Team gibt es eine [konkrete Übergabe](kernteam.md).

Die [Prüfung der Startpfade](check/startpfad.md) trennt den HD-Start vom Befund zur Katze in der Wohnprobe. Auch ein gefundener Stationsplatz würde die Innenraumprobe im Feldbuch nicht einschalten.

[Nach der ersten Fahrt](fahrten.md) sind die Bestellung, die Route um die Hütte und die beiden späteren Gehwege je Einstellung überprüfbar. Der [Katalog der Filmrollen](rollen.csv) nennt je Aufnahme Bank, Kamera, Format, Takt, sichtbares HUD, gespeicherte Vorgänger und die Prüfsumme der kompletten Bildliste. Der [Exportindex](filme.csv) verbindet Schnitt und Prüfbericht mit jeder MP4. [rollen.py](check/rollen.py) prüft in der Medienablage mit `python -B "$D/check/rollen.py" 02-capture "$D"` die Indizes, Rollen, gespeicherten Übergänge und Exportdateien. `--deep` liest zusätzlich alle Originalbilder erneut. Die [lokale Sichtung](sichtung/README.md) öffnet die Filme ohne Upload. Beim ersten Wiederaufbau aus dem Roharchiv waren alle sechs Referenz-MP4 und vier Untertiteldateien bytegleich. Die acht synthetischen Kontrollen in [selftest.py](check/selftest.py) fanden die eingebauten Fehler.

## Was das Bild belegt

| Motiv | Tatsächliche Quelle | Grenze für den Schnitt |
| --- | --- | --- |
| Erste Wärme | `zwei02-host`, `zwei03-host` und `zwei05-guest` | Sichtbare Grasfläche am ersten Kontakt. Keine Hochrechnung auf eine vollständig freie Siedlung. |
| Geteilte Stelle | `zwei08-host` 459, 460, 491 und 515 zusammen mit `zwei08-guest` 293, 294, 325 und 349 | Beide echten Instanzen sehen das Wachstum im gleichen Takt aus verschiedenen Richtungen. [Gemeinsamer Zustand](check/duo-zwei08.json). Weitere Gutschriften an der Hütte erzeugen hier keine zuverlässig lesbare zweite Fläche. |
| Baum und Schuppen | `ast04` 294–399 und `licht01` 222–278 | Ein Zapfen am Zweig, grüne Nadeln, zwei Zapfen am Fenster. Tatsächlicher Kontakt. Die weiße Haube bleibt zum Teil stehen. |
| Herz im Schnee | `herz02` 508–609 | 14 wirksame Impulse eines bezahlten Sturmfeuerzeugs. Von 11,709399427 auf 11,981531855 m². Die [Eingabe](scenes/ernte-herz/controls.tsv) fährt die Form im Spiel ab. Keine Grafikmaske. |
| Herz im Sonnenlicht | `herz07` 502–630, dazu `herz08` 480 und 600 in 4K | 15 bestätigte Wärmetreffer, 11,709399427 auf 12,020813118 m². Unveränderte [Eingabe](scenes/ernte-herzspur/controls.tsv) für den Film. |
| Stufen und Werkzeuge | `atem01`, `first02` und getrennt davon `eisern02` bis `eisern16` über die im [Aufbau](werkstatt.md) ausgewiesenen Kopien | Bezahlte Käufe und freigelegte Fläche. Die Konten der verschiedenen Laufreihen werden nie addiert. Geldangaben sind Spielwährung. |
| Punkt und breitere Spur | `waage0p` und `waage6p` 246–305 | Identische Eingaben, Kamera und Licht. Links der Atem, rechts ein regulär gekaufter doppelter Brenner. [Vergleich](post/vergleich.py). |
| Die Wiese vor dem Dorf | `spurtag1/2`, `spurabend1/2`, `glimmenp1/2` und `glimmenq1/2` | Paarweise gleiche Bewegung vor und nach sieben aktiven Spielabschnitten. Die Gesamtfläche dieser Abschnitte ist keine Messung des sichtbaren Ausschnitts. |
| Der kleine Roboter | `hefer04/05` und `anker03/04` | Bezahlte Maschine aus der ersten Fortsetzung von `eisern16`. Steuerung, Auftragsbestätigung, Arbeitsprozess und Gutschriften im früheren Industrieprofil. Keine Aussage über die aktuelle Stromversorgung. |
| Zwei Blicke auf die Fischerhütte | [V12 mit Feuerstein und Stahl](check/feuerstein.md) | Eigene Hände mit gekauftem Werkzeug im Hostbild. Gegenansicht 14 Anwendungstakte später. Keine Synchronmontage oder Bewegungssequenz aus dieser Stichprobe. |
| Landschaft | `birke02`, `fund02`, `giebel02`, `heimkehr02` | Originale Wald- und Dorfmodelle. Bei der Fahrt auf den Kamm fällt der Wechsel vom Ast im Vordergrund zu den warmen Fenstern besonders deutlich aus. |
| Rote Katze | [Native Wohnraumstudie](director/home.md) | Eigene Ablage innerhalb des Cozy-Pakets. Kein Nachweis für eine Begegnung im regulären Spiel. Keine Katze in Gameplay-Trailer oder Store-Galerie. |
| HD-Natur und Energie | `banken/v19/asset-manifest.json` | 779 geprüfte Dateien inklusive 13 HD-Familien. Der Einstieg scheitert vor dem ersten Bild. Weder HD-Gameplay noch Versorgung behaupten. |

Für die Aufnahmen wurde der echte Anfang der jeweiligen Welt benutzt. Alle belegten Sitzungen verwenden den regulären Seed 42 mit getrennten lokalen Slots. Die Namen der Filmrollen bezeichnen diese Slots. Es gibt keinen importierten Spielstand. Die Mehrspieleraufnahmen arbeiten mit zwei Sitzungsprozessen auf demselben Rechner und regulärer Zustandsübertragung. Eine Zweirechner-Abnahme des Spiels ist kein Ergebnis dieser Kampagne.

## Bild und Ton

Die leere Schneefläche am Anfang der ersten Aufnahme wirkte ohne unmittelbaren Bezug zur Handlung zu lang. Der Referenzschnitt steigt unmittelbar vor dem ersten Impuls ein. Im Vergleichspaar wurde das Bild mit derselben Achse gesucht, bis der zweite Impuls als Formänderung erkennbar war. Die Hochformataufnahme nutzt einen eigenen Blickwinkel. Ein früher Versuch mit flacher Sicht zeigte nur den Schatten am Rand der Öffnung und wurde verworfen.

Die sechs Referenzexporte wurden bis zum letzten Bild dekodiert. Die beiden Bildfolgen wurden in zeitlicher Reihenfolge gesichtet und der gemeinsame Exportton vollständig gegengehört. Der Stillstandshinweis betrifft die ruhige Ansicht des Bodens. Der Pegel in den Referenzfassungen liegt bei rund −14,36 LUFS und −2,56 dBTP. Die Ausgaben verwenden den separat aufgebauten Filmsound aus Originaldateien und eigener Musik. Die Einzelbildaufnahme des Spiels liefert keine synchrone Tonspur. Eine technische Freigabe des Spielmixes folgt daraus nicht.

Die Sichtung umfasst verkleinerte Bildfolgen, ausgewählte Originalgrößen und eine simulierte Telefonmaske. Sie ersetzt keinen Versuch im angemeldeten Plattformkonto. Playtest-Feedback ausstehend.
