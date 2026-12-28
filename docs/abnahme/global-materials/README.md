# Waldplanet · Materialprüfung für die Beta

[Vergleich mit Schieberegler öffnen](index.html) · [Böden und Wege](../E257.md) · [Gewässer](../E258.md) · [Materialaudit](../E259.md)

Stand 28. Dezember 2026. Die Galerie lässt sich nach dem Auschecken direkt aus diesem Ordner öffnen. Regler ziehen, mit den Pfeiltasten die Szene wechseln oder einen stummen Bewegungsclip starten. Bei fokussiertem Regler ändern die Pfeiltasten die Aufteilung. Die Filme setzen die gerenderten Kameraschritte zusammen. Ihre Wiedergabegeschwindigkeit misst keine Spielleistung.

## Geprüfte Spielwege

| Stand | Native Probe | Befund |
| --- | --- | --- |
| `970992e5` und `570fe7bb` | [Gleiche Ausgangskameras](reference.txt), [Kugellauf](globe.log.txt), [Waldweg](walk.mp4), [Uferfahrt](seam.mp4) | 97 gleiche Posen, 4,96 m am Weg und 5 m am Wasser. Der Vergleich hält Naturkatalog, Mips, Kameras und LOD-Distanzen konstant. Die Kugel wechselt die Fläche zwischen Bild 015 und 016. |
| `570fe7bb` | [Distanzlauf](distance.txt) und [53 Tests](global-tests.txt) | 362 Aufnahmen auf 88 m. Vier Wechsel zwischen Nah-, Mittel- und Fernstufe. Start und Rückkehr stimmen auf beiden Strecken überein. |
| `db9eae21` und `f526f26c` | [Zaunfahrt](rail.mp4), [Kies am Boot](hull-000.png), [134 Tests](beta-tests.txt), [Atem und Laden](thaw.txt) | Am Zaun schließt ein versetzter Originalpfosten beide Streben ab. Unter dem Rumpf zeichnet sich die Wasserlinie ab. Beim [ersten Hauch](02-breath-after.png) sind die [früheren Schlitze](old-breath.jpg) geschlossen. Der Rand folgt dem Mikroraster. |
| `faa616bf`, integriert in `52ecab7d` | [Eisrand vorher](ice-edge.jpg), [Eisrand nachher](ice-rim-000.png), [135 Tests](ice-tests.txt), [Wiederholung](ice-save.txt) | Die Keile sind am geprüften Ufer geschlossen. 0,009977 m² beim ersten Atemstoß, null beim Wiederholen. Nach 34 Impulsen 0,339189521 m². Feuerstein gekauft, Hütte betreten, geladen und die Maske in 14 feinen Zellen bestätigt. Kein doppelter Ertrag. |
| `fa0d4803` | [Kugelstart](globe-start.jpg), [freigelegter Boden](globe-thaw.png), [nach Kauf](globe-purchase.jpg), [Messungen](globe-heat.txt), [130 Tests](globe-beta-tests.txt) | Im eigenständigen Kugelspiel registriert der erste Beleg 0,009976494 m². Nach zwei Belegen führen alle 25 Sichtstrahlen zur Erde. Stationäre Wiederholung ohne weiteren Ertrag. Nach 42,755 m und 31 Belegen 0,302980321 m², nach dem Kauf 0,002980321 übrig. Kein Nachweis für Speichern oder Koop auf der Kugel. |

Die lokalen Beispielbuilds liefen unter Windows mit den Abhängigkeiten des Projekts und optimiertem Rust-Code. Die Testläufe liefen einzeln mit getrennten temporären Ordnern. Zwei ältere Dateitests hatten bei parallelen Zugriffen Windows-Fehler 5 gemeldet. Beide [Wiederholungen](save-retest.txt) sowie die vollständigen lokalen Läufe bestanden. Eine frühere reine Darstellungsänderung im gehashten Layout wurde verworfen. Die [bestehende Testwelt](fence-load.txt) lässt sich mit dem getrennten Dorfabschluss wieder laden.

## Inventar und Sichtbarkeit

