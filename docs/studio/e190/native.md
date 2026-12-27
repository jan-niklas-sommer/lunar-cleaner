# E190 – native Startprobe aus frischem `main` und E182/E183-Übergabe

**PASS, 27.12.2026.** Eigenständiges Bevy-Studio, nicht produktives Spiel/Koop. Keine Änderungen am geprüften Checkout. Der neu angelegte, detached Paket-Checkout war vor und nach dem Lauf bei `git status --porcelain=v1` vollständig sauber. Exakter geprüfter `origin/main`-Stand: `88899ed0297d3ba0757ad1ef0b2a217fa1bc5f9a` (Merge E189 accepted combined graphics studio).

## Reproduzierbarer Neu-Start

Vom Root eines frischen Checkouts dieses Commits, vorhandener Rust-/Bevy-Cache, **kein** spezielles Audit-CFG oder anderer Launcher:

```powershell
$env:CARGO_TARGET_DIR = 'C:\dev\eisplanet-graphics-target'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_INCREMENTAL = '0'
cargo run --locked --offline --example studio -j4 -- --lang de --audit C:\dev\eisplanet-graphics-target\proof-e190-clean-de
```

Das Zielverzeichnis muss beim Lauf noch nicht existieren. Es liegt außerhalb des Source-Checkouts. Der Cargo-Lauf hat den Source-Stand neu gebaut (53,66 s Dev-Build) und anschließend den nativen interaktiven Audit tatsächlich gestartet. Exit-Code **0**, `E189 PASS 27 real captures; audio/visual/playtest gates completed`, Binär-SHA256 `00d8a5e13733578e8b78641dfb3738c765e028dd41c21d3934f934f67c47c6bf`. Kein Ersatz durch eine alte EXE. Abhängigkeiten gepinnt, `--locked --offline`, kein Download, keine Registry-/Cargo-Änderung. 81 Compiler-Warnungen für nicht im Beispiel verwendete öffentliche Spezialmodul-APIs; bekannte externe Vulkan-EOS-Overlay-Manifestwarnung, keine projektspezifischen Asset-/Shader-/Validierungsfehler.

Die unabhängige `verify_run`-Prüfung aus `tools/studio/combined/verify.py` lief aus genau diesem Checkout nochmals gegen den neuen Rohbeleg: **27/27 tatsächliche 1280×720 PNGs, 0 Capture-Retries, eine isolierte Fotoausgabe, alle Programmzustände, Report-Privacy-Negativtest PASS**. Bei allen 27 Zuständen eine aktive World-/Primärkamera, keine doppelten Effekt-Owner, alle erwarteten Originalmodelle bereit, keine schwebenden Abdrücke, keine inaktive fokussierbare UI, keine unzulässigen Report-Captures/Exporte. Netzwerk-Diagnostik bleibt ,nicht verfügbar'. Ein tatsächlicher Foto-RenderTarget ist nur während der ausdrücklichen lokalen Aufnahme kurzlebig; in allen Prüfsnapshots ist der dauerhafte Kamera-Count 1.

**Sprachenbezug ohne Doppelarchiv:** Die bereits akzeptierte E189-Abnahme enthält 27 DE- und 27 EN-Native-Captures (1280×720 bzw. 2520×1080) plus beide isolierten Fotos; [E189-Bild-/Source-SHA-Manifest](../e189/proof-r2/MANIFEST.json), [E189 vollständige Abnahme](../e189/README.md). Dieser frische E190-Lauf wiederholt bewusst DE in genau dem final gemergten Commit; **EN wurde hier nicht neu gerendert**. Der Source-Abgleich mit E189 ergibt 11/11 identische Source-Hashes nach Vergleich der tatsächlichen Windows-Line-Endings: 3 rohe identische SHAs, 8 im Checkout CRLF statt zuvor LF, nach ausschließlich dieser Zeilenendennormalisierung byteidentisch. Keine funktionale Source-Abweichung. Dieselbe akzeptierte EN-Implementierung, kein erneut gebautes Mockup und kein behaupteter zweiter E190-Lauf.

## Neue, kompakte Belege

