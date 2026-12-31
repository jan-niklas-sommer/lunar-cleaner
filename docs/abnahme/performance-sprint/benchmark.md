# Performance-Sprint: reale Vergleichsmessung (PERF-BENCH-CORE)

**Quelle:** integrierter Spieltest `e5fc3eb2` (nicht alter Voxelmodus). Nutzer meldet schwere Ruckler; native Logs zeigen z. B. Chunk 353 mit 90.464 Vertices/497.097 Indices (165.699 Dreiecke), 3 Wiederholungen und ca. 4 s bis vollständiger Schneekontur; ca. 440.000 Schneekappen-Vertices. Diese Zahlen sind keine gemessenen Framezeiten. Der bisherige spielbare Build wurde mit explizitem `profile.dev.package.eisplanet.opt-level=0` erstellt. Ziel: gleiches schönes, opakes Schneebild, gleiche Szenen/Assets/Frost/Spielmechanik, wesentlich bessere Pacing-Werte. Zielgröße 60 FPS (16,67 ms pro Bild), kein behauptetes Ergebnis.

## Instrumentierung und Integration

Nur der zentrale Integrator ändert `examples/forest_planet_global_play.rs`, außerhalb dieser Reservierung:

```rust
#[path = "../tools/forest_perf/frame_probe.rs"]
mod forest_perf_probe;
// In run_native(), nach allen Installationen, vor app.run():
forest_perf_probe::install(&mut app);
```

- `FOREST_PERF_FRAMES=<neue CSV>` installiert einen optionalen, gepufferten Last-System-Recorder ohne zusätzliche Abhängigkeit. Er misst `Instant` tatsächlich von Last zu Last, auch wenn der E339-Proof mit fester **simulierter** 1/30-s-Zeit läuft. Das sind reale App-Update-Intervalle mit u. a. Pacing/Backpressure, **keine** GPU-Ausführungsdauer oder bestätigte Bildschirmpräsentation. Fenstergröße, Fokus, Present-Mode-Anforderung, `menu/loading/play/fatal` aus aktuellem Fieldbook/Sessionzustand; während normalem Spielen ohne Variable keine zusätzlichen Systeme. Dateierstellung `create_new`, niemals überschreiben. Letzter gepufferter Block kann bei Prozessabbruch fehlen; sauber schließen.
- `FOREST_PERF_RENDER=<neue CSV>` nur in **separatem** GPU/Renderer-Diagnoselauf. Aktiviert Bevy 0.20.1 `RenderDiagnosticsPlugin`, liest tatsächliche `render/.../elapsed_gpu` und `elapsed_cpu`-Messungen aus `DiagnosticsStore` nach Zeitstempel dedupliziert. Bevy nutzt tatsächliche Timestamp-Queries, soweit der gewählte RenderDevice sie unterstützt; im Log `FOREST_PERF_GPU timestamp_query=... inside_passes=... inside_encoders=...`. Kein erzwungenes Gerät/New Feature. Unterstützt laut mitgeliefertem Bevy-Quellcode GPU-Timestamps auf Vulkan und DX12, CPU auch auf anderen Plattformen; fehlende GPU-Werte sind fehlender Nachweis, **nicht 0 ms**. Eingebettete Spans nicht summieren, verspätete Readbacks können Frames überspringen, Read-frame ist nicht ursprünglicher GPU-Frame. `--render-spans` gibt Pro-Span-Statistik und expliziten Status `actual_timestamp_samples` bzw. `unavailable_or_unobserved_no_gpu_time`. Timestamp-Abfragen/Readback können das Pacing beeinflussen: niemals ungekennzeichnet mit nacktem A/B vergleichen.
- `FOREST_SNOW_PROFILE=1`: vorhandener `E343_SNOW_STAGE`-Profiler misst Selection/Build/Publication/Permit CPU-Scope in µs pro zugelassenem Render-Job. `publication_cpu_us` ist CPU-Übergabe, keine GPU-Zeit. Separat aktivieren zur Ursachenanalyse. Logs der E339-Probe enthalten nur alle 150 Frames eine einzelne Wandzeit: ungeeignet für p95/p99/1%-Low.
- `capture_windows.ps1`: tatsächlicher Windows-PID, CPU-Auslastung normiert auf den Rechner + Core-Äquivalente (z. B. 1.0 = ein voller Logikkern), Working/Private MiB. `nvidia-smi` (auf diesem PC verfügbar) liest **gesamten Adapter**, kein Spielprozess-GPU-Messwert. Mit `-IncludeWddm` optional dedizierte/geteilte Prozess-VRAM und maximaler GPU-Engine-Anteil per passendem PID-CIM-Counter. Nicht verfügbar/abgelehnt: leer, nicht Null. WDDM-Engine-Auslastungen sind keine summierbare Prozentzahl. Kein Start/Stop fremder Prozesse. Fremde GPU-Last vermerken; vergleichbare Messung möglichst mit gleicher ruhiger Umgebung statt Forza im A und ohne Forza im B. Kein Schließen fremder Spiele durch Collector.
- Optional vorhandene PresentMon-CSV (nicht auf aktuellem PATH festgestellt): `--presentmon <csv> --pid <pid> [--swapchain <address>]`. Kein Download/Installation. Import nur eine PID/eine Swapchain; `MsBetweenPresents` ist Submit-/Present-Cadence, `MsBetweenDisplayChange` nur gemeldete Display-Änderungen. `CPUFrameTime`, `GPUTime`, `GPUBusy` nur aus tatsächlich vorhandenen Spalten, keine FPS-Ableitung aus einzelnen GPU-Spans. Vor Export die identische Play-Region isolieren und keine Menüs/zweite Swapchain vermischen.