Die [Weltübersicht](presence.tsv) trennt Dateibestand, Anforderung, instanziiertes Mesh und Kamerakandidat. Die [Materialentscheidungen](../E259/decisions.tsv) ordnen den 220 tatsächlich instanziierten Umgebungs-GLBs 1.827 Gruppen zu. Hinzu kommen [15 Werkzeug- und Handschuhmodelle](../E259/tool-groups.tsv) mit 161 Gruppen. Auch eine erfolgreiche Kameraauswahl garantiert keinen sichtbaren Pixel hinter einem anderen Objekt.

Die [lokale Route](route.txt) und das [Protokoll](local.log.txt) enthalten die realen Standorte. Jede der 44 Naturfamilien wurde in drei Detailstufen einmal normal, einmal ohne Zielinstanz und einmal nach Wiederherstellung aufgenommen. Im mittleren Feld von 128 × 128 Pixeln zählen nur stabile Unterschiede. Die [132 positiven Proben](pixels.tsv) haben mindestens 20 Treffer, die [vier verdeckten Gegenproben](occlusion.tsv) jeweils null. Schatten können zum Ergebnis beitragen. [Nah](nature-0.jpg), [mittel](nature-1.jpg), [fern](nature-2.jpg) und [in Bewegung](plants.mp4).

Die [Werkzeuge am Tag](tools-day.jpg) und [in der Dämmerung](tools-dusk.jpg) dokumentieren die ursprüngliche Darstellung aus `07f3ef39` mit der Instrumentierung aus `228d37b1`. Die [Atemstelle am Ufer](shore-heat.jpg) und der [Blick über den Uferstreifen](shore-test.jpg) stammen aus dem lokalen Startordner. Die spätere 3D-Darstellung aus `d2ddbbac` verwendet dieselben Modellmaterialien und ersetzt die Effektbilder durch farbige Geometrie. Die vier letzten Stufen der Prüfung sind Modellposen.

## Lokale Beta mit 3D-Werkzeugen

Der anschließende [Kombinationslauf](save-3d.txt) mit `1292de35` enthält die Uferkorrektur und den neuen Effektshader. Der [Werkzeuglauf](tools-3d.txt) enthält zehn Messzeitpunkte je Stufe, 229 instanziierte Primitives und die gleichen 226 Kamerakandidaten im regulären Bildausschnitt. Das war ein eigener Lauf mit `FOREST_TOOL_REVIEW=beta`. Die [Flamme](fire-3d.jpg), das [Feuerzeug](lighter-3d.jpg) und die [Lava](lava-3d.jpg) stammen aus der separaten Ansicht `style`. Die Bevy-Meldungen zu leeren Effektmeshes beim Start und die vorübergehende Schutzmeldung für einen nachzuverfeinernden Nachbarn wurden beobachtet. Beide Routen erreichten das reguläre Ende. Die Zeitwerte in der Werkzeugsandbox sind keine Messung der reinen Materialkosten.

[134 lokale Tests](tests-3d.txt) bestanden auf der 3D-Fassung einschließlich der zusätzlichen Weitwinkel-Prüfoption aus `377c01da`. Der vorige lokale Stand hatte einen anderen Werkzeugsatz an Tests. Der Spielbuild verwendet weiterhin den normalen Blickwinkel. Das freigegebene Paket wurde mit 687 Dateien, 300.043.625 Bytes und 58 verschiedenen externen Texturpfaden geprüft. Genutzt wurde die Programmfassung aus `1292de35`. Die zusätzliche Weitwinkelprüfung war in einem separaten Diagnoseprogramm aktiv.

## Kosten der Bodenmaterialien

Gemessen auf derselben RTX 2070 SUPER unter Windows bei 1920 × 1080 und AutoNoVsync. Die isolierte Kugelroute läuft mit `FOREST_GLOBAL_PROOF` und `FOREST_MATERIAL_GLOBE=profile`. Je Strecke 80 Bilder zum Aufwärmen und 120 gemessene Bilder. Der letzte Vergleich verwendet für beide Programme dasselbe verifizierte Paket mit 687 Dateien. `betabase` nutzt den früheren Boden mit angeglichenem Katalog. `betafine` verwendet die neue Materialroute im Programm aus `fa0d4803`. Die automatische Materialroute blendet den regulären Kugelspielablauf aus. Sie misst keinen Werkzeugtreffer und keine vollständige Spielrunde.

