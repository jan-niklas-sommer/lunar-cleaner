# E199/E200 – produktiver Layout-, Receipt- und Modell-Lifecycle

**Status:** Live-Plugin und Anschluss-API implementiert, zentrale New-World-/Save-/Wire-Registrierung beim Hauptagenten. Kein eigener GPU-/Cargo-Testlauf, keine behauptete native Abnahme. Beide Tickets bleiben offen: echter E227-Masken-Shader, tatsächliche Bergungs-/Belohnungs-Transaktion, Scanner/UI-Anbindung und Native/Koop-Endnachweis sind noch nicht vollständig.

## Reale Assets

Die sieben bereits vorhandenen Original-GLBs und sieben PNG-Silhouetten unter `assets/models/discoveries/` bleiben unverändert. Selbständige GLB-JSON/BIN-Prüfung aller tatsächlich gelesenen Vertexpositionen einschließlich aller Node-Transformationen, keine ersetzten Meshes:

| Familie | Ist-Radius m | Ist-Höhe m | eingefrorener E200 Radius/Höhe m |
|---|---:|---:|---:|
| Fossil | 0.85668 | 0.31664 | 0.90 / 0.35 |
| Dinosaurier | 1.82305 | 0.89000 | 1.85 / 0.95 |
| Riesenkreatur | 2.10524 | 1.32832 | 2.15 / 1.35 |
| Schatz | 0.63733 | 0.66825 | 0.70 / 0.70 |
| Wrack | 1.73142 | 1.25000 | 1.80 / 1.30 |
| Forschungsstation | 1.56533 | 1.48905 | 1.60 / 1.55 |
| Alien-Technologie | 0.86173 | 1.26511 | 0.90 / 1.30 |

Alle sieben GLBs haben genau einen tatsächlichen Root namens Ground und minimales lokales Y=0. Das ist Quellgeometrieprüfung, noch keine native Renderabnahme. Im Spiel werden die echten geladenen WorldAssets über den vorhandenen ModelRegistry geprüft: eindeutiger Ground, tatsächliche Ground-Hierarchie und Transform, echte vorhandene Shared-Mesh-/StandardMaterial-Handles, echte importierte Positionen innerhalb der autorisierten Envelope. Nur geprüfte Assets erhalten ModelSlot. Fehlt GLB/Primitive/Material/Anchor oder Vertexdaten, gibt es keinen Ersatzwürfel und keine Modellfreigabe. Nur tatsächlich betroffene AssetDependency-Events invalidieren die Prüfung; Terrainmeshing löst keine globale erneute Modellprüfung aus.

## Produktiver Ablauf / Integration

