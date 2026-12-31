# V2-Weltrezept: explizite Identität, keine automatische Migration

**Stand:** `7613b688` (Medium-Katalog `15036da8`), V2-Dorfmodul `95991fd9`. Scope: `terrain.rs`, `planet_size.rs`, `global_save_adapter.rs`. V2 ändert die Standort-/Slot-Rezeptur, **nicht** das physische Erdprofil oder Frostauflösung. Keine Standardaktivierung; kein Speicherschema-Wechsel.

## Vertrag

- `PlanetSizeProfiles::from_toml` akzeptiert weiterhin ausschließlich Konfigurationsversion 1; `get` und `from_frozen_geometry` liefern weiterhin V1. `PlanetSizeProfile::with_curated_layout()` ist ein expliziter, separater V2-Kandidat für neue Welten mit exakt denselben eingefrorenen Größenwerten. `from_terrain` rekonstruiert ausschließlich den tatsächlichen Marker V1/V2, keine Annahme aus Radius/Raster; andere Versionen/biome-Versionen werden abgelehnt.
- `ForestTerrain::with_selected_recipe` erweitert ausschließlich die Versionsprüfung des Markers 1 auf 1 oder 2. Die bestehende Methode, Erdhöhen, Wasser, Habitate, Samen und Einstellungen bleiben byteidentisch. Legacy ohne Marker bleibt unverändert.
- `GlobalSaveProfile::rebuild` und `recreate_terrain` arbeiten weiter auf dem tatsächlichen eingefrorenen Profil. V2 nutzt einen separaten Hash-Domainprefix und das tatsächliche vollständige Placement-Quellmodul `world_design/village_layout.rs` plus den vollständigen Placement-Entry. V1/Legacy laufen durch den bisherigen E244-Hashpfad nach der exakt geprüften Entfernung der neuen reinen V2-Erweiterungen. Kein allgemeines Marker-Strippen, keine Annahme, dass eine beliebige neue Quelle semantisch gleich sei.
- `FOREST_TERRAIN_VERSION` und `FOREST_LAYOUT_VERSION` bleiben unverändert. V2-Dorfslot-IDs sind nicht V1-kompatibel; keine Umbuchung, Umdeutung alter Frost-/Bauteil-IDs oder automatisches Upgrade.

## Exakte byteweise Projektion

Digest ist die bestehende vierbahnige FNV-Rezeptfunktion inkl. Längen-/Name-Domain, CRLF-Normalisierung und abschließender Null. Keine Sicherheits- oder Signaturbehauptung.

| Quelle | exakter isolierter Digest |
|---|---|
| `terrain.rs`, V1 vor Guard | `7a8df1641394a71369bfe6ffd75d5349c41d576a514a51243bda8b68405d1397` |
| `terrain.rs`, V1+V2 Guard | `76de150a0f210e3d47a0e8f5aec46706b8e4e51b63e114e531aa72e0870a32e3` |
| `preview_world_placements.rs`, Ausgangsstand | `4f2493b9619057f71ae62276c694154da1b866908d3ef1d27cbe2c5c48dbe7ce` |
| Placement V2 nur Re-export (`95991fd9`) | `67d63acef3169c6f5c61dd699c2165824dbdb651dd49e330f253a94057ab7003` |
| Placement Re-export + vereinbarter exakter 3-Zeilen-Dispatch | `613be08dc5e78e81f60c67a4559008c33be443e162a538ae204331bdbacafbaf` |

Die Guard-Projektion ist nur für V1-Terrain aktiv. Die Placement-Projektion prüft den vollständigen neuen Digest, genau einmal vorhandene bekannte Blöcke und den vollständigen rekonstruierten alten Digest. Fremde/zusätzliche Änderungen bleiben gehasht, statt versehentlich als alte Welt durchzugehen. Das alte E244-Snippet wird anschließend unverändert projiziert. `layout.rs`, `preview_building_data.rs`, `preview_world_support.rs`, Homebase-Plan und alle bestehenden geometrischen V1-Hashinputs unverändert.

