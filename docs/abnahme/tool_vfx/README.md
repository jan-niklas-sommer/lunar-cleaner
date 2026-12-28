# Werkzeug-Effekte im Waldplanet

**Aktueller 3D-Stand vom 28.12.2026** · [Beta-Prüfung mit Wandkontakt und Funkenschlag](beta-3d.md) · [Werkzeugmatrix](beta-3d.tsv). Im lokalen Spiel erzeugen räumliche Dreiecksnetze die Effekte. Die Bilder, Videos und Atlasdaten unten dokumentieren die frühere Fassung. Die visuelle Bewertung der neuen Fassung übernimmt der Auftraggeber im Beta-Test.

## Archiv der zweidimensionalen Fassung

**Lokaler Stand vom 28.12.2026** · [Film mit Originalton und vier stummen Modellproben](spielmix.mp4) · [Vergleich](comparison.webp) · [Alle Formen in Bewegung](loops.webp)

Zehn Werkzeuge treffen im [lokalen Waldplanet-Spiel](../../../examples/forest_planet_play.rs) mit der bestehenden E247-Steuerung. Vier weitere haben fertige Bilder und geprüfte Modellanker. Der [Spielkatalog](../../../src/forest_planet/preview_economy.rs) sperrt sie auch in der Sandbox, bis echte Projektilzustände vorliegen. Ihre Aufnahmen zeigen ausdrücklich Modellposen. Sie erzeugen weder Schüsse noch Treffer, Ton oder Geld.

| Ticket | Lokal geprüft | Was zur Abnahme fehlt |
| --- | --- | --- |
| [E260](../../../tickets/E260.md) | Atem, Feuerstock („Feuerstein und Stahl“), Feuerzeug und Sturmfeuerzeug. Tag, Baumschatten, Abend, Antippen, Halten, Loslassen und Wechsel. | Sichtbarer Partner mit Atem am Visier und Anschluss an die globale Spielfigur. |
| [E261](../../../tickets/E261.md) | Bunsenbrenner, Unkrautbrenner, Doppelbrenner, kleiner und großer Flammenwerfer. Beide Düsen des Doppelmodells sind getrennt sichtbar. | Gemeinsames Licht, Glut, Nässe und dieselbe Prüfung im globalen Spiel. |
| [E262](../../../tickets/E262.md) | Lava-Gun mit echten Tropfen und kurzem Spritzer nach bestätigtem Kontakt. Lavawerfer und drei Plasmaformen in Bewegung und am Hüttenpfosten. | Vier echte Projektilabläufe einschließlich Ton, Treffer, Fehlschuss und LOD-Wechsel. |
| [E263](../../../tickets/E263.md) | Eine Bevy-Darstellung, 14 Varianten, feste Obergrenzen, Bild-, Ton- und Kostenvergleich. | Anschluss im globalen Einstieg, E251/E253, zwei sichtbare Spieler und echter Wiedereinstieg nach E249/E250. Integrierte Leistungsmessung in E256. |

## Bildprüfung

Die [Ausgangsaufnahme](start.webp) zeigt die lokale E247-Probe vor dem Umbau (`f89aa047`). In dieser Szene fehlten die gestaffelten Werkzeugformen und eingeblendeten Originalmodelle. Die alte Volumenwelt blieb unangetastet. Es gibt hier keinen kameragleichen Alt-Volume-Strahl als Vorherbild. Der [kontrollierte Vergleich](comparison.webp) schaltet nur die neue Werkzeugzeichnung aus und ein. Modell, Handschuhe, Kamera und E240-Kontaktfeedback bleiben erhalten. Die fünf Beispiele sind Atem, kleines Feuerzeug, großer Flammenwerfer, Lava-Gun und die Pose des Plasmawerfers.

