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

## Tatsächlicher A0-Diagnoselauf (31.12.2026, 18:54–18:56 MEZ)

Nur Lesergebnisse; kein neuer Build und kein weiterer Lauf durch den Benchmark-Agenten. Exakter Belegordner des Hauptagenten: `E:\lunar-cleaner-playtests\E339-core-takeover-20261230\perf-baseline-opt0-29faa067-20261231-185422784` mit `metrics.json`, `frames.csv`, `telemetry.csv`, `other-gpu-workload.txt`, `game-out.log`, `game-err.log` und `1-gefroren.png`. Commit `29faa067`, `dev-eisplanet-opt0`, EXE SHA256 `421fe44d3f8e5dc5595b05ce82526dc75706ca598ff8cfc78d3014cb1aae1810`, Asset-Manifest SHA256 `d3584468fd88c80b7b04d31a34e5251cf666ef9c6c9fdd645c948744fd4f4169`. Tatsächlicher Renderer Vulkan, RTX 2070 SUPER, Treiber 610.88, Ryzen 9 3900X/24 Logikkerne, 31,9 GiB RAM. Native Window-Readback war `1280x720`, `focused=true`, `AutoNoVsync` während aller behaltenen Intervalle (obwohl Analyzer in diesem Proof ausdrücklich `--allow-unfocused` zuließ). Das ist Present-Mode-Anforderung, keine bestätigte Scanout-Frequenz.

**A0 ist eine belastbare Kurzdiagnose, keine Hardware-isolierte Produkt-Freigabe.** `other-gpu-workload.txt` belegt zur Aufnahmestartzeit Forza Horizon 6, PID 36228. Während der Aufnahme globale GPU-Nutzung bis 96%; Prozess-GPU/Vram und tatsächliche GPU-Zeit sind nicht erfasst. Kein GPU-Timestamp-/PresentMon-CSV in diesem Lauf. Daher niemals App-Cadence als bestätigte tatsächliche displayed FPS und niemals Adapter-Auslastung/VRAM als Eigenverbrauch von Eisplanet bezeichnen.

### Beobachtete Wandzeit, exakt ohne Ausreißerfilter

`frames.csv` enthält 944 Zeilen; erste echte Spiel-Zeile 70 bei 16,272 s seit Proben-Start. 68 Menü/Lade-/sonstige Zeilen, 1 Phasenwechsel und 38 Warmup-Zeilen ausgeschlossen. 837 Intervalle (Frames 109–945), Startgrenze 21,3265576 s und Ende 89,3628944 s, 68,036337 tatsächliche Sekunden; alle >50 ms. 72 >100 ms (8,60%), 5 >250 ms (0,60%). Die Wanduhr zwischen Probe-Frames enthält Scheduling, Pacing/Backpressure und Render-Pipeline, nicht bloß ECS-Update. Da N<1000: `short_diagnostic_only` auch bei 68 s Laufzeit. E330/E339 nicht vollständig abgenommen.

| Tatsächlich gemessener Abschnitt | N | Sekunden | App-FPS (Mittel) | 1%-Low | p50 ms | p95 ms | p99 ms | max ms | >100 / >250 ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Gesamte gültige Play-Region, 109–945 | 837 | 68,036 | 12,30 | 2,37 | 73,394 | 116,946 | 158,831 | 691,817 | 72 / 5 |
| Vor Wärme, 109–719 | 611 | 50,006 | 12,22 | 2,61 | 74,562 | 116,304 | 158,831 | 691,817 | 50 / 3 |
| Wärme-Phase, 720–945 | 226 | 18,031 | 12,53 | 2,37 | 70,926 | 117,090 | 146,699 | 634,620 | 22 / 2 |
| Festes frühes Vergleichsfenster 150–600 | 451 | 36,810 | 12,25 | 2,11 | 73,498 | 115,765 | 161,265 | 691,817 | 37 / 3 |
| Erste 180 Wärme-Frames 720–899 | 180 | 14,550 | 12,37 | 1,79 | 69,973 | 117,269 | 485,569 | 634,620 | 20 / 2 |

Die letzten beiden Zeilen sind vorab definierte **kurze** Diagnosefenster für den schnelleren Kandidaten, keine Mindestzahl-Freigabe. Die längere Wärme-Phase besitzt mehr Samples; ihr p99 kann daher kleiner sein als im kürzeren frühen Wärme-Fenster, obwohl die zwei großen Ausreißer identisch enthalten sind. 16,67 ms Zielbudget wird in keinem gültigen A0-Intervall erreicht.

### Echte Schmelz-Ereignisse und Spike-Korrelation

`game-out.log` meldet `E330_REAL step 1 frame=720` nach tatsächlichem Weg zur Wohnstelle, seed=42, Place=353, Slot=4. Normaler Solo-Spielstand `sandbox=false`; Tool `atem`, index=0, im Besitz des Spielers, unterstützte Kontaktfläche, 0,01 m²/s Katalogfläche, 1 s Cadence, 0,5 m nominale Reichweite. Zwei autoritative Samples:

- FrostCell PosX x230590/y83909, Frost `255→0`; echte bestätigte Fläche `0,009975215476290164 m²`, Source Sequence 1.
- FrostCell PosX x230547/y83916, Frost `255→0`; zusätzliche `0,009975413203963177 m²`, kumuliert `0,01995062868025334 m²`, Source Sequence 2. Die Probe behält als nächstes x230568/y83882, Frost weiterhin 255. Survey 17→15 gefrorene Punkte, kein zurückgekehrter Bewohner, kein voller E330/E339-Gate.

| Frame-/Stream-Tick-ID | Last-to-Last Gap | E343 Snow CPU whole/build | Native UTC-Logzeit | Gleiches Chunk353-Contour-Ergebnis |
|---|---:|---:|---|---|
| 754 | **485,569 ms** | 333,975 / **333,117 ms** | 17:55:51.852110Z | complete=true, 4/4 exact, 9.816 Vertices, 51.096 Indices, 17.032 Dreiecke |
| 784 | **634,620 ms** | 489,054 / **488,325 ms** | 17:55:55.326969Z | complete=true, 4/4 exact, 12.582 Vertices, 67.422 Indices, 22.474 Dreiecke |

Frame/Tick stimmen exakt in beiden unabhängigen Dateien. `elapsed_ns` der entsprechenden Last-Zeilen beträgt 74,4977624 / 77,9682607 s; UTC-Log minus native Probezeit ergibt zweimal einen näherungsweisen Offset 17:54:37.354/37.359Z (4,36 ms Abstand). Damit ist die Zeitkorrelation bis auf den unbekannten Log-zu-Last Abstand konsistent. Snow-Build-Scopes belegen reale synchrone CPU-Arbeit in derselben Größenordnung (~69% bzw. ~77% der beiden Frameintervalle); nicht zusätzliche GPU-Zeit herausrechnen oder vollständige Ursachenaufteilung daraus ableiten. Schon zwei echte Atem-Impulse ~0,02 m² führen also zu signifikanten Kontur-Neubaukosten.

**Nicht nur Schnee:** Die drei größten validen Stalls passieren *vor* dem ersten Wärme-Marker, Frames 278 (668,316 ms, approximativ UTC 17:55:12.177Z), 317 (677,269 ms, ~17:55:15.957Z) und 408 (691,817 ms, ~17:55:24.454Z). Keine zugelassene `paired_prepare`-Arbeit mit derselben Tick-ID im vorhandenen E343-Profil; die nächsten protokollierten Jobs sind z. B. Ticks 320–322 (whole 1,445/4,291/2,571 ms) und 409 (1,590 ms). Der Logger erfasst jeden admitted Job sowie idle/teure Auswahl nach Vertrag; das Fehlen dieser Stage ist **kein Beweis** für eine bestimmte GPU-, Streaming-, Asset- oder OS-Ursache, aber eine Zuweisung aller Spitzen an Schmelzgeometrie wäre falsch. Für weitere Ursachen native CPU-/GPU-Spans, Residency/Visibility und Windows-Telemetrie messen.

Über den gesamten Lauf `paired_prepare`: 110 zugelassene Arbeitsframes/242 Versuche, 6 weitere protokollierte No-attempt Frames; whole p50 5,381 ms, p95 9,648 ms, maximal 489,054 ms. Build p50 4,125 ms, p95 8,374 ms, max 488,325 ms; Selection 0,983/1,461/1,914 ms; CPU-Publication 0,064/0,122/0,156 ms; Permit 0,065/0,114/0,155 ms (je p50/p95/Max). Summe aller admitted whole-Scopes 1,440211 s, Build-Scopes 1,317079 s, über die vorhandenen Logintervalle inklusive Start/Ende (nicht exakt gleich wie die gültige Play-Region, keine Umsatz-/Utilization-Prozentbasis). `paired_adopt` 7 protokollierte idle Frames, 0 admitted. Diese Scope-Stats zeigen gleichzeitig den hohen Ausreißer und den vergleichsweise kleinen typischen CPU-Anteil; sie erklären nicht die durchgehend niedrige App-Cadence.

### Windows-Telemetrie richtig eingeordnet

50 Samples im gesamten Collector, davon 49 CPU-Deltas (Start/Loading enthalten). Process CPU p50/p95/max 6,626/10,197/20,286 % der 24 Logikkerne = 1,590/2,447/4,869 Core-Äquivalente. Private MiB 2.031,527/2.056,477/2.071,648; Working Set MiB 1.297,742/1.324,215/1.337,918. Adapter global 89/96/96% GPU, VRAM 7.043/7.109/7.162 MiB bei 8.192 MiB (p50/p95/max). Kein Prozess-GPU-Counter, keine externe OS-Present-Zeit.

Eine ungefähre Überlagerung mit dem aus beiden exakten Tick-IDs abgeleiteten UTC-Offset (17:54:37.358Z) ergibt 33 System-Samples innerhalb der gültigen Play-Region: Process CPU p50 6,969% (1,673 Kerne), max 9,861% (2,367 Kerne); Ressourcen werden nicht gleichmäßig über alle Kerne verteilt, CPU-Gesamtzahl kann Main-thread-Limit verdecken. Global GPU p50 86%, max 96%, global VRAM p50 7.045 MiB, max 7.162 MiB. Bei den etwa 25 Samples vor Wärme global GPU p50 91%, bei den etwa 8 Wärme-Samples global GPU p50 82%. Beide enthalten die fremde GPU-Last; 2-s-Aggregation kann einzelne Frame-Spitzen nicht lokalisieren. **Nicht** als Feststellung „GPU von Eisplanet ausgelastet“ verwenden.

## Kandidatenvergleich zu A0 (offen, opt2-Kandidat 98d2e79e wird zentral gebaut)

1. Nächsten Lauf exakt pinnen (EXE/Asset-Hash und Source-SHA) und gleiche Grundszene, echte Wärme, gleiche Sicht-/Graphics-/Window-Einstellungen verwenden. Unveränderte Renderer-Optionen für das Haupt-A/B; `FOREST_PERF_OCCLUSION` bei A0 und regulärem Kandidaten nicht gesetzt. Wenn andere Code-Pakete zwischen 29faa067 und 98d2e79e enthalten sind, „kombinierter Kandidat dev-opt2“ statt „reine Compilerverbesserung“ berichten. Ein echter compiler-only Vergleich verlangt denselben Quellumfang + denselben Probe-Hook. Opt2 vs A0 enthält sonst mehrere Einflussgrößen. Für beide nur gleichartige Auswertung mit/ohne Profiler: A0 hatte `FOREST_SNOW_PROFILE=1`, keinen GPU-Span-Recorder; also zunächst gleiche Scope-Instrumentierung für Vergleich. Uninstrumentiertes Pacing als eigener kontrollierter Durchlauf beider Konfigurationen.
2. Forza-Workload bei beiden Läufen erfassen (PID/andere GPU-Last, Adapterglobalwerte und Uhrzeit). Wenn A0 mit Forza und B ohne Forza läuft, sind absolute Zahlen wichtig, aber keine belastbare isolierte Verbesserung. Wenn beide mit Forza laufen, kann konkurrierende Arbeit trotzdem unterschiedlich sein. Nach kontrollierter Ruhe nochmal dieselbe Szene beidseitig messen; nicht fremdes Spiel zwangsweise schließen. Keine native GPU-Parallel-Läufe.
3. **Arbeit statt bloß gleiche wall time matchen:** A0-Proof verwendet feste 1/30 s Simulationszeit und hängt an Phase und tatsächlichen Kontakten. Schneller Kandidat läuft bei gleich langer Wanduhr weiter, also wäre „erste 68 s“ allein nicht gleiches Arbeitspensum. Erst prüfen, dass Proof-Frame und Stream-Tick im Kandidaten weiterhin zusammenfallen (z. B. E343 Stage + Frame-CSV); gleiche frische Spielwelt/Seed/Positionsroute, tatsächliches Wärme-Marker `E330_REAL step 1 frame=...`, die beiden Ziel-Cells und Source Sequence/Area vergleichen. Für Vor-Wärme-Fenster 150–600 nur verwenden, solange reale Route/Phasen deckungsgleich und Warmup abgeschlossen sind. Wärme-Fenster M..M+179, M ist tatsächlicher Wärme-Marker im jeweiligen Lauf, nicht blind Frame720; falls Kandidat Zielwahl/Source Sequence/Frostkontakt anders sind, Unterschied dokumentieren und keine gleiche Arbeitslast behaupten. Kandidaten- und Baseline-Logs mit 2 gleichen bestätigten Pulse-Ereignissen und korrespondierenden `E247_CONTOUR_CANDIDATE`/`E343_SNOW_STAGE` Paaren als separate Messung pro Commit dokumentieren; danach echte native Sichtproben identischer Canonical-Frostzustand. Optional feste wall-time-Fenster nur für gleiche statische Kamera/Szene/Last (keine dynamisch fortschreitende Probe). Längere End-to-End-Zahl zusätzlich zeigen, aber nicht mit gleichartigem Match verwechseln.
4. Berechne aus unverändertem CSV die monotone Zeitgrenze für einen ausgewählten *inklusiven* Framebereich F..L: `start=(elapsed_ns[F]-app_gap_ns[F])/1e9`, `end=elapsed_ns[L]/1e9`; `analyze.py --start-seconds start --end-seconds end`, Rundungsepsilon maximal 1 ns an äußeren Grenzen bei Bedarf, damit gesamte Grenzintervalle enthalten sind. Warmup bleibt 5 s; verwende Bereiche vollständig danach. Prüfe, dass N tatsächlich L-F+1 und Fenster-/Focus-/Present-Status übereinstimmen, andernfalls tatsächliche Abweichung berichten. `--native-log`, `--telemetry`, `--render-spans` sind bei Frame-Zeitfilter **nicht automatisch zeitgefiltert**; ihre Messfenster separat aus rohen Ticks/UTC/monotonen Zeiten bestimmen, wie oben, keine scheinbar synchronen Stats allein aus Gesamtdateien. Ergebnisse mean app FPS, 1%-Low, p50/95/99/max, >16,67/33,33/50/100/250 ms, reale N/Sekunden je Fenster; relative Änderung nur bei vergleichbarer Szene und Last. Keine neue Prozentzahl aus uneinheitlicher Samplezahl oder gefiltertem Tail extrapolieren. Dokumentiere auch fehlgeschlagene Läufe/Startup/Frost- und Sichtfehler.
5. **Experiment getrennt:** Root-Modul `FOREST_PERF_OCCLUSION=depth|occlusion` opt-in erst nach unverändertem Rendering-Referenzlauf derselben EXE. Drei explizit getrennte Profile `unset`, `depth`, `occlusion`, gleiche Szene, Kamerapfad/asset stage und tatsächliche Hardware. Nicht gleichzeitig Vsync, LOD, Schatten oder Wärmeauflösung ändern. Ein für GPU-Pässes getrenntes `FOREST_PERF_RENDER`-Profil mit realem `FOREST_PERF_GPU timestamp_query`-Feature und tatsächlichen `elapsed_gpu`-Spans anwenden (keine Summen verschachtelter Spans), ggf. zusätzliche Tiefenpass-Kosten gegeneinander messen. Wenn Feature fehlt, kein GPU-Nachweis. Hinter Kamera, hinter Hütte/Terrain, Drehung/Rückkehr, dynamischer Baum/Zapfen, Lod-Wechsel, Schatten und Frost-Geometrie gegen Baseline visuell vergleichen; keine blind aktivierte Occlusion-Variante als sicher kennzeichnen. Culling darf nur Darstellungskosten ändern, nicht Canonical Frost, Kontakte, Koop-Replikation oder NPC-Lifecycle. Kein opt-in Ergebnis ohne eigene sichtbare Probe/Frame-/GPU-Belege behaupten.

