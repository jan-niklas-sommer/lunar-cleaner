# Kuratierter Weltatlas: versionsgebundene Map-Anbindung (WORLD-ATLAS-CORE)

## Verantwortung

`src/forest_planet/world_design.rs` ist der gemeinsame, strikt versionierte TOML-Loader für die kuratierten Größenkarten (`assets/world_design/planet_small.toml`, später Medium/Large). Die bestehende E244 `ForestLayout` und E242 `ForestTerrain` bleiben **einzige** Quelle für Siedlungsposition, Straßen, Relief und Biome; E243/E248 behalten Frost, Karte und Story. `src/forest_planet/global_map_adapter.rs` besitzt die optionale reine Anzeige-Metadatenbindung. Keine Änderung an `global_map_ui.rs`, Spielstand, Transport, Frost, Fortschritt, Asset-Spawn, Kollisions- oder Render-Geometrie. Die Konstruktionsanbindung ist seit dem unten dokumentierten Auto-Bindungspass produktiv im bestehenden Map-Adapter; der Hauptagent/Doti verbindet die Namen mit dem vorhandenen UI, kein zweiter Kartenowner.

## Schema V1 und verifizierte Bindung

- Rootfelder `version=1`, `size="small"|"medium"|"large"`, `seed=u64`, `radius_m=f64`, `village_count`, `title`, `theme`, `[[villages]]`, optional `[[landmarks]]`.
- Dorf `id=u32` (actual `VillageId`), `name`, `role`, `description`, optional `direction=[x,y,z]`. Landmarke `name`, `kind`, `description`, erforderliche echte Body-Richtung und optional `village_id=u32`. `role`/`kind` sind begrenzte nichtleere Beschreibungstexte, keine starren Rollenlisten oder Gameplay-Berechtigungen: neue Medium-/Large-Landschaften dürfen andere Labels verwenden. Originales generiertes Home-Village ist durch `is_generated_home` aus tatsächlichem `VillageAnchor.is_homebase` bekannt; ein explizit falscher `role="homebase"` auf einem nicht-Home-Anker wird abgelehnt. Anzeige dieses Dorfs ist nicht identisch mit ausgewählter separater NormalHomebase.
- Begrenzung auf 256 KiB Text, 128 Dörfer und 384 Landmarken (genügend 120/41 bei Large); dokumentierte Textgrenzen 96 Unicode-Zeichen für Namen, 64 Rollen/Kinds, 1200 Beschreibung/Theme. Unbekannte TOML-Felder, ungültige Version/Größe/Kapazität, NaN/Inf, nicht-normierte Vektoren, leere/Control-/duplizierte Labels (case-insensitive), doppelte IDs und fremde Landmark-Dorf-IDs werden ausdrücklich abgelehnt. Village- und Landmark-Namen sind gemeinsam eindeutig.
- `WorldDesign::from_toml(&str)` prüft Dateiform strukturell. Keine Map erhält bereits durch Parsing Labels. `GlobalMapAdapter::attach_world_design(&WorldDesign)` prüft das **tatsächlich konstruierte** ausgewählte Recipe, den aus bestehender `ProgressWorldId` übernommenen Seed, tatsächlichen `radius_m`, tatsächliche Village-Anzahl, Recipe und tatsächliche Default-Terrainparameter des bezeugten V1. Unpassende andere Größe/Seed/Legacy sind `Ok(false)`: keinerlei Labels. Gleiche Größe+Seed, aber falscher Radius/Recipe/Terrain/Count oder fehlende/fremde IDs/Direktionen sind `Err`, nicht angenähert oder still ersetzt. Genau eine bijektive Zuordnung der echten IDs, jede mitgelieferte Richtung innerhalb `1e-8` Body-Einheiten zum originären Anker; bei fehlender Richtung wird originärer `VillageAnchor.direction` verwendet. Alle Dorfwinkel stammen daher **immer** aus dem echten Layout. Landmarken haben validierte Einheitsvektoren, kleine Rundung wird auf Länge 1 normalisiert, `village_id` nur gegen tatsächliche IDs geprüft; sie behaupten allein weder Kollisionsfreiheit noch vorhandenen Steg/Renderer-Spawn/Schmelzfortschritt oder begehbare Route. Die jeweiligen Design-Witnesses in den Größe-Dokumenten belegen tatsächliches Gelände und Wegeverbindungen. Der ursprüngliche V1-Bindepass lehnte V2 zunächst ab. Der nachfolgende Auto-Bindepass erlaubt nur die ausdrücklich kuratierte V2 mit nachweislich unveränderten physischen Profilbegriffen und vollständiger echter Village-ID-/Richtungsprüfung. Unbekannte weitere Versionen oder fremde Profile werden nicht anhand von Radius erraten.
- Die Map besitzt danach `Option<BoundWorldDesign>`; einmal erfolgreich installiert ist kein Austausch erlaubt. Fehler installen keinerlei Teilmenge. `BoundWorldDesign` kann nicht direkt deserialisiert werden. Gebundene Datensätze nur als unveränderliche Referenzen, sortiert nach tatsächlichen `VillageId`; O(log V) Lookup pro explizitem Labelzugriff ohne Allocation. `GlobalMapFrame` selbst bleibt unverändert, keine Labelkopie/extra Scans oder Kosten in `frame()`, `host_frame`, `guest_frame` oder `frost_probes()`. Bei normalen Frames ohne explizite Labelabfrage exakt kein neuer Laufzeitcode. Bindung höchstens einmal beim Erzeugen einer Karte, O(Datensatzbytes + (V+L) log V), V <= 128, L <= 384; kein Planet-Scan, keine Asset-Neuladung.