| Aufnahme | Befund |
| --- | --- |
| [Tag, High](day.webp) · [Dämmerung, Medium](dusk.webp) · [Tag, Low mit reduzierter Bewegung](low.webp) | Jede Spalte zeigt native, unbeschnitten verkleinerte Bilder. 13 Zeitpunkte je Werkzeug, 48 Spielticks bei 30 Hz. Start, Halten, Lösen und freies Zielen. Die Dämmerung nutzt eine fest eingestellte warme Sonne, keine simulierte Tageszeit. |
| [Baumschatten](schatten.webp) · [Hang, Ufer, Wand](umgebung.webp) | Vier kleine Werkzeuge unter Bäumen. Fünf weitere Perspektiven je Geländeart, Hangneigung 27,37–29,13 %. Vor der Hütte reichen Hauch und Feuerzeug nicht bis zur Wand. Drei lange Werkzeuge melden `Blocked`, null aktive Ebenen, keine Wärmebuchung und kein Startton. |
| [Wechsel in Zeitlupe](wechsel.webp) | Neun Übergänge bei gehaltener Eingabe, auch im Bücken. Ab Bild 0 des neuen Werkzeugs stimmt die Zahl der Anker. Kein alter Strahl am neuen Griff. |
| [Verdeckung](tiefe.webp) · [Messwerte](tiefe.tsv) | Vier Modellposen an Originalmündung, vor und hinter demselben Pfosten sowie in Blickrichtung. Bei gleicher scheinbarer Größe verändern sich im mittleren 200 × 200-Pixel-Ausschnitt vorn 1.260–2.419 Pixel, hinter dem Pfosten in beiden Stichproben jeweils null. Keine Wärme oder Werkzeugstimme. |
| [Spielwerte](gameplay.tsv) · [E247-Normalstart](start.txt) | Je 182 Zustände plus Endstand bei High, Medium, Low reduziert und Off verglichen. Identische Revisionen, Flächen und Kontostände sowie bytegleicher Frost-Snapshot. Erste Freilegung 0,009975624 m², Endstand 10,848932419745 m², Kontostand 10,858932419745 bei Revision 36. Separate Normalroute mit Erstkauf und Eintritt in die Hütte vor und nach dem Umbau unverändert. |

**Eigenes Bildurteil.** Die weißblauen Atemwolken lassen die erste kleine Stelle beim Auflösen sichtbar. Der warme weiche Feuerzeugbogen und die schmale blaue Sturmflamme lassen sich auch im Schatten unterscheiden. Der Doppelbrenner hat zwei gegeneinander versetzte Flammen. Der große Werfer füllt die Düse, die Zielmitte bleibt frei. Die Lava-Gun zeigt jetzt Lücken zwischen schweren Tropfen. Die leichten türkisfarbenen Schleifen, die blaue Doppelhelix und das breite violette Geflecht lesen sich anders als die Feuerfamilie. Die Nahansicht zeigt weiterhin kantige Schneewände und schmale ockerfarbene Schlitze im Boden. Die Geländekorrektur gehört zu E245/E247.

Nach der ersten Probe wurden der Atemursprung am unteren Visierrand, der gemeinsame Griff der Handschuhe, der erste Dampf-Frame, die Nahgrenze beim Bücken und die Perspektive langer Streifen korrigiert. Die Ego-Kamera verwendet 4 cm Nahgrenze. Die Originalfiguren haben keinen Mundknoten. Der Atem verwendet in der Ego-Sicht den aus beiden Visieren ermittelten Versatz zur Kamera. Der Blick eines zweiten Spielers auf die Figur bleibt offen.

## Ton und Bewegung

[Spielmix als Film](spielmix.mp4) · [Mono-Hörprobe](mix.wav) · [Messwerte der Starts](cues.tsv) · [Einzelnes Antippen](tap.wav) · [Messwerte der Kurzprobe](tap.tsv)

**Technische Prüfung.** Build `70490929`, lokaler E247-Einstieg, Tageslicht und bestehende E225-Originale. Die Aufnahme umfasst ausschließlich den Spielprozess per WASAPI. 46,13 s, PCM 44,1 kHz, Stereo, 16 Bit, keine gemeldete Unterbrechung. Das Spiel hat bei allen 13 Starts eine sichtbare Ebene im selben Bild und dieselbe Revision protokolliert. Der Abgleich der ersten 150 ms jedes Klangs mit dem Original findet 13 verschiedene Einsätze nach 46,00–87,92 ms mit normierter Korrelation von 0,820 bis 0,968. Beim Feuerzeug ist der Zündimpuls die Referenz. Gemessen ist die Zeit vom protokollierten Spielbefehl zum aufgenommenen Signal. Die physische Bildschirm- und Lautsprecherlatenz ist unbekannt.

