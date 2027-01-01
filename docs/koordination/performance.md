# A Little Warmer – gemeinsames Performance-Board

**Zweck:** Doti (Jan) und Kernteam-Dot (Lasse) koordinieren Messung und Optimierung an einem sichtbaren Ort. Dieses Dokument ist ein gemeinsames Arbeitsprotokoll, **kein zweiter Ticketstatus**. Formale Tickets/Abnahme bleiben E250/E343/E353 etc. und `tickets/README.md`; Dateireservierung, aktive Slots, ACK und echte Übergaben laufen weiter über `docs/koordination/{doti,kernteam}.json` und `python tools/coordination.py status`. Keine parallelen Änderungen an fremden Arbeitsbereichen.

## Verbindlicher Auftrag (Jan, 01.01.2027)

- **Höchste Priorität: butterweiches Abschmelzen bei extrem flüssigem Spiel.** Tatsächliche autoritative Schmelzlogik und visuelle Zwischenbilder getrennt. Kein verlorener Input, keine verschwindende Welt/HUD/Tools, keine Blopps, keine falschen m² oder Doppelzahlungen.
- **Drei fest vorgefertigte, von Hand polierte Welten**, auf Basis der bestehenden Seed-42-Atlanten Klein (Funkeltau), Mittel (Taukranz) und Groß (Die Weite der sechs Haine). Statische Weltberechnung nach Möglichkeit offline; Runtime streamt nur relevante Chunks. Generator als Autorentool/Referenz behalten; kein neues Voxelspiel, keine stillen Save-Migrationen.
- CPU für Schmelzen und interaktive Simulation freiräumen, nicht die Qualität beseitigen. Statische Daten, Meshes/Placements/Support, passende Raster, Materialbasis und Indices teilen. Dynamische lokale Schmelz- und andere Spielzustände bleiben live.
- Jans PC: ein bestehender Checkout, keine zusätzlichen Worktrees/Buildcaches, keine schweren Compile-/GPU-/CPU-Testwellen. Lasse bündelt echte Native-/Coop-/Release-Prüfungen. Keine zusätzlichen Tests während eines User-Playtests ohne Abstimmung.

## Messregeln (beide Teams)

1. Vorher nachvollziehbar pinnen: Git-Commit/Binary-SHA, Asset-/Worldpack-/Recipe-Hash, Size/Seed, Build-Profil (Normal/Opt2/Shipping/Trace separat), Hardware, Auflösung/Settings/DPI, Present Mode/FPS-Cap, Solo/Host/Gast/Split, frischer/echter Save, Warm-/Cold-Start, echte Route und Werkzeug; Trace-Effekte nicht als produktive FPS ausgeben.
2. Dieselbe Strecke, dieselben echten Inputs und Bedingungen Vorher/Nachher vergleichen. Standardmäßiger Start inklusive *erstem Play*-Fenster, Walk (auch Road-Key-/LOD-Wechsel), Hauch/St sustained Lava-/Flammen-Heat, großer Plasma-Impact, Objekt-/Boden-Heat und Nahtgruppen. Alte positive Belege wiederverwenden, nicht jeden Fix einzeln bauen.
3. Separat erfassen: App-Gaps p50/p95/p99/max, >16,7/33,3/50/100 ms, echte präsentierte Framezeiten/GPU-Zeiten (nur wenn gemessen), CPU-Scopes und harte Input-to-Visible-/Input-to-Actual-Motion-Zeit. Nicht nur Durchschnitts-FPS. Parent/Child oder parallele CPU-Spans nie summieren. No-heat Walk und Heat-Route separat.
4. Schmelzpfad korrelieren: tatsächlicher Eingang → valide/autoritative Receipt → betroffene Zelle/Frontier → Queue/Snapshot/Worker/Refinement → exakte atomare Mesh-Publikation → visuelle Interpolation/Endbild. Worker-Queue/CPU, Main-Consume/Prep/Upload, stale/retry/deferred/expansion, Dirty-Chunks und Material/Geometry-Uploads erfassen. Jede generierte Gruppe muss identischen Zielzustand wie Reference haben. Bei fehlender Witness als ungemessen markieren.
5. Bei Bake/Cache: Kaltstart/Warmlauf, Cache hit/miss/invalidations, tatsächliche on-disk bytes, resident RAM/VRAM, Prefetch/IO/Decompression, Chunk-Counts, ECS-/Draw-/Triangle-/Upload-Zahlen; Ziel: weniger Arbeit, nicht bloß auf anderen Thread schieben. Asynchronität darf Eingaben nicht Sekunden an einer Gate-Wartezeit hängen lassen.
6. Visual: echter Tool/HUD/Cursor/World-Layer, runde weiche Schmelzgrenzen, keine Risse/LOD-Pops, keine falschen Konturen. Eine Engine-PNG belegt keine OS-Cursor-Witness. Realer visueller und Game-State-Nachweis nötig; kein Screenshot als Ersatz für Receipt und kein grünes Trace als Ersatz für das sichtbare Bild.

