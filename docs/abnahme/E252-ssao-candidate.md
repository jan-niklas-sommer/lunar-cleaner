# E252 - expliziter High-SSAO-Kandidat (keine native Abnahme)

Standard bleibt unverändert: `CozyOptions::ssao_verified=false`, SSAO aus. Auch High aktiviert den Effekt ohne explizites Experiment nicht. Keine neue Kamera, Lichtquelle, Zeitquelle oder eigenes AO-Rendering. Die bestehende aktuelle E235/264-Himmelsfarbe und `CozyRig` liefern die billige kohärente farbige GlobalAmbientLight-Füllung (kein IBL/Reflexionsprobe- oder SSGI-Claim).

**Quelle:** Lokal vorhandene gepinnte Bevy 0.20.1 `bevy_pbr/src/ssao/mod.rs` aktiviert SSAO nur ab `RenderDevice.limits.max_storage_textures_per_shader_stage >= 5`, verlangt Depth+NormalPrepass und Msaa::Off; `bevy_anti_alias/src/taa/mod.rs` benötigt Depth+MotionVectorPrepass, TemporalJitter/MipBias und History Reset bei echten Cuts. Die Rendererressourcen werden in Bevy `RenderResources::unpack_into` auch im Main World bereitgestellt. Kein GPU-Modellname/Hersteller als Ersatz für tatsächliche Gerätefähigkeiten.

Die **explizite** native `FOREST_SSAO_CANDIDATE=1`-Variante prüft das wirkliche RenderDevice/RenderAdapter (Compute, fünf Storage-Textures, Bevy tatsächlich gewähltes R16Float/R32Float mit Device-features und Filterbarkeit/Storage-Write, R32Uint, Hilbert-R16Uint) einmal je tatsächlicher Ressourcenänderung. Bei fehlender Unterstützung bleibt normale High-Darstellung ohne SSAO. Der separate undurchsichtige Capability-Token erlaubt ausschließlich den unbewiesenen Kandidaten über denselben `configure_camera`-Kern; `ssao_verified` wird nicht gesetzt. Aktuelle sichtbare Perspektivkamera, echte Session/Pose/Objekt-/Snow-Readiness und Viewport mindestens 16x16, maximal Device-Grenze sind erforderlich. Keine UI-Zweitkamera oder unbekannter Guest-Fallback. Auf High verwendet der bestehende kontaktnahe SSAO-Radius .42 m / Thickness .16 und Medium (8 spp) mit TAA als begrenzten Qualitätskandidaten, keine hohe Ultra-Budgetvermutung.

Die Kandidatenkomponenten werden nur bei einer Aktivierungsänderung an der bestehenden Kamera gesetzt. Niedrigeres Profil, Menü, Garage, fehlende aktuelle Szene/device/viewport entfernen die experimentellen Komponenten und stellen den aktiven normalen Cozy-MSAA-Preset wieder her; zuvor vorhandene Jitter/MipBias und Prepass-Komponenten bleiben erhalten. Nur die vom Kandidaten eingeführten Prepass-Komponenten werden zurückgenommen. Tatsächlicher Wechsel von Welt/Binding/Scene-Generation/Viewport, große Body-Camera-Cuts, extreme Frame-Ursprungs-/Basiswechsel und Wiedereintritt setzen TAA-History zurück. Normale kleine Floating-Origin-Schritte werden nicht blind jedes Frame zurückgesetzt. Native Motion-Vector-Qualität, Cap-/Flora-LOD-Wechsel, transparente Effekte und mögliches Ghosting bleiben echte Prüfgates.

## Nächster einzelner nativer QA-Lauf auf Lasses Rechner

Vorhandene genau aktuelle geprüfte Asset-Stage und dieselbe aktuelle native Example-EXE verwenden; kein zweites parallel laufendes GPU-Fenster, kein HD-Bankwechsel. Beispiel in PowerShell mit den **tatsächlichen** vorhandenen Pfaden:

```powershell
$env:FOREST_ASSET_ROOT = '<bereits unabhängig verifiziertes candidate-assets>'
$env:FOREST_FIELDBOOK = '1'
$env:FOREST_FIELDBOOK_EXTENDED = '1'
$env:FOREST_WEATHER = '1'
$env:FOREST_VISUAL_PROFILE = 'high'
$env:FOREST_SSAO_CANDIDATE = '1'
& '<die aktuelle forest_planet_global_play.exe>'
```

Neuen isolierten QA-Spielstand im Feldbuch auswählen (keine echten Saves überschreiben). Erwartete Geräte-/Eigentümer-Logs `E252_SSAO_CANDIDATE_DEVICE`, `E252_SSAO_CANDIDATE_ON` bzw. `..._REFUSED` sind nur Vorbedingungen, kein GPU-PASS. Einen tatsächlich aktuellen Wald/Baumfuß, Hauswand/Ecke, Kontakt mit Schnee, Kamera-Gang einschließlich Rebase und Menü/Wiedereintritt betrachten; native SSAO-Passdiagnostik/GPU-Zeit und keine TAA-Trails/Flackern belegen. Im vorhandenen Grafikmenü auf Balanced und zurück High wechseln (gleicher Prozess), prüfen, dass SSAO/Prepasses/TAA wirklich entfernt bzw. neu gebunden sind und normale MSAA zurückkehrt. Ungeeignetes Ergebnis nicht freischalten. Umfangreichen Benchmark bündeln. Einzige eigene Prüfung in dieser Runde: statischer Quell-/API-Abgleich; kein Build, Spielstart, GPU-Lauf oder Test.
