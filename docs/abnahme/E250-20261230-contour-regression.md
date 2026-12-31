# E250/E247 contour regression — 30 December 2026

Status: reproduced failure, investigation and diagnostics; exact native gate remains open.

* Reported live warning: previous original triangles `[276,214,215,216]`, candidate `[214,215,216]`, deferred 2.
* Independent E339 native proof reported fatal snow rendering in `ChunkId(353)`: previous `[648,649,650]`, candidate `[650,584]`, deferred 3. Neither log establishes which deferral reason occurred.
* Scope: source inspection and targeted regression only in this worktree; no build or native proof was run by this worker while the other compiler lane is occupied.

## Mechanism and constraints

The candidate builder prioritizes prior original triangle IDs, but `GlobalFrostShell` still applies finite canonical-cell and output-mesh budgets. An exact callback may return `NeedRefinedNeighbor` (the thaw/round shoulder reaches a protected coarse outer edge) or `WorkLimit` (bounded search, regions, operations or mesh generation); a completed exact mesh may exceed the chunk output cap. These are not equivalent to a failed authority update. The original aggregation only counted them together. Diagnostic counters now distinguish these cases, while the existing `refinement_budget_exhausted` flag distinguishes exhaustion before callback execution.

Do not treat `prove_clear` as proof that the fine displayed contour is empty: `preview_round_contour::Shoulder::at` integrates spatial deposits, and rounded shoulders can span neighbouring canonical cells. Nor may a failed exact attempt be silently relabelled exact. The new focused regression verifies that even a successful canonical coarse-clear proof does not classify deferred triangles as exact-refined.

## Recovery design (central integration)

1. Retain the complete prior resident on rejected candidates, including the same geometry/layout/revision identity. Do not display a partial candidate, clear the affected chunk, declare it ready, or advance displayed progress on behalf of the renderer.
2. Keep the candidate pending/stale and avoid an unbounded same-generation retry cycle. A new valid activation key, available matching neighbour, or explicit bounded remediation budget can permit a new attempt; permanent failure should remain visible to the user/QA rather than fatal-exiting or reporting success.
3. If the diagnostic demonstrates `NeedRefinedNeighbor`, stage both sides of the actual shared edge at the same authority revision and compatible topology; only then relax the shared-edge preserve flags and activate them atomically after seam validation. Do not relax external or unmatched edges. If the diagnostic demonstrates budget/mesh exhaustion, use a bounded staged exact rebuild or reuse unchanged exact fragments with an explicit same-generation dirtiness proof, and validate the aggregate limits. Prioritization alone is not a solution to an impossible budget.
4. Preserve frost, economy and save/network authority; no new thaw is credited as recovery and no canonical frost is cleared to make a mesh fit.

## Focused and native verification to perform

* `cargo test --lib deferred_exact_triangles_are_not_reported_as_refined_even_after_clear_proof` and `cargo test --lib exact_refinement_touching_coarse_edge_defers_until_neighbor_is_ready`, followed by the existing fine contour/chunk-seam tests.
* Replay the exact E339 proof generating `ChunkId(353)` with its pinned source commit, same world seed/target/actions and a captured start-to-exit native log. Record prior/candidate IDs, individual deferral counts, exhausted flag, actual pending/ready state, mesh activation and seam evidence. Confirm no fatal exit, no loss of authoritative thaw, successful bounded convergence, no visible re-freeze/cracks, and no new authority increments for already cleared areas.
* Repeat the manual chunk sequence with the original reproducible action stream where available. Do not close E247/E250 solely on a source check or lack of process crash: deferred pending state without eventual exact convergence remains a failing visual gate.

## 23:04 CET corrective candidate (still unverified)

