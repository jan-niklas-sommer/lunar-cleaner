# Large – Die Weite der sechs Haine

**Vision:** Eine kleine behagliche Heimat auf einer großen, ungezähmten Kugel. Man fährt lange durch tatsächliche Wälder und Offenland, findet am Ende eines Weges einen warmen Lichtpunkt und freut sich über jedes zurückkehrende Dorf. Nicht jede freie Stelle füllen. Kleine Straßen verbinden echte Siedlungen; schmale Pfade und wenige benannte Zwischenziele unterbrechen die Weite, ohne die Landschaft zur Themenpark-Karte zu machen. Dünner opaker Schnee und lokale Frost-/Schmelzanimation bleiben die bereits abgenommene visuelle Sprache.

## Konkreter echter Weltanker

- Basis `7613b688`, Reservierung `986009f6`, ausgewähltes produktives `PlanetSize::Large`, Seed **42**, Profilversion 1, Radius **6.250 m**, Durchmesser 12.500 m, Kugeloberfläche **490,873852 km²**, 1.048.576 Frostzellen je Face-Kantenrichtung (max. projizierte Zellweite etwa 1,19 cm). Keine flache Alternative, kein Cube-Face-Ladewechsel, keine alte Voxelwelt.
- Tatsächlich `PlanetSizeProfiles::load` aus dem vorhandenen `assets/balancing.toml`, `profile.terrain(42)` und `ForestLayout::new` ausgeführt. Genau **120 trockene, vom Generator geprüfte Dorfanker**, 98.304 grobe Graphzellen, 4.857 vorhandene Straßen-/Pfadsegmente, 4.824 durch denselben Graph erreichbare Knoten, alle Dorfanker erreichbar. Keine erzeugte zweite Straße, kein neuer Save-ID, kein geändertes Terrain. Vegetationsslots bleiben das bestehende lazy System. Keine Frostfläche wurde materialisiert.
- 120/490,873852 = **0,24446 Dörfer/km²**. Medium mit 24 Dörfern auf 50,265482 km² = 0,47746/km². Large hat damit **51,2 % der Medium-Siedlungsdichte**, obwohl absolut fünfmal so viele Dörfer vorhanden sind. Genau die beabsichtigte Wildnis zwischen den Lichtinseln.
- Nächstes anderes Dorf tatsächliche kürzeste Kugel-Luftlinie je Dorf: min 1.649 m, Median 1.789 m, max 2.155 m. Nicht als Straßenfahrtzeit lesen.
- 4.523 vorhandene CountryLane-Segmente, zusammen 367,660 km; 334 Footpath-Segmente, zusammen 28,211 km. Insgesamt 395,871 km echte Wegabschnitte. Breiten und Kontaktgeometrie unverändert: Hauptwege 2,2m Halbbreite, Trampelpfade 1,1m Halbbreite aus dem existierenden Profil.

Die neue `assets/world_design/planet_large.toml` enthält 120 **individuell benannte tatsächliche VillageIds** mit unveränderten Unit-Directions, Rolle und Gestaltungsidee. Ein separates Label ist keine neue Platzierung. Bestehende Spielstände, lokale Koordinaten und Koop-Autorität bleiben dieselben.

## Sechs wiedererkennbare Landschaftsräume

Redaktionelle Kugelräume nach Dominantachse, ausschließlich zur Kartenlesbarkeit. Die Seam-Grenzen sind keine Landschaftskanten und beeinflussen weder Mesh noch Biome. Die tatsächliche Habitat-Sichtung an den ausgewählten Dorfankern ergibt:

