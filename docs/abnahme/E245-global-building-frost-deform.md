# E245 – Opaque Gebäudeschnee und Eiszapfen-Deformation

## Produktionsschnittstelle

`GlobalBuildingFrostDeform` ist ein zusätzlicher **reiner Präsentationscache**, keine zweite Frostautorität. Das bestehende `GlobalObjectMarks` ist die einzige Quelle. Der native Aufrufer besitzt diese Ressource einmal neben `GlobalVegetationCaps`, nutzt den bereits integrierbaren `sync_frost_scene`-Adapter und ruft sie nach Decor-Aktivierung und echter Transform-/Sichtbarkeitspropagation im gleichen aktuellen LocalFrame auf.

```rust
let scene = sync_frost_scene(
    world, &decor_runtime, &mut existing_caps, &confirmed_marks, input,
    &existing_cap_material,
    |id, mesh, rev| building_deform.wants_source_read(id, mesh, rev),
    opaque_building_coverage,
)?;
let stats = building_deform.sync(
    world, &decor_runtime, &confirmed_marks, input.frame,
    &scene.building_reads, input.dt_s,
);
```

Der Request liest nur neue unmodifizierte Originalquellen; spätere Revisionen werden **ausschließlich** an den unveränderlichen originalen ObjectFrostSite-Ankern gelesen. Der Markensnapshot ist nur bei einer neuen Revision als abgeleitete, gruppierte Lesekopie vorgesehen. Bei Welt-/Epoch-/Checkpoint-Wechsel zuerst `building_deform.clear(world)` ausführen und danach die neue Autorität verwenden; niemals am alten Cache vorbeireplizieren. Historische bereits bestätigte Marken werden beim neuen LOD/Neuaufbau sofort mit Zielwert installiert (auch dt=0), nicht erneut eingefroren und abgespielt.

## Geometrievertrag

- Nur tatsächliche aktive BuildingShell-Meshes derselben publizierten DecorRuntime/LOD und ihr zugehöriges aktives Base-GLB; keinerlei Änderungen an Originalmeshes oder Basishaus/Collision.
- Tatsächliche benannte Authoring-Knoten `Frost_Dach_*`, Dach-/First-Flächen und `Eiszapfen_*`; ihre tatsächliche lokale Y-Achse ist die Support-Normale bzw. Zapfenachse. Falsche/fehlende Anchor-/Material-/Mesh-Zuordnung bleibt unverändert. Sonstige Frostauflagen sind nicht im Umfang dieses Deformers; sie verbleiben beim vorhandenen Material.
- Dachauflage: tatsächliche Dreiecksprojektion des unveränderten gepaarten Base-GLB in der Frost-Ebene. Die relativen Modellhierarchie-Transformationen werden exakt unabhängig vom aktuellen Welt-/Renderursprung komponiert; jeder immutable Site wird zusätzlich gegen den existierenden echten GlobalObjectFrost-Leser innerhalb 1 mm validiert. Anschließend, obere nah liegende Auflage an jeweils demselben x/z. Die explizite exportierte y=0-Stützebene darf ausschließlich für überhängende Randvertices verwendet werden, nachdem der Export (dünne eingebettete Unterseite, tatsächliche Stärke, orthogonale Achse) und eine substantielle Anzahl wirklicher Base-Support-Schnittpunkte verifiziert wurden. Keine globale Bodennormale, kein Hauscentroid, kein beliebiger Dachabstand.
- Kleine lokale Marken verfeinern die tatsächlichen ursprünglichen Dreiecke adaptiv entlang gemeinsamer geometrischer Kanten, einschließlich gleicher Positionen über UV-Seams. Nachbartriangles teilen die Splits; keine verschobenen Tangentialkoordinaten, keine T-Junction-durch-ungleiche-Kantenteilung. Originale UVs und Tangent-Händigkeit werden interpoliert/erhalten; Normalen und Tangenten folgen dem aktuellen Dreiecksnormalenwechsel.
- Schnee bleibt StandardMaterial opaque; Vertexbewegung nur in der verifizierten Support-Y-Achse bei unverändertem x/z. Nur vollständig kollabierte Flächen werden aus den tatsächlichen Indizes entfernt; verbleibende Übergänge sind geometrisch, keine Alpha-Transparenz, keine zufälligen Löcher. Vollständig kollabierte Primitive werden ausgeblendet und sind für Szenenkontakt Ignore.
- Eiszapfen einzeln: lokale authored Y=0-Befestigung bleibt exakt, tatsächliche Länge schrumpft um den kleinsten bestätigten Scalar ihres eigenen echten Meshes; andere Zapfen werden nicht durch eine gemeinsame Wurzelskalierung verändert. Kein Mesh oder Position des Basisobjekts verändert sich.
- Jede Animation installiert maximal einen eigenen Mesh-Handle pro betroffener Originalprimitive, lässt Kaltquellen/Originalassets unverändert und aktualisiert seine tatsächliche AABB. LOD-/Entitätswechsel räumt ausschließlich diese abgeleiteten Handles auf. Bei Clear wird vorhandener eigener Mesh-Handle auf ursprünglichen Asset-Handle, Visibility-/ContactTag-/AABB-Zustand rückgesetzt. Keine zweite Save-/Wire-/Economy-Repräsentation.