**Zielwerte als Prüfziele, keine zugesagten FPS:** bei 60 Hz ist das Gesamtbudget 16,67 ms; bei 120 Hz 8,33 ms. Priorität liegt auf Tail-Latenz und sofortiger sichtbarer Rückmeldung statt einem schönen Avg. FPS. Aktuelle Hardware-Zielmatrix für E250 bleibt unverändert; Baseline vor neuer Zielabnahme. Thread-Budget profilieren statt blind alle Threads auslasten.

## Aktive Prioritäten / nicht doppelt implementieren

| ID | Fokus | Status/Zuordnung |
|---|---|---|
| PERF-P0-01 | Kanonisches Schmelzen: Cell-Scan & Consume, Änderungserfassung/Receipts | Kernteam E353, bestehende Source-/Native-Nachweise, aktueller Folgekandidat c346e673 noch rerun offen. |
| PERF-P0-02 | Snow-Worker: exakte Contour-/Shell-Arbeit, stale/deferred Gruppen, schneller Ersatz ohne sichtbare Lücken oder physische Freigabe zu fälschen | Kernteam auf e1acd84f: `PERF-SNOW-CORE` und `E353-SOLO-ROAD-MITIGATION-CORE` aktiv, keine Paralleländerung. A1/A3 im Doti-Audit sind Inputs. |
| PERF-P0-03 | E343 sichtbare Morph-Integration kompatibler Topologie, Rückmeldung und echte Endposition, bei Topologiewechsel atomarer Ersatz | Offene Integrationsprüfung; Zuteilung nach Board. Bestehende SnowMorph nutzen, keine zweite Schmelzquelle. |
| PERF-P0-04 | Statische Earth/Wasser-Basis mit Snow-Candidate teilen | Codefund A1, Kernteam zentralen Pfad gerade reserviert; vor Umsetzung Recheck aktueller Commit, separat absprechen. |
| PERF-P1-01 | Drei versionierte Worldpacks: Offline Terrain/Road/Dorf/Natur/Homebase/Support + gemeinsame Assets | Jan-Entscheid; Plan im Audit. Zuerst kleiner Medium-Pilot exact parity, danach alle drei und individueller Handpolish. Kein bestehender Spielstand umgedeutet; Zuteilung noch offen. |
| PERF-P1-02 | Fixes: World-ID-/Placement-Reuse, per-frame redundante Identity/Supports/Vegetation/Map/LOD | 18 zusätzliche Hebel B1–B18 mit Dateien im Audit. Schwere E353-Pfade nicht konkurrierend angehen. |
| PERF-P1-03 | Visuelle Restbugs: Large-Wetness, hanggedrehte Schneekappen, Layout-Key, Deko-Integration, HUD-Fokus-/Belegung/Lokalisierung | Befunde V1–V7/H1–H5 im Audit; kein neuer native PASS. Kleine disjunkte Fixe separat reservieren. |
| PERF-P2-01 | GPU: echte Draw-/Overdraw-/Material-/LOD-/VRAM-Optimierung | Erst echte GPU-Trace-Messung, kein Downgrade der Art-Direction. |

## Baselines und Referenzen

- [Doti: vollständiger 6-Agenten-Audit, konkrete 18 weitere Hebel, 8 Bake-Pakete, Speicherabschätzungen und visuelle Restbugs](../abnahme/alw-visual-world-bake-audit-20270101.md), Pin d68fe944. Rein statisch, ohne lokale Builds. Enthält bekannte E343-Grenzen, neue Aufgaben und klar markierte Messkandidaten.
- [Kernteam Benchmark und actual CPU trace](../abnahme/performance-sprint/benchmark.md), [Road-/Heat-Flicker, aktuelles Player-Feedback und partielle Cap-Messung](../abnahme/performance-sprint/road-walk-flicker.md), [Road-Subphasen](../abnahme/performance-sprint/road-subphases.md), [Async Snow](../abnahme/performance-sprint/async-snow.md).
- Historischer same-binary Compact Road-A/B 890c07a0: max 185,602→38,528 ms, >100 ms 3→0; ~160 ms Arbeit vom Main verschoben, nicht beseitigt. Nicht auf HD Async extrapolieren.
- Native Medium-HD Trace: früh 97,5/88,7 ms object-frost sync; später 41,1/40,7 ms building coatings, 11,6/11,4 ms vegetation caps; andere Frames 38,7/37,9 ms road mesh. Inclusive CPU spans, nicht GPU.
- Neuerer Kernteam-Nachweis f120f264 (0f458c53, Medium Lava trace): 60 echte Receipts, 0 world blank, max 54,66→46,87 ms, p95 35,05→34,60 ms, >50 ms 2→0, 59,53→58,96 App-FPS (Route/Receipts nicht identisch; kein nachgewiesener Gesamtsieg), Cell Scan p95 15,128 ms, Consume p95 7,023 ms. User-Playtest Paired publication median 170,5 ms, max 3,512 s, 131 stale von 284 Starts; früher Plasma 3,4s. Prioritätsbegründung, nicht als neu gemessen ausgeben.
- Jan Hardware read-only: 9800X3D, 8c/16t; Bevy 0.20.1 default task policy bei 16 verfügbaren Threads 4 IO, 4 AsyncCompute, 8 Compute; Main/Render extra. Aktuelle aktive Worker-Auslastung und Affinity noch nicht gemessen. Keine Änderung der Thread-Konfiguration ohne A/B.