## Historischer manueller Call-Contract des ersten Loader-Passes

Dieser Abschnitt dokumentiert die ursprüngliche Übergabe; der nachfolgende Auto-Bindepass ersetzt die Notwendigkeit eines manuellen Calls in den normalen Konstruktoren.

Das Modul ist als `global_map_adapter::world_design` direkt in vorhandenen Standalone-Map-CPU-Einstiegen enthalten (kein neuer `mod` in jedem Beispiel). Durch Root kann in den bestehenden Produktions- und Gast-Map-Konstruktoren eine gemeinsame Hilfsfunktion genutzt werden. Der Auswahl-/Generator-Owner bestimmt vorher echte `size`/Seed/Recipe und konstruiert dieselbe bestehende Karte. Nach Erstellen **genau dieser** Karte:

```rust
use global_map_adapter::world_design::{WorldDesign, DesignSize};
// Alle drei TOML-Dateien erst nach ihren tatsächlichen Übergaben in den Build aufnehmen;
// alternativ exakt verifizierte Stage-Dateien einmalig lesen, niemals pro Frame.
let small = WorldDesign::from_toml(include_str!("../assets/world_design/planet_small.toml"))?;
// Root wählt nur das zur tatsächlichen Auswahl passende Datenpaket (Medium/Large analog).
let installed = adapter.attach_world_design(&small)?;
if !installed { /* bewusst kein kuratiertes Label, altes UI-Verhalten */ }

if let Some(atlas) = adapter.world_design() {
    // UI liest bestehendes Atlas-Objekt, keine Neuerzeugung eines MapFrame.
    let title: &str = atlas.title();
    let landmarks = atlas.landmarks();
    // Bei Karten- oder Dorfstatusanzeige: der tatsächliche MapVillage.anchor.id
    // bleibt die Identität; Name nur als Text, Progress aus MapVillage.presentation/remaining.
    if let Some(label) = adapter.village_design(actual_village_id) {
        let title: &str = &label.name;
        let body_direction = label.direction;
        // label.is_generated_home ist nicht adapter.homebase_direction() bei detached Main Base.
    }
}
```