1. Hauptagent registriert `pub mod discovery_runtime;` in planet.rs und `DiscoveryRuntimePlugin` in PlanetPlugins. Das Plugin bindet RoundSetup (alte begrenzte Discovery-Ressourcen löschen), echte FixedUpdate/AfterThaw-Receipt-Beobachtung und normale ModelRegistry an; kein zweites Simulationsticken. RoundSetup läuft **vor** der tatsächlichen VolumeRound-Installation, deshalb wird die neue Layout-Generierung nicht fälschlich dort durchgeführt.
2. **Nur frische Host/Solo-Runde mit explizitem validiertem Entdeckungsprofil**: `install_new(world, config: DiscoveryConfig)` nach tatsächlichem install_prepared_volume und prepare_new_volume_fields. Alternativ reine `prepare_new(config, &round, &grid, &home, &gas, &values)` vor dem Commit; anschließend `install_prepared(world, prepared)`. Der neue Datensatz verwendet die sieben gemessenen E200-Envelope, Seed, eingefrorene tatsächliche Profil-/Bed-/Biomdaten, Homebase und tatsächliche anfängliche Gasfeldpositionen. Keine neue Worldzufallsquelle; keine Standortverschiebung beim Auftauen oder Rejoin. Keine Legacy-/vormalige Volume-Save automatisch mit neuen Funden verändern.
3. `capture(world) -> Result<Option<DiscoveryStateDto>, String>` in derselben bestehenden Versionierungs-/Publikationstransaktion wie VolumeSave/HostSnapshot. Option None nur wenn kein Discovery-Layout für diese Welt aktiviert ist; aktive, aber unvollständige oder fehlerhafte Metadaten sind Err. Empfangener DTO enthält Version 1, kanonisches eingefrorenes DiscoveryConfig, eingefrorene Reserve-Diskdaten und DiscoverySnapshot. Der Host-Journalstand muss exakt dieselbe letzte tatsächliche Receipt-Sequenz wie die atomare Volumenbuchung haben.
4. Save/Join: reine `restore_before_publish(&dto, &staged_round, &grid, &home, &gas, &values) -> PreparedDiscovery` validiert vor Live-Mutation, `install_prepared(world, prepared)` erst nach tatsächlicher Volume-Installation. Rekonstruktion aus genau den eingefrorenen Daten, keinerlei lokale Gast-Konfiguration. Der bereits aufgedeckte Gasfeldmarker sinkt tatsächlich radial zur Oberfläche; winzige f64-Normalisierungsabweichungen dieser Richtung werden gemessen verglichen, **die ursprünglichen gespeicherten Disk-Bytes bleiben unverändert**. Journal muss genau die vollständig freigelegten tatsächlichen Fund-IDs enthalten; unbekannte/nachträglich verschwundene/duplizierte Einträge, unpassende Receipt-ID, geänderte Gaspositionen und falscher World-Namespace werden verworfen.
5. Gast-Delta: `prepare_guest_delta(&world, &staged_round, &grid, &dto)->DiscoveryJournal` vor Commit; `install_guest_delta(world, journal)` nach Commit des exakt dazugehörigen hostautoritativen Volumen-Deltas. Keine lokale Neugenerierung des Layouts, keine Gäste als Logbuch-Ursprung. Unveränderte Einträge sind monoton; keine alte Sequenz, Auslassung oder Umschreibung. Beim Wiederbeitritt gibt es keine neue Announcement-Serie.
6. Produktiver Host beobachtet echte TickVolume-Delta-Slices + aktuelle bestätigte VolumeReceipt in SimSet::AfterThaw. Derselbe Receipt erzeugt höchstens einmal neue Einträge. `NewDiscoveries` enthält nur neue Host-Einträge des tatsächlichen FixedUpdate; `DiscoveryJournal` bleibt gespeicherter historischer Zustand. Ein ausgefallener Receipt-Adapter stoppt neue Entdeckung/Publikation statt einen Logbuch-Ursprung zu erfinden. UI/Scanner kann den bestehenden `DiscoveryLayout::scanner` mit tatsächlicher Scannerstufe und Reichweite und das validierte Journal konsumieren. Kein UI-Zwang, keine erfundenen Gewinne.
7. Native Präsentation: maximal 32 nahe bestätigte echte GLB-Roots; ein ECS-Root pro stabiler ID, FloatingOrigin, unveränderte real eingefrorene Bed-Pose, Normalen/Yaw aus tatsächlichem Layout. Die vorhandenen Naturreservierungen enthalten bereits eingefrorene Fundflächen (kein Baum-/Felsdurchdringen). Dynamische echte Gebäude/Leitungen/Spieler/Fahrzeuge/Roboter können die sichtbare Solid-Geometrie zur Vermeidung von Überlappungen unterdrücken, ohne den Fund zu verlieren oder neu zu vergüten; kein unsichtbarer Collider und kein Blockieren des letzten Eisrests.
8. `DiscoveryVisualState.near_mask_requests` liefert maximal 32 in der tatsächlichen, lokalen Thin-Phase angefragte Originalmasken mit stabiler Position/Yaw/Modellhöhe. **mask_rendering_connected=false**. Das vorhandene E227-Foliage-Shaderprofil kann keine sieben authored Fundmasken übertragen. Kein Umwidmen von Baum-/Stein-Tints, keine transparente Vollmodell-Kopie unter opakem Eis. Dies ist ein klarer separater gemeinsamer Shader-/Mesh-Bindingschritt. Fundmodell erscheint erst bei real vollständig freigelegter/hostbestätigter Fundfläche. E200-RecoveryMotion und RewardCategory bleiben reine vorhandene Präsentationsmetadaten, bis eine echte atomare Host-Bergungs-/Abbruchs-/Belohnungstransaktion mit gültigen Receipts und Budgettuning bereitsteht; kein erfundener Reward oder lokale Abschlussanimation mit Auszahlung.