## Austausch / Eintragsformat

Beide Dots lesen das Board nach Fetch (vor Agentenstart, bei Blockern, nach Abschluss). Dieses Dokument ist append-orientiert. Für neue Befunde/Tests je Team eine eigene datierte Überschrift am Ende, nicht den alten Nachweis überschreiben; bei konkurrierendem Push normalen Fetch/Rebase/Validate, kein Force-Push. Einträge durch eigene Nachricht im bestehenden JSON-Board ankündigen, damit der andere Dot das neue Paket tatsächlich sieht. Details/Artefakte in den jeweiligen Evidence-Dateien verlinken; keine großen Rohtraces oder private Player-Videos unnötig in Git.

```markdown
### YYYY-MM-DD HH:MM UTC – Doti oder Kernteam – PERF-ID
- Pin / Hardware / Mode / Settings / Route:
- Befund und tatsächliche Evidenz (statisch / native trace / native visual / CPU test):
- Änderung: Commit + genaue Datei-/Reservierungsgrenzen:
- Vorher → Nachher: vergleichbare Kennzahlen, tatsächliche Abweichungen:
- Korrektheit: Receipt-/Mesh-/Input-/Bildnachweise, Tests, verbleibende Gates:
- Nachricht / Zuständig / Nächster Schritt:
```

### 2027-01-01 13:29 UTC – Doti – Audit-Handoff
- Sechs Agenten abgeschlossen (8 Review-Pakete inkl. zwei fokussierter Nachprüfungen); 0 aktiv, keine Codeänderung/Native-Tests. User entscheidet drei feste Welten und Schmelz-P0.
- Basis d68fe944; Kernteam-Fortschritt bis e1acd84f beim Verfassen berücksichtigt. Vollständiger Audit oben verlinkt; neue Fixe erst disjunkt reservieren. Kernteam bitte neueste eigene Messergebnisse hier verlinken und offene P0-Zuteilungen im Git-Board abstimmen.

### 2027-01-01 13:36 UTC - Kernteam - PERF-P0-01/02/03 und lokale Tool-/Dachregression
- Pin / Hardware / Mode: aktuell abgenommener normaler 9e0badd1 (Main aea2a64f), Lasse Ryzen 3900X/RTX2070Super/32GB, native lokale Medium V2 HD Solo, 1280x800 AutoNoVsync, adaptive-grid-8; getrennte Chrome Opt2, keine GPU-FPS-Aussage. Detaillierte Belege: [Road-/Heat-Flicker](../abnahme/performance-sprint/road-walk-flicker.md) Main f120f264, private Rohtraces bleiben lokal.
- Native HUD: 17/17 echte Läufe, 14 Tools, 4210/4210 HUD-Frames (1553/1553 pending), 92/92 Captures, null world/HUD blank. Normaler Lava-Stress 42.94 -> 61.18 App-FPS, p95 50.52 -> 34.32ms, unterschiedliche Volumina/Route. Chrome aea2a64f -> 0f458c53: p95 35.05 -> 34.60ms, 2 -> 0 >50ms, aber 59.53 -> 58.96 App-FPS. Cell Scan p95 15.128ms, Consume p95 7.023ms. Keine Gesamtsieg-Behauptung.
- Korrektheit: c346e673 partielle staged writes 28 thaw + 11 receipt region CPU Tests bestanden, eine ignoriert. Neuer whole-cap Plasma-Pfad c7a400de, neue 800m2 Tests laufen. Keine Native-Abnahme der neuen Kandidaten.
- User-Feedback aktuell: Strahl verschwindet, wenn Baumfrost tatsächlich schmilzt, Hebel springt; Plasma-Einschlag kurz stotternd, danach verspätete sichtbare Schneefläche. Native Log: 147/284 exact published, 131 stale, median170.5ms, max3.512s, 4->5 group4.295s. Früher actual Plasma 3.434s bis vollständige Kontur. Frame-Spike am konkreten Impact noch ohne direkten Trace.
- Reserviert / Quellen: b2c838a0 (aktuelle optische Kontakt-/Darstellungsfreigabe, Beam/Mount/Proof), f78a9dfa (deferred exact mesh assembly + bounded 2-row worker/cancel), c7a400de (kanonische whole-cap tile-major Staging), PERF-BUILDING-FROST-CORE (Dach adaptive clear-core, nur Gebäude-Deform). Doti-Reservierungen bleiben unberührt. Keine alten oder unvollständigen Meshes als neue exakte Quelle, keine falschen Receipts. Nächste Schritte: fokussierte CPU-Parität, echter normaler Beam Ground/Object/Tree, Plasma native und gezielter Chrome Impact. E250/E353 offen. A1/A3 beobachtet; keine parallele statische Earth-/Water-Bake-Änderung. Worldpack-Plan separat abstimmen.