**Status dieser Ergänzung:** echte vorhandene A0-Belege quantitativ ausgewertet, zwei exakte Hauch-CPU-Spikes bestätigt, drei größere Lauf-Spikes ungeklärt, konkurrierende GPU-Last nachgewiesen. Kandidatenvergleich und GPU-Ursachen-/Culling-Abnahme noch nicht gemessen.


## E353: Chrome-Trace (CPU) – reproduzierbarer Diagnoselauf

**Status: Werkzeug und Ablauf vorbereitet, noch kein echter Trace aufgezeichnet.** Kein zusätzlicher nativer Build/GPU-Lauf in diesem Auftrag. Der installierte Quellbaum für Bevy **0.20.1** (`bevy/Cargo.toml`, `bevy_internal/Cargo.toml`, `bevy_log/src/lib.rs`) wurde tatsächlich lokal geprüft:

- `bevy/trace_chrome` enthält `trace`, `debug`, `bevy_internal/trace_chrome`; letzteres bindet `bevy_log/tracing-chrome`. `bevy/detailed_trace` aktiviert die feinere ECS-/Render-Instrumentierung, aber keinen GPU-Timestamp-Nachweis. Nicht in Default, Shipping, Release-Paket oder Spieler-EXE integrieren.
- `bevy_log::LogPlugin` auf Windows nutzt `ChromeLayerBuilder::new()`, **`TRACE_CHROME`** als expliziten Ausgabepfad und `.build()`; `FlushGuard` wird in der App-Resource aufbewahrt, muss daher am normalen Prozess-/App-Ende aufgeräumt werden. Der Name eines Spans kann `metadata.name(): FormattedFields` sein (z. B. `schedule: name=Update`), Eventname dagegen nur Metadata. Es wurde kein tatsächlicher `tracing-chrome`-Emitter-Source/Archiv im lokalen Cargo-Cache gefunden und kein `tracing-chrome` im aktuellen Cargo.lock; optionaler Dependency-Constraint ist `0.7.0`. Daher genaue Ausgabeform erst an echtem Trace prüfen. Der Standard-JSON-Analyzer akzeptiert sowohl synchrone `B/E` als auch komplette `X`-Spans, Array oder Objekt `traceEvents`.
- Tatsächlich mögliche Bevy-CPU-Spans aus `bevy_app/src/sub_app.rs`/`bevy_ecs/src/schedule/schedule.rs`: `update`, `main app`, `sub app` mit Name, `schedule` mit Label und `multithreaded executor`. `bevy_app` in `app.rs` umschließt den Runner, ist **kein einzelner Frame**. Erst die konkret aufgezeichneten Span-Namen/Thread-IDs prüfen; keines davon blind als Display-Frametimestamp interpretieren. Standard-LogLevel INFO, Filter wg. WGPU/Naga beibehalten; wenn Detailspans fehlen, erst gezielt `RUST_LOG=info,bevy_ecs=trace,bevy_render=trace,wgpu=error,naga=warn` auf dem identischen separaten Diagnoselauf probieren, nicht globale Trace-Flut. `LogPlugin::build_filter_layer` ergänzt Umgebungsdirektiven zu bestehenden Filtern.

### Aufzeichnung durch zentralen Build-Eigner

1. Exakten integrierten Commit, normale OPT2-EXE + SHA256 und Asset-Manifest einfrieren. Private neue Run-Ausgabe und denselben bekannten Solo-Spielpfad/Spielprofil, Seed, Größe, Auflösung, gleiche Kamera/Route/Snow-Wärmefolge verwenden; eigene neue/duplizierte Test-Slot-Instanz gemäß vorhandenem Save-Vertrag, keinen vorhandenen Spieler-Slot überschreiben. Bestehende Performance-Builds nicht überschreiben: den bereits gesicherten normalen OPT2-Kandidaten für saubere Vergleichsläufe behalten. Native-Trace-Build nur im eigenen freigegebenen Worktree, existierender gemeinsamer Buildcache, serialisiert; vor Build Cache-/Platzprüfung. Nicht pauschal neue Target-Kopie oder zusätzliche GPU-Runner anlegen.
2. Diagnostik-Command (PowerShell, **nicht ausgeführt**):

```powershell
# Im separaten, gepinnten Arbeitsbaum. E: bestehender gemeinsamer Cache.
$env:CARGO_TARGET_DIR = 'E:\lunar-cleaner-cache\target-run'
cargo build --example forest_planet_global_play --features bevy/trace_chrome --config profile.dev.package.eisplanet.opt-level=2
# Nur wenn der erste kurze Trace die ECS-/Render-Untergliederung nicht liefert:
cargo build --example forest_planet_global_play --features bevy/trace_chrome,bevy/detailed_trace --config profile.dev.package.eisplanet.opt-level=2
```

   Der erste Build kann wegen fehlendem optionalem `tracing-chrome`-Paket Dependency-Auflösung/Download und neue `Cargo.lock`-Einträge brauchen. `--locked --offline` ist daher aktuell **nicht** als funktionierend bestätigt. Zuständigen Eigner Freigabe/Verfügbarkeitsprüfung vornehmen lassen, Diagnose-Lock und die tatsächlich aufgelöste Version separat sichern und Diff prüfen; keine ungewollte Änderung/Upgrade der Bevy-Version, kein Manifest-/Shipping-Commit. Bei fehlender Verbindung/Platz abbrechen, nicht fremde Builds beeinflussen. `--example` baut den tatsächlichen nativen Entry; `--features dev` (Dynamic Linking) hier nicht hinzufügen. Die erzeugte Diagnose-EXE nach Build als separate Kopie/Artefakt mit Hash kennzeichnen, normale OPT2-EXE nicht aus dem Trace-Target nachträglich als Referenz behandeln.
3. Mit denselben bereits überprüften nativen Solo-Candidate-Flags wie der normale OPT2-Lauf starten. In einem **separaten Child-Prozess** (Launcher entfernt geerbte FOREST_-Werte; Trace-Werte erst in dessen finaler Environment setzen) vor `Start-Process` bzw. direktem Aufruf:

```powershell
# $run ist ein neuer vorhandener Ausgabeordner, $exe die Diagnose-EXE.
$trace = Join-Path $run 'chrome-cpu.json'
$frames = Join-Path $run 'frames.csv'
if ((Test-Path -LiteralPath $trace) -or (Test-Path -LiteralPath $frames)) { throw 'new run paths required' }
$env:TRACE_CHROME = $trace
$env:FOREST_PERF_FRAMES = $frames
$env:FOREST_SNOW_PROFILE = '1'
# Erste Stichprobe mit Standard-Logfilter, keine GPU-Queries gleichzeitig.
# Bestehende bestätigte Kandidatenflags/AssetRoot/privater Test-Slot wie im normalen A/B.
& $exe 1> (Join-Path $run 'game-out.log') 2> (Join-Path $run 'game-err.log')
```

   `TRACE_CHROME` bewusst neu wählen: Emitter überschreibt möglicherweise, erst Existenz prüfen. 5–10 s **reale Spielphase** nach Lade-/Menüphase, kurze feste Blickrichtung/Wärmefolge (je Gruppe getrennt), Stop über normales Spielende/Fenster-/Ingame-Exit, nicht Kill/Timeout/Taskkill. Nach Prozess-Ende JSON vollständig validieren und Größe prüfen; bei Abbruch/kaputtem JSON ist es kein valider Nachweis. Startup wird mitgetraced, deshalb bei mehreren langen Laden/Play-Phasen kurze erste Stichprobe und tatsächliche Datei-/Platzgrenze. `TRACE_CHROME` an sich deaktiviert das Instrument nicht: der Feature-Build hat immer Chrome-Layer, auch ohne env. Anschließend Diagnoseumgebung entfernen, normale OPT2-EXE für FPS-Regression weiterverwenden. Kein GPU-Timing aus diesen Chrome-CPU-Spans; bei Bedarf separater `FOREST_PERF_RENDER`-Lauf.
4. Zunächst Übersicht / exakte Threadnamen / Span-Namen / Bereich aus tatsächlich erzeugtem JSON prüfen. Trace-Uhr ist µs nach Emitter-Start (nicht Frameprobe-Installationszeit). Analyse (kein bestehendes Ergebnis vorausgesetzt):

```powershell
python -B tools/forest_perf/trace_analyze.py --trace "$run/chrome-cpu.json" --frames "$run/frames.csv" --native-log "$run/game-out.log" --exe $exe --asset-manifest $manifest --commit $commit --profile 'dev-opt2+bevy/trace_chrome' --scenario 'fixed solo route / cpu diagnostic' --output "$run/trace-analysis.json"
# Optional präzise Trace-µs-Grenzen, PID/TID und Name aus erstem Report:
# --start-us 20000000 --end-us 25000000 --frame-name 'update(?:: )?' --pid <actual> --tid <actual>
```

   Die Zeitgrenzen sind lediglich Syntaxbeispiele; nur reale Trace-Grenzen benutzen. Probenamen regex fullmatch; ein ausgewählter Prozess + Thread, keine überlappenden Frame-Marker. `--slowest-frame-count` 0..10, Default 5, zeigt jeweils separat attribuierte langsamste Fenster. `--max-mib` standardmäßig 128; bei Überschreitung kürzer aufzeichnen, nicht blind RAM verbrauchen. JSON-Ausgabe exklusiv neu, keine existierenden Reports überschreiben. Nicht rohe private Traces, Logtokens oder Benutzerdaten committen; nur Dokumentation, zusammengefasste echte unverfängliche Belege/Hashes in Repo.

### Interpretation und Korrelation

- Analyzer paarweise synchron `B/E` pro PID/TID (chronologisch, Fileorder bei gleicher Zeit), `X` Dauer; kaputte Paare/verlorene Enden/ungültige Events gezählt und nie geschätzt. Unvollständige JSON-Datei hart abgelehnt. `partial_spans_counted_no_recovery` (Exit2) ist Diagnose mit Lücken, keine Freigabe. Async-/Flow-/Counter-/Instant-Ereignisse sind keine synchronen CPU-Intervalle.
- Pro Thread/Span gibt es Anzahl, inklusiven und exklusiv eindeutig zugeordneten µs→ms-Anteil, p50/p95/p99 (Nearest Rank), max und Anzahl an Fensterrändern beschnittener Spans. Überlappungen werden pro Thread atomar aufgeteilt; eindeutiger innerster verschachtelter Span erhält Exclusive-Zeit, kreuzende/identische nicht eindeutig zuordenbare Intervalle gehen in `ambiguous_overlap_ms`. Thread-Union = zugeordnet + mehrdeutig; kein Eltern+Kind-Doppelzählen. Exklusivzeit bleibt instrumentierte Wandzeit (auch Warten/Blockieren/Descheduling), nicht Prozess-CPU-Zyklen. Summen über parallele Threads sind nicht Frame-Zeit, FPS, GPU-Arbeit oder Critical Path. Trace-Frame-Window ist vom Eigner bewusst gewählter Schedule-Span, kein tatsächlich dargestelltes Bild.
- Existierender `frames.csv`: `frame,elapsed_ns,app_gap_ns,phase,width,height,focused,present_mode`, eigener `FrameTrace.start=Instant::now()` beim Installieren und Last-to-Last-Intervalle. `E343_SNOW_STAGE` loggt lane/tick plus Selection/Build/Publication/Permit CPU-Zeiten; `E247_SNOW_ASYNC_RESULT` loggt ChunkId, Staged, Frontier, Current, Outcome, Snapshot/Worker/Wall-µs, Cache/Vertices/Indices/Refined. Wall = Submit-to-report (inkl. Scheduling/Queue); Worker ist tatsächliche CPU-Closure-Wandzeit; Ready+Current ist **noch keine** GPU-Sichtbarkeit. Analyzer zeigt vorhandene CSV/Snow-Scope-Statistik und Async-Gruppen current/staged/outcome gesondert, beide ohne automatisch behauptete Uhr-/Frame-Ausrichtung. Weder Snow-Tick noch Chunk-/Frontier-ID sind derselbe Frame-/Pulse-ID. Kein Herleiten durch Reihenfolge/Nähe allein.
- **Vorgeschlagener, noch NICHT instrumentierter gemeinsamer Marker-Vertrag:** monotone echte `pulse_id` im tatsächlichen Input-/Receipt-Pfad vergeben; `frame_id` ist exakt derselbe gemeinsame Probe-Zähler wie CSV, nicht `bevy::FrameCount` auf Verdacht. Die IDs unverändert an tatsächlich akzeptierte Schmelzoperation und Worker/Result weitergeben; für ein fanout mehrerer Jobs robuster zusätzlicher Job-ID-Link nötig (aktueller Analyzer verweigert doppelte Stages statt etwas zu erfinden). Kurze, tatsächlich betretene `forest_perf_pulse`-Spans an Input, Enqueue, WorkerBegin/End, gültiger Veröffentlichung, bestätigtem HUD-Update, tatsächlicher Tool-Sichtbarkeits-Zuweisung. Numeric args `pulse_id`, `frame_id`, `stage` oder Bevy-Name exakt `forest_perf_pulse: pulse_id=12 frame_id=34 stage="worker_begin"`. Stages `input`, `enqueue`, `worker_begin`, `worker_end`, `publish`, `hud`, `tool_visible`. Letzte zwei getrennte beobachtbare Reaktionen nach Publish, keine erdachte Reihenfolge zueinander, und Tool-Visibility-Marker ist CPU-seitige Render-Übergabe, nicht Bildschirmnachweis. Stage bei echter Aktion emitieren, nicht nachträglich simulieren. Inaktive/abgebrochene/mehrfach ausgeführte Ketten separat zählen. `trace_analyze.py` gruppiert gleiche PID+Pulse-ID, nur vollständige eindeutige monotone Ketten, weist fehlende/mehrfach vorhandene aus; mit **explizitem** `--shared-frame-ids --frames ...` dürfen die tatsächlichen Stage-Frame-IDs auf gleichlaufende CSV-Zeile gejoint werden. Ohne den neuen producerseitig garantierten Zähler keinen Flag verwenden, keine Zeitoffset-Automatik. `unavailable_no_explicit_pulse_markers` ist derzeit der erwartete ehrliche Zustand.