Aus dem Mitschnitt stammen zehn gleich lange Abschnitte ab 200 ms vor dem ersten Start je Werkzeug. Mono, einheitlich Faktor 8, 10 ms Blende nur an den Schnittkanten. Die Bilder folgen ihren eigenen Zeitstempeln. Bei Stillstand der Spielausgabe bleibt das letzte Bild stehen, besonders bei der Lava-Gun. Ab Sekunde 16 folgen vier getrennte stumme Posen aus `73faec36` bei 30 Hz. Bei der Kontroll-Decodierung ergaben sich insgesamt 672 Bilder und 22,40 s.

**Nacharbeit und Hörurteil.** Die Schleife bricht bei freigelegter Erde nicht mehr sofort ab. Ein Fehlschuss kann sie nicht neu starten. Beim Feuerzeug ist das Zündrad jetzt klar hörbar, die kleine Dauerflamme bleibt im Waldwind leise. Die zwei Atemstöße und drei kurzen Schläge des Feuerstocks sind einzeln hörbar. Sturmfeuerzeug und Bunsenbrenner zischen verschieden hell, der doppelte Brenner pulsiert, die großen Werfer klingen tiefer und die Lava-Gun blubbert. Keine Musik hinzugefügt.

Ein zweiter Atemstoß unmittelbar vor dem Loslassen wurde im Zwischenstand `73faec36` nach rund 90 ms abgebrochen. Die neue Route `tap` hält Atem und Feuerstock jeweils nur in Bild 7. Beide Impulse klingen nun einmal aus und bleiben ohne neuen Treffer bis Bild 18 bzw. 9 sichtbar. Im eigenen Mitschnitt beginnen sie nach 55,94 und 57,58 ms. Wechsel, Menü und verlorener Fokus können den Ton weiterhin abbrechen. Die Wiederholungsprüfung über 15, 30, 60 und 144 Hz betrifft den CPU-Zustand, nicht die erreichte Spielbildrate.

## Lokale Kosten und Grenzen

Windows, Ryzen 9 3900X, RTX 2070 SUPER mit 8 GiB, Treiber 610.88. Seed 42, 1440 × 900 physisch, ohne VSync in den Messrouten, 96 Vorlaufbilder. [Alle Messwerte inklusive Anzahl gültiger Stichproben](performance.tsv). Die Bevy-Zeitstempel aus dem Rendergraph kommen asynchron an. Pro Bild geht nur ein neuer positiver Wert ein. P95 bezeichnet den nächsten Rang nach oben. Die Wandzeit ist der reale Bildabstand einschließlich Wartezeiten.

| Messung | GPU-Median | GPU-P95 | Höchster abgetasteter dedizierter Prozessspeicher |
| --- | ---: | ---: | ---: |
| Freies Zielen, Off | 7,63 ms | 9,35 ms | 803,43 MiB |
| Freies Zielen, Low | 7,94 ms | 15,72 ms | 805,48 MiB |
| Freies Zielen, High | 8,09 ms | 16,15 ms | 805,47 MiB |
| Gleicher High-Prozess, ausgeblendet | 10,19 ms | 20,37 ms | 807,48 MiB |
| Gleicher High-Prozess, sichtbar | 10,22 ms | 18,85 ms | 807,48 MiB |

Die ersten drei Zeilen nutzen die stabilen Phasen nach einem Durchlauf mit Doppelbrenner und beiden Werfern. Der Median steigt zwischen Off und High um 0,46 ms. Die langsamen Bilder schwanken stärker. Der ergänzende Lauf wechselt alle 24 Ticks nur die Sichtbarkeit, kehrt die Reihenfolge pro Werkzeug um und wertet abseits des Wechsels je 120 Bilder aus. Die GPU-Mediane liegen dort 0,0282 ms auseinander. Diese Differenz liegt innerhalb der Streuung. Der Windows-Zähler `GPU Process Memory / Dedicated Usage` erfasst den ganzen Prozess einschließlich Start. Die Differenz der Spitzen ist kein isolierter Texturverbrauch.