- [Start: Eis](proof-native/01-ice.webp) · [Wald (191/191 Originalmodelle)](proof-native/02-forest.webp).
- [E182 Performance-Vorschau, Bewegungs- und Blitzreduktion aktiv](proof-native/07a-settings-preview.webp) → [Quality und Reduktionen wiederhergestellt](proof-native/07b-settings-reverted.webp).
- [Fotomodus UI, lokale Aufnahme bestätigt](proof-native/08-photo.webp) · [Original-Foto, isolierter RenderTarget ohne UI](proof-native/isolated-photo.webp) · [ESC-Rückkehr mit Original-HUD und Diagnose](proof-native/09-photo-restored.webp).
- [Endzustand, alle unabhängigen Feeds wieder aktiv](proof-native/18-restored.webp).
- [Manifest: tatsächliche SHA256 aller 27 Roh-PNGs, Foto, frischer Binärhash, 11 Source-Checks, kompakte Bilder](proof-native/manifest.json) · [originaler vollständiger Cargo-/Nativlauf (gzip)](proof-native/cargo-run-native.log.gz) · [originale strukturierte Auditwerte (gzip)](proof-native/audit.json.gz). Acht repräsentative WebPs sind verlustfreie, pixelidentisch verifizierte Konvertierungen der Originale, ohne Retusche; restliche Roh-PNGs bleiben im eindeutig benannten externen Prüfverzeichnis. Kein zweites vollständiges E189-Archiv.

## Last und tatsächliche CPU-Bedingungen

Windows 11, Ryzen 7 9800X3D, RTX 5080, Vulkan/617.14, 150% Windows-DPI. Zeitgleich lief der getrennte E190-Release-CPU-Build; **keine isolierte Leistungsprobe und keine zweite GPU-Szene**. Im neuen [Foto-Rückkehr-Bild](proof-native/09-photo-restored.webp) meldet die echte E172-Diagnostik System-CPU 100%, Spiel 11,5%, Spiel-RAM 0,7 GiB, System-RAM 77,3%. Deshalb liegen die tatsächlichen Frame-Timings niedriger als in E189; das ist kein isolierter Vorher/Nachher-Benchmark und keine Hardwaregarantie. E172-GPU-Zeit misst den nativen RenderGraph, nicht GPU-Auslastung. Netzwerk nicht gemessen.

| Tatsächliche native Stichprobe | GPU-RenderGraph ms | FPS |
| --- | ---: | ---: |
| Eis Quality | 1,012 | 75,4 |
| Eis Sturm | 1,044 | 90,7 |
| Polarnacht | 0,936 | 127,1 |
| Wald 191 Originalmodelle | 1,286 | 90,8 |
| Hangar | 0,560 | 111,1 |
| Performance + Reduktionen in Settings-Vorschau | 0,343 | 139,0 |
| Zurück Quality | 0,593 | 195,2 |
| Wetter-Feed fehlt | 0,621 | 121,3 |
| Endzustand, Feeds wiederhergestellt | 1,012 | 106,9 |

Alle 27 Stichproben: 75,4–214,9 FPS, 0,343–1,286 ms GPU. Das sind einzelne native, unter tatsächlicher CPU-Last gemessene E172-Snapshots, **keine** ABBA-Messung, kein Frame- oder GPU-Budgetversprechen. Separater E188-Stresstest/Paket- und E189-Audio-Nachweis in der Hauptübergabe. Der frische E190-Rerun beobachtete 1 Listener, 6 native Sinks, 10 geladene Originalclips, bestätigtes Warnereignis und Stummschalten bei fehlendem Audio-/Kamera-Feed; kein neuer Loopback oder subjektiver Hörbeweis. Die bereits akzeptierte E189 EN-Prozess-Loopback-Messung wird verlinkt, nicht dupliziert.

## E182/E183 – konkrete produktive Schnittstelle für E191

