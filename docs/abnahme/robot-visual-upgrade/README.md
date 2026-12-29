# Die beiden Arbeitsroboter auf dem Waldplaneten

**Modellprüfung vom 29.12.2026** · [Quellmodelle und Gelenkvertrag](../../../art/robot-visual-upgrade/README.md) · [Übergabe an Lasses Dot](../../koordination/robot-visual-upgrade.md)

![Derselbe Blick auf das bisherige und das neue Modell, oben klein und unten groß](vorher-nachher.jpg)

[Arbeitsprobe, 14 s](arbeitsprobe.mp4) · [Schneefahrt mit V7-Kettenauflage, 6 s](v7-schneefahrt.mp4) · [Radiale Variante, 6 s](schneefahrt.mp4) · [Rundfahrt und Stufenwechsel, 12 s](sichtpruefung.mp4)

[Nahansichten](heizkoepfe.jpg) · [Größenvergleich](groessenvergleich.jpg) · [Aus Spielerhöhe und von hinten](spielansicht.jpg) · [Gelenkgrenzen](anschlaege.jpg) · [Geländekontakt](boden.jpg)

## Was sich am Modell geändert hat

Die früheren Spielmodelle hatten denselben grauen Kastenaufbau, starre Frontdüsen und sichtbare Zwischenräume an Leitungen und Aufhängung. Die Ketten endeten auf ebenem Grund 13 bzw. 39 mm über dem Modellursprung. Ich habe vor dem Umbau beide Originale in Blender betrachtet und die Front und den Heizkopf als Ausgangszustand aufgenommen. Für das Vergleichsbild oben habe ich die unveränderten Originaldateien und die neuen Exporte noch einmal in derselben Bevy-Szene geladen. Bei allen [16 Bildpaaren](kameras.csv) stimmen Kameraposition, Rotation, Zeitpunkt und Modellursprung überein.

Der Kleine trägt eine rote Schale mit einer blattförmigen Klappe, seitlich eine Tasche und eine kleine Flasche. Sein einzelner kupferner Brenner liegt in einer cremefarbenen Gabel. Beim Großen bilden der querliegende Speicher und die zwei Zuleitungen den Rücken. Auf dem breiten Träger sitzen drei getrennt gelagerte Wärmetauscher. Das [gemeinsame Bild](groessenvergleich.jpg) zeigt die echten Größen nebeneinander. In den Vergleichstafeln ist die Kamera pro Maschinentyp auf eine ähnlich große Darstellung eingestellt.

![Heizkörper und ihre Lager im Detail](heizkoepfe.jpg)