### Tatsächliche Werkzeugprüfung (synthetische Fixtures)

`python -B -m unittest discover -s tools/forest_perf -p 'test_*.py' -v`: **20/20 PASS** (11 vorherige Analyzer-Tests + 9 neue Trace-Tests, 0,096 s). Abgedeckt: echte Python-Verarbeitung künstlicher X/B/E-Intervalle, Verschachtelung/Parallelität, kreuzende/identische Überlappung, Clipping, kaputte/gepaarte Ereignisse, explizite Frame-Fenster und Perzentile, hypothetischer Pulse-/Frame-ID-Join und tatsächliches Async-Logformat anhand synthetischer Zeile, JSON-Abbruchverweigerung, kein Überschreiben und keine erfundene GPU-Zeit. Keine dieser Fixtures ist ein Spielprofil, kein FPS-/Frame-Gewinn und kein realer Chrome-Trace. E353 bleibt bis zur tatsächlichen nativen zeitlich gepinnten Aufzeichnung/Analyse und gezielten Ursachenbehebung offen.


### E353: tatsächlicher Frame-Marker und anschließbare Pulse-/Job-API

**Jetzt als Quellcode vorhanden:** `tools/forest_perf/frame_probe.rs` nutzt beim Diagnose-Child die zusätzliche explizite Umgebungsvariable `FOREST_PERF_TRACE_MARKERS=1` (alternativ `true`), **nur** wenn `FOREST_PERF_FRAMES` erfolgreich eine neue CSV geöffnet hat. Der normale Kandidat ohne Marker-Flag bekommt kein zusätzliches First-System/Spans/IDs/Allokationen, der gewöhnliche `frame`-Recorder ohne Marker flag prüft nur ein relaxed Atomic. Bei CSV-Schreibfehler wird Markerbetrieb beendet. Keine Änderung an Cargo, Spielzustand, Autorität oder Save.

- First-System setzt den gemeinsamen `CURRENT_FRAME` auf den tatsächlichen nächsten `FrameTrace.frame`. Last verwendet den bestehenden Recorder, genau dieselbe Frame-ID, `elapsed_ns` seit Install und `app_gap_ns`, `phase` aus dem echten Sessionzustand. `bevy::log::info_span!("forest_perf_frame",frame_id,elapsed_ns,app_gap_ns,phase).entered()` wird kurz betreten (Guard drop am Scope-Ende), damit die Chrome-Layer ihre realen Span-Felder mit ausgibt. Kein fiktives FrameCount-/GPU-Event. Erste CSV-Zeile fehlt absichtlich wie bisher (kein Vorintervall); windowlose/abgebrochene Zeilen können fehlen. Der asynchrone Worker liest bei einem Marker die zuletzt gestartete native Frame-ID; dies ist eine Zeitassoziation, nicht die Behauptung, er sei exklusiv innerhalb genau dieses ECS-Updates gelaufen. Falls ein Worker zwischen Last und nächstem First markiert, wird die vorige gestartete Frame-ID gelesen.
- `bevy_log-0.20.1/src/lib.rs` exportiert die tatsächlich verwendete `bevy::log::info_span!` Macro, Bevy ChromeLayer übernimmt Name + FormattedFields. Keine zusätzliche Dependency. Nur `TRACE_CHROME`-Diagnosebuild erzeugt die Datei; Marker-Spans im gewöhnlichen Build ohne diese Funktion sind kein Beleg.
- Für den **realen** Player-Input-/Receipt-/Async-Pfad (separater zentraler Integrator, nicht dieser Tool-Auftrag) stellt `forest_perf_probe` folgende bounded Copy-API bereit:

```rust
use crate::forest_perf_probe::{self,TracePulseId,TraceJob,TracePulseStage};
// Nur beim echten beobachteten, zur Receipt-Korrelation übernommenen Input:
let pulse:Option<TracePulseId> = forest_perf_probe::trace_input();
// Bei tatsächlich zugelassenem Submit, Frontier aus dem echten SnowJobKey:
let job:Option<TraceJob> = forest_perf_probe::trace_enqueue(pulse,key.frontier);
// Im tatsächlich startenden Worker vor dem realen CPU-Build:
forest_perf_probe::trace_pulse(pulse,TracePulseStage::WorkerBegin,job);
// Nach realem Worker-Ergebnis, unabhängig vom späteren Publish/Discard:
forest_perf_probe::trace_pulse(pulse,TracePulseStage::WorkerEnd,job);
// Nur nach tatsächlich erfolgreicher current/Ready-Publikation:
forest_perf_probe::trace_pulse(pulse,TracePulseStage::Publish,job);
// Am konkreten bestätigten HUD-/Tool-Update dieses Inputs/Receipts:
forest_perf_probe::trace_pulse(pulse,TracePulseStage::Hud,None);
forest_perf_probe::trace_pulse(pulse,TracePulseStage::ToolVisible,None);
```

   `trace_input` und `trace_enqueue` minten ausschließlich bei aktiviertem Markerbetrieb und aktueller Frame-ID monoton geprüfte Diagnose-IDs; Überlauf/fehlender Ursprung => None, nie künstlich eine Kette ergänzen. `TraceJob` enthält eine echte, pro Submit erzeugte Diagnose-Job-ID (ungleich 0) und das unverändert übergebene reale `SnowJobKey.frontier`; die Felder sind privat. `trace_pulse` kehrt bei deaktiviertem Flag sofort zurück, dann bei fehlender ID, ohne Heap oder Uhrablesung. Kein Aufbewahren historischer ID-Listen oder neue Requests, keine Zustands-/Authoritätsänderung. Der Integrator darf ausschließlich die vorhandene kausale Zuordnung vom Input/echten Wärme-Receipt zur konkreten Dirty-Chunk-Aufnahme weitertragen. **Kein** Rückschluss aus „zuletzt gedrückt“, bloßem Chunk, `current=true`, UI-Frame-Nähe oder einem anderen Receipt; unbekannte Kette ohne Pulse-ID belassen. Fanout/gebündelte mehrere Pulse benötigt exakten Mehrfachlink; derzeit bewusst keine falsche eindeutige Gesamt-Latenz.
- Konkrete bestehende zentrale Stellen (gepinnt `95a220d2`): `examples/forest_planet_global_play.rs::native_session_input` (heat_edge/heat_held, Controls-/Scene-Guards; die reine Eingabe ist noch kein angenommener Receipt). Den echten kausalen Input-/Receipt-Link durch die kontrollierte Submission/`dispatch_consumed_pulse`-Route und die tatsächlich dirty gewordene(n) Chunk-ID(s) behalten. Im selben Entry am `snow.async_snow.submit(key,snapshot,retry,move |retry|...)` nach echtem Zulassungs-Gate den realen Enqueue markieren; `examples/support/forest_snow_async.rs::SnowAsync::submit` nach `assert!(self.task.is_none()...)` und im tatsächlichen Worker-Closure unmittelbar vor/nach `catch_unwind(...work...)` WorkerBegin/End, die IDs im vorhandenen `SnowAsyncResult` transportieren. Im Entry `result.report(current)` und nach erfolgreichem Kandidatenpublizieren/Resident-Eintrag, **nicht** schon beim bloßen Poll/Report, Publish. Deferred/Stale/Error dürfen kein erfolgreicher Publish sein. `native_session_hud` oder die tatsächlich aktive Fieldbook-HUD-Route und Tool-FX-/Visibility-Präsentierer an ihrer realen bestätigten Zustandsänderung markieren. HUD/Tool-Reaktion kann vor dem teuren visuellen Schnee-Publish erfolgen; separat Input→HUD/Input→Tool messen, nicht künstlich HUD verzögern. ToolVisible ist CPU-seitige tatsächliche Übergabe, kein Präsentations-/GPU-Beweis.

**Schema tatsächlich aus neuen Spans:** `forest_perf_frame: frame_id=2 elapsed_ns=2000 app_gap_ns=1000 phase="play"`; `forest_perf_pulse: pulse_id=12 frame_id=34 stage="worker_begin" job_id=7 frontier=9 frontier_known=true`. Ungebunden (z. B. Input): `job_id=0 frontier=0 frontier_known=false`; echte Frontier 0 bleibt unterscheidbar. Analyzer unterstützt ebenfalls die gleichen typisierten `args`-Felder. Er prüft sämtliche exakten Frame-Anchorfelder gegen die CSV und genau einen PID, lehnt widersprüchliche, doppelte, prozessfremde oder fehlende Anker ab; `--shared-frame-ids` allein ist nicht mehr ausreichend, wenn kein tatsächlicher `forest_perf_frame`-Beleg vorliegt. Fehlende einzelne CSV-/Markerzeilen werden gezählt, nicht interpoliert. Pulse-ID + tatsächliche Job-ID und dieselbe Frontier sind für Enqueue/WorkerBegin/End/Publish zwingend; inkonsistente/mehrere Jobs sind keine vollständige Einzelkette. Vorhandene eindeutige Stage-Paare werden auch bei fehlenden übrigen Stages separat als Teilbeleg berichtet. Diagnose-Child: zusätzlich `$env:FOREST_PERF_TRACE_MARKERS='1'`; Analyse `--shared-frame-ids --frames ...` erst bei diesem tatsächlich aktivierten Markerpfad.

**Geprüft:** `rustfmt --edition 2024 --emit stdout --config skip_children=true tools/forest_perf/frame_probe.rs` Parse OK; isolierte metadata-only Rust-Typprüfung des tatsächlichen Markerblocks gegen gecachte echte Bevy ECS/log Rlibs (`rustc --edition 2024 --crate-type=lib --emit=metadata`, Bevy derive benötigt `CARGO_MANIFEST_DIR`) erfolgreich, temporäre Artefakte entfernt. Kein vollständiger Bevy-Spielbuild. `python -B -m unittest discover -s tools/forest_perf -p 'test_*.py' -v`: **22/22 PASS**, 0,067-0,074 s; zwei neue synthetische Tests prüfen exakte reale Markerfeld-Syntax, CSV-Clock-/PID-/Duplikat-Verweigerung, Job-/Frontier-Korrelation und unabhängige HUD-/Tool-Reaktion. Die Tests messen keine tatsächliche Latenz. Der Frame-Marker ist am existierenden installierten Probe-Hook integriert; echte Pulse-/Job-Callsites, Aufzeichnung, beobachtete Trace-Schema-Parität und native Abnahme verbleiben beim zentralen Integrator. E353 bleibt offen.

### E353 reproduzierbarer nativer Capture-Wrapper (8b9432e7)

`tools/forest_perf/capture_native.py` dient der lokalen tatsächlichen Diagnose, nicht dem Launch eines Spielerstands. Vor dem Start validiert er die erwartete volle EXE-SHA256, das gepinnte Stage-Manifest (einschließlich separat deklarierter Asset-Source-SHA) und jede referenzierte tatsächliche Datei mit Länge und SHA256. Kein Git-/Cargo-/GPU-Aufruf bei Preflight. Ein neuer Ausgabeordner kann auf E: liegen; der Wrapper legt einen separaten frischen privaten Checkpoint direkt im User-Home an (der native Save-Vertrag verlangt einen kanonischen Elternpfad im Home). Der Checkpoint bleibt privat, wird nie wiederverwendet/automatisch gelöscht. Geerbte FOREST_-, RESTSCANNER_-, WGPU_-, TRACE_CHROME- und RUST_LOG-Flags werden ausschließlich im Child entfernt. Expliziter direkter Compact Tool-only Solo, Legacy-Welt (kein ausgewähltes V2/HD/Paged/Extended/Guest/Split/Ticket), asynchrones echtes Schmelzen und Snow-Profiler. Kein Testbudget, bestehender Save, generiertes Proof-Wärme-Event oder Eingabe-Automatismus. Das gewählte Format misst die tatsächliche native Eingabe; die frühere E339-Life-Proof-Route kann diesen Input-Pulse-Pfad umgehen.

```powershell
# Beide EXE-Artefakte separat einfrieren, gleiche 8b9432e7-Quelle/OPT2-Settings.
# Commit, Hash, Stage-Quelle, Manifest-Pin aus dem realen Build/Stage-Protokoll,
# NICHT lediglich den gerade gefundenen EXE-Hash nachträglich als erwarteten Pin verwenden.
python -B tools/forest_perf/capture_native.py --mode normal --exe $baselineExe --exe-sha256 $baselinePin --commit $commit --assets $stage --asset-sha256 $stagePin --asset-source $stageSource --run-dir $baselineNewRun --scenario 'fixed direct solo, breath, same camera' --settings '1280x720 AutoNoVsync graphics ...' --preflight
# Erst nach Buildfreigabe denselben Aufruf ohne --preflight ausführen.
python -B tools/forest_perf/capture_native.py --mode diagnostic --exe $traceExe --exe-sha256 $tracePin --commit $commit --assets $stage --asset-sha256 $stagePin --asset-source $stageSource --run-dir $traceNewRun --scenario 'fixed direct solo, breath, same camera' --settings '1280x720 AutoNoVsync graphics ...'
# Optional zusätzliche gleiche Prozess-/Adapter-Telemetrie in beiden Läufen: --telemetry.
# Nur für bereits vorhandene Roh-CSV, ohne Artifact-/Capture-Nachweis:
python -B tools/forest_perf/capture_native.py raw --frames $existingFrames --output $newRawReport
```

Der zusätzliche Diagnosebuild ist nun als tatsächliches opt-in Cargo-Feature `perf-chrome-trace` vorgesehen (Lock- und Metadata-Beleg in E353.md); wenn der gepinnte Build diese Featureänderung noch nicht enthält, erst integrieren und **beide** Kandidaten aus dem identischen neuen Stand bauen. `TRACE_CHROME` und echte Frame-/Pulse-Marker werden ausschließlich beim Diagnose-Child gesetzt. Der Wrapper startet genau ein Spiel, optional den bestehenden PID-/EXE-gebundenen Windows-Telemetriecollector. Kein Force-Kill, kein automatisches Timeout; normale Fenster-/Spielschließung und Exit0 sind zwingend. Bei Überschreitung der 128-MiB-Tracegrenze fordert er normales Schließen und verweigert dieses übergroße Tracefile; keine harte Dateisystemquota. Standardfilter für die erste kurze Stichprobe. Während des Spiels identische Auflösung/Present Mode/Grafik einstellen, gleiche Blickrichtung und kurze 5–10s reale Wärmeaktion nach dem Laden; normale App schließen, damit FlushGuard den Trace beendet. Die Settings-Angabe ist eine Beschreibung, kein erzwungenes Display-Setting; Rohdaten enthalten wirklich beobachtete physische Dimension, Fokus und Present Mode. Für Vergleich nur passende Beobachtungen wählen. Der Capture-Status ist keine Gameplay-Abnahme.

