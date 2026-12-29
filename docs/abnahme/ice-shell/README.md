# Eisplanet · Die Welt unter dem Eis

[**Bildvergleich mit Schieberegler**](index.html) · [**Freischmelzen im Spiel**](videos/freilegen.mp4) · [**Nah- und Fernwechsel**](videos/entfernung.mp4) · [**Übergabe an Lasses Dot**](integration.md)

Für den interaktiven Vergleich die lokale Datei `index.html` direkt im Browser öffnen. Bilder, Regler und Videos laufen offline. In der Git-Ansicht führen die Links der Tabelle direkt zu den Einzelbildern.

| Eingefroren | Teilweise freigelegt | Beheizte Flächen frei |
| --- | --- | --- |
| [![Eine vereiste Kiefer, ein Findling und die Kräuterhütte im Abendlicht](bilder/hollow-frozen.webp)](bilder/hollow-frozen.webp) | [![Lokale Öffnungen im Eis](bilder/hollow-part.webp)](bilder/hollow-part.webp) | [![Rinde, Stein und Holz im Abendlicht](bilder/hollow-clear.webp)](bilder/hollow-clear.webp) |

Die Aufnahmen zeigen dieselbe Kameraposition im laufenden `ForestSurfaceV1`, Seed 42, Radius 2.000 m, Dorf 13822. Im warmen Abendlicht stehen `pine_a` (905904152), `mossy_glacial_boulder` (905904144) und `huette_kraeuter` (Platz 2) zusammen im Bild. Die benachbarte Hütte bleibt als Kontrolle gefroren. Die mittlere Aufnahme folgt 34 bestätigten Änderungen, die dritte weiteren 3.774. Die Probe bündelt echte Wärmepulse für einen schnellen Vergleich. Das Video zeigt den sichtbaren Rückzug in Spielbildern mit kurzen Haltezeiten. Die Laufzeit ist kein Maß für die nötige Werkzeugzeit.

**„Frei“ bezeichnet die vom Werkzeug erreichten Flächen.** An abgewandten Seiten, am First und unten am Sockel darf Frost stehen bleiben. Die Route setzt weder eine ganze Objekt-ID noch das Dorf pauschal auf frei. [Detail der Kiefer](bilder/spruce-part.webp) · [Findling](bilder/boulder-part.webp) · [Kräuterhütte](bilder/herbs-part.webp)

## Kleine Treffer im Tageslicht

Jede Zeile verwendet durchgehend denselben Blickwinkel. „Vorher“ ist der aufgenommene Ausgangszustand mit den bisherigen Schneeauflagen. Die einzelne Schmelzstelle entsteht durch einen Atemstoß aus 36 cm. Baum und Fels verwenden jeweils ihre eigene Vegetations-ID. Die Blockhütte ist Platz 1 im Dorf 353.

| Motiv | Vorher | Mit Eisschicht | Ein Atemstoß | Teilweise | Freigelegt |
| --- | --- | --- | --- | --- | --- |
| Rinde | [Ausgang](bilder/vor-bark.webp) | [Eis](bilder/bark-frozen.webp) | [Punkt](bilder/bark-spot.webp) | [Öffnung](bilder/bark-part.webp) | [Rinde](bilder/bark-clear.webp) |
| Stein | [Ausgang](bilder/vor-rock.webp) | [Eis](bilder/rock-frozen.webp) | [Punkt](bilder/rock-spot.webp) | [Öffnung](bilder/rock-part.webp) | [Stein](bilder/rock-clear.webp) |
| Blockwand | [Ausgang](bilder/vor-facade.webp) | [Eis](bilder/facade-frozen.webp) | [Punkt](bilder/facade-spot.webp) | [Öffnung](bilder/facade-part.webp) | [Holz](bilder/facade-clear.webp) |
| Kiefer | — | [Eis](bilder/pine-frozen.webp) | [Rückkehr](bilder/pine-revisit.webp) | [Öffnung](bilder/pine-part.webp) | [Baum](bilder/pine-clear.webp) |
| Blockhütte | [Ausgang](bilder/vor-cabin.webp) | [Eis](bilder/cabin-frozen.webp) | [Wand](bilder/wall-25.webp) | [Öffnung](bilder/cabin-part.webp) | [Fassade](bilder/cabin-clear.webp) |

Weitere Bildpaare zeigen [Äste vorher](bilder/vor-bough.webp) und [unter Eis](bilder/high-bough.webp), [Traufe vorher](bilder/vor-eaves.webp) und [mit Eiszapfen](bilder/high-eaves.webp), [Wald vorher](bilder/vor-grove.webp) und [vereist](bilder/high-grove.webp). [Totholz](bilder/high-logs.webp) zeigt die Anwendung auf ein weiteres Original.

## Kamerafahrt und Stufen

[Start](bilder/dolly-000.webp) · [Mitte](bilder/dolly-075.webp) · [Ende](bilder/dolly-150.webp) · [Durchgehende Fahrt von 4,4 auf 26,4 m](videos/entfernung.mp4)

| Profil | Hütte bei ca. 12,5 m | Hütte bei ca. 18,5 m | Blende vom transparenten zum gerasterten Eis |
| --- | --- | --- | --- |
| Low | [Nah](bilder/low-cabin.webp) | [Fern](bilder/low-distance.webp) | 6–10 m |
| Medium | [Nah](bilder/balanced-cabin.webp) | [Fern](bilder/balanced-distance.webp) | 10–16 m |
| High | [Nah](bilder/high-cabin.webp) | [Fern](bilder/high-distance.webp) | 15–23 m |

