# Taukranz – der kuratierte mittlere Waldplanet

**Version 1, Medium, Seed 42, Radius 2.000 m, 24 Dörfer.** Basis `7613b688`, Board-Reservierung `WORLD-MEDIUM-CORE` (`986009f6`). Verbindliche Metadaten: [`assets/world_design/planet_medium.toml`](../../assets/world_design/planet_medium.toml). Kein eigener Generator, keine neuen Save-IDs, kein Raster-/Balancing-Eingriff. Alle Dörfer sind tatsächliche `VillageId` aus `ForestLayout`, alle Koordinaten vollständige normierte `DVec3`-Körperrichtungen. Die zusätzlichen Landmarks sind echte trockene Wegmittelpunkte im zusammenhängenden bestehenden Straßennetz, keine neu erfundenen Wege/Objekte.

## Atmosphärisches Ziel

Taukranz ist eine vollständige kleine Kugel, die man langsam wieder bewohnbar macht. Das warme Heimatdorf Lärchenheim ist der Einstieg: geschwungene Wege aus echter Erde, ursprüngliche Birken/Tannen, echte leichte Mulden und Seen; goldene Fenster, die vertraute Katze und später zurückkehrendes Leben. Beim Weiterreisen wechselt der Charakter natürlich: **Mischwald und Tanneninseln, helle Blumenwiesen, feuchte Ufer, kühlere niedrige Tundra, steiniges Hochland und trockene kupferfarbene Kontrastregionen.** Nicht überall die gleichen Bäume, Häuser oder Farben. Kein künstliches Voxelgebirge. Der sichtbare Winter bleibt der bereits freigegebene opake Schnee mit echter lokaler Schmelzkante. Art Direction und Prozent-Fortschritt werden durch tatsächlich erreichte Dörfer/Regionen lesbar, nicht durch erfundene Fortschrittspunkte oder zweite Währung.

### Tatsächliche Landschaft und Erreichbarkeit

Standalone `rustc -O` auf exakt denselben Produktionsmodulen `terrain.rs`, `biome.rs`, `layout.rs`, `road_proximity_index.rs` und vorhandenen `bevy_math`/`fastnoise_lite` Rlibs, **kein Cargo oder Spielbuild**. Der Probe liest die echten Medium-Terme aus `assets/balancing.toml` (über gepinnten Git-Stand) durch `verify.py` und setzt den exakt entsprechenden ausgewählten `SelectedPlanetRecipe`: size_id=1, Version 1, BIOME_RECIPE_VERSION=1, face_resolution 262144, graph_face_side 56, village_count 24, additional_links 5, vegetation_subdivisions 8, Rest `ForestLayoutSettings::default`, `ForestTerrainSettings::default` wie `PlanetSizeProfile::terrain(42)`. Der tatsächliche Aufruf ist `ForestTerrain::with_selected_recipe` und `ForestLayout::new`; keine Legacy-Ersetzung. Das ist bei dieser Geometrie nicht dasselbe wie zufällig einen historischen Radius-2000-Save zu interpretieren.

- Kugelfläche **50,26548246 km²**, 18.816 grobe Layoutzellen und 1,526 cm maximaler projizierter Frostzellenbreite (aus 4.000/262.144 m; Frost selbst nicht aufgebaut).
- Tatsächlich **24 trockene Dörfer** einschließlich exakt VillageId **353** (`is_homebase=true`). Keine willkürlichen `0..23` IDs. Mittelpunktabstand kleinster tatsächlicher Paarabstand **1.167,96 m**. Der Generator verteilt die Dörfer wirklich um die Kugel, statt sie in der Nähe des Starts zu häufen.
- **939** tatsächliche RoadSegments, **933/933** Graphnodes in der von Homebase erreichbaren Komponente. 825 CountryLane-Segmente = **49,606 km**, 114 Footpath-Segmente = **6,725 km**, insgesamt ~56,331 km zusammenhängender Wegkörper. Maximale tatsächlich vom Layout belegte Steigung 13,24°, Querneigung 17,30°, minimale Straßenerdhöhe +2,86 m. Das ist nachgewiesene trockene, zusammenhängende source-level Erreichbarkeit; keine Garantie für native Fahrzeugkollision, echte Fahrt an Gebäudeschwellen oder für einen Querweg zum See.
- 4.096 gleichflächig verteilte Fibonacci-Sphärenproben: Erdrelief **-8,823 m bis +27,064 m**, 316 Lake (~7,71 %) und 181 Wetland (~4,42 %). Stichprobe, keine exakte Flächensumme und keine Zahl separater Seen. Dominante Palette: Conifer 258 (6,3 %), MixedWood 854 (20,8 %), Meadow 958 (23,4 %), Wetland 510 (12,5 %), Highland 141 (3,4 %), Tundra 830 (20,3 %), Desert 545 (13,3 %). Wasser-/Biomzahlen sind getrennte Klassifikationen, nicht addieren; der gelesene `BiomeMix` bleibt der tatsächliche stetige Übergang, nicht eine harte Gebietsgrenze.
- In jeder Dorfumgebung acht tatsächliche Veg-Zellen abgefragt (90 m Ring; Zelle kann in zwei Richtungen gleich sein, also beispielhafte Rollenanzahl, **kein** exakter Pflanzenbestand). Beispiele: Tannenufer 65 Nadelwaldrollen, Laubwinkel 59 Laubbaumrollen, Fichtenruh 68 Nadelwaldrollen, Sonnenhang 100 Blumenrollen, Mondsilber 86 Tundrarollen, Sandglut 65 Arid-Rollen. Das passt zur Absicht, die vorhandenen Original-Bäume, Gräser und niedrigen Pflanzen gezielt im jeweils passenden Habitat zu nutzen. Der Generator (nicht diese Metadaten) stellt die ökologischen Regeln und Abstände zu Straßen/Water sicher.

