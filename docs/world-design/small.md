# Funkeltau — kuratierte kleine Kugelwelt (WORLD-SMALL-CORE)

**Quelle:** Stand `7613b688`, tatsächlicher `PlanetSizeProfiles::from_toml` des Balancing-Profils, `PlanetSize::Small`, `profile.terrain(42)`, `ForestLayout::new(&terrain, profile.layout_settings())`. `assets/world_design/planet_small.toml` benennt die sechs originalen `VillageId`s und echte Landmarken. Diese Daten sind **beschreibende, versionierte Weltgestaltung**, kein alternatives Höhenfeld, kein neues Spawn-/Settlement-System. Auflösung, Seed, Wege, Frost-/Terrainwerte und Layoutidentität unverändert. Verknüpfung über bestehenden Loader/Resolver durch den Hauptagenten, ausschließlich neue Welten; alte Spielstände/Netzprofile bleiben unangetastet.

## Wahl und körperliche Plausibilität

Zwei absichtlich begrenzte Seed-Proben, nicht 1000 Seeds brute-forcen: vorhandener Seed42 und Seed2027 als Neujahrs-Kandidat. Beide erzeugen sechs trockene, durch echte Straßen verbundene Anker. Seed42 ist kuratiert: Gesamtnetz 11,103 km statt 12,553 km bei 2027, maximale Home→Village-Distanz entlang Straße 3,282 km statt 6,814 km, und 8,69% statt 4,93% Lake in 2.048 gleichflächig verteilten Proben. Der Home-Anker Seed42 ist **kein reiner Wald-Biome**: Gewichte 62,5% Desert, 25,5% Meadow, 7,2% Highland, 4,8% MixedWood. Vorhandene wirkliche Vegetationsanker im 180-m-Umkreis zeigen trotzdem 47 Conifer, 118 Broadleaf, 84 Birch, 189 FlowerMeadow, 72 ShorePlant, neben 194 Arid. Art-Direction nutzt diese Übergangslandschaft, nicht eine falsche überall grüne Textur. Seed2027 Home ist Tundra; Verbindung zum See/ersten Weiler stärker getrennt. Daher Seed42 und bestehende bekannte Quelle behalten.

Kugel R=1000 m, Durchmesser 2000 m, 12.566.370,614 m² bzw. **12,566 km²**, physischer Umfang ca. 6,283 km. Face-Auflösung 131.072, grobes Layout 4.704 Zellen (6 × 28²), sechs Dörfer, zwei zusätzliche Links angefordert; tatsächliche Route 182 Segmente auf 180 Knoten (142 Landstraßen, 40 Fußpfade), 11.103,28 m Gesamtlänge. Schleifenüberschuss Kanten−Knoten+1 = 3; Dijkstra auf den tatsächlichen Segmentenden erreicht jedes Dorf. Maximal gemessene Steigung entlang Straßen 12,408°, Querneigung 16,715°, niedrigstes beprobtes Straßen-Bodenniveau +2,953 m. Kein Abkürzen durch See/Wasser, alle Dörfer bei tatsächlichen Center-Proben Dry. Alle Clearing-Radien bleiben 24 m. Alle Siedlungsgrenzen des originalen Layouts sind konservativ und streng; zusätzliche Gebäude/Objekt-Kollisionen nicht durch reine Geländeprobe bewiesen.

2.048 gleichflächig auf der Kugel verteilte Stichproben, **keine lückenlose Flächenintegration**: Dry 1767 (86,28%), Lake 178 (8,69%), Wetland 103 (5,03%). Dominante Biome Conifer 142, MixedWood 287, Meadow 487, Wetland 278, Highland 65, Tundra 428, Desert 361. Beprobte Erdhöhen -9,250 bis +24,538 m; lokale Radarproben am Nordlicht +26,390 m. Keine echten Alpen oder Gebirge von kilometerhohen Fantasiewerten. Dünne sichtbare Schneedecke, gerundete Hügel, tieferliegende Seen und Feuchtstellen, vorhandene glatte Kugelgeometrie; normales FPS-/LOD-/Streaming-System unverändert.

## Dörfer (alle echten IDs und originalen Positionen)

| Reihenfolge | ID | Name | Biome am Zentrum | Höhe m | Home→Dorf Straßenlänge m | max. Clearing-Slope / Relief | Road Degree |
| --- | ---: | --- | --- | ---: | ---: | --- | ---: |
| 0 | 121 | Sonnenquell | Desert/Übergang | 14,710 | 0 | 10,324° / 1,480 m | 3 |
| 1 | 660 | Birkenhain | MixedWood | 7,861 | 1.407,6 | 9,111° / 3,363 m | 2 |
| 2 | 1950 | Nordlicht | Tundra | 15,590 | 1.637,1 | 10,466° / 3,735 m | 2 |
| 3 | 4288 | Felswacht | Highland | 18,096 | 1.665,1 | 8,694° / 3,355 m | 1 |
| 4 | 3040 | Windhain | Tundra/Nadelwald | 13,672 | 1.726,6 | 7,344° / 1,664 m | 2 |
| 5 | 1446 | Kieselgrund | Desert/Feuchtwiesen-Region | 4,977 | 3.282,2 | 8,736° / 3,856 m | 1 |