| Raum | Dörfer | Tatsächlich dominante Standort-Biome | Handschrift / Landmark-Beispiele |
|---|---:|---|---|
| Morgenkamm (+X) | 20 | 7 Mischwald, 5 trocken, 4 Wiese, 2 Hochland, 2 Nadelwald | Heimlicht, Blumenrast, Felsrast. Warme Häuser, helle Freiflächen. Morgensteg (echter Wegpunkt zur Seeprobe), Morgenfenster, Kronenbank, Erstes Fernlicht. |
| Abendhain (-X) | 16 | 7 Mischwald, 5 Wiese, 4 trocken | Blatthof, Wiesenstern, Grashof. Dunkleres Holz, Moos, offene Höfe. Abendspiegel, Wurzelpfad, Rindenkreuz, Letzte Laterne. |
| Frostkrone (+Y) | 19 | 14 Tundra, 3 Wiese, 2 Nadelwald | Windkamm, Nordlichtwacht, Schneefarn. Helle Flechten, offene Himmel und wenige Windschutzplätze. Windpfad, Silberbecken, Heller Kamm. |
| Sternensaum (-Y) | 20 | 15 Tundra, 5 Wiese | Frostsaum, Sonnenwies, Sommerhalde. Silberne Bodendecker und kleine warme Holzinseln. Sternenspiegel, Steinpfad, Sternenkamm. |
| Lichtungsgürtel (+Z) | 22 | 10 Mischwald, 5 trocken, 4 Wiese, 2 Hochland, 1 Nadelwald | Bergfenster, Goldweide, Blütenwinkel. Lichtungen mit niedrigen Gräsern, lange stille Wege. Lichtungsbecken, Blütenpfad, Wiesenkamm. |
| Wipfelbogen (-Z) | 23 | 10 Mischwald, 7 Wiese, 2 Hochland, 2 trocken, 2 Nadelwald | Steinrücken, Kleegarten, Wiesengrund. Wipfelrahmen, Birken, Findlinge und Einzelrasten. Wipfelspiegel, Birkenpfad, Laubkreuz. |

Die Tundra- und trockenen Gebiete sind **tatsächlich** Teil des gewählten E290-Bioms; nicht mit einem künstlichen durchgehenden Nadelwald übermalen. 4.096 gleichmäßig über die ganze Kugel verteilte echte Terrain-Samples enthalten Conifer 220, MixedWood 851, Meadow 910, Wetland 508, Highland 161, Tundra 884, Desert 562. Wasserkategorien: Dry 3.608, Lake 310, Wetland 178. Das sind bewusst sparse Stichproben, keine Behauptung über exakte Quadratmeteranteile oder Anzahl voneinander isolierter Seen.

## Heimlicht und die 119 weiteren Dorfcharaktere

**Heimlicht ist die tatsächliche Homebase-ID 2087**, Direction `[0.76883212632381370,-0.29077112325977539,-0.56951673848154094]`, trocken, MixedWood, tatsächliche Höhe 13,758 m, zwei Weganschlüsse. Bereits vorhandenes Haupthaus, Katze, verständliche Ankunft und freie Zufahrt. Die bereits vorhandene Homebase-Planung garantiert Platzierung erst durch ihren eigenen geprüften Bauplatz; nicht durch ein neues Story-Label. Keine Behauptung, die Base sei durch dieses Dokument bereits freigeschmolzen.

Die übrigen Rollen in der Datei: 20 Wegknoten, 35 stille Wildnis-Weiler, 5 Höhenorte, 7 Feuchtgebiets-Weiler, 25 Waldorte, 15 Wiesenorte, 12 Orte mit überprüfter Seeprobe in höchstens 120 m Kugel-Luftlinie. Feuchtgebiets-Rolle nur bei echter Wetland-Probe bis 90 m; gegebenenfalls wird auch eine Probe bis 250 m im Beschreibungstext erwähnt. Alle Siedlungsanker selbst liegen trocken und ihre native Bauplanung bleibt maßgeblich; keine Häuser auf geprüftem Wasser. Die Dorfrollen und individuellen Namen sind reine kuratierte Art-Direction/Story, nicht alternative Bau- oder Settlement-IDs.

Vorhandene Originalfamilien für den Artstyle (Dateien am gepinnten Basiscommit tatsächlich vorhanden, nichts neu modelliert):

