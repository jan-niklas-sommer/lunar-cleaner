# E175 – Modell- und Materialstudio

**Status:** Studio-Probe mit tatsächlich nativ gerenderten Modellen, Echtzeit-Orbit und festen reproduzierbaren Ansichten. Kein Produktionsspiel-Eingriff, keine neue Modellregistry. Kanonischer Aufruf entsprechend Ticket:

```powershell
cargo run --locked --offline --example studio_viewer
```

`studio_e175` ist derselbe Quellcode, kein zweiter Viewer. Das Studio lädt die bestehenden GLBs 1:1 in Metern; kein automatisches Umformen/Skalieren der Modellgeometrie. Ein lokaler Katalog für die QA-Auswahl liegt in [catalog.toml](../../../assets/studio/e175/catalog.toml). Der E168-Eintrag nutzt dessen echte Rezepte, 111 bzw. 71 Instanzen, Seed 168 und die Originalpfade, keine zweite Modellliste. Die Stations- und Wear-Atlanten werden auf echten physischen Prüfkörpern sichtbar, nicht als vorgetäuschtes produktives Stationsmodell. Die originale Wear-Maske ist linear, Alpha ist Datenkanal, nicht Transparenz. Keine Fremdassets; Fira Sans/Mono sind die bestehenden SIL-OFL-Schriften. Der eigenständige Studio-Diagnose-HUD nutzt Bevy UI; er ist keine neue Lunex-Spieloberfläche.

## Bedienung

| Funktion | Bedienung |
|---|---|
| Rotieren / Verschieben / Nah-Fern | Linke / rechte Maustaste ziehen, Mausrad |
| Alternativ per Tastatur | A/D und W/S Winkel, Z/X Zoom, F einpassen |
| Reproduzierbare Winkel | 1 Front (−Z), 2 Rückseite (+Z), 3 Seite, 4 Unterboden, 5 Dreiviertel |
| Katalog und Detailstufe | N/P nächster/vorheriger Eintrag, L Original-LOD an/aus (nur bei vorhandener GLB-Datei) |
| Material | M PBR, Albedo, Normal-RGB, AO (R), Rauheit (G), Metall (B), Emission; E154-Maske R/G/B/A |
| Licht / Tangenten | K Studiolicht, Streiflicht und kühles Kontrastlicht; T sichtbare Tangenten (Orange) und Normalen (Cyan) |
| Bilder | C lokaler Screenshot in neuem Ausgabeverzeichnis, H HUD an/aus; Beenden über Fenster |

Der Unterbodenmodus blendet nur den neutralen Prüfboden und Maßstab aus, niemals Modellteile. Der Ruler zeigt zehn tatsächlich gleich lange Segmente, je nach Modell 0,10 m, 1 m oder 5 m Gesamtlänge. Das Modell wird nicht zur Leiste umskaliert. Das LOD wird aus dem originalen referenzierten GLB geladen, hält die Kamera einschließlich Mittelpunkt und Referenzboden stabil. Es wird keine künstlich reduzierte Geometrie als LOD bezeichnet. Der Viewer arbeitet stets mit Originalhandles; Diagnosen erzeugen auf die aktuelle Auswahl begrenzte Material-/Kanalkopien, keine Mutation der Spielmaterialien. Alpha-Masken bleiben bei Diagnoseansichten erhalten; unbekannte/nicht unterstützte Texturformate oder Importfehler werden als Fehler gemeldet. Die Kanäle sind visuelle Inspektionsansichten, kein Export eines photometrisch kalibrierten Rohdatensatzes.

## Reale Abnahme

**R2:** sämtliche 11 Katalogeinträge, Winkel, LOD und Kanäle in 36 nativen 1280×720 PNGs; separat 14 native 2520×1080 PNGs eines Fahrzeugs einschließlich Rückseite, Unterboden und Materialwechsel. Der Ablauf setzt die normalen Bevy-Input-Ressourcen in der Probe, die dieselben Handler wie das interaktive Fenster lesen. Kein externer UI-Mock, keine Standbilder von Blender. Die physische Maus des Benutzers wurde hierbei nicht bewegt. **R3:** vier ergänzende native 720p-PNGs der gezielt korrigierten Brenner-, Schild- und Detail/LOD-Ansichten, reale EXE mit dem endgültigen Code. 54 PNGs insgesamt mit getrennten Binärhashes. Alle eingebetteten Tafeln sind Ausschnitte/Anordnungen der Originalaufnahmen (JPEG-Kompression).

