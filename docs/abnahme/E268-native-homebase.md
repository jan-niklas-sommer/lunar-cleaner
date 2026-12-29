# E268 / E129–E130 · Explizite normale Original-Homebase – Quellpfad

## Vorhandene Originale, keine neuen Modelle
Original `art/claude-cozy/infrastructure/base/models/homebase_lod0.glb` (Runtime `forest/claude/infrastructure/base/models/homebase_lod0.glb`, Git-Blob `ffe2d4ccc6abdabba40f17c950f806d8f0de552b`, 13.021.196 Bytes, FNV64 `2922723052f997f7`). Die gemeinsame bestehende Verpackung liefert Originaldatei und Texturen. Der neue explizite native Loader prüft vor der Session-Anbindung die echten bereitgestellten Bytes, die importierten Meter-Anker (Ground, Deck, Ramp Toe, Roof Underside, beide Lampen), eindeutige originale Tür-/COL-Namen sowie echte Mesh-Vertices und Größenhülle. Die Hülle dient nur der Prüfung, nicht als zusätzlicher Collider.

Alle 18 GLB-JSON-Header der 6 vorhandenen Werkstatt-/Hangarvarianten × 3 LODs wurden statisch gelesen: gegenüber `docs/abnahme/E129-E130-station-authoring.toml` überall exakt 38/38 bzw. 61/61 akkumulierte Markertranslationen (maximaler auf 7 Nachkommastellen ausgegebener Fehler 0,0000000 m), alle Marker ohne Mesh, 8/9 echte COL-Mesh-Namen; 2 reale Werkstatt- bzw. 3 Hangartür-Joints. Das ist **Metadatenprüfung**, keine abgeschlossene Mesh-Volumen-, Nativ- oder Sichtabnahme. Die ursprüngliche E81-Authoringmessung verwendet ein anderes Untergrundmodell. Claude hat im tatsächlich vorhandenen Basis-GLB einen massiven Natursteinsockel und eine Kellertür als Relief gebaut (`base/build.py::sockel`); der darunterliegende Raum wird nicht fiktiv begehbar gemacht. Ein späterer offener Werkstattflügel braucht echte eigene Tragstützen und Wege.

## Normaler Standort (unabhängig vom alten Complete-Sandboxmodus)
`NormalHomebasePlan::place` benutzt dieselbe ursprüngliche deterministische `GlobalHomebase::place`-Kandidatensuche, Score und Bindung. Der bisherige Complete-Aufruf bleibt geometrisch unverändert. Nur der neue Normal-Opt-in verlangt zusätzlich echte Bodenauflage des originalen Basissockels (Unterkante −0,32 m), kontinuierliche Originalrampe und real niedrige Zehenkante, trockenen Fußweg bis zu einem bestätigten bestehenden RoadId, exakte lokale vorhandene seeded Vegetation/Zellen (keine camera-only Sicht, kein Entfernen von Objekten), freie tatsächliche bestehende Gebäude und eine kohärente trockene gegenüberliegende Seitenflügelreserve. Alle Such-/Vegetations-/Terrain-Stichproben sind begrenzt; kein per-frame Scan oder Terrainumbau. Ein unpassender Seed liefert explizit keinen ausgewählten Standort statt eines verschobenen/schwebenden Gebäudes. Die nominellen E81-Postfüße/Flügelrampen können auf anderem Relief abweichen; die Reserve ist noch keine fertige Flügel-, Pfosten-, Kollisions- oder Kaufabnahme. Hintere alte Hangarvarianten werden in diesem ersten Normalrezept nicht irrtümlich mit Korridor durch den massiven Basissockel angenommen.

`NormalHomebasePlan::frozen_selection_bytes()` bindet Originalidentität, Rezeptversion, ausgewählten festen Körperrahmen, Yard-Varianten und tatsächlichen Zugang. Die übergeordnete neue Profil-/Save-/Coop-Auswahl muss diese exakten Bytes sowie die bestehende unveränderte Weltidentität binden; **kein implizites Opt-in in alte V1/V2/V3/V4-Profile**. `blocks_unrelated` ist eine echte read-only Platzreserve, kein fester Collider und kein zweiter Weltzustand.

