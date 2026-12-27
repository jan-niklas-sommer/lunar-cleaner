# E177 – Visier, terminale Atemkondensation und lokale Kamerareaktion

## Bestehenden Spielpfad geprüft, kein zweiter Strahl

`src/tools/breath.rs` gehört weiterhin allein der vorhandene Primärhauch: drei weiche Alpha-Puffs, 0,60 s Lebensdauer, Startversatz je 0,055 s, Bewegung bereits vom Mund zum autoritativen Kontakt und eigener Zielring; reduzierte Bewegung hält den ersten Puff am Ziel. `src/fx/ice.rs` zeigt bereits bestätigte Dampf-/Eissplitter der geschmolzenen Zellen; `src/heat_tools.rs` zeichnet den echten Brenner aus seiner Trefferform; E179 ergänzt später nur Material-/Funkenfeedback. Diese Pfade werden nicht ersetzt, gedoppelt oder aufgerufen. `src/session.rs` unterscheidet angeforderte `TickHits` und tatsächlich bestätigte/neu freigelegte `TickThaw`/`TickVolume`; `audio/ice_layers.rs` besitzt herausgefilterte bestätigte Kontaktbelege. Der Kernteam-Adapter muss daher **nur bereits bestätigte lokale Darstellungsereignisse** liefern (nicht rohe Benutzereingaben oder ungeprüfte Hit-Anfragen).

## Eigenständiges Studio-Modul

`src/studio/visor/mod.rs` ist ein reines, lokales Darstellungs-Plug-in. Kein Zugriff auf Controller, Spielzustand, Zielrichtung, Hit-/Damage-/Heat-Logik, Save, Networking oder Audio. Drei neue Pfade:

- **Restwolke:** 0,72 s nach bestätigtem Atemkontakt (später als Primärhauch plus letzter Stagger) erst am bestätigten Endpunkt, 5,5 cm zum Betrachter für rein optische Oberflächenfreiheit. Sanfte radial aufsteigende und leicht seitlich driftende diffuse Kondensation, nicht vom Mund zum Ziel gezogen. Maximal sechs wiederverwendbare Mesh-Slots und sechs Materialinstanzen, kein Spawn pro Treffer. Normal bis drei Puffs, reduzierte Bewegung ein Puff, deutlich weniger Drift und Deckkraft. Ein alpha-null, außerhalb der Sicht liegender Slot wärmt einmalig die echte Bevy-Transparenzpipeline vor (120 Frames; nur wenn Restwolken aktiv und PNG geladen), keine sichtbare Aktion. Dies vermeidet einen kalten ersten Shader-Aufruf bei der eigentlichen Pointe.
- **Frost:** Eigenes aufgelöstes Kristall-/Dendritenmotiv, feiner optischer Randbelag statt Tunnelvignette. Rechte obere Ecke, rechte mittlere Kante und nur 11 px äußere linke Kante; normale Zielachse, obere linke Statusleiste und untere Instrumente werden nicht übermalt. Native `ImageNode`, `GlobalZIndex(-50)` unter dem vorhandenen HUD (-1), `Pickable::IGNORE`; bei null oder deaktiviert `Display::None`. Kann zusätzlich ohne rechte obere Ecke genutzt werden, z. B. bei E172-Overlay.
- **Kamerareaktion:** maximal 0,014 rad rein lokale optische Rollamplitude, kurze gedämpfte Hüllkurve bis 0,30 s, nur nahe (<4 m), bestätigte ausreichend starke Ereignisse. Weder Yaw/Pitch, Translation noch FoV, kein Veränderung des Vorwärtsvektors. Der Plugin-Output ist eine optionale abgeleitete **Render-Kamera-Kopie**, keine Mutation der steuernden/aim-relevanten Transform. Reduced Motion und Kameraoption deaktivieren den Rollpfad unmittelbar.

