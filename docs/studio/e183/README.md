# E183 – Lokaler Fotomodus am freigelegten Planeten

E183 ist eine eigene native, lokal ausführbare Bevy-/Lunex-Probe. Keine Registrierung in `main.rs`, keine Änderungen an Cargo, Save, Netz, Spiellogik, Weltuhr, Balancing oder Steuerungsprofilen. Der Foto-Modus besitzt keine Spielfigur, Simulation oder globale Pause.

## Bedienung

| Eingabe | Funktion |
|---|---|
| P / Button | Foto-Modus öffnen und aktuellen lokalen Kamerazustand sichern |
| WASD, Q/E | Begrenzte Verschiebung quer/auf/ab/vor/zurück |
| Pfeile bzw. RMB + Maus | Blickrichtung / Neigung |
| [ / ] | Sichtfeld kleiner/größer (28–76°, lokale Foto-Grenzen) |
| − / + | Belichtung relativ zum Eintritt (max. ±2 EV) |
| G / Button | Drittel-Raster an/aus, unabhängig von UI |
| H / Button | Foto-Bedienleiste verbergen/zeigen, Raster separat steuerbar |
| F12 / Button | Lokales Foto in separatem neuem Unterverzeichnis `photo-001/photo.png` |
| ESC / Button | Vollständigen vorherigen Kamerazustand, Fokus, HUD und Raster zurückgeben |

Die Foto-Position bleibt max. neun Meter vom Eintrittspunkt, Höhe relativ zum lokalen Up-Vektor +5/−2,5 m. Ein nicht endlicher Input wird verworfen; jede Bewegung mit Host-/Terrain-Kollisionsprüfung. Kein Spielerteleport, kein globaler Zeitstopp. FOV/EV wirken tatsächlich auf beide lokalen Bevy-Kameras. Die lokale Testkamera nutzt das bestehende E182-Quality-Profil (2048px Schatten / 120m Sichtweite), nicht eine neue Grafik-/Weather-Einstellung.

## Schnittstelle und Sicherheit

`src/studio/photo/mod.rs`: `Snapshot` enthält alle vom Modus veränderten Kamerafelder (Transform, vollständige `Projection`, EV100, RenderLayers, Aktivität), vorherigen `InputFocus`, HUD und Raster. `PhotoSession::begin(snapshot, limits)` verlangt eine aktive perspektivische Kamera und endliche Grenzwerte; `adjust(Intent, clearance)` ändert nur den lokal begrenzten Foto-Entwurf. `exit()` gibt das ursprüngliche Snapshot zurück. Der Kernadapter muss bei Abbruch (auch Spielzustandswechsel, Disconnect oder Besitzerwechsel) die ursprünglichen Werte und Eingabefokus **vor** Freigabe des normalen Kamera-/Input-Systems zurücksetzen. Kein neues Eingabegerätprofil und keine Verbindung zu E121 nötig.

`CaptureGate`: Standard `Unknown` = kein Bild. Nur vom Host als `Surface::Isolated { id, width, height }` zertifizierter, **explizit isolierter** RenderTarget erlaubt die Anfrage. `Sensitive` und `Unknown` sperren sie; neuer Target- oder View-Stempel, Kamerapose-/Targetwechsel beim pending Capture, fehlende Session, abweichende Bildgröße oder Abbruch invalidieren ein Ticket. `request()` und `accepts()` bilden zwei getrennte Prüfungen vor und bei tatsächlichem Capture-Callback; während der Aufnahme friert nur der Foto-Kameraencoder die Eingabe, nicht die Welt. Die Beispielanbindung prüft Target-Handle, tatsächliche physische Größe, eindeutige RenderLayers und dass kein UI-Root der Photo-Kamera zugewiesen ist. Keine Rückfallmöglichkeit auf Desktop-, Window- oder UI-Screenshot. Aufnahme mit `bevy::render::view::screenshot::Screenshot::image` vom separaten HDR/AgX-RenderImage, lokal als PNG. Erzeuge erst bei tatsächlich akzeptiertem Capture einen neuen Ordner (`create_dir`, existierende Ziele niemals überschreiben). Keine URL, kein Netzwerk, kein Upload, kein Log-/Save-Export.