**Vorhandener Altstand-Hinweis:** Der tatsächliche Layout-Quell-Digest des Baselines ist `a5bf20bb137878c57605d4d7269c70ad8fe826eb48321f840085fcb8ca0b25c2`, nicht der alte gepinnte E289-Wert `9b93709b4d545aedbc3fc52bd45ee862c16c6d9fc80316e592d23ebb4bac93692`. Bereits `0798a517` (Moduleinführung) und `155b5174` (SpatialCapIndex) haben die bisherige E289/E290-Quellprojektion außer Kraft gesetzt. Diese Arbeit erhält den **realen Baseline-Digest**, nicht einen behaupteten älteren Digest. Bereits abgelehnte historische Saves bleiben abgelehnt; diese Arbeit repariert nicht die separate historische Rezeptkompatibilität.

## Ausgeführt, isoliert, ohne Cargo/GPU

1. Mit gecachten echten `bevy_math`-/`fastnoise_lite`-Rlibs (`rustc --edition 2024 --test -O`) die tatsächlich neuen Recipe/Hilfsfunktionen aus `global_save_adapter.rs` extrahiert und gegen echte Git-Blobs `HEAD:terrain.rs`, `HEAD:preview_world_placements.rs`, `95991fd9:preview_world_placements.rs` sowie den exakt vereinbarten Dispatch-Kandidaten ausgeführt. Test `exact_identity_bytes` PASS: gleiche normalisierte alte Bytes für Export und Dispatch, CRLF-Invarianz, zusätzliche Mutation wird nicht entfernt. Der Dispatch-Kandidat ist hier ein Bytevergleich, kein produktiver Spielstart.
2. Dieselbe Harness kompiliert echtes `terrain.rs` und `biome.rs` aus dem Arbeitsbaum: `terrain_marker_exact_physical_parity` PASS, 3 Radien × 4096 gleichmäßig sphärisch verteilte Richtungen (12.288) auf Seed 42 mit exakten Bodenpositionen, Wasserklassifikation und Biome-Mix V1/V2 gleich; unterschiedliche Marker und Version 3 abgelehnt. Laufzeit 0,11 s. Temporäre EXE/Quellen entfernt.
3. Repo-Regressionen ergänzt: tatsächliche Quellprojektion und fail-closed Mutation, explizite V2-Rekonstruktion, kein Geometrie-Upgrade. Echter integrierter Cargo-Test noch offen. Isolierter Branch enthält das fremde V2-Modul absichtlich nicht; `include_bytes!` benötigt es im kombinierten Kandidaten. Der Roh-Hash ist absichtlich nur kompatibel mit der exakt abgestimmten Integration.

## Produktive Aktivierung/Restore/Koop: verbleibende Gates

- In der zentralen kanonischen `preview_world_placements::place_village` muss der exakte Marker-Dispatch nach der bestehenden Terrain-Provenienzprüfung und vor der alten Placement-Logik eingeführt werden; `return place_village_v2(layout,terrain,id).map(|p|p.buildings);` ausschließlich für Version 2. Die vorhandenen produktiven Aufrufer (Homebase, `global_decor_stream`, Objekt-Frost/Replica/Area, Peer-Support/Open-Ground, Museum) nutzen diese Funktion. Ohne Dispatch **kein V2-Profil aktivieren**. `place_village_v2` allein ist nicht das produktive Spiel; Plaza/Dekor zusätzlich in die vorhandenen Render-/Support-/Frost-/Kollisionspfade integrieren. Tatsächlich physische weitere V2-Quellen müssen im V2-Identitätsvertrag gepinnt werden, bevor sie produktiv werden.
- `product_startup.rs::selected_roles` friert aktuell `sizes.get(size)` und die freigegebenen Solo-/Host-Fingerprints ein. `planet_dir`/`role_slot_name` benutzen weiterhin nur Größe und Rolle. V2 muss in einer expliziten separaten neuen-Welt-Aktion/neuem Slot und passendem freigegebenen Profil verankert werden. Niemals einen bereits vorhandenen V1-Slot mit V2 öffnen oder löschen. `load_selected_*_checkpoint` und paged Variante prüfen bereits über den übergebenen `GlobalSaveProfile`; eine passende Größe ist nur ein Kandidat. Für Restore erst exakte gespeicherte `ForestWorldIdentity` gegen den explizit eingefrorenen V1/V2-Kandidaten prüfen und anschließend alle bestehenden Checkpoint-/Wallet-/Schema-/Ledger-Gates ausführen. Kein Ausweichen auf eine neue Welt nach Mismatch.
- `GlobalCoopAdapter` bindet tatsächlichen `selected_recipe` Marker plus Weltprofil/Frostauflösung; `global_story_wire::add_selected_layout_marker` hasht bereits `recipe.version`, Regionen-Identität ebenfalls. Neue V2-Host-/Guest-Einladungsfingerprints dürfen erst nach tatsächlichem gemeinsamen V2-World-Rebuild veröffentlicht werden. V1 Host und V2 Guest (und umgekehrt) müssen sich explizit ablehnen. V2-Joins, Host/Guest Rejoin, Objekt-ID/Frost- und Geld-Ledger-Konsistenz, Native-Placement-/Kollisionsbelege und V1 gespeicherte echte Runde in unverändertem Slot nachweisen. Keine native Abnahme behauptet.

