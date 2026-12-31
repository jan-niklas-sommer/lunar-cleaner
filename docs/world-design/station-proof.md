# WORLD-STATION-PROOF-CORE - unabhängiger actual source / Standort / Kontakt-Beleg

Board `4666ca3b`, Basis `caa0ea58`. Ausschließlich neue Prüfwerkzeuge unter `tools/world_design/station/`; kein Produktionspatch, kein Cargo, keine native/GPU-Ausführung. Der aktuelle planbare Medium-V2-Standort wird mit tatsächlichem Produktionscode und vorhandener Originalquelle geprüft, niemals mit einer Test-only erfundenen Station. Ein CPU-PASS ist ausdrücklich keine native Mesh-/Render-/Paid-Stage-/Fleet-/Save-/Koop-Freigabe.

## Unabhängige Originalquelle (tatsächlich erfolgreich)

`verify_sources.py --assets ... --tsv ...` liest die vorhandenen echten GLB-BIN Accessors, Modellscene 0, hierarchische node TRS, alle originalen Marker, COL-Dreiecke und Neutral-Joint-Primitiven. Es prüft Dateilänge, tatsächlichen Git-Blob SHA1, bei Stationsquellen exakten nativen FNV64, tatsächliche Marker-Positionsabweichung <= 2cm, alle 8 COL-Ecken, jede tatsächliche Fläche innerhalb des gemessenen Originalwitnesses, degenerierte Dreiecke, geschlossenen konsistent orientierten 1mm-Manifold und echtes Dreiecksvolumen innerhalb vorhandener Originaltoleranz. Gemessene neutrale per-primitive AABBs kommen aus den realen binären POSITION-Daten, nicht aus deklarierten GLTF-Accessor-Min/Max. Das TSV enthält ausschließlich die gemessenen Quellwerte und die bereits gegen reale Geometrie geprüften Originalreferenzen für den unabhängigen Rust-Probe-Input. Keine neue Modellgeometrie wird behauptet.

Tatsächlich ausgeführt gegen `E:/lunar-cleaner-playtests/E339-core-takeover-20261230/assets-hd-7613b688-fleet-500k`, Exit0:

| Original | Bytes / Git-Blob / FNV64 | Tatsächliche Geometrie |
|---|---|---|
| `workshop_right_lod0.glb` | 6.171.100 / `e4aa63914fc16d673f8294d978af8adf777f9d17` / `e5efb902aca8ec42` | 38 Marker, 8 COL-Solids mit je 12 echten Dreiecken, 14 Neutral-Primitiven |
| `hangar_left.glb` | 4.088.368 / `10a4489e7238ad6694a74dc4e1afeb72f4c17e1d` / `cd9f4f650a906e0a` | 61 Marker, 9 COL-Solids mit je 12 echten Dreiecken, 42 Neutral-Primitiven |
| `buschflugzeug_lod0.glb` | 1.276.292 / `cfe849ce67193ae3cd583200874f5ec6639beb98` | tatsächlicher Gesamtmodell-Bounds min=(-5.494999886,0.002997893,-3.530000005), max=(5.494999886,3.065000057,4.949999809); Breite10,99m, sichtbare Höhe3,062m, Länge8,48m |

Reproduzierbarer realer Input: `tools/world_design/station/source-medium-v2.tsv`, gemessene 23.781 Bytes, SHA256 `7f73534f14b202b55146c045f44c84cbd914db0524590b01fa821728cc3f3042` (LF); für neuen tatsächlichen Lauf stets neu aus verifiziertem Assetbestand generieren.

## Actual selected Medium V2 und FoundationPlan / Kontakt

`probe.rs` importiert echte Produktionsmodule statt eines separaten vereinfachten Foundation-Planners. Tatsächlicher `ForestTerrain::with_selected_recipe` Medium seed42, `ForestLayout::new`, `NormalHomebasePlan::place_and_reserve`, asserts ausgewählte rechte Workshop-/linke Hangar-Side, RoadId78108275263297, Access15, exakt39 Vegetations-ID-Reservation und unveränderte World/Spawn-Zuordnung. Actual Frame origin=(793.223648916119,934.3410518989446,-1591.3337070062212), right=(-0.8520955221705273,0.5078551662352184,-0.12655572379444158), up=(0.3949104670958085,0.4651664908583933,-0.7922536580923173), back=(-0.343480631295436,-0.7250539744810025,-0.5969236048391706).

