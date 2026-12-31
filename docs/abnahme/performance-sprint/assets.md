# Asset-Kosten: gemessene statische Inventur (Performance-Sprint)

Reservierung `PERF-ASSET-COST-AUDIT`, Board `2bfdcbe6`. Gelesen: tatsächlich vorhandener Standard-Staging-Baum `assets-632e07bb-perf` (632e07bb, 44 freigegebene Naturfamilien, drei LODs). **Keine Originaldatei verändert oder kopiert**. Kein HD-Owner-Bank-Paket, kein Cargo-/GPU-Lauf. Die Werte sind Inventar und geometrische Obergrenzen, nicht gemessene FPS, VRAM-Residenz oder Drawcalls. Mehrere Instanzen können denselben Mesh/Material-Handle gemeinsam benutzen; Schatten-, Depth- und Farbpass können dieselbe sichtbare Geometrie mehrmals verarbeiten. Frustum/HiZ kann sie pro Ansicht auslassen. Verbindliche Qualitätsreferenz bleibt Lasses aktuelles Spielbild.

## 1. Naturbank: Polygonreduktion ist gut, Primitivezahl ist der stärkere nächste Kandidat

Gemessen aus GLB Header, GLTF-JSON, `scene`-Wurzeln und rekursiver Node-Hierarchie. Für TRIANGLES: Index-Accessor-Count / 3, für nichtindexierte Primitive Position-Count / 3. Gezählt pro Meshinstanz auf jedem Scene-Node. Primitive sind getrennte Render-Meshanteile, nicht automatisch echte Drawcalls. POSITION-Accessor-Summen können den gleichen Accessor mehrfach zählen (z. B. Pilze: mehrere indexierte Teilflächen referenzieren denselben Positionsstream); deswegen hier auch die Summe unterschiedlicher POSITION-Accessor-IDs je Node. Auch die ist nicht gleich der Zahl tatsächlich referenzierter Vertices oder Vertex-Shader-Aufrufe.

| Stufe, 44 Familien je einmal | Dreiecke | Primitive | verwendete Material-IDs (je Modell) | POSITION je Primitiv | unterschiedliche POSITION je Node | GLB-Bytes gesamt |
|---|---:|---:|---:|---:|---:|---:|
| LOD0 | 146.386 | 398 | 349 | 435.455 | 320.805 | 12.015.260 |
| LOD1 | 78.738 | 377 | 339 | 239.175 | 166.821 | 6.413.292 |
| LOD2 | 39.532 | 338 | 304 | 110.550 | 90.240 | 3.579.192 |

Alle 44 Familien sind in der Dreieckszahl monoton fallend. Von LOD0 zu LOD2 **73,0 % weniger Dreiecke**, aber nur **15,1 % weniger Primitive** (398 -> 338). Alle 1.113 Natur-Primitivinstanzen in den 132 Modellen sind OPAQUE; keine doppelseitigen Naturmaterialien und keine eingebetteten oder externen Bildreferenzen. Standardnatur ist also kein offensichtlicher Textur-/Alpha-Overdraw-Kandidat. Die freigegebenen volumetrischen Bäume behalten! Zur Einordnung bei 500 residenten Pflanzen: rein hypothetischer gleichverteilter Mix aller 44 Familien nur in LOD2 ergäbe ca. 449.000 Dreiecke/3.841 Primitiveinstanzen vor Culling, nur LOD0 ca. 1,66 Mio./4.523. **Kein tatsächlicher Mix/Sicht-/Draw-Wert**. Erst Runtime-Zähler je Frustum, LOD und Renderpass klären die Relevanz. Die separat erzeugten Schnee-/Eiszapfenmeshes sind nicht in diesen GLB-Summen.

### Auffällige Familien

