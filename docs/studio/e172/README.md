# E172 – Lokales Performance-Observatorium

Für Entwickler und Playtests, nicht als neues dauerhaftes Spiele-HUD. Dunkles Eisplanet-Konsolenpanel mit vorhandener Fira-Typografie, Eisblau und warmen Budgetüberschreitungen. Lunex berechnet die Geometrie, Bevy rendert native Texte und die kleine 40-Bilder-Historie. Keine Hitbox, keine Fokusübernahme, keine Mausblockade. F3 schaltet in der eigenständigen Probe die Anzeige um; die produktive Tastenbelegung und Freigabe bleiben beim Kernteam. Standardzustand `visible=false`.

## Schnittstelle und Messdefinitionen

`src/studio/metrics/mod.rs` und `render_timer.rs` sind selbständige Module für die gepinnte Bevy-Version 0.20.1. Registrieren **nach** den DefaultPlugins und Lunex, ohne ein zweites Lunex-Plug-in zum bereits bestehenden Spiel hinzuzufügen:

```rust
use crate::studio::metrics::{MetricsPlugin, MetricsSettings, MetricsGpuTimer};

// Kernteam: einmal bei der gewünschten lokalen Diagnose registrieren:
app.add_plugins(MetricsPlugin);
// Nur wenn RenderGraph-GPU-Messung gewünscht:
app.add_plugins(MetricsGpuTimer);
// Bestehender Input-/Optionsadapter verändert MetricsSettings.visible.
// MetricsSettings.scale soll die effektive lokale UI-Skalierung spiegeln.
```

| Wert | Quelle | Einheit / Messfenster |
| --- | --- | --- |
| FPS | `Time<Real>`, gleiche gemessene reale Delta-Zeit wie Bevy `FrameTimeDiagnosticsPlugin` | 1000 / Mittelwert der letzten bis zu 120 vollständigen Frames. Keine Simulationszeit. |
| Bildzeit / P50 P95 P99 | `Time<Real>`, begrenzt auf 120 positive endliche Frames | ms, arithmetisches Mittel und Nearest-Rank-Perzentile, kein gleitender FPS-Mittelwert. |
| Verlauf | letzte bis zu 40 Bildzeiten | 0 bis 16,7 ms / 60 FPS; wärmere Balken markieren Werte darüber. |
| CPU | Bevy `SystemInformationDiagnosticsPlugin` (sysinfo) | Systemgesamtlast und eigener Prozess, % über logische Kerne normalisiert; gemessenes Intervall zwischen den letzten System-Diagnosemeldungen plus Alter der letzten Probe. Keine erfundene CPU-GPU-Aufteilung der Bildzeit. |
| RAM | dasselbe Bevy-Diagnostik-Plug-in | belegter RAM des Prozesses in GiB, Systembelegung in %, Momentaufnahme plus Alter. Kein VRAM-Ersatz. |
| GPU | optionale echte WGPU-Timestamp Queries im Bevy-`RenderGraph` | ms für genau einen Rendergraph-Durchlauf (zwischen explizit geordneten Begin/End-Befehlen), kein GPU-Auslastungsprozent, kein Present/Swapchain/gesamter CPU-Frame. Keine Summe über verschachtelte Renderpasszeiten. |
| Netzwerk | ausschließlich `MetricsNetwork::set()` vom autorisierten lokalen Adapter | RTT ms, TX/RX KiB/s optional, angegebenes Messfenster. `Demonstration` wird immer sichtbar als SIMULATION gekennzeichnet. Keine Adressen, Tokens, Netzwerkzugriffe oder Telemetrie. |