Das `include_str!` Beispiel ist relativ zu `examples/forest_planet_global_play.rs`, nicht zu diesem Dokument; nur hinzufügen, sobald tatsächliche versionierte Artefakte lokal im zentralen Sparse-Checkout vorhanden sind. In diesem Worktree wird *keine* noch fehlende Medium-/Large-Datei eincompiliert. Für `WorldDesign` ist ein einmaliger Catalog-Cache (z. B. `OnceLock` mit 3 geprüften Datensätzen) zulässig; wähle nach realer Größe/Seed, nicht Dateiname oder geratenem Radius. Bei Runtime-Dateien muss Asset-Manifest exakte Dateien/Hashes und atomare Verpackung abdecken; Compile-Time-Einbettung bindet Metadaten direkt an EXE-Buildfingerprint. Keine beliebigen untrusted Dateien aus Save/Netz/Spielerinput laden. Zentraler Einstieg kann bei fehlender passender Kulisse sauber denselben Legacy-UI-Wert nutzen, aber fehlerhafte passgenaue Design-Datei sichtbar im Log/UI melden und Quality-Gate offen halten. Bestehende `new_with_normal_homebase`-Pfade lassen `homebase_direction`/`homebase_village` unangetastet; auch Gast darf Metadaten nur nach tatsächlicher bestätigter Weltidentität binden. Keine Änderung des Host-/Guest-Story-Layouts oder neue Netzwerkdaten.

## Abnahme dieser Quelle, verbleibende Gates

- Direkter vorhandener Rustc-Cache mit originalen `terrain/layout/planet_size/thaw` sowie Bevy-math/fastnoise/serde/toml/postcard, ohne Cargo/GPU. 6/6 tatsächliche Loader-Regressionen in `world_design::tests` (2,24 s) und 1/1 separater echter Small-Datensatztest (2,35 s) **grün**: `PlanetSizeProfiles::from_toml` des Balancing, Small/seed42, Original-`ForestLayout`, all 6 IDs, 7 Landmarken, Sonnenquell121, Birkenhain660, tatsächliches Home-Flag und exakte Richtungen. Test-Harness schrieb keine Save/Spiel-Datei und wurde nur temporär als CPU-Test-EXE gebaut. Früherer Compileversuch fehlte direktes 26.12.-Cache-`postcard` (nur importierte `thaw`-Tests), korrigiert ohne Quellenänderung.
- Zusätzlich **1/1 echter Map-Adapter-Test grün** (2,21 s): vorhandener `examples/forest_global_map_cpu.rs` Test-Einstieg mit echten Bevy-0.20.1-Cache-Rlibs, direkt rustc, lokal vorhandene Windows-Importbibliotheken (`windows_x86_64_gnu-0.52.6/lib`, `winapi-x86_64-pc-windows-gnu-0.4.0/lib`) und unverändert aus HEAD lesbar gemachtes `docs/abnahme/E129-E130-station-authoring.toml`. `curated_atlas_map_tests::curated_names_leave_real_map_story_frost_and_anchors_unchanged` bestätigt atomare Ablehnung, anschließende erfolgreiche Bindung, identische echte Homebase-Flags/Position, Village-/Road-Slice-Pointer, exakt gleiches canonical Frost-Probe-Array und gesamtes Host-MapFrame (einschließlich Story- und Fortschrittsdaten), keine zweite Bindung. Gesamt 8/8 gezielte tatsächliche CPU-Tests. Weitergehenden Medium-/Large-/V2-/Koop-/UI-Test erst nach aktuellen Runtime-/Asset-Paketübergaben im Hauptteam abnehmen. Keine native Sicht-, Audio-, Performance- oder Produktfreigabe. E250 bleibt offen.

## Folgepaket auf 4dedc3f9: echte eingebettete Atlasbindung V1 + explizit kuratierte V2