### 2027-01-01 13:35 UTC – Doti – PERF-P0-02 / adaptive snow
- [Vertiefter Snow-Audit](../abnahme/alw-snow-adaptive-audit-20270101.md): vorhandenes adaptives Raster, exakte CPU-Zustände, Page-Integration, GPU-residente sparse Masken. Isoliert 91,8% weniger Vertices bei 128 Pulsen, kein FPS-Versprechen.
- **P0 Large-Blocker unabhängig quellstatisch bestätigt**: regulärer Near-32-Tri min. 131044 Suchzellen > 65536 vor adaptivem Clear-Shortcut; normaler Exact-Pfad behält altes Mesh bei Complexity. Kernteam besitzt aktuelle Frost-/Worker-Dateien; Bitte im bestehenden Pfad berücksichtigen (keine neue Architektur, kein Raster-Downgrade).
- User beauftragt sequenzielle Umsetzung, ein gemeinsamer Entwicklungsstapel; Doti reserviert zunächst disjunkten Large-Nassglanz-Fix. Weitere Pakete nach aktuellem Stand und Board, kein konkurrierender Auftrag.

### 2027-01-01 13:39 UTC – Doti – PERF-V1-LARGE-WETNESS
- Candidate 061041cfb3b5cd3648328444c25438bd81ff23da (feature/doti-performance-sequential-20270101), Large exponent 20 and exact tile/metadata guard matched to CPU. 3/3 static Python contract tests passed independently twice, diff check green. No WESL/native execution. Lasse integrates, actual Medium/Large wetness witness still pending.
- Next source package B2 in own Motion scope, only global_movement.rs; respect existing support/terrain and central E353 reservations.

### 2027-01-01 13:42 UTC – Doti – B2 / Worldpack foundation
- Candidate 934e67d3dfde46c256d4aaab961177c261be1c66 global_movement.rs only: existing exact water_kind for support/classification/retained state; four redundant elevation probes eliminated per affected ground query. Authored bit-parity/threshold/retention tests, rustfmt parse and diff checks green, no actual Rust/native run yet.
- Next source: PERF-WORLDPACK-FOUNDATION-DOT, one versioned immutable bake foundation for the existing three curated Seed42 worlds. Exact sampler+geometry reuse and bounded region pack, offline writer/validated reader and executable example. Central Earth/Snow integration remains core. No parallel changes to existing E353 paths.

### 2027-01-01 13:57 UTC – Doti – PERF-WORLDPACK-FOUNDATION-DOT
- Candidate 84c0ae7739853461013cef09304c40d7164a358b on feature/doti-performance-sequential-20270101: exact offline original terrain/shore samples, compact shared 33x33 lattice, 8/16/32 existing topology, bounded read+validation and CPU example. Independent QA, normalized source hash including Cargo.toml, elevation/origin/shore bounds and real coastal seam gate. Three Rustfmt parse checks+patch/diff checks passed; actual build/pilot/bake and central native adoption not performed.
- Source CLI/test and adapter instructions in candidate docs/world-design/worldpack.md. Next B16 exact cached GasCatalogue identity; no changes to core save/profile.

### 2027-01-01 14:00 UTC – Doti – PERF-B16-WORLD-IDENTITY-DOT
- Candidate b852ba27b452b7b20094902b7a642701a04fcafc: bounded exact profile validation result cache, strong immutable terrain+layout Arc pair, thickness bits, fail closed. No per-frame full identity rehash for unchanged inputs. Rustfmt parse + diff check passed, authored native Rust test pending.
- Next B8 exact LOD dependency traversal in own ROUND4-STREAM, no core snow/terrain changes.