Ein bestätigter Brennerimpuls reduziert lediglich Frost; keine zusätzliche Flamme, Funken oder Hitze. Menüs/Fahrzeug stoppen Ereignisannahme; ausstehende Puffs werden verworfen, laufende Restwolken/Frost klingen kurz aus. Beim Wiedereintritt, Epoch-/Originwechsel kein historischer Replay. Kein Telemetrieversand.

## Schnittstelle

```rust
use crate::studio::visor::{VisorPlugin, VisorInput, VisorSettings, VisorFrame, ConfirmedPresentation, ConfirmedKind, ViewContext, VisorSystems};
app.add_plugins(VisorPlugin); // nach DefaultPlugins
// Nur lokaler Adapter, Beispiel bei Start/Wiederverbindung:
// input.reset_epoch(authoritative_epoch, last_seen_confirmed_sequence);
// input.context(ViewContext::OnFoot);
// input.viewer(Some(local_render_eye));
// input.submit(ConfirmedPresentation { epoch, sequence, kind: ConfirmedKind::Breath,
//   contact: confirmed_render_contact, radial_up, strength, viewer_distance_m });
// Option-/Input-Integration setzt frost, camera_reaction, residue, reduced_motion getrennt.
// Optional: vis_frame.render_copy(authoritative_pose) -> separate Render-Kamera.
// Aim und Controller lesen weiterhin den unveränderten authoritative_pose.
```

Der lokale Adapter muss Kontaktposition/Radial-Up beim Floating-Origin-Wechsel korrekt transformieren oder `reset_epoch(epoch,current_receipt)` mit gleicher Baseline erneut aufrufen (Altpartikel dürfen verfallen), `viewer` nachziehen. Pro bestätigtem lokalen Receipt eine monoton steigende, vom Host abgeleitete Sequenz; mehrere Treffer in einem Receipt gezielt lokal zusammenfassen. Ungültige Vektoren, nicht endliche Werte, Replays, alte Seq, falsche Epoch und Events im Menü/Fahrzeug werden nicht abgespielt. Stärke und Abstand sind **lokale Darstellungsmetadaten**; kosmetische Grenzwerte beeinflussen keine Spielleistung oder Ressource. Kernteam behält lokale Optionenpersistenz, Camera-Adapter und Host-Ereignisanbindung. E177 registriert nicht main.rs, verändert keinen Save. Die Screenshots sind ein echter nativer Studio-Beweis, keine Behauptung über bereits produktiv eingebundene Koop-Ereignisse.

## Originale Assets

Alle PNGs unter `assets/studio/e177/` stammen aus dem editierbaren, deterministischen Generator `tools/studio/visor/make_assets.py` (Pillow + NumPy nur Autorenerzeugung; keine Runtime-Dependency oder externen Quellen). Frostmotiv, Enddampf und Brenner-Referenztextur selbst erstellt; dieselbe Projektlizenz wie übrige Originalassets. Keine Lizenz-/Tonabhängigkeiten hinzugefügt. Probe verwendet unveränderte lokale E92-Natur-GLBs (Quaternius CC0, Herkunft im vorhandenen Manifest), vorhandene Ice-PBR-Texturen, ursprüngliche E42-Bunsenbrenner- und Handschuh-GLBs mit dem bestehenden Grip-R-Offset/der Fingerrotation, E169-Sky und Fira-Fonts. Testboulder ist echte `stone_a.glb`-Geometrie mit kosmetischer Ice-Materialvariante; bestätigter Fixture-Endpunkt aus realer GLB-Dreiecksoberfläche bei (0, 0.981222, -0.479732)m und Mundabstand 0,498 m (kein Runtime-Ray im Plugin). Die vorhandene Primärhauch-Visualform, Brenner- und Impulsreferenz sind getrennte visuelle Fixture-Systeme im Beispiel; diese simulieren weder Treffer noch Physik. Es wird kein Ton benötigt/erfunden.

## Wiederholen