**Host-Vertrag:** `CaptureGate` ist die logische Fail-Closed-Schranke, keine automatische Bilderkennung. Der Kernadapter muss den Photo-RenderLayer explizit nur für sichere Weltgeometrie zulassen (in der Probe WORLD=7, E169 SKY=29), Debug/Gizmos, Einladungen/Adressen, Profil-/Spieleridentitäten und sonstige sensible Overlay- oder World-Space-Texte in anderen Layers halten. UI-Roots ausdrücklich mit `UiTargetCamera` an die reguläre Vorschaukamera binden. Bei unbekannter Szene/Targetwechsel, Auflösungswechsel oder nicht gewährleisteter Layer-Zertifizierung sofort `Unknown` bzw. `Sensitive` und ausstehende Tickets invalidieren. Der native QA-Fixture verwendet nur einen harmlosen, synthetischen Ausschlussmarker `QA EXCLUDED UI` sowie einen magentafarbenen Diagnostikwürfel auf Layer 0; keine realen Codes oder Debugdaten. Im tatsächlichen gespeicherten Foto sind beide nicht enthalten. E191 prüft die reale laufende Host-/Gastansicht und Overlay-Zuordnungen; dieses Ticket behauptet keinen Mehrrechner-Test.

## Herkunft und visuelle Regie

E168 `NatureLibrary` mit echten vorhandenen E92-GLBs, deterministischen Wald- und Küstenrezepten und Farbvarianten; an der geformten, lokalen Landschaft verankert. E169 prozeduraler Hintergrund, echte von ihm gelieferte Lichtparameter, kein neuer Wetter- oder Weltzeitmotor. Bestehende Originalmodelle `g_klasse.glb`, `player/host.glb`, `bots/kleiner_roboter.glb` und Fira-Schriften. Eigene Meshes für die lokal gekrümmte Küstenbühne mit Beach-/Gras-Vertex-Farben und Wasser; kein E226-Weltterrain vorweggenommen, keine fremden neuen Assets. Referenz: gewünschte farbige, stilisierte Natur aus E226 (Garden of the Sea); vorhandene Natur-/Sky-Bausteine statt Kopien. Die eigenständige Szene ist ein freigelegtes Ufer als Zielprobe, keine behauptete echte Spiellandschaft. Ton: kein neuer Sound, keine Musik. Das Ticket definiert visuelle Foto-Bedienung.

## Native Probe

```powershell
cargo test --locked --offline --example studio_e183
cargo build --locked --offline --example studio_e183
cargo run --locked --offline --example studio_e183 -- compact C:\Temp\e183-de interactive
cargo run --locked --offline --example studio_e183 -- wide C:\Temp\e183-en interactive
# Ohne interactive: echte native Bevy-Key-Events und Screenshot-Sequenz
cargo run --locked --offline --example studio_e183 -- compact C:\Temp\e183-de-proof
cargo run --locked --offline --example studio_e183 -- wide C:\Temp\e183-en-proof
```

Neue, absolute Ausgabeordner erforderlich. Auf JanGaming 150% DPI ergeben logische 853×480 / 1680×720 die tatsächlichen 1280×720 / 2520×1080. QA-Window-Capture ist nur die physisch gerenderte harmlose **Beispielansicht**, getrennt von der Foto-Ausgabefunktion. Die Proof-Route führt eine abgelehnte Aufnahme vor Eintritt, P, echte Bewegungs-/Blicktasten, Objektiv- und EV-Änderung, Raster aus, HUD aus, F12, HUD/Raster zurück sowie ESC aus. Der Editor bleibt unabhängig von der laufenden Testwelt; ein lokaler Spieler bleibt positionsidentisch, der lokale zweite Roboter bewegt sich weiter. Exakte Gleichheitsprüfung des vollständigen veränderten Kamera-/Fokus-Snapshots beim Austritt plus weitere Prüfung nach dem nächsten Render. Die Filmbelege werden aus den tatsächlichen nativen PNG-Frames mit gemessenen Echtzeitstempeln erzeugt, keine Zwischenbildsynthese.

## Nachweis

### R3: native Abnahme bestanden

Build SHA-256 `33bb7ea3e0236cb82cc2c110551458c900d59cce5f9107fc27b67a3f03f2d2a2`. Windows 11 / GeForce RTX 5080 (Vulkan), 150% Windows-DPI. `cargo test --locked --offline --example studio_e183`: **15 bestanden** (Photo 3, E168 3, E169 4, E182 5). Build erfolgreich. Alle 191 tatsächlichen referenzierten GLB-Instanzen bereit vor der gerenderten Route; E169 optische Himmelsdarstellung, PBR-Licht und E182 Quality tatsächlich verwendet. R1 technisch bestanden, aber Fotokomposition leer und Wasserplane sichtbar begrenzt; R2 mit zusammenhängendem Horizont, Tiefenstaffelung/realer Uferwellenkante, jedoch noch unten angeschnittenem Spieler. R3 verschiebt die Kamera seitwärts und sanft tiefer, hält den Spieler vollständig im Bild, kräftigeres Wasser-/Tageslicht und identisches natives ColorGrading in beiden Kameras. Keine nachträgliche Retusche, keine neuen Modelle.