`capture.json`, `game-out.log`, `game-err.log`, `frames.csv`, `raw-frames.json`, `metrics.json`, optional `telemetry.csv`, im Diagnosefall `chrome-cpu.json`/`trace-analysis.json`. Nur bei erfolgreichem Abschluss wird zusätzlich `capture-result.json` geschrieben. Der Wrapper verlangt eine echte Play-Phase, gültiges synchrones Trace-JSON, tatsächliche Frame-/CSV-Anker und eindeutige beobachtete Input→Enqueue, Enqueue→WorkerBegin, WorkerBegin→End und End→CurrentPublish Markerpaare; diese Paare können aus verschiedenen gültigen Pulse-/Jobketten stammen, niemals als vollständige Kette summieren. Fehlende HUD/Tool-Marker werden nicht fingiert. Ein fehlender strenger warmup-bereinigter Vergleichsreport kann bei der kurzen Diagnostik auftreten; sein Exitcode bleibt separat dokumentiert, kein FPS-Freigabenachweis.

Roh-Analyzer enthält alle gültigen Last-to-Last-Intervalle, auch über Phasenwechsel, ohne Warmup-Filter. Trennt `initial_loading` vor erster tatsächlicher Play-Zeile und `loading_after_play` danach: letzteres ist ein Beobachtungslabel (kann echtes lokales Schnee-Refinement, aber auch andere spätere Ladephase sein), kein behaupteter Renderzustand. Gruppiert gleiche Dimension/Fokus/Present Mode, zeigt zusammenhängende Runs sowie die 30 langsamsten Rohzeilen mit Zeit-/Frame-ID, keine Lückeninterpolation. Bestehende strenge `play`-Statistik bleibt separat und unverändert. Kein GPU-Timing aus Chrome-CPU-Trace. Keine tatsächliche Aufnahme/Pacing-Aussage in diesem Auftrag.

Tests: 26/26 lokale Python-Tests grün (vier neue Guards für isoliertes Environment, Manifest/abgewandeltes Asset/Pfad, ungekürzte Loading-Transitionen und echte Marker-Syntax/abgebrochenes JSON anhand synthetischer Fixtures). Kein Cargo-Build, keine Spielinstanz, keine GPU-Aufnahme.

### Reanalyse realer Wave2-Baseline vor E353 (31.12.2026)

Tatsächlich vorhandene Windows-Aufnahmen in `E339-core-takeover-20261230`, **kein neuer Spiel-/GPU-Lauf**, lokaler Raw-Report jeweils exklusiv neu als `e353-raw-20261231.json` neben vorhandener CSV. Rohdateien verbleiben lokal. Tests für eine tatsächlich beobachtete 0x0-Fenstergröße (minimiert, kein dargestelltes Bild) ergänzt: App-Intervalle bleiben als separates Dimensions-/Fokus-Segment erhalten statt den gesamten Lauf abzulehnen oder sie als FPS auszugeben. 27/27 Python-Tests grün.

| Aufnahme (7613b688) | Roh-CSV SHA256 | Rohzeilen |
| --- | --- | ---: |
| perf-wave2-sync-7613b688-20261231-193056848 | cf369529910b3f4d651976352adbc4f45cf15518031b94cf770bec56524bfe8c | 5975 |
| perf-wave2-async-7613b688-20261231-193246389 | 2d0e825a153d95656255983403b185364923e10595f59cc5cf21fe47c1883f44 | 6451 |
| user-perf-wave2-500k-7613b688-20261231-194053472 | 1de25d6459b1c266d0e1f9e745a02b30a45d95691d788350d22cc4985ff73780 | 7679 |

Sync/Async: bestehende metrics.json belegen identischen EXE-SHA 44aa75b221d7e5c43a52ac5a9838da155e5a2fe96d235f46e68d3b50120b3187, Asset-Manifest SHA d3584468fd88c80b7b04d31a34e5251cf666ef9c6c9fdd645c948744fd4f4169, opt2, 1280x720, AutoNoVsync und E339 Cold Home Proof. Tatsächliche Logs in beiden: Seed 42, Radius 2000m, Compact, assumed_thaw=false, Startframe 61, am Ende Stage 0 und Dog Ready (kein kompletter Lebenszyklusnachweis). Beide vorhandenen ersten zwei Screenshots sind paarweise byte-identisch. Das belegt denselben Versuch/Startpfad, aber nicht byte-equal zeitliches Gameplay/Input während aller Frames. **Skript-Proof**, nicht manuelles reales Werkzeug-Halten oder GPU-Timing.

Auswahl vorab gleich: erste 90 Sekunden ab Beginn des ersten tatsächlichen Play-Intervalls, sämtliche vollständig enthaltenen CSV-Zeilen einschließlich später Loading und Übergänge, keine erneute Warmup-Entfernung pro Phase. Ergebnis:

| Messwert (app Last-to-Last) | Sync | Async |
| --- | ---: | ---: |
| beobachtete Zeit | 89.991s | 89.987s |
| Intervalle | 5612 | 6088 |
| p50 | 14.22 ms | 14.13 ms |
| p95 | 23.54 ms | 17.99 ms |
| p99 | 39.97 ms | 24.58 ms |
| max | 358.84 ms | 252.20 ms |
| >50 ms | 32 | 5 |
| >100 ms | 13 | 4 |
| spätere Loading-Zeilen / Zeit | 6 / 1.131s | 135 / 1.953s |
| spätere Loading, p95 / max | 219.19 / 219.19 ms | 20.31 / 23.83 ms |

Gesamte Post-Initial-Aufnahme praktisch gleich lang (94.200s vs 94.207s): p95 23.169/17.865ms, p99 39.563/24.288ms. **Die alte play-only-Auswertung war für diesen konkreten Vergleich selektiv:** 832/1160 Warmup-Zeilen und 75/203 Phasen-/Fensterzeilen entfernt, außerdem 7/17 Übergangs-/Gap-Zeilen. Die verbliebenen 75.399s/73.196s zeigten p95 18.897/17.076ms, p99 28.055/20.785ms; damit wurde vor allem der alte Sync-Stall abgeschnitten. Bei ungekürzter gleicher Dauer ist die Async-Differenz im Tail deutlicher (p95 ca. -24%, p99 ca. -38%), trotz mehr app-seitig als Loading markierter kurzer Intervalle. Der frühere reine Play-Vergleich bleibt als konditionierte Metrik korrekt; nicht allein als Beleg für durchgängiges Spiel oder HUD-/Werkzeug-Reaktion verwenden. Kein Nachweis der genauen Render-/CPU-/GPU-Teilursache und keine gepaarte Heat-Pulse-Latenz. Die aktuelle Szene-/Werkzeug-Korrektur ist nicht Gegenstand dieses älteren EXE-Messwerts.

**Manueller 500k-Spieltest**, kein E339-Proof, andere 2560x1369-Auflösung, Fokuswechsel, Menü und Minimize-Phasen: bei physisch 2560x1369 und Fokus ab erstem Play 2226 Play-Zeilen / 24.693s und 2436 spätere Loading-Zeilen / 26.067s. Das sind 4662 beobachtete Play+Loading-Intervalle, 50.760s, p95 13.40ms, p99 20.09ms, max 221.46ms (Frame 6084, elapsed probe 71.769s), elf >33.33ms und eine >100ms. Mehr als die Hälfte dieser ausgewählten Zeit war als `loading` klassifiziert, jedoch nicht automatisch tatsächliche lokale Refinement-/Blockadetime. Play allein p95 14.69ms / p99 19.72ms; später Loading allein p95 12.47ms / p99 23.90ms / max 81.38ms. Separate 1015 Play-Zeilen unfokussiert, 291 Loading-Zeilen unfokussiert 2560x1369, weitere 99 Loading-Zeilen 0x0/minimiert; 781 spätere fokussierte Menüzeilen. Initiales Loading max 1189.98ms. Kein Vergleich mit dem skriptgesteuerten 720p-Paar und keine Video-/HUD-/Werkzeug-Latenz aus diesen Zahlen ableiten. Die große Menge später Loading ist ein konkreter Grund, den E353-Trace mit echten Receipt/Worker/Publish- und sichtbaren Tool/HUD-Witnesses zu messen, nicht nur weitere Avg-FPS-Optimierung.

### E353 unbeaufsichtigter Cold-Home-Proof (separater Diagnosemodus)

Für den Fall, dass kein manueller Fenster-/Input-Zugriff möglich ist, unterstützt derselbe Wrapper zusätzlich `--scripted-cold-home`. Alle EXE-/Stage-/Private-Slot-/neuer Run-Ordner-/Child-Environment-Pins bleiben wie oben. Das einzige zusätzliche Szenario-Flagpaar ist `FOREST_LIFE_PROOF=<neuer Run>/life-proof` und `FOREST_LIFE_PROOF_HOME=1`; `FOREST_LIFE_PROOF_WARM` wird **nicht** übernommen. Die tatsächliche vorhandene E339-Route sendet nach Frame 60 den normalen Solo-FieldIntent, priorisiert den echten Homechunk und benutzt ihre vorhandenen Kontakt-/Thaw-Prüfungen. Kein neuer Proof, kein erfundener Input, keine automatische Hotkey-/Fenstersteuerung. Exit erfolgt über die bestehende Spiel-/Proof-AppExit-Route; auch ein echtes Proof-Fail/Timeout ist möglich (>12000 Frames), kein Versprechen eines erfolgreichen oder kurzen Laufs.

```powershell
# Den oben beschriebenen identisch gepinnten Diagnose-Aufruf um dieses Flag erweitern:
python -B tools/forest_perf/capture_native.py --mode diagnostic --exe $traceExe --exe-sha256 $tracePin --commit $commit --assets $stage --asset-sha256 $stagePin --asset-source $stageSource --run-dir $newScriptedRun --scenario 'E339 cold-home scripted CPU trace' --settings 'fresh Compact Solo default window' --scripted-cold-home
# Nur wenn der geprüfte Build tatsächlich das neue isolierte Overflow-Probe-Feature enthält:
# zusätzlich --overflow-probe  (setzt ausschließlich FOREST_SNOW_PAGES=overflow-probe).
```

Der normale nicht instrumentierte Vergleich kann dasselbe `--scripted-cold-home` mit `--mode normal` verwenden. `--overflow-probe` ist strikt opt-in; nicht als normaler Produktions-/A/B-Lauf interpretieren, und nur bei bewusst gepinntem unterstützendem Build setzen. Ohne Flag bleibt FOREST_SNOW_PAGES aus dem Child entfernt. Kein ererbter Warm-Modus. Kein Kill/automatischer App-Abbruch bei Tracegröße; bei großen Traces kann man nur normales Spielende abwarten, die vorhandene Größenverweigerung bleibt (128 MiB Default, explizite bis 512 MiB nur nach freiem Speicher). Nicht unbegrenzt aufzeichnen.

Die Cold-Home-Route kann den tatsächlichen manuellen Input→Receipt-Kausalsampler umgehen. Darum verlangt sie vollständige syntaktische Trace-Paare und tatsächliche passende Frame-/CSV-Marker, berichtet die wirkliche beobachtete Pulse-Marker-Präsenz in `trace-witness.json`, verlangt aber nicht die manuellen Pulse-Paare. Fehlende Marker bleiben fehlend. Der manuelle Modus verweigert weiterhin einen Diagnose-Capture ohne echte Input/Enqueue/Worker/Publish-Paare. Alle Bevy-CPU-Spans bleiben nutzbare instrumentierte Wandzeit, keine GPU-Zeit.

Wenn ein expliziter nativer E339/E330-Fehler-/Timeout-Log und ein nichtzero Exit vorliegen, darf ein tatsächlich vollständig geflushter Trace mit passendem Frame-Anker als **Fehlerdiagnose** ausgewertet werden (Wrapper Exit2 und `captured_explicit_proof_failure_not_acceptance`). Unbekannter nichtzero Exit bleibt hart abgelehnt. Exit0 ohne echtes Proof-Done meldet nur `clean_exit_without_proof_done`; auch bei Proof-Done ist dieser Capture weder vollständige E339-Abnahme noch manueller Kausalnachweis. Ein abgebrochener/ungültiger/übergrößer Trace bleibt ohne Freigabe. 28/28 synthetische Python-Tests grün (isolierte scripted/overflow Flags, kein Warm, tatsächliche Frame-/fehlende Pulse-Marker, explizite Fehlerausgangsverweigerung). Kein tatsächlicher Spielstart, keine neue Aufzeichnung in diesem Auftrag.

### E353 großer vollständiger CPU-Trace: begrenzter Streaming-Fallback

Der normale Capture-Wrapper und sein 128-MiB-Default/512-MiB-Maximum bleiben unverändert. Für einen **bereits normal geschlossenen** übergroßen Diagnose-Trace steht separat `tools/forest_perf/trace_stream.py` zur Verfügung. Keine Aufnahme, kein Kill, kein Crop/erfundenes Ende. Tatsächlicher lokaler Producer geprüft: `tracing-chrome-0.7.2/src/lib.rs` schreibt `[\n`, pro Event ein kompaktes serde_json-Objekt, getrennt durch `,\n`, beim Writer-Drop `\n]` und flush; Zeit `start.elapsed().as_nanos() as f64 / 1000.0`. Analyzer akzeptiert genau dieses Zeilen-Array des installierten Producers (nicht beliebig pretty-geprintete/one-line Chrome-JSON-Objekte), verlangt vollständigen Schluss ohne nachgestellte Daten und berechnet Trace-SHA während des einmaligen Lesens.

```powershell
# Erst nach normalem AppExit / nachgewiesen vollständig geflushter Datei;
# Cap explizit gemäß tatsächlicher Dateigröße und freiem Speicher wählen:
python -B tools/forest_perf/trace_stream.py --trace "$run/chrome-cpu.json" --frames "$run/frames.csv" --max-mib 2048 --exe $traceExe --asset-manifest $manifest --commit $commit --scenario 'cold-home scripted CPU diagnosis' --output "$run/trace-stream-summary.json"
```