## Konservativer Vorschlag für initiales Balancing (nicht kompiliert/aktiviert)

Für die aktuelle Startwelt mit Radius ~1000 m / 4842 Feldern: 16 seltene Funde verteilt über sieben Familien. Die folgenden Werte sind bewusst ein **Vorschlag für das zentrale, validierte TOML**, keine fixen Rust-Defaults. Erwartete Landschaftsverfügbarkeit über Seed42, 1729, 991 separat prüfen, kein stilles Unterschreiten der Stückzahl.

| Familie | Anzahl | Cover über Modell m | Thin-Cover m | max. Bodenneigung ° | Bed-Toleranz m | Scanner-Stufe | zulässige Klima-Biome |
|---|---:|---:|---:|---:|---:|---:|---|
| Fossil | 4 | 0.8 | 0.55 | 26 | 0.06 | 1 | Nadelwald, Küste, Ödland, Gebirge, Pilz |
| Dinosaurier | 2 | 1.2 | 0.65 | 20 | 0.08 | 2 | Nadelwald, Ödland, Gebirge, Pilz |
| Riesenkreatur | 1 | 1.2 | 0.75 | 18 | 0.09 | 2 | Nadelwald, Küste, Gebirge, Pilz |
| Schatz | 4 | 0.75 | 0.55 | 25 | 0.055 | 1 | alle |
| Wrack | 2 | 1.1 | 0.70 | 20 | 0.08 | 2 | Küste, Ödland, Gebirge, Vulkan |
| Forschungsstation | 2 | 1.25 | 0.70 | 18 | 0.075 | 2 | Nadelwald, Ödland, Gebirge, Vulkan |
| Alien-Technologie | 1 | 1.45 | 0.75 | 20 | 0.06 | 3 | Ödland, Gebirge, Vulkan, Pilz |

Gemeinsam trockener Bed (auch Küstenbiom nur trockener Landanteil), min. passendes Biomgewicht 0.15, minimale gegenseitige freie Lücke 4 m, bis 1800 deterministische Feldversuche je Familie. Modelldimensionen stets exakt gemessene E200-Envelope bei neuem Layout, nicht über getunte Rarität skalieren. Für erste technische zentrale Probe je 1 Fund/Familie, alle Biome erlaubt, max slope24, bed tolerance0.4 (konkrete Testtoleranz, keine visuelle Serienfreigabe). Für Produktion die engeren vorgeschlagenen Bed-Toleranzen anhand tatsächlicher importierter Testbilder prüfen/ggf. anpassen. Keine Zwangstechnologie hinter Zufall.

## Zentraler Prüfnachweis

- `cargo test --bin eisplanet e199_e200_live_` nach Modulregistrierung: neue Tests prüfen reales E97-Receipt über das **registrierte FixedUpdate/AfterThaw** des Plugins, tatsächlichen E200-Envelope, keine veraltete Publikation vor Beobachtung, echte V4-Excavation-Rekonstruktion + Host-Delta/Guest-Rejoin, Ablehnung ausgelassenen Fundes, radiale Gasmarkerbewegung ohne ID-Drift, keine doppelte Announcement bei Replay, RoundSetup-Reset, explizit fehlendes echtes Receipt als Fehler.
- Vorhandene E199-Mehrseed-/E200-Model-/Bounds-/Lifecycle-Tests weiterverwenden. Keine erneute breite GPU-Serie. Zielnative Probe möglichst einer echten nahe ausgewählten Fundstelle: vollständig eingefroren / tatsächliches Thin / vollständiger bestätigter Fund mit wirklich importiertem Ground-Asset und Foliage-/Objektabstand. Thin-Visual bleibt bis echtem Shaderadapter deutlich als **nicht implementiert**. Scanner, echte Bergung, Abort, Reward und Koop-Integration später nach zentraler Integration nachweisen; keine behauptete Ticketabnahme.
