# E263 – Globale gemeinsame Fuss-Tools (CPU-Vertrag)

**Status: 56/56 CPU-Tests grün; native Integration und Abnahme offen.** Keine neuen Modelle, keine zweite Renderpipeline, keine geänderten Katalogwerte. Basis `670a58b9`.

## Anschluss

`global_tool_presentation::ToolPresentation(asset_root)` installiert unverändert `tool_vfx/runtime.rs`: original E226-Hände/Modelle, Grip-/Effect-Knoten, bestehende Effektqualität/Depth/Animation. Root-System nach akzeptiertem Gameplay-Tick und vor `Present` einplanen; `ResMut<GlobalToolFrame>`, `ResMut<ToolView>` plus tatsächliche `ForestEconomy` einreichen.

`submit_tool_view(&mut tracking, &mut view, &economy, ToolFrameInput{...})` nimmt die Body-Space-Kamera (`eye`, `forward`, `up`), die aktuelle `LocalFrame`, tatsächliche Stance-/Supporthöhe (`eye_height_m`, `clearance_m`) und autorisierte Capture-/Shop-/Fahrzustände. Tool-ID/Reach/Width/Interval stammen aus der vorhandenen Economy. Für optische Aktivierung `preview_economy::ToolUse::advance` wiederverwenden; dessen `.trigger` zählt keine Fläche. `fresh_pulse` muss eine wirkliche neue, zu diesem Tool und aktuellem Kontakt gehörende Thaw-Delta-/Objektmarkenbestätigung sein, keine bloße Heat-Offerte. Nach einem frisch bestätigten Kontakt gilt für den Einschlag der Vorzustand der Frostoberfläche.

`ToolContact::Ground { contact: GroundContact, normal, snow_present }` benötigt tatsächlichen Boden-/Schneekontakt; die Bodennormale steht in `terrain.sample(contact.direction).normal`. `Object{point,normal,confirmed}` ist ausschließlich das sichtbar bestätigte Objektsegment im Basis-Reach; `Blocked{surface}`, `Miss`, `Unavailable` sind getrennt. Nur finite Punkte auf dem tatsächlichen Kamerastrahl werden akzeptiert. `Aim::Idle/Free/Exposed/Blocked/Contact`; nur bestätigter aktueller Kontakt kann den echten Puls darstellen. Unverfügbare Geometrie cancelt Effekte. Shop/Fahrt/Fokusverlust versteckt Hände und Effekte. Floating-Origin-Wechsel setzt den gemeinsam genutzten Animationszustand vor Animate zurück (alte Splash-/Endpunkte verschwinden), reduzierte Qualität bleibt erhalten. Keine Heat-/Economy-Funktion im Presenter; Root muss tatsächliche autoritative Daten liefern, nicht Gastwerte.

## E278 stehender Hauch/Feuerstock

`standing_ground_reach` übernimmt lokale Stance-Geometrie (1,68 m stehend/0,43 m crouch, Anstieg auf Stand begrenzt, nur `atem`/`feuerstock` nach unten). `tick_global_heat_with_standing_receipt` ist opt-in mit `eye_height_m` vor Observer. Strict-API bleibt unverändert für bisherigen Caller. Root muss **zuerst** über die gesamte neue Envelope den echten Szenepicker ausführen und früheste Solid-/Object-Distanz weitergeben. Verlängert ausschließlich die Bodenprüfung; Objekt-/Wand-/Dach-/Baumkontakt bleibt auf Basis-Reach begrenzt. Hindernis innerhalb erweiterter Strecke verdeckt Boden auch jenseits Basis-Reach. Unbekannte Geometrie fail-closed. Hauchbudget/Radien/Cooldown/HeatPulse bleiben Katalogwerte, keine zweite Flächenquelle, unveränderte Erde.

## Nachweis

`cargo test --locked --offline --example forest_global_tool_cpu` (direkter gecachter Bevy-rustc verwendet, keine GPU) mit `FOREST_ASSET_ROOT` auf echtem Stage `runtime-assets-beta-4815edf4`. Seed 42, Radius 2.000 m:

- Hauch: realistischer stehender Bodentreffer 1,530000 m, Basis 0,500000 m, Grenze 2,150581 m; Budget **0,010000000 m²**, tatsächliche Fläche **0,009977934 m²**. Feuerstock: Bodentreffer 1,530000 m, Basis 0,700000 m, Grenze 2,316247 m; tatsächliche Fläche 0,014999772 m². Szeneblocker zwischen Basisreichweite und Boden ergibt keine Buchung; horizontale/aufwärts/stark erhöhte/crouch Vergleiche entsprechen lokalem E278. Fernes Objekt gibt keinen Hit/pulse; Exposed, Blocked, Unavailable keinen pulsierenden Schneekontakt; Shop/Fahrt/Fokus versteckt Tools. Body-Space-Kontakt über 30 m Rebase gleich. Erde unverändert; Economy-Fläche entspricht kanonischer Thaw-Fläche.
- Originale reale `models/e226/feuerstock_lod0.glb` (8 Nodes, 2 Meshes) mit Grip_R/Grip_L/Effect/Joint_Strike, beide originalen `models/player/hand_{r,l}.glb` (je 26 Nodes/16 Meshes) mit passenden Grip-Knoten geladen. Kein behaupteter gerenderter Pixel-/Material-/Mount-Erfolg.
- 56/56 gesamte CPU-Verträge (1,27 s Ausführung); einschließlich ursprünglicher VFX-Tests und expliziter Rebase-Löschung von Splash/Endpunkt bei erhaltener Qualität. Native zentrale Globeeinbindung, Modelle/Materialien/FX/Sound, Shop-/Fahrzeugwechsel sowie tatsächlicher Koop-Reach/Autorität sind offene Gates. Kein GPU-Lauf während User-Playtest.