| Strecke | Programm | Bild P50 / P95 / P99 in ms | GPU P50 / P95 / P99 in ms | GPU-Werte | Bilder über 16,67 ms |
| --- | --- | --- | --- | --- | --- |
| Weg | betabase | 6,75 / 9,89 / 13,46 | 1,91 / 3,86 / 4,41 | 119 | 0 |
| Weg | betafine | 8,22 / 9,98 / 25,48 | 3,67 / 5,63 / 6,36 | 118 | 2 |
| Ufer | betabase | 6,30 / 27,97 / 49,06 | 2,19 / 3,33 / 4,34 | 120 | 8 |
| Ufer | betafine | 8,37 / 12,42 / 14,35 | 3,94 / 5,55 / 6,08 | 120 | 0 |

[2.400 Einzelbilder](frames.csv) aus zehn Programmständen, [Szenenzähler](scenes.txt) und [Speicherstichproben](memory.csv). Die letzten beiden Messstrecken haben dieselben 4.202 bzw. 4.036 Instanzen. Für den neuen Boden sind 312 bzw. 171 Standardmaterialien plus das gemeinsame erweiterte Bodenmaterial vorhanden. Das sind keine Draw Calls. Der Median der GPU-Zeit steigt um 1,76 bzw. 1,75 ms. 238 von 240 Bildern der neuen Messung liegen bei höchstens 16,67 ms, das langsamste Wegbild bei 28,92 ms. Im Hintergrund liefen Compiler. Beim vorigen Lauf `idlefine` lagen vier Uferbilder darüber, beim stärker belasteten `costnature` neun Wegbilder und 40 Uferbilder. Eine durchgängige Bildrate von 60 Hz ist damit nicht belegt.

Die Spitzen des Prozessarbeitssatzes lagen bei 789,11 bzw. 793,09 MiB. Die höchsten Stichproben der Windows-GPU-Prozesszähler betrugen 862,59 bzw. 860,45 MiB dediziert und 123,68 bzw. 121,68 MiB gemeinsam genutzt. Die Zähler umfassen den gesamten Prozess einschließlich Ladephase. Sie erlauben keine Aussage über Einsparungen einzelner Texturen. Das lineare Detailarray belegt rechnerisch 13,33 MiB, die lokale Makrofarbe 21,33 MiB und die globale Habitatmaske 4 MiB. Die letzten beiden liegen in getrennten Spielproben. Das Gesamtbudget mit Effekten, Schnee und allen Qualitätsstufen gehört zu [E256](../../../tickets/E256.md).

## Wiederholen

`python -B docs/abnahme/global-materials/verify.py` prüft Kameras, LOD-Wechsel, Pflanzenkontakte, Gegenproben, Wiederaufnahme und Messreihen. Die Befehle für die Materialtabellen stehen in [E259](../E259.md). Für den nativen Test dient `FOREST_ASSET_ROOT` als absoluter Pfad zum mit [forest_preview_assets.py](../../../tools/forest_preview_assets.py) geprüften Paket. Pro Durchlauf getrennte Ausgabeordner verwenden.

- Lokal verwenden die [Wurzelkamera](root-route.txt), [Zaunroute](fence-route.txt), [Stegkamera](lake-route.txt) und [Winterkante](ice-route.txt) jeweils `FOREST_REVIEW_ROUTE` mit `FOREST_PROOF` ohne Speicherpfad. `FOREST_NATURE_PIXELS=1` ergänzt die Standortkontrolle.
- Die Umgebungsroute der Kugel verwendet `FOREST_GLOBAL_PROOF` und `FOREST_MATERIAL_GLOBE=1` oder `distance`. Für den echten Kugelablauf stattdessen nur `FOREST_GLOBAL_GAMEPLAY_PROOF` setzen.
- `FOREST_MATERIAL_AUDIT=1` ergänzt die Mesh- und GPU-Protokolle auf den Prüfrouten. Die Werkzeugprobe verwendet `FOREST_PROOF`, `FOREST_SANDBOX=1` und `FOREST_TOOL_REVIEW=day`, `dusk` oder `beta` ohne Speicherpfad.

Die technischen Teilprüfungen sind getrennt von der Abnahme des [Spielablaufs E247](../../../tickets/E247.md) dokumentiert. Originalbefunde am Bootsbug und am Handkarren bleiben bei Claude. Playtest-Feedback ausstehend.