## Native Quelle bereit zur Integration, noch nicht aktiviert
Neues Modul `examples/support/forest_session_homebase.rs`:
- `PreparedNormalHomebase::prepare(asset_root, server, plan)` prüft echte Originaldatei und lädt die Originalscene. `bind_selected(world, selected_frozen_plan)` nimmt nur die exakten bereits vom tatsächlich ausgewählten neuen Profil validierten Bytes. `install_selected(world, token)` verlangt aktuelle passende Solo-Session, echte Terrainidentität, keine zweite Root/Complete-Basis; kein Sandbox-Wallet, kein zweiter Frost/Clock.
- `sync(world, view, frame)` nach jedem tatsächlichen `mirror_native_support` und vor erlaubter Bewegung/Wärme: genau eine versteckte Original-Root, reale `WorldInstance`-Bereitschaft, tatsächliche Kontakt-Tags aller sichtbaren geladenen Originaldescendants, Reveal, danach bestätigte sichtbare Vererbung. Erst dann echte vorhandene Basis-Deck-/Rampen-/Tür-/Sockelunterstützung über `WorldSupport::install_normal_homebase`; bei Laden/Fehler/Fremdwelt niemals unsichtbare Laufstütze. `Ready` erst nach dieser Kette. `clear` räumt die echte Root und deren Support weg; `ready_plan` gibt nur belegte echte Read-only Verfügbarkeit zurück.
- Der zentrale Entry muss den neuen expliziten gewählten Profilbeleg erzeugen, Installation/Freigabe/Teardown an den **einen** Session-Owner hängen, `Loading` als echte Eingabe-/Heat-Sperre behandeln und die Platzreserve bei anderen tatsächlichen Bauangeboten berücksichtigen. Keine aktuelle normale Session wird durch dieses Modul heimlich umgeschaltet. Noch keine bezahlte Werkstatt/Hangar-Stage, kein zusätzlicher Wallet-/Preisweg. Host/Gast ausdrücklich nicht freigegeben, bis tatsächliche gemeinsame Profil- und Szenen-/Support-Bindung vorhanden ist.

## Aufgeschobene reale Sammelabnahme
- Repräsentative Seeds, erst tatsächlicher qualifizierter Normal-Standort inkl. Basisrampe/benachbarter Straße/Natur und zukünftiger Yard-Fläche; erfolglose Seeds nicht als Erfolg ausgeben, erforderliche tatsächliche Gelände-/Originalstützenanpassung separat.
- Original geladen und sichtbar; echte Mesh-Kontakte, Rampenzehe/Deck/Türen/Pedestrian-Route auf und wieder ab; keine schwebenden Sockel, Baum- oder Straßendurchdringung, keine doppelte Basis. Abgleich aktueller Szene-/Support-Rebuild/Rebase/Teardown.
- Erst danach Werkstatt/Hangar mit tatsächlichen Original-COL-Körpern, exakten Stützenfüßen, realen bewegten Türen/Hebebühne, tatsächlichen Fahr-/Roboterberths/Korridoren und gemeinsamer kanonischer Kauf-/Save-Order (vorhandene eingefrorene Stationpreise, keine zweite Inventarquelle). Native Coop- und Performanceprüfung gemeinsam.

Keine Builds, Tests, GPU-Läufe oder künstliche Beweise in diesem Quellblock gestartet. Normale Profil-/Central-Entry-Aktivierung und reale Abnahme bleiben offen.

## Normal-Homebase: planetenweite Lokalitätskorrektur

Nur im explizit ausgewählten Normalpfad prüft `WorldSupport` zusätzlich die
physische lokale Original-Base-Hülle (bisheriger XZ-Rahmen, konservativ
-3..16 m vertikal inkl. bestehendem Körpermaß). Die tatsächliche alte
Ramp-/Tür-/Sockel-Kollision bleibt unverändert; die Normalkorrektur verhindert
lediglich XZ-Projektionen einer weit entfernten/antipodalen Körperposition.
E264-Wetter zeigt nur in diesem tatsächlichen Basisvolumen noch `Uncertain`,
bis eine echte Dachprüfung angebunden ist. Unabhängige Außenwelt/andere
Dörfer durchlaufen weiterhin den bestehenden Außen-/Dachkandidatenpfad;
kein erfundener Basisschutz. Der historische Complete-Modus behält seine
vorherige konservative Behandlung exakt. Quellregression gegen den
antipodalen Handrail-Falschblock, tatsächlichen lokalen Railblock und
Außen-/Oben-/Antipoden-Wetter; keine Tests auf Jans Rechner durchgeführt.


## Tatsächlich gebundene neue normale Profilwahl
`ExtendedSessionOwner::fresh_normal_solo` / `resume_selected_normal_solo` bauen ausschließlich auf dem echten vorhandenen Solo-Bridge/Tool-/Research-/Stats-Owner auf. `FrozenNormalSceneTerms::verified` verlangt den tatsächlichen gewählten Spawn und denselben Terrain/Layout-Plan, die reale `VerifiedOwnerTreeBank` am aktuellen Assetroot und deren tatsächlichen Pin-Tag, beide konkreten Source-Commits sowie exakte Homebase-Auswahlbytes. Die bereits validierte Profilidentität wird nur für diese Option mit eigener Domain und Längenrahmen erweitert. Alte V3/V4-Aufrufer/Bytes bleiben unverändert, keine neuen mutable Station-Savefelder und keine stille Migration. Netzwerk-Host/Gast sind für diese neue Auswahl explizit abgelehnt; zunächst kein Fleet-/Industry-/Storage-Adapter. Der tatsächliche Owner gibt nur die gebundenen Homebase-Auswahlbytes/HD-Profile zurück, Native-Installation/Sync/Ready lesen diese zusammen mit dem noch gültigen tatsächlichen Bank-Resource zurück. Keine frei behauptete Auswahl über einen bestehenden historischen Owner. Teardown entfernt die eigene Root auch bei einem fremden Support-Fehler, ohne fremden Support zu überschreiben. Zentrale Native-Entry-Registrierung und echte Prüfung bleiben separat, keine Tests ausgeführt.
