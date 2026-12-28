# E245 – Globaler einmaliger Objekt-Wärmeimpuls (CPU)

**Status: 2/2 tatsächliche GLB-/Routingverträge grün, native Sicht-/Koop-Abnahme offen.** Basis `cdee001d`.

## Anschluss (eine Takt-/Zahlungsautorität)

`BodyHeatAim { frame, origin, forward, eye_height_m }` ist die tatsächliche akzeptierte lokale Host-Kamera in Body-Space, reale Stance-Höhe und aktuelle Frame-Provenienz. `resolve_heat_target(world, &SceneContactQuery, terrain, &FrostSurface, &ForestTool, aim, thickness)` prüft zuerst die Vorbedingungen des bestehenden kanonischen Bodenpickers und bestimmt dessen tatsächlichen ersten Bodenkontakt, ohne Szene-Blocker. Es prüft dann den sichtbaren gemeinsamen Szenepicker auf der ganzen E278-Envelope mit diesem kanonischen GroundWitness. Kein frei behaupteter `GroundWitness::Miss` von außen. Fehler fail-closed, kein Ground-Fallback. Bodenkontakt innerhalb erweiterter Bodenreichweite für Hauch/Feuerstock; jedes Objekt bleibt exakt auf Basis-Reach begrenzt, auch ein ferneres Szenenobjekt blockiert den Boden. Nahe Solid/Objekt gewinnt den bestehenden Coincidence-Vertrag; kein Durch-Wand-/Far-Side-Schmelzen.

`HeatTarget::{Ground,ExposedGround,Object,Blocked,Miss}`; `.eligible()` nur Ground mit Frost oder sichtbares erreichbares Objekt. Caller ruft **einmal** den vorhandenen `ForestEconomy::tick_heat(dt, held, target.eligible())` für den akzeptierten Host-Substep auf. Für jedes wirklich konsumierte `HeatPulse` genau einmal `dispatch_consumed_pulse(world, &SceneContactQuery, terrain, &mut frost, &mut economy, &mut marks, aim, thickness, pulse)`. Der Adapter hat bewusst keinen neuen Takt, Cooldown, Receipt-Replay oder Netzwerkautoritätsweg; Pulse stammen ausschließlich von der bestehenden vertrauenswürdigen Host-Economy (Katalogprofil defensiv geprüft, keine separaten Pulse erzeugt). Nach jedem Pulse aktuelle Geometrie/Bodenwitness neu bestimmen. Kein Caller darf denselben Pulse nochmals an den bisherigen Heat-Tick übergeben.

- `PulseOutcome::Ground(GlobalHeatReceipt)`: exakt derselbe bestehende `apply_budgeted_disc_with_before` + `record_area` Pfad, unveränderte Budget-/Radiuswerte; einziger Auszahlungspfad. Native Root liefert Receipt/Before/Deltas an vorhandenen dirty/story/economy observer.
- `PulseOutcome::Object(ObjectMarkResult)`: erneute echte Sichtbarkeits-/Base-Reach-Prüfung mit `GlobalObjectMarks::confirm_reachable`, ausschließlich lokalisierte visuelle Markierung, keine Ground-Maske-/Ledger-/Wallet-Veränderung. `.visual_changed()` nur bei tatsächlich geändertem Objektmarkenzustand bzw. Ground-Delta. Objekt-Repeats bei gesättigter Marke liefern kein Delta und keine Auszahlung. `ObjectMarkResult.outcome.ground_blocker_m()` hält Bodenseite blockiert; kein Fallthrough.
- `PulseOutcome::NoChange(HeatTarget)`: miss, exposed, blocked nach erneuter Prüfung; keine Buchung, keine erfundene Flächen-Receipt. `.newly_thawed_m2()` bleibt null. Fehler unterdrücken jeden alternativen Heat-Fallback.

## Headless-Vertrag

`cargo test --locked --offline --example forest_global_object_heat_cpu` mit tatsächlichem Stage `FOREST_ASSET_ROOT=runtime-assets-beta-4815edf4` (direkter gecachter Bevy-rustc gezielt 2 Tests). Echte originale Frost-Dach-GLB-/Cap-Geometry, stabile DecorId, tatsächliche Seed-42 Platzierungen und gemeinsame Mesh-Szene; Fixture publiziert geladene Originalprimitiven explizit als sichtbar/aktiv (kein asynchroner Loader-/Render-Nachweis).

- Reale erzeugte Birken-Kappe (33.120 Quellvertices, 17.011 Cap-Vertices, nach lokalem tatsächlichem Hauch 17.026) mit unveränderter Nachbar-Kiefer (20.281 Cap-Vertices). Tatsächlich konsumierter Hauch-Impuls 0,01m², **0m²** Objektledger, Wallet unverändert, gesättigte Wiederholung unverändert und verfälschtes Budget abgewiesen. LOD1/Revisit echte geometrische Kappe und stabile Marke. Separate kanonische Ground-Receipt **0,009975696 m²**, Objektmarken unverändert. 1/1 in 10,06s.
- Reales Frost-Dach-Primitiv, tatsächlicher erster Kontakt 0,250000 m; Wiederholung unverändert, gleiche reale Geometrie als Solid blockiert, Rebase-Abweichung 0,00000236 m. Keine Objekt-Flächenzahlung, Ground-Snapshot/Wallet unverändert. 1/1 in 10,19s.

Native zentrale Gameplay-Bindung, Modelle/Sound/Sicht/Koop sowie endgültige echte zusammenhängende Wand-/Dach-/Baum-Abnahme bleiben offen. Kein GPU-Lauf. Eigene CPU-Testexe nach Aufzeichnung entfernt.