## Kombinierte Nachprüfung `4dedc3f9`

Isolierte Rust-Harness (`rustc --edition 2024 --test`, keine Cargo-/GPU-Nutzung) mit den echten Git-Blobs aus `7613b688` und `4dedc3f9`, statt eines synthetischen Dispatch-Kandidaten: **1/1 PASS**, 0,03 s. `actual_combined_legacy_selected_source_inputs` vergleicht die normalisierten tatsächlichen Vorher-/Nachher-Inputs sämtlicher Rezeptquellen: Terrain-Guard, vollständige Placement-Projektion inklusive E244, Layout-Bytes (Legacy/selected unreserved/selected reserved), Support (Legacy/selected), Homebase, Cabin Data und Biome. Der tatsächliche Dispatch-Digest ist exakt `613be08d…`; keine zusätzlichen Änderungen wurden entfernt. Dies ist ein byteexakter Quellinput-Beleg, keine native alte Spielstandabnahme. Die nachfolgenden V2-Detail-/Homebase-Erweiterungen benötigen ihre eigenen exakt gepinnten Projektionen.

### Konkreter Entwicklungsstart (nicht das freigegebene Produkt)

- `examples/forest_planet_global_play.rs::NativePlanetSelection::requested` ist bereits der echte ausgewählte Größen-/Seed-Bootstrap für den vollständigen nativen Fieldbook-Entry. Hier eine optionale, streng geparste Entwicklungswahl `FOREST_PLANET_RECIPE=curated-v2` (nur explizit mit `FOREST_PLANET_SIZE`; ohne Wert exakt bestehendes V1) einführen. Eine unbekannte/fehlkonfigurierte Kombination muss zurückgewiesen werden. `world_source_for_size(selected.selected,selected.seed)` und der bestehende Vergleich mit `global_save_profile` erhalten dann den wirklichen V2-Marker; nicht separat einen dekorativen V2-Katalog anzeigen. Seed 42 entspricht den überprüften Katalogen.
- Für die tatsächliche paged Stations-/Generator-/Fleet-Route die bereits geprüften Capability-Flags des letzten nativen Kandidaten beibehalten, nur die neue explizite Rezeptwahl und neue private Pfade setzen. `FOREST_BOOK_PAGED_SOLO_SLOT` für Solo; Host/LocalSplit nur des passenden Modus. `Start-ForestCandidate.ps1` entfernt geerbte FOREST_-Variablen vor Child-Start und legt die private Rolle je Paket/Größe unter USERPROFILE ab. Rezeptwahl explizit im gestarteten Child setzen, z. B. eigener `planet-medium-curated-v2` Ordner unter dem realen privaten USERPROFILE und normaler paged Checkpoint-Dateierweiterung. Keine ältere Slotdatei, keinen Wave2-Pfad, keine laufende Sitzung berühren. Kein globaler Umzug oder automatischer Upgrade. Bei `FOREST_PLANET_SIZE_RESTART` muss dieselbe Rezeptwahl samt separatem Pfad konsistent weitergereicht werden; bis dahin kein automatischer V2-Neustart. Produktstart untersagt weiterhin FOREST_-Entwicklungsvariablen.
- Der aktuelle `examples/support/forest_session_size_invite.rs::parse_body` liest zwar `lines[7]` (Rezeptversion), konstruiert aber nur `sizes.get(key)`, also V1. `encode_body` enthält die tatsächliche Version bereits. V2-Koop bleibt bis zur expliziten Parser-/Supervisor-Erweiterung blockiert: ausschließlich Rezeptversion 1 oder 2 lesen, den entsprechenden eingefrorenen Profilkandidaten wählen, sämtliche bisherigen Terms und den echten Layoutdigest/Fingerprint vergleichen. Das automatische Guest-`hint.size()!=selected` bleibt strikt. Keine unbekannte Versionsannahme, keine Fallback-Migration. Erst anschließend Host/Guest-Test beider Versionen sowie explizite Mismatch-Ablehnung und rejoin.