Der Drehkranz trägt die Gabel. Die seitlichen Zapfen führen den Heizeinsatz. Der mitdrehende Schlauch mündet außen am Lager, die Leitung aus der Wanne am Verteiler. So bleibt der Schlauch beim Nicken geschlossen. Vorbild der Gabel war die [Maßzeichnung des Francis L300](https://francis.co.uk/wp-content/uploads/2018/11/L300.pdf). Die ruhigen Farbflächen und runden Kanten orientieren sich an [Garden of the Sea](https://store.steampowered.com/app/2887410/Garden_of_the_Sea/). Alle neuen Formen und Texturen sind eigene Arbeiten.

## Bewegung und Hitze

Die Nahaufnahme zeigt zuerst den Kleinen und ab Sekunde 7 den Großen. Beide fahren an, richten den Kopf aus, arbeiten, schalten ab und rollen aus. Die Aufnahme läuft mit 24 Bildern/s und hat keine Tonspur. Bevy lädt die Spiel-GLBs und bewegt dieselben lokalen Gelenke, die im Hof verwendet werden. Die Kurve und die Freigabezeitpunkte sind kontrollierte Eingabesignale der Modellprobe. Diese Probe erzeugt weder eine Schmelzbuchung noch ein Guthaben.

- Bevy prüfte 77 sichtbare Strahlen beim kleinen und 230 beim großen Roboter. Der Abstand vom tatsächlichen Strahlursprung zu `HeatOutlet` war jeweils null. Die Winkelabweichung zur lokalen Mündungsachse −Z blieb unter 5,97 × 10⁻⁸ rad. Auf dem ebenen Prüfboden lag das geometrische Strahlende höchstens 0,00018 mm neben der Ebene.
- Bei 306 der 307 Messungen war der Strahl direkt breit genug für die Farbprüfung. Bei allen 306 wurden auf der projizierten Achse mindestens zwei warme Bildpunkte gefunden. Die [Zündung der mittleren Düse](zuendung.png) in Bild 49 des Großen habe ich zusätzlich bei 3.840 × 2.160 geprüft. Dort lagen die Rotwerte der drei Messpunkte um 93, 87 und 72 über den jeweiligen Blauwerten. Der verlinkte Ausschnitt hat die Originalauflösung.
- Die editierbaren Blender-Zeitleisten wurden nach dem Speichern erneut geöffnet und die U-Koordinaten beider Kettentexturen geprüft. Gegen jeweils 168 Bevy-Posen an 12 bzw. 16 bewegten Knoten betrug die größte Komponentenabweichung 7,16 × 10⁻⁷ bzw. 1,55 × 10⁻⁶. Die Blender-Kamera hält in jedem Bild über 8 % Abstand zum nächsten Bildrand. Das Luftvolumen und die dynamischen Betriebsanzeigen erzeugt Bevy.

![Voll eingeschwenkte Köpfe an beiden Neigegrenzen, oben der kleine und unten der große Roboter](anschlaege.jpg)

## Konstruktion, Materialien und Detailstufen

Die [geometrische Prüfung](../../../art/robot-visual-upgrade/qa/README.md) lief auf den sechs fertigen Exporten. Der [Messbericht](../../../art/robot-visual-upgrade/qa/report.json) enthält ihre SHA-256-Werte und die Ergebnisse je Detailstufe. Geprüft wurden je Heizkopf 108 kombinierte Dreh- und Neigestellungen, dazu Federwege und Raddrehungen. Alle alten Funktionsanker behalten ihre neutralen Positionen. Die Bewegungsgrenzen sind im [Gelenkvertrag](../../../art/robot-visual-upgrade/README.md#koordinaten-und-vertrag) beschrieben.

| Messung | Kleiner Roboter | Großer Roboter |
| --- | ---: | ---: |
| Bisherige Funktionsanker je Stufe | 17 | 21 |
| Schwenkbereich je Kopf | ±30° | ±16° |
| Neigung je Kopf | −75° bis +9° | −75° bis +9° |
| Kleinster Bodenabstand des Kopfes auf ebener Fläche | 66,39 mm | 195,31 mm |
| Kleinster Abstand zwischen benachbarten Gelenkgruppen | ein Kopf | 43,77 mm |
| Dreiecke nah / mittel / fern | 40.784 / 18.416 / 10.012 | 65.976 / 29.352 / 15.476 |
| Bevy-Meshes nah / mittel / fern | 44 / 44 / 42 | 56 / 56 / 55 |
| Kleinste Silhouettenübereinstimmung mit LOD0 | 98,62 % | 98,71 % |

![Die drei Detailstufen bei jeweils gleicher Kamera und Gelenkstellung](detailstufen.jpg)

Die Stufentafel erzwingt jeweils eine einzelne Stufe. Die [Kamerafahrt](sichtpruefung.mp4) zeigt zuerst beide Modelle im Streiflicht und ab Sekunde 7 die echten Bevy-Überblendungen. Nahe und mittlere Stufe gehen beim Kleinen zwischen 5 und 7 m ineinander über, mittlere und ferne zwischen 12 und 15 m. Beim Großen sind es 10 bis 14 und 24 bis 30 m. In jeweils 120 Einzelbildern waren alle drei Einzelstufen und beide Überlappungen vertreten. Alle Stufen haben denselben Gelenkzustand und teilen sich pro Roboter die bewegte Bandtextur. Die Auslässe tragen pro Kopf genau ein Heißluftvolumen mit Kern und Saum.

- Der Profil-Export ist über zwei Läufe bytegleich. Die elf Selbsttests des Geometrieprüfers bestanden. Keine offenen Nähte, doppelten Dreiecke, unverbundenen Gruppen oder Kollisionen außerhalb der konstruierten Aufnahmen in den geprüften Stellungen.
- Der Khronos glTF Validator `2.0.0-dev.3.10` meldete bei allen sechs Dateien null Fehler und null Warnungen. Hinweise zu leeren Markern und UVs oder Tangenten auf einfarbigen Materialien entsprechen dem Bearbeitungsvertrag.
- Beim Betrachten der Vorder- und Rückseiten, der Zapfen, der Bandkanten und der langsamen Übergänge habe ich keine springenden Bauteile, offenen Leitungen oder flimmernden Oberflächen gesehen. Das ist meine Sichtprüfung. Sie bezieht sich auf die dokumentierten Kameras und Geländestellen.

![Kamera auf 1,70 m und Blick auf die Rückseite beider Maschinen](spielansicht.jpg)

## Auflage auf dem Waldplaneten

![Dieselbe Schräge mit radialer und mit angepasster Kettenlage](boden.jpg)

Die ursprüngliche radiale Pose stellte auf einer Waldschräge ein Kettenende in die Luft und drückte das andere in den Schnee. Die Darstellung liest deshalb die veröffentlichten Erd- und Schneemaschen an [allen sechs Radankern](bodenanker.csv). Die starre Auflage sucht eine Ebene mit Kontakt auf beiden Seiten. Nur die drei Modellinstanzen kippen zusammen. Der bezahlte Weltanker, die Wegprüfung und die Abrechnung bleiben unverändert.

| Ort, Seed 42 und Radius 2.000 m | Entfernung vom Hof | Größte absolute Abweichung vorher | Nachher |
| --- | ---: | ---: | ---: |
| Klein am Hof | 36,36 m | 11,63 mm | 0,44 mm |
| Groß am Hof | 34,71 m | 14,72 mm | 15,74 mm |
| Klein am Waldhang | 2.890,36 m | 26,33 mm | 1,82 mm |
| Groß am Waldhang | 3.200,14 m | 46,49 mm | 1,95 mm |

An der Bodenmulde beim großen Roboter liegen zwei diagonal gegenüberliegende Auflagen auf. Vorher drang ein Anker fast 9 mm ein. Nach der Korrektur überspannt das starre Band an einer Messstelle 15,74 mm freie Höhe. Die Waldhänge prüfen die Darstellung fern vom Start. Die reguläre Arbeitsfläche ist weiterhin auf den vorgesehenen Hof begrenzt.

## Vom Arbeitsauftrag bis zum sichtbaren Strahl

![Wärmestrahlen und Halteposition auf der nativen Schneeoberfläche](schneefahrt.jpg)

Die [Schneefahrt](schneefahrt.mp4) zeigt je drei Sekunden im nativen Bevy-Renderer. [Messwerte aller 144 Bilder](schneefahrt.csv) stehen in derselben Reihenfolge daneben. Im GPU-Test kauft die originale `GlobalAutomation` jeweils einen Roboter. Die Kaufbestätigung, die Wegfreigabe auf trockenem Grund und die Versorgung sind Testeingaben. `advance_with_contact` benutzt den bisherigen `Effect`, `first_ground_contact`, `dispatch_once` und `FrostSurface::apply_budgeted_disc`. Die sichtbaren Flächen entstehen aus denselben Änderungen. Im Clip des Kleinen wird der grüne Grund sichtbar. Beim Großen bleibt an dieser Stelle eine helle Oberfläche über der bearbeiteten Fläche zu sehen.

- Jeder Lauf beginnt am Hof rund 36,36 m von der Basis entfernt. Nach 48 Bildern löst `pause` den Halt aus. Die folgenden 24 Bilder zeigen jeweils null neue Fläche und null aktive Strahlen.
- Ein Strahl wird nur bei sichtbarer Fahrt mit Status `Working` und positivem `last_confirmed_m2` freigegeben. Während der Kopf noch fast waagerecht steht, bleibt das Luftvolumen aus. Die Zuleitungen bleiben mechanisch verbunden. In bereits bearbeiteten Zellen erlischt der Strahl sofort. Das Gelenk hält seine Neigung höchstens bis zum Vorbeifahren des hinteren Kettenendes. Sichtbar sind einzelne Heizimpulse. Die Fläche in der Tabelle ist die Summe der Bestätigungen, keine Messung der sichtbaren grünen Fläche.
- `RobotPresentation::sync` übernimmt den bezahlten Stand. Die letzte Ausrichtung erfolgt nach der Veröffentlichung des aktuellen Schnees im `PostUpdate` vor den Bevy-Transformationen. Der normalisierte Mündungsvektor bestimmt dabei die Richtung. Der erste sichtbare Treffer bestimmt die Länge. Eine unabhängige Prüfung der veröffentlichten Dreiecke mit `rendered_ray_distance` kontrolliert jedes Strahlende aus der endgültigen Welttransformation.

| Fahrt über zwei Sekunden | Kleine Maschine | Große Maschine |
| --- | ---: | ---: |
| Zurückgelegter Weg | 4 m | 8 m |
| Neu bestätigte Fläche | 0,749998 m² | 7,499997 m² |
| Bilder mit Bestätigung | 9 | 15 |
| Bilder mit aktivem Strahl | 8 | 13 |
| Geprüfte Strahlen | 8 | 39 |
| Abweichung zum ersten sichtbaren Treffer, höchstens | 0,00046 mm | 0,00065 mm |

Der radial tiefste Scheitelpunkt des bewegten Heizkörpers blieb in den 72 Bildern des kleinen Roboters mindestens 65,95 mm und bei den drei Köpfen des großen mindestens 203,78 mm über dem unmittelbar darunter sichtbaren Boden. Das ist je Kopf eine punktuelle Messung in jedem Bild. Für die gesamte Baugruppe gelten auf ebenem Grund die geometrischen Messungen weiter oben. `active_jets` zählt eingeschaltete Strahlen nach der Bevy-Sichtbarkeitsvererbung. Der zusätzliche Farbtest wurde in der 14-Sekunden-Arbeitsprobe durchgeführt.

Die Prüfung ist lokal, mit echten GLB-Instanzen, Licht, Erd- und Schneemaschen, ohne Benutzeroberfläche, Spieler, echtes Konto oder Netz. Die Architektur des Spielstands, die Solo-Beschränkung beim Kauf und die Abrechnung bleiben unverändert.

Bei `ROBOT_ROUTE=innen` liefen beide Maschinen drei Sekunden ohne Unterbrechung auf einem separaten Weg in Chunk 354. Der Kleine erreichte 6 m und 2,083328 m², der Große 12 m und 10,999996 m². Die [Messreihe](durchfahrt.csv) enthält die Bodenabstände und den Fehler je aktiver Strahlachse. Der Test wählt einen Abschnitt auf dem Gelände und gibt den Arbeitsauftrag direkt frei. Das belegt die Darstellung in Fahrt. Die Freigabe mit allen Gebäuden und Sperrzonen des Spielerhofs bleibt beim regulären Spieltest.

### Offener Befund an der Chunkgrenze

Bei `ROBOT_ROUTE=strecke` fährt der kleine Roboter drei Sekunden ohne Halt und erreicht rund 6 m und 1,249996 m². Beim großen Roboter meldet `build_snow_candidate` nach Bild 55 den Verlust einer bereits verfeinerten Schneefläche. Zuletzt vollständig veröffentlicht waren 9,33 m ab Kaufanker und 8,499996 m². Der Abbruch kommt beim nächsten Schritt um 9,5 m. Er tritt auch bei gemeinsam veröffentlichten Erd- und Schneemaschen auf.

Die entgegengesetzte `gegenfahrt` des Großen endet nach Bild 15 bei 2,67 m und 2,499999 m². Bei rund 2,83 m fehlt Dreieck 2033 in `ChunkId(354)`. Die übrigen Dreiecke 2034 bis 2036 bleiben erhalten, zwei sind zurückgestellt. Beide Abbrüche sind auf `cf5e022d` reproduzierbar. Die [Aufzeichnungen der drei Grenzfahrten](grenzfahrten.csv) enden jeweils am letzten vollständig geprüften Bild. Fünf der sieben GPU-Fahrten bestanden. Die zwei Fehler betreffen die Veröffentlichung der Schneekontur und verhindern eine uneingeschränkte Freigabe.

Eine zusätzliche Diagnosekopie auf dem früheren Stand `aa011211` mit Protokollausgaben an den vorhandenen Fehlerzweigen meldete `RefinementError::NeedRefinedNeighbor` für Dreieck 1873 von `ChunkId(409)`. An der geschützten Kante 0 liegen die Endwerte bei 255 und 255. Am Rasterpunkt `(228353.0, 84260.57142857142)` stehen `depth = 255` und `displayed_depth = 254.99999317413386` gegenüber. Die Differenz übersteigt die im Renderer geprüften 10⁻⁶. Zu diesem Zeitpunkt sind noch 65.536 Prüfzellen verfügbar. Der Kandidat enthält nur 1874 bis 1876. Die separate Meldung `WorkLimit` für Dreiecke in Chunk 410 gehört zu früheren Schritten des Laufs.

Lasses Dot kann den Übergang in `src/forest_planet/global_frost_render.rs` bei `refined_vertex` und in `examples/forest_planet_global_play.rs` bei `build_snow_candidate` gemeinsam mit der Zuständigkeit für den Schneerenderer nachprüfen. Die Schutzprüfung bleibt aktiv. Schneekontur und Toleranz bleiben bei ihrem ursprünglichen Eigentümer.

## Build und Prüfstand des Modell-Branches

Der Lieferstand für die ausführbare Prüfung ist `cf5e022dd7a35c7adf9db5170b39626b7941cd0e`. Er enthält den offiziellen Compilerstand `62dc7712f3357360045c0b42d8bdfaeae8d40164`. Die Prüfungen liefen unter Windows, die Bevy-Aufnahmen über Vulkan auf einer GeForce RTX 2070 SUPER. Die Videos sind Einzelbildfolgen mit 24 Bildern/s. Sie sind stumm und ergeben keine Leistungsmessung. Die ursprünglichen Tonspuren und der Audiomix sind unverändert.

| Prüfung | Ergebnis |
| --- | --- |
| `robot_visual_review` | 110 bestanden, die gesonderte UFO-Flächenprüfung blieb E250 vorbehalten |
| `forest_global_automation_cpu` | 45 bestanden, dieselbe separate UFO-Prüfung blieb E250 vorbehalten |
| `forest_planet_global_play native_robots::` | 20 bestanden. Die GPU-Prüfung mit Halt lief zusätzlich für beide Modelle. |
| GLB und Blender | 6/6 importiert, 11/11 Geometrie-Selbsttests, 2/2 Blender-Dateien mit gepackten Texturen erneut geöffnet und in Cycles gerendert |
| Paket mit Fieldbook, Wetter und HD-Bäumen | 767 Dateien, 461 GLBs unabhängig auf alle externen Referenzen geprüft, 20 unveränderte Originalbindungen, 6/6 Roboter-Prüfsummen identisch |
| Industrieprofil mit Fieldbook und Wetter | 752 Dateien, verifiziert |
| Start mit Industrie und Speicher | Fenster erzeugt, nach 25,2 s kontrolliert geschlossen, Exit 0, kein Spielstand angelegt |
| Start mit HD-Hof, Station und Industrie | Exit 101 vor dem Fenster. `NormalHomebasePlan::place` findet keinen zusammenhängenden trockenen Hof. |

Beim HD-Start meldet `examples/forest_planet_global_play.rs` in Zeile 1421 den Fehler `no fully verified normal Homebase + dry coherent side-wing yard on frozen seed`. Das geschieht vor dem Aufbau der Roboterszene. Die Auswahl der Welt und die Platzierungsregeln sind unverändert. Im Industrieprofil wurde das Entwicklungsfenster gestartet und regulär geschlossen. Beide Starts verwendeten ein eigenes leeres Arbeitsverzeichnis mit separatem Solo-Pfad.

### Grenzen der Prüfung

Die Spielprüfung verwendet den Branch mit den offiziellen Korrekturen von `8db3ff13` und `dcc740c4`. Die zwischenzeitlich benötigten Typanpassungen einer separaten Prüfkopie entfallen. Die Bildvergleiche, Rundfahrt und Gelenkaufnahmen stammen aus der separaten Bevy-Modellprobe. Die Schneefahrt verwendet die native Erzeugung und Veröffentlichung der Schneefläche. Der Prüfaufbau enthält keine Stationsbauten oder Spielerkonten.

Kauf über das Menü, Abbau von Vorräten, Laden eines echten Speicherstands und Koop sind offen. Geprüft wurde der Wiedereintritt in den sichtbaren Bereich inklusive unveränderter Roboter-ID, derselben drei GLB-Wurzeln, der Kontaktrollen und des Abschaltens bei ausbleibendem Fortschritt. Die [V7-Prüfung](#integration-der-v7-kettenauflage) ergänzt die ursprüngliche Modellabnahme.

**Playtest-Feedback ausstehend.** Ticketstatus und E250-Freigabe bleiben unverändert.

## Integration der V7-Kettenauflage

[Beide Fahrten mit der V7-Auflage, 6 s](v7-schneefahrt.mp4) · [Messwerte der 144 Bilder](v7-schneefahrt.csv)

Der Integrationscommit `31b82a876f8f46f7ef58a2a0c3b8e2bc0b322ce4` verbindet die Modelle mit der aktuell ausgewählten Kettenauflage aus `480c0922`. Die erweiterte GPU-Prüfung in `5622f588d9652b2ee6f90789f60b0db7af46e554` verwendet das verifizierte HD-Paket dieses Integrationscommits. Sie bindet vor dem ersten Zugriff denselben kanonischen Asset-Pfad wie das Spiel. Der Kauf und die Freigabe der Bewegung bleiben kontrollierte Testeingaben. Die Kettengeometrie, die Neigung und die Schmelzbuchungen kommen aus dem Spiel. Die Probe setzt keine erfolgreiche Erzeugung des vollständigen Stationshofs voraus.

| Messwert mit `ROBOT_CAPTURE_SUPPORT=tracks` | Kleiner Roboter | Großer Roboter |
| --- | ---: | ---: |
| Strecke vor dem Halt | 4 m | 8 m |
| Neu bestätigte Fläche | 1,333330 m² | 7,499997 m² |
| Aktive Strahlen über alle Bilder | 15 | 39 |
| Größte gemessene Abweichung zum sichtbaren Treffer | 0,00065 mm | 0,00068 mm |
| Kleinster gemessener Abstand des tiefsten Brennerpunkts | 67,59 mm | 213,23 mm |
| Bilder nach Halt ohne Strahl und Buchung | 24 | 24 |

Die V7-Auflage wird einmal an der bezahlten Wurzel angewendet. Alle drei lokalen Wurzeln bleiben in Neutralstellung. Beim kleinen Roboter ergibt die geänderte Lage des ursprünglichen `Effect`-Punkts eine andere bestätigte Fläche als bei radialer Ausrichtung. Die Schmelzberechnung selbst bleibt unverändert. Die beiden wiederholten radialen Fahrten stimmten in allen Messspalten und allen 144 Bildern mit den ursprünglichen Zahlen überein.

Der Test `selected_tracks_seat_both_rigs_once_and_revoke_pending_visuals` prüft beide Maschinen gleichzeitig auf geneigtem Boden. Eine Änderung am privaten Kettenmaterial lässt die Quelle gültig. Nach einer Änderungsmeldung an einem gebundenen Originalmesh verwerfen beide Roboter ausstehende Darstellungsaufträge. Die sechs Wurzeln und alle Heizstrahlen sind anschließend ausgeblendet. Die bezahlten Daten bleiben erhalten.

Die drei Testaufrufe lieferten bei der Integration 111, 46 und 21 bestandene Tests. Der Spielbuild startete das Industrieprofil und schloss es nach 25,2 Sekunden mit Exit 0. Das HD-Stationsprofil endet weiterhin vor dem Fenster bei `NormalHomebasePlan::place`, auf `31b82a87` in `examples/forest_planet_global_play.rs` Zeile 1515.

Die Paketprüfungen für `fieldbook` und `normal-station-hd-tracks` bestätigten 754 und 769 Dateien. In beiden Paketen wurden 19 Industrieoriginale, sechs Roboter-GLBs und zwei Versorgungsgeräusche mit den Quelldateien verglichen. Das probeweise Weglassen jedes einzelnen der 27 Einträge führte in beiden Manifesten zur Ablehnung. Das HD-Profil bestätigte zusätzlich die 20 Originalbindungen der Station und Flotte und die beiden für die Kettenauflage verbindlichen GLBs.

## Prüfung wiederholen

Die Aufrufe verwenden die Projektwurzel und neue, leere Ausgabeordner. Die Aufnahmeprogramme schreiben nur in die angegebenen Verzeichnisse. Die [Quellanleitung](../../../art/robot-visual-upgrade/README.md#erzeugen-und-prüfen) beschreibt die sechs GLB-Exporte und die Blender-Prüfungen.

```powershell
cargo test --locked --example robot_visual_review
cargo test --locked --example forest_global_automation_cpu
cargo test --locked --example forest_planet_global_play native_robots:: -- --nocapture

foreach ($bauart in "klein","gross") {
    foreach ($ansicht in "vorher","nachher","arbeit","umlauf","distanz","lod","anschlag","planet") {
        cargo run --locked --example robot_visual_review -- $bauart $ansicht "target/bilder-$bauart-$ansicht" 1920
    }
}
cargo run --locked --example robot_visual_review -- gross duo target/bilder-duo 1920
```

`shots.csv` dokumentiert Kamera und Ursprung. Die Arbeitsprobe legt zusätzlich `poses.csv` und `jets.csv` an. `lod.csv` erfasst die pro Kamera sichtbaren Mesh-Kandidaten für jede Stufe. `planet.csv` enthält die Auflagewerte pro Radanker. Ein vorhandener Ordner mit Aufnahmen wird nicht überschrieben.

Für den Test mit echten Schneemaschen und bestätigten Flächen das Spielpaket aus einem festgeschriebenen Stand anlegen. Diese Prüfung öffnet kein Fenster und verwendet keine privaten Spielstände.

```powershell
$stand = git rev-parse HEAD
$paket = Join-Path (Get-Location) "target/robot-hd"
python -B tools/forest_fleet_assets.py --rev $stand --fieldbook --weather --owner-trees --out $paket
python -B tools/forest_fleet_assets.py --rev $stand --fieldbook --weather --owner-trees --out $paket --verify-only
$env:FOREST_ASSET_ROOT = $paket
$env:ROBOT_ROUTE = "halt"
$env:ROBOT_CAPTURE_WIDTH = "1280"
foreach ($bauart in "klein","gross") {
    $env:ROBOT_KIND = $bauart
    $env:ROBOT_CAPTURE = Join-Path (Get-Location) "target/schneefahrt-$bauart"
    cargo test --locked --example forest_planet_global_play native_capture::native_snow_run -- --ignored --nocapture
}
```

Für die Aufnahmen mit der gemessenen V7-Auflage zusätzlich `$env:ROBOT_CAPTURE_SUPPORT = "tracks"` setzen. Ohne diesen Wert oder mit `"radial"` läuft die radiale Variante. Bei beiden Varianten für jeden Lauf ein neues Ausgabeverzeichnis wählen. Die HD-Paketprüfung verwendet den zuvor angelegten Ordner.

```powershell
python -B tools/forest_candidate_assets.py --repo . --source-commit $stand --manifest "$paket/forest/asset-manifest.json" --owner-trees --release-contract normal-station-hd-tracks
```

Für die ununterbrochene Fahrt `ROBOT_ROUTE` auf `strecke` setzen. Bei `gegenfahrt` beginnt der Lauf am selben Punkt in entgegengesetzter Richtung. `innen` verwendet den getrennten Abschnitt innerhalb von Chunk 354. Für jeden Lauf `ROBOT_KIND` wählen und für `ROBOT_CAPTURE` einen neuen Ordner angeben. Anschließend den einzelnen `cargo test`-Aufruf wiederholen. Die Aufzeichnung prüft jede aktive Strahlachse gegen die veröffentlichten Dreiecke und bricht bei einem Fehler der Schneefläche ab.

### Beide Spielstarts reproduzieren

Das Spiel mit `cargo build --locked --example forest_planet_global_play` bauen. Das Industriepaket wie oben mit `--fieldbook --weather` in einem zweiten Verzeichnis erzeugen und prüfen. Für HD zusätzlich `--owner-trees` verwenden. In einer frischen Shell ohne weitere `FOREST_`-Vorgaben das passende absolute Paket als `FOREST_ASSET_ROOT` und folgende Schalter jeweils auf `1` setzen.

| Profil | Schalter | Privater, zuvor nicht vorhandener Solo-Pfad |
| --- | --- | --- |
| Industrie | `FOREST_FIELDBOOK`, `FOREST_FIELDBOOK_EXTENDED`, `FOREST_FIELDBOOK_INDUSTRY`, `FOREST_FIELDBOOK_STORAGE_POWER` | `FOREST_BOOK_STORAGE_SOLO_SLOT` |
| HD mit Station | dieselben vier sowie `FOREST_FIELDBOOK_NORMAL_WORLD`, `FOREST_OWNER_TREE_BANK`, `FOREST_FIELDBOOK_NORMAL_STATION` und `FOREST_FIELDBOOK_NORMAL_STATION_INDUSTRY` | `FOREST_BOOK_COMBINED_STATION_SOLO_SLOT` |

Jeweils nur den angegebenen Slot auf einen Pfad mit Endung `.forest-globe-checkpoint` setzen. `target/debug/examples/forest_planet_global_play.exe` über seinen absoluten Pfad aus einem neuen Arbeitsordner starten. Bei erfolgreichem Fensterstart das Fenster nach rund 25 Sekunden ohne Auswahl eines Spielstands schließen.