- `art/claude-cozy/villages/haeuser/huette_foerster_lod0.glb`, `huette_fischer_lod0.glb`, `huette_baecker_lod0.glb`, `huette_kraeuter_lod0.glb`, `huette_weber_lod0.glb`, `huette_ausguck_lod0.glb`; jeweils bestehende LOD-/Frost-Paare. Die native WorldSupport-/Dorfgenerierung bleibt zuständig; Rolle bietet eine gestalterische Priorität, keine unvalidierte Austauschregel.
- `art/claude-cozy/villages/details/` mit `bank`, `brunnen`, `dorfbogen`, `hackklotz`, `holzlager`, `laternenmast`, `wegweiser`, `vogelhaus`, `ruderboot`, `steg`. Nur vorhandene Frostvarianten und die bereits vertraglich gebundenen Haus-/Dekorpfade nutzen. Einzelne Rastplätze sollen klein bleiben; nicht jedes Ziel bekommt ein Gebäude. Reale Ufer-/Grund-/Kollisionsprüfung vor Boot/Steg, Wegweiser immer seitlich außerhalb realer Straße.
- Natur: `global_decor_render.rs` nutzt die bereits abgenommenen Kiefern/Birken/Breitlaubkronen, low grass, Moos/Flechten, Farn/Beeren-/Blütenbüsche, echte Uferpflanzen und die separat gelieferten E290-Familien nach bestehendem Habitat. Kein Schilf auf trockener Wiese, keine künstlichen neuen Baumfelder.
- Lebendigkeit aus bereits vorhandenen E330–E339-Originalen (Dorfbewohner/Hunde/Vögel/Wildtiere), ausschließlich echte Auftau-/Sicht-/Host-Regeln. Das Manifest enthält keinen Spawn-Befehl. In wilden Regionen weniger Dorfleben, längere Ruhe und gelegentliche vorhandene Wildtierbegegnung; an bereits aufgetauten Dörfern Wärme/Bewegung nach dem vorhandenen Lebenszyklus.

## 41 echte Zwischenzielanker auf vorhandenen Routen

35 ausgewählte **trockene reale Straßen-/Fußpfadmittelpunkte**, sechs separat geprüfte tatsächliche `WaterKind::Lake`-Richtungen. Jede Richtung im TOML stammt unverändert aus der echten Probe. Für die trockenen Wegpunkte wurde auf dem unveränderten Straßengraph eine Multi-Source-Dijkstra-Suche von den 120 tatsächlichen Dörfern ausgeführt. Die Route bis zum nächsten Dorf berücksichtigt Weglängen bis zum Mittelstück, nicht Luftlinie. Die Marker sind über die sechs Räume verteilt; Wegpunkte halten untereinander mindestens 650m Kugel-Luftlinienabstand. Fünf Regionen haben einen geeigneten Footpath-Rastpunkt; Morgenkamm erhält bewusst keinen erfundenen Trampelpfad-Kandidaten.

- 6 See-Wegmarken (trockener echter Weg, tatsächliche Lake-Probe 80–400m seitlich), 6 echte Wasserproben, 6 Weggabel-Rasten in Nähe vorhandener Graph-Knoten, 6 Höhenrasten, 6 Wald-/Wiesenrasten, 6 einsame Fernmarken, 5 Fußpfad-Rasten. Zwischenziele gehören zu vorhandenen Wegen und garantieren **nicht** einen ungemessenen direkten Weg von der Wegmarke zum Wasser; Uferunterstützung, Blick und Bootsplatz abnehmen. Sechs Wasserproben bedeuten nicht sechs sicher getrennte Seebecken.
- Tatsächliche Wegstrecke der 35 trockenen Zwischenziele bis zu einem nächsten verbundenen Dorf: 767–5.191m, Median 1.049m. Das sind keine erfundenen Quest-Entfernungen. Bei der vorhandenen nominalen Geländeauto-Reisegeschwindigkeit 18m/s entspräche das idealisiert ungefähr 43s bis 4,8min, Median ~58s; Beschleunigung, Eis, Gelände, Umwege, ein- und aussteigen sowie tatsächliche Verkehrswege können die Zeit ändern. Zu Fuß bei 4m/s ist der Median idealisiert rund 4,4min. So werden Fahrzeug und Automation sinnvoll, kein Teleport nötig.
- Beispiele: Morgenkamm Morgensteg ca. 1.002m Weg bis Graswinkel; Wipfelbogen Laubkreuz ca. 767m; Lichtungsgürtel Wiesenkamm ca. 5.191m bzw. Grüne Rast 4.509m. Lange einsame Stücke bewusst unbebaut lassen. Wegmarke nicht mitten auf der Fahrbahn platzieren: Body-Unit-Direction ist das tatsächliche Routenlabel, **nicht** ein freigegebener Mesh-Transform eines Wegweisers.