## Exakte finale Support-/Homebase-Erweiterung der kombinierten V2-Rezeptur

Die abgeschlossenen unabhängigen V2-Quellkandidaten (Homebase und Detail-Support) wurden aus tatsächlichen Agent-Arbeitsbäumen, nicht nachgebildeten Snippets, geprüft. Die 8 bzw. 10 vollständigen Markerblöcke lassen sich bytegenau auf die vorhandenen `4dedc3f9`-Baseline-Quellen zurückführen (LF/CRLF-normalisiert); es gibt keine Löschungen der bestehenden Bytes. Die projektierten Blöcke sind ausschließlich der separat aktivierten V2-Aufnahme/Reservierung bzw. dem leeren V1-Resident-Detailindex zugeordnet. Neue physische semantische Pfade dürfen nicht allein aufgrund ihrer Marker ausgeblendet werden. Exakte vollständige Digest-Paare und Markeranzahl sind verbindlich.

| Domain/Quelle | Alt vollständig (V1 aktuelle Baseline) | Neu vollständig (V2), Markeranzahl |
|---|---|---|
| `building-support` / `preview_world_support.rs` | `e21680463b830bce9f8c94fcd4f71f5cf0a73f229069d522e5abee4be59be873` | `54e25ebd02bd17f31f6db41d7d65e254b2e2c26f6cf2e2c99d4df6f04a40e08b`, 10 `V2_DETAIL_SUPPORT` |
| `normal-homebase-construction` / `global_homebase.rs` | `f2562f8694e3eddee38025e3cc8d7cd8cce14541323afaadb537819ddcfc2abf` | `f0e8026e91031b6ec16616e6a8497ead6aabf4f07cbad406bba9dc6be55067bd`, 8 `CURATED_V2_HOMEBASE` |

V1 selected hash nimmt den verifizierten ursprünglichen Support, Legacy projiziert anschließend zusätzlich wie bisher den exakten E290-Block auf den alten Support-Rezept-Digest zurück. Bei reservierter V1-/Legacy-Homebase wird der exakte ursprüngliche isolierte Homebase-Digest in unveränderter Reihenfolge verwendet. V2 nutzt die vollständigen neuen Quellbytes, ohne Rückprojektion: tatsächliches `world_design/village_layout.rs`, `world_design/village_decor.rs` (stabile Detail-IDs und Posen) und `world_design/village_support.rs` (Kollisionskatalog), vollständigen Support und bei Reservierung vollständigen Homebase-Digest. Der neue Detail-Support prüft explizit den Terrain-Rezeptmarker V2, nicht lediglich die sichtbaren IDs eines Platzes.