**Offener Hänger beim Auftauen.** In `bench_hit` ergeben beide Profile 4,398936490854 m² bei Revision 21 und identische Frostbytes. Der längste Bildabstand liegt in beiden Läufen bei Tick 537 während der Lava-Gun. Bei High entfallen 2.553,97 von 2.564,48 ms auf das Zeitfenster zwischen `warm` und `update_hud` um `preview_ground::update_ground`. Bei Off sind es 2.605,32 von 2.614,40 ms. Das Zeitfenster umfasst parallele Arbeit. Die GPU-Messwerte beim Auslesen lagen bei 7,93 bzw. 9,41 ms. Im Lauf erschien außerdem `FOREST_LOCAL_CONTOUR_GUARD … NeedRefinedNeighbor`. Das grenzt die weitere Suche für E247 ein. Die Einzelursache und die integrierte 1080p-Prüfung mit 60 FPS bleiben offen.

## Einbindung ohne zweite Spiellogik

- [Bearbeitbare Quellen, Lizenzen und Farbprofil](../../../assets/tool_vfx/QUELLE.md). 14 Zeilen und eine Kontaktzeile, zwölf Phasen, acht Mip-Stufen. Ein Array mit 180 Ebenen und 7.864.560 Byte Bilddaten. Ein gemeinsames Material, ein Quad und höchstens zwölf wiederverwendete Ebenen. Tiefentest und Frustum-Prüfung bleiben aktiv. Kleine entfernte Zusatzposen werden vorab verworfen. Keine eigenen dynamischen Lichter.
- [Lokaler Adapter](../../../src/forest_planet/tool_vfx/mod.rs) liest das Ergebnis der bestehenden Sicht- und Wärmeprüfung. `Aim::Free` zeichnet die Düse ohne Treffer. `Exposed` kann eine bereits bestätigte Schleife auf freiem Boden fortführen. `Blocked` löscht den Effekt. Nur die bestätigte neue Fläche startet einen Kontakt. Der Sandbox-Testkreis bleibt der separaten Debug-Taste vorbehalten.
- [Gemeinsames Modul](../../../src/forest_planet/tool_vfx/runtime.rs) lässt sich ohne lokalen Controller oder Prüfrouten als Modul importieren. `ToolPresentation(asset_root)` einmal mit dem Verzeichnis des Bevy-Asset-Plugins registrieren. Die Welt liefert in `Update` vor `Present` genau ein `ToolView::submit(Sample)` mit aktueller Kamera, freiem Platz unter dem Auge, Katalogwerten, Zielzustand und bestätigtem Impuls. Ein fehlendes Bild verwirft den alten Zustand. Bei Wechsel des Koordinatensystems alte Posen verwerfen.
- Für bereits sichtgeprüfte Partner oder vorhandene Projektilposen [`strokes::Extra::submit`](../../../src/forest_planet/tool_vfx/strokes.rs) im selben Raum vor `Present` verwenden. Bei Projektilen ist `end` das tatsächliche Körperzentrum und `start` die Grenze des kurzen Schweifs. Das Modul extrapoliert keine Flugbahn. Die Posen gelten genau ein Bild. Der CPU-Test für zwei Doppelbrenner prüft die Obergrenze, keine Netzwerkverbindung.
- Die E226-Griffe, Handschuhe und Auslässe `Effect` und `Effect_L` werden einmal gebunden. Die E240-Kontaktbilder teilen sich je nach Profil drei, sechs oder neun Plätze. Low behält die Kernform, Medium ergänzt versetzte Flammenzungen und den Lavaspritzer, High weitere kleine Tropfen. Reduzierte Bewegung verlangsamt die Phasen, dämpft die Helligkeit und lässt zusätzliche Flammenlagen weg.

## Prüfen und wiederholen

Der lokale Windows-Build verwendet Rust 2024 mit `rustc -C opt-level=1 -C debuginfo=0` und den bereits von Cargo gebauten Bevy-0.20.1-Abhängigkeiten. Keine Änderung am geteilten Build-Verzeichnis. Der finale Beispieltest `70490929` ergibt 130 bestanden, 0 fehlgeschlagen und 0 ignoriert. Der eigenständige Import des Darstellungsmoduls wurde separat übersetzt. Der Audioquellen-Test besteht sieben Testgruppen. Das Paket enthält 687 geprüfte Dateien, darunter 555 GLB, 101 PNG und 22 WAV. Das Paketmanifest wurde mit `8f9b2b2a` erzeugt und die Inhalte mit `70490929` erneut geprüft.

