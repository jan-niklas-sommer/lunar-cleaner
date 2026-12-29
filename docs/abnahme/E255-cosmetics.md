# E255 – echtes Rauch- und Schornstein-Witness

**Status: Quellcode, native Anschluss-/Sichtprüfung offen.** Kein Assetumbau,
kein zweites Partikelsystem, keine Spielstands-/Fortschrittslogik, kein CPU-
Test, Build oder GPU-Lauf. Die bereits vorbereitete E255-LivingNature-
Darstellung verwendet nun nur den tatsächlichen Original-Cosmetic- und
Schornsteinzustand. Normale Vegetation, Baumschnee und feste Wände behalten
ihre vorhandenen Hitbox-/Kontaktregeln unverändert.

## Tatsächlich inspizierte Quelldaten

Original GLB JSON-Header in `art/claude-cozy/villages/haeuser/` gelesen, alle
6×3 Basis- und 6×3 Frost-LOD ohne Neu-Export. Angeheftete Laufzeit-Aliase aus
`global_decor_render::building_paths`: `forest/claude/villages/haeuser/huette_…_lodN.glb#Scene0`
und `_frost_lodN.glb#Scene0`. In sämtlichen 18 Basis-GLBs `Root/Rauch_0..3`,
je ein Mesh-Primitiv `Mesh2/Primitive0` bis `Mesh5/Primitive0`, Material
`Snow`, keine authored Kinder. Die echte Bevy-GLTF-Importer-Hierarchie hängt
jedes Mesh-Primitiv als einzelnes Kind unter den jeweiligen benannten Node.
Alle vier Rauchknoten besitzen das gleiche tatsächliche Schornstein-
Restzentrum je Modell. Kein Rauchknoten in Frost-GLBs. Authored `Leben`
animiert Rauchtransformationen, nicht seine Sichtbarkeit; die E255-Bewegung
bleibt bei aktivem AnimationPlayer weg und die eigenen Knoten bleiben
außerhalb unseres bestätigten Fensters verborgen.

| Hütte | Frost-Schornstein Mesh-IDs (in allen drei LODs, Primitive0) |
| --- | --- |
| Ausguck | 24–27 |
| Bäcker | 24–27 |
| Fischer | 18–21 |
| Förster | 14–17 |
| Kräuter | 15–18 |
| Weber | 12–15 |

Die vier exakt benannten `Frost_Kaminkopf_00..03` liegen unabhängig zur
realen gerenderten Kaminkopf-Basis. Geprüfte GLB-Positionen und Y-Extent
entsprechen dem vorhandenen Gebäude-Normal-Schrumpf-Datum (kleine Schneepolster,
keine bewegliche Rauch-Geometrie). Kein allgemeines Präfix zur Ausnahme
anderer Modelle. Ihre tatsächlich gepaarte solide Stütze bleibt Pflicht
beim vorhandenen Verformungssystem; fehlende Stütze oder Quelle ergibt
keinen vorgetäuschten Freizustand.

## Einbaupfade (einziger vorhandener Native-Owner)

- `global_frost_scene::cosmetics::prepare_authored_smoke(world, scene)` in
  `prepare_native_decor` **nach** realem Asset+WorldInstance-Ready und **vor**
  dem allgemeinen SolidBlocker-Tagging. Nur unveränderte tatsächlich
  katalogisierte Basis-GLB-Pfade samt Scene0, originale Mesh-Assetpfade und
  -Handles, Root/Slot/Eigentum/LOD, vier eindeutige direkte Rauch-Leaf-Meshes
  werden gemeinsam vorgeprüft. Daraus folgen private Beweiskomponenten,
  Hidden auf originalen Rauch-Nodes und `Ignore` ausschließlich auf den
  vier tatsächlichen Primitiven. Keine Modifikation des GLB oder gemeinsam
  genutzter Mesh-/Materialassets. Bei Err: vorbereiteten Zustand nicht setzen,
  bekannte Hütte bleibt pending/hidden. Alle anderen Modelle geben 0 zurück.
- `global_frost_scene::cosmetics::smoke_scene_ready(world, scene)` in
  `native_decor_gate` (zusätzlich zu allen bisherigen Assets-/Kontaktregeln).
  So kann ein fehlerhafter oder teilweise geladener Original-Rauchsatz nicht
  als unbeabsichtigtes sichtbares Dekor in die Welt gelangen. Das vorhandene
  SolidBlocker-Setup belässt die exakt gesetzten Ignore-Tags. Gebäude-
  Frostsammlung und bestehende Paired-Basis-Supportsuche überspringen nur
  diese noch tatsächlich nachweisbaren Rauch-Primitiven.