- Kein all-events-Array im Speicher. Pro PID/TID originale monotone Writerreihenfolge, tatsächlicher B/E-Stack, X-Dauer, harte Verweigerung bei fehlendem/negativem/mismatched Span, rückwärts laufendem Thread-Zeitstempel, kaputtem Event/JSON, Überschreitung der Caps. Async/instant/counter dienen nicht als synchrone Intervalle. Keine stillen verlorenen Namen oder rekonstruierte Stack-Enden.
- Harte Grenzen: explizite 1..4096 MiB Eingabedatei, maximal 1 MiB pro Event-Zeile, 8192 einzigartige Kategorie-/Spanname-Paare (bis 2048 Zeichen je Name/Kategorie), 256 Lanes, 256 Tiefe pro Lane, max 4096 aktive Spans insgesamt; maximal 65536 echte Frame-IDs/CSV-Zeilen, jeweils erste 128 Frame-/Pulse-Witnesses als Beispiel. Bevy dynamische `forest_perf_frame`-/`forest_perf_pulse`-Namen werden ausschließlich nach tatsächlicher Marker-Erkennung gruppiert, letztere mit Stage-Name. Alle übrigen Namen bleiben genau erhalten, Überschreitung verweigert Report statt stiller Trunkierung.
- Exakte Anzahl und ganzzahlige Summe/max der **allen** tatsächlichen vollständigen Span-Dauern nach Rundung der f64-Chrome-µs-Zeit auf nächste ns (begrenzt auf 2^53-1 ns). Inklusiv, Eltern+Kind können sich überschneiden, parallele Threads nicht summierbare Framezeit. Per Name 54 feste Integer-Bins: p50/p95/p99 als **ungefähre Intervallgrenzen** (Nearest Rank im binären Größenbucket), keine erfundene Einzelzahl. Kein exklusiver Attributions-/Critical-Path-Ersatz, keine Prozess-CPU-Zyklen/GPU/Display-FPS. Der kleine Analyzer bleibt für exakte exklusive Fenster/Pair-Auswertung bevorzugt.
- Optional CSV: jede tatsächlich passende Frame-Marker-ID/Elapsed/Gap/Phase wird exakt geprüft (ein Prozess; Duplikat/Widerspruch abgelehnt). Vollständige Marker-Anzahl, tatsächliche Matches, fehlende Zeilen werden getrennt gezählt. Pulse-Stages werden tatsächlich gezählt, aber **keine Paarbildung** aus begrenzter Stichprobe; Out-of-order/mehrere Jobs nicht zur Latenzkette zusammensetzen. Fehlende manuelle Kausalität oder HUD/Tool bleibt offen. Hashes von EXE/Manifest dokumentieren die hier angegebenen Artefakte, ersetzen nicht die vorherige Capture-Pin-Prüfung.
- Tatsächlich beobachteter Speicher vor Abschluss des parallel laufenden Builds: E: 7,419,330,560 B (~6.91 GiB), C: 4,057,681,920 B (~3.78 GiB). Das ist kein späterer Freispeicher-Nachweis. Bei langem 12.000-Frame Cold-Home-Proof ist detaillierter Span-Ausstoß pro Frame noch unbekannt; Streaming begrenzt nur **Analyse-RAM**, nicht die native Writer-Datei. Deshalb keinen unbeaufsichtigten vollen 4-GiB-Diagnoselauf ohne gemessenen kurzen Schreibdurchsatz/native normale Beendigungsmöglichkeit und ausreichenden reservierten freien Platz beginnen. Während eines Builds zusätzlich dessen Bedarf schützen. Wenn kein normales AppEnde erreichbar ist, begrenzte Producer-Probe separat koordinieren; niemals den Trace abschneiden und als vollständig melden.

32/32 Python-Tests grün (vier neue Streaming-Tests: vollständige echte Writer-Syntax anhand künstlicher Fixtures, exakte Summen/Stacks, histogrammgebundene Perzentile, tatsächliche Frame-/Pulse-Felder, JSON-Abbruch, Stack-/Name-/Event-/Dateigrenzen). Keine tatsächliche Trace-Aufzeichnung oder GPU-/CPU-Profil-Aussage in diesem Auftrag.

### E353 begrenzte native Diagnosebeendigung für unbeaufsichtigte Aufnahme

Das begrenzte Zeitfenster muss **in der gepinnten Diagnose-EXE tatsächlich enthalten** sein. Mit dem gleichen neuen privaten Cold-Home-Capture und `--bounded-seconds 10` setzt der Wrapper ausschließlich dort `FOREST_PERF_BOUNDED_SECONDS=10`; 8..12 erlaubt. Der Wrapper prüft den Implementierungsmarker im erwarteten EXE-Artefakt, damit eine alte EXE nicht unbemerkt unbegrenzt läuft. `--scripted-cold-home --mode diagnostic` zwingend, sonst verweigert er den Start. Kein Standard-/Shipping-Feature und keine normalen Laufzeitänderungen bei fehlendem Flag.

```powershell
# Neu builden: tatsächlicher perf-chrome-trace Feature-Build mit nativem Cutoff.
# Danach wie oben gepinntes Artefakt, frischen Run und Private-Slot verwenden:
python -B tools/forest_perf/capture_native.py --mode diagnostic --exe $boundedExe --exe-sha256 $boundedPin --commit $commit --assets $stage --asset-sha256 $stagePin --asset-source $stageSource --run-dir $newBoundedRun --scenario 'cold-home bounded CPU diagnosis' --settings 'fresh Compact Solo default window' --scripted-cold-home --bounded-seconds 10
```

Der native `frame_probe` installiert nur für diese explizite Auswahl ein zusätzliches Last-System nach der tatsächlichen CSV-Probe. Verlangt das kompiliert diagnostische Feature, Markerflag, echte Direct-Compact-Cold-Home-Auswahl ohne Warm, absolute dedizierte Dateinamen im selben kanonischen Run-Verzeichnis, neue Frames-Datei, tatsächliche reguläre Chrome-Datei, zuvor registriertes/noch leeres Cold-Home-Proof-Verzeichnis und den noch nicht vorhandenen Checkpoint im kanonischen User-Home. LifeProof erstellt sein leeres Verzeichnis schon bei Plugin-Registrierung, vor `forest_perf_probe::install`; Prüfung verlangt daher vorhandenes leeres echtes Verzeichnis, nicht irrtümlich Abwesenheit. Flucht in einen alten Slot oder eine unbeschränkte Diagnose bei ungültiger Auswahl wird vor App-Run verweigert.

Abbruchregeln: (1) ab erster tatsächlicher vorangegangener `phase=play`-CSV-Zeile 8..12s Wandzeit und mindestens 30 echte Play-Zeilen, (2) maximal 60s **ab Probe-Installation** (nicht seit OS-Prozessstart, keine Garantie über blockiertes Startup vor Installation), (3) Soft-High-Water 96 MiB tatsächlich beobachtete Trace-Dateilänge, Prüfung bei Last-Frames etwa alle 100ms, (4) CSV-/Trace-Stat-Fehler. Bei einem blockierenden Frame oder gepuffertem Writer/Queue kann die Soft-Grenze überschritten werden. Kein harter Quota, kein Kill, kein Eingriff in Spielsimulation. CSV wird geflusht und der eindeutige Log `FOREST_PERF_BOUNDED_CUTOFF reason=... play_frames=... elapsed_ms=... trace_bytes=...` erzeugt; normaler `AppExit::Success` für Teardown/Chrome-Flush bedeutet **nur Diagnose-Ende**, nicht E339-/Gameplay-/Kausalabnahme. Andere tatsächliche native Proof-Enden bleiben unterscheidbar. Wrapper verlangt bei fehlendem echten Cutoff ein explizites terminales Proof-Ergebnis, prüft weiterhin echtes Trace-JSON + CSV-Marker und dokumentiert `bounded_cutoff` samt reason/count/ms/bytes im Ergebnis. Keine erfundene vollständige E339-/manuelle Kausalität. Stat-/CSV-Sicherheitsfehler bleiben Exit2 auch bei auswertbarem Trace; keine Play-Zeile bleibt unzulässige Baseline. Übergrößentreffer weiter nur vollständig geflusht über den separaten Streaming-Analyzer, nicht als Akzeptanz.

Tatsächliche Quellprüfung: Rustfmt-Parser grün; vollständiger Top-Level-Frame-Probe-Code inklusive `MessageWriter<AppExit>`, Bevy-Resources und Last-System-Reihenfolge isoliert metadata-only gegen gecachte echte `libbevy-4da5d94c87edd29d.rlib` typgeprüft, lediglich umgebende Entry/Renderadapter durch kleine Typ-Stubs ersetzt. Isolierter Test des unveränderten tatsächlichen `cutoff_reason`-Blocks 1/1 grün (alle Zeit-, Mindestframe-, Größen- und Fehlerschwellen). 33/33 Python-Tests grün (zusätzliche tatsächliche Cutoff-Logsyntax, Duplikatverweigerung, Flag-Gates). Kein Cargo-Build oder Spielstart in diesem Auftrag. Der erste tatsächliche native Bounded-Capture/Chrome-Flush bleibt beim Build-Eigner zu verifizieren.

### E353 tatsächlicher erster Chrome-Trace: Startup, Hochvolumen-Filter, kein Gameplay

Gepinnter nativer Diagnosebuild `a38851e5d25894f470d565b803f25f93f024f73e`, EXE SHA256 de460963023543fcf7fb0719d28041d921723100c33ef8484f2242d388b0f6fd, Asset-Manifest SHA d3584468fd88c80b7b04d31a34e5251cf666ef9c6c9fdd645c948744fd4f4169 (967 Pfade, Stage 632e07bb). Lokal `E353-bounded-cold-home-a38851e5-20261231-213300`. Tatsächliches normales Cutoff-Log `reason=trace_high_water play_frames=0 elapsed_ms=1687 trace_bytes=116765575`. Nach Flush vollständige Chrome-JSON-Datei **146273817 Bytes**, SHA256 1a364f7832a165c6a65f43eeb775b8e17124aebac6d95329d0f2cf6ec086a37d. Erstes Ergebnis: noch vor Start des Solo-Proofs (dieser beginnt erst nach Frame 60), 37 CSV-/Frame-Marker alle Menü, 1280x720 fokussiert AutoNoVsync; keine Play-Zeile, keine Pulse-Kausalität. Wrapper hat den Lauf als unzureichend abgelehnt. Kein Gameplay-/FPS-Baselinebeleg.

Tatsächlich gelesener Streaming-Report `trace-stream-startup.json`, vollständige JSON-Syntax, **377169 Events, 188542 vollständige synchrone Spans, 3158 Kategorien/Namen, 22 Lanes, 37/37 exakt passende Frame-CSV-Anker**, 56 nicht-synchrone Events. Sieben beim Writer-Ende noch offene echte äußere Spans (bevy_app, Render-Thread/SubApp/RenderRecovery/Render/RunRenderSchedule und GPU-Preprocess-System) sind ohne erfundene Dauer ausgeschlossen. Das tatsächliche Query-Signatur-Maximum war 2213 Zeichen: daher Namenscap explizit von 2048 auf weiterhin hart begrenzte 4096 angehoben. Streaming `--allow-open-tail` ist nur expliziter partieller Diagnosemodus: vollständiges JSON, keine unpaarigen Ends/Mismatches, ausschließlich final offene B-Spans auslassen, Exit2 und `complete_json_open_spans_omitted`. Standard strikt. Der Capture-Wrapper ermöglicht diesen partiellen Nachweis ausschließlich bei tatsächlich protokolliertem nativen Bounded-Cutoff; unveränderte strenge Anforderungen ohne Cutoff, kein vollständiger Nachweis bei Exit2.

| Tatsächlicher Startup-Span | Anzahl | Inklusive Summe / Maximum |
| --- | ---: | ---: |
| App Update | 38 | 1619.74 / 433.62 ms |
| main app | 38 | 1142.96 / 395.57 ms |
| RenderPlugin build | 1 | 1089.30 / 1089.30 ms |
| RenderRecovery | 37 | 882.70 / 329.15 ms |
| PostUpdate | 38 | 528.51 / 273.05 ms |
| Update | 38 | 360.76 / 222.68 ms |
| preview_mips::prepare | 38 | 313.63 / 266.73 ms |
| native_decor_tick | 38 | 235.21 ms / Einzelwerte im lokalen Report |
| global_stream_render_tick | 38 | 76.88 ms / Einzelwerte im lokalen Report |

Die Summe ist instrumentierte inklusive Wandzeit, beinhaltet Verschachtelung/Parallelität und offenbar erheblichen Trace-Overhead. Keine Addition als Framebudget, keine CPU-Zyklus-/GPU-Auslastungsbehauptung. Das starke Startup-Spitzenbild von `preview_mips::prepare` ist ein konkreter Kandidat für einen getrennten nativen Nachweis; kein gemessener Gameplay-Bottleneck.

Eventvolumen: von 377091 tatsächlichen B/E-Events stammen 221518 aus `bevy_ecs::system::function_system` (58.7%), 54964 Query-State (14.6%), 50986 multithreaded executor (13.5%), 24966 RenderContext (6.6%), zusammen ca. 93.4%. Je ca. 8710 wiederholte Lunex Layout-/Hierarchy-Observer und zwei Bevy UI-Propagation-Observer; Long-Query-Namen vergrößern Bytes. Diese hohe Eventzahl ist keine gemessene normale CPU-Kostenverteilung.

**Reviewter Opt-in-Filter:** Bevy 0.20.1 tatsächliche `bevy_log/src/lib.rs::build_filter_layer` ergänzt RUST_LOG-Direktiven in den globalen EnvFilter vor Chrome-Layer, Defaultfilter für WGPU/Naga bleibt. `bevy_ecs::system::function_system` verwendet sogar INFO-Spans; bloßes Ausschalten von TRACE genügt nicht. Der zunächst naheliegende dynamische Directive `bevy_ecs::system::function_system[system{name=forest_planet_global_play.*}]=info` wurde mit den exakt gecachten echten tracing-/tracing-subscriber-Rlibs und einem Layer::on_enter-Witness getestet: **sowohl** der nicht passende Lunex-Systemname als auch der passende eigene Systemname wurden vom Layer beobachtet. Deshalb nicht verwenden. Stattdessen statisch fokussierter Preset:

```
warn,forest_planet_global_play=info,bevy_app=info,bevy_ecs::schedule::schedule=info,bevy_render::pipelined_rendering=info,bevy_ecs::system::function_system=warn,bevy_ecs::query::state=warn,bevy_ecs::schedule::executor=warn,bevy_render::renderer::render_context=warn
```

Derselbe reale EnvFilter-Recorder bestätigte exakt: eigene Frame-/Pulse-INFO-Targets, Schedule, App-Update und Render-SubApp passieren; beide generischen Systemspans, Query und RenderContext nicht. Das erlaubt **grobe** CPU-Schedule-/App-Auswertung und originale eigene Marker, absichtlich **keine** lückenlose System-/ECS-Attribution. Retrospektiv entsprächen diesen Target-Präfixen 4335 der alten 377169 Events (~1.15%, kein Laufzeit-/Byteversprechen). Profil kann reale Spans auslassen und Trace-Overhead verändern. Vergleich nur mit gleicher expliziter Filterwahl.

Nächster Versuch: denselben gepinnten Wrapper-Aufruf wie oben, neuer Run, identischer Bounded-Cutoff, zusätzlich **`--profile-filter coarse-native`**. Nur dieses reviewte Preset erlaubt, kein freier RUST_LOG-Text, keine Modifikation am normalen Child/Default/Shipping; Preset-Name und exakter String in capture.json. Native Sicherheitsgrenzen bleiben. 34/34 Python-Tests grün (partielles vollständiges EOF-JSON, keine erfundenen Spans, statische Filter-Gates). Tatsächlicher erster gefilterter Lauf und dessen Spielphase sind noch nicht durchgeführt.

### E353 erster echter grober Gameplay-CPU-Trace (31.12.2026)

Tatsächlich abgeschlossener lokaler Lauf `E353-coarse-bounded-cold-home-a38851e5-20261231-214600`: identische gepinnte EXE a38851e5d25894f470d565b803f25f93f024f73e, EXE SHA256 de460963023543fcf7fb0719d28041d921723100c33ef8484f2242d388b0f6fd, Asset-Manifest SHA d3584468fd88c80b7b04d31a34e5251cf666ef9c6c9fdd645c948744fd4f4169 (967 Pfade, Stage 632e07bb), opt2+perf-chrome-trace, coarse-native, frische Legacy-Compact-Solo-Welt, tatsächlich 1280x720/fokussiert/AutoNoVsync. Keine V2-/HD-/Release-Abnahme. Native Spiel-Exit0, Bounded-Cutoff `reason=play_budget play_frames=707 elapsed_ms=13066 trace_bytes=12123183`. Nach Flush vollständige 12,157,525-Byte JSON-Datei SHA256 98c52104f856676d0148f53b04f6b96af1c6b5fdf5928518d9834e8c70698d30; CSV SHA eb1f30abc51ead8ab87ff7fbc30eaa39b1a940aefb7f0574c3164b5ab798359d; `trace-analysis.json` SHA 928915b5ec7e71bd24ee02b590e5d68daf44916e88f81570799eb3ffeba7d3f9.