### 24 Dörfer – Art-Direction je tatsächlichem Gelände

`Weg-km` ist kürzester Pfad über das echte RoadSegment-Netz von Homebase (Dijkstra mit Segmenten auf Millimeter gerundet), keine Luftlinie und keine Behauptung, dass das Gelände daneben frei ist. Lake-Angabe ist kleinster getroffener Ringradius im begrenzten Suchmuster 30/50/75/100/150/200/300/450 m mit 32 Proben, keine exakte Uferdistanz oder Sichtprüfung. Die exakten Körpervektoren stehen vollständig im TOML und im Witness.

| VillageId | Dorf | tatsächliches dominantes Biom | Erde m | Weg-km | Lake-Probe m | Gestaltung |
|---:|---|---|---:|---:|---:|---|
| 353 | Lärchenheim | MixedWood | 7,02 | 0,00 | 300 | Heimkehr, Katze, angefrorene Birkenwiesen; erstes Taugebiet |
| 5918 | Morgenwiese | Meadow | 15,44 | 6,46 | 300 | helle Wiesenhochlage, Rast |
| 12583 | Tannenufer | Conifer | 10,79 | 3,37 | 150 | Wald und nahes Wasser, ruhige Försteratmosphäre |
| 8389 | Flockensee | Tundra | 5,08 | 10,16 | 75 | offene nördliche Uferlandschaft |
| 3306 | Blütenrain | Meadow | 6,72 | 5,01 | 150 | Wildblumen, Kräutergarten |
| 18555 | Fichtenruh | Conifer | 9,68 | 7,89 | 150 | üppiger feuchter Nadelwald |
| 14536 | Wiesenspitze | Meadow | 10,91 | 11,56 | 150 | abgelegener bestehender Wiesenwegast |
| 10617 | Sternwacht | Tundra | 4,49 | 2,90 | 200 | südlicher Knotenpunkt, vier Weganschlüsse |
| 11820 | Schilfweide | Meadow | 11,58 | 5,39 | 100 | Wiese und tatsächliches feuchtes Umfeld |
| 2212 | Birkenauen | MixedWood | 7,44 | 12,21 | 75 | Birken am See, Rückkehr von Anglern |
| 4234 | Hochkamm | Highland | 17,98 | 6,74 | 300 | höhere Lage, steinige Aussichtsgestaltung |
| 8137 | Eiskiesel | Tundra | 6,73 | 5,25 | 75 | nördlicher Uferraum, niedrige Flora |
| 166 | Himmelsaue | Meadow | 7,85 | 12,79 | 200 | offene Wiese, feuchte Randzone |
| 16940 | Laubwinkel | MixedWood | 8,28 | 2,11 | 200 | üppiger Laubwald, nahe Heimatroute |
| 1684 | Teichwiesen | Meadow | 5,27 | 4,46 | 75 | echtes nahes Gewässer |
| 13625 | Sandglut | Desert | 8,91 | 6,98 | 450 | ockerfarbener trockener Wegast |
| 7368 | Polstern | Tundra | 12,42 | 14,34 | 300 | entfernter nordischer Endpunkt |
| 17368 | Kieselgrat | Highland | 17,41 | 9,29 | 300 | feuchte Hochlandterrasse |
| 4949 | Bernsteinrain | Desert | 14,87 | 6,84 | 200 | kupferfarbener trockener Hang |
| 15530 | Glockenhalde | Meadow | 15,41 | 12,69 | 450 | Wiesen-Endpunkt, alpiner Übergang |
| 1266 | Tauanger | Meadow | 9,64 | 13,54 | 75 | ruhige Wiese über tatsächlichem Gewässer |
| 15831 | Blumenbogen | Meadow | 14,96 | 1,56 | 150 | erste große Blumenetappe nach dem Heimatstart |
| 7170 | Sonnenhang | Meadow | 11,62 | 5,31 | 150 | Blumenhänge zur nördlichen Tundra |
| 10768 | Mondsilber | Tundra | 12,12 | 4,18 | 200 | südliche Tundra, drei Weganschlüsse |

