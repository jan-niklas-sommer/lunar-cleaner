# E311 · Getrennte Solo-Aufnahme für die Robotik vor E288

Diese Regie gilt ausschließlich für den integrierten Stand `cb18269055c43aba87b0616dcf756e516700c02a`. Sie nutzt die echte Solo-Entwicklungsversion von ForestSurfaceV1 mit Feldbuch, freigeschalteter Industrie, kompakter Speicherung und bezahlten Aufträgen. Der Spielcode lädt die Spielwelt mit Seed 42 und Radius 2.000 m. Das Profil enthält weder die spätere HD-Stationsauswahl noch die Stromzuweisung von E288. Belege aus dieser Quelle separat ausweisen. E288 und die Abnahme des aktuellen Profils bleiben davon unberührt.

## Quellen und Bildfreigabe

- Der Einstieg `examples/forest_planet_global_play.rs` wählt für Solo mit Industrie ausdrücklich die erweiterte Karriere mit echter Weltzeit und `sandbox: false`. Der Solo-Zweig ruft `ExtendedSessionOwner::fresh_compact_solo` oder die zugehörige Fortsetzung auf. Der Feldbuch-Adapter setzt als Bezugspunkt die tatsächliche Heimsiedlung in `examples/support/forest_session_industry_runtime.rs` ein.
- `examples/support/forest_session_robots.rs` lädt beide Originalmodelle. `RobotScene::purchase_access` prüft Reichweite, Boden, sichtbare Hindernisse und Fahrzeugkörper. `make_route` prüft die sieben Reihen samt Rückweg. `permits` erlaubt nur einsatzbereiten, beauftragten Robotern Arbeit innerhalb des bestätigten Spielschritts. Die Vergütung stammt aus `IndustryLive::apply_robot_work` und dem einmaligen `apply_external_ground` in `src/forest_planet/global_extended_owner.rs`.
- Die Git-Verzeichnisse `assets/models/bots` und `assets/models/supply` sind zwischen diesem Stand und `546b4eb0` identisch. Ihre IDs lauten `adae0a93cb320a3be736b1d2ac3d05496a81828d` und `7fc07459149e2ad6335b2b696e656fa8fe77c533`. Das schließt die sechs animierten Roboter-LOD-Dateien ein. Beide Originaltöne in `assets/audio/world/` sind ebenfalls unverändert. `robot_small.wav` hat die Git-ID `189d4e3b3da04f6986272211574cba6faa57cae8`, `robot_large.wav` die Git-ID `cfd559a139f606b7a9d5c4337d6b4acc119dedad`.
- Die Dateien des tatsächlich geladenen Pakets und die sichtbare Gestaltung der Umgebung weiterhin separat prüfen. Nur die belegte Handlung und die passenden Originalassets als Bildquelle übernehmen. Aus dem älteren Spielstand folgt keine Aussage über Stromverbrauch, HD-Bäume, Kettenkontakt, Generatoren oder aktuelle Freigaben.

## Prüfung der Aufnahmequelle

Der unveränderte Quellstand meldet in `examples/forest_planet_global_play.rs` bei der Übergabe des Pfads an `AssetPlugin` E0382. Der externe Aufnahmebuild klont dort ausschließlich den vorhandenen Pfad-String. Das Buildprotokoll hält diese eine Kompilierhilfe sowie die getrennt eingebundene Regie und die lesende Beobachtung der Spielquittungen fest. Die Rohquelle trägt keine Freigabe als Releasebuild. Prüfpfad im externen Filmordner ist `logs/raw-cb182690.log`.

Die Bereitstellung und die anschließende Prüfung melden jeweils 755 Dateien mit 389.933.266 Bytes. Die Auswahl der Naturmodelle umfasst 44 freigegebene Familien mit 132 Detailstufen. Das Prüfprotokoll liegt unter `logs/stage-bots.log`. Diese Prüfung bestätigt das Assetpaket. Ein tatsächlicher Kauf, eine Bewegung oder eine brauchbare Einstellung benötigt weiterhin eigene Aufnahmen.