Actual Original-Geometry constructor erhält unabhängig dekodierte echte GLB-Neutral-Messwerte und geprüfte COL-Referenzkörper, `prepare_adaptive_foundation` ist die tatsächliche produktive Methode. Der Probe prüft deterministische identische FoundationPlan- und Witness-Bytes, tatsächliche `FoundationPart.vertices` und `TRIANGLES` als geschlossene auswärts orientierte Volumenkörper, echte Terraingridpunkte in 0,25m (dichter als ursprüngliches 0,75m-Gate), tatsächliches Dry/Grade, kein floatender Bodenpost/Pier/Platform/Hangar-Approach (untere Fläche reicht bis in echte Erde), tatsächliche Walkway-Erdpenetration <= original0,04m, echte FloorBelow-Kontakte auf sichtbarer analytischer Oberfläche, exakte aktuelle angepasste Post-/Toe-/Berth-/Exit-Marker, 6cm-Side-Panel-Continuity und originalen Grade-Limit. Adaptierte echte PhysicalGeometry wird im `WorldSupport` offline installiert, originaler Source+Foundation-Witness geprüft, fremde veränderte Witness-Bytes abgewiesen. Actual externe Walk-Annäherung verwendet den echten vorhandenen inkrementellen `support_radius_for_foot` mit letzter akzeptierter Fußhöhe/0,23m Step und `movement_blocked` (nicht die alte statische `walkable_ground`-Abfrage, die Station absichtlich nicht als beliebigen erhöhten Spawn-Floor behandelt). Stopp vor originaler geschlossener Tür; echte native Door/Fleet-Publikation bleibt separat.

### Tatsächliche unabhängige erste Ausführung (aktuelle zusammenlaufende Source, kein Native)

Temporärer isolierter Rustc-Link mit nur umgeschriebenen Modulpfaden aus Base-Worktree `E:/lc-world-village-layout-20261231` (`caa0ea58`, global_homebase SHA256 67a62df767593850bab49eb8b275ea6e50b95162f84e023cdc6bd7b4375338ee) und Foundation-Worktree `E:/lc-world-village-decor-20261231` (Foundation SHA256 993ce6940c19a2188c2c684bef10ef100d5a65d4fe47d1f852484ebbf83b0f0b, preview_station_contact SHA256 74bcdc2aeb2ef9b3878402a6dfbb98bff788650196390172c68efdf3e5bc1c38, preview_world_support SHA256 29999eab22cfeb29b73a56314b53438fc071ff276237008e08f3a6c303a19390). Keine Änderung der tatsächlichen Funktionskörper. Rustc Exit0; ein unverändertes unused_mut im bestehenden WorldSupport. Read-only-Quellprüfung und echte tatsächliche Geometry/Contact-Probe.

**Workshop PASS**: 43 echte generierte Parts, lift=0, 8.962 feinere tatsächliche Terrainproben, 4.290 tatsächliche Floor-Kontaktproben, 32 nahtlose seitliche Panels (max. tatsächliche Höhe 0,043241m < 0,06m), max gemessene Steigung5,258194°, max Erdpenetration -0,01m (oberhalb Erde), größter Grounded-Bottom-Gap -0,045m (überall real geerdet), max ToeGap0,053241m, deterministischer Witness 7.683 Bytes; 137 tatsächliche inkrementell akzeptierte Außen-Walksteps, maximaler radialer Schritt0,021334m. Exakt auf dem mathematischen ursprünglichen Toe-Außenrand `(16.475,-0.1689070462392832,23.30026005981699)` einzelne FloorBelow-Boundary-Abfrage None (numerischer Rand); sichtbare Endkante und tatsächlicher Marker deckungsgleich, echte 1mm-Innenkontaktprobe PASS, echter Erdanschluss0,015753m, vollständiger tatsächlicher Außenweg PASS. Kein unsichtbarer Ersatzfloor.

**Hangar FAIL (erste Ausführung, anschließend behoben)**: echte Source/Plan/feine Mesh-/Terrain-/Floor-Proben liefen bis an den angepassten Originalmarker `Exit_RobotLeft`. Seine Position liegt 0,010631430607872971m UNTER dem tatsächlichen höchsten benachbarten Panel-Kontakt (gemeinsame Panelnaht; Foundation-Plan bisher letzter passender Panelmarker, FloorBelow tatsächliches Maximum). Exakter Marker-/Kontakt-Beleg schlägt zu Recht fehl (0,003m Probe-Toleranz), an Foundation-Team übergeben; keine Release-/Station-Freigabe. Noch nicht ausgeführte spätere Hangar-/Aircraft-/Approach-Proben sind nicht automatisch PASS.

## Reproduktion nach integrierter Quelle

```powershell
$assets = 'E:/lunar-cleaner-playtests/E339-core-takeover-20261230/assets-hd-7613b688-fleet-500k'
$deps = 'E:/lunar-cleaner-cache/target-run/debug/deps'
$tsv = "$env:TEMP/lc-station-source-medium-v2.tsv"
python tools/world_design/station/verify_sources.py --assets $assets --tsv $tsv
rustc --edition 2024 --crate-name station_source_contact_probe -C opt-level=2 -C debuginfo=0 `
  --extern "bevy_math=$deps/libbevy_math-3071dadaba35b836.rlib" `
  --extern "fastnoise_lite=$deps/libfastnoise_lite-75e5688276b184ee.rlib" `
  --extern "serde=$deps/libserde-a39776352c6836ec.rlib" `
  --extern "toml=$deps/libtoml-f8dc3b4d3c2793cf.rlib" `
  -L "dependency=$deps" -o "$env:TEMP/lc-station-source-contact-probe.exe" tools/world_design/station/probe.rs
