
# Cozy Winteranzüge – isolierte Modellkandidaten (E41/E62/E226)

Vier Original-Varianten: **Host**, **Gast**, **Host sitzend**, **Gast sitzend**. Je LOD0/1/2 liegt als eigenständige GLB mit funktionsfähigem Rig vor. Nur diese Kandidaten werden erzeugt; `assets/models/player/`, `src/`, die aktive Registry und die Spielstände bleiben unverändert.

## Gestaltung

Maß- und Konstruktionsreferenz: die vorhandenen GLBs und tatsächlichen CPU-/Bevy-Ansichten in `assets/models/player/` (E41), hinsichtlich Stil zusätzlich die genehmigte Vegetations-Feldbuch-Probe. Keine externen Modelle oder Texturen. Das vorhandene Winteranzug-Konzept bleibt unmittelbar wiedererkennbar: geschlossener Helm, isolierter Parka, Bauchgurt, gepolsterte Gelenke, Handschuhe und Stiefel. Wärmeres Leinwand-Elfenbein, gedämpftes Petrol, weiche orangefarbene Host- und violette Gast-Identität; keine neue Mechanik. Der Helm hat eine gemeinsame gekrümmte Materialkontur mit zurückgesetztem dunklem Visier, eingebautem breitem Reflexionsband und hinterem Teamstreifen, keine zweite schwebende Glasschale oder überlagerten Decals. Durchgehende Materialgrenzen an Ärmeln, Schulterpolstern, Thermoparka und Sohlen. Brust- und Rückenpack aus eingefassten weichen Schalen mit angeschlossenen Panel-Details. Glatte analytische Normalen auf starren Rundteilen, bewusst klare Fasen an mechanischen Gehäusen. Ein anfänglich dünn überlappendes Sohlen-Weltband wurde nach Sichtvergleich verworfen und durch eine gemeinsame geschlossene Sohlenkontur ersetzt.

## Vertrag

- +Y oben, -Z vorn, Meter. Standfigur: `Ground`; Sitzfigur: `Pilot_Pelvis`. 31 ursprüngliche, pfadaufgelöste Rig-/Ankerknoten einschließlich Kameras und Finger unverändert in Translation, Rotation, Hierarchie und Maßstab.
- Alle 10 ursprünglichen Zweiknochen-Skins je Modell vollständig erhalten: GLB-Positionen, Normalen, Dreieck-Indizes, JOINTS_0, WEIGHTS_0 und inverse Bind-Matrizen werden aus dem exportierten GLB gegen das jeweilige Original verglichen und müssen exakt gleich sein. Das umfasst die flexiblen Ellbogen-/Finger-Siegel. Handschuh-Fingergeometrie unverändert; hier nur Materialien im Anzug abgestimmt.
- LOD0/1/2 ändern nur die Tessellation der starren Rundflächen und Helm/Neck-Ring; alle bewegten Gelenke, benannten Anker, Materialgrenzen, gewichteten Meshes und die starren Fingergeometrien bleiben erhalten. LOD1/2 reduzieren echte Dreiecke um rund 43/54 %, keine bloßen GLB-Kopien. Kein Nachweis zu Ingame-LOD-Crossfade oder CPU-/GPU-Performance.
- Maximal 10 mm Änderung der Modell-AABB gegenüber den Originaldateien in neutralem Modellzustand (Rückenpack-Tiefe). Native Sitz-/Rückenpack-/Jetpack-/-Kontaktprüfung ist weiterhin nötig. Keine Kollisionskörper, Rig- oder Gameplay-Änderung.

## Reproduktion / unabhängige Prüfung

Aus beliebigem Verzeichnis (Python-Standardbibliothek, kein Blender/Cargo/Netz):

```powershell
python -B art/infrastructure/player/build.py
python -B art/infrastructure/player/verify.py
```

`build.py` importiert ausschließlich den im Repository vorhandenen `tools/model_art.py`-Baukasten. `verify.py` liest anschließend die tatsächlich exportierten GLB-Bytes selbstständig: GLB-Chunks/Buffer/Accessor-Grenzen, endliche Vertexpositionen/Normalen, Indexgrenzen, Dreiecke ohne Degeneration oder Dubletten, exakte Originalrig-/Skin-Daten, globale Mesh-Facedubletten im quantisierten Weltkoordinatensystem und geschlossene gemeinsam genutzte Materialgrenzen. Prüft echte LOD-Dreiecksreduktion und Maßabweichungen. Der maschinenlesbare Hash steht in `manifest.json` (SHA256 der drei geordneten GLB-SHA256-Werte je Modell, einzelne Datei-Hashes enthalten).

`review/*_compare.png`: Rows 1 = bisheriges Original; 2 = neuer LOD0; 3 = neuer LOD2. Spalten vorn/Seite/hinten; identische Kamera, Modellmaßstab und Beleuchtung. Aus den actual GLB-Daten unabhängig trianguliert und tiefengeprüft, geglättete Originalvertexnormalen/Materialfarben. Keine erfundene Ingame-Szene. `review/*_poses.png`: Original / neuer LOD0 jeweils vorn und seitlich, Standfiguren: Gangphase/echte 2-Hand-Avatar-Winkel/tiefe Ellbogenbeuge; Sitzfigur: tiefe Ellbogenbeuge. Vorher eingefrorene Sitzbind-Pose im Vergleichsbogen. Gewichtet nach tatsächlich dekodierten Joint-/Weight-/InverseBind-Attributen. Waren in der originalen E41-Historie bereits gemeinsam angelegte weiche Überziehungen verdeckte konstruktive Übergänge bei Gelenken und Gehäusekanten bleiben vorhanden; keine Behauptung, alle denkbaren Mesh-Intersektionen oder alle Fahrzeugkabinen seien bereits vollständig geprüft.

Nach Betrachtung der unabhängigen Renderbilder wurde das einzige erkennbare neue problematische dünne Sohlenband ersetzt. Weitere native Prüfungen: tatsächlicher Bevy-Import/Materialdarstellung, vorhandener Mimik-/Kamera-/Teamfarbvertrag, Hand-/Werkzeugkontakt bei maximalem Greifen, freie Trage-/Sitzbewegungen in realen Fahrzeugkabinen, Jetpack-/Rückenpack-Abstand, zwei physische Koop-Rechner, LOD-Transitions und Spielperformance. **Candidate-only, keine produktive Freigabe und kein Ticketabschluss.**

Alle Originaldateien und Generatorskripte sind vollständig selbst erstellt oder aus dem projektinternen ursprünglichen Modell-Baukasten abgeleitet. Keine Drittassets oder zusätzliche externe Lizenz.