GPU-Timestamp-Klammer folgt der in E154 bereits geprüften nativen `DiagnosticsRecorder`-Technik. Nur wenn die Render-Gerätefeatures TIMESTAMP_QUERY **und** TIMESTAMP_QUERY_INSIDE_ENCODERS vorhanden sind; keine CPU-Zeit anstelle echter GPU-Zeit. Ohne Plug-in, WGPU-Unterstützung oder frische GPU-Messung zeigt das Panel „nicht verfügbar“. CPU/RAM ohne Bevy-Sysinfo-Unterstützung (z. B. bestimmte dynamic-linking-Konfigurationen) bzw. nach drei Sekunden ohne Probe ebenfalls nicht verfügbar. GPU nach zwei Sekunden ohne Probe nicht verfügbar. Netzwerk bei `clear()`, ungültigen Werten oder Ablauf des Messfensters + Karenz nicht verfügbar.

Die gemeinsame `MetricsSnapshot`-Ressource enthält ausschließlich lokale numerische Werte (Option für fehlende Daten, `serde::Serialize`). Sie wird mit 4 Hz neu berechnet. `MetricsFrame` enthält die aktuelle echte Bildzeit und fortlaufende Sample-Sequenz; `MetricsSystems::Sample` ist der öffentliche SystemSet für Verbraucher, die eine vollständige zeitlich geordnete Probe benötigen. Das Plugin schreibt **keine** Dateien. `MetricsNetwork::set(sample, Time<Real>::elapsed_secs_f64())` und `clear()` bleiben beim Adapter. Der eigene Test kann mit `summarize(&raw_frame_ms)` ein frei gewähltes Messfenster auswerten. Sammlung bleibt absichtlich auch bei verborgenem Panel aktiv, damit A/B-Auswertung, E177/E179, E182 und freiwillige, explizit ausgewählte E187-Reports dieselbe Messbasis nutzen. GPU-Diagnostik kann vom Kernteam ganz weggelassen werden, wenn sie nicht benötigt wird. E187 muss die Snapshot-Felder filtern und separat bestätigen; keine automatische Übermittlung.

## Reproduzierbare Probe

Aus dem Repository-Root (neue leere Ausgabepfade, nicht bestehende Beweise überschreiben):

```powershell
cargo test --locked --offline --example studio_e172
cargo build --locked --offline --example studio_e172
# je Aufruf Szene / Anzeige / neuer Ordner / Pixelauflösung / Anzahl Messframes
target\debug\examples\studio_e172.exe base off C:\tmp\e172-base-off 1280x720 600
target\debug\examples\studio_e172.exe base on C:\tmp\e172-base-on 1280x720 600
```

Ebenso `forest`, `machines` und `2520x1080`. Benötigte Output-Elternordner müssen existieren. Fokus-/Umschaltzustand kann während interaktiver Einzelprobe über F3 geändert werden; für reproduzierbare Benchmarks während Run nicht umschalten. 120 Warmup-Frames nach **allen** bestätigten WorldInstanceReady-Events; keine Messung beim Asset-Laden. Automatische Bildschirmaufnahme am Ende erst **nach** der Messung. Kamera per festem Frameindex, fester Seed 172, gleiche Anzahl importierter Modelle, gleiches WGPU-Timestamp-Profil in beiden Fällen, VSync aus. Ruhige Basis mit originalen Versorgungs-GLBs, G-Klasse, Roboter und wenigen Kiefern; Waldüberflug mit 400 unveränderten E92-Kiefern (CC0 Quaternius, Herkunft im vorhandenen Nature-Manifest); Maschinenlast mit 110 originalen robot-/speicher-Instanzen und deterministisch bewegten visual-only Roboterwurzeln. Benchmark-Aufbau ist bewusst keine Gameplay-Simulation oder nachgestellte reale Netzlast; keine Save-/Host-Adapter. Ressourcen: bestehende Fonts mit beigefügten Lizenzen, bereits projektgeprüfte GLBs, vorhandene Ice-Textur. Keine neuen fremden Assets oder Libraries.