Die nächsten drei Ziele über reale Straßen sind Blumenbogen (1,56 km), Laubwinkel (2,11 km), Sternwacht (2,90 km). Das sind bewusst unterscheidbare Etappen für frühes Laufen und später Fahrzeuge/Automation; die entfernteren Äste bleiben echte Ziele. Nicht alles als lineare Tutorial-Schritte oder künstliche Teleports erzwingen.

### 10 Zwischenziele – echte RoadSegment-Witnesses

Alle Richtungen sind Mittelpunkte der tatsächlichen vorhandenen `RoadId` und gehören zur zusammenhängenden, trocken belegten Komponente. Die nächstgelegene VillageId ist nur Orientierung, keine neue Eigentums-/Fortschrittsbindung. Keine Landmark direkt im Fahrweg mit Collider blockieren. Bank, Laterne, Holzstapel, Wegweiser auf tatsächliche Seitenflächen erst nach vorhandener Supportprüfung. Für das Ufer tatsächlich ein Wasser-Sample in 40 m Abstand, aber kein behaupteter begehbarer Steg oder Kurs zum See.

| Ziel | RoadId | nächstes Dorf (Luftlinie) | tatsächliche Grundlage |
|---|---:|---|---|
| Laubfenster | 73319386727088 | Lärchenheim, 684 m | Mischwald, +11,73 m |
| Wiesenlaterne | 41536628729343 | Blumenbogen, 274 m | Wiese, +11,14 m |
| Fichtengasse | 42112154347086 | Blütenrain, 298 m | Nadelwald, +10,94 m |
| Kammlicht | 71309342032147 | Laubwinkel, 353 m | Hochland, +23,31 m |
| Schimmerufer | 9500467661021 | Birkenauen, 47 m | trockener Weg +6,03 m; Lake-Sample 40 m |
| Riedspiegel | 6640019441217 | Tauanger, 354 m | trockener Weg +6,91 m; Lake-Sample 40 m |
| Goldpfad | 20328080216757 | Bernsteinrain, 618 m | Desert, +11,64 m |
| Sternrast | 31340376366264 | Sonnenhang, 685 m | Tundra, +22,05 m |
| Polsterhöhe | 40235253644567 | Glockenhalde, 143 m | Hochland, +21,76 m |
| Nadelspiegel | 24764781434503 | Morgenwiese, 787 m | trockener Weg +4,55 m; Lake-Sample 40 m |

## Wiederverwendung und echte Umsetzungsgrenzen

Natürliche Dichte, Siedlungs- und Farbpalette bleiben von der bestehenden Welt- und Biome-Authority bestimmt. `global_decor_render.rs` nutzt die bereits freigegebenen 44 Naturfamilien, drei LODs, `E290` `desert/saguaro` und `sandstone_arch`, dazu vorhandene originale Blüten-/Farn-/Moss-/Lichen-/Stein-Varianten. Keine alternativen Felsen-/See-/Natur-Generatoren, keine Platzierung auf Sichtpfaden. Sumpf und Schilf nur dort, wo die echte Feucht-/Wasserökologie freigibt. `forest/claude/villages/haeuser/huette_{ausguck,baecker,fischer,foerster,kraeuter,weber}_lod0.glb` und Details `bank`, `brunnen`, `dorfbogen`, `hochbeet`, `holz lager` (`holzlager`), `laternenmast`, `wegweiser`, `ruderboot`, `steg`, `vogelhaus` sind in unserem tatsächlich verifizierten Standard-Staging vorhanden (mit Frost-Varianten). Beschreibungen sind **kuratierte Aspiration und Ausstattungspräferenz**, nicht Beweis dass eine bestimmte Hütte eingerückt oder ein Boot platziert ist. `place_village` und `WorldSupport` bleiben die einzige produktive Ground-/Building-Owner; die Root-Integration darf Namen/Theme/Marker zuerst read-only in bestehendem Fieldbook/Map anzeigen. Erst später optionale gezielte Props außerhalb des Straßenbetts über existierende Placement-/Prefab-Owner, echte 3D-Ray-/Ground-/Slope-/Frost-/Kollisions-/Uferprüfung, keine Änderungen alter Save-IDs.