Weglängen-/Kapazitätsgrenzen: max. 40.000 Vertizes/80.000 Dreiecke je Quellprimitive, max. 500.000 gespeicherte Vertizes / 160.000 aktualisierte Vertizes pro Frame, Base-Support und Bin-Referenzen ebenfalls begrenzt. Deferred-/unsupported-Zähler sind präsentationsseitige Restarbeit bzw. unveränderte unsichere Quelle, niemals bestätigte neue Spielfläche.

## Tatsächlicher CPU-/ECS-Nachweis

Fokussierter Test `examples/forest_global_building_frost_deform_cpu.rs::actual_roof_snow_shrinks_locally_and_icicle_retracts_without_shared_asset_changes`: **1/1 grün, 7,74 s**. Direct rustc in vorhandenem E:-Cache, ein Codegen-Worker, debug=0, ohne GPU; tatsächlicher Bevy AssetServer/GLTF-Loader und aktive WorldInstance aus echtem Asset-Stage, Seed42 R2000. 66 bestehende Modulregressionsfälle wurden mitkompiliert; in diesem Paket nicht erneut ausgeführt (vorangegangener E245-Szenenadapter hatte 67/67 grün).

- Echter Roof-GLB lokal: 154 vollständig geschrumpfte und 1366 unveränderte Roof-Vertizes; 1386 zusätzliche lokale adaptive Vertizes. 1698 Projektionen auf tatsächliche gepaarte Dachauflage, nur 10 ausdrücklich verifizierte authored Randdatumswerte. Max. numerischer Normaldickenfehler **0,000000015 m**, tangentiale Verschiebung **0 m**.
- Tatsächlicher Eiszapfen vollständig aus seiner unveränderlichen lokalen Befestigung reduziert, Sichtbarkeit/ContactTag bei Null sicher ausgeblendet. Andere Dachseite behält ursprünglichen Mesh-Handle und Werte. Opaque tatsächliches Material; Originaldach-, Eiszapfen- und gegenüberliegende Assets bleiben bytegleich bezüglich geprüfter Positionsarrays. Kein FrostSurface- oder Markenledger-Delta durch Präsentation.
- 17/8/12m Renderorigin-Rebase aktive Positionsdaten identisch; beim Clear originaler Asset-Handle/Visibility wiederhergestellt, eigene Handles entfernt. Historischer Wiederaufbau aus derselben bestätigten Markenautorität im verschobenen Renderframe bei dt=0 exakt identische lokale Dachpositionen (nicht neu eingefroren).
- Tatsächlicher nativer LOD0 → LOD1-Wechsel desselben stabilen Gebäudes bei 70m Observerbewegung: 101 klare/856 unveränderte Dachvertexwerte, neue Quelle unmittelbar bei dt=0 bereits geschrumpft, alter Instanzmesh-Handle freigegeben. Keine neue Ausgabe/Autoritätsänderung.

Rest-Gate: zentrale native Einbindung im echten globalen Spiel und Sicht-/Shader-/Koop-Prüfung aller Dachfamilien und Einzelobjektdetails; dieser Test behauptet keine GPU-Pixelabnahme. Andere Frostauflagen außerhalb Dach/First/Eiszapfen bleiben separate Präsentationsaufgabe. Temporäre CPU-Test-EXE entfernt.

## E245 – Stabile Trefferkoordinate auf bereits deformierter Geometrie