**Ausgeführter Nachweis, 1/1 PASS, 0,12 s:** `actual_final_legacy_selected_source_inputs`, isolierte Rust-Harness mit den tatsächlichen finalen Support-/Homebase-Arbeitsbaumdateien + allen übrigen tatsächlichen `4dedc3f9`-Quellen sowie alten Git-Blobs aus `7613b688`. Verifiziert vollständige Bytegleichheit des normalisierten alten Source-Inputs für Legacy/selected unreserved/selected reserved, exact V2 Placement Guard, neue Support- und Homebase-Digests, Umschaltung der beiden Cache-Inputs, Legacy E290-Projektion, CRLF-Parität und mutierte unbekannte Quellen bleiben vollständig gehasht. Temporäre EXE/Quellen gelöscht. Nur die geprüften exakten Quelldateien dürfen unverändert integriert werden; jede noch folgende Änderung an ihnen braucht erneute Prüfung/Pins, andernfalls wird absichtlich nicht auf V1 projiziert. Der zusätzliche integrierte Test `curated_profile_is_a_distinct_immutable_world_not_v1_migration` prüft tatsächliche V1/V2-Saveprofil-Erstellung, Recreate/Rebuild und Cross-Rejection mit kleiner Welt im nächsten regulären Build; hier nicht ausgeführt. Kein vollständiger Profil-/Save-/Koop-/Spielstartnachweis.

## Final explicit curated V2 physical recipe compatibility

Basis `c62a252d`, Board reservation `9257095c`. No default activation, no geometry/raster migration or new persistence/transport authority. The TOML selector remains historical V1; curated recipe is explicit, same size/raster/biome terms without guessing from geometry.

## Exact Homebase source identity

Independently read the actual final 25-block `global_homebase.rs` in agent4's assigned worktree. Normalized full SHA256 `67a62df767593850bab49eb8b275ea6e50b95162f84e023cdc6bd7b4375338ee`. Exactly 25 properly paired beginning/end lines remove only V2-marked additions. Remaining normalized SHA256 `04e020739b6e6eff7ac0f84b3381cc48b80ca4b3225ba386c0913f10f1c093ff`, identical byte-for-byte to the recovered original from the existing eight-block candidate.

The repository's existing four-lane FNV Recipe domain `normal-homebase-construction` independently reproduces:

| Source | Full digest |
|---|---|
| Exact historical V1 projection | `f2562f8694e3eddee38025e3cc8d7cd8cce14541323afaadb537819ddcfc2abf` |
| Initial eight-block candidate | `f0e8026e91031b6ec16616e6a8497ead6aabf4f07cbad406bba9dc6be55067bd` |
| Final 25-block candidate | `71b1b4bcc379dad04a834dec7d9322954b0da8c91425339e948a38fa11a69ea2` |

Both exactly proven input sources may project to the same historical V1 bytes, but only with their exact complete source digest, exact marker count and recovered V1 digest. Unknown edits, changed/missing markers or changed non-V2 bytes remain fully hashed. The selected V2 recipe always hashes actual full current layout and full Homebase source in its own construction domain, including the count of exact raw excluded vegetation IDs **even if count is zero**. V1 and legacy branches remain unchanged, including absence of a construction domain for historical unreserved worlds. This is a new not-yet-released V2 physical identity, not a save migration.

## Actual direct CPU proof

Actual source extraction from `global_save_adapter.rs` included the original profile, full recipe/digest/projection functions and extended genuine terrain/layout test; frozen identity structs and validation from `save.rs`, actual `planet_size`, `terrain`, `layout`, `thaw` modules and cached Rust dependencies. The temporary compile-only wrapper uses the actual final Homebase input via absolute include, while all other source includes use `c62a252d`. No fictional digest, terrain or profile. Direct rustc opt2, no Cargo/GPU. Exit0:

- `EXACT_HOMEBASE_PROJECTION_FINAL_PASS`: final 25-block exact digest/old projection, CRLF normalization, modified source fails closed.
- `FROZEN_SELECTED_V1_V2_RECREATE_CROSS_VERSION_AND_ZERO_VS_ONE_EXCLUSION_PASS`: genuine selected Small V1 and V2 layouts/terrain, same geometry but distinct canonical frozen identities, exact recreate/rebuild, reverse cross-recipe rejection, independently matching origin, actual raw vegetation ID exclusion gives a new exact V2 identity whose rebuild matches. No full-size frost allocation.
- `PREEXISTING_LAYOUT_PROJECTION_FAIL_CLOSED`: the separately existing current layout digest `a5bf20bb137878c57605d4d7269c70ad8fe826eb48321f840085fcb8ca0b25c2` differs from the pinned E289 `9b93709b4d545aedbc3fc52bd45ee862c16c6d9fc80316e592d23ebbbac93692`. Historical layout projection therefore leaves exact whole source untouched. Its pre-existing strict old layout test remains a real failure; no updated pin, bypass or claim of old save byte compatibility for that unrelated source drift. Terrain and support source digests currently match their existing exact guards. Separate follow-up needs independently reviewed semantic/source compatibility proof for layout, not blindly updating a hash.

