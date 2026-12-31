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