| Modul / Pfad | Aktivierung und benötigte Spielwerte | Ausgabe und Konfliktgrenze | Offen bei E191 |
| --- | --- | --- | --- |
| E182 `src/studio/display/mod.rs`; E189 Adapter `src/studio/demo/display_photo.rs` | F1 im Studio; zentraler lokal bestätigter `Settings`-Snapshot aus Preferences, tatsächlicher Grafik-/Screen-Status, echte monotone `Time<Real>` und Backend-Bestätigung. Felder Profile, Schatten, Nebel, Partikel, Sichtweite, Kontrast, Farbsehvarianten, Symbolformen, Bewegungs-/Blitzreduktion. `DisplayDraft::change`, `preview`, `apply`, `tick`, `confirm_preview` und `cancel`. | `pending` getrennt von `effective` und `committed`; `DemoState.settings` ist lokale effektive Probe, kein Save. Riskante Bildschirmvorschau erfordert tatsächliche Backend-Größe und zweite explizite Bestätigung; nach 8 s, Abbruch oder Ablehnung atomar zurück. Zentrale Renderer-/E169-/E176-/E177-/E179-/HUD-Adapter übernehmen ausschließlich effektive Optionen. Keine parallele eigene Einstellungenpersistenz, keine Wetter-/Spielwertsimulation. | E120/E121 behalten aktive Sprache/Input, zentrale lokale Preferences samt Persistenz. E191 muss echte Hardwareauflösungen, tatsächlichen Window-/Fullscreen-Backendfehler, Fokus-/Disconnect-Rückkehr, Nutzer-Farb-/Animationsoptionen und konkurrierende UI im produktiven Spiel übernehmen; kein globaler Multiplayer-Zustand. E182-Standalone hat exakte 720/UW-Fensterwechsel, 8,005/8,004 s reale Rückkehr, ESC/Keep und reduzierte Pixelbelege bereits nachgewiesen ([E182](../e182/README.md)); **hier** integrierte F1→C/M/B→V→R/ESC-Vorschau mit beobachtetem `Quality → Performance`, Reduktionen `false→true→false`, exakt zurück `Quality`, keine erneute riskante Screen-/Keep-Probe. |
| E183 `src/studio/photo/mod.rs`; E189 Adapter `src/studio/demo/display_photo.rs` | F2; existierende lokale `DemoCamera` (im Spiel wirklicher Camera-Owner), vollständiger Transform, Projection, EV100, RenderLayers, Aktivität, InputFocus, HUD/Raster. `PhotoSession::begin`, `adjust(Intent, clearance)`, wirksame begrenzte Local-Up-Bewegung und `exit`. Autoritative Szene-Generation und Ready-Status, keine erfundenen Kollisionen/Floors. | Snapshot ausschließlich lokale Kamera/Focus/HUD/Raster. Einmaliger Weltkamera-Owner, begrenzte Radius-/Höhen-/FOV-/EV-Werte; lokale Renderansicht darf weder Player-Transform noch Spielzeit/Netz ändern. E183 CaptureGate `Unknown/Sensitive` fail-closed; nur explizites F12 und hostzertifizierte isolierte Bildquelle für eigene sichere Layers. In E189 sichere World/Wetter/Sky Layers 7/28/29 ohne Layer 0; kurzlebige getrennte Image-Kamera ausschließlich während des Captures. Native PNG in neuem lokalen Unterordner, kein Upload, kein primärer Window-/Debug-/Report-Screenshot-Fallback. `photo_restored()` und lokal `last_photo_path()`. | E191 muss produktive Scene-/Collision-/Up-/Camera-/Viewport-Adapter (auch Floating Origin, Gast, Replay, Mount) prüfen, bei Abbruch/Disconnect vor normalem Camera-Input exakt restaurieren, private Invite-/Debug-/Account-/World-Space-Texte aus sicheren Layers ausschließen und keine zweite permanente Kamera/Audio-Listener erzeugen. E121 Eingabebindings und E177 Visor besitzen normale Input-/Kameraeffekte, während Foto exklusiv die lokale Optik übernimmt. Realen Gast weiterlaufen lassen, kein Playerteleport/keine globale Pause; E183-Standalone bestätigt Snapshot plus lokale Testweltbewegung, nicht echter Zweirechner-Koop ([E183](../e183/README.md)). Dieser frische native E190-Lauf hat `PHOTO_SAVED isolated=1280×720 count=1` und `PHOTO_EXIT restored=true focus=None hud=true grid=false`; Foto/HUD und alle Feeds korrekt zurück, keine Foto-UI im Original. |

**Abgrenzung:** Keine E191-Probe, keine Spiel-, Netzwerk-, Save- oder Produktions-Cargo-Änderung. Keine erneute subjektive Nutzerfreigabe erforderlich für die bestandene technische Studio-Abnahme. Alle echten Host/Gast-/Live-Spiel- und Hardware-/Persistenzprüfungen müssen beim Kernteam nach E191 erfolgen.