| Modell | Tris LOD0/1/2 | Primitive LOD0/1/2 | Kommentar |
|---|---:|---:|---|
| broadleaf_canopy | 10.356 / 4.350 / 2.662 | 8 / 8 / 8 | alle 8 Materialparameter bis auf BaseColorFactor exakt gleich |
| pine_b | 10.296 / 6.280 / 2.316 | 9 / 9 / 8 | LOD1 mit 61 % Dreiecken relativ teuer |
| pine_a | 9.932 / 6.126 / 2.272 | 9 / 9 / 8 | analog |
| frost_willow_c | 9.118 / 3.904 / 2.252 | 8 / 8 / 8 | Primitive gleich |
| pine_sapling | 8.920 / 5.664 / 2.140 | 9 / 9 / 8 | kleine Art, LOD1 mit 63,5 % noch vergleichsweise hoch |
| birch_b | 8.848 / 3.738 / 2.266 | 9 / 9 / 9 | Primitive gleich |
| bush_flowering | 4.988 / 3.758 / 2.084 | 12 / 12 / 12 | 42 % Dreiecke sogar in LOD2 |
| berry_bush | 4.650 / 3.166 / 1.944 | 11 / 10 / 10 | 42 % Dreiecke in LOD2 |
| fungus_low_mat | 2.832 / 1.740 / 696 | 25 / 25 / 20 | wenige Tris, aber bis 25 Materialien/Primitive; bereits COLOR_0 |
| twig_pebble_group | 1.044 / 576 / 256 | 22 / 22 / 17 | 4 Meshes, 5 Nodes, nur 12/12/9 Materialien |
| basalt_spire | 768 / 288 / 192 | 19 / 12 / 12 | LOD2 nur 3 Material-IDs, viele kleine Teilmesh-Knoten |
| stone_cluster | 648 / 288 / 144 | 18 / 15 / 12 | LOD2 nur 4 Material-IDs |

Materialvergleich der tatsächlich verwendeten IDs je Modell (JSON sortiert, `name`/`extras` ausgeklammert; zweite hypothetische Gruppierung zusätzlich ausschließlich `pbrMetallicRoughness.baseColorFactor` ausgeklammert):

| Stage | Material-IDs | exakt gleiche Renderparameter gruppiert | gleich außer BaseColorFactor gruppiert |
|---|---:|---:|---:|
| LOD0 | 349 | 327 | 173 |
| LOD1 | 339 | 317 | 166 |
| LOD2 | 304 | 299 | 153 |

Dies weist mechanisch eine Chance nach, aber **keine Freigabe zur Materialänderung**: `examples/support/forest_session_leaf_palette.rs:365-369` identifiziert die tatsächlichen Mesh-/Materialnamen; die Frost-/Ankerpfade und Doti/Claude-Assets haben stabile Verträge. Besonders geeignet wäre eine getrennte _render-only_ Kandidatenvariante mit Materialgruppen, bei exakt identischem PBR/Alpha/Emissive/Renderflags und gleicher Scene-/Materialsemantik. BaseColorFactor in linearem Farbraum präzise in Vertexfarbe übernehmen (bei vorhandener COLOR_0 korrekt multiplizieren, nicht überschreiben), exakte Farb-/Normal-/UV-/Cutout-/Silhouettenwerte prüfen, semantische Zuordnung separat erhalten. `broadleaf_canopy` hat keine Vertexfarben und bei jedem LOD acht gleichartige PBR-Faktoren, deshalb wirkungsvolles experimentelles Exemplar. `fungus_low_mat` hat bereits Vertexfarben in allen 25 Primitiven, 25 Material-IDs, 20 exakt gleiche PBR-Renderparameter-Gruppen bzw. nur 3 Gruppen ohne BaseColorFactor; Kandidat erst nach RGB/Emissive-Palette-Gleichheit. Wenn Namen für Frost/Kollision gebraucht werden, nicht zusammenlegen, bevor getrennte autoritative Zeugen nachgewiesen sind. Für Steine/Fungus zuerst Primitive-/Material-Reduktion statt sichtbare Details abzubauen.

## 2. Gebäude und Figuren: stärkster statischer Drawcall-Kandidat ist die Homebase

Aus allen 548 gestagten GLBs, je Scene und tatsächlichen Primitiven. Keine Aussage, dass alle gleichzeitig sichtbar sind.

| GLB | Dreiecke | Primitive | Material-IDs | Scene-Nodes |
|---|---:|---:|---:|---:|
| Homebase LOD0 | 223.958 | 306 | 55 | 333 |
| Homebase LOD1 | 122.582 | 301 | 53 | 329 |
| Homebase LOD2 | 57.942 | 274 | 53 | 313 |
| Hangar links LOD0 | 71.060 | 136 | 34 | 187 |
| Hangar links LOD1 | 38.424 | 134 | 32 | 216 |
| Hangar links LOD2 | 20.732 | 133 | 31 | 249 |
| Workshop links/rechts LOD0 (je) | 109.752 | 102 | 35 | 114 |
| Huette Baecker LOD0 | 76.768 | 58 | 38 | 106 |
| Huette Ausguck LOD0 | 72.632 | 56 | 37 | 99 |
| Huette Weber LOD0 | 71.712 | 54 | 36 | 93 |
| Spielfigur Host/Gast stehend LOD0 (je) | 132.462 | 45 | 29 | 43 |
| Spielfigur Host/Gast sitzend LOD0 (je) | 126.636 | 35 | 26 | 43 |