& "$env:TEMP/lc-station-source-contact-probe.exe" $tsv
```

Die angegebenen tatsächlichen Cache-Artefaktnamen gelten für den lokalen vorhandenen entsprechenden Rustc/Bevy-Math0.20.1-Cache; bei anderem Compiler/Profil die passenden tatsächlichen Rlibs verwenden. Kein weiterer Buildcache oder GPU nötig. Bei aktuell fehlendem Foundation-Reexport/Source-Integrationscommit ist der direkte Link erwartungsgemäß nicht möglich; die vorläufige Prüfung nutzte nur die tatsächlichen zwei Quellworktrees, keine Source-Ersatzimplementation. Erst nach echter Integration erneut mit diesen relativ gebundenen Originalmodulen ausführen. Echte Native GLB-Szene, Original-Ramp-Warp/Trim-Role, GeneratedPart-Mesh und physische Zuordnung, sichtbare Foundation/Textur, Tür-Ablauf, Kauf/Abbruch, Aircraft Clearance/Motion, Save/Restore/Koop und Performance verbleiben separate Gates.

## Final korrigierte tatsächliche unabhängige CPU-Ausführung - BEIDE PASS

Foundation-Team korrigierte den tatsächlich gemeldeten Panelnaht-Befund: angepasster Originalmarker verwendet höchste mathematisch wirklich anliegende Paneloberfläche; der neue ausgewählte V2 Foundation-Floor erlaubt ausschließlich `GEOMETRY_TOL=1e-7` bei numerischem geschlossenem Panelrand, keine Lockerung von physischen Schritt-/Steigungs-/Ground-/Occupancy-Gates und keine historische V1-Änderung. Erneuter realer unabhängiger Link/CPU-Lauf mit tatsächlichem Base-Quellhash wie oben, Foundation-Quellen `station_foundations.rs` SHA256 `2c72a84c26294c5192fe980264a3ec4f42ac17a682e59d623552077f5b15b1ff`, `preview_station_contact.rs` SHA256 `4ed19a7dc6e7f8f8f991cc16a513d15f41ee2f500d929519603b9fdc1666561a`, `preview_world_support.rs` SHA256 `29999eab22cfeb29b73a56314b53438fc071ff276237008e08f3a6c303a19390`: Rustc Exit0 und tatsächlicher gesamter Probe Exit0.

| Tatsächlicher Beleg | Workshop rechts | Hangar links |
|---|---:|---:|
| GeneratedParts (geschlossene sichtbare/contact Geometrie) | 43 | 54 |
| Original Root Lift | 0 m | 0,541815439262m |
| Feinere echte Terrainproben (<=0,25m) | 8.962 | 15.520 |
| Actual FloorBelow-Kontaktproben | 4.290 | 11.328 |
| Side-Panel-Nähte / max. Step | 32 / 0,043241m | 42 / 0,022779m |
| Max. tatsächliche Terrain-Steigung | 5,258194° | 4,170418° |
| Max. Erde relativ zur realen begehbaren Oberfläche | -0,010000m | -0,009977m |
| Max. untere Grounded-Basisfläche relativ zur echten Erde | -0,045000m | -0,041263m |
| Max. tatsächlicher Toe/Erd-Anschluss | 0,053241m | 0,032779m |
| Tatsächliche externe WorldSupport-Walksteps / max. radialer Step | 137 / 0,021334m | 226 / 0,031451m |
| Deterministischer exakter FoundationWitness (Bytes) | 7.683 | 10.262 |

Alle 12 tatsächlichen Originalpost-/Footing-Kontakte, angepasste Toe-/Berth-/Exit-Marker jetzt exakt am echten höchsten physischen Panel-/Plattensupport im Probe. Kein numerischer Toe-Boundary-Query-None mehr. Tatsächlicher Aircraft-LOD0 Envelope (10,99m breit, höchste sichtbare Modellkoordinate y=3,065m) passt vollständig in gemessene reale originale Aircraft-Berth-Zone; originaler realer ROOF-Unterrand hebt mit dem Hangar-Root, tatsächliche maximale Aircraft-Modelly-Höhe plus tatsächlicher GroundPlatform-Lift darunter ergibt **0,351000m echte vertikale Roof-Clearance** (>0,10m Originalgate). Keine angenommene Fahrzeughülle statt tatsächlicher Original-Positionen. Noch **keine** Aussage über tatsächliche dynamische Vehicle-Sweep/Fahrt/Flug durch native Tür und Anhänge; diese sind echte separate Gates.

Unabhängige erneute tatsächliche Originalquelle: max. Marker-Abweichung zu vorhandener Originalreferenz **0,0m** bei allen 38 + 61 GLB-Marker-Transforms vor nativer f32-Propagation. Erneut identischer Source-Witness-Digest. Der frühere tatsächliche FAIL wurde als eigener Regressionserfolg gezielt behoben und wiederholt, nicht aus Dokumentation entfernt oder toleriert. Native Render-/Mesh-/Paid-/Door-/Fleet-Motion-/Vehicle-Collision-/Save-/Koop-/Performance-Gates weiterhin offen. Root muss finalen integrierten exakten Quellstand gegen diese Fixture wiederholen; keine behauptete native Abnahme.
