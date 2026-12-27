# Himmelsstudie / Eisplanet
**Gestalterisch abgenommen am 27.12.2026; nicht im Spiel registriert.** Verbindliche produktive Einbindung: [E235](../../../tickets/E235.md), abgestimmt mit E226/E126/E127/E191. [Direkter Bildvergleich](Himmelsvergleich.jpg). Die erste Reihe vergleicht den unveränderten produktiven Renderer aus `src/starfield.rs` und E169 im **selben Studio-Diorama**, nicht zwei verschiedene Aufnahmen aus dem laufenden Spiel. Identisches Objektlayout, Projektion, Kamera, Tonemapping und identisches Tageslicht für die ersten drei Motive. Der Szenenboden, 16 Pflanzungen/Steine und das echte Projektfahrzeug sind unverändert; dies ist keine E226-Weltabnahme.

| Motiv | Gestaltungsentscheidung |
|---|---|
| [Klarer Eistag](proof-r3/02-packed-ice-day.png) | Luftiges Gletscherblau, warmweiße unterschiedlich hohe Cumulus-Köpfe. Zwischen den beiden Hauptgruppen bleibt Raum für Fahrzeuge, Wegpunkte und Gebäude. Kleine entfernte Wolken kontrastieren weniger. |
| [Aprikosenabend](proof-r3/03-apricot-hour.png) | Niedrige Sonne an der echten Lichtrichtung; apricotfarbene Lichtseiten, mauve Untersichten und längere Schatten. Himmelsfülllicht erhält die Schattenzeichnung. |
| [Schneefront](proof-r3/04-snow-bearing.png) | Die Wolkenbasis sinkt ab. Breite obere Schicht, dichteres Nahfeld und stark diffuses Licht, nicht bloß eine Entsättigung des Tages. Kein E176-Niederschlag aus einem zweiten System. |
| [Polarnacht](proof-r3/05-polar-veil.png) | Richtungspolare, seegrüne Vorhänge und eine zurückhaltende violette Unterkante. Frontwolken geben der Erscheinung Raum. Der Mond-/Nachtfüllschlüssel ist eine explizite Studio-Lichtentscheidung, keine simulierte zweite Sonne. |