`src/forest_planet/global_homebase.rs:24` nutzt konkret **`homebase_lod0.glb`**. Auch `src/studio/cozy_menu/cabin.rs:23` verweist auf dieses LOD0, also unbedingt messen, ob ein inaktiver Menühintergrund in der Spielwelt noch eine Render- oder Shadow-View besitzt; keine unabhängige Welt/Simulation erzeugen. Das Homebase-LOD2 hat 74,1 % weniger Tris, aber nur 10,5 % weniger Primitive. Pro Base LOD0 allein 47 `Snow`-, 24 `Mint`-, 23 `Meadow`-, 22 `WoodDark`-, 18 `Moss`-Primitive. Hangar LOD0 enthält 21 `Steel`, 14 `Cream`, 12 `Trim`, 11 `Mustard`, 9 `collider_hidden`. In LOD2 **mehr** Knoten als LOD0. Ein ausgewiesener Render-/Transform-/Materialaufwand-Kandidat selbst bei wenigen Gebäuden.

**Priorität**: Homebase- und Hangar-Asset-Owner soll separate kompatible Render-LOD erzeugen, rein statische räumlich kohärente Teilobjekte desselben Materials zusammenfassen (z. B. pro Fassaden-/Dach-/Innenraumsektor, so dass Frustum/Innenwand-Occlusion nicht schlechter wird). Keine pauschale Komplettfusion des gesamten Gebäudes zu einem riesigen AABB! Tür-Lod/Pivot, Kollision, named anchors, Katze/Animation, Frostshell, Stufen und begehbare Flächen bleiben unverändert und stabil erreichbar. `collider_hidden` ist Namenshinweis und kein Nachweis echter Renderbarkeit: Runtime-Hierarchie/Kontaktpfad messen. Nur erwiesenermassen reine nicht sichtbare Collider aus Renderpass entfernen, nicht Massendespawn. Runtime-Homebase-Lod-Wechsel nur bei tatsächlich räumlich geprüftem normalem Zugang/Rejoin und mit vollständiger Asset-/Support-Vertrag-Abnahme. Ziel sind weniger Primitive/ECS-Entities bei **gleichen** Bildern, keine blind verkürzte Sichtweite. Auch Spielfiguren (45 Primitive/132k Tris pro LOD0) als sekundärer Kandidat für vorhandene unabhängige Render-LODs bei fremden Avataren offen halten; Skelett, Animation, First-person Hand, Marker und Koop bleiben gleich.

## 3. Textur-/VRAM-Inventur

Alle 324 Stage-Bildpfade (PNG/JPEG etc., Dimensionen aus Headern) lesbar. PNG-Dateigröße zählt nicht direkt zum GPU-Verbrauch. Hypothetische vollständige RGBA8-Mipkette: Summe 4*w*h je Stufe bis 1x1, ungepackt, pro Pfad separat. Keine Annahme, dass alle Inhalte geladen sind, diese GPU-Formate benutzen oder vollständig mipmapped sind. Embedded GLB-Bilder sind in der Bilddatei-Tabelle nicht enthalten.

| Gruppe | Pfade | Datei-Bytes | bedingte RGBA8+Mips-Bytes | Anmerkung |
|---|---:|---:|---:|---|
| alle staged Bilder | 324 | 38.102.301 | 462.978.000 (~441,5 MiB) | 312 eindeutige SHA256 -> dedup-Bedingung ~425,5 MiB |
| echte externe GLB-Bildpfade | 74 | 13.354.013 | 178.956.872 (~170,7 MiB) | 62 eindeutige SHA256; 56 x 512², 18 x 1024²; alle Referenzen vorhanden |
| forest/claude/ alle Bilder inkl. Effekte | 98 | 27.025.604 | 359.311.944 (~342,7 MiB) | 98 eindeutige SHA256 |
| forest/nature/ | 0 | 0 | 0 | Standardnatur nutzt keine Bildtexturen |