47,671 Events / 23,541 vollständige synchrone Spans / 19 benannte Threads, 5 offene B-Spans am vollständigen JSON-Ende ausdrücklich ohne erfundene Dauer ausgeschlossen. 779/779 Frame-Marker stimmen genau mit der tatsächlichen CSV überein. Wrapper Exit2 und `captured_bounded_partial_trace_not_acceptance`: korrekte Teildiagnose, keine Abnahme. Realer Script-Kontakt/Thaw nachgewiesen (E330_REAL sample Frost255→0, area_delta 0.0099752155 m², bestätigte Action-Sequence 1), aber **keine manuelle Input→Enqueue→Worker→Publish-/HUD-/Tool-Kausalkette**. Die aufgetauten Probeobjekte sind noch kein E339-Lebenszyklus-Erfolg. Kein GPU-Timestamp.

#### Vollständiges 10s-Spielsegment statt selektiver Warmup-Zeilen

Erste Play-CSV-Zeile 72, letzte 780. Gesamte erste Play-Periode einschließlich zweier nachfolgender Loading-Zeilen und Übergänge: 709 app Last-to-Last-Intervalle, 10.02293s, p50 12.26ms, p95 19.16ms, p99 34.11ms, max 223.31ms, 15 >33.33ms und **3 >100ms**; 707 reine Play-Zeilen = 9.99857s, nahezu gleiche Werte. Der alte strenge metrics.json-Filter schließt 351 Warmup-Zeilen aus und berichtet nur 354 Zeilen/4.70153s, dabei nur einen >100ms-Stall. Der tatsächlich vorhandene Tail ist also erheblich stärker als bei bloßer Betrachtung dieses Warmup-Reports. Zeitdurchschnitt der 707 Play-Appintervalle 70.71 pro Sekunde, kein Display-FPS-Nachweis.

#### Tatsächliche Schedule-/Threadkosten aus gemeinsam verankertem Tracefenster

Fenster von Start des exakt zur CSV-Zeile 71 passenden Frame-Markerschwanzes bis Start des Markers 780 (3,985,430.8–14,008,374.2 µs Traceuhr; 10.02294s). Nur beobachtete Überschneidungen vollständiger Trace-Spans mit diesem Fenster; Randspans geclippt, keine geschätzte Uhrverschiebung. Inklusive pro Span (main tid0, Render thread tid1):

| Scope | Anzahl | Summe | p50 | p95 | p99 | max |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| main: PostUpdate | 709 | 5940.06ms | 8.25 | 11.96 | 13.27 | 28.83ms |
| main: Update | 709 | 2362.36ms | 1.76 | 3.00 | 22.25 | 211.23ms |
| main: PreUpdate | 709 | 375.96ms | 0.50 | 0.76 | 0.91 | 1.12ms |
| main: RenderExtractApp | 709 | 515.88ms | 0.68 | 1.10 | 1.45 | 2.59ms |
| Render thread: Render | 709 | 4853.44ms | 6.89 | 8.22 | 8.93 | 9.63ms |
| Render thread: RenderGraph (innerer Scope) | 709 | 1472.56ms | 2.03 | 2.62 | 2.88 | 3.36ms |

Diese Summen sind keine additive Framezeit oder CPU-Auslastung: Eltern/Kind und parallel laufende Renderthread-Spans können überlappen. PostUpdate ist der größte übliche gemessene Main-Schedule-Anteil. Update verursacht jedoch die konkreten sehr großen Hitch-Fenster. Für die drei langsamsten echten CSV-Intervalle wurde die Überschneidungsdauer innerhalb der zwei tatsächlich zugehörigen Trace-Anker bestimmt:

| CSV Frame | app gap | Update main | PostUpdate main | RenderExtract main | Renderthread Render |
| --- | ---: | ---: | ---: | ---: | ---: |
| 280 | 223.307ms | 209.620ms | 9.687ms | 0.741ms | 6.786ms |
| 319 | 221.222ms | 211.230ms | 7.453ms | 0.648ms | 6.905ms |
| 410 | 220.560ms | 208.695ms | 8.715ms | 0.785ms | 6.128ms |

Die drei CSV-Gaps und die tatsächlich gemessenen Trace-Ankerintervalle stimmen auf <0.01ms überein. Das verortet die sichtbare App-Pacing-Spitze konkret im Main-Update, nicht im gemessenen Render-Schedule. Es ist **keine** GPU-Entlastungserklärung (GPU-Ausführungszeit nicht gemessen), kein Nachweis eines spezifischen Gameplay-Systems und kein exakter Input-/Schmelzursachennachweis. Tatsächlicher obiger E330-Receipt kam erst nahe Probe-Frame 750; keine künstliche Zuordnung zu den drei früheren Stalls.

Zusätzlich aus dem tatsächlichen **game-err.log** (Bevy INFO schreibt stderr, nicht game-out.log; bisheriger Wrapper-JSON-Snow-Abschnitt ist deshalb leer): 243 E343-Stagezeilen, 234 echte paired_prepare-Versuche; whole p95 0.289ms/max0.394ms, selection max0.372ms, publication max0.05ms. 234 E247-Async-Resultzeilen: 229 staged ready/current, Worker p95 2.061ms/max2.956ms, Submit→Result-Wall p95 34.181ms/p99 225.343ms/max685.246ms, 1089 max Vertices. Fünf aktive ready/current Jobs Worker p95/max15.267ms, Wall max21.31ms, max7941 Vertices/39870 Indices. Das ist echte CPU-Profiler-Ausgabe, aber ohne gemeinsame Pulse-/Frame-Uhr keine Zuordnung zu Frame 280/319/410; großer Wall-Wert kann Queue/Poll/anderes Warten enthalten. Insbesondere keine Behauptung, dass reiner Schnee-Worker die ~210ms Update-Hitches verursacht. Tatsächliche Objekt-Szene meldete gegen Ende 500 Caps/436111 Cap-Vertices, ebenfalls keine GPU-Verursachungsbehauptung. Künftige Capture-Auswertung muss die echten Schnee-Profiler aus stderr lesen, nicht fehlende stdout-Zeilen als fehlende Arbeit ausgeben.

#### Konkreter nächster, begrenzter Game-owned Profiling-Run

- Dieselbe bewährte grobe Filterwahl behalten, kein erneutes Aktivieren sämtlicher Bevy-Function-System-Spans (erwiesene High-Volume-Falle). Selektiv echte eigene `info_span!`-Scopes mit Game-Target und stabilen Namen, die von `forest_planet_global_play=info` erfasst werden. Nur bei explizitem Marker-/Diagnosemodus (normaler Build keine zusätzlichen laufenden Mess-Allokationen). CPU-Spans umfassen den tatsächlichen Codeabschnitt; keine künstliche Reihenfolge oder erfundener Frame-Link. Per-Frame Zuordnung weiterhin mit realen Frame-Ankerintervallen, async per echtem Job/Frontier/Receipt.
- In `examples/forest_planet_global_play.rs` zuerst die beobachtete Update-Registrierungsreihenfolge instrumentieren: native_session_input/dispatch (inkl. tatsächlichem Session-Tick und SceneContact-Abfragen), prepare_paired_snow vor GlobalStreamingPublishSet, global_stream_render_tick (src/forest_planet/global_streaming_render.rs; getrennt Selection/Prep/Publication), sync_snow nach GlobalStreamingRenderSet (Poll/Current-Validate/Spawn und Queue). Ergänzend `preview_mips::prepare` (echter früherer Startup-Candidate) und sonstige Update-Asset-Ladevorgänge. Diese konkreten vorhandenen Funktionen sind Kandidaten, nicht schon als Ursache bestätigt.
- PostUpdate für den stetigen ~8ms Anteil getrennt profilen (native_decor_tick, native_object_scene, tatsächliche Visual-/Tree-/Hud-Adapternachweise, Bevy-Transform/Visibility nur falls mit enger echter Instrumentierung zugänglich). Kein pauschales Absenken der Mesh-/Texturqualität oder falsches Sichtbar-/Unsichtbar-Schalten. Bei gezieltem Input→HUD/Tool/Schnee optional echtes manuelles Rezept, dann ausschließlich echte bestätigte Marker-Paare und sichtbare Zustandsprüfungen. Kein Cold-Home-Script als Ersatz für die manuelle Kausalkette.
- Reproduzierbar dieselbe frische Welt, gleiche Kamera/Route, gleicher Bounded-Cutoff, normaler OPT2-Referenzlauf separat. Erst neue Messung bestätigt spezifische Teilursache; danach gezielte Korrektur und erneutes Roh-Tail/P95/P99 inkl. Loading. Keine GPU- oder vollständige E353-Abnahme trotz erfolgreichem CPU-Capture.

**Korrektur des Profiler-Log-Routings:** Der Wrapper wählt jetzt den tatsächlich E343/E247 enthaltenden stderr-Stream bevorzugt. Nur bei ausschließlich in stdout beobachteten Profiler-Markern wird stdout verwendet (historische Kompatibilität). Falls beide Streams Marker enthalten, bleiben sie ungemischt und die stderr-Auswahl ist als solche inkl. tatsächlicher Markerzeilen-Anzahlen in `profiler-log-selection.json` dokumentiert. Kein Raten aus leeren Daten, kein Zusammenwerfen zweier Uhren, keine Änderung an stdout-Proof-/Exit-/Cutoff-Auswertung. `analyze.py` und `trace_analyze.py` lesen so dieselbe tatsächliche Profilerquelle. Korrigierte tatsächliche Reports `metrics-stderr-corrected.json` (Exit0 kurze Diagnostik) und `trace-analysis-stderr-corrected.json` (Exit2 korrekt partiell) in der unveränderten oben genannten Aufnahme erzeugt; 234 E343 admitted paired_prepare Versuche, 229 staged ready/current und 5 aktive ready/current E247-Jobs bestätigt, Worker-/Queue-Wall-Zeiten wie oben, keine abgeleitete gemeinsame Clock. 35/35 Python-Tests grün einschließlich exakter realer Bevy-stderr-Beispielzeilen und stdout-only-Fallback. Kein neuer Spielstart oder Build.

### E353 gezielter realer Cold-Home-Capture: Ursache der 200-ms-Update-Spitzen

- Aufnahme: `E:\lunar-cleaner-playtests\E339-core-takeover-20261230\E353-targeted-bounded-cold-home-a6bc51ba-20261231-220654717`. Gepinnter Commit `a6bc51ba2040be276021674c84303b37e954ec28`, EXE SHA256 `02d2ee54075898a6188e7fee3055770f37c0030e77ca3ebb49ea8a880d98a1f0`, Assetmanifest `d3584468fd88c80b7b04d31a34e5251cf666ef9c6c9fdd645c948744fd4f4169`; dev OPT2 + expliziter Chrome Trace, frischer legacy Compact Solo, 1280x720, AutoNoVsync, fokussiert. Native AppExit0 durch tatsächlichen Bounded-Cutoff `play_budget`, 712 Play-Zeilen, 13084ms seit Probeinstallation, beobachtete 15192102 B beim Cutoff; Capture-Wrapper Exit2 für begrenzte Teilanalyse (keine E339-/E353-Abnahme). Fertiger Trace 15295757 B, SHA256 `5818889ad098c2b0c9e19ccab7295d1b7a2c2ecbc7beefa0d2dff7ad7f35ba31`; `frames.csv` SHA256 `0b2d541b1f87aa7173b18d15a4b22df4c10bd5aaf070cacfcafe10d97f56b9d6`. 65620 Traceevents, 32512 echte abgeschlossene Spans, sieben offene End-Tail-Spans explizit ausgelassen; alle 786 CSV-Anker exakt im privaten Prozess wiedergefunden.

Die Standardstatistik mit fünf Sekunden Warmup je zusammenhängender Play-Phase umfasst nur 345 Intervalle (4.374s), 78.88 App-FPS, p95 17.74ms, Maximum 35.95ms; sie verbirgt die hier real auftretenden großen Unterbrechungen während des Warmups. Deshalb getrennt die lückenlose tatsächliche Zeit nach der ersten Play-Markierung (Frame73) bis Frame787, **inkl.** erneutem Loading bei 757–758 und 787, und alle direkt benachbarten Play/Play-Zeilen ohne Warmup:

| Beobachtung | Intervalle | Dauer | App-FPS Mittel | 1%-Low | p50 | p95 | p99 | Maximum | >100ms |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Ab erster Play-Zeile, inkl. spätem Loading | 714 | 10.004s | 71.37 | 9.68 | 12.277 | 18.612 | 34.833 | 217.296 | 3 |
| Play/Play ohne Warmup | 710 | 9.950s | 71.36 | 9.68 | 12.270 | 18.612 | 34.833 | 217.296 | 3 |

Die zwölf Intervalle >33.33ms und drei >50ms/>100ms sind in beiden Fenstern tatsächlich enthalten, 62 >16.67ms. Exakte gleiche Frame-ID/Phase/elapsed/gap-Identität von CSV und Chrome-Marker; für jede ausgewählte Zeile wird das Intervall zwischen vorheriger und aktueller tatsächlicher Marker-Startzeit genutzt. Keine Uhrschätzung anhand fremder Logs.

| Frame | Last-to-Last | Main Update | game_decor_tick (main) | **game_road_patch (main)** | Main PostUpdate | Render CPU Thread | Snow Worker Compute |
|---|---:|---:|---:|---:|---:|---:|---:|
| 281 | 214.720 | 203.873 | 201.765 | **194.215** | 7.752 | 6.793 | 0.193 |
| 320 | 215.223 | 205.054 | 203.429 | **196.496** | 7.894 | 6.589 | 0.202 |
| 411 | 217.296 | 206.781 | 205.397 | **198.114** | 7.739 | 6.096 | kein überlappender vollständiger Span >=0.1 |

Millisekunden; inklusive überlappende CPU-Wandintervalle, nicht exklusiv summieren. Der tatsächlich nativ instrumentierte `game_road_patch` belegt bei allen drei Spitzen ~95–96% des zugehörigen Main-Update-Intervalls. `game_snow_paired_prepare` 0.274/0.202/0.155ms und `game_object_frost_sync` 3.966/3.802/3.854ms in denselben Fenstern. Kein Befund einer GPU-Zeit: Render ist nur die CPU-Lane, die gleichzeitig laufen kann. Der frühere grob gefilterte Capture `a38851e5` beobachtete ähnlich drei ~210ms Update-Spitzen; das ist eine unabhängige qualitative Reproduktion, keine A/B-Beschleunigungsmessung.