## Reproduzierbare zentrale Abnahme

1. Pinne exakte Quellen, Settings, Asset-Kit einschließlich unverändertem `forest/asset-manifest.json`, Seed/Planetgröße, Slot und Route. Hashes der EXE und des Asset-Manifests mit `analyze.py` erfassen; bei abweichenden Assets separat dokumentieren (nicht reiner Performance-Vergleich). Vorher/Nachher dieselbe Szene, Kamera, Blickrichtung, Render-Backend, Treiber, Schatten, Grafikstufe, Wetter, VFX, MSAA, Auflösung, FPS-Limiter/Vsync, Spiel- und Geldprofil. Keine niedrigere Qualität als versteckte Optimierung. Auflösung in Pixeln tatsächlich aus CSV prüfen. Erst ein nackter Lauf ohne Snow-/GPU-Telemetrie; dann separater Ursachenlauf mit Telemetrie für alle Kandidaten gleich. Kein Shipping-Profil, kein Fat-LTO, keine globale `codegen-units=1` Änderung. Bestehender gemeinsamer Buildcache und sequenzielles Builden.
2. **A0**: exakt gleiche Quelle + Hook mit ursprünglichem `opt-level=0`; bereits vorhandene EXE ohne Hook liefert keine native Frametime-CSV. **A1**: exakt diese Quelle + Hook mit normalem Dev-Optimierungsgrad (`profile.dev` 1; unveränderte Dependencies, 3). Optional A2 mit gezieltem Spielcrate opt-level=2, wenn ausreichend Speicher. **B**: neue optimierte Quellkandidaten mit *derselben* Compilerkonfiguration wie A1 bzw. A2, nie Profile als Codeoptimierung verkaufen. Erlaubte normale iterative `--release`-Messung nur mit identisch gebautem A/B; nicht mit Shipping verwechseln. Native Build/Start und tatsächlichen Exit-Code dokumentieren. Mit geringem Speicher pro Lauf nur kleine CSV/Logs erzeugen, alte private Belege/Spielstände nie löschen.

```powershell
$env:CARGO_TARGET_DIR='E:\lunar-cleaner-cache\target-run'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_PROFILE_TEST_DEBUG='0'
# ROOT kontrolliert, dass kein Nutzer-Spiel die EXE lädt; jeweils stabilen Stand pinnen.
cargo build --locked --offline -j 1 --config profile.dev.package.eisplanet.opt-level=0 --example forest_planet_global_play
# A1/B: genau derselbe Befehl ohne das --config-Override (dev opt-level=1).
```

