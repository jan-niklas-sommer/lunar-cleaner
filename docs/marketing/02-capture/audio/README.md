# E311 · Originalgeräusche für den Schnitt

**59 unveränderte Spiel-WAVs für die interne Nachvertonung** liegen im Medienordner `Eisplanet-Intern/02-capture/audio/`. Alle Dateinamen beginnen dort bei `assets/`. Grundlage ist der Waldplanet-Stand `546b4eb0593f4ee735841e65fee639b0b3eb05a2`. Das Paket enthält Einzelquellen. Räumlichkeit, Pegel, Geschwindigkeitsänderungen und Überblendungen des Spiels entstehen erst bei der Wiedergabe.

Der Bildschnitt gibt den Einsatz vor. Zuerst den tatsächlich aufgenommenen Ton heranziehen. Bei einer Ergänzung die konkrete Datei, Rolle, Szene und Position auf der Schnitt-Timeline dokumentieren. Eine Quelle belegt keine aufgenommene Aktion. Eine Nachvertonung als solche kennzeichnen und die gleiche Stimme im Originalmix nicht verdoppeln.

## Schnellauswahl

| Spielmoment | Datei ab `assets/` | Einsatz |
| --- | --- | --- |
| Der erste Schritt knirscht, der nächste trifft Erde | `audio/world/step_ice.wav` → `audio/world/step_ground.wav` | 310 → 200 ms. Je ein Impuls bei belastetem Fuß und entsprechendem Untergrund. |
| Erste Wärme | `audio/tools/atem.wav` oder `audio/tools/feuerstock.wav` | 520 bzw. 190 ms je echter Auslösung. |
| Erstes Feuerzeug | `audio/tools/feuerzeug_ignite.wav` + `audio/tools/feuerzeug.wav` | Das Reibrad einmal für 150 ms, die 1,3-s-Flamme nur solange die Taste gehalten wird. |
| Schnee weicht | `audio/tools/ice_hiss.wav` | 850 ms. Beim Handgerät je ein ausklingendes Zischen bei bestätigtem Abtrag. Beim Fahrzeug während des bestätigten Kontakts als Schleife. |
| Kauf eines besseren Geräts | `audio/menu/purchase.wav` | 236 ms nach erfolgreichem Kauf. Ein Blick ins Menü oder zusätzliche Fläche lösen keinen Kauf aus. |
| Mehr Fläche pro Zug | `audio/tools/doppel_unkrautbrenner.wav` oder `audio/tools/grosser_flammenwerfer.wav` | Je 1,3 s als Schleife, passend zum tatsächlich gewählten Gerät. |
| Der Helfer übernimmt | `audio/world/robot_small.wav` oder `audio/world/robot_large.wav` | 1,0 oder 1,4 s als Schleife. Aktuelle Anbindung nur Solo, wenn der bezahlte Helfer in Hörweite fährt oder nachweislich arbeitet. |
| Der Wald wird hörbar | `studio/ambience/ice_wind.wav` → `studio/ambience/released_forest.wav` | 18,0 → 19,115 s. Mit Wetter und tatsächlich sichtbaren, freigelegten Kronen in der Nähe überblenden. |
| Einzelner Ruf | `audio/ice_layers/forest_call_1.wav` | Knapp 540 ms. Nur bei ruhigem Tageslicht, zu Fuß, im Freien in der Nähe freigelegter Kronen. Varianten 0 und 2 stehen separat im Katalog. |
| Ufer taucht auf | `audio/biomes/riparian_trickle.wav` | 29,028 s. Ausschließlich bei lokal aufgetautem See oder Feuchtgebiet. 32 kHz beim Import beachten. |
| Unimog fährt los | `audio/engines/road/unimog_idle_outside.wav` → `audio/engines/road/unimog_load_outside.wav` | Je 2,7 s. Nur bei realer Fahrt in die Last überblenden. `cabin` nur für das eigene Cockpit, Gast hört den Host von außen. |

Beim Wechsel zwischen Koop-Perspektiven bleibt eine gemeinsame Aktion ein einzelnes Ereignis. Die Motoren der G-Klasse und Cessna gehören zum Transport. Unimog und Hovercraft nutzen bei tatsächlicher Gerätearbeit die getrennten Werkzeugstimmen. Ein warmer Hüttenblick rechtfertigt weder ein Innenraumgeräusch noch ein Katzengeräusch. In beiden geprüften Paketen gibt es keine eigene Katzenstimme.

## Auswahl, Quellen und Rechte