**Konkrete nächste Änderung:** `examples/forest_planet_global_play.rs::install_native_road_patch` ist die nachgewiesene Blockierstelle. Der Scope beinhaltet (i) `GlobalDecorBridge::{pending_presentation,project_presentation}` -> `global_decor_runtime::project_chart` -> `preview_global_layout::project_patch`, aktuelle komplette Projektion mit erneuter Erzeugung prozeduraler Pflanzen, anschließend Filter auf bereits publizierte IDs; (ii) `preview_global_roads::road_mesh` nur bei echter `road_revision`-Änderung; (iii) `global_materials::Painter::habitat` nur bei `habitat_revision`-Änderung, realer 1024²-Stempel und ggf. einmalige Biome-Palette; (iv) neues Bevy-Mesh/Material und tatsächliche Ack. Der Capture allein trennt diese Teilkosten nicht. Folgemessung ggf. verschachtelte statische Spans für Projektion, Road-Mesh und Habitat-Stempel oder isolierte echte gleichwertige CPU-Scopes. Erst danach konkrete Verursacher optimieren: keine erneute all-patch prozedurale Pflanzen-Generierung, wenn bereits vollständige aktuelle begrenzte publizierte Anchors exakt projizierbar sind; alternativ authentisch gepinnte immutable Projektion/Mesh/Stempel-Kandidaten außerhalb Main-Update. Beim Wechsel die zuvor gültige Straße/Habitat-Karte behalten bis vollständige aktuelle Schlüssel-/Layout-/Terrain-/Owner-/Frame-Validierung und echte atomare Publikation; bei fremdem Owner/Split-Revoke alte Layer korrekt löschen. Keine falsche Ack, kein veralteter Split-Halbnachweis, keine veränderte Kollision/Vegetation/Art. Canonical Clip-/Sourcecell-/Anchor-ID-Äquivalenz und echter visueller Nachweis sind Tore; kein bloßer Road-Revision-Skip, keine pauschale Qualitätsreduktion.

Reproduzierbarer Offline-Befehl, ohne neuen Build/Spielstart (keine Ausgabe in den Archivbestand nötig):

```powershell
python -B tools/forest_perf/trace_play_stalls.py --trace "$run/chrome-cpu.json" --frames "$run/frames.csv" --limit 3
```

Das kleine Werkzeug verlangt vollständiges JSON und alle exakt passenden CSV-Anker, kontinuierliche echte Frame-IDs/Uhrdifferenzen nach erstem Play, gleiche Auflösung/Fokus/Present Mode. Es gibt offene Tail-Spans und SHA256 beider Eingabedateien getrennt an; keine fremden Uhren, keine geschätzten GPU-/Display-FPS, keine Addition verschachtelter oder paralleler Spans. Tatsächlicher oben genannter Capture reproduziert alle Zahlen; 37/37 Python-Tests grün (zwei neue Tests für frühe Spitzen/spätes Loading und Refusal bei unpassender Uhr/Fokus). Kein zusätzlicher nativer Run. 0 vollständige manuelle Pulse-Paare, 17 unvollständig, 1 multi-job/dupliziert laut `trace-witness.json`; E353-Kausalkette offen.

### E353 matched road CPU worker on/off diagnostic (same binary)

The native candidate `196dc451` reads `FOREST_ROAD_ASYNC=0` to keep the synchronous road mesh route; `1` enables the existing async route provided its actual native pool/source gates pass. Captures must use the **same pinned diagnostic EXE**, asset stage and manifest, source commit, private scripted cold-home route, requested graphics/window/present settings, telemetry choice, and bounded time/filter in both fresh run directories. The capture wrapper strips all inherited `FOREST_*` variables including a case-insensitive inherited road selector. Only the explicit `--road-async 0|1` reintroduces that variable. This option requires diagnostic + scripted cold-home + bounded 8–12s; unrelated overflow probe is rejected. As with the bounded cutoff, the pinned actual EXE must contain the reviewed native `FOREST_ROAD_ASYNC` literal; ordinary existing captures still leave the road environment unset. `capture.json` and `capture-result.json` record the **requested** road mode, not proof of actual execution.

```powershell
# Reuse one verified EXE + stage for both; run sequentially after preview closes.
$common = @('--mode','diagnostic','--exe',$traceExe,'--exe-sha256',$traceExeSha,
    '--commit',$commit,'--assets',$stage,'--asset-sha256',$stageSha,'--asset-source',$stageSource,
    '--scenario','Road worker matched cold-home','--settings','1280x720 AutoNoVsync fresh legacy Compact Solo',
    '--scripted-cold-home','--bounded-seconds','10','--profile-filter','coarse-native')
python -B tools/forest_perf/capture_native.py @common --run-dir $freshSyncRun --road-async 0
python -B tools/forest_perf/capture_native.py @common --run-dir $freshAsyncRun --road-async 1
python -B tools/forest_perf/compare_road_runs.py --sync $freshSyncRun --async $freshAsyncRun
```

Preflight can be used on each command (without creation/launch). A bounded normal native AppExit and `play_budget` cutoff are required, not manual exit, full-test timeout, trace-cap/overall safety cutoff or arbitrary crash. A flushed partial trace with explicit omitted open-tail spans may still provide diagnostic evidence; wrapper Exit2 remains a partial diagnostic, never a proof pass. Existing strict stage/EXE hash, trace parsing, source-marker and anchor checks are retained. The comparator additionally refuses every differing non-road capture metadata field (including future fields), missing explicit mode, unequal actual focused dimensions/present mode, inconsistent captured artifact/report identities or actual trace SHA, missing exact anchors/row count, or unproven execution route. Sync must have at least one actual complete positive-duration `game_road_mesh_cpu` and no `game_road_mesh_worker`; async vice versa. A requested mode with no real road change/worker therefore is **not** an A/B witness. Same metadata is not itself proof of equivalent environment load; keep other processes/settings matched, no simultaneous game or build, and report differences rather than claiming causality from one pair.

The comparator produces both complete post-first-Play windows (late loading included), no-warmup contiguous Play-only tails, exact anchored slowest overlap scopes and per-mode actual span counts. Different numbers of rendered app intervals are expected if speed changes; compare elapsed bounded windows and report their length/cutoff, not a preselected frame list or warmup-only mean. CPU-side inclusive overlap is not displayed FPS or GPU time. Synthetic Python regressions 41/41 PASS, including inherited flag sanitation, EXE chunk-boundary marker, mismatched non-road settings, actual span mode/window, and modified trace hash refusal. No native run, benchmark result, or release acceptance in this tooling assignment.

### E353 tatsächlicher gematchter Road-Worker-A/B-Nachweis (`890c07a0`)

**Nur das gültige Wave2-Paar:** `E:\lunar-cleaner-playtests\E339-core-takeover-20261230\E353-road-ab-890c07a0-wave2-{0,1}-20261231-225754688`, Comparator-Log `E353-road-ab-890c07a0-wave2.log` `COMPARE_EXIT=0` (erneut offline tatsächlich reproduziert). Identische gepinnte EXE `890c07a04ba400c62b43fe4b7a91f52abcbdfc9f`, SHA256 `af32e9a305cc617e9b03f7953bca2114329cc67fcebcb604c2d44ec635ea5bfc`; unabhängig verifizierter 967-Pfade-Assetstand `632e07bb85de6a4876f23d4a61d71a353d7f283f`, Manifest SHA256 `d3584468fd88c80b7b04d31a34e5251cf666ef9c6c9fdd645c948744fd4f4169`. Beide tatsächlichen frischen legacy Compact Solo Cold-Home-Probes mit demselben OPT2+Chrome-Trace-Binary, 1280x720 fokussiert AutoNoVsync, gleicher 10s-Cutoff/Filter ohne Telemetrie/Overflow; nur `road_async` 0/1 verschieden. Beide native Exit0, echte `play_budget`-Cutoffs (801/851 Play-Zeilen, 12901/12793ms ab Probe-Installation; je fünf offene Trace-Endspans ausgelassen, Wrapper Exit2 begrenzte Teilanalyse). Alle 869/919 CSV-Anker exakt zur tatsächlichen Trace-Uhr, keine Übergänge zurück zu Loading nach erster Play-Zeile. 36006/37921 tatsächlich abgeschlossene Spans. Trace SHA256 Sync `063644750759ccbc5360e10a5f9a5b0605615a1a8d759a45422f47879f85edb2`, Async `cffbc8886327d56619b298715c7b299ab23b1895715cd4efe90f49258d85de4f`; CSV SHA256 Sync `aadeb2bccee091dc35aa193620cf58fa073e4c9b8327336b8d8bd908b7efdf1c`, Async `17381da0d4d3832237b1d37c7fc3cb051bbe7ec8f88d2f7197647bb86c0d2bc8`.

| Vollständiges gemessenes Fenster ab erster Play-Zeile (ohne Warmup-Ausblendung) | Sync 0 | Async 1 |
|---|---:|---:|
| App-Intervalle / Wandzeit | 800 / 10.011s | 850 / 10.003s |
| App-FPS Mittel / 1%-Low | 79.91 / 11.39 | 84.97 / 33.98 |
| p50 / p95 / p99 (ms) | 11.377 / 17.409 / 25.697 | 11.232 / 16.692 / 25.829 |
| Maximum (ms) | **185.602** | **38.528** |
| >16.67 / >33.33 / >50 / >100ms | 53 / 4 / 3 / **3** | 43 / 2 / 0 / **0** |

Die drei echten Sync-Update-Stalls sind exakt zu den neuen verschachtelten CPU-Spans zugeordnet:

| Sync Frame | App gap | Main Update | Main `game_road_patch` | Main `game_road_mesh_cpu` | Habitat-Stempel | Projektion |
|---|---:|---:|---:|---:|---:|---:|
| 567 | 185.602 | 175.180 | 166.496 | **160.326** | 5.113 | 0.741 |
| 606 | 182.242 | 172.104 | 163.680 | **157.629** | 5.153 | 0.599 |
| 697 | 185.044 | 174.148 | 165.584 | **159.658** | 5.083 | 0.580 |

Sync insgesamt vier vollständige Main-CPU-Road-Mesh-Spans und null Worker (Startup 147.188ms vor erstem vollständigem Framefenster; drei oben). Async null Main-CPU-Road-Mesh-Spans und vier echte `game_road_mesh_worker` auf Async Compute Task Pool: Startup 156.375ms vor erstem vollständigem Fenster, danach 159.956/163.885/162.878ms über jeweils 16/16/15 App-Framefenster (561–576, 615–630, 722–736). **Das Rechenvolumen verschwindet nicht, es blockiert nur nicht mehr die Main-Update-Frames.** Maximaler Main-Road-Patch-Scope 166.496→6.290ms (Projektion max. 0.778→0.809ms, Stempel max. 6.339→5.611ms). Keine Nebeneinander-Addition inklusiver Eltern/Kinder oder paralleler CPU-Lanes; kein GPU-/Display-FPS-Nachweis. Ein einzelnes gleichartig gematchtes Kurzpaar zeigt die konkrete Hänger-Regressionsverbesserung, keine allgemeine Leistungszusage für alle Welten, HD/Koop oder Langzeit.

Verbleibende beobachtete Spitzen Async: Frame490 38.528ms mit nur 1.168ms Main Update, 6.588ms PostUpdate, 5.369ms Render-CPU; Frame542 36.244ms mit 25.107ms Main Update, Decor nur 0.248ms; Frame71 32.239ms mit 27.811ms PostUpdate, Object-Frost 7.008ms. Diese Zeitreste sind noch nicht vollständig attribuiert (kein Road-Scope als Ursache, keine erfundene GPU-Schlussfolgerung). Nutzerbeobachtung des Cursor-Flackerns ist separat ungeklärt; diese Script-Probe testet keinen manuellen Mausinput, keine vollständige Tool/HUD/Pulse-Kausalkette (beide `manual_stage_pairs_observed=false`).

**Nicht als Vergleich verwendete Fehlversuche:** vorherige Final-Stage `E353-road-ab-890c07a0.log` wurde bereits beim unveränderten unabhängigen Preflight abgelehnt: `Capture refused: staged asset differs: balancing.toml` (kein Spielstart). Danach separate pristine985-Stage (`E353-road-ab-890c07a0-pristine.log`, `...pristine-0-20261231-225723112`) mit Manifest `2d0e6b0bac5845358bb4bed0f6c8d269e6253b23ea0a8931123f4b3e73d7f0c0`, Quelle `dbcee9e4c3d7445f9a109d4312567e043649a58a`: nativer Startup vor Play abgebrochen, stderr `invalid explicit owner tree bank: "non-default nature package requires explicit verified owner tree bank; no legacy collision/anchors on HD bytes"`; Wrapper verweigerte unbekannten Nonzero-Exit. Kein Vergleich mit diesem Run, keine stillschweigende Freigabe des neuen HD-Assetstandes. Nur oben gepinntes, gültiges Wave2-Paar begründet die Aussage. E353 bleibt bis echter umfassender Laufzeit-/Input-/Bild-/GPU-/Koop-Abnahme offen.

### E353 exact V2 HD walk-frame offline diagnosis (`99a27969` schema)

`tools/forest_perf/analyze_road_walk.py` consumes the **actual native proof TSV** together with its own `native.log` and (for comparison only) `walk-launch.json`. It does not launch a game, create/copy screenshots, read real saves, or infer GPU milliseconds. Per-frame real Bevy `Time<Real>` deltas and pre-dispatch queue `dt` are separately summarized, not aligned by a guessed external clock. Camera/RenderLayer, road worker/ack, center, actual owner-foot, ground/snow/object, raw WASD/mouse/heat, script/manual latch, and confirmed body/heading/camera-forward remain distinct. The road and camera flags are post-update observations while the queue reflects the earlier same-frame input, so co-occurrence is a diagnostic association, not proof of exact intra-frame causation or actual pixel brightness. Longest consecutive episodes include frames and observed real-delta sum, not a reconstructed timestamp. Confirmed movement/net distance is independently recomputed from actual body positions and compared to the native rounded counters; camera/heading angle is the actual body-space change, not assumed mouse response. `physical_pre_script` is exactly the queued offer before the script, not a final admitted authority event; unpaused enabled non-script offers are summarized separately. Script forward=0.65 when `scripted_this && input_offered` is its known fixed contract, but exact resulting scripted yaw is **not recorded** by this schema. Raw mouse during capture-settle can be OS recenter, not proven human input.

```powershell
python -B tools/forest_perf/analyze_road_walk.py run --run $actualWalkRun
python -B tools/forest_perf/analyze_road_walk.py compare --sync $actualSyncRun --async $actualAsyncRun
```

Run prints the exact report even for missing/header-only/legacy-schema/insufficient evidence (Exit2, not accepted); malformed current rows refuse. `compare` requires genuine native sufficient auto-script terminal, actual start/observation/route markers and ≥20m traveled/net, ≥20 forward offers, ≥2 actual road revisions, no manual interaction, completed screenshot witness without missing captures, same actual route, initial body/heading/camera direction, screenshot extent, and identical recorded non-road launch metadata (build/exe/stage SHA, exact selected V2 HD Solo settings and same asset root; unique private slot, absent save). It does not rehash the already-recorded distant artifact stage or prove screenshots visually acceptable. A manually mixed walk or a script that never really begins cannot be promoted. Raw-only unavailable inputs and independent camera loss are preserved in diagnostic output; no road-pending coincidence is treated as a causal result. No scripted movement frames are invented.