Claude's pinned E339 handoff `36ae36d0` documents the deterministic
`ChunkId(352)` reproduction with the new individual counters:
previous `[700,701,702]`, candidate `[700,701]`, neighbor 0, work 3,
mesh 0, budget exhausted true, four 1 m² heat actions. Its later
local increased-budget attempt (`20261230-225340295-out.log` in the
E339 playtest output) still failed: 16 prior IDs, candidate missing 820/821,
neighbor 0, work 5, mesh 1, chunk budget not exhausted. Thus increasing
one global cap is not the corrective design.

Source package in the Core candidate:

- Progressive exact candidate cache keyed by the original Earth triangle
  IDs rather than aim-priority ordering. Each entry checks the same three
  source vertices, model parameters and edge policy, canonical corner depths
  and exact immutable tile values over the entire shoulder search (including
  other cube charts). No digest collision, approximate tile classification,
  historical lifetime list or continuation of a foreign world.
- Cache hits preserve the original exact coverage witness, do not consume
  the expensive fresh generation budget and are separately reported.
  This permits a bounded multi-pass reconstruction without restarting every
  already finished triangle every frame. Stamps are conservative whole-tile
  witnesses; unrelated changes outside its tile set keep an entry valid,
  any changed tile invalidates it. The original 262,144 fresh cells per chunk
  pass and 65,536 per triangle remain fixed. Cache admission tracks actual
  cloned vertex/index vector capacity, no more than existing aggregate
  262,144/1,572,864 limits; tile witness payload/capacity <= 8 MiB with at most
  8,192 metadata entries. Lower-priority candidate cache entries may be
  evicted for published-priority ones. Transient cache is not canonical Frost.
- Bit-exact complete vertex interning within each exact triangle eliminates
  repeated fan vertices without positional quantization, normal smoothing,
  triangle loss or material changes. Index/vertex hard limits remain.
- The previous arbitrary 512 lower-region ceiling and exhaustive per-leaf
  region scans are replaced by local 16-canonical-cell bin indexing across
  all cube charts. The bin query is a conservative spherical cap projection;
  the former exact region-distance narrow predicate is unchanged. Canonical
  partial/clear rectangles already belong to a lower region. Lower rectangle
  count and bin memberships are bounded by scanned cells, narrow query
  work remains capped at 2,000,000 actual row/bin/region visits. This allows
  larger legitimate contours without automatically spending the old full
  region set for every leaf.
- New diagnostic `deferred_complexity_refinements` distinguishes intrinsic
  per-triangle hard limits from pass budget/query deferral. No failed,
  unresolved, stale or coarse-clear result counts as exact. The central
  pending path must ensure bounded retries and keep the last complete
  resident until all already-published exact IDs can be recovered. The
  remaining hard aggregate geometry cap or an actual intrinsic complexity
  cap can still block convergence at pathological density; neither may be
  ignored or reported as abnahmebereit.

Four new focused regression tests: progressive two-triangle recovery
(across a deliberately insufficient single-pass budget, stable final mesh),
stable original-index cache and real local versus remote canonical changes,
spatial index compared to the prior brute-force predicate at cube seams with
>512 regions, and bit-exact attribute-aware vertex interning. The original
deferred-exact test now distinguishes all counters including intrinsic
complexity.

Actual verification by this worker: Rust parser via rustfmt and git diff
whitespace checks only; compiler lane is coordinated by the parent.
No CPU test execution or native success claimed here. Required next checks:
all `global_frost_render` CPU tests plus exact E339 proof replay, including
the stronger late trial and actual normal game action stream; record
bounded recovery, eventual readiness, exact retained IDs and no visible
contour regression. E247/E339/E250 remain open.


## Native Teilprüfung und neue visuelle Abweichung (23:26 MEZ)

`d99a9e1d`, `forest_global_contracts_cpu -- global_frost_render::tests::`:
13 bestanden, 0 Fehler, 99.35 s gesamt. Nativer Windows-Build Exit 0,
633.0 s, EXE SHA256 24CEB2B8299D83BFA587DA8D50226EABEEEB3F0CEAB4FBFAC7C25868600B390E.
E339 echte separate 1-m²-Atem-Probe: 84 Audio-Starts, keine
Konturregressions-/Fatalmeldung; tatsächliche Offscreen-Rückkehr Hund
in Chunk 353 belegt; gesamter Lauf Exit 1 nur wegen fehlendem See.
Details und konkrete Belege siehe E339.md.