3. **Isolierter frischer Slot** pro Lauf unter existierendem Windows-Home-Verzeichnis; kein Benutzer-Spiel oder Save öffnen oder überschreiben. `FOREST_*` aus Testprozessumgebung auf explizit erlaubte Werte beschränken (keine geerbten Sandbox/Warm/Netz/Resume/Slot/Settings). Root nutzt vorhandene verifizierte stage, beispielsweise `assets-e5fc3eb2-alw`. Beispiel Repro-Autoproof `FOREST_LIFE_PROOF_HOME=1` ist echte kalte Welt mit realem Wärme-Input; **kein** `FOREST_LIFE_PROOF_WARM`, kein historischer `FOREST_GLOBAL_GAMEPLAY_PROOF` (anderer Pfad). Diese Proof-Route hat feste 1280×720 und AutoNoVsync-Anforderung, kann aber die tatsächliche Lifecycle-Abnahme weiter verfehlen und blendet Fieldbook UI aus. Nicht als vollständige Produkt-Probe etikettieren. Für Stationary/Turn/Warmth gesonderte echte Solo-Route mit gleicher Eingabe-/Kamera-Choreografie bzw. menschliche Route mit exakt protokolliertem Ablauf. Warmup erst nach echter Szene, nicht Startup/UI-Ladezeit als normale FPS vermischen. Startup getrennt messen. Achtung `FOREST_FIELDBOOK_COMPACT_SOLO=1` vs HD sind verschiedene Produktpfade, nie vermischen.

```powershell
# Root setzt $exe, $stage, $out (neuer existierender Ordner), $slotdir (neuer Home-Unterordner).
$env:FOREST_ASSET_ROOT=$stage
$env:FOREST_FIELDBOOK='1'; $env:FOREST_FIELDBOOK_COMPACT_SOLO='1'; $env:FOREST_WEATHER='1'
$env:FOREST_BOOK_COMPACT_SOLO_SLOT=Join-Path $slotdir 'new.forest-globe-compact-checkpoint'
$env:FOREST_BOOK_DISPLAY_FILE=Join-Path $slotdir 'display.forest-display'
$env:FOREST_BOOK_CONTROLS_FILE=Join-Path $slotdir 'controls.forest-controls'
$env:FOREST_BOOK_AUDIO_FILE=Join-Path $slotdir 'audio.forest-audio'
$env:FOREST_BOOK_LANGUAGE_FILE=Join-Path $slotdir 'language.forest-language'
$env:FOREST_PERF_FRAMES=Join-Path $out 'frames.csv'
# Optional reine deterministische E339-Repro:
$env:FOREST_LIFE_PROOF=Join-Path $out 'proof'; $env:FOREST_LIFE_PROOF_HOME='1'
# Optional SEPARATER Diagnoselauf:
# $env:FOREST_PERF_RENDER=Join-Path $out 'render.csv'; $env:FOREST_SNOW_PROFILE='1'
# Root startet sichtbaren, eigenen Prozess mit nativer Logumleitung.
$p=Start-Process -FilePath $exe -PassThru -RedirectStandardOutput (Join-Path $out 'game-out.log') -RedirectStandardError (Join-Path $out 'game-err.log')
# Zweite PS-Session: reine Beobachtung des exakt eigenen PIDs (umbenannte EXE daher -ExpectedExe).
& tools/forest_perf/capture_windows.ps1 -GamePid $p.Id -ExpectedExe $exe -Out (Join-Path $out 'system.csv') -Seconds 180 -Every 2
```