Nach Übergabe aller drei echten Dateien in Main sind Small **Funkeltau** (6/7), Medium **Taukranz** (24/10) und Large **Die Weite der sechs Haine** (120/41 Dörfer/Landmarken) per `include_str!("../../assets/world_design/planet_*.toml")` direkt in `world_design.rs` gebunden. Die Assets müssen beim **Build** exakt aus Git vorhanden sein; keine Runtime-Stage-Manifestlücke und kein Nachladen von lokalen Save-Dateien. Die EXE bindet das tatsächliche Atlas-Asset durch ihren Build-Hash. Die drei TOML-Dateien wurden als identifizierte Originale gelesen, keines aus einem fehlenden Template erfunden. Dateischema bleibt `version=1`; davon getrennt sind `SelectedPlanetRecipe.version=1` und ausdrücklich `=2` (bestehendes `PlanetSizeProfile::with_curated_layout()`).

`DesignSize::witnessed_recipe` bindet nicht nur Größen-ID und Radius, sondern die real bezeugten unveränderten Begriffe als **Kompatibilitätsprüfung**. Der Generator bekommt seine physikalischen Werte weiterhin ausschließlich vom gespeicherten `PlanetSizeProfile`/Balancing; die hier geprüften Konstanten sind eine Gegenprüfung des Atlas-Witnesses, keine alternative Quelle für Geometrie, Preise oder Fortschritt:

| Größe | R m | Face raster | Graph-Face | Dörfer | Zusatzlinks | Vegetation Subdivision |
|---|---:|---:|---:|---:|---:|---:|
| Small | 1000 | 131072 | 28 | 6 | 2 | 8 |
| Medium | 2000 | 262144 | 56 | 24 | 5 | 8 |
| Large | 6250 | 1048576 | 128 | 120 | 16 | 11 |

Default-Terrainsettings und echte Biome-Rezeptversion sind zwingend. Für V1 und V2 gilt ausschließlich der bezeugte Seed42 des eingebetteten Katalogs. `bind_embedded(selected,actual.seed,radius,terrain_settings,actual_villages)` überspringt fremde Legacy-/Seed-/Profilkombinationen noch **vor** Parsing. Nur die tatsächlich ausgewählte Größe wird einmalig bei Konstruktion verarbeitet und danach gegen **jede** reale Village-ID/Richtung gebunden. V2 ist keine automatische Migration: es muss bereits der vom tatsächlichen `ForestLayout` stammende explizite Marker vorliegen. Falsche/geänderte V2-Dorfanker würden strikt abgelehnt. Keine dynamische Änderung des Recipe-Markers, des gespeicherten Seeds, der Fallback-Welt, des `ProgressWorldId` oder der Reise-/Homebase-Pfade.

`GlobalMapAdapter::new` ruft nun `bind_embedded` einmal am Ende der tatsächlichen Kartenkonstruktion auf. `new_with_normal_homebase` geht bereits durch `new`; daher bleibt die wirkliche separate Heimatbasis unverändert und die Village-ID **nicht** das substituierte Navigationsziel. Host/Solo sowie Gast, sobald deren bestehender Map-Konstruktor eine bestätigte Welt erzeugt, lesen dieselben eingebetteten Namen. Die Konstruktoren bleiben auch bei fehlerhafter optionaler Präsentation nutzbar: passende Recipe aber ungültige Katalogdaten → `WORLD_DESIGN_REJECTED seed=...` in realer Prozessausgabe, atomar **keine** Namen, niemals Teilzuordnung; fremde Profile → keine Labels ohne Fehler. Offene/nicht native getestete Qualitätsgates werden dadurch nicht bestanden. `attach_world_design` bleibt für explizite Preview/Test-Daten verfügbar, darf jedoch eine schon korrekt gebundene Karte nicht ersetzen. Andere Konstruktoren, Renderer, UI, Frost- und Story-Serialisierung wurden nicht verändert.

### Doti UI-Handoff (einzige Darstellungsschicht)