## Reproduzierbarer Nachweis (echt ausgeführt, keine neue Weltengine)

`tools/world_design/large/probe.rs` importiert ausschließlich vorhandene produktive `ForestTerrain`, `ForestLayout`, `PlanetSizeProfiles` und deren Typen. Direkter Rust-CPU-Build mit `rustc --edition 2024 -C opt-level=3 -C debuginfo=0`, bestehenden `bevy_math`, `fastnoise_lite`, `serde`, `toml`-Rlibs (`--extern` und `-L dependency` auf den bereits vorhandenen passenden Cache), 14.230.716 Bytes temporäre EXE. Ein Durchlauf Seed42, Layout in **67,337 s**, keine Cargo-Kompilierung, keine GPU, kein zweiter Seed-Sweep, kein Frostgrid. Bei Wiederholung nur denselben Seed ausführen; falls ein zukünftiger Standortdurchlauf nach 120s nicht abgeschlossen ist, abbrechen und Ursache melden statt neue unbewiesene IDs zu erzeugen. Das teure Layout-Prüfen nicht jeden Frame oder beim Anzeigen des Kartenlabels erneut durchführen; bestehender E341-Ladepfad bleibt zuständig.

Die Probe als TSV speichern, dann im Repo:

```powershell
& $probeExe assets 42 | Set-Content -Encoding utf8 -LiteralPath actual.tsv
python -B tools/world_design/large/curate.py actual.tsv --out assets/world_design/planet_large.toml
python -B tools/world_design/large/verify.py actual.tsv assets/world_design/planet_large.toml --witness tools/world_design/large/witness.json
```

**Tatsächlich bestanden:** `WORLD_LARGE_VERIFY_OK exact_villages=120 linked_landmarks=41`. Python `tomllib` prüft das vereinbarte feste Schema, exakte Übereinstimmung von IDs/Directions (inkl. tatsächlichem Homebase), eindeutige Namen, vollständige Routenverbindung, jede einzelne Landmark an tatsächlicher dry-road- bzw. lake-Probe, exakte deterministische Wiedererzeugung aus demselben Probe-TSV. `tools/world_design/large/witness.json` enthält bewusst nur die ausgewählten tatsächlichen Village-/Landmark-Zeilen und messbaren Summen, keinen zweiten Planetenzustand. Normierter Originalprobe-SHA256 `11ded32c12e3933b8572751062d6dbf1b99d3a171e9978ed41803d982cf6de65`; TOML-SHA256 `9db7d842d0cd29859b4fb891f5f43c76754fbce0843e9a74e553239a0e38cdb3`.

**Offene native Gates:** Der zentral passende loader muss den kuratierten Katalog nur für das neu ausgewählte Large/Seed42/Profil aktivieren, korrekt streamen und an reale Karten-/Dorf-/Wegdarstellung binden. Bestehende Saves nicht umbenennen oder migrieren. Erster kompletter Planetenflug/echte Kugelfahrt in mehreren Biomen, Terrain-Seams, native Dorf-/Homebase-/Weg-/See-Bildprüfung, sichere Objektplacement-/Kollisionen, Weg- und Uferzustand, Schnee-Schmelze und E330-Leben, Save/Load/Koop sowie Performance-Messung am selben Releasekandidaten. Diese Datei ist **kuratierte, echte Design-/Geometrie-Evidenz**, kein Screenshot-Fake, kein behaupteter fertiger visueller Spielstand und keine E250-Abnahme.


## Ergänzung: vollständige ausgewählte V2-Dorf-/Atlas-/Zugangsprüfung (Seed42, Basis 4dedc3f9)