Shared integration must use the exact delivered final Homebase source (the worktree's pinned baseline physically has the earlier eight-marker candidate), rerun complete Rust source tests, and account for any additionally coordinated physical foundation source changes before deriving the final V2 identity. Native actual Homebase/paid station and local/remote Save/Koop authentication remain independent gates. No native/GPU, paid-operation or actual old file restore PASS claimed here.


## Final station physical recipe (independent foundation delivery)

The actual final sources in agent6's isolated foundation worktree were read and verified independently. `preview_world_support.rs`: normalized SHA256 `2fcb1c6988c2007f2e656a1f73df507194efa800a372f09efbfa3c52d376ab0a`, full `building-support` recipe digest `b6f9d4e31e58ea2d59c15d87999291c424db72b9954be67fcf2e464b57ebf261`. Removing exactly four complete `V2_STATION_FOUNDATION_{BEGIN,END}` blocks reproduces the exact existing 65,462-byte support source, including its ten earlier V2 detail blocks, and its pinned digest `54e25ebd02bd17f31f6db41d7d65e254b2e2c26f6cf2e2c99d4df6f04a40e08b`. This prior exact source in turn takes the existing historical detail and E290 projections. No source other than exact independently verified inputs is projected.

V2 now explicitly hashes both actual physical station sources, even before purchase; V1 source domains do not change:

| Full actual source | normalized SHA256 | Existing Recipe algorithm under new V2 domain |
|---|---|---|
| `preview_station_contact.rs` | `132e1861578f2199482b54d874ca075fa4a9fa521d8a9621611b2195f90bd9c4` | `curated-station-contact-v2`: `051f88594aafbb3668476251d0332b62bfb9403a2270f4648ad707251df76078` |
| `world_design/station_foundations.rs` | `6be22ef0ec6c4c0f923e828f0d0d3c1c3a3a9b2d59e47671bb604ad62aaedb84` | `curated-station-foundations-v2`: `10063a71fceafba34f381a9481dc7d39de190548ea33fc8d95ce3a526ad9f4c0` |

The complete actual current foundation support source remains hashed in V2. Final runtime paid-station/vehicle/first-contact behavior belongs to the actual station integration proof, not this recipe witness. No source files owned by agent6 changed here.


## Independent historical layout audit and explicit compatibility boundary

Basis `d34425ba`; exact historical source recovered directly from Git `1e483971:src/forest_planet/layout.rs`, normalized SHA256 `590a2dd14d79cfb651c302e7fe00c9ab20674e3dbe67fa8fd4368c8947656214`, existing E289 Recipe digest `9b93709b4d545aedbc3fc52bd45ee862c16c6d9fc80316e592d23ebbbac93692`. Actual intermediate `0798a517` adds only the road-proximity module declaration (Recipe `a07ac8590fec015b79d40402431870e10a8caa31e3f080ae0b6880953eb915ba`). Actual `155b5174` introduces the derived SpatialCapIndex (current Recipe `a5bf20bb137878c57605d4d7269c70ad8fe826eb48321f840085fcb8ca0b25c2`, normalized SHA256 `e357b1a51986e9ad4c9683d37c5cc27841c6e4e22d113552546a10c16214e45e`). The exact 20 reverse-diff ranges recover the older source verbatim (no general approximate projection). Derived index is constructed after final immutable geometry; conservative spherical cap broad phase, chord padding, original ordered candidate indices, full fallback on numerical exceptions. The authoritative road/village narrow predicates, generated records, vegetation random IDs, density rules, exclusion and authored geometry remain unchanged. The new cell-cache broad phase uses proven coarse-cell angular enclosure and at most 3m margin, retains full fallback, no persisted alternate data. The separate `road_proximity_index.rs` is a query acceleration for rendered caps, not old persisted state. These are source-review findings, not a claim of exhaustive floating-point proof.

Actual direct Rust opt3 dual-module CPU witness compiled the precise Git old layout blob and actual current layout simultaneously with the same genuine `ForestTerrain`; original/current module type identities remain distinct. All complete village/road records compare canonical Debug representations (shortest roundtripping f64 values), density values compare exact bits. Each sample checks exact road/village results for margins 0, .9, 3, 140m and `f64::MAX`, including every road's midpoint, mathematically offset exact edge, 1e-8/3m outside, all village boundaries, poles/face edges and 2048 global directions. Vegetation uses stratified cube cells and sampled boundary cells, comparing all stable actual anchor records and one actual Homebase exclusion per world. No second placement generator invented, no full frost grid, Cargo, GPU or source edits to Doti-reserved layout. Actual five-world witness:

| World / seed | Villages | Roads | Exact road/village queries | Vegetation cells | Actual vegetation records | Actual elapsed |
|---|---:|---:|---:|---:|---:|---:|
| Selected Small / 42 | 6 | 182 | 27,960 | 388 | 7,299 | 3.717s |
| Selected Small / 137 | 6 | 187 | 28,160 | 386 | 7,961 | 3.730s |
| Selected Medium / 42 | 24 | 939 | 58,600 | 395 | 7,486 | 16.273s |
| Selected Large / 42 | 120 | 4,857 | 217,240 | 385 | 15,299 | 125.472s |
| Legacy Small / 42 | 6 | 183 | 28,000 | 385 | 9,855 | 2.714s |
| Total | **162** | **6,348** | **359,960** | **1,939** | **47,900** | one layout per source/world |

Exit0 `ALL_5_REAL_OLD_CURRENT_LAYOUT_PARITY_PASS`. Strong actual representative physical parity, not exhaustive all possible numeric inputs or pre-existing save file acceptance.

**Compatibility policy:** the presently shipped/current V1 identity must remain the current `a5bf20…` source, including saves created after those audit changes. The test-only `audited_pre_spatial_layout_bytes` requires full old/current digests and exact reverse line ranges; its regression recovers the historical E289 source and earlier E290/legacy chain, asserts exact CRLF behavior and mutation rejection, and explicitly asserts that both existing runtime current V1 projections stay byte-for-byte unchanged. No runtime call uses the older reconstruction. The existing strict historical layout test still fails because its expected raw E289 digest differs from the actual current source by these known commits. This gate is not erased, ignored or relabelled as a pass.

An explicit future compatibility option could recognize the old complete stored profile only in an explicitly user-approved legacy recovery/import path which reconstructs the exact old domain and verifies the entire actual stored layout, frost/ledger, world fingerprint and source identity, then atomically writes a new non-overwriting current-world checkpoint. Do not silently accept the old digest alongside the current digest in normal save/rejoin or change the network fingerprint. Actual old and intermediate files, monotone paid ledger and hostile foreign checkpoint tests must drive such a migration; test-only source reconstruction is not an implemented migration. No real files migrated in this audit.

The combined actual direct Rust proof for final station + recipe (actual source extraction and final agent6 physical bytes, same genuine Small profile test) additionally exited 0 with `EXACT_FINAL_STATION_SUPPORT_PROJECTION_CHAIN_PASS`, `AUDITED_OLD_LAYOUT_BYTE_RECOVERY_PASS_CURRENT_V1_UNCHANGED_OLD_GATE_REMAINS_FAIL_CLOSED`, `FINAL_STATION_FROZEN_SELECTED_V1_V2_RECREATE_CROSS_VERSION_PASS`. The exact final station extension chain (station→detail→selected E290→legacy), CRLF, changed-source fail-closed, exact old layout source equality against Git blob, current V1 source unchanged, real V1/V2 rebuild/recreate/rejections and zero/nonzero real vegetation IDs all ran. No Cargo/GPU, no real checkpoint or network acceptance asserted.