Kein visueller PASS: echte Bilder beim Hund zeigen große
Terrain-Dreiecke und offene schmale Stellen. Nutzer bestätigt Fehler.
Nächste Korrektur muss im lokalen sichtbaren Schneemesh auch neue
verfeinerte Bereiche und Nachbarübergänge korrekt halten; bloße
Fehlerunterdrückung oder falsches vollständiges Freitauen unzulässig.

## 23:32 CET follow-up: actual visual defect, no acceptance

Reviewed native d99a9e1d proof PNGs `2-aufgetaut-hingesehen-leer.png` and
`3-nach-echtem-auftauen.png` under proof-20261230-232425558. Dog lifecycle
proof succeeded, but the snow shows large straight triangles and slits, not
the intended local opaque curved/sinking shoulder. This is a separate
visual failure despite a process that no longer fatal-exited.

The previous native candidate guard checked only for loss of *already
published* exact IDs. Newly selected triangles which deferred because of
work, intrinsic complexity, unknown local selection or the output cap were
therefore allowed to publish as coarse interpolants/wedges. This can
expose or distort an entire coarse triangle. Also, only chunk outer edges
were explicitly preserved; an exact triangle adjoining a newly
uncertified or still-coarse interior member could use the curved exact
edge against that member's coarse chord. The original proof log did not
record selected/deferred IDs at each candidate acceptance, so the precise
triangle(s) in the screenshot are not yet proven. Both source holes are
corrected in this package:

- A strict cached candidate preselects the whole actual Earth request.
  Every selected or not-yet-certified-pristine triangle counts as
  required, independent of previously published IDs. Coarse certification
  with a contradictory actual non-full corner is explicitly unknown.
  Actual indexed interior adjacency requires the original shared chord
  against a certified-pristine coarse member; exact/unknown pairs do not
  pretend the partner was published.
- A conservative positive tile query now inspects only actual overlapping
  canonical tile bytes within the shared local work budget. A nearby mixed
  tile with no lower cell in the shoulder does not demand irrelevant exact
  geometry. Unknown/exhausted selection remains explicit, not pristine.
- `exact_candidate_complete()` requires all exact requests admitted. Any
  unknown, neighbor, work, complexity or mesh defer makes it false.
  `to_bevy_mesh` refuses incomplete strict candidates. Even the internal
  incomplete candidate mesh avoids exposing a coarse wedge/slant and
  retains full opaque fallback for its rejected member; that mesh is
  diagnostic only, never native current. Native callers must retain the
  last complete resident, keep pending, and withhold staged permission.
- Exact clipped geometry, canonical frost, radius, economy and shoulder
  remain unchanged. Actual outer chunk edge crossings still require a
  compatible matching neighbor transaction (no arbitrary chord
  relaxation). A genuine unresolved pair remains an open gate.

New focused tests: a non-full corner in a strict newly deferred (or
contradictorily announced pristine) request cannot yield a Bevy mesh;
interior paired/coarse edge preservation; actual fine-disc heat crossing
two adjacent coarse triangles converges with exact center clear and
distant probes opaque. Existing progressive-cache test additionally
requires non-publishable first pass and publishable complete second pass.
Only Rust parser/diff checks executed by this worker; actual CPU/native
replay and visual acceptance still required.


### Tatsächlicher Bildvergleich 23:38 MEZ

