# E343 — Schnee-Build-Priorität, Receipt-Routing, lokale Transition

**Doti-Übergabe, 31.12.2026. Nur Quellcode, kein Cargo-/GPU-Test auf Jan-PC.**
Die Messungen und finale Integration des einzigen produktiven Schnee-Owners bleiben
beim Kernteam. E343, E250, E276 und der tatsächliche native Gameplay-Beleg sind offen.
Keine Änderung an Frostwert, Hitreg, Auszahlung, LOD-/Chunk-Seam- oder Save-Autorität.

## 1. Sofortige, semantisch neutrale Build-Priorität

Neues Modul `examples/support/forest_snow_work_plan.rs`, im Forest-Hauptbeispiel
als `#[path = "support/forest_snow_work_plan.rs"] mod forest_snow_work_plan;`.
Bei `build_snow_candidate` alte Schlüssel exakt behalten:
`(0, prior_rank), (1, prior_rank), (2, original_index), (3, original_index)`.
Die bisherige Sortierung ruft die teure Suche nach dem ursprünglichen Rank
und die sphärische Dreiecksprüfung bei Vergleichen wiederholt auf. Die neue
`SnowWorkPlan::new(triangle_count, prior_refined, |i| original_target_hit)`
ruft denselben Halbflächen-Test genau einmal je Originaldreieck auf und
partitioniert in vier stabil angeordnete Gruppen (erste Prior-Vorkommnisse
in Original-Prior-Reihenfolge; übrige Originalindex-Reihenfolge).
`SnowWorkPlan::identity(count)` für saubere Chunks, nicht unnötig Zielkontakt prüfen.

1. Unveränderten target_hit-Code (beide tatsächlichen bestätigten Kamera-Abfragen,
   originale Dreieckspunkte und >= -1e-18) in den Closure des Plans übernehmen.
2. Earth-Indizes wie bisher aus `plan.order()` bilden; Plan behalten.
3. Originalreferenz im Refinementcallback:
   `plan.was_refined(plan.order()[t.triangle_index])` statt linearer Contains-Suche.
4. Mapping zurück zu originalen IDs: `plan.order()[i]`.
5. Regression-Guard (vorher jedes alte Original in neuer Liste linear suchen):
   `SnowWorkPlan::missing_prior(&previous.refined_original, &refined_original, count)`.
   Nur gültige Originalindices sind aus einem realen Kandidaten übernehmbar.