Echte Bewohner/Tiere bleiben dem bestehenden Life-Lifecycle vorbehalten, zurückkehrend nur ohne sichtbaren Spawn. Das Design benannt die gewünschten Atmosphären, ersetzt keine Funktionen mit Placeholders und behauptet nicht, dass Tiere, Katzen und Bootsleben an jeder Stelle bereits runtime integriert sind. Cooperative save/KOOP muss dieselbe unveränderliche ausgewählte Profil-/Seed-/Biom-/Layout-Identität führen; alte Welten nie stillschweigend anhand Radius oder Titel überschreiben.

## Ausgeführte Quellenprüfung und Reproduktion

Tatsächliche zwei Durchläufe, Layout-Generierung **10,447 s** (Inventur), **9,765 s** (vollständige Neubestätigung); Source `probe.rs`, `verify.py`, rohe `witness.tsv` im Ordner [`tools/world_design/medium`](../../tools/world_design/medium/). `MEDIUM_DESIGN_OK exact 24/24 villages, 10/10 connected-road landmarks, all unit directions, homebase and lake witnesses`. Validator prüft tatsächliche IDs, Positionen, 1 Homebase, gewählte Seed/Radius/Raster, Konnektivität, Biome der Landmark, nächstes echtes Dorf, Lake-Witness für Seeziele innerhalb 150 m der Lakeside-Dorfringe. `rustfmt --edition 2024 --emit stdout --config skip_children=true` parse grün; TOML validiert. Ein real vorhandenes Witness erneut mit korrigiertem Spaltenparser geprüft, ohne zusätzliche Layoutberechnung.

Beispiel auf Windows mit vorhandenen exakt zu diesem Rust-Toolchain-Build passenden Rlibs (bei anderem Rechner passende lokale Pfade einsetzen, nicht blind einen weiteren Buildcache installieren):

```powershell
$deps = 'E:\lunar-cleaner-cache\target-run\debug\deps'
$math = (Get-ChildItem $deps -Filter libbevy_math*.rlib | Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName
$noise = (Get-ChildItem $deps -Filter libfastnoise_lite*.rlib | Select-Object -First 1).FullName
$tmp = Join-Path $env:TEMP ('medium-' + [guid]::NewGuid().ToString('N') + '.exe')
rustc --edition 2024 -O -Awarnings tools/world_design/medium/probe.rs --extern "bevy_math=$math" --extern "fastnoise_lite=$noise" -L "dependency=$deps" -o $tmp
if ($LASTEXITCODE -eq 0) { python -B tools/world_design/medium/verify.py --probe $tmp }
Remove-Item -LiteralPath $tmp
```

Schnelle reine Nachprüfung des gespeicherten **tatsächlich erzeugten** Witness: `python -B tools/world_design/medium/verify.py --witness tools/world_design/medium/witness.tsv`; bewusst kein neuer native Lauf.

## Offene produktive Abnahme (nicht mit echter Weltprobe verwechseln)

Root integriert gemeinsamen versionierten Loader/Seed/Settings-Abgleich. Neue Welten auf Medium genau identisch, alte Welten unverändert lassen. Normale tatsächliche Homebase-Planplatzierung/Asset-Anbindung (frühere E289-Gate), Boot/Ufer und Gebäude-/Türkollision, echter vollständiger Frostzustand pro Objekt/Vegetation, performante native Vorstellung bei möglichst gleicher Grafikqualität, Bäume/Wege/Dörfer in echter Bildprobe, zwei echte Koopansichten, Wechsel der Regionen und Save/Rejoin prüfen. Keine zusätzlichen weltweiten Assetkopien, kein Vorladen aller 24 Dörfer: vorhandene Stream-/LOD-/Culling-Verträge nutzen. Diese Out-of-scope Gates sind offen; das reale Terrain-/Layout- und Metadaten-Design ist verifiziert.