Die Bildmatrizen stammen aus der Reihe `2100881d` bis `cfc8825b`, der Kostenvergleich aus `96ddb966` und `afb94876`. Die Wand- und Schattenaufnahmen entstanden beim Aufbau der Vergleichsreihe. Nach Trennung des gemeinsamen Moduls von der lokalen Spielsteuerung und Aufnahme der neuen Bodenshader (`b20552e9`) stimmten im wiederholten Taglauf alle 182 protokollierten Zustände und das Endergebnis mit der ersten Reihe überein. Abschließende Kurzimpulse und der aktuelle Ton sind im Film und in der Kurzprobe belegt.

Zum Nachstellen in einem eigenen Arbeitsverzeichnis mit dem regulären Cargo-Zielpfad ausführen.

```powershell
python -B tools/forest_preview_assets.py --out runtime-assets
python -B tools/forest_preview_assets.py --out runtime-assets --verify-only
python -B tools/forest_preview_audio_probe.py --self-test
python -B tools/forest_preview_audio_probe.py --candidate . --runtime runtime-assets
cargo test --locked --example forest_planet_play
cargo build --locked --example forest_planet_play
$exe = "target/debug/examples/forest_planet_play.exe"
$env:FOREST_SANDBOX = "1"
& $exe
```

Zum Spielen ins Fenster klicken, mit Strg zum Schnee bücken und mit der linken Maustaste wärmen. B öffnet in der Sandbox den Laden. Mit Pfeiltasten und Eingabe auswählen. Die Umgebungsvariable `FOREST_TOOL_VFX` akzeptiert `off`, `low`, `medium` und `high`. Für reduzierte Bewegung `FOREST_TOOL_REDUCED=1` setzen. Ohne expliziten Speicherpfad wird kein Spielstand geöffnet oder überschrieben.

[Prüfskript](../../../tools/tool_vfx/capture.ps1) unter Windows mit einem neuen Ausgabeordner je Lauf verwenden. Das Skript setzt die isolierte Sandbox, deaktiviert die Lade- und Speicherpfade und stellt die Umgebungsvariablen wieder her. Das Fenster während der Aufnahme nicht minimieren.

```powershell
$probe = "./tools/tool_vfx/capture.ps1"
& $probe -Exe $exe -Route day  -Proof ../tag
& $probe -Exe $exe -Route dusk -Proof ../abend -Quality medium
& $probe -Exe $exe -Route day  -Proof ../klein -Quality low -Reduced
& $probe -Exe $exe -Route day  -Proof ../aus -Quality off
python -B tools/tool_vfx/gallery.py --day ../tag --dusk ../abend --low ../klein --off ../aus --out ../bilder
```

- [Zusatzszenen](../../../tools/tool_vfx/cases.py) verwenden `shade`, `shore`, `slope`, `wall`, `switch` und `depth`, letztere mit High und Off. Die fünf Leitmotive lassen sich über `style` aufnehmen. Die Bildskripte benötigen Pillow.
- [Messung](../../../tools/tool_vfx/performance.py) verwendet `bench` mit Off, Low und High, `bench_hit` mit Off und High sowie `bench_pair` mit High. Jeweils die Ordner als `--off`, `--low`, `--high`, `--hit-off`, `--hit-high` und `--pair` angeben. Der Windows-Zähler muss für den Spielprozess verfügbar sein.
- Für `film`, `listen` und `tap` eine Kopie des Beispiels in einem eigenen Ordner `eisplanet.exe` nennen. So kann der [Prozessrekorder](../../../tools/audio/capture_game_process.ps1) die ausführbare Datei prüfen. [Tonauswertung](../../../tools/tool_vfx/mix_check.py) mit Ausgabeordner und UTC-Wert aus `GAME_CAPTURE START` aufrufen. `--strip mix.wav --film spielmix.mp4 --poses ../posen` hängt die mit `-Route poses` aufgenommenen Posen an. `--tap --strip tap.wav` prüft die separate Kurzprobe. Die Auswertung nutzt NumPy, der Film zusätzlich Pillow und imageio-ffmpeg.

**Playtest-Feedback ausstehend.** Die Beurteilungen hier stammen aus der eigenen lokalen Sicht- und Hörprüfung. Kein Nachweis einer gemeinsamen Runde auf zwei Rechnern.