## Aufnahme

[prepare.py](../../../prepare.py) wählt diese Unterdateien für den zugehörigen Quellstand. [launch.py](../../../launch.py) aktiviert mit `--industry` den separaten Solo-Zweig. Der Name der EXE und der externe Ordner stehen in den folgenden PowerShell-Beispielen in `$build` und `$film`. Die Take-Namen sind Beispiele, jeder Versuch erhält einen eigenen Namen.

```powershell
python docs/marketing/02-capture/launch.py ort01 --root $film --exe $build --industry --mode robots --fps 10 --frames 60 800 10 --setting YARD_ONLY 1
python docs/marketing/02-capture/launch.py arbeit01 --root $film --exe $build --industry --mode earn --fps 10 --frames 60 35000 300 --setting EARN_TARGET 13501 --timeout 14400
python docs/marketing/02-capture/launch.py bots01 --root $film --exe $build --industry --mode robots --slot-copy arbeit01 --fps 30 --resolution 1080 1920 --frames 55 2100 1 --max 2250
```

Der erste Aufruf dient nur der Ortsprüfung mit dem realen Spieler. Im zweiten Lauf nach `EARN HOLD` den privaten Filmspielstand über die [gemeinsame Regie](../../mod.rs) speichern und die erfolgreiche Quittung sowie den Hash prüfen. Erst dann ist die Kopie für den dritten Lauf zulässig. Keine privaten Produktionsspielstände oder Kandidaten anderer Profile verwenden. Übernommene Werkzeuge können in demselben Profil auch mit `--mode earn --setting EARN_SHOT sweep` aufgenommen werden. Alle Ruhezeiten und Messungen stehen im [Schwenkprotokoll](../../earn.md).

## Straßenroute für die bezahlte Karriere

Die zusätzliche Regie in [road.rs](road.rs) verwendet dieselben echten Eingaben wie die [dokumentierte Straßenroute](../../earn.md). Sie ist nur mit `--setting EARN_ROUTE road` aktiv. Alle bisherigen Aufnahmen behalten ihre alte Routenauswahl. Der folgende Aufruf ist für einen neuen Sichtungslauf gedacht.

```powershell
python docs/marketing/02-capture/launch.py weg01 --root $film --exe $build --industry --mode earn --fps 5 --setting EARN_ROUTE road --setting BUY_LIMIT 3 --frames 60 2600 240 --max 2800
```

Bei einer Fortsetzung lässt `--setting ROAD_SKIP_M 90` die Figur die ersten 90 m ohne Wärme gehen. Die zweite Grenze `--setting ROAD_HOME_M 55` schützt die Arbeitsfläche um das Dorf. Beide Werte sind unabhängig voneinander. Das Ziel des hier gezeigten Laufs ist der Erwerb des Sturmfeuerzeugs. Für die Roboter müssen die restlichen Mittel ebenfalls regulär erspielt und belegt werden.

## Einnahmen im regulären Spiel

`src/forest_planet/preview_economy.rs` berechnet das verfügbare Geld aus dem Startbetrag und der bestätigten neu aufgetauten Fläche abzüglich aller Käufe. Der Startbetrag von 0,01 bezahlt den Atem. Jede neue Fläche von 1 m² bringt im geladenen Profil 1 Spielgeld. Dorf- und Planetenfortschritt haben in `src/forest_planet/global_story_settings.rs` ausdrücklich eine Belohnung von null. Eintrittsgelder und zusätzliche Auftragsvergütungen stehen in dieser Karriere nicht zur Verfügung. Forschung und Roboteraufträge laufen über das reguläre Feldbuch. Für Fahrzeugkäufe prüft die Garage zusätzlich die vorherigen Freischaltungen.