Die Reihenfolge ist verstehbare Erkundung anhand gemessener kürzester Home-Straßenwege, **keine Progressionssperre**. Jeder kann im Solo/Koop frei reisen; der erste Blick am wirklich nahe gelegenen Silberufer (104,2 m Luftbogen vom Home-Anker) erzeugt frühe Motivation ohne kilometerlange Atemarbeit. Das lange Netz schaltet mit vorhandenem Fahrzeug/Fortschritt echten Maßstab frei; die Spieler können über echte Zwischenziele navigieren und selbst entscheiden. Birkenhain ist der Wald-Kontrast: Probe bis 180 m vom Dorfzentrum weist 82 Conifer, 168 Broadleaf, 131 Birch sowie 180 FlowerMeadow und 117 Understory aus. Für Windhain ergeben sich 80 Conifer, 211 FlowerMeadow und 91 Tundra; für Nordlicht 131 Tundra und niedrigerer Baumanteil; Felswacht 52 Alpine, 67 Birch, 68 Broadleaf und Übergangsflora; Kieselgrund 137 Birch, 174 Broadleaf, 87 Conifer, 231 FlowerMeadow, 26 ShorePlant. Anchorklassen sind tatsächlich erzeugte Samples aus besuchten Ursprungscells, nicht garantiert alle gerendert oder komplette Kreis-Inventur.

## Konkrete visuelle Leitplanken (vorhandene Asset-Paletten)

- **Sonnenquell:** in der bereits zulässigen Homebase-Lichtung vorhandenes Haupthaus + warme Fenster, Main Base, vorhandenes Feldbuch und Katze; Häuser stehen auf echter trockener Erde, nicht künstlicher Plattform. Vor vorhandenen Werkstätten keine Vegetation in Zufahrten. Die warmen Sand-/Erdpigmente an trockenen Stellen akzeptieren. Die weiche Schmelzgrenze mit kühlem Blau/Weiß und warmem Braun/Grün wird hier sofort sichtbar.
- **Birkenhain:** bestehende Original-Lunex/Cozy-Hütten mit tatsächlichen Baum-LOD-Familien `trees/birch_a`, `trees/birch_b`, `trees/broadleaf_canopy`, `conifers/pine_a`, `conifers/pine_b`, `shrub-flower/fern`, `shrub-flower/plant_flowering`, `groundcover/models/grass_a`. Dichte Waldkulisse nur über vorhandene Habitat-/Arten-/Clearance-Regeln, nicht den Renderer mit zusätzlichen Baumwänden überlasten. Holzstapel, kleine Gruppen/Dorfleben nur bestehender Lifecycle, keine plötzlichen Spawns.
- **Nordlicht, Windhain:** `groundcover/models/lichen_mat_a`, `moss_patch_a`, `alpine_cushion_a`, `dry_tuft`; Nadel- und Birkenanteile anhand tatsächlich erzeugter Slots. Niedrige Vegetation wahrt Blickfeld; offene Tundra und stabile Straßensilhouette wirken ruhig. Nordlicht bietet mit +20,236 m am vorhandenen Fußpfad einen stärkeren Ausblick als willkürliche Aussichtstürme.
- **Felswacht:** `rocks-deadwood/mossy_glacial_boulder`, `stone_cluster`, `root_stump`, `fallen_log` und `groundcover/models/alpine_cushion_a`; keine Kollision auf Straßen oder Dorfzufahrt. Vorhandene Gebäude mit lokalem Frost und physischer Schmelzgeometrie; keine künstliche neue Häuserfamilie.
- **Kieselgrund:** tatsächliche Feuchtwiese in Geländerinne, `groundcover/models/coastal_reed`, `marsh_plant_low_a` ausschließlich zugelassene Nassstandorte. Keine Boote auf trockenem Terrain, keine Angler ohne echtes Wasser-/Habitat-Witness. Ein See weiter außerhalb schafft ruhiges Ziel für spätere Erkundung; das Dorf ist nicht irrtümlich direkt am See modelliert. Aride Anteile über echte `dry_tuft`/`succulent_rosette_a` und separat von E290 gebundene Saguaro/Sandstone-Assets **nur** wenn tatsächliche native Paketverifikation diese Originalfamilien liefert; keine stillen Ersatzmodelle. Schnee- und Natural-LOD-Qualität wie bestehende genehmigte 44 Familien.
- Sämtliche Rollen, Namen und Landmarken sind Art-Direction-/Orientierungslabels. Nur tatsächlich bestehende, über originalen Asset-Vertrag verfügbare Modelle. Keine neuen GLB/Texturen, kein eigener Terrain-Noise, kein Shader-Umbau oder geänderter Gameplay-Trigger in diesem Paket.

## Echte Zwischenziele und Ufer