```powershell
cargo test --locked --offline --example studio_e177
cargo build --locked --offline --example studio_e177
# jeweils neuer Unterordner, kein Überschreiben:
target/debug/examples/studio_e177.exe on C:/tmp/e177/on 1280x720
target/debug/examples/studio_e177.exe off C:/tmp/e177/off 1280x720
target/debug/examples/studio_e177.exe reduced C:/tmp/e177/reduced 1280x720
python tools/studio/visor/verify.py C:/tmp/e177
# Separater Bewegungsbeleg; nicht als Performance-Rohmessung verwenden:
target/debug/examples/studio_e177.exe on C:/tmp/e177/movie 1280x720 --film
python tools/studio/visor/assemble_film.py C:/tmp/e177/movie C:/tmp/e177/visor.mp4 C:/path/to/ffmpeg.exe
```

`samples.csv` protokolliert Real-Frame-Zeit aus E172, echte neue GPU-Rendergraph-Zeitstempel (falls verfügbar), Frostintensität, Roll, sichtbare/ausstehende Restwolken, Kontext, Optionen und tatsächlichen Vorwärtsvektor-/Positionsfehler. `verify.py` prüft Abklingen, Reduced, independent camera/frost, erste sichtbar gerenderte Terminalwolke, Poolgrenzen, die vier exakt stabilen Reticle-Pixel und Laufzeiten ohne Screenshot-nahe Frames. Nativer Film nutzt echte Screenshot-Zeitstempel, kein nachgebautes Playback. Die aktive Spielregistrierung/Optionspersistenz übernimmt das Kernteam; spätere E191-Integration verifiziert tatsächliche Koop-Receipt-Anbindung und den realen Controller.

## Native Abnahme R4

R4 (Featurebasis E172 `7b10d30`; Bevy 0.20.1), unveränderliche EXE SHA-256 `7fc1326d0b2b17c3b833f0d303dc71836a8282cbb0b279f92f11380b50253f44`. Ryzen 7 9800X3D, RTX 5080/Vulkan, 61,6 GiB RAM. [Build-/Testprotokoll](proof/test-build.txt): **12/12** gezielte Tests bestanden, davon vier E177 (Endpunkt/Stagger/duplikatfrei, optische Roll-only-Kamera, getrennte Optionen & Kontextwechsel, Brenner/Reduced/far-event) sowie acht wiederverwendete E169/E172-Regressionen.

E177 visuell dreimal nachgearbeitet: R2 Fels-/Brenner-Referenz und erste Restwolke unzureichend; R3 tatsächlichen GLB-Kontaktpunkt und bestehendes Ice-PBR, weiche cyanfarbene Brennerreferenz und Randdetail verbessert; R4 unsichtbare native Pipeline-Vorwärmung vor der ersten Wolke, korrekt integrierter Handschuh-Grip und Frostkontrast. In R4 echte erste Endpunktwolke vorhanden, gegenüber OFF **35.809 Farbkanäle >5/255** im zentralen Framebuffer (zweite 33.163), erst nach dem vorhandenen Primärhauch. Keine sichtbaren Vorwärmartefakte: ON/OFF-Idle native Pixel exakt identisch. Frost am erlaubten Rand gegenüber OFF nachweislich 9.189 geänderte Farbkanäle >5/255, Reduced 3.276, UW gegenüber Idle 15.539; bewusst keine vollflächige Benebelung. Wirklich geprüfte native PNGs, kein Mock-up:

- [Primärhauch](proof/on/primary.png) → [erste terminale Restwolke](proof/on/terminal.png) / [OFF-Reaktion ohne Ergänzung](proof/off/terminal.png) → [zweite Restwolke und Frost](proof/on/frost.png).
- [Brenner mit abklingendem Frost](proof/on/burner.png); [naher Impuls](proof/on/explosion.png) / [gleicher Impuls bei deaktivierter Kamera](proof/on/camera_disabled.png) / [Kamera aktiv, Frost deaktiviert](proof/on/frost_disabled.png).
- [Fahrzeug-Kontext nach Abklingen](proof/on/vehicle_settled.png), [Menü-Kontext nach Abklingen](proof/on/menu_settled.png), [reduzierte Bewegung](proof/reduced/frost.png), [Ultrawide 2520×1080](proof/uw/frost.png).
- [Nativer Bewegtbeleg R4, 9,06 s](proof/E177-Visor-Native.mp4): 133 Originalscreen-Aufnahmen mit [realen Zeitstempeln und Frame-Hashes](proof/movie-timestamps.csv) als 272 vollständig dekodierte Frames bei 1280×720/30 fps; tatsächliche Aufnahme nur ca. 15 fps, keine künstliche Interpolation oder Behauptung nativer 30/60-fps-Capture. Kein Ton, weil reine lokale visuelle Ergänzung und keine zweite Tonquelle.

In allen 36 720p-Screens der drei Zustände und fünf ausgewählten Ultrawide-Screens ist der türkisfarbene Reticle an seinen vier Pixelproben exakt gleich (RGB 64/255/224), keine verdeckten Testinstrumente. Über die Rohzeilen der realen On-/Off-/Reduced-Läufe: maximale Richtung-Abweichung der reinen Render-Kopie 1,33×10⁻⁷ (Float-Rundung), Positionsabweichung exakt 0. Einbau in den autoritativen Controller wird nicht behauptet. Camera disabled => Roll 0 bei weiterhin vorhandenem Frost; Frost disabled => Frost 0 bei sichtbarem Roll; Reduced => Roll 0 durchgehend. Höchster gemessener Roll 0,0077374 rad (~0,443°). Fahrzeug und Menü sind in der Standalone-Probe jeweils durch echte Adapter-Kontextwechsel ausgelöst, nicht durch einen nachgebildeten produktiven Spielmenü-Flow. In beiden Fällen nach kurzer Abklingzeit 0 Roll, 0 Frost, 0 Restwolken/Queue.

### Messung über getrennte echte 720p-Läufe

| Modus | Gesamtframes | Wall-P50 ms | Wall-P95 ms | echte GPU-Graph-P50 ms | GPU-Graph-P95 ms | max. sichtbare / gepufferte Restwolken |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| OFF (Primärreferenz) | 4352 | 2,1040 | 2,5309 | 0,42214 | 0,45338 | 0 / 0 |
| Normal | 3876 | 2,3892 | 2,7351 | 0,43059 | 0,47795 | 3 / 6 |
| Reduced | 4550 | 1,9735 | 2,4895 | 0,42829 | 0,44570 | 1 / 2 |

Die Auswertung schließt jeweils ±0,12 s um Screenshot-Stempel aus. E172 liefert die echten `Time<Real>`-Framezeiten und die optionalen WGPU-Timestamp-Belege; jeder neue GPU-Zeitstempel einmal. Das normal dargestellte Feedback zeigt eine GPU-P50-Differenz von +0,00845 ms in diesen konkreten Läufen. Das sind beobachtete separate lokale Renderer-Vergleiche, **keine isolierten CPU-Overhead- oder Gameplay-Lastbehauptungen**. Der getrennte Film-Lauf wird nicht in die Leistungsmessung einbezogen. Poolgrenzen und Asynchronität bleiben explizit dokumentiert.

[Verifikation](proof/verification.json) wird von `python -B tools/studio/visor/verify.py docs/studio/e177/proof` vollständig aus den archivierten Original-CSV und verlustfrei gespeicherten native Bildpixeln wiederholt; [SHA-Manifest](proof/native-image-hashes.json) sichert originalen und gespeicherten Dateihash. Keine automatische Übertragung, keine Änderungen außerhalb des Studio-Auftrags. Produktions-Integration: Kernteam, E191.