`80ba25ff` enthält den strikten Renderer, die neue native
Publikationssperre und die lokale Darstellungsabhängigkeit neuer
Bewohner. 16 echte Konturtests im bestehenden
`forest_global_contracts_cpu`: Exit 0, 0 Fehler, 1.67 s Tests /
35.83 s incl. Build, `visual-contour-cpu-80ba25ff.log`.
Separater diagnostischer Windows-Build nur Spielcrate
`profile.dev.package.eisplanet.opt-level=0`, Exit 0 in 150.96 s,
403.142.230 B, SHA256
23D649AA81AFFC244802E1AF662E78F2783F3B400A45FCF9C6C364B231BED41C,
`visual-native-build-80ba25ff.log`. Kein Profilvergleich.

Identische echte Auftauprobe, `assumed_thaw=false`, gleiche
Repro-Assets, neues isoliertes Save. Tatsächlicher erster Wärmestoß
in Chunk 353, 32 Segmente: bei kanonischem Frontier 0.99975908 m²
wurden 14 Originaldreiecke verlangt. 4, dann 8, dann 12, schließlich
14 exakt aus dem autoritativen Frost aufgebaut. 10/6/2 Defers
ausschließlich Work; in allen drei Durchläufen keine Veröffentlichung;
14/14 complete, deferred=0, unresolved_coarse=0, reused=12,
`E247_CONTOUR_RECOVERED attempts=3`. Bei 4.00031333 m²
18/18 exakt, pending komplett gelöst, 16 Cache-Reuses,
`E247_CONTOUR_RECOVERED attempts=4`. Hund erneut wirklich aufgetaut
und erst außerhalb aktueller Kamera nach 43 Frames/115° sichtbar.
Belege `visual-proof-20261230-233539578/game-err.log`,
`game-out.log`, `2-aufgetaut-hingesehen-leer.png`,
`3-nach-echtem-auftauen.png`.

Letztes Bild tatsächliche Sichtprüfung: zuvor gerade große Dreiecke
und isolierte grüne Schlitze; jetzt zusammenhängende runde lokale
Freifläche, erkennbare abgerundete weiße Schnee-Schulter. Keine
sichtbaren alten Schlitze in dieser Szene. Bild wurde Lasse direkt
gesendet; kein Marketing-Render. Dies belegt die konkrete
Nutzerbeanstandung im selben Kompakt-Solo-Hund-Szenario, nicht
vollständige E247-Freigabe. Echte Außenkanten-/LOD-Paarung,
normale HD-Profile, starke Werkzeuge, visuell-akustische Koop-
und E250-Abnahmen bleiben offen. Kein Main-Feature-Merge.


### Längerer echter Lauf, 23:43 MEZ: neuer harter Mesh-Grenzfall

Der visuelle Fix der Hundeszene bleibt tatsächlich belegt. Dieselbe
ungeoptimierte Diagnose wurde weitergeführt, 18 echte Atem-Audio-Starts,
zwei Orte kanonisch aufgetaut. Chunk 353 bei 10.63511832 m²: 50/50
Originaldreiecke exakt, 223653 Vertices, 1000716 Indizes, 12
Wiederholungen. Bei 13.68133884 m²: 62 gefordert, 61 exakt,
`deferred_ids=[(831, Mesh)]`, 262518 Kandidaten-Vertices einschließlich
coarse, 1175922 Indizes, 61 wiederverwendet, **kein** Nachbar-, Work-,
Komplexitäts- oder Unknown-Defer, Chunk-Workbudget nicht erschöpft.
Nach 64 unveränderten Versuchen `E247_CONTOUR_BLOCKED`; Prüflauf
Exit 1 wegen tatsächlichem visuellen Gate, keine falsche Freigabe und
kein prozessseitiger unbeabsichtigter Absturz. Beleg exakt
`visual-proof-20261230-233539578/game-err.log` und `game-out.log`.
Kein Erhöhen von Budgets als alleinige Lösung. Nächste technische
Arbeit: skalierbare exakte Geometrie/Puffer, spätere Wärmestöße
effizient aus unveränderten lokalen Belegen aktualisieren. E247 offen.

### 31.12.2026: Exakte Gitterkreuzung und Mesh-Kapazitaet