Alle Positionen im TOML aus dem Rust-Probe-Output als normierte planetenzentrierte Richtungen, keine Screen-Koordinaten und keine erfundenen Geo-IDs. Vier Höhen-/Wegpunkte sind genaue Mittelpunkte bestehender Straßenkanten; zwei Uferpunkte sind echte Dry-Proben mit Lake max. 5 m entfernt. Sample-basierter trockener Abzweig vom jeweiligen existierenden Wegpunkt wird **nicht** als autoritativ gebaute neue Straße oder nachgewiesene Kollisionsfreiheit verkauft.

| Landmarke | Dorf | Original RoadId / Witness | Terrainhöhe | Hinweis |
| --- | --- | ---: | ---: | --- |
| Silberufer | 121 | 274877907036 | +0,264 m | 104,2 m Luftbogen vom Dorf, 56 m zusätzlich gesampelter trockener Korridor, alle 2 m, max. Grade 11,27°, Lake-Nachbar ≤5 m; Uferslope 4,609°. |
| Sonnenrücken | 121 | 768799146192 | +18,655 m | echter Footpath-Mittelpunkt, ca. 200,8 m Luftbogen zum Dorf; kein neues Bauwerk. |
| Waldspiegel | 660 | 2499670966855 | +0,317 m | 430,7 m Luftbogen vom Dorf, 60 m trockener Korridor, alle 2 m, Grade max. 10,51°, Lake-Nachbar ≤5 m; Uferslope 10,577°. |
| Birkenkamm | 660 | 2473901163100 | +17,364 m | echter Footpath-Mittelpunkt, 153,3 m Luftbogen. |
| Flechtenblick | 1950 | 8375186229179 | +20,236 m | echter Footpath-Mittelpunkt, 48,0 m Luftbogen. |
| Steinbogenpass | 4288 | 18451179507913 | +17,458 m | CountryLane-Mittelpunkt, 538,1 m Luftbogen. Name bedeutet keine neue Bogen-Geometrie. |
| Breite Feuchtwiese | 1446 | `road_near(...,25m)` = 6210522711489 | +2,340 m | 50m Luftbogen, Wetland echte Feuchtprobe. Kein Fahren ins Wasser behauptet. |

Weitere tatsächliche Lake-Proben in Polarregion (Nordlicht 220 m vom Dorf, -0,868 m; Windhain 330 m, -0,971 m), Felswacht 120 m (-0,779 m), Kieselgrund 210 m (-0,073 m); dies sind Probenabstände und keine durchgehenden Routen. Ufer mit Wasser und Eis erst dann zu aktiven Angler-/Boots-/Swim-Zielen machen, wenn echtes vorhandenes natives Habitat-/Kontakt-System den Standort bestätigt.

## Reproduzierbare lokale Witness

`tools/world_design/small/probe.rs` benutzt `#[path]` direkt auf tatsächliche `src/forest_planet/{terrain,layout,planet_size,thaw}.rs`, lädt echte Balancing-TOML von stdin und ruft deren API; es gibt keine Approximation von Seed/Noise, Layout oder IDs. Die Hilfsroutine liest Dijkstra über echte `RoadSegment.length_m`, 2.048 Fibonacci-Richtungen, 6×32×49 lokale Richtungen, lokale tatsächlich ausgewählte `vegetation_for_cell`-Anker; untersucht trockene Uferübergänge von bereits vorhandenen Straßenmittelpunkten. `tools/world_design/small/seed42-witness.txt` ist der tatsächliche Output. Keine Cargo-/GPU-Läufe, kein neuer Buildcache. `probe.exe` ist nur temporäres lokales Artefakt, nicht committen. Exakte `rustc`-Invocation des vorhandenen Windows-Caches:

```powershell
$d='E:\lunar-cleaner-cache\target-run\debug\deps'
rustc --edition=2024 -Awarnings -C opt-level=1 -C debuginfo=0 -L "dependency=$d" --extern "bevy_math=$d\libbevy_math-3071dadaba35b836.rlib" --extern "fastnoise_lite=$d\libfastnoise_lite-75e5688276b184ee.rlib" --extern "serde=$d\libserde-a39776352c6836ec.rlib" --extern "toml=$d\libtoml-f8dc3b4d3c2793cf.rlib" tools\world_design\small\probe.rs -o tools\world_design\small\probe.exe
git show 7613b688:assets/balancing.toml | & tools\world_design\small\probe.exe 42
```

Tatsächlicher Exit0 für Seed42 und Seed2027, wiederholte Seed42-Probe mit denselben sechs IDs/Routen, reine Layout-Erzeugung ~2,30 s. Alle Positionen und Counts in Witness enthalten. Der Test von frischen Labels, deren Verknüpfung mit nativer Karte/HUD und tatsächlicher normaler Solo-/Koop-Welt, Main-Base-Kontaktplatzierung, Straßen-/Stau-/Kollisionsprüfung, native frost/vegetation/water/asset-package-Sichtprobe und GPU-/CPU-Performance sind zentrale offene Gates. Kein persönliches Urteil/Playtest als vorweggenommene Abnahme, kein neues Portal/Teleport/Schneeraster. E250 bleibt offen.