| Aufnahmeziel | Werkzeuggrenze | Restguthaben mit Reserve | Ideale Arbeitszeit im Neuspiel |
| --- | --- | --- | --- |
| Ein kleiner Helfer | `BUY_LIMIT 7` | `EARN_TARGET 1501` | etwa 595 s |
| Zwei kleine Helfer | `BUY_LIMIT 8` | `EARN_TARGET 3001` | etwa 715 s |
| Beide Größen nach der Lava-Gun | `BUY_LIMIT 9` | `EARN_TARGET 13501` | etwa 1.101 s |

Die rechnerischen Richtwerte verwenden Preis geteilt durch Nennleistung der jeweils vorigen Stufe, anschließend das gewünschte Guthaben geteilt durch die aktuelle Nennleistung. Jeder Auftrag benötigt zusätzlich reale Wege, Menüs und gültige Treffer. Die Werte sind keine gemessenen Spielzeiten und keine Kaufnachweise. Ein blockierter Lauf endet mit seinem letzten bestätigten Zustand.

## Auswertung

[yard.rs](yard.rs) sucht außerhalb des Dorfes getrennt nach Arbeitsflächen für beide Robotertypen. Die reale Begrenzung auf 48 m um das Heimatdorf sowie 25 m zur bedienenden Figur und die lokale Ladezone bleiben aktiv. Die Vorauswahl tastet den Ring beim großen Modell alle 16 cm, beim kleinen Modell alle 32 cm ab. `--setting YARD_MM 80` verfeinert die Suche auf 8 cm. Zulässig sind 40 bis 500 mm. Sie schätzt die Lage der Außenkanten und die Höhendifferenzen anhand des originalen Geländes. Die Regie übernimmt keine dieser Schätzungen als Spielentscheidung.

- `EARN SEARCH_BOUNDS` zählt pro Größe alle untersuchten Mittelpunkte und die jeweils erste Einschränkung bis zum neunten Prüfpunkt. `centers` sind geschätzte Einzelstandorte. `rectangles` erfüllen außerdem die Eck- und Seitenprüfung und enthalten mindestens einen verschneiten Wegpunkt.
- `EARN SEARCH_STAND` zählt nach räumlicher Auswahl die gemeinsam erreichbaren Standorte. `--setting YARD_INDEX N` beginnt beim nullbasierten Kandidaten N desselben Welt- und Fortschrittsstands.
- `EARN SITE_REJECT` nennt die erste vom nativen Spiel abgelehnte Position. Der eingeblendete Spieler muss die vorgesehene Standfläche regulär erreichen. `RobotScene::purchase_access` prüft die Wegpunkte und Strecken mit dem importierten Originalmodell.
- `EARN SIGHT` verlangt einen bestätigten Bodentreffer vom echten Stand des Spielers aus. Der Bodentreffer muss vor der Zahlung auch die lokale Aufstellprüfung bestehen. `EARN SURVEY` belegt ausschließlich die Vorprüfung. Der spätere tatsächliche Auftrag muss die Route im Feldbuch über `RobotScene::make_route` aus dem echten Kameratreffer erzeugen. Das Feldbuch verwendet sieben Reihen mit sieben Punkten und eine diagonale Rückfahrt. Der intern erlaubte kürzere Auftragsvektor ist über die sichtbare Bedienung dieses Stands nicht auswählbar.
- `--setting YARD_KIND small` bzw. `large` wählt nur eine Größe. `pair` ist der Standard. Ausschließlich im zahlungsfreien Sichtungslauf mit `--setting YARD_ONLY 1` wird bei fehlender zweiter Fläche eine Einzelprüfung angeboten. Für jede Einzelgröße ist ein eigener Spielbeleg nötig. `EARN SINGLE_WORKING` erfordert einen echten Auftrag und positive bestätigte Auftaufläche genau dieser Größe. Das genügt allein weder als Flottenszene noch als Nachweis beider Größen.

## Getrennte Teilbelege