Der tatsächliche Raycast liefert weiterhin den nächstgelegenen sichtbaren Treffer, tatsächliche Distanz und Flächennormale; die SceneContactQuery ergänzt den vorhandenen Bevy-Dreiecksindex und originale baryzentrische Gewichte aus genau dem gewonnenen sichtbaren Dreieck. Keine zweite Strahl-/Flächenentscheidung, kein geratener Treffer. Bei einer tatsächlich deformierten BuildingShell wird die aktuelle Kompakt-Dreiecksindexfolge zusammen mit unveränderlichen Modellpunkten und den dazugehörigen veröffentlichten Live-Vertexkoordinaten als per-instance Rest-Provenienz installiert. Sie wird mit dem eigenen Mesh-Handle ersetzt/entfernt. Separater Marker erzwingt fail-closed bei fehlender Map.

Resolver prüft aktuelle aktive Root-/LOD-/Scene-/Mesh-Identität, ursprüngliches vorhandenes Asset, aktuelle Indexfolge und Live-Vertexwerte des gewählten Dreiecks, tatsächliche Frame-/Kindtransformation, endliche baryzentrische Gewichte und Rekonstruktion des wirklichen Live-Treffers innerhalb 1mm. Erst dann interpoliert er die unveränderlichen Modellpunkte. `ObjectFrostContact.site` ist der kanonische Restanker zur Frostmarke; `live_body_point` der tatsächliche aktuelle sichtbare Effekt-/Kontaktort, Distanz und Normale bleiben unverändert. Unveränderte GLB-/Cap-Objekte benutzen weiterhin ihre ursprüngliche Kontaktberechnung. Vertizes ohne eindeutiges Dreieckszeugnis werden bei deformierten Meshes nicht als beliebiger neuer Restkontakt interpretiert.

Zusätzlich `restore_object_marks_for_layout(layout, terrain, snapshot)` als gemeinsamer Validator für Fleet-/Checkpoint-Aufrufer: dieselbe real generierte Cell-/VegetationId- und tatsächliche place_village-/PlacementId-/Seed-Prüfung wie bisher im Checkpoint, kein Road-Objekt. Leerer Snapshot nur mit Revision 0 zulässig; die bisherige optionale kanonische Checkpoint-Darstellung darf weiterhin separat geprüft werden. Keine neue Ledger-/Wire-Feldrepräsentation.

### Fokusnachweis

Actual GLB/Bevy AssetServer/aktive WorldInstance, seed42-R2000, direkter E:-Cache, 1 Worker, debug0, ohne GPU: **1/1 grün, 8,77s**, zusätzlich **6/6 bestehende SceneContactQuery- und 4/4 SnowCoverage-CPU-Tests** grün. Tatsächlich erneut auf derselben sichtbaren Strahlbahn getroffen:

| Tatsächlicher Kontakt | Bewegung des sichtbaren Treffers | Fehler kanonischer Restanker |
|---|---:|---:|
| Teilgeschrumpfter Dachschnee | 0,06065329 m | 0,00000018 m |
| Teilgeschrumpfter einzelner Eiszapfen | 0,03897821 m | 0,00000043 m |

Zwei echte bestätigte visuelle Markierungen wachsen beim Wiederholen in exakt denselben Regionen; Markenzahl bleibt zwei, weder Versatz noch doppelter markierter Mittelpunkt. Diese gemessene reale Bewegung demonstriert den Grund für die vorherige Drift, wäre die Live-Koordinate erneut als Restkoordinate gebucht worden. Fehlende Map, fremde Instanz-Map und nicht propagierter Frame werden abgelehnt; tatsächlicher Rebase erhält Live- und Restanker; alte Map auf tatsächlich ersetztem LOD1 wird abgelehnt. Voller ursprünglicher Roof-/Eiszapfen-/historischer Rebuild-/LOD0→1-Nachweis bleibt unverändert grün. Restore-Helfer mit tatsächlichen Gebäude-IDs, leerer Revision 0, nichtkanonisch leerer Revision >0, fremdem Terrain/Seed geprüft. Die nachgelagerte zentrale native Effektintegration muss für aktuelle Partikel/FX den `live_body_point` verwenden. Keine GPU-Abnahme oder neue Boden-/Wallet-Quittung. Eigene temporäre E:-CPU-Testdateien entfernt.