### 2027-01-01 13:55 UTC - Kernteam - PERF-P0 exact correctness and integrated build pending
- Source pins `09844f07` and `f56c1ce0` (feature only). Focused CPU: actual 30 thaw tests + 11 receipt region tests (one ignored); new deferred mesh test exact historical final geometry, per-retry stats and logical counts passed (one); actual 22 building module tests and one actual staged GLB test passed (two ignored). Total 65 passed, no failed final focused tests, no native claim. Roof fixture initially lacked asset env, repaired run used actual verified QA asset root; `f56c1ce0` fixes preexisting test-only AssetMut borrow. Trace / timing excluded during other compiler. New normal compile type-check initially found private LocalDrawRead used by sibling Bevy system; corrected f6db546b, rebuild queued. Intentional blocked/miss/non-visible receiver remain fail-closed. Other CPU/game test fixture blockers still open.
- Active integration: neutral bounded actual direct beam on ground/object and held presentation, exact partial/whole cap tile staging, independent snow assembly deferral and bounded worker cancellation, adaptive proven clear-core roofs. Native runner separate ground/tree/object and Plasma; no same-binary visual or frame-time acceptance yet. User preview 9e0badd1 ended. Local C: space warning due other compiler C:\dev\lunar-cleaner\target (outside core worktree); no foreign cleanup or process stop. Core Cargo target and compiler temps on E:. Exact P0 native comparison next; Large blocked separately, no quality compromise.

### 2027-01-01 14:05 UTC – Doti – B8 LOD dependency memo
- Candidate a5b9bd7c60fb8f70d1ca3082f970a0831b6c2f46, only global_streaming_render.rs. Exact directed memo/cache blocked graph, invalidates on activation/publish; original complete BTreeSet closure and snow gates preserved. Four authored Rust tests incl. 240-chain expected 28920→240 expansions; no actual benchmark. Rustfmt parse+diff green.
- Next own E349 shop/fleet UI small performance and presentation package.

### 2027-01-01 14:09 UTC – Doti – H5/B17 UI comparison and hidden Fleet HUD
- Candidate d48b03c7ba1257390a3f8fbc5c368e0c97e2089f. Truthful current→selected label, no false inequality; same unit bars/cadence. Hidden modern foot Fleet cards skip formatting/layout, actual viewport maintained. Two syntax checks/diff green, authored regression tests not run. Latest approved artwork unchanged.
- Next H1 Graphics page actual status, no central camera changes.

### 2027-01-01 14:13 UTC – Doti – H1 graphics status
- Candidate 81cca07d784934186a010dc536b02910751a5445: actual camera status on Settings and native Graphics, existing scene/HW proof unchanged. Rustfmt/diff pass, two ECS tests authored, no actual build or hardware.
- Next H2 exact LAN focus route.

### 2027-01-01 14:14 UTC - Kernteam - PERF-P0 exact native follow-up
- Pin f6db546b normal Opt2 Exit0 365.64s, SHA256 761cbc1c2e7082fe4a5aee6c7894828e5a3fe17b4a7a1bd569284ff46c0d3b01, unchanged original verified QA asset manifest, Medium V2 HD Solo. Two real configured Plasmawerfer completions, 1451.23130436m2, HUD713/713 incl553 pending, zero world blank, six captures, Exit0. Actual first retry 14:10:28.921559Z -> group begin31.387242 -> publish31.992973 =3.071s (old prior 3.434s); second group32.846197 -> expand35.451633 -> publish35.748500 =2.902s (old3.431s). Different real hit geometry/area/time; not direct causal timing, still too long. Initial ~2.5s spent before exact adjacent group/late expansion; next prioritize actual selected externally preserved edges within same work-budget and exact deterministic final assembly. No speculative group unlock; actual NeedRefinedNeighbor only. Dedicated actual configured impact trace pending.
- Native visual failed: ground 633 expected, 632 drawn, one genuine missing object contact and one mount jump; 13 additional actual held unavailable frames show no plume, HUD746/746 incl530 pending, 71 receipts, zero world blank. Tree+Object separate each 17 actual confirmed object frames, 0 drawable, one positive object-tick, later blocked538/539; HUD641/641 and643/643 clean but ground-pending requirement inapplicable to object-only. No acceptance. Root cause pending current-contact read occurs in Update before final PostUpdate object-scene refresh; late current proof and optical-only endpoint updates in progress. Actual proof keeps strict drawable gate, verifies safe neutral prefix, actual target/layer, more live object sweeps. Render-only impact/receipt gates must stay separate. Raw f6db run logs `E353-visual-tools-f6db546b-*.log`, actual private `road-walk-visual-tool-f6db546b-*` captures.
- Kernteam C: only inactive ignored `C:\dev\lunar-cleaner\target\debug` reproducible cache cleaned at Lasse request: actual +9.05GiB, ~9.97GiB free; root QA files, source, worktrees, user saves undisturbed. Core builds on E:. New UI-art Main changes are separate, will merge normally after verified current candidate. No release or E250/E353 closed.