Die Vergleichsprobe nutzt reale CPU-, GPU- und RAM-Diagnostik; Netzwerkdaten sind bewusst als DEMONSTRATION markiert. `frames.csv` enthält rohe Frame-Deltas und lokale 4-Hz-Snapshotwerte; bei fehlenden Werten leer, keine 0-Substitution. `tools/studio/metrics/verify.py <Belegordner>` validiert Größen, unabhängige Perzentile, identische A/B-Spezifikation und vergleicht dieselben Messfenster. GPU-Snapshots werden pro Display-Refresh dedupliziert (also keine behaupteten unabhängigen GPU-Einzelframes). Machbarkeits-/Kostenvergleich des sichtbaren HUD bei konstantem Messaufwand; zusätzliche GPU-Profilkosten durch das optionale Instrument selbst sind nicht Gegenstand dieses A/B-Vergleichs.

## Übergabe

- E177/E179 können `MetricsFrame` und `summarize()` bei ihren Dauerläufen verwenden, getrennt von Partikelzahlen oder Trefferlogik.
- E182 verwendet `MetricsSettings.visible` und die zentrale Skalierung/Optionspersistenz. Keine eigene Konkurrenz-Hotkeybindung im Plug-in.
- E187 übernimmt ausdrücklich freigegebene Snapshotfelder; weder komplette Saves noch automatische Übertragung.
- E189/E190/E191: Registrierung in bestehendem Spiel durch das Kernteam; bei Spielkameras, HUD-Stacks, Input- und Netzadapter vollständig auf Kollisionen und Offline/Koop-Verhalten prüfen. Keine Registrierung in main.rs vorgenommen.

## Native Abnahme (R4, 27.12.2026)

- Feature-Ausgangsstand: `d9bbde3` (E155). Pinned Bevy 0.20.1. Unveränderliche R4-Binary SHA-256 `96b3f56b7b5ffe6e8aaa8d9c56e5c7de515ce9e3d89c66104216120a0746bf17`.
- Erfolgreicher nativer Build, **4/4 Tests grün**, einschließlich fehlender/ungültiger Netzwerkwerte, P50/P95/P99 und Sichtbarkeit Aus→An→Aus. [Testbeleg](proof/test-build.txt).
- Windows 11 / Ryzen 7 9800X3D / 61,6 GiB / RTX 5080, Vulkan / Treiber 617.14; VSync aus. [Hardware](proof/hardware-and-method.txt).
- Erster nativer R2-Versuch zeigte störende UTF-8-Trenner; korrigiert, Graph auf eine 60-FPS-Skala umgestellt, Wald- und Maschinenkameras nachgeführt. Die finalen R4-Bilder wurden tatsächlich gesehen: saubere Trennzeichen, hoher Textkontrast, keine abgeschnittenen Zeilen bei 720p und Ultrawide; ruhig positioniertes Panel, Bild darunter unverändert. Kein Ton ergänzt (reines Diagnosewerkzeug, keine akustische oder gameplayrelevante Aktion).
- 4 eigenständige Szenenprozesse, jeweils **Aus–An–An–Aus (ABBA)** in derselben App; 120 Frames Warmup je Block nach Umschalten, 600 gemessene Real-Frames je Block; insgesamt **9.600 reale Frames** und 16 echte Bevy-Screenshots. Identische Kamera und alle Weltpixel außerhalb des Panels zwischen sämtlichen Blöcken; das vollständig ausgeblendete vierte Bild ist pixelgenau identisch zum ersten. Bei jedem Pixelbild wurde das Ausgangs-PNG ausschließlich verlustfrei neu gespeichert; [Original- und Speicher-SHA](proof/native-image-hashes.json).