Existing actual `35c2748c` V2 HD runs: `road-walk-35c2748c-medium-1-20261231-231115858152` header-only older schema, native terminal `sufficient=false reason="total proof deadline" frames=0 distance_m=0.000 input_offered=0`, only final screenshot 2560x1369; `...medium-0...` zero-byte TSV, no native RESULT. Analyzer both Exit2, true lack of data, no A/B. 44/44 Python tests green including current strict data/clock/confirmed-body consistency, independent road-vs-camera loss, missing/legacy/insufficient and mixed/mismatched capture refusal. No new native/Cargo/GPU run. The corrected probe still needs a fresh actual walk capture.

### Bounded real V2 HD Solo walk timing (separate from visual proof)

The `FOREST_ROAD_WALK_PROOF=trace` review-only mode must use the exact same actual selected V2 HD local Solo stage, ordinary 500k economy, valid route and admitted scripted forward queue as the visual walk. It suppresses screenshot capture and verbose camera/TSV output. No ordinary menu, player slot, save, shipping or other proof is modified. Use the independent real native `ROAD_WALK_TRACE RESULT` (valid route, no manual input, actual body progress) and the bounded probe terminal; `visual_proof=false` is intentional. A 10s sample is not a full-route/visual acceptance.

Use a normal, non-Shipping, **non-Chrome-feature** build first. The launch wrapper must verify pinned executable, asset manifest and actual stage, existing exact selected V2 HD profile flags, local scope, unique fresh user-home `road-walk-*` run directory, absence of the private slot and all outputs, and identical video settings (last actual walk used 1280x800). Keep the previously verified 500k staged economy; the actual native walk installer independently validates it. Explicitly unset inherited Chrome/other proof/asset trials and launch from the fresh private run directory, not the repo:

```powershell
$env:FOREST_ROAD_WALK_PROOF='trace'
$env:FOREST_PERF_BOUNDED_SECONDS='10'  # 8..12 only
$env:FOREST_PERF_FRAMES=Join-Path $privateRun 'frames.csv'
$env:FOREST_BOOK_PAGED_V2_SOLO_SLOT=Join-Path $privateRun 'fleet-v2.forest-globe-paged-extended-solo-checkpoint'
$env:FOREST_ROAD_ASYNC='0' # or exact explicitly selected candidate
Remove-Item Env:TRACE_CHROME,Env:FOREST_PERF_TRACE_MARKERS -ErrorAction SilentlyContinue
# Existing exact stage/role/size/ordinary settings and preflight still mandatory.
# Never run a Chrome-feature binary this way.
```

Only if screenshot-free normal app pacing still warrants attribution, use a separate `perf-chrome-trace` feature build with the same exact pinned profile and route. Set `TRACE_CHROME` to the **absent** absolute sibling `chrome-cpu.json`, `FOREST_PERF_TRACE_MARKERS=1`, and the reviewed `coarse-native` log filter from `capture_native.py` before process creation. Keep external process-time/file-budget guard, no GPU diagnostic, occlusion or other proofs. The Bevy log plugin opens its Chrome writer before the native frame-probe validator: the wrapper **must** preflight the absent exact output before launch, and a Chrome-feature executable must never be used for normal QA. Native soft limit is 96 MiB sampled every 100ms plus 60s overall; these are not hard quotas. Existing legacy Compact trace remains separate.

The actual first allowed scripted forward offer arms the timing window; `FOREST_PERF_HD_WALK_START app_frame=N` refers to the same actual CSV row (not guessed Bevy `FrameCount`). Compare contiguous CSV interval rows from N+1 through `FOREST_PERF_HD_WALK_CUTOFF ... app_frame=M`, including temporary loading/readiness-loss phases. The arm-row interval partly predates the sampling window and is excluded from pacing statistics. `walk_frames` includes the arm row; require M-N+1 rows, at least 30 actual samples, native `walk_budget`, actual route terminal `valid_route=true`, no unexpected save, and successful normal exit. In diagnostic mode use the same CSV marker anchors and exact native named spans for overlap; no displayed FPS/GPU inference. A failed/missing CSV row, unarmed deadline, file limit/read failure, native scene fault or manual interaction is diagnostic only. This contract does not silently alter the existing visual `analyze_road_walk.py` acceptance.

Source safety helpers: exact mode combinations, fresh sibling paths/slot, prior-output refusal and genuine cutoff bounds tested 3/3 with the literal extracted Rust helper/test bodies (no game or Cargo build). Integrated native metadata/build and actual measured sample remain pending.

### 2027-01-01: tatsächliche, geschlossene HD-Chrome-CPU-Diagnose nach Flimmerkorrektur

Gleicher expliziter lokaler Medium-V2-500k-Solo-Routenpräfix (RoadId(78108275263297)), sync=0, 1280×800 fokussiert, AutoNoVsync; Opt2 Build `42d5e4328a36d6ac2fad2c70fe11e8543479c217` (Rust-identisch zu `3959b136`, nur Dokumentation), EXE SHA256 `8e23bb09ea9b1ab86304e08ce15f9f4569bd0c93f810e3779c3428f6bb77defa`. Build Exit0 411.037 s. Native echter Arm Frame447, regulärer Budget-AppExit Frame1188, Exit0, keine externe Beendigung, trace 19,954,114 B; SHA256 `f29430c69448c14cb4ca7f9e42f41f4ac45906e0b00f65c8c7729794612d85f0`. CSV 66,083 B SHA256 `22b25f7d4c8a23433aae974850fa9f41e3e737241fe2b89fecd6ceccdaad7355`. 87,416 Events, 43,649 vollständige Spans, 1187/1187 exakte Frame-Anker, 5 offene End-Spans ausgeschlossen. Keine malformed/mismatch/orphan ends. 741 tatsächliche kontinuierliche App-Intervalle 448–1188 über 10.0109557 s: p50 12.805, p95 14.543, p99 28.660, max 115.695 ms; 4 >50 ms, 2 >100 ms. 21.340 m Weg /17.850 m netto, 679 angebotene, 1 initial blockiertes Eingabeframe, 12 Road-Key-Wechsel, 0 inaktive Weltframes/0 Gate-Wechsel, kein manueller Eingriff. Nur Timing-Präfix, keine vollständige Route/Bild- oder GPU-Freigabe.

| Exaktes App-Frame | App-Lücke | Dominantes CPU-Intervall | Tatsächlich instrumentierte Teilphase |
|---|---:|---|---|
| 870 | 115.695 ms | PostUpdate 108.186 ms | game_object_frost_sync 97.521 ms |
| 1009 | 106.803 ms | PostUpdate 99.222 ms | game_object_frost_sync 88.659 ms |
| 959 | 70.202 ms | Update 58.611 ms | game_decor_tick 56.847 / game_road_patch 45.773 / game_road_mesh_cpu 42.056 ms |
| 722 | 67.772 ms | Update 57.240 ms | game_decor_tick 55.576 / game_road_patch 44.374 / game_road_mesh_cpu 40.699 ms |

Die CPU-Render-Lane liegt in diesen Intervallen bei ca. 6–9 ms; keine Messung der GPU-Zeit. Keine kausale A/B-Zuschreibung des Trace-Overheads: derselbe normale 3959-Build ohne Screenshot/Chrome hatte p95 13.989/p99 28.115 und vier >50 ms, max87.581. Die Diagnose weist jedoch sämtliche vier größten Hänger direkt den oben genannten realen CPU-Systemen zu. Unterphase innerhalb des Objektfrosts noch nicht bewiesen: reale Mark-Revision 0, ca.495–500 Vegetationskappen/386–438k cap-Vertices, keine Building-Reads/Dächer im Lauf. Vegetations-Quellgeometrie-Wiederverwendung und Straßen-Algorithmus separat optimieren ohne optische/physische Genauigkeit oder bisherige Null-Flimmer-Korrektur zu opfern; anschließend echten normalen Lauf und gezielt die Trace-Unterphasen erneut messen. Beleg lokal: `E353-hd-chrome-42d5e432-native.log`, private Laufkennung `road-walk-42d5e432-medium-chrome-20270101-002608219553` (chrome-cpu.json, frames.csv). Strikter Offline-Parser bestätigt tatsächlichen Exit, Archivgrößen und alle 741 Intervalle; 49/49 Python-Tests auf Agent-Branch `d5616197`.


### 2027-01-01: closed post-plasma walk trace, and a distinct continuous-heat regression

Offline inspection only; no new native run, no product acceptance. The actual
closed Medium V2 local Solo trace `road-walk-ed82aa96-medium-chrome-20270101-015659686`
is pinned to source `ed82aa9631d0c8f8b020112acac30d558d98bb1e` and diagnostic
EXE SHA256 `5bc69d27e8f4976a852242f7daa1d6a15593158cf9b1000286bf319c6169dfbc`,
the same Rust as the scoped normal two-plasma proof. Exact stage manifest SHA256
`2d0e6b0bac5845358bb4bed0f6c8d269e6253b23ea0a8931123f4b3e73d7f0c0`.
Private run receipt and real aggregate `E353-post-plasma-chrome-ed82aa96-native.log`:
normal native Exit0, no external kill, trace 48,651,873 B SHA256
`e205a3223d6073584fabc3ff69322d14dce681796ad5a45d0c8e6067da7452a0`,
CSV 68,787 B SHA256
`7782b482e1566a24fb8decffa60c2b647dd46ecd39c30d9d32cecfe11688ee18`.
Exact 1235/1235 CSV/trace anchors; 209,820 events, 104,851 complete spans, five
open end spans omitted; no malformed/mismatched ends. The strict armed-window
parser returned `valid_bounded_route_prefix_app_timing_only`.

Armed same-road prefix `RoadId(78108275263297)`, frame 482 arm, 1236 cutoff:
754 contiguous actual intervals (483..1236), 10.0105425 s, 1280x800 focused
AutoNoVsync, 75.321 app-FPS, p50 12.7565 / p95 14.3459 / p99 28.1359 /
max 72.9833 ms, four >50 ms and zero >100 ms. Real movement 21.360 m /
17.861 m net, 691 offers, one blocked, 12 road-key changes, zero gate changes
or inactive world frames; no manual input, `route_complete=false`,
`visual_proof=false`. Compared with prior 42d5 Chrome diagnostic (max 115.695
ms), this run has smaller observed worst tails; not a controlled attribution
of improvement. The normal same-source post-plasma walk (no Chrome) remains
the separate pacing result.

Use the opt-in exact subphase filter on this already closed trace:

~~~powershell
python -B tools/forest_perf/trace_play_stalls.py --trace "$run/chrome-cpu.json" --frames "$run/frames.csv" --limit 4 --include-frost-subphases
~~~

| Actual app frame | Gap (ms) | Main CPU parent (ms) | Exact nested bottleneck (ms) |
|---|---:|---|---|
| 1055 | 72.9833 | PostUpdate 65.6084; object frost sync 54.6238 | Building frost coatings 41.0552 (sync 41.0868); veg caps 11.5725 (derive 9.7175, source exposure 5.2512, instance surface 4.3954) |
| 914 | 72.3044 | PostUpdate 64.8724; object frost sync 54.1692 | Building frost coatings 40.6854 (sync 40.7195); veg caps 11.3777 (derive 9.7542, source exposure 5.0838, instance surface 4.5982) |
| 1006 | 68.4582 | Update 56.6901; decor 55.0115 | Road patch 42.4530; main road mesh 38.7285 |
| 763 | 65.1988 | Update 55.4737; decor 53.8512 | Road patch 41.5897; main road mesh 37.9427 |

These are exact same-frame inclusive CPU spans; never add parent to child or
parallel spans, never infer GPU time, frame presentation or user-visible FPS.
Render-thread CPU spans in those tails were 6.246..7.9764 ms. Object coating
publication is now specifically implicated in the walking tail, with cap
derivation a secondary cost. The two road tails had each frost subphase under
1 ms. The new flag preserves ordinary reporting and anchor checks; 50/50
offline Python tests pass, including clipped overlaps, nested spans, rejecting
foreign-process subphase attribution, and retaining the default filter.
Actual closed trace replay reproduced the table using the flag.

**Separate actual continuous-heat failure:** The real interactive 1c67b8dc
session produced 44 logged preview-audio starts: one Atem impulse and 43
Lava-Gun continuous-loop starts (only two explicit stops). Its stderr log
(68,620 B; SHA256
`9e28538972445547bf620554957cdf2f11f092cfb31710b8f14c3bcf2ebc4c95`)
has 41 contour retries and 41 matching recovered attempt-2 events, all
chunk 18185; local frontier 2..29 and 31..43. Each retry has exactly eight
Work-deferred triangles, zero deferred due to neighbor, mesh or complexity;
last retry was 102/110 exact. Near the end it repeatedly took about
0.16..0.19 s from retry to recovery. No panic or ERROR in that log; actual
window closed normally. User recording independently shows full-screen
visibility dropout during sustained Lava Gun use. Audio starts are not
positive heat receipts, and logs alone do not prove which rendered frame
dropped. The count proves repeating transient refinement, not a hard mesh
capacity exhaustion. Retaining last actually drawable geometry through new
frontiers is a separate correctness gate from reducing CPU walk tails.

The earlier exact 1c67b8dc normal native Plasma control passed two configured
receipts, zero blank of 534 gameplay frames, 308 strict-action physical-wait
frames and 5 real pending motion/look offers totaling 0.2009 m / 0.05805 rad;
source, area and clock unchanged while the motion-only permit was active.
That was a bounded two-receipt control, actual initial chunk 18186, both
18186/18185 atomic seam publications, not proof for every tool, sustained
inputs, every chunk or Koop.

**All-tool regression matrix, current evidence (no new acceptance):** every
one of the 14 authoritative catalog IDs in `preview_economy.rs` and
`global_equipment_wire.rs` must produce a positive confirmed real receipt
under ordinary tool admission, not merely audio or a button press.

| Catalog ID | Mode | Current relevant evidence |
|---|---|---|
| atem | direct interval | one interactive audio start only; sustained/repeated proof open |
| feuerstock | direct interval | open |
| feuerzeug | direct continuous | open |
| sturmfeuerzeug | direct continuous | open |
| bunsenbrenner | direct continuous | open |
| unkrautbrenner | direct continuous | open |
| doppel_unkrautbrenner | direct continuous | open |
| flammenwerfer | direct continuous | open |
| grosser_flammenwerfer | direct continuous | open |
| lava_gun | direct continuous | real visibility failure, must reproduce and fix |
| lavawerfer | configured delayed effect | open |
| plasmapistole | configured delayed effect | open |
| plasmagewehr | configured delayed effect | two-receipt control only; repeated/moving proof open |
| plasmawerfer | configured delayed effect | open |

Test fresh local V2 HD Solo configured-heat coverage, real purchase/equip and
positive canonical change for each exact ID; use genuinely repeated inputs
for interval/configured sources and sustained admitted input for continuous
sources, including movement/look and release. Require actual frame-by-frame
camera/layer continuity through refinement and a final real publication
witness, not a static ready flag. Distinguish stale-pending visibility from
strict-action collision/support eligibility. Retain prior geometry only in
its valid world/frame/scene envelope, no weakened authority, duplicate
credits or invented readiness. Record physical/time/receipt witnesses while
pending; no screenshots or final visual acceptance inferred from a trace-only
test. Use isolated fresh slots when prior large-area receipts would leave no
valid frozen contact for the next tool. CPU-only / GPU native acceptance and
other scope (LOD, save, Coop) are independent.