Die folgenden Einstellungen sind nur für getrennt ausgewiesene Teilbelege bestimmt. Keine davon ersetzt den Standardlauf mit zwei aktiv arbeitenden Größen.

- `--setting YARD_KIND small_pair` wählt zwei kleine Roboter mit eigenen realen Bestellnummern. Sie kosten gemeinsam 3.000 Spielwährung. Beide erhalten je einen vollständigen Auftrag. `EARN TWO_SMALL_WORKING` erfordert zwei unterschiedliche kleine Roboter mit positiver Arbeit im selben Schritt. `composition=small_pair` kennzeichnet die Dorfaufnahmen dazu.
- `--setting YARD_KIND large_park` sucht einen einzelnen Platz für das große Modell und prüft vor der Zahlung die reguläre Aufstellung. Der Preis beträgt 12.000 Spielwährung. `EARN PARKED` verlangt die echte lokale Bedienbarkeit des bezahlten, ruhenden Roboters. Diese Einstellung enthält ausdrücklich keine Auftragsvergabe, Fahrt oder Auftauleistung und ist dafür auch im Schnitt unzulässig.

Die beiden Einstellungen lassen sich wie die Standardroute zunächst mit `--setting YARD_ONLY 1` ohne Zahlung prüfen. Ein fehlgeschlagener Kauf oder eine abgelehnte Route bleibt ein fehlender Nachweis.

[robots.rs](robots.rs) lässt den Spieler über [jobs.rs](jobs.rs) den kleinen und den großen Roboter kaufen. Die Preise stammen aus den jeweiligen echten Profilen. Zusammen kosten sie 13.500 Spielwährung. Erst `EARN INDUSTRY_PAID` bestätigt eine passende neue bezahlte Bestellung und ihre exakte Belastung. `EARN COMMAND` verlangt den tatsächlichen neuen Auftrag oder einen bestätigten Pausenzustand. `EARN ROBOT` liefert die reale Position und die bestätigte neu aufgetaute Fläche des letzten Schritts.

- `EARN BOTH_WORKING` erfordert positive Arbeit beider Größen im selben Spielschritt.
- `EARN VILLAGE_WORK` erfordert neben der gleichzeitigen Arbeit den tatsächlichen Aufenthalt im Dorfradius. `composition=mixed_pair` steht für je eine große und eine kleine Maschine.
- `EARN VILLAGE_WALK` verlangt außerdem einen Standort mehr als zwei Meter vom vorgesehenen Ausgangspunkt der Szene entfernt. Die Bilder müssen den Weg und das Dorf sichtbar zeigen.
- `--setting ROBOT_SHOT work` hält den Spieler am Arbeitsfeld. Ohne diese Einstellung geht er nach einer kurzen Beobachtung in Richtung Dorf.
- `--setting YARD_NEAR 1` ist eine separate Beobachtung für `--setting YARD_KIND small`. Nach der normalen Auswahl und Sortierung der Standorte geht der Spieler auf derselben Achse bis ungefähr 4,4 m vor den Arbeitsmittelpunkt. Er bleibt dort und schaut ohne eigenes Heizen auf die Mitte der ersten Bahn des tatsächlich angenommenen Auftrags. Erst bei positiver Arbeitsbuchung folgt der Blick den Kurven. `EARN NEAR_STAND` kennzeichnet die gewählte Position, `EARN NEAR_LOOK` den ausgerichteten Blick mit nullbasiertem Wegpunktindex. Ein verdecktes Bodenziel kann ohne messbaren Treffer bleiben. Die Blickprotokolle ersetzen weder eine Flächenbuchung noch ein sichtbares Auftauergebnis.

`EARN BLOCK`, fehlende Bewegungsbilder, unlesbare Auftragsbestätigungen oder ausbleibende Auftauung sperren den jeweiligen Beleg. Die Protokolle enthalten keine privaten Speicherpfade oder Einladungscodes.