| Szene / Auflösung | GLB-Importe | Real P50 aus → an (ms) | Real P95 aus → an (ms) | GPU-Graph P50 aus → an (ms) | GPU-Graph P95 aus → an (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Basis 720p | 13 | 2,6194 → 2,5858 | 3,9100 → 3,9096 | 0,4874 → 0,5171 | 0,5087 → 0,5501 |
| Waldüberflug 720p | 400 | 2,3527 → 2,5675 | 3,2120 → 3,4397 | 0,6380 → 0,6700 | 0,6817 → 0,7009 |
| Maschinenlast 720p | 110 | 2,7702 → 2,7040 | 3,4999 → 3,2286 | 0,6149 → 0,6300 | 0,6326 → 0,6454 |
| Basis 2520×1080 | 13 | 2,2411 → 2,3786 | 2,7659 → **12,0818** | 0,5888 → 0,6075 | 0,5983 → 0,6602 |

Jeder Zustand hat 1.200 Real-Frames. GPU-P50 basiert auf 2.374 (Basis720), 2.374 (Wald), 2.385 (Maschinen) bzw. 2.382 (BasisUW) **unterschiedlichen tatsächlichen WGPU-Timestamp-Beobachtungen** pro Szenenpaar, jeweils nur bei neuem Diagnose-Zeitstempel. GPU-P50-Mehrzeit in allen vier Szenen: +0,0151 bis +0,0320 ms; beide zeitlich benachbarten ON-Blöcke liegen jeweils über ihrem OFF-Vergleich (vollständige Blockwerte im [Verifikationsbericht](proof/verification.json)). Der optionale Timer war in beiden A/B-Zuständen aktiv; gemessen wird der Kostenunterschied des sichtbaren Panels unter gleichem Messaufwand, nicht zusätzlicher Preis der gesamten Diagnostik.

**Wichtig: CPU-Kontext.** Ein ruhiges Fenster mit null Rust-Prozessen konnte nicht erzwungen werden, weil unabhängige lokale Builds normal weiterliefen. Ein Schutzlauf mit `-RequireNoRustBuilds` brach daher vor Spielstart ab. In R4 lagen vor/nach den vier Szenen tatsächlich 12/8, 8/8, 8/8 und 8/6 aktive Rust-Prozesse vor ([Rohprotokoll](proof/load-context.txt)). Die CPU-Mediane der UW-Blöcke waren 62,7% / **100%** / 54,5% / 55,9%; der Real-P95-Sprung fällt in diese wechselnde Last. Daher **keine isolierte, kausale CPU-/Wallclock-Kostenbehauptung und keine angebliche Verbesserung durch das Panel**. Die Wandzeitkurven sind reproduzierbare vergleichende Rohmessungen unter dokumentierter Nebenlast, während die direkten GPU-Rendergraph-Zeitstempel die klar messbaren kleinen Renderkosten separat belegen. Ruhige Referenzmessung kann mit dem Schutzschalter später wiederholt werden.

Reproduzieren, inklusive echter On/Off-Umschaltung derselben Instanz:

```powershell
# Neue Ausgabedestination wählen; für garantiert buildfreie Messung optional:
# -RequireNoRustBuilds (vor/nach jedem Prozess prüfen; kein Prozess wird beendet)
pwsh -File tools/studio/metrics/run.ps1 -Exe target/debug/examples/studio_e172.exe -OutDir C:/tmp/e172-audit -Interleaved -Frames 600
python tools/studio/metrics/verify_cycle.py C:/tmp/e172-audit
# Archivbelege nochmals unabhängig prüfen:
python tools/studio/metrics/verify_cycle.py docs/studio/e172/proof
```

[Basis an 720](proof/base-cycle-1280x720/block-02-on/capture.png) · [Basis aus 720](proof/base-cycle-1280x720/block-04-off/capture.png) · [Wald an 720](proof/forest-cycle-1280x720/block-03-on/capture.png) · [Maschinen an 720](proof/machines-cycle-1280x720/block-02-on/capture.png) · [Ultrawide an](proof/base-cycle-2520x1080/block-03-on/capture.png). Alle 16 `frames.csv`/Screens und Blockwerte im gleichen Verzeichnis. Keine Spielregistrierung oder aktive Telemetrie vorgenommen.