4. Pro Konfiguration mindestens drei gleichartige Läufe nach Asset-Warmup; 20+ echte Sekunden, ideal >=1000 Play-Intervalle pro Szene, 5 s pro zusammenhängender Play-Region als Warmup (nicht nach einem langen Frame erneut willkürlich auslassen). Szenen getrennt: stiller Blick Wald/Hütte, dieselbe 360°-Drehung (sichtbare vs unsichtbare Vegetation und Fragment-Seams), derselbe Spaziergang (Streaming-Spitzen), kleiner Atem-Puls und exakt gleiche größere kontinuierliche Wärmespur (Schneekontur), später Flugbetrieb/Automatisierung/Koop mit identischer Last. Wenn Auto-Proof an unerreichtem Ziel abbricht, nur tatsächlich durchlaufene Phase vergleichen; kein fiktiver „alles aufgetaut“-Pass. Keine schweren GPU-Parallel-Läufe. GPU-Diagnose separat. Visuell echte Vorher/Nachher Bilder derselben Szene und gleichem kanonischem Frostzustand; keine Gaps, verminderten Schneeränder, verschwindenden Bäume, LOD-Pops, falsche Schmelze, geänderten Verbrauch/Ertrag. Speicherdaten und Render-Phase/Netz bleiben unverändert.
5. Auswertung pro gleicher Region/Route und Commit, nicht über beliebige Spielphasen hinweg; `--start-seconds/--end-seconds` verwendet native monotone Zeit seit Probe-Install und verwirft angeschnittene Randintervalle. `--allow-unfocused` nur bewusst für gleichartige automatisierte Diagnosen, nicht default für Produkt-FPS.

```powershell
python -B tools/forest_perf/analyze.py --frames "$out\frames.csv" `
 --native-log "$out\game-err.log" --telemetry "$out\system.csv" `
 --exe $exe --asset-manifest "$stage\forest\asset-manifest.json" `
 --commit (git rev-parse HEAD) --profile 'dev-opt1' --scenario 'E339 cold home route' `
 --settings 'Compact standard, 1280x720, present=AutoNoVsync, same seed, real snow/wind, no warm' `
 --width 1280 --height 720 --warmup-seconds 5 --output "$out\metrics.json"
# Diagnoselauf zusätzlich --render-spans "$out\render.csv".
```

`fps_mean = 1000/mean(frame_ms)` (Durchsatz über gemessene reale Zeit), `1%-Low = 1000/mean(slowest ceil(1%*N) frame_ms)`; p50/p95/p99 nearest-rank in ms, Maximum und counts jenseits 16,67/33,33/50/100/250 ms. **Nie** arithmetischen Mittelwert individueller FPS verwenden. Keine Ausreißer wegwerfen. Parser trennt Fokus, Auflösung, Present-Anforderung, Ladephase und Stichprobenlücken; verweigert heterogene Play-Settings statt zu mischen. Weniger als 1000 Frames oder 20 s ergibt nur `short_diagnostic_only`. Globales GPU-/VRAM-Sampling ist getrennt von tatsächlichen Bildzeiten; nur gleiches Messfenster interpretieren. p95/p99 und 1%-Low gehören neben durchschnittliche FPS in Ergebnisvergleich; konkrete 60-FPS-Zielgröße: 16,67 ms. Kein rein numerisches PASS ohne Sichtprüfung/Gleichheit kanonischer Fläche, Fortschritt, Assets, Einstellungen und Verhalten. Keine Freigabe bei Stalls oder Fehlern.

## Prüfstand dieses Pakets

11 echte lokale Python-Unit-Tests für Kennzahlen inkl. Stalls, Zeitfensterübergänge, unvollständiges Play, gemischte Fensterzustände, ungültige Zeilen, fehlende GPU-Werte, native E343-Stage-Parser, unterschiedliche Swapchains, echte GPU-Span-Präsenz vs fehlende Messung. `rustfmt --check --edition 2024 tools/forest_perf/frame_probe.rs` und PowerShell AST-Parser grün. Local cached Bevy 0.20.1 source verified: `RenderDiagnosticsPlugin`, `DiagnosticsStore`, `DiagnosticMeasurement.time`, `RenderDevice.features` and `WgpuFeatures::TIMESTAMP_QUERY` are real APIs. Keine zusätzlichen Dependencies. Kein Cargo/native/GPU von diesem Agenten per Auftrag; zentrale Typ-/Laufprüfung und Messwerte offen. Tests verwenden synthetische Parserfixtures ausschließlich als Unit-Testeingaben, niemals als Produkt-Leistungsnachweis.