- `GlobalBuildingFrostDeform` erkennt ausschließlich die vier exact
  `Frost_Kaminkopf_00..03` des wirklich gepaarten Original-Frost-Assets.
  Dieselbe unveränderte Read-/immutable-Rest-/Coverage-/Deformationslogik
  wie echte Dachschneeoberflächen, keine neue physische Maske. Aktuelle
  Sichtbarkeit, aktive Scene+LOD, echte unterstützende Basis-Dreiecke und
  bestehende Marks bleiben obligatorisch. `chimney_clear(world,decor,marks,
  id)` prüft das reale Paar aus derselben stabilen Hütte, exakt aktuellem
  bestätigten Marks-Stamp und alle vier eindeutigen wirklichen Quellen:
  eingesetzter eigener Mesh-Handle, echter kompletter Hidden/Ignore-Zustand
  des Deformationsowners, alle Vertex-Ziele Null und sichtbarer Schmelzverlauf
  abgeschlossen (keine alten/deferred Reads, keine veralteten Marks). Das ist
  die Schornstein-Freigabe, nicht bloß Kontakt mit der Hütte oder ein Village-
  Prozentwert.
- `GlobalLivingNature::sync(world, decor, authoritative_frost, input,
  story, canopy_exposed, &building_deform, confirmed_marks)`: Eingabe aus dem
  selben tatsächlichen `ForestWeatherFrame` E264 (`nature_wind_body_mps`,
  `visual_time_s`) und aktuellem Pilot/LocalFrame. E248s bestätigter
  `GlobalStoryAdapter::village(id)` oder authentifizierter
  `GlobalStoryView::village(id)` liefert `habitable`, keine geschätzte
  Fortschrittsanzeige. `building_deform` und `confirmed_marks` sind dieselben
  ausgeliehenen Owner, die unmittelbar vorher die tatsächlich aktive
  Szene synchronisiert haben. Keine erfundene lokale Freigabe-Closure für
  Schornstein. Bei fehlender Bestätigung, Frost, falschem/ausgetauschtem LOD,
  Pause-/Entfernungs-/Qualitätsgrenze oder anderer aktiver Animationsautorität
  bleiben/schalten die geprüften Rauch-Nodes Hidden, ohne fremde Transformation
  zu überschreiben. Nur freigegebene echte Rauch-Nodes bewegen sich mit
  vorhandener body-stabiler Wind-/Phasenfunktion, maximal 4 pro Hütte. Der
  E248-Presenter bleibt alleiniger Owner der warmen Innenlichter. Beim
  Session-Ende/Autoritätsausfall `GlobalLivingNature::clear(world)` aufrufen.
  `canopy_exposed` nur aus echter bestehender Baumschneeautorität; andernfalls
  false. Vegetation wird hier bewusst nicht in Ignore umgetaggt.

## Restabnahme

Native Integration der vorstehenden drei tatsächlichen Aufrufe im einzigen
Session-Entry; E264 echter zeitlicher Wind/Frame und E248 echter Story-Read,
Ausfall-/Gast-/LOD-Transitionen. Sichtprobe: eingefrorene Hütte ohne Rauch,
Schornstein bleibt fester, tatsächlich treffbarer Frostkörper; vier echte
Rim-Snow-Patches tauen über den vorhandenen Effekt ab. Auch nach freiem Boden
und habitable Village solange kein Rauch, bis alle vier Stücke wirklich weg
sind; dann aus der Originalposition, im richtigen Wind ohne Z-Fighting und
Geisterblocker. Fehlende Stütze/Quellnode oder Fremd-LOD muss Rauch verhindern;
Wände/Dach/Baum-Hits unverändert. Kein fertiger Sicht-/Akustiknachweis oder
E255-Abschluss vor diesen tatsächlichen integrierten Nachweisen.

Statische QA: Schornstein-Deform Enrollment nur bei exakt paired_cabin bestaetigter Base/Frost/LOD-Szene. Historische/unvorbereitete Base mit sichtbarem Rauch bleibt unveraendert. Keine native Pruefung.