- [originale.csv](originale.csv) nennt je WAV den exakten Importpfad, Anlass, Schleife oder Impuls, Dauer, Format, Pegel, Git-Objekt, SHA-256 der Quelle und beider Stages sowie die tatsächliche Ansteuerung im Pin. Bei Schleifen gilt das gesamte WAV von Frame 0 bis ausschließlich `frames`.
- [quellen.csv](quellen.csv) löst die durch Leerzeichen getrennten `quellschluessel` auf. Die 70 Einträge umfassen auch die Ausschlüsse und mehrere Schnitte aus einzelnen Aufnahmen. Das Feld `hash_gegenstand` unterscheidet den PCM-Ausschnitt, die Spiel-WAV und nur dokumentierte Session-Eingänge. Die Original-Credits und Indizes liegen im externen Ordner jeweils unter dem angegebenen relativen Pfad.
- [zurueckgestellt.csv](zurueckgestellt.csv) enthält drei UFO-Schleifen mit offenem Rechtenachweis und vier Begleitdateien ohne eigene belegte Stimme in der aktiven Feldbuch-Sitzung. Keine dieser sieben WAVs wird mitgegeben. `step_schnee.wav` und `burner.wav` gehören zu anderen Vorführpfaden, `motion_reserve.wav` zur Studiowarnung und `world/wind.wav` geht als Produktionsanteil in `ice_wind.wav` ein.
- [pruefung.json](pruefung.json) verzeichnet den Pin und die Prüfsummen von Katalogen, Projektbelegen und Eingangsarchiven. Der Export enthält außerdem die unveränderten Metadaten der 16 Motorloops und die beiden Projektmanifeste für Umgebungen und Materialklänge. Die darin erwähnten Roharchive und Generatoren bleiben im Quellprojekt.

Die Projektangaben in `assets/audio/CREDITS.md` und den Paket-Credits weisen die zugrunde liegenden Aufnahmen und die eigenen Bearbeitungen, soweit eigene Rechte bestehen, als CC0 1.0 aus. Damit sind für die 59 ausgewählten WAVs kommerzielle Einbindung in Werbung, Bearbeitung und Weitergabe als einzelne WAV nach dokumentiertem Stand abgedeckt. Die Zuordnung zu jeder Aufnahme bleibt für die Übergabe erhalten. Für CC0 besteht keine Namensnennungspflicht. Rechte Dritter, Marken und der Eindruck einer persönlichen Empfehlung sind gesondert zu beachten. Maßgeblich sind [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/legalcode.en) und die [deutsche Erläuterung](https://creativecommons.org/publicdomain/zero/1.0/deed.de).

Die Motoren kombinieren CC0-Aufnahmen mit dem Firing-Order-Prüfstand von Meenic. Der [MIT-Hinweis](https://opensource.org/license/mit) betrifft die Software und liegt vollständig unter `tools/firing_order/upstream/LICENSE` bei. Das Paket enthält deren bereits gerenderte Spielgeräusche. Die drei UFO-Dateien verwenden zusätzlich zwei OpenAI-Sound-Takes aus E285. Ihre Projekt-Credits dokumentieren Erzeugung und Eingangs-Hashes. Einzelne Bedingungen für Werbenutzung und WAV-Übergabe dieser Sitzung sind am Pin nicht belegt. Bis zur Klärung auch im aufgenommenen Mix auf diese Stimmen achten. **Keine Freigabe zur Veröffentlichung oder für Werbeausgaben.**

## Reproduktion und Transportprüfung

Python ab 3.10 mit Standardbibliothek und Git genügen. Die Befehle gehen vom Ordner dieser Datei aus. `$basis` bezeichnet den übergeordneten Capture-Arbeitsordner mit `capture`, `v19`, `wald` und der Medienablage.

```powershell
$basis = 'F:/Eisplanet-Marketing-20261230'
$ausgabe = Join-Path $basis 'Eisplanet-Intern/02-capture/audio'
python -B originale.py --capture "$basis/capture" --v19 "$basis/v19" --wald "$basis/wald" --export $ausgabe
python -B originale.py --capture "$basis/capture" --v19 "$basis/v19" --wald "$basis/wald" --export $ausgabe --pruefen
```

Der erste Aufruf erzeugt die vier Tabellen und Prüfdaten hier sowie den externen Medienordner. Der zweite vergleicht ohne Schreibzugriff den Bestand mit dem Git-Pin und beiden Stages. Nach der Übergabe genügt im externen Ordner zum Prüfen der transportierten Dateien `python -B originale.py --export . --paket`. Die Tabellen sind UTF-8 mit Komma als Trennzeichen und Dezimalpunkt. Die WAVs liegen ausschließlich extern.

## Prüfumfang

Beide Stages enthalten dieselben 66 WAVs wie die zugehörigen Git-Objekte und die ausgecheckten Originale. Auch beide gestagten `balancing.toml` entsprechen dem Git-Objekt. 65 Dateien haben 48 kHz, der Uferklang 32 kHz. Alle sind Mono-PCM16. Sample-Spitze und RMS in dBFS wurden aus den decodierten Einzelquellen ermittelt. Es gibt keine stumme Datei und keinen Sample-Vollanschlag. Der Katalog prüft die Projektbelege lokal und ruft keine fremden Medien ab.

Eine Hörprüfung des nativen Spielmixes, die Bestätigung der einzelnen Vorgänge im Take und die Abnahme fertiger Filme bleiben separat erforderlich. Die Werte einzelner WAVs sagen nichts über LUFS, True Peak oder die wahrgenommene Balance eines fertigen Films aus.