```rust
// Adapter ist dieselbe bereits existierende tatsächliche Karte.
if let Some(atlas) = adapter.world_design() {
    let planet_title = atlas.title();         // &str, keine Kopie
    let visual_landmarks = atlas.landmarks(); // &[LandmarkDesign], immutable
}
let actual_id = map_village.anchor.id;
let label = adapter.village_design(actual_id).map(|d| d.name.as_str());
// Falls None: bisheriges Dorf-Label unverändert, kein geratenes VillageId oder Name.
// map_village.presentation / remaining / bearing bleiben exakt die vorherigen Werte.
// atlas.landmarks(): name/kind/description/direction/village_id sind Orientierungsdaten;
// niemals Story-Zähler, automatisch erworbene Reisepunkte oder neue Markierungen für fremde Welten.
// Verwende weiterhin adapter.homebase_direction()/homebase_village() für Heimatnavigation,
// nicht VillageDesign.is_generated_home (dies ist nur das tatsächliche ursprüngliche Dorf).
```

UI darf Namen auf bestehendem Karten-/Quest-/Restanzeigepfad nutzen. Landmark-Sichtbarkeit und Refresh wie bisher in der bounded UI-Cadence; kein Scanner pro Frame über 120 Dörfer, keine Atlas-Kopie pro Update. Für lookup `village_design` binär O(log V) ohne Allokation, `world_design`/`landmarks` direkte Referenz. Optional IDs und physische Landmarkenposition sind reine Information; begehbare Route/Steg/Spawn ist in den einzelnen Weltdesign-Witnesses weiterhin gesondert nachzuweisen. Kein neuer globaler Asset-Stager nötig, native EXE muss allerdings nach dem Quell-/Asset-Merge tatsächlich gebaut werden.

Neue Tests: `embedded_catalogues_are_bounded_unique_and_actual_small_v1_v2_match` prüft alle echten Kataloge, 6/7,24/10,120/41, echt gebundene Small-ID/Richtungs-Bijection für V1/V2, Ablehnung fremder Recipe-Terme, Legacy/Seed, Fehl-ID. Der bestehende `curated_names_leave_real_map_story_frost_and_anchors_unchanged` prüft nun **zuerst** die automatische Konstruktorbindung an `Funkeltau`/Sonnenquell121/7 Landmarken, dann wie zuvor invariantes echtes HostMapFrame/Frost/Anker und atomare manuelle Fixture-Bindung nach ausdrücklich testinterner Entfernung der bereits geprüften Metadaten. Keine zusätzliche Produktions-API zum Ersetzen von Metadaten geschaffen. Echte große Layoutgeneration koordiniert mit PERF-MEMORY/WORLD-RECIPE-Prüfer, um dieselbe reale Layout-/V2-Witness einmal zu verwenden, nicht zwei CPU-schwere Parallelgenerierungen. Native Map-UI/Koop/Save und Bild-/Performance-Abnahme bleiben zentral offen.

**Tatsächlicher Folgepaket-Test:** 8/8 gezielte Rust-CPU-Tests grün (vorhandener `examples/forest_global_map_cpu.rs` als isolierter Test-Einstieg, gecachte Bevy-/Fastnoise-/Serde-/TOML-/Postcard-/Windows-Importbibliotheken, kein Cargo und keine GPU). 7 Loader-Tests in 2,28 s (alle drei echten eingebetteten Dateien, Normen und IDs, V1/V2-Kompatibilität/Foreign-Fälle), 1 tatsächlicher Map-Konstruktor-Test in 2,45 s mit automatisch gebundenem Funkeltau, echtem Frost-/Story-Frame-Vergleich und unveränderten Navigationsankern. Der dazugehörige temporäre CPU-Testbuild ist entfernt. Die separate tatsächliche V2-Layoutgeneration aller drei Größen ist beim koordinierten Rezept-Prüfer in Arbeit; zusätzliche Large-Generation bewusst nicht gestartet.
