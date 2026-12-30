# Am Ofen · interne Motivstudien

**Für Store, Trailer, Shorts und Gameplay-Galerie gesperrt.** Der Waldplanet auf Stand `546b4eb0593f4ee735841e65fee639b0b3eb05a2` lädt die bewohnte Szene im globalen Spiel ausschließlich unter `--gesamtprobe`. Dort startet der Code automatisch eine Sandbox mit freigeschalteter Flotte. In der regulären Feldbuch-Sitzung wird das Originalhaus geladen. Der Einstieg registriert dort kein `HomebaseLifePlugin`. Eine spielbare Katze, eine Begegnung, ein gemeinsamer Tagesablauf im Koop oder eine Belohnung sind damit unbelegt.

Die Studien dienen der Bildkomposition und der Prüfung der vorhandenen Projektmodelle. Getrennt unter `internal/homebase-study/` ablegen und im Medienmanifest mit `complete_internal` kennzeichnen. Erst nach echter Integration im freigegebenen Waldplaneten die betreffenden Motive dort neu aufnehmen und prüfen.

[E311](../../../../tickets/E311.md) · [Kameraquelle](home.rs) · [Globaler Einstieg](../../../../examples/forest_planet_global_play.rs#L2050) · [Feldbuch-Homebase](../../../../examples/support/forest_session_homebase.rs) · [Tagesablauf](../../../../src/forest_planet/homebase_life.rs#L386)

## Das Bild

Zuerst bleibt Platz für die Ohrenspitzen vor dem Kaminbogen. Die zweite Einstellung sitzt auf Pfotenhöhe, auf der dem Feuer zugewandten Seite. In der Küche schließt der Dampf über dem Topf die Bewegung nach oben ab. Die Rückfahrt vor der laufenden Katze hält den Boden als Maßstab im Bild. Beim Blick durch den Eingang rahmen die roten Türflügel den Schnee. Im Körbchen soll nach der letzten Bewegung nur das Atmen übrigbleiben.

Jede Einstellung hat eine eigene Bahn für 16:9 und 9:16. Die Kamera verwendet die tatsächliche Position und Drehung des geladenen Hauses. Bei `catwalk` folgt sie der laufenden Katze. Alle anderen Bahnen sind fest zum Haus ausgerichtet. Brennweite, Beleuchtung, Objektanimationen und Farben bleiben erhalten. Die Kamera fährt sanft an und bremst zum Schluss ab.

## Aufnahme vorbereiten

1. Im eigenen Capture-Build `campaign::home::camera(world, clock, mode)` aus dem exklusiven PostUpdate vor `bevy::transform::TransformSystems::Propagate` aufrufen. `clock` zählt ab dem ersten App-Frame mit null. Die Schnittstelle verändert nur den Transform der aktiven `GlobalCamera`. Das Spiel selbst lädt Haus, Katze, Korb, Flammen, Licht und Dampf.
2. Separaten normalen Fleet-Assetordner aus dem unveränderten Quellstand erstellen. Dazu im vollständigen Quellstand `python -B tools/forest_fleet_assets.py --rev 546b4eb0 --out <leerer-absoluter-Ordner>` und anschließend denselben Aufruf mit `--verify-only` verwenden. [Der Bankprüfer](../../../../src/forest_planet/owner_tree_bank.rs#L79) lehnt das HD-Paket im Gesamtprobenmodus ab. Weder die Freigabe noch die Quellprüfung der HD-Bank aufheben. Das HD-Paket für das normale Spiel bleibt getrennt.
3. In der Umgebung des Kindprozesses die bisherigen `FOREST_*`-Optionen weglassen. Für die Studie nur `FOREST_ASSET_ROOT` mit dem so geprüften Ordner, `FOREST_VISUAL_PROFILE=high`, `FOREST_VISUAL_MOOD=apricot-evening` und `FOREST_CAT_SECONDS` laut Tabelle setzen. Den globalen Kandidaten mit dem einzigen Spielargument `--gesamtprobe` starten. Das Profil legt seine eigene Welt mit Seed 42 an. Es gibt keine Einladung, keinen eigenen Spielstand und keine interaktive Regie.
4. Vor dem ersten ausgewerteten Bild genügend Vorlauf für Modelle und Texturen einplanen. Der bestehende [Review-Schalter](../../../../src/forest_planet/homebase_life.rs#L630) addiert einen festen Zeitversatz zur normalen Spieluhr. Bei 30 Bildern je Spielsekunde gilt `FOREST_CAT_SECONDS = Startsekunde − FILM_FIRST / 30`. Die Tabelle verwendet `FILM_FIRST=180`. Bei mehr Vorlauf diesen Wert und den Versatz zusammen anpassen. Das Modul verändert weder den Versatz noch die Weltzeit.
5. Für alle sechs Modi die HUD-Schaltung des übergeordneten Capture-Adapters verwenden. [Die Feldanzeige](../../../../examples/forest_planet_global_play.rs#L5033) und die zusätzlichen [Fleet-Anzeigen](../../../../src/forest_planet/fleet/hud.rs#L542) müssen im Bild verschwunden sein. Keine Figuren, Texturen oder Geometrie ausblenden. Die Studie erhält keinen Spiel-Fortschritt und keine Kaufaktionen.

| Modus | Startsekunde | Versatz bei 180 Bildern Vorlauf | Anzahl Bilder | Absolutes Bildfenster, beide Grenzen inklusive |
| --- | ---: | ---: | ---: | --- |
| `catfire` | 8 | 2 | 360 | 180–539 |
| `catwash` | 27 | 21 | 240 | 180–419 |
| `catsoup` | 65 | 59 | 300 | 180–479 |
| `catwalk` | 88 | 82 | 210 | 180–389 |
| `catdoor` | 141 | 135 | 300 | 180–479 |
| `catnap` | 218 | 212 | 300 | 180–479 |

## Was im Raum stimmen muss

Die Quellen liegen unter `art/claude-cozy/`, die vom Spiel geladenen Dateien unter `forest/claude/` im geprüften Assetordner. Die SHA-256-Werte beziehen sich auf die Originaldateien vor dem Staging.

| Relativer Pfad | Inhalt | SHA-256 |
| --- | --- | --- |
| `infrastructure/base/models/homebase_lod0.glb` | 306 Primitive, 46 Bildverweise, aktiver Clip Leben | `91b5303690e73e84b2cb372c84f8eaa185d74f7e9d6308d70e3866147db35d0c` |
| `tiere/katze_lod0.glb` | 12 Primitive, Fellfarben an den Eckpunkten, fünf Clips | `26c0dd77fb0da2b13d552c09629073321b058be30db272229cf1f9e7c1c24d14` |
| `tiere/koerbchen_lod0.glb` | 3 Primitive, drei Materialien | `17e134e246b3bf0701460ae2369a12706cd72a7aa457c3dab471f582eb0d6529` |
| `effekte/kaminfeuer.png` | 24 Einzelphasen, drei versetzte Flammenflächen | `071037a07f286464290ae26b0f233016cc52d778effa296a4d5c2db5ddee42d7` |
| `effekte/dampf.png` | 16 Einzelphasen, fünf Dampfflächen | `42b9e139ad14e36e9a97fedc3ddafc3cdbfbc974d672506d59c6220cc2a3d51a` |

Quellbelege für die projektinterne Gestaltung sind [Katze und Korb](../../../../art/claude-cozy/tiere/README.md), [Flammen und Dampf](../../../../art/claude-cozy/effekte/README.md) und der [Hausbau](../../../../art/claude-cozy/infrastructure/base/build.py). Die [frühere Ansicht der Motive](../../../../docs/abnahme/homebase-leben/README.md) stammt aus einem anderen Einstieg. Sie dient nur dem Vergleich. Das Lebensmodul hat keine eigene Tonspur für die Katze, das Feuer oder den Topf.

Während des ausgewählten Bildfensters liest der Adapter die geladenen Originalwurzeln, die tatsächlichen Meshes und Materialien samt Bildabhängigkeiten, die gebundenen Animationsclips, die acht Effektflächen, das Kaminlicht und die Orts- und Zeitmarke der Katze. Der Tagesablauf bewegt sich lokal. Die fünf Clips heißen Gehen, Stehen, Sitzen, Putzen und Schlafen. Die bestehenden Meldungen `HOMEBASE_LIFE_READY` für Leben und für diese fünf Clips gehören zum technischen Beleg.

`CAT WAIT` liegt im Vorlauf. `CAT STUDY` protokolliert je Sekunde und zum letzten Bild die Kameraauflösung und den tatsächlichen Ort im Haus. `CAT BLOCK` sperrt die Aufnahme. Bei `clock_offset` den absoluten Start und die Bevy-Zeit aus demselben Prozess abgleichen. Bei fehlender Originalgeometrie, fehlenden Materialdaten oder Abweichungen der Clips muss der betroffene Take offen bleiben.

Zusätzlich jedes Bildfenster in Echtzeit prüfen. Bei `catwash` auf verdeckte Pfoten oder einen angeschnittenen Kopf achten, bei `catsoup` auf Dampf und sichtbaren Topfrand, bei `catwalk` auf Pfotenkontakt, bei `catdoor` auf die Globushalterung im Vordergrund und bei `catnap` auf den geflochtenen Korbrand. Kein Sandbox-HUD, keine fehlenden Texturen oder überstrahlten Fellflächen. Das technische Protokoll allein ergibt keine Bildfreigabe.