Reservierung `60ac9cdd`; echter ausgewählter Rezeptmarker **2** (`PlanetSizeProfile::with_curated_layout`), unveränderte physische Größe/Raster/Seed/Graph. Die Manifest-Dateiversion 1 bleibt davon getrennt. Der ursprüngliche V1-Atlas-Katalog bindet weiterhin dieselben tatsächlichen VillageIds und Directions; die V2-Komposition erzeugt eigene Gebäudeslots 32–37/48–49 und Detailparts 128–137. Kein neues Frostgrid und keine Änderung früherer IDs/Saves.

Direkter optimierter `rustc`-CPU-Harness `tools/world_design/large/probe_v2.rs`, reale Module `ForestLayout`, `ForestTerrain`, `place_village_v2`, `place_village`, `WorldSupport`, `plan_village_details`, echte gecachte `bevy_math/fastnoise_lite/serde/toml`. Kein Cargo/GPU/zweiter Cache. Ein echter Layoutdurchlauf pro Größe; native temporäre EXE 15.023.316 Bytes. Der read-only Harness exportiert lediglich den bestehenden BodyPose-DTO/Pfadformatierung für das eigentliche CPU-Detailplanmodul, nicht das Rendering. Das vorhandene Station-Authoring-TOML wurde als exakt unveränderter Commitinhalt nur in den Sparse-Worktree aufgenommen (Compiler-include). Keine Quellen außerhalb der Reservierung verändert.

Atlas-Import für diesen Lauf: der tatsächlich vom Atlas-Agenten gelieferte V1/V2-fähige `world_design.rs`, SHA256 `d98d60f315995dcc5bf9ba8ab6bbfc7473163e87afe1e5c1f31ebcad198e2c28`, inklusive dessen tatsächlich eingebetteter drei Kataloge. Das ursprüngliche Modul im Basisstand 4dedc3f9 verwechselte TOML-Version 1 mit Rezeptversion 2; der dortige Fehler darf nicht als akzeptiert gelten. Mit der fixierten Agentenlieferung bindet `bind_embedded` die vollständigen tatsächlichen Layouts inklusive tatsächlicher Directions/Homeflag aller 150 VillageIds atomar. Die mitgelieferten `probe_v2.rs` relativen Modulpfade funktionieren nach regulärer Integration dieses Atlas-Fixes.

### Tatsächliche Gesamtzahlen

| Größe | Layoutzeit | Dörfer | Häuser + Dienstgebäude | Plazas | geplante Dekoranker | tatsächlich zugelassene Detailplätze (Parts) | WorldSupport geladen | tatsächliche 5cm-Zugangsroute bestanden/gesamt | Atlas |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| Small | 2,213 s | 6 | 24 + 6 | 6 | 41 | 41 (41) | 30/30 | **29/30** | Funkeltau 6/7 PASS |
| Medium | 9,522 s | 24 | 96 + 24 | 24 | 163 | 156 (162) | 120/120 | **114/120** | Taukranz 24/10 PASS |
| Large | 66,828 s | 120 | 480 + 120 | 120 | 796 | 760 (779) | 600/600 | **593/600** | Die Weite der sechs Haine 120/41 PASS |
| **Gesamt** | nur je ein Layout | **150** | **600 + 150** | **150** | **1.000** | **957 (982)** | **750/750** | **736/750** | **3/3 PASS** |

Alle 150 tatsächlichen Dörfer verfügen über je 4 echte Häuser und 1 echtes Dienstgebäude sowie Plaza. Kein fehlender Dorfanker und kein Placement-/Support-/Detailplan-Fehler. Jedes Gebäude hat eindeutigen Seed/Village/Slot; tatsächliche Richtung, trockenes Erdprofil, tatsächliche Straßenverbindung und Eingangsterminus geprüft. Jede vorhandene Plaza hat trockenen bestätigten Boden, echten Weganknüpfungspunkt und zentrale Well-Anchor-ID 0. Alle vorhandenen Dekoranker haben eindeutige Rolle, echte trockene Stützposition und tangentiale Heading. Je Größe drei vollständige deterministische V2-Repeats (Home, Mitte, Ende) und `place_village`-Dispatch exact gleich; insgesamt 9 solche Wiederholungen, nicht alle 150 erneut generiert. Alle 750 tatsächlichen BuildingIds und alle zugelassenen DetailPart-Ids wurden auf Eindeutigkeit geprüft.