186 eingebettete GLB-Bildreferenzen in 548 GLBs, nicht in dieser Tabelle aufaddiert. Größte externe Stage-Datei-Pixelgruppen: `studio/skybox-probe/cloud-relief.png` 4096x768 -> 16 MiB bedingt; `tool_vfx/frames.png` 1536x1920 -> 15 MiB; `forest/claude/effekte/kaminfeuer.png` 1536x1024 -> 8 MiB; `ui/alw/foundation/logo.png` 1774x887 -> 8 MiB und `plaque-ivory.png` 2152x526 -> ca. 5,75 MiB. Keine dieser fünf Dateien ist als externer GLB-URI referenziert; das bedeutet **nicht** unbenutzt (UI, VFX, Wetter). Aus 548 GLBs 539 eindeutige SHA256, 440.112.084 Datei-Bytes insgesamt gegenüber 430.221.740 dedupliziert. Doppelte bytegleiche Hand-GLBs unter `models/player/` und `forest/claude/figur/` sind größter Pfad-Duplikationsanteil (~9,18 MB vier Hände). Keine Aliaslöschung: relative URI, Hand-/Host-/Gast-Verträge und gegebenenfalls unabhängige Runtime-Handles prüfen.

Nächster Schritt: tatsächliche aktive GPU-Image-Formate, Zahl/Abmessung geladenen Bildhandles, Mesh- und Material-Handle-Nummern, Render-Targets (MSAA/HDR/Depth, Shadow Cascades) und RenderGraph-/GPU-Allocator-Werte erfassen. Bei echten Engpässen zuerst Texturaliases/gleiche Materialhandles und deaktivierte Preview-Rig-Residency prüfen. Offline komprimierte Mips/BCn-KTX2 nur als eigener Vergleich (sRGB, Normal/ORM lineare Kanäle, Alpha, keine pixelige Holz-/Schneekante), nicht einfach Auflösung senken. Keine Messung rechtfertigt derzeit, Naturtexturen zu verkleinern; sie sind gar nicht vorhanden.

## 4. Schatten, Sichtbarkeit und Abnahme

- `global_vegetation_caps.rs` und `global_vegetation_icicles.rs` markieren ihre erzeugten Meshes bereits `NotShadowCaster`. Diese Schatten erneut abzuschalten gewinnt hier nichts. Andere Schattenwerfer können sichtbar sein, obwohl der Mesh selbst hinter der Kamera liegt; keine Camera-Cone-Filter auf Kollisions-/Frost-/Shadow-Authority. Echte Bevy-Sichtbarkeits-/LOD-/Shadow-Pass-Zähler aus dem bestehenden Kandidaten messen (siehe `culling.md`).
- Separate Maßnahme für Kleinteile/Fern-LOD erst bei tatsächlich objektiv unsichtbarem Schattenunterschied und Renderpass-Performance-Gewinn. Bevy 0.20.1 OcclusionCulling opt-in, DepthPrepass-Voraussetzung und echter GPU-Support müssen erfüllt sein. Kein optimistischer Default.
- Wichtigster sinnvoller Vergleich: identischer Seed/Tag/Wetter/Kamera bei Homebase, Waldweg, Nah-/Fern-LOD-Übergang, 180-Grad-Drehung, zwei Koop-Spieler; jeweils still und echtes Auftauen. A=zugelassene Originale, B=visuell gleichwertiger Kandidat mit gruppierten Primitiven. Gleiche Auflösung/Profil/Renderer, reale CPU- und GPU-Framezeiten P50/P95/P99, 1%-Lows, Frustum-Kandidaten, tatsächliche Drawcalls/Dreieckszahl pro Renderpass und Mesh/Texture-Memory; Warmup und Ladeframes separat. Sichtprüfung vor/nach unveränderten Modellen, Pflanzenfarben/Frost, Katzendetails, Türen, begehbare Bereiche, Schnee- und Schattenkanten. Keine Änderung an Gameplay-IDs, Frostflächen/Progression, Collision oder Save/Rejoin akzeptieren. Erst nach echter Vergleichsprüfung produktiv umschalten.

**Befund**: Statt die optisch gelungenen Bäume, Häuser oder Schneekanten pauschal low-poly zu machen, zuerst Primitive-/Material-/Handle-Anzahl reduzieren, stabile räumliche Cullbarkeit und bereits vorhandene LOD-Selektoren nutzen. Statischer Audit ist abgeschlossen, keine native Abnahme behauptet; konkrete Assetänderungen bleiben bei Eigentümern und benötigen disjunkte Reservierung, Baseline-Bilder und native Vergleichsmessung.