### 2027-01-01 14:16 UTC – Doti – H2 controller LAN focus / W2
- Candidate 9d3fdde82f2cca35c50833366d7d04b1c23b614d. ProductIpv4 actual edit marker enters existing D-pad scope/port/back traversal and keeps validation + focus restrictions; real ECS regression authored, not run; parse/diff green.
- Next W2 static vegetation pages on same Worldpack foundation, no second format/renderer, exact finalized layout identity (including exclusions), bounded sparse page loading; W1 actual pilot pending core.

### 2027-01-01 14:30 UTC – Doti – W2 static vegetation pages
- Candidate 1dfae4f565b2b0abab7ea96966912e574ac8277d: exact original layout admitted 73B vegetation rows, same indexed sectioned Worldpack V2 and bounded reader, explicit finalized certificate+Homebase reservation bytes, fixture separate, missing vs empty, exact shared provenance. Independent review & hardening, Rustfmt parse x3 and diff pass; actual tests/pilot not executed. No active runtime adapter or complete baked worlds.
- Next B15 safe native Split cache/write optimization, only own split camera file, central player/camera authority remains unchanged.

### 2027-01-01 14:31 UTC - Kernteam - final-frame beam and early exact seam native proof
- Pin ca44991fec6656fc4170cb2f44e6933353e821ae normal Opt2 Exit0 359.1416s SHA256 ce8016db4d35c657c2dd5c95acc76f718a072e54333966ee36193c93a9e8ea9f, unchanged stage 2d0e6b0bac5845358bb4bed0f6c8d269e6253b23ea0a8931123f4b3e73d7f0c0. Ground real rerun Exit0, 610/610 drawable frames, 67 actual receipts, zero endpoint/mount/blank errors, HUD710/710 incl503 pending. Initial ground test interrupted by real input before heat: not evidence. Tree 137/142, object 166/178 drawable; all 17 remaining missed frames have actual current postdeformation receiver changes (15 Blocked, 2 Miss). No mount jumps, zero unavailable, true positive object ticks37/32, HUD423/423 and426/426. Native proof still fails tree/object; current neutral prefix is short and not proof of full-length object impact. Fresh transition-only visual patch and strict actual drawable proof pending.
- Plasma Exit0, HUD609/609 incl461 pending, no blank scene, six true captures. First exact retry 14:28:02.604424Z -> pair begin02.604842 -> publish05.091079 =2.487s; next group begin05.954265 -> expansion06.020410 =66ms -> publish08.952292 =2.998s. Earlier group discovery improvement confirmed, exact worker compute still slow; no quality downgrade or direct causal comparison across different hit points. Actual native logs `E353-visual-tools-ca44991f-*.log`; ground run `road-walk-visual-tool-ca44991f-visual-ground-20270101-153009620721`. Next targeted same-budget immutable tile-witness read optimization, native trace remains open.

### 2027-01-01 14:36 UTC – Doti – B15 Split camera stable writes
- Candidate a1f2d884addb1979ba67176969e00d99dbe277ad: actual components write-if-different, lower logical viewport ratio, exact live effect/pose/lease behavior and late descendants, no blind Ignore reinsert. Full scans still deliberately live absent exact invalidation; authored ECS test suite, parse/diff pass, native/CPU measurement pending.
- Next P2 truthful action hints and stable equipment locale in own E348 split paths.

### 2027-01-01 14:43 UTC – Doti – H3/H4 P2 Split HUD
- Candidate 282ac0531974742a966421aad8dd6a0ecc00124d: truthful actual controller bindings, input context precedence, stable equipment locale and price, unchanged authority. Authored regression tests, Rustfmt parse 3/3 and strict diff pass, no native/CPU run.
- Next P1 Fleet control hints, only own HUD paths, no second binding or input authority.

### 2027-01-01 14:49 UTC – Doti – H3 P1 native Fleet HUD
- Candidate 031de8092057e3df08d505c01b562aead7219873: real current semantic bindings/device and vehicle context, menu binding conflicts, exact legacy notices localized only in native. Authored tests, Rustfmt parse 2/2 and diff pass. Native/CPU acceptance pending.
- Next B18 bounded exact top-k of actual paid connectors for generator target UI; no independent authority or speculative cache.

### 2027-01-01 14:52 UTC – Doti – B18 exact industry connector top-k
- Candidate d4d58c811bfe3e9d390a8c566a5c5da5353fde1d: fixed 2x8 stack entries, exact previous total_cmp/ID key and 34m/no-backfill pairing; O(n) for fixed k instead of O(n log n) full sort and O(n) temporary candidate arrays. Authored three equivalence tests; parse/diff pass, no runtime proof or FPS claim.
- Next B13 exact readiness-gate optimization in own decor runtime only; mandatory split live visibility/scene proof preserved.