Zeit O(T+R), Speicher O(T) für T Dreiecke und R bisherige Refinements,
vorher O(T·R·log T) Worst-Case plus O(T·R) Contains und O(R·R') Regression.
Keine Restlistenabkürzung, keine höhere Budgetgrenze, keine Änderung an der Wahl
des kanonischen Untergrunds. Zusätzliche sichere Mikrooptimierung:
`active_snow_jobs` startet aus einem BTreeMap in ChunkId-Reihenfolge; vor
Sortierung Rank (dirty zuerst) und einmal minimum(arc primary, arc split observer)
je tatsächlichem Job berechnen. Sortierreihenfolge weiterhin exakt
rank.cmp(...).then_with(distance.total_cmp(...)); bei Gleichstand stabil alte
ChunkId-Eingabereihenfolge. Kein anderer Distanzwert/Quantisierung.

## 2. Bestätigte Frame-Deltas gemeinsam routen

`route_confirmed_receipts(pending, grid, visible, deltas)` verwendet den
vorhandenen `DirtyFrostTiles::from_delta/merge_delta/dirty_visible_chunks`.
Nur tatsächliche Operationen mit changed_cells!=0, genau wie der bestehende
`notice_delta_visible`-Pfad. Innerhalb des bestehenden Dirty-Key-Caps: eine
Union und ein gemeinsamer Chunk-Scan pro Frame statt eines pro Receipt.
Falls Merge am Limit oder Profil scheitert, vorherigen gültigen Block
routen, nächsten Einzelreceipt erneut per Originalconstructor prüfen und
separaten Block beginnen. Fehler werden damit nicht als erfolgreiche
Aktualisierung verschluckt. Keine Payload-Kopie, kein unbeschränkter Key-Verlauf.
Bei P Receipts, V aktuell aktiven/versteckten Chunks sinken die V
Range-/Rand-Abfragen von P·V auf normalerweise V; viele überlimitierte
Blöcke können weiterhin mehr Scans benötigen.

Anschluss in `NativeSessionPlay::update_history`:
- Solo: iterator runtime.heat.receipts.iter().map(|r| &r.delta)
- Host: iterator network.accepted_deltas().iter().map(|r| &r.frost)
  (konkreten vorhandenen Rückgabetyp übernehmen, keine Kopien)
- `stream.state().grid()`, `&Self::snow_candidate_chunks(stream)`, `&mut self.pending`.
- Guest Unchanged/Full/ChangedKeys, history_ready, surface/fault- und Vollsync-Gates
  unverändert. Kein Re-Routing von nur angebotener Wärme, keine neue Autorität.
- Andere Einzelreceipt-Aufrufer bleiben unverändert, können bei tatsächlicher
  Batch-API später denselben Aufruf nutzen.

## 3. Bewusste Build- und Messgrenze

`SnowFrameBudget::new(SNOW_BUILDS_PER_FRAME, soft_limit)`, gemeinsame Instanz
für active und staged Jobs in `prepare_paired_snow`; begin_job erst nach allen
skip-Regeln unmittelbar vor dem tatsächlichen Build. Nicht zwei unabhängige
Budgets erzeugen. Erste wirkliche Kandidatur muss auch bei abgelaufenem Softlimiter
zulässig bleiben (kein Verhungern). Zweite bis sechste werden nur begonnen,
wenn noch genügend Zeitbereich vorhanden ist. Analog für historischen
`sync_snow`-Pfad. Anfangswert von 2–3 ms erst messen/tunen; keine erfundene
Frametime-Garantie. **Ein einzelner laufender synchroner Build bleibt nicht
unterbrechbar**; damit sind größere Worker-/Geometrieänderungen nicht erledigt.
Staged permit darf nur dieselben echten, vollständigen, aktuellen Paarungen
freigeben wie zuvor. Kein Pending-Bit entfernen, bevor das Mesh gebaut ist.

Optional `SnowFrameWork` misst Geometry/Priority/Refinement/Tint-Mesh/CPU-
Publication getrennt und aufsummiert mit tatsächlichen Vertex-/Indexzahlen.
Start/Ende je Phase einmal pro Kandidatur, nicht pro Vertex. CPU-Assetpublication
ist keine GPU-Messung, echte Transfer-/Renderzeit braucht Profilierung.
Messen: idle/heat, P/S/V/K/T/R, Cache-Hits, pro-frame Versuche/Abschluss,
Staged-Backlog, p50/p95/p99/Max und 1%-low auf Compact/HD in identischen Szenen.

## 4. Konkrete sichere Display-Morph-Teilfunktion

`examples/support/forest_snow_transition.rs` verarbeitet echte vorherige und
neue bereits bestätigte `SurfaceMeshData` (nach der vorhandenen Water-Filterung);
kein synthetisches Snow-Mesh, keine koplanaren Overlays.
`ConfirmedRows` trägt die reale Request/Parent/Owner-Identität, bestätigte
Revision, stabilen Chunkursprung und die Originalreihen. Morph-Zulassung:
- Identischer Request / Earth Parent / Owner-Generation und strikt neuere
  bestätigte Revision; kein Rejoin, Rollback, Chunk-/LOD- oder Sourcewechsel.
- Exakt gleiche Indexliste, gleicher stabiler Vertices-Support (Richtung,
  Normale, lokale Grid-UV, Supporthöhe, Feuchte und Wasserart), endliche Positionen.
- Nur positives, höchstens nominell dickes Abschmelzen entlang der gleichen
  Support-Normalen; keine Verschiebung des Supports oder Refreeze.
- Bei UV am Rand des unveränderten Grid-Supports (auch Cube-Face-Naht)
  keine Bewegung. Randbewegung ist ein Paarungsproblem, kein frei
  interpolierbarer Einzelchunk; genaues reguläres Publish als Fallback.
- Bei jedem bewegten Dreieck wird der orientierte Flächenterm der
  linearen Position-Interpolation als quadratisches Polynom geprüft:
  beide Enden und ggf. inneres Minimum positiv. Auch bei zulässigem Morph
  bleiben GPU-/Normalen-Belege erforderlich.
- Eine monotone Smoothstep-Alpha pro Chunk wahrt die gemeinsam interpolierte
  interne Supportlinie und verhindert unabhängig getaktete Kanten. Bei
  Folgepuls nimmt `prepare(..., previous, ...)` die wirklich zuletzt
  publizierte Position (letztes committetes Alpha), nicht eine hypothetische
  Position aus inzwischen abgelaufener Zeit. Identische lokale Zielform
  mit neuer bestätigter Revision verlängert die alte Animation nicht.
- Begrenzter Pilot: je Snapshot höchstens 4096 Vertices/24576 Indizes und
  höchstens 1024 bewegte Vertexreihen. MorphFrameBudget belastet den
  **gesamten** Bevy-Mesh-Upload, auch wenn nur wenige Änderungsreihen bewegt
  werden. Keine neue CPU-Mesh-Erzeugung, allerdings mögliche erneute Bevy-
  Assetextraktion; darum streng begrenzen. Große/Topologiewechsel fallen
  sicher auf echte bestehende exakte Publikation zurück.

### Verbindlicher produktiver Anschluss (noch nicht in Core eingebaut)

Nur eine Instanz des bestehenden `GlobeSnow`, kein zusätzlicher Renderer.
Den kompletten post-Water-Filter-CPU-Snapshot (nur im obigen Pilot-Cap) optional
zusammen mit dem echten Mesh aus `build_snow_candidate` herausreichen. Am
`SnowResident` und unter genau derselben Parent/Request-/Source-Identität
begrenzt bewahren. Owner-Epoch bei der bestehenden `SnowFrostOwner::replaces`-
Invalidierung inkrementieren und alle alten Snapshots/Morphs verwerfen.
Revision eindeutig aus der bestätigten Snapshot-Reihe des realen Owners
ableiten. Nie aus angezielter Schmelzmenge; fehlende oder unklare Quelle
deaktiviert Morph. Snapshots/Morphs nur für aktuell sichtbare active
Chunkrows, keine staged oder exklusiv historische Coverage-Pfade. Maximal
vier Pilot-Lanes und vier dazu passende Snapshot-Paare, begrenzt
nach aktueller Nähe. Außerhalb dieses kleinen globalen Caps sofort korrektes
exaktes Publizieren und kein Snapshot. Keine laufende Lane im stale Mesh behalten.

Beim realen aktuellen Canonical Replacement, bevor neuer MeshHandle sichtbar
wird: `SnowMorph::prepare(old,new,old_lane,now,Duration::from_millis(120),SNOW_M)`.
Bei Some die Position-Attribute des **neuen einzigen** Mesh vor Spawn mit
`write_positions(key, rev, initial_alpha(), positions)` vorbefüllen. Kein
Austausch der alten Schnee-Witnesses durch Morphwerte. Bei None/Err oder
fehlendem Asset reguläre unveränderte Ziel-Meshpublication; Vorgänger-Lane
verwerfen. Nach Veröffentlichung nur bei realem aktuellem active Mesh zwischen
2 Frame-Budgetprüfungen `admit_update`, `next_alpha(now)`,
`write_positions(key,rev,alpha,positions)`, dann nach tatsächlicher Mesh-
Assetänderung `commit_shown(alpha)`. Nie den Owner nachträglich verwechseln.
Round-robin, z. B. insgesamt zwei Lanes / 8192 Vertices / 49152 Indizes je Frame,
keine konkurrierenden/angesammelten Upload-Jobs. Genau finale Zielposition
nach alpha=1, Lane bereinigen. AABB muss anfänglich die konservative gemeinsame
Hülle der beiden bestätigten Positionen umfassen (ansonsten exact fallback);
Normals/Tint bleiben die tatsächlichen Ziel-Attribute. Starvation-/Stall-Test
mit mehreren Dirty-Chunks verpflichtend.

**Wichtig:** Das ist eine begrenzte, real nutzbare Höhen-Morph-Implementierung
für identische Topologie, nicht die komplette E343-Animation. Die tatsächliche
feinste Rundkontur baut oft neue Indizes/Vertices. Blenden zwischen solchen
Geometrien oder an geteilten Chunkgrenzen wäre ohne echte gemeinsame stabile
Support-Zuordnung riskant (Z-Fight/Lücken/unsichtbare falsche Flächen).
Dafür muss der bestehende Core-Mesher eine echte gemeinsame refinement-
Support-ID / gemeinsames Seam-Paar und bestätigte Ausgangs-/Zielattribute
bereitstellen. Ein GPU-Morph mit unveränderten Support-Identitäten kann
dann die zeitliche Interpolation ohne Neu-Upload pro Frame auswerten.
Bis dahin exakte Zielveröffentlichung, keine Topologie-Snapshots erfunden.
Nicht als native weiche Kontur abgenommen melden.

## 5. Ausstehende Ausführung/Abnahme

Quelltests in beiden neuen Modulen: alte Sortierschlüssel gegen alle Ziel-
Bitmasken für kleine T, Duplikat/ungültige Prior-Indizes, realer Frost-Disc-
Unionvergleich, tatsächliche langlebige letzte gezeigte Position bei Folgepuls,
monotone Höhe, exakter Endpunkt, falscher Source/Topologie/Rand/Refreeze,
begrenztes Budget ohne Sleeps. Die synthetische SurfaceMeshData ist ausschließlich
eine isolierte Math-/API-Regression, kein Bildbeleg echter Weltgeometrie.
Kernteam führt diese Tests im tatsächlichen globalen Forest-Beispiel und
vorhandene E247/E276/E250-Seam-/Receipt-/Koop-Regressionsprüfungen gesammelt aus.
Native Vorher/Nachher exakt gleicher Kamera und tatsächlichem lokalm²-
Fortschritt plus überprüfte Performance. Weder Testpass noch FPS-Zuwachs behauptet.


---

## 6. Chirurgische Anschlussstellen am VERÖFFENTLICHTEN Core-Kandidaten 90e36bf5

Die folgenden Snippets sind gezielt gegen `git show 90e36bf5:...` abgeglichen.
Insbesondere hat dieser Kandidat bereits `SnowCandidate::{Ready,Deferred}`,
`ExactRefinementCache`, `PendingSnowRefinement`, completed cache ownership
und echte Kandidatenvollständigkeit. Diese sind NICHT durch die einfachere
historische `main`-Variante aus dem vorherigen Abschnitt zu ersetzen.
Keine parallel konkurrierende Änderung an Core-Quelldateien durch Doti.

### 6.1 Straßen- und Prioritätsmodule

In `src/forest_planet/layout.rs` neben den Imports:
```rust
#[path = "road_proximity_index.rs"]
mod road_proximity_index;
```

In `examples/forest_planet_global_play.rs` bei den support-Modulen:
```rust
#[path = "support/forest_snow_work_plan.rs"]
mod forest_snow_work_plan;
use forest_snow_work_plan::{
    SnowWorkPlan, SnowFrameBudget, SnowFrameWork, route_confirmed_receipts,
};
```
`forest_snow_transition` erst für die getrennte, tatsächlich angeschlossene
Morph-Probe aufnehmen, nicht als leere Aktivierungsmarke.

In `build_snow_candidate` unveränderte Request-/Prior-Identität und
`dirty`-Berechnung belassen; nur den Block ab `let mut order = ...` bis
einschließlich `geometry.earth.indices = sorted;` austauschen:
```rust
let count = geometry.earth.indices.len() / 3;
let plan = if dirty {
    let targets = [play.camera.zip(play.reach), play.partner_camera]
        .map(|view| view.and_then(|(camera, reach)|
            global_heat::first_ground_contact(
                terrain, play.frost, SNOW_M,
                camera.origin_body, camera.forward, reach, None,
            )
        ).map(|hit| hit.direction));
    let vertices = &geometry.earth.vertices;
    let indices = &geometry.earth.indices;
    let plan = SnowWorkPlan::new(count, prior_refined, |i| {
        let t = &indices[i * 3 .. i * 3 + 3];
        let a = vertices[t[0] as usize].direction;
        let b = vertices[t[1] as usize].direction;
        let c = vertices[t[2] as usize].direction;
        targets.into_iter().flatten().any(|q| {
            let ab = a.cross(b);
            let bc = b.cross(c);
            let ca = c.cross(a);
            [ab.dot(q) * ab.dot(c),
             bc.dot(q) * bc.dot(a),
             ca.dot(q) * ca.dot(b)]
                .iter().all(|x| *x >= -1e-18)
        })
    });
    let sorted = plan.order().iter()
        .flat_map(|&i| indices[i * 3 .. i * 3 + 3].iter().copied())
        .collect();
    geometry.earth.indices = sorted;
    plan
} else {
    SnowWorkPlan::identity(count)
};
let order = plan.order();
```
Nun die bestehende `GlobalFrostShell::build_with_cached_refinement` behalten.
Dessen Originalindexparameter `&order` auf `order` ändern (bereits Slice).
In dessen Closure lediglich
```rust
if !plan.was_refined(order[t.triangle_index])
    && !actual.intersects_refinement(t)? {
    return Ok(None);
}
```
setzen. Keep `edge_pairs`, preserve flags, cache, cache-Witness/Originalrang,
`refined_original`, `deferred_original`, detail, `exact_candidate_complete`,
`Deferred`-Rückgabe und echtes `missing_prior`-Fehlerverhalten. Lediglich
```rust
let missing_prior =
    SnowWorkPlan::missing_prior(prior_refined, &refined_original, count);
```
statt der linearen Suche pro vorherigem Original verwenden. Kein Umbau der
Cache-Eviction/Retry-Strategie; die Originalrangfolge bleibt bit-identisch.

Nach dem bestehenden unveränderten `road_in_chunk`-Gate:
```rust
let roads = road_in_chunk.then(||
    world.layout.roads_in_cap(bound.center, bound.cap_radius_rad, 0.45));
```
Im Pigment-Loop nur den `let packed = if road_in_chunk { ... } else ...`-Block
ersetzen; alle anderen CPU-Attribute sowie exakte Farbrampe bleiben:
```rust
let packed = roads.as_ref()
    .and_then(|near| near.road_near(v.direction))
    .map_or(0., |r| {
        ((r.half_width_m + 0.45 - r.centerline_distance_m) / 0.8)
            .clamp(0., 1.) as f32
    });
```
Ausnahme außerhalb des Chunk-Caps erledigt das Modul über die Originalabfrage.
Die bereits sichtbare Straße ist unverändert. `Ready(mesh, refined_original)`
und `Deferred(detail)` bleiben unverändert.

### 6.2 Tatsächlich vorgesehene Jobs einmal ranken

`active_snow_jobs` in 90e36bf5 filtert zusätzlich unzulässige Retries ab!
Den gesamten Funktionskörper (Signatur unverändert) so schreiben:
```rust
let grid = stream.state().grid();
let mut jobs = wanted.iter()
    .filter(|(id,_)|
        (!snow.resident.contains_key(id) || play.pending.contains(id))
        && snow.active_refinement.get(id)
            .is_none_or(|retry| retry.eligible(play.frost)))
    .map(|(&id, &(parent, request))| {
        let rank = if play.pending.contains(&id) { 0 } else { 1 };
        let center = grid.center(id).unwrap();
        let primary = arc(center, pilot.dir);
        let distance = play.partner_direction
            .map_or(primary, |peer| primary.min(arc(center, peer)));
        (rank, distance, id, parent, request)
    })
    .collect::<Vec<_>>();
jobs.sort_by(|a, b| a.0.cmp(&b.0)
    .then_with(|| a.1.total_cmp(&b.1)));
jobs.into_iter().map(|(_,_,id,parent,request)| (id,parent,request)).collect()
```
Rangwerte, stabiler Tie aus BTreeMap und Retry-Eligibility bleiben gleich.
Keine zusätzliche Sortierung für staged (existing stream priority).

### 6.3 Receipt-Union am korrekten Ort

Es gibt zwei gleichnamige `notice_delta`-Methoden! Die erste
`GlobePlay::notice_delta` hat coverage/fleet.remember und revision-Zähler
und bleibt zu 100 % unangetastet. Nur in `impl NativeSessionPlay` am
`update_history` die beiden Arms ersetzen:
```rust
SessionFrameAuthority::Solo(runtime) => route_confirmed_receipts(
    &mut self.pending, stream.state().grid(),
    &Self::snow_candidate_chunks(stream),
    runtime.heat.receipts.iter().map(|receipt| &receipt.delta),
)?,
SessionFrameAuthority::Host { network, .. } => route_confirmed_receipts(
    &mut self.pending, stream.state().grid(),
    &Self::snow_candidate_chunks(stream),
    network.accepted_deltas().map(|delta| &delta.frost),
)?,
```
`accepted_deltas()` liefert bereits einen Iterator, KEIN zusätzliches .iter().
Keep Guest-Unchanged/Full/ChangedKeys sowie Eingangscheck. Bestehende
`NativeSessionPlay::notice_delta` darf für andere echte Einzelreceiptaufrufer
bleiben; nur wenn keine Verwendung mehr existiert, optional entfernen.
`native_fleet::notice_delta_visible` und alle Fahrzeug-/Robot-/Legacy-Panels
bleiben zunächst unangetastet. Die bestehende read authority wird nicht verändert.

### 6.4 Shared Soft Budget vor tatsächlichem Retry; CPU-Telemetrie

In `prepare_paired_snow` DIREKT an der Stelle `let mut attempts=0;`
(also nach allen Source-/mismatch-/pending transfer gates):
```rust
let mut budget = SnowFrameBudget::new(
    SNOW_BUILDS_PER_FRAME, std::time::Duration::from_millis(3));
let mut frame_work = SnowFrameWork::default();
```
3ms ist die ausdrücklich vorläufige Pilotgrenze für den Build-Teil, kein
Befund/Benchmark; danach aus dem vorhandenen Performanceprofil ableiten.
In der active-Schleife ersetzen:
```rust
if !budget.begin_job() { break; }
let mut retry = snow.take_refinement(false, id, parent, request, play.frost);
// genau derselbe match build_snow_candidate(...) und Ready/Deferred/Err
```
In staged-Schleife die vorherige `attempts >= ...`-Zeile entfernen,
bestehende Skip-Zeile *vor* begin_job behalten:
```rust
if play.pending.contains(&id)
    || snow.staged.contains_key(&id) && !snow.staged_dirty.contains(&id)
    || snow.staged_refinement.get(&id)
        .is_some_and(|retry| !retry.eligible(play.frost)) {
    continue;
}
if !budget.begin_job() { break; }
let mut retry = snow.take_refinement(true, id, parent, request, play.frost);
```
Danach alle existing `retry.defer(...)`, `remember_refinement`,
`remember`-owner/cache bookkeeping und pending bits, permits und paired-Lod
unchanged. Beide Schleifen nutzen dieselbe budget-Instanz; keine Erhöhung
von SNOW_BUILDS_PER_FRAME.

In `sync_snow` paired mode frühes return unverändert, nur im
historischen active-only Abschnitt vor dessen Schleife dieselben beiden
initialen Variablen erzeugen; .take(SNOW_BUILDS_PER_FRAME) entfernen
und begin_job an erster Stelle der Schleife einsetzen. Kein doppeltes
Budget in den zwei Systems für denselben paired Frame.

Optional für die CPU-Messprobe:
- `build_snow_candidate` nach dem cache-Parameter mit
  `work: &mut SnowFrameWork` erweitern und bei ALLEN drei Aufrufen
  `, &mut frame_work` hinzufügen. `Instant::now()` und
  `work.geometry = work.geometry.saturating_add(timer.elapsed());`
  um wirklichen `build_chunk_mesh`-Scope (auch dessen Fehlerzeit).
- Entsprechend priority (actual/dirty/kontakt/order), refinement
  (build_with_cached_refinement/clean build), tint_mesh (post-filter,
  to_bevy_mesh, road candidate/vertex pigment) mit separaten CPU-Timern:
```rust
let start = std::time::Instant::now();
let mut shell = /* existierendes if dirty { ... } else { ... } */;
work.refinement = work.refinement.saturating_add(start.elapsed());
```
  Im tatsächlichen Code `?` aus der Phase zunächst als Result abfangen,
  Zeit aufsummieren und dann `?` anwenden, damit Fehler/Deferred nicht als
  "0ms" verfälscht werden. Deferred-Kandidatstats bleiben via vorhandener
  `E247_CONTOUR_CANDIDATE complete=false` nachvollziehbar.
- Nach dem Waterfilter / vor to_bevy_mesh die tatsächlich produzierte Ready-
  Row-Menge zu `work.vertices` und `work.indices` saturierend addieren.
  Ist das Mesh None und damit vollständig frei, keine tatsächlich hochgeladene
  Vertexmenge behaupten (ggf. getrennte CPU-Kandidatenzähler anlegen).
- In JEDEM Ready-Arm:
```rust
Ok(SnowCandidate::Ready(mesh, refined)) => {
    let start = std::time::Instant::now();
    let result = spawn_snow_candidate(
        &mut commands, &mut meshes, &mut images, &mut materials,
        &stream, &world, &play, &material, id, parent, request, mesh, refined,
    );
    frame_work.publish_cpu = frame_work.publish_cpu.saturating_add(start.elapsed());
    frame_work.completed_builds = frame_work.completed_builds
        .saturating_add(u64::from(result.is_ok()));
    result
}
```
- Nach dem gemeinsamen Schleifenblock (vor permit-Berechnung), analog am
  Ende des opt-out active-only Pfads, dieselbe einzelne Frame-Summenprobe;
  nur falls expliziter Performance-Log an und tatsächlich Versuche vorliegen:
```rust
if budget.attempts() > 0
    && std::env::var("FOREST_LIFE_LOG").as_deref() == Ok("1") {
    info!("E343_SNOW_FRAME attempts={} build_wall_ms={:.3} work={frame_work:?}",
        budget.attempts(), budget.elapsed().as_secs_f64()*1000.);
}
```
  Log-Ausgabe und Timer können Diagnostik-Overhead verursachen, darum messen
  und Produktionsprofil ohne ausführlichen Logging-Spam prüfen. Das zählt
  CPU-Assetpublication und CPU-Kandidatendauer, nicht gemessene GPU-Uploads
  oder Present-Zeit. `SnowFrameWork` kann alternativ für einen begrenzten Ring-
  buffer des bestehenden Profilers genutzt werden (ohne Zeile je Frame).
  Bei Pilotmessung den alten sechs-Job-Modus als Baseline weiter verfügbar
  halten; bei Rückstand prüfen, dass active/staged permit-Latenz und
  near-Observer-Freigabe nicht verschlechtert werden.

## 7. Topologiewechsel nach echter Schmelze: keine Wiederverwendung des LOD-Fades

**Befund am Kandidaten:** `GlobalFrostShell::build_with_cached_refinement`
hält die exakten Originaldreiecke/Witnesses und kann Deferred zurückgeben.
`refine_exact -> depth_rectangles -> emit_rect` zerlegt betroffene
Rechtecke zellweise, hält stitched_boundary, emittiert ein inneres Fan
(oder bewiesen vereinfachtes Quad). `preview_round_contour::Shoulder::at`
liefert level, depth und slope aus tatsächlichen Frostbytes und Kugelmaß.
`round::clip` schneidet positive Dreiecke anhand level, fügt neue
Schnittvertices exakt auf dem Earth-Support ein und entfernt leere Polygone.
Eine morphende Indexliste ist daher nicht invariant bei einem 1:1 realen
Hauch. Außerdem setzt der Feinmesher Normalen aus slope neu; das streng
bewiesene Same-Support-Morph-Modul darf deshalb in vielen Feinbereichen
korrekt ablehnen. Es kann nicht als fertiger "flüssigeres Schmelzen"-Fix
ausgegeben werden.

**Bestehender LOD-Fade** (kein Gegenbeweis):
`examples/support/forest_session_terrain_fade.rs::collect_prior` lässt
ausschließlich tatsächliche Mid↔Far-Requests abseits safe_m, gleiche
edge_segments/grid_side und old.refined==new.refined==0 zu, mit
`pristine_with_lookup`, `exact_canonical` und echter Parent-/Rootproof.
`prepare_paired_snow` ruft `submit_terrain_fade_pristine` nur bei
unveränderten, nicht dirty/staged_dirty und belegbar frost-pristine Chunks
auf. `range_pair` nutzt die feste komplementäre VisibilityRange-Ditherpalette;
publish lease erneuert das tatsächliche Paar und prüft Pristine erneut,
Retired-Root ist explizit Ignore/NotShadowCaster. Das aktive Canonical-Mesh
hat weiterhin den alleinigen Stream-/Frost-Witness.
Diese Zulassungsbedingungen gerade NICHT lockern, kein `RetiredTerrainPair`
für lokale dirty Shells zweckentfremden, keine ganzen Earth/Snow-Doppelshells
überlappen. Das wäre falsche Permit-Semantik und könnte Z-Fighting /
Lücken / doppelte Sicht auf befreite Flächen erzeugen.

### Empfohlener konkreter nativer Anschluss für den normalen, lokal geänderten Feinbereich

**Gemeinsame, zeitlich stabile Support-Partition nur für die echten geänderten
Originaldreiecke** mit den bereits gespeicherten ExactRefinementCache-TileWitnesses
und Originalrequest. Das ist eine Ergänzung des bestehenden Refinementoutputs,
kein neuer Frost mesher:

1. Vor dem ersetzen eines erfolgreichen RefinementCache-Eintrags den kleinen
   PIXELADÄQUATEN alten publizierten Polygon-/Supportoutput und den neuen
   tatsächlich vollständigen output derselben Originaltriangle-ID im gleichen
   Request temporär mit einem *begrenzten* Witness aufnehmen. Deferred/changed
   source liefert keine Morphzulassung. Bei alter Coarse-Shell muss auch diese
   exakt dem aktuell sichtbaren tatsächlichen Originaldreieck entsprechen.
   Waterfilter identisch. Nur bestätigte Frontiers in diese Darstellung.
2. Gemeinsamen 2D Gnomonic-Support in derselben Originaltriangulation
   verwenden (bereits vorhanden: cell_triangle, support_at/support_weights,
   face_denom). Bound auf kleine tatsächliche dirty Originaldreiecksgruppen
   mit Index/Bins der alten/neuen Polygonkanten, nicht das kartesische
   Produkt aller Planetvertices. Schnittlinien der tatsächlichen alten
   UND neuen projizierten Polygon-/Trianglekanten erzeugen eine gemeinsame
   lokal gestitchte Partition. Bestehende `round::clip`-Schnittpunkte und
   tatsächliche `stitched_boundary` gehören in diese gemeinsame Partition.
   Beide Endpunkte vorab gegen tatsächliche alte/neue gerenderte
   *lineare* Flächen rekonstruieren (perspektivkorrekte Baryzentrik/
   Originalsupport), nicht nur erneut Shoulder an anderen Stützpunkten
   sampeln: Quad-Vereinfachung/anderer Fan würde sonst den Zustand beim
   Start/Ende springen lassen. Bei positivem Gebiet in beiden Endpoints
   trägt jeder gemeinsame Knoten alte&neue XYZ-/Normalen-Attribute.
3. **Alter Snow vorhanden, exakt bestätigtes Ziel wirklich frei:**
   Diese nun abtauenden, echten alten Flächen nur in der gemeinsamen
   Partition wiedergeben, mit altem Endpunkt auf alter Schneedecke und
   Zielendpunkt am exakt gleichen unveränderten Earth-Support (nicht an
   geschätzter Terrainhöhe). Keine target-visible Löcher in noch bestätigtem
   Frost; `round::clip`-Nachweise / Covered-Clear-Partition beider
   Endpunkte müssen passen. Near-target progress kann eine monotone
   geordnete coverage-Ausblendung exklusiv für die jetzt bestätigten
   freien Teilflächen verwenden (niemals für noch gefrorene positive
   Zielregion; kein gemischtes Alpha-Blending zweier koplanarer Flächen).
   Bis zum vollständigen Verschwinden EIN einziges Snow-Mesh über Earth;
   bei fast null Abstand diese bestätigten Altflächen rechtzeitig
   verwerfen, bevor sie koplanar sind. Am exakten Ende die originale
   vollständig berechnete Zielgeometrie atomar übernehmen.
   Keine Render-Geometrie aus bisher unbekannten Clear-Witnesses,
   kein Ersetzen der Canonical-Frostwerte/Hit-Tests durch diese Animation.
   Positive Zielregion ohne belegte alte Fläche bei monotonic thaw gilt
   als Topologie-/Witnessfehler: snap exact, kein erfundener Alt-Snow.
4. Gemeinsame Stable-Support-ID / identische Alpha-Taktung für alle
   gemeinsamen Kanten der geänderten Originaltriangles verwenden.
   Bisherige Preserve-Guard und echte Abschluss-/Neighbor-Permits
   *vor* jeglichem sichtbaren Wechsel durchlaufen. Erst Pilot vollständig
   im Chunkinneren (outside support fix); erst danach nah-Chunk-/Cube-Seams
   mit identischer gemeinsamen Paargruppe und Frontiers aller Nachbarn.
   Verify Index-Winding, Clearance, kein T-Junction, alte/neue Endpoint-
   Positions-/Normalenfehler in Körperkoordinaten plus tatsächliche
   AABB-Hülle. Alle gemeinsamen Kanten und eventuellen Retiring-Zonen
   übernehmen zusammen dieselbe Revision, nie separater Chunk-Animator.
5. Für größere reguläre Konturen die gemeinsame Topologie **einmal** up-
   loaden und danach per GPU-Vertexinterpolation plus konsistentem
   Fragment-/Depth-/Shadow-Discard der exklusiv retiring Flächen bewegen.
   E251 GroundSnow ist tatsächlich ExtendedMaterial mit
   `forest_preview/global_snow.wesl` und aktuell nur fragment_shader-
   Override. Meshlayout-Attribute und Vertex-/Shadow-/Prepass-Shader
   sind folglich echter separater Anschluss am **selben** vorhandenen
   Material/Resident Owner; nicht durch per-frame CPU-Volluploads simulieren.
   Bounded pilot darf die CPU-Same-Topology-Hilfsfunktion verwenden,
   native Tests prüfen aber auch den wirklich gewöhnlichen Topologiewechsel.
   Zeitliche Alpha-/Revisionserneuerung pro tatsächliche Meshgeneration,
   minimale Material-/Instance-Updates, nie pro Vertex neue Frozen-Payload.
   Bereits dargestellte sichtbare Position+Coverage am letzten
   erfolgreichen Frame ist bei weiterer bestätigter Änderung der neue
   Ausgangspunkt. Auf neuer Revision neue gemeinsame Partition aus
   bisher sichtbaren und neu bestätigten Endpunkten, alte Lane/Lease
   deterministisch ersetzen. Bounds/Work/Bytes-Cap exceeded oder
   fehlender Shader/Witness: exaktes Target (kein Hänger, keine fake clear).

Alternativ kleinere robuste Erststufe: gleiche lokale gemeinsame Partition
ohne Coverage-Shader, nur vertikales Senken alter bestätigter Retiring-Teilflächen
und deterministisches Entfernen kurz vor Earth-Kontakt. Bei häufiger
Topologieänderung bedarf es des oben skizzierten tatsächlichen Refinement-
Output-Hook; die Alt/Neu-Shells vollständig gegeneinander zu dithern wäre
weder ein Höhenmorph noch ein ausreichender Kontakt-/Nahtnachweis.

**Native A/B Pflicht:** tatsächlich bestätigter feiner 11,28cm-Hauch
mit Topologiewechsel, old/target shell bytes/material, 120ms Startwert,
zwei weitere Pulse IN der laufenden Transition, sichtbare Naht bleiben
am selben Support, kein grünes Vorab-Loch, keine Phantomdecke bei
Frost=0 nach Ende, identische m²/Geld/Success-Receipts. Bei hoher Last
(> Pilot-Cap) prüfen, dass exact fallback die korrekten Grenzen hält,
nicht eine stille schlechtere visuelle Regression kaschiert. Die
veröffentlichte Kandidaten-Pairing-/Retry-Architektur bleibt maßgeblich.
Bis dieser Anschluss und Nachweis existieren, ist E343 native
Schmelzkontinuität ausdrücklich nicht vollständig umgesetzt.