## Quelle, Technik, Anschluss
- Originelle Wolken, keine fremden Bildpixel, HDRIs oder Nachbauten von *Garden of the Sea*. Der [vom Auftraggeber genannte Screenshot](https://sm.ign.com/t/ign_za/video/g/garden-of-/garden-of-the-sea-official-nintendo-switch-trailer-wholesome_xyam.1200.jpg) ist eine Richtung für Farbigkeit, freundliche Konturen und ruhige Kontraste, kein Spielasset.
- [Editierbare Originalquelle](../../../assets/studio/skybox-probe/sculpt_clouds.py), [Reliefatlas](../../../assets/studio/skybox-probe/cloud-relief.png), [nativer Shader](../../../assets/studio/skybox-probe/painted.wesl), [Bevy-Beispiel](../../../examples/studio_skybox_probe.rs). Außerhalb des Spiels kann der Atlas mit vorhandenen Python/Pillow/NumPy neu gebacken werden. Im Spiel werden **weder Python noch neue Abhängigkeiten** benötigt.
- 4,096 × 768, vier lineare Bytekanäle: Deckung, zwei Komponenten der Normalenrichtung, Selbstverschattung. Ein Atlas für alle Stimmungen; unkomprimierte Basis-GPU-Textur 12 MiB, keine Mipkette. Das gezeichnete Fern-/Nahfeld wird im Richtungsraum projiziert: kein Weltradius-Mesh, keine koplanaren Oberflächen. Horizontal Repeat, vertikal Clamp; die Pole sind außerhalb der Wolkentextur. Tagsüber zwei Texturlesezugriffe; im Schneehimmel ein dritter. Die Detailebene bleibt bewusst konstant.
- E169 liefert bereits `RadialFrame`, `SkyInput`, Sonnenrichtung und vorhandene Opt-in-Schicht. Der separate Vergleichspass gehört **nur der Studio-Probe**; bei Annahme als auswählbare Darstellungsvariante im vorhandenen E169-Pass weiterführen, keinen zweiten Himmel hinterlegen. In einer späteren Integration räumlich/zeitlich weich überblenden; die Probe schaltet die Vergleichsmotive absichtlich hart. Übergangsblenden, tatsächliches E126-Wetter, Atmosphärenende im Weltraum und Spieloptionen sind **nicht** produktiv angebunden. Für die reduzierte Bewegung den Präsentationsphaseneingang festhalten; kein eigener Zeitgeber, keine Ereignis-/Simulationsänderungen. Produktives Raumflug-/Sternfeld erhalten; E126/E127/E176/E191/E226 bleiben beim Kernteam.
- Keine Modell-/Texturänderung an Drittteam-Assets, keine Änderung an Cargo, main, Balancing, Tageslicht, Wetter, Tickets oder bisherigen E169-Dateien.

## Native Abnahme
`feature/skybox-artstyle-probe`, Basissnapshot 89ced06; RTX 5080, Vulkan/617.14, Ryzen 7 9800X3D, Bevy 0.20.1. 15 gültige native 1280×720-Captures nach GLB-/Szenen-/GPU-Bereitschaft; alle 17 Modellinstanzen bereit. R1: teils metallische, langgezogene Reliefkanten; überarbeitetes Wolkensculpting in R2; R3: getrennte Tageslichtfüllung, weichere Abendlicht-Schatten, niedrigere Wolkenbasis in der Schneefront sowie freieres Polarlicht. Beim Vergleich bewusst keine Farbkorrektur der gespeicherten Bilder.

- [ABBA-Messung, Rohwerte](proof-r3/timings.csv): Tages-E169 GPU-Gesamtszene Median 0,541/0,590 ms, neue Tagesdarstellung 0,573/0,586 ms. p95: E169 0,785/0,877 ms, neu 0,775/0,818 ms. Je Durchgang 220 App-Frameintervalle und 162–186 unterschiedliche GPU-Zeitstempel. Unter diesen Bedingungen liegen beide Varianten in einer ähnlichen Größenordnung, nicht automatisch auf schwacher Hardware. Nicht als isolierte Kosten des Himmels oder als FPS-Garantie lesen. Keine VRAM-Prozessdifferenz gemessen.
- [Naht und Bewegung](proof-r3/continuity.json): Gleiche Blickrichtung bei -179,8°/+180,2° fast identisch (max. 1 Graustufe, mittlere absolute RGB-Abweichung 0,000006/255); der Phasenloop 0/1 ist exakt identisch. Bei einer Bewegung von -181° über -180° nach -179° kein Ausreißer des mittleren Himmeldeltas (0,631 bzw. 0,649/255), bei zwei benachbarten Driftphasen 0,011/255. Sichtkontrolle an den Belegwinkeln. Keine Behauptung über sämtliche FOVs, Weltperspektiven oder Wetterübergänge.
- Ein systemfremdes verwaistes Epic-Overlay-Manifest wurde vom lokalen Vulkan-Loader gemeldet; der NVIDIA-Adapter hat mit echten GPU-Timestamps und vollständigen nativen Screenshots gearbeitet.
- Sinnvollste nächste Prüfung: derselbe Himmel über der echten freigeschmolzenen E226-Lichtung, mit fahrendem Fahrzeug am Übergang von Atmosphäre zu Orbit, UI-Kontrast und möglichst einer schwächeren GPU. Keine Freigabe der Spielintegration allein durch diese Studie.

## Reproduktion
In PowerShell vom Worktree aus, mit einem **noch nicht vorhandenen** Zielordner:
```powershell
$env:CARGO_TARGET_DIR='C:\dev\eisplanet-graphics-target'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_INCREMENTAL='0'
$env:VK_LOADER_LAYERS_DISABLE='~implicit~' # nur wenn lokal fürs Vulkan-Overlay nötig
cargo run --locked --offline -j4 --example studio_skybox_probe -- "$PWD\docs\studio\skybox-probe\proof-next"
python docs/studio/skybox-probe/proof_sheet.py proof-next
```