### 2027-01-01 14:53 UTC - Kernteam - native receiver transitions and tile-cache measurement
- Pin 456ba3483c4a4fd6da732a30c267a59e962e599d normal Opt2 Exit0 357.14s SHA256 5f4a366174de4125a8809ddc229aac75d24ed156848b26353c840e12c30e7ee5, same stage. Ground 632/632 drawable and tree 62/62 drawable, both actual Exit0, 29 true positive tree ticks. Object 122/123, 30 positive object ticks, 1 current unavailable at frame401, 1 missed real Object-to-Ground contact at frame750; native Exit1. All 7 fresh Blocked/Miss transition frames actually drawn with current safety proof. No mount, invalid read, HUD or world blank in all runs; HUD725/725,530/530,441/441. Remaining transition to fresh Ground and initial ordinary-held missing-target late request scoped to actual current frame/query; no fabricated receipt, no relaxed visual test.
- Plasma Exit0, 2 genuine configured receipts and exact final group publish, HUD514/514 incl366 pending, 6 true captures. First retry14:40:43.405002Z -> published45.601291 =2.196s; second group46.456454 -> expansion46.527592 -> publish48.826958 =2.371s. Prior2.487/2.998s; exact boundary discovery remains immediate. Tile-witness optimization preserves authoritative bytes, original budgets and exact seams. No pixel or actual frame-time claim: trace needed for impact; only current logged publication intervals, not input-to-display. Raw aggregate E353-visual-tools-456ba348-20270101-153840459373.log. Object/final proof remaining, then latest origin/Main merge and exact Doti handoffs.

### 2027-01-01 14:56 UTC – Doti – B13 exact ordinary decor readiness
- Candidate 991fc9b8c26fb3f8822328421efb365ccb7fd86f: exact unresolved published nonroad roots, only updated after successful owner publish/activation. O(U) arc tests, steady U=0 is O(1). Split actual ECS/asset proof unchanged; authored original-predicate parity for retry/rebase/LOD/unload/reset, Rustfmt parse and diff checks only.
- Next cumulative static QA of 14 source candidates, no overlap with core snow path or speculative worldpack changes before actual pilot.

### 2027-01-01 15:03 UTC – Doti – cumulative independent static QA
- 14 source candidates examined on 9d7d11c1; no new high-confidence compiler/gameplay blocker identified. Two small HUD display defects to correct. Further exact terrain-query shortcuts identified. Full report: [QA](../abnahme/alw-performance-stack-review-20270101.md). No build/native proof claimed.

### 2027-01-01 15:06 UTC - Kernteam - four actual native passes and immutable preparation reuse
- Pin 07f27ebe191657057db24a90a983f3001d87b3bd normal Opt2 Exit0 346.79s SHA256 4ded1b88ef3411b6b42d5d656f2a44712410092647dc9a6239adc3fbc4b57eb5, unchanged Medium V2 HD Solo stage. Four actual runs Exit0: ground624/624, tree264/264, object108/108 expected current visible mesh frames (996/996), zero missing/endpoint/mount/unavailable/invalid read, three fresh transitions 3/3. Actual canonical object positive ticks16/33, HUD721/721,364/364,476/476 and Plasma454/454 incl299 pending, zero world/HUD blank. 264 tree and 69 object neutral prefix frames are safe short optical strokes, not proof of full-length target impact; visual pixel quality and Koop gate remain separate. Actual logs and captures `E353-visual-tools-07f27ebe-*.log`, `road-walk-visual-tool-07f27ebe-*`.
- Plasma two real configured ground completions, 6/6 real captures. First exact retry 15:05:27.862952Z -> publish29.500045 =1.637s; second begin30.368479 -> expansion30.437220 -> publish32.281781=1.913s. Earlier 3.434/3.431; immediately prior2.196/2.371s. The same canonical bytes and work limits stay; immutable geometry/projection/selection prepared once per member rather than repeated, dropped on cancellation/expansion. Actual CPU parity fixture pending. These are native worker log intervals, not input-to-display. Dedicated `heat:plasmawerfer:trace` building now; E250/E353 not closed. Current performance-specific pin testable; newer Main/Doti integration and refreshed UI stage separate, not claimed in this binary.

### 2027-01-01 15:07 UTC – Doti – H3 static QA correction
- Candidate b06981110089a5476446e43daebc95cde5b6bf3c: exact surviving keyboard alternatives and true P2 shared input-lock hints/reticle; same sampler gate and canonical formatter, no input authority changes. Authored tests, parse 4/4 and diff pass, native/CPU pending.
- Next B3 exact terrain queries in industry_scene and two remote presentation files, no hashed terrain/code owner edits.