Geplante optionale Pads werden vom vorhandenen V2-Sicherheitsplan bewusst **nicht** erzwungen. Small 41/54, Medium 163/216, Large 796/1080. Der tatsächliche gemessene Detail-Admission-Plan lässt zusätzlich 7 Medium- und 36 Large-Kandidaten aus xyz-/Bodenstützgründen `TerrainSupport` weg (Medium: 3 Bench slot1, 4 Bench slot2; Large: 4 Wells, 15 Bench slot1, 17 Bench slot2). Keine falsche Platzierung als Ausgleich. Die vier fehlenden Brunnen sind offen für gestalterische Prüfung, wenn sichere Modellstützung später verbessert wird. Optional nicht gesetzte Slots und tatsächliche Omission-Gründe stehen vollständig im Witness; keine erfolgreiche Gebäudestützung mit Prop-Freigabe verwechseln.

### 14 echte Zugangsregressionen – NICHT abgenommen

Jede bereits autorisierte `WorldSupport::load_for_layout` wurde in einer isolierten tatsächlich residenten Supportinstanz mit `walkable_ground` über die **vollständige tatsächliche Route** vom bestehenden Straßenendpunkt bis zum authored Innenziel abgegangen; 5cm Abtastung und tatsächliches Spieler-Stufenlimit **0,25m**. Keine hypothetische virtuelle Alternativroute, kein GPU-Bild. 14 Routen überschreiten das Limit oder stoßen an vorhandene Kollisionsgeometrie. Exakte `VillageId/PlacementId.slot`, Modell und lokaler Fehlerpunkt:

| Größe | VillageId/Slot | Modell | Befund |
|---|---|---|---|
| Small | 1950/36 | ausguck | Schritt 0,370819m |
| Medium | 14536/35 | weber | blockiert |
| Medium | 4234/34 | fischer | Schritt 0,513362m |
| Medium | 4234/36 | ausguck | Schritt 0,538896m |
| Medium | 166/32 | foerster | Schritt 0,728389m |
| Medium | 166/37 | baecker | Schritt 0,457744m |
| Medium | 15831/37 | baecker | Schritt 0,309788m |
| Large | 98085/33 | kraeuter | Schritt 0,431169m |
| Large | 59613/35 | weber | Schritt 0,660552m |
| Large | 89829/32 | foerster | Schritt 0,429964m |
| Large | 89829/37 | baecker | Schritt 0,307402m |
| Large | 63474/36 | ausguck | Schritt 0,250680m |
| Large | 98176/32 | foerster | Schritt 0,695913m |
| Large | 2698/35 | weber | blockiert |

Gezielte Korrektur des tatsächlichen Treppen-/Entry-Plan-/Supportpfads, nicht Ausweiten der Stufenhöhe oder Entfernen von Collisions. Keine V2-Zugangsabnahme behaupten. Die Fehlerserie konzentriert sich auf gewachsene authored Eingangswege (einzelne Schritte >0,5m), bei zwei Weberhäusern echte Blockade. Alle exakten lokalen XYZ-Fehlerpunkte und erfolgreichen Reihen in `tools/world_design/large/v2-witness.tsv`, zusammengefasst in `v2-summary.json`. Normierter vollständiger Witness-SHA256 `cb77c12bca67f7b69f713a3c196f4d2c6c5965c07f7d73f23bc0cd52257b8df2`. Abschlusszeile: `FULL_V2_END sites=150 support_fail=0 entry_fail=14 atlas_fail=0`. Exit0 steht für vollständig **ausgeführte** Prüfung, ausdrücklich nicht alle fachlichen Gates grün. `verify_v2.py` bestätigt auch die kompletten actual VillageId-Mengen gegen alle drei TOMLs, eindeutige Building-Slots und Fehlerzählung.