- [Alle 11 Katalogeinträge](catalog-native.jpg), inkl. tatsächlicher E150–154-Modelle und E168-Rezeptgruppen. Die Gruppe ist eine neutrale Studioauslage, keine fingierte Landschaftssimulation.
- [Brenner mit vollständig freier echter 10-cm-Leiste R3](burner-scale-r3.jpg) und [Stationstafel mit vollständig lesbaren Originaldrucken und 1-m-Leiste R3](station-decals-r3.jpg). [R1→R3 Maßstab](scale-fix.jpg) · [R1→R3 Beschriftung](station-fix.jpg).
- [Reale Inputfolge](input-sequence.jpg): Tastatur-Orbit und kontrollierte Maustasten-/Delta-Ressourcen; Yaw/Pitch wechseln von 3,869185/0,400000 auf 3,353185/0,568000, Pan-Ziel wechselt zu (0,41322947, 1,038088, −0,21374035), Rad ändert Abstand 8,034871 → 6,195300. Einpassen und fester Winkel stellen die Hero-Pose wieder her. Die Engine-Bewegung verändert tatsächlich die Darstellung, nicht nur den HUD-Text.
- [Rückseite 2520×1080](ultrawide-rear-r2.jpg), [Unterboden 1280×720](underbody-r2.jpg), [Tangenten im echten Streiflicht](tangents-r2.jpg) — 137 aus vorhandenen Mesh-Tangenten und Normalen abgeleitete Stützpunkte, keine erfundenen Pfeile.
- [Echte Materialkanäle](material-channels.jpg) (gelesene Originalmaterialien und ggf. extrahierte ORM-R/G/B-Werte) · [E154 R/G/B/A](wear-channels.jpg) (tatsächliche Maske, A bleibt opak darstellbar). Die PBR-Ansicht wird nach dem Kanalwechsel wiederhergestellt.
- [R3 Detail vs echtes G-Klasse-LOD](lod-same-camera-r3.jpg): identische geloggte Kamera yaw 4,013186, pitch 0,400000, distance 8,034871, target Vec3(0, 1,2372208, 0,0050001144), identische Beleuchtung und Modellposition. Original 56 Meshes, LOD 45; Bounds 2,40 × 2,4976 × 4,84 m gegenüber 2,316 × 2,4435 × 4,84 m. Sichtbar reduzierte Raddetails/Chassisdetails sind der Original-LOD-Vertrag, nicht neue Viewer-Geometrie. Die dünnen vorhandenen Fensterrahmen werden in der Diagnose teilweise sehr kontrastreich; kein neuer Produktionsmesh-Fix oder abschließender Spiel-LOD-Stresstest behauptet.

**R3-Technik:** 8/8 Tests bestanden (3 E175, 3 E168, 2 bestehende Trim-Mip-Tests), beide Beispiele erfolgreich gebaut, keine Warnungen. Native RTX 5080/Vulkan-Aufnahmen. Alle 54 PNG-Dimensionen verifiziert. R2-Fehlpfad `models/never-existed.glb` meldete den konkreten fehlenden Pfad und Exit 1 ohne GPU-Lauf. R3 überwacht zusätzlich Bevy-Asset- und rekursive Abhängigkeitsfehler. Der bestehende fehlende Epic-Vulkan-Overlay-JSON-Hinweis ist unabhängig vom Modellimport. Kein relevanter Audioauftrag für ein visuelles Studio.

[Native Build-, Renderer- und Input-Logs](native-log.txt) · [Binär-/Quellbild-Hashes](proof-manifest.json).

## Reproduzierbare Bildausgabe / E188

Aus dem Repo-Root, mit neuem Ausgabeverzeichnis (existierende Bilder werden nicht überschrieben):

```powershell
cargo run --locked --offline --example studio_viewer -- --proof C:/temp/e175-all-new --size 1280x720
cargo run --locked --offline --example studio_viewer -- --entry vehicle-g --proof C:/temp/e175-g-new --size 2520x1080
cargo run --locked --offline --example studio_viewer -- --entry common-burner --proof C:/temp/e175-quick-new --glance
cargo run --locked --offline --example studio_viewer -- --asset models/early/feuerzeug.glb --proof C:/temp/e175-export-new
```

Die Option `--glance` mit `--entry` erzeugt die feste Hero-Ansicht plus den vorhandenen LOD bei sonst identischer Kamera. Mit `--entry` ohne diese Option werden Standardwinkel/Materialkanäle gespeichert. E188 kann einen Exportkandidaten über `--asset paths/relativ/zum/assets-root.glb` prüfen; `--asset-root` kann dabei auf ein isoliertes, vollständiges Projekt-Assetverzeichnis zeigen. Kein Überschreiben des Quell-GLB. Bei unveränderten Modellbounds ergeben feste View-Presets dieselbe Kamera; eine echte Bounds-Änderung bleibt als abweichender Maßstab in den Logs sichtbar. Eine abweichende Bildausgabe ist damit nicht automatisch Pixelregression oder ein Materialdefekt.

## Schnittstelle und offene Anbindungen

`src/studio/preview/mod.rs` stellt die lokale `Orbit`-Mathematik (fit, rotate, pan, zoom, preset, transform) sowie Katalog-/Kanalfunktionen bereit. **E183** kann die Orbit-Mathematik und stabilen Kamera-Transform nutzen, muss aber vorher den existierenden Kamera-/Eingabefokus und die kontrollierten Freiheitsgrenzen sichern und beim Abbruch zurückstellen; E175 übernimmt keine Spielkameras, keinen Save und keine Netzwerkpause. E188 erhält denselben Viewer und reproduzierbare Winkel für Exportprüfung. E189/E191 übernehmen Anbindung und gemeinsame Spielprüfung. Keine Änderung an ursprünglichen Modell-/Texturquellen, Balancing, Cargo, main, UI oder Registry.