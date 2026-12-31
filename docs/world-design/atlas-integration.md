# Kuratierter Weltatlas: versionsgebundene Map-Anbindung (WORLD-ATLAS-CORE)

## Verantwortung

`src/forest_planet/world_design.rs` ist der gemeinsame, strikt versionierte TOML-Loader für die kuratierten Größenkarten (`assets/world_design/planet_small.toml`, später Medium/Large). Die bestehende E244 `ForestLayout` und E242 `ForestTerrain` bleiben **einzige** Quelle für Siedlungsposition, Straßen, Relief und Biome; E243/E248 behalten Frost, Karte und Story. `src/forest_planet/global_map_adapter.rs` besitzt die optionale reine Anzeige-Metadatenbindung. Keine Änderung an `global_map_ui.rs`, Spielstand, Transport, Frost, Fortschritt, Asset-Spawn, Kollisions- oder Render-Geometrie. Der Hauptagent verbindet die Daten mit dem vorhandenen UI und den vorhandenen Konstruktoren, kein zweiter Kartenowner.

## Schema V1 und verifizierte Bindung

- Rootfelder `version=1`, `size="small"|"medium"|"large"`, `seed=u64`, `radius_m=f64`, `village_count`, `title`, `theme`, `[[villages]]`, optional `[[landmarks]]`.
- Dorf `id=u32` (actual `VillageId`), `name`, `role`, `description`, optional `direction=[x,y,z]`. Landmarke `name`, `kind`, `description`, erforderliche echte Body-Richtung und optional `village_id=u32`. `role`/`kind` sind begrenzte nichtleere Beschreibungstexte, keine starren Rollenlisten oder Gameplay-Berechtigungen: neue Medium-/Large-Landschaften dürfen andere Labels verwenden. Originales generiertes Home-Village ist durch `is_generated_home` aus tatsächlichem `VillageAnchor.is_homebase` bekannt; ein explizit falscher `role="homebase"` auf einem nicht-Home-Anker wird abgelehnt. Anzeige dieses Dorfs ist nicht identisch mit ausgewählter separater NormalHomebase.
- Begrenzung auf 256 KiB Text, 128 Dörfer und 384 Landmarken (genügend 120/41 bei Large); dokumentierte Textgrenzen 96 Unicode-Zeichen für Namen, 64 Rollen/Kinds, 1200 Beschreibung/Theme. Unbekannte TOML-Felder, ungültige Version/Größe/Kapazität, NaN/Inf, nicht-normierte Vektoren, leere/Control-/duplizierte Labels (case-insensitive), doppelte IDs und fremde Landmark-Dorf-IDs werden ausdrücklich abgelehnt. Village- und Landmark-Namen sind gemeinsam eindeutig.
- `WorldDesign::from_toml(&str)` prüft Dateiform strukturell. Keine Map erhält bereits durch Parsing Labels. `GlobalMapAdapter::attach_world_design(&WorldDesign)` prüft das **tatsächlich konstruierte** ausgewählte Recipe, den aus bestehender `ProgressWorldId` übernommenen Seed, tatsächlichen `radius_m`, tatsächliche Village-Anzahl, Recipe und tatsächliche Default-Terrainparameter des bezeugten V1. Unpassende andere Größe/Seed/Legacy sind `Ok(false)`: keinerlei Labels. Gleiche Größe+Seed, aber falscher Radius/Recipe/Terrain/Count oder fehlende/fremde IDs/Direktionen sind `Err`, nicht angenähert oder still ersetzt. Genau eine bijektive Zuordnung der echten IDs, jede mitgelieferte Richtung innerhalb `1e-8` Body-Einheiten zum originären Anker; bei fehlender Richtung wird originärer `VillageAnchor.direction` verwendet. Alle Dorfwinkel stammen daher **immer** aus dem echten Layout. Landmarken haben validierte Einheitsvektoren, kleine Rundung wird auf Länge 1 normalisiert, `village_id` nur gegen tatsächliche IDs geprüft; sie behaupten allein weder Kollisionsfreiheit noch vorhandenen Steg/Renderer-Spawn/Schmelzfortschritt oder begehbare Route. Die jeweiligen Design-Witnesses in den Größe-Dokumenten belegen tatsächliches Gelände und Wegeverbindungen. Die V1-Bindung lehnt unbekannte Recipe-Versionen ab; eine zukünftige V2-World-Recipe-Evolution muss ausdrücklich nach neuem realem Bindewitness koordiniert werden, nicht Versionen anhand von Radius erraten.
- Die Map besitzt danach `Option<BoundWorldDesign>`; einmal erfolgreich installiert ist kein Austausch erlaubt. Fehler installen keinerlei Teilmenge. `BoundWorldDesign` kann nicht direkt deserialisiert werden. Gebundene Datensätze nur als unveränderliche Referenzen, sortiert nach tatsächlichen `VillageId`; O(log V) Lookup pro explizitem Labelzugriff ohne Allocation. `GlobalMapFrame` selbst bleibt unverändert, keine Labelkopie/extra Scans oder Kosten in `frame()`, `host_frame`, `guest_frame` oder `frost_probes()`. Bei normalen Frames ohne explizite Labelabfrage exakt kein neuer Laufzeitcode. Bindung höchstens einmal beim Erzeugen einer Karte, O(Datensatzbytes + (V+L) log V), V <= 128, L <= 384; kein Planet-Scan, keine Asset-Neuladung.

## Zentraler Call-Contract (noch keine UI-/Entry-Änderung in diesem Paket)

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