**Rückkehr zur Marke.** Nach dem kleinen Treffer blieb Revision 1 erhalten. Die Darstellungen [LOD0](bilder/bark-spot.webp), [LOD1](bilder/pine-mid.webp), [LOD2](bilder/pine-far.webp), vollständig ausgeladen und [wieder LOD0](bilder/pine-revisit.webp) meldeten 230, 181, 126, 0 und erneut 230 freigelegte Vertices. Die unterschiedliche Abtastung pro Mesh ist zu erwarten.

**Wandprobe.** Die Bildfolge [High](bilder/wall-25.webp), [Low fern](bilder/wall-31.webp), [Medium fern](bilder/wall-42.webp), [High nah](bilder/wall-51.webp) und [Ausgangsblick](bilder/wall-61.webp) gehört zur selben Revision 313. Der freigelegte Strahl endet nach 0,3849 m am Holz. Der Boden bei 2,7977 m bleibt unerreichbar. Der parallele Strahl 13 cm daneben trifft nach 0,3352 m noch Eis derselben Hütte. Der nächste Impuls ändert genau diese Stelle und erhöht die Revision auf 314. Fläche 0 und Kontostand 0,01 bleiben gleich. [Auszug aus den Spielprotokollen](beleg.txt)

## Bildurteil und technische Prüfung

Vor der Änderung dominierten helle Auflagen. Die senkrechten Hölzer und die Flanken der Steine wirkten trocken. In der Vergleichsszene lassen sich jetzt Rinde und Holz unter den kühlen Lichtkanten erkennen. An der Traufe bleiben die weißen Kappen und die langen Eiszapfen getrennt lesbar. Die schmale helle Kante folgt der Öffnung und gibt den warmen Grundton frei. Die bildfüllende Fassade ist der anspruchsvollste Fall für Überzeichnung. In den geprüften Blickwinkeln und der Kamerafahrt fiel kein flackernder doppelter Rand auf. **Playtest-Feedback ausstehend.**

Die Bilder sind native Spielaufnahmen in 1920 × 1080, für die Ablage als WebP bzw. H.264 komprimiert. Die Nahaufnahmen der Schmelzstellen, die Wand- und Abendszene sowie der Schmelzfilm stammen aus `b35126a4cc24ff074ad0fa30bc880b550934acf0`. Die Kamerafahrt stammt aus `6c30b5d9996978818b35f54b140aea6ec2de1e6f`. Die Profilbilder und [GPU-Messung](leistung.md) stammen aus `d4476416581730a84ec6d4d19bd4cf4ef32fb1a7`. [Schnittstellen](schnittstellen.md) und [Außenflächen aller acht Gebäude in drei LODs](exterior.md) erläutern die Prüfgrenzen. Die [Übergabe](integration.md) enthält den letzten Codestand, Tests und die offenen Prüfungen.

## Selbst nachstellen

Im isolierten Checkout des Feature-Branches für die Aufnahmen einen frischen Ausgabeordner verwenden. Die Skripte laden ausschließlich versionierte Projektmittel und starten eine eigene lokale Solo-Probe. Ein regulärer Spielstand wird dafür nicht benötigt.

```powershell
$ausgabe = Join-Path $env:TEMP ("eis-" + [guid]::NewGuid().ToString("N"))
$paket = Join-Path $ausgabe 'assets'
$ziel = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).target_directory
$spiel = Join-Path $ziel 'debug/examples/forest_planet_global_play.exe'
cargo build --locked --example forest_planet_global_play
python -B tools/forest_preview_assets.py --out $paket --rev HEAD --fieldbook --weather
python -B tools/forest_preview_assets.py --out $paket --rev HEAD --fieldbook --weather --verify-only
python -B tools/ice_shell/capture.py pilot --assets $paket --exe $spiel --out "$ausgabe/tag" --profile high --mood clear-ice-day
python -B tools/ice_shell/capture.py trio --assets $paket --exe $spiel --out "$ausgabe/abend" --profile high --mood apricot-evening
python -B tools/ice_shell/capture.py dolly --assets $paket --exe $spiel --out "$ausgabe/fahrt" --profile high --mood clear-ice-day
```

Der optionale [Bildfolgentest](../../../tools/ice_shell/film.py) braucht FFmpeg im Suchpfad oder als Argument `--ffmpeg`. Er vergleicht jedes innere Bild einer Schmelzsequenz mit seinen beiden Nachbarn. Ändert sich ein großer Teil des Bildes kurzzeitig und springt sofort zurück, hält das Skript vor dem Kodieren an. Das ist eine Heuristik für auffällige Einzelbilder. Kein Zwischenbild wird bei der Ausgabe übersprungen.

```powershell
python -B tools/ice_shell/film.py --pilot "$ausgabe/tag/pilot" --trio "$ausgabe/abend/trio" --out "$ausgabe/freilegen.mp4"
```

Für Vergleichsmessungen alle Builds und weiteren GPU-Lasten vorher beenden. [Messanleitung und sechs Rohdatensätze](leistung.md) · [Dateiliste](dateien.txt)