Kandidat `a962d0b5` integriert die gesicherten E339- und Frostspuren-Quellen;
`0582bfdc` uebernimmt die geometrische Optimierung aus `bcac36ab` plus
bitgenaue Achsenkreuzungs-/Winding-Regression. Keine Erhoehung der Meshgrenzen,
kein Eingriff in kanonischen Frost oder Auszahlung. 17/17 echte gefilterte
`forest_global_contracts_cpu`-Konturtests, Exit 0, 1.63 s Testzeit / 115 s
Kompilierung. Nativer integrierter `forest_planet_global_play`-Build Exit 0,
226 s; SHA256 7BF6A1458942896EB3B9A1C3A899B1EA9E3BE7A797557190311095F8026F204E.
Gleiches real kanonisches Compact-Solo-Repro-Paket wie am Vortag, ohne
Warm-Flag. Hund nach echtem Auftauen fotografiert, Bild kontrolliert: runde
opake Schmelzschulter, keine Dreiecksschlitze im verglichenen Ausschnitt.
Bei identischen 4.00031333 m2: 65,440 statt 85,127 Vertices (-23.1%),
360,477 statt 383,445 Indizes. Bei 13.05833231 m2 alle 62/62 exakt,
206,954 Vertices. Bei 14.02551715 m2 alle 64/64 exakt, 212,380 Vertices,
1,154,148 Indizes, keine Mesh-Deferrals oder unresolved_coarse. Damit wurde
der alte harte 61/62-Grenzfall bei 13.68133884 m2 im realen Repro ueberschritten.
Vor Ende des vollstaendigen Lebens-/See-Prueflaufs wurde die eigene versteckte
Instanz bewusst beendet, um dem Auftraggeber den Rechner fuer seinen Spieltest
zu ueberlassen. Keine pauschale Kapazitaets-, Performance-, E247-/E250-/Koop-
oder E339-Gesamtabnahme. Belege `E339-core-handoff-20261230/20261231-kapazitaet-log.txt`
und `20261231-kapazitaet-hund.png`. HD-Assetstage/Verify fuer denselben Commit
826 Dateien, 508858560 B, 13 owner-confirmed-high-detail-18-23 + 31 approved,
132 LODs, 3626 externe GLB-Referenzen (89 einzigartig), Exit 0. Normaler
HD-Solo-Playtest mit unmodifiziertem Balancing ist eine separate Probe.

### Normaler HD-Spielstart, 31.12.2026

Der getrennte neue HD-Start (Small, Paged Ground, Original-Owner-Trees,
81er Normalstation, unveraendertes Balancing) scheiterte VOR dem Fenster an
`NormalHomebasePlan::place_and_reserve`, obwohl das fruehere reine
Vegetationshindernis erfolgreich entfernt wurde: `witnesses=7732,
vegetation=0, ground=6315, access=973, wings=444`. Kein Produkt-PASS.
Der aktuelle Engpass sind echte Boden-/Zugangs-/Seitenfluegel-Zeugen; die
Auflagewerte duerfen nicht blind gelockert und die Welt nicht heimlich
gelaendetechnisch veraendert werden. Naechster Schritt: die konkreten
Plot-/Fluegel-Fehlursachen trennen (dry/road/footprint, Hoehenband,
Neigung, Rampenanschluss), deterministisch weitere echte Kandidaten
bzw. nur versionierte neue Weltplanung erwaegen, dann native Small/Medium/
Large und Save-Wiedereinstieg. E247/E289 bleiben offen.
Als echter Zwischenstand wurde der bereits kompiliert und in der
Kapazitaetsprobe belegte Compact-Solo-Build a962d0b5 mit dem Standard-
Assetpaket und unveraendertem Balancing sichtbar gestartet; Spielfenster
reagierte. HD-Eigentuemermodelle sind in dieser Compact-Route nicht aktiv.
Der Auftraggeber wurde ueber die Trennung informiert.