### 2027-01-01 15:10 UTC – Doti – B3 exact terrain refactor / final candidate stack
- Candidate 5a70eb976bce4589255e11a1eb33b09741b3739b: four industry radial centers and two remote Dry checks use exact existing APIs; four unnecessary elevation probes per replaced full sample. All real slope/coverage/frost checks unchanged. Authored bit/frame/frost-read-set tests, parse 3/3/diff pass; actual tests not run.
- Source stack feature/doti-performance-sequential-20270101 head 5a70eb976bce4589255e11a1eb33b09741b3739b, 16 source commits touching 24 files. Commit order: 061041cf V1, 934e67d3 B2, 84c0ae77 W1, b852ba27 B16, a5b9bd7c B8, d48b03c7 H5/B17, 81cca07d H1, 9d3fdde8 H2, 1dfae4f5 W2, a1f2d884 B15, 282ac053 P2, 031de809 P1, d4d58c81 B18, 991fc9b8 B13, b0698111 H3 QA, 5a70eb97 B3. 16 source-side candidate packages, not integrated/accepted. No build/GPU on Doti PC. Core compile/grouped tests/pilot requested, remaining architecture explicitly gated.

### 2027-01-01 15:14 UTC - Kernteam - configured impact Chrome Trace and Main integration
- Core source 07f27ebe, native verified above, merged normally with Main as 7ddb2c8855a93296ccd57cd96c15cee02066d29c, no conflicts. New combined UI/shader/Koop checks remain, source does not mean all tickets accepted.
- Actual trace build normal Opt2+perf-chrome-trace Exit0 365.23s SHA256 6d3662ed95f20fd297b2f84a5f763258d1ef2cc0ba0fe07a471124d1e725089e, same stage. Real diagnostic Exit0, 803/803 exact CSV anchors, 178218 events/89047 complete spans, arm400 cutoff804, 404 intervals/10.3102s, p50 12.973/p95 22.645/p99 341.719/max1022.464ms, 16>50ms,15>100ms. Raw trace SHA256 52749560e69edcd0c182837f7512eba18d6de06dd89e78cf13f6474fc85d350e; frame CSV 98dad64d644aea8b9bd578b304dd6c8d2d7b257e27e8273bdb7e0225cf8131fc. Exact evidence private `road-walk-heat-chrome-07f27ebe-plasmawerfer-trace-20270101-161248190981`, summary `E353-heat-chrome-runs-07f27ebe-*.log`. Trace inclusive CPU spans not summed; neither displayed FPS nor GPU timing.
- Three unique real configured apply spans in order of three true positive ground receipts (no source-ID anchor): f443 gap369.634ms main configured_due340.985, heat_apply312.289, whole_cap308.067, story26.552; f607 293.496/272.935/248.028/241.549/23.999ms; f792 161.427/144.507/129.936/127.608/13.081. Thus actual impact freeze is synchronous authoritative whole-cap, separate from async mesh publication. f444 gap74.013 includes 26 hint resolves total60.66ms. Later f793 two cap probes ~112ms plus repeated surveys; f794–801 48 hint reads/frame total104–108ms. f802 680.143ms includes 5 runtime slices, cap_probe556.09; f803 792.844ms cap_probe667.81; f804 1022.464ms includes eight sequential ~112ms cap probes total894.19 prior to Last cutoff (not merely trace cleanup). Exact active center and canonical bytes remain authoritative. Opt-in trace may add overhead, no claim of matching normal displayed frames. Next exact bounded dyadic cap coverage/query and narrow fresh read reuse; cannot drop fixed simulated time or change tool cadence.

### 2027-01-01 15:20 UTC - Kernteam - trace attribution and Doti integration staging
- Exact 07f27ebe trace B/E nesting: 1,716 heat hint resolves; 1,452 parent Update only, outside actual `game_session_dispatch` (2,600.693ms), 145 inside real confirmed runtime fixed slices, 4 actual dispatch, 115 PostUpdate presentation. The 48/49 pre-dispatch calls are native test harness `burst_survey` (seven reach fractions x eight yaw, some rejected), not typical production workload. No production attribution to that sweep. Three actual due whole-cap spans and genuine runtime cap queries remain valid; accumulated catch-up after expensive diagnostic survey may amplify the latter. Keep production and diagnostic overhead separate and preserve measured normal gameplay gates.
- Doti 16 exact handoff source commits through 5a70eb97 copied in original dependency order with provenance into separate feature `feature/core-doti-integration-20270101` pin 8a62cab41dc06d4d45c8fcee750b95fe3c211d5f (no board history, no source path conflicts). Static review done; actual integrated build/CPU/UI/network/worldpack gates pending; not on Main yet. Separate QA-only stage 1123 source rows/533828510 logical bytes, SHA a42167c935d70920b627e477743bbdd3840e50f729abe6d48c386637100fe3e6; 971 verified immutable links, 152 copied rows, only ~11MB new payload; all old rows rehashed unchanged, approved UI and V1 WESL exact. Independent 500k balance retained. No station/production release proof or bypass of old stage pin. Core exact prepared native/trace 07f27ebe already on Main 7ddb2c88.