Rest-Gates: Reparatur der 14 Entry-Routen, erneuter vollständiger tatsächlicher V2-CPU-Lauf (keine verschwiegene Teilfreigabe), native integrierte Placement-/Frost-/Detaildarstellung, Bild-/Koop-/Kugelreise-/Save-Prüfungen. Weder 60-FPS- noch fertige native Weltfreigabe aus der CPU-Evidenz ableiten.

## Vollständiger Zugangs-Retest nach integriertem Fix 773eb547 (Basis f5c9e4b0)

Reservierung `e6f18bdd`; der unveränderte vollständige `probe_v2.rs` wurde direkt aus dem jetzt integrierten Stand (`f5c9e4b0`, einschließlich echtem Atlas und korrigiertem V2-Support) neu gebaut und ausgeführt. Gleicher Seed42, exakt gleiche ausgewählten drei V2-Profile und identisches 5cm/0,25m-Walkable-Ground-Gate; je Größe nur eine reale Layoutgenerierung, kein Cargo/GPU. Originaler negativer Witness bleibt unverändert erhalten. Neuer `v2-route-retest.tsv` plus `v2-route-retest-summary.json`, normierter SHA256 `3ad6746cb99069d5c3729d2ce730278f2c9ee9cc47622d0520100323e9201692`. `verify_v2.py` erfolgreich auf neuem Witness; zusätzlicher Vergleich bestätigt exakt identische 750 (Größe, VillageId, Slot, Modell)-Schlüssel gegenüber dem fehlgeschlagenen Lauf.

| Größe | Route vorher → jetzt | max. gemessener Schritt vorher → jetzt | Support | Plazas | Pads / Detailplätze / Parts | Layoutzeit / Gesamtlauf |
|---|---:|---:|---:|---:|---:|---:|
| Small | 29/30 → 30/30 | 0,370819 → 0,207150 m | 30/30 | 6 | 41/41/41 | 1,715 / 1,880 s |
| Medium | 114/120 → 120/120 | 0,728389 → 0,239539 m | 120/120 | 24 | 163/156/162 | 7,400 / 7,905 s |
| Large | 593/600 → 600/600 | 0,695913 → 0,237859 m | 600/600 | 120 | 799/763/783 | 52,030 / 54,171 s |
| Gesamt | **736/750 → 750/750** | **0,728389 → 0,239539 m** | **750/750** | **150** | **1003/960/986** | – |

Alle 14 vorher fehlgeschlagenen tatsächlichen Eingangsrouten bestehen jetzt unter demselben Gate (13 ehemalige Problemrouten mit Spitzenwert <0,180m, verbleibende Large 89829/37 bei 0,205825m). Keine andere Route regressiert über das Gate; alle 150 Dörfer haben weiterhin exakt vier Häuser, ein Dienstgebäude und eine Plaza. 9/9 vollständige repräsentative Repeat-/Dispatch-Prüfungen; alle tatsächlichen ID-Mengen und drei Atlasbindungen unverändert korrekt. Large gewinnt drei tatsächlich zugelassene Pads bzw. Detailplätze und vier Parts; weiterhin 36 echte `TerrainSupport`-Omissions in Large und sieben in Medium. Keine davon wurde als Erfolg umgedeutet.

Abschluss: `FULL_V2_END sites=150 support_fail=0 entry_fail=0 atlas_fail=0`. Der zuvor offene geometrische CPU-Zugangsnachweis ist vollständig bestanden. Die neue `load_v2_village_details`-Kollisionsquelle ist im Stand vorhanden, wurde hier bewusst nicht in den unveränderten Vergleichspfad eingemischt: dieser misst wie der Erstlauf reale Gebäude-Support-/Eingangsrouten und die reale Detailplanung, **nicht** das vollständige native Detail-Spawn-/Collider-/Render-Zusammenspiel. Separate gemeinsame Abnahmen: neue Detailquelle mit Original-GLB-Identität, tatsächliche Bewegungs-/Kollisionsinteraktion (inkl. Mainbase), Szene/Bild/Frost, Save/Koop und Performance. Kein native/GPU- oder 60-FPS-Nachweis behauptet.