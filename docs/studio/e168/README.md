# E168 – Naturbibliothek / R3-Abnahme

**Scope:** Zwei eigenständige Naturgruppen, tatsächlich in einem eigenständigen Bevy-0.20.1-Example gerendert. Kein Produktions-Spawn, keine neue Registry, keine neue Physik. Die Kernteam-Integration folgt nach dem Studio-Paket. E226 bleibt die spätere integrierte Art-Direction-Abnahme.

## Ergebnis

- **Frostblüten-Lichtung:** 111 visuelle Instanzen mit 87.722 GLB-Dreiecken (Seed 168). Unterschiedliche Kronenhöhen, tiefer gestaffelte Kiefer-/Birkengruppen und unregelmäßige Boden-Cluster am offenen Weg. [Übersicht Sonne](forest_clearing-overview-sun.jpg) · [Übersicht Schatten](forest_clearing-overview-shade.jpg) · [Nahansicht Sonne](forest_clearing-detail-sun.jpg) · [Nahansicht Schatten](forest_clearing-detail-shade.jpg) · [Fünf echte Kamerafahrt-Stellungen](forest_clearing-walk.jpg).
- **Kupferfarn-Küste:** 71 visuelle Instanzen mit 45.760 GLB-Dreiecken (Seed 168). Gestaffelte, zusammengehörige größere Felsen im Rücken, kleinere Uferformen im Vordergrund, geschwungene flach auslaufende Küste mit trockenen Halmen und Vegetation. [Übersicht Sonne](rocky_coast-overview-sun.jpg) · [Übersicht Schatten](rocky_coast-overview-shade.jpg) · [Nahansicht Sonne und echter Spielhandschuh / 1m-Leiste](rocky_coast-detail-sun.jpg) · [Nahansicht Schatten](rocky_coast-detail-shade.jpg) · [Fünf echte Kamerafahrt-Stellungen](rocky_coast-walk.jpg).
- Beide Übersichten enthalten die physische 1-m-Leiste (zehn 10-cm-Segmente) mit unverändertem E92-Spielhandschuh. Die Küstennahaufnahme zeigt ihn besonders deutlich. Die Originalbilder sind 1600×1000 (Übersicht) bzw. 1280×800 (Detail). Sonne und Schatten teilen pro Ansicht dieselbe Kamera; die künstliche Prüfdachfläche wirkt über das echte Schattenlicht, ist im Kameralayer aber nicht dargestellt. Die Bildstreifen zeigen echte aufeinanderfolgende Kamera-Positionen im Tageslicht, keine Zwischenbildsynthese und kein vorgetäuschtes 1×-Video.
- **Technik:** 184 echte importierte Instanzen (182 Natur-GLBs + zwei Handschuhe), 22 gemeinsam genutzte Materialvarianten bei unveränderten Originaltexturen. Dreieckszahlen zählen nur sichtbare Modellquellen, nicht Probenboden oder Licht-/Schatten-Renderschritte. 17 referenzierte Modellvarianten und die 13 E92-Texturen stimmen mit den Original-SHA256 überein. Kein neues GLB/KTX2, keine Quellenkopie. Unabhängige UV-Audit der gewählten texturierten Dreiecke ergab keine kollabierten UV-Faces.

## Kritik und tatsächlich ausgeführte Nacharbeit

1. R1 war eine zu blasse, zu leere Testfläche. R2 fügte klar gestaffelte, dichter gruppierte Hintergrundkronen, wärmere Bodenfarben, kräftigere Schatten, unterschiedliche Größen, mittleren und nahen Kameramaßstab hinzu. Die reale Bevy-Kamera prüfte die Bodenkontakte entlang beider Wege.
2. In R2 konnte ein Uferfelsen beim Herantreten wie schwebend wirken, und einzelne kantige Basaltformen wirkten konstruiert. R3 ersetzt den optisch inkonsistenten Basaltmix durch E92-Felsformen; die breite Aufstandsfläche folgt einem 16-Punkt-Gelände-Stützring. Auch kleine Wurzeln und Büsche erhalten eine passend kleinere Einbettung. [R2/R3 – gleiche Kamerafahrt-Stellung, unterschiedliche geprüfte Auswahl und Verankerung](coast-grounding-before-after.jpg). Die Felsen sind jetzt in der schrägen Hangfläche sichtbar eingelassen, keine sichtbare Lichtlücke an der früheren Problemstelle.
3. Der E173-Befund für `grass_a.glb` wurde unabhängig reproduziert: 300 von 516 UV-Dreiecken kollabieren, entsprechend 30,67 % der Geometriefläche; das Ausgangsmodell ist tatsächlich texturiert. In der Nahansicht war kein grober Defekt sichtbar, die Variante wird dennoch nicht mehr in E168 verwendet. R3 setzt auf `grass_sparse`, Moos und flächigere Blüten-/Grasformen mit intakten verwendeten UVs. Die Originaldatei bleibt für andere Systeme unangetastet.
4. Sichtprüfung: Formen und Blatt-Ränder sind auch über die Staffelung lesbar, Brennen von übermäßig grellen Farben ist vermieden. Schatten-Bodendecker kontrastärmer als in Sonne, aber die Pflanzen bleiben in Nahansichten unterscheidbar. Nicht behauptet wird ein fertig integrierter dichter Planet, die Zielästhetik einer vollständigen E226-Szene, LOD/Streaming-Kosten oder ein produktives Wassersystem.

## Reproduktion

```powershell
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_INCREMENTAL='0'
cargo test --locked --offline --example studio_e168
cargo build --locked --offline --example studio_e168
cargo run --locked --offline --example studio_e168 -- C:/temp/e168-new-proof
```

Der Outputordner darf noch nicht existieren. 3 Tests: Katalogbezug, Determinismus der gewichteten Variation, konservative Abstände für alle Rollen und lokale +Y-Ausrichtung am planetaren Bodenkontakt. Alle bestanden, Build erfolgreich. Native RTX 5080/Vulkan: acht Sonne/Schatten-Bilder und zehn weitere echte Kamerafahrt-Bilder, erfolgreiche Exit-Meldung, kein fehlendes Modell. Der allgemeine fehlende Epic-Vulkan-Overlay-JSON-Hinweis ist unabhängig vom Modellimport. Kein akustisches Feature angefordert.

[Native Logbelege](native-log.txt) · [EXE-/PNG-Hashes](proof-sha256.json) · [Quell-/Lizenzledger und API](../../../assets/studio/nature/README.md).

## Übergabe

`src/studio/nature/mod.rs` liest die E168-Rezeptdatei, referenziert die autoritative E92-Modellliste und liefert reproduzierbare lokale Instanzen an die bestehende Registry. `assets/studio/nature/groups.toml` ist versioniert, separat editierbar; kein globaler Kataster. E175 kann Gruppen-IDs für die Orbitvorschau verwenden, E178 verwendet bestätigte echte Gelände-/Normalkontakte statt eine zweite Maske aufzubauen; E188 kann die Originalquellen durch den Viewer verfolgen. Das Kernteam bindet die Rezepte in E104/E107 bzw. E191 an die tatsächlichen Chunk-/Boden-/Thaw-Systeme an. Die gezeigte Oberfläche in der Probe dient ausschließlich als nachvollziehbare Kontakt- und Beleuchtungsumgebung.