| Prüfung | DE 1280×720 | EN 2520×1080 |
|---|---:|---:|
| Reale Fensteraufnahmen | 71 | 71 |
| Lokales Originalfoto, native physische Größe | 1280×720 | 2520×1080 |
| F12 vor Eintritt / fail-closed ohne Dateischreibvorgang | 1 abgelehnt | 1 abgelehnt |
| Erfolgreiche lokale RenderImage-Aufnahme | 1 | 1 |
| Vollständiger vorheriger Kamera-/Fokus-Snapshot wiederhergestellt | exakt | exakt |
| Spielfigur-Transform unverändert / lokaler zweiter Roboter bewegt | ja / ja | ja / ja |
| Welt-Updates zwischen Eintritt und Austritt | 1171 → 2227 | 1135 → 1896 |
| Vergleich vor/nach, RGB-MAE von 255 | 0,0352 | 0,0281 |
| Veränderte Pixel vor/nach (weiterbewegter Roboter) | 0,0998 % | 0,0773 % |
| Clean-Window vs isoliertem gespeicherten Foto, RGB-MAE von 255 | 0,0144 | 0,0139 |
| Synthetische Magenta-Ausschlussmarker, vorher → clean → Foto | 1062 → 0 → 0 | 1632 → 0 → 0 |

Die Bildermessung vor/nach bestätigt die Gleichheit der **statischen** Welt/Ansicht zusätzlich zum typisierten exakten Snapshot-Gate; der kleine Unterschied ist kein Kamerasprung, sondern die während der ganzen Probe weiterlaufende Roboteranimation. Die eigentliche Fotofunktion nimmt **niemals** das sichtbare Fenster auf. Der fast pixelidentische separate RenderImage-Befund bei ausgeblendeter UI und Raster sowie das Fehlen des synthetischen Markers sind der native Beweis des isolierten Targets. Keine Behauptung automatischer allgemeiner Geheimnis- oder Texterkennung; E191 muss echte private Layer konkret ausschließen.

### Bewegte und fotografische Belege

- **[720p: 6,5 s echter Eintritt → Kamera/FOV/EV → Raster/HUD aus → Foto → ESC](proof-r3/compact/route.mp4)** · [originales gespeichertes Foto, PNG](proof-r3/compact/photo.png) · [vorher](proof-r3/compact/before.jpg) · [Eintritt](proof-r3/compact/entry.jpg) · [framed: FOV 52°, −0,45 EV, ~4m Verschiebung](proof-r3/compact/framed.jpg) · [clean](proof-r3/compact/clean.jpg) · [gespeichert](proof-r3/compact/saved.jpg) · [nach ESC](proof-r3/compact/after.jpg).
- **[Ultrawide: 6,5 s identischer nativer Ablauf](proof-r3/wide/route.mp4)** · [originales gespeichertes Foto, PNG](proof-r3/wide/photo.png) · [vorher](proof-r3/wide/before.jpg) · [Eintritt](proof-r3/wide/entry.jpg) · [framed](proof-r3/wide/framed.jpg) · [clean](proof-r3/wide/clean.jpg) · [gespeichert](proof-r3/wide/saved.jpg) · [nach ESC](proof-r3/wide/after.jpg).

Videos: H.264, 30 fps, exakte native Bildmaße, stumm; aus realen 71 Native-PNG-Aufnahmen je Durchlauf mit den tatsächlichen Capture-Zeitstempeln gerendert. Fehlende Zwischenabtastungen werden nur durch Frame-Wiederholung aufgefüllt, keine KI-/Morphing-Interpolation; FFmpeg-Dekodierung durchgängig fehlerfrei. Beide unbearbeiteten Photo-PNGs im Repo, repräsentative JPEGs aus unveränderten nativen QA-Window-PNGs, vollständige Rohsequenzen lokal außerhalb des Repos. [SHA-Manifest aller 142 Bilder, Fotos, Zeiten und Clips](proof-r3/manifest.json), [DE Route](proof-r3/compact/native-route.txt), [EN Route](proof-r3/wide/native-route.txt). `tools/studio/photo/review_e183.py` wiederholt Größen-/Hash-/Pixel-Gates und Video-Encode plus vollständige Dekodierung; benötigt lokal Pillow/NumPy und bestehenden FFmpeg-Pfad. Keine neue Runtime-Abhängigkeit. Eigenprüfung erfolgreich, E191 bleibt der reale Koop-/Main-Adapter und gemeinsame Spielbetrieb.