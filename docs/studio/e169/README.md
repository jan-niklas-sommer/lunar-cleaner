# E169 — Atmosphärenhimmel und Polarnacht

## Modulgrenze
`src/studio/sky/mod.rs` ist ein reines, opt-in Bevy-0.20.1-Darstellungsmodul. Das Paket registriert weder Weltuhr noch Wetter-, Schmelz-, Save-, Netzwerk- oder Audio-Logik. Die Kernteams E126/E127 liefern ihre validierten Daten. Sichtbarer Himmel und Beleuchtung sind bewusst getrennt: das Modul stellt eine unverbindliche Lichtprobe zur Verfügung, greift aber **nie** auf bestehende DirectionalLight, GlobalAmbientLight, Skybox, Kamera-Layer, Exposure oder Nebel zu.

Integrator:
```rust
use sky::{SkyInput, SkyPresentation, StudioSkyPlugin, SKY_LAYER};
app.add_plugins(StudioSkyPlugin);
// Entschieden und gesetzt vom Kamerabesitzer; keine automatische Aufnahme von Minimap etc.
let layers = existing_camera_layers.with(SKY_LAYER);
// Als Resource: presentation.enabled = visual_sky_enabled;
// presentation.input = SkyInput {
//     radial_up: radial_normal_world,
//     east_hint: meridian_tangent_world,
//     latitude_deg: geo_latitude,
//     sun_elevation_deg: solar_elevation,
//     sun_azimuth_deg: solar_azimuth,
//     day_phase: local_day_fraction,
//     motion_phase: supplied_visual_cycle,
//     intensity: brightness, clarity: atmospheric_transmission,
//     aurora_intensity: supplied_aurora_amount,
// };
// presentation.reduced_motion = accessibility_option;
// let suggested = presentation.input.lights()?;
// Kernteam darf bestehendes Key-/Ambient-Licht explizit mit diesen relativen
// Multiplikatoren färben. Schaltet man den Adapter ab, dessen Baseline restaurieren.
// Das Sky-Modul selbst verändert diese Ressourcen in keinem Modus.
```

- Positiver Azimut dreht von Norden Richtung Osten. Die geographische Breite und Sonnenhöhe in Grad, von -90 bis +90. Zyklische Eingangsphasen sind stetig über die Zyklusgrenze; lokale Tagesphase 0=Mitternacht, 0.5=Mittag. Exakte tangentiale Up/East-Angabe funktioniert selbst am Pol und auf einem rebaseten Weltursprung. East wird orthogonalisiert, ein paralleler/degenerierter Vektor oder NaN wird abgelehnt: keine heimlichen Default-Frames.
- Der Shader hat eine native, kleine reverse-Z Vollbild-Dreiecksfläche hinter der Geometrie, keine weltgroße Kuppel, UV-Naht oder sich mit der Kamera verschiebende Textur. Aktive Perspektivkamera nutzt Layer 29 (vor Start konfigurierbar), sonst existiert der Pass nur unsichtbar. Er funktioniert in HDR/Forward und überlässt das Tonemapping dem normalen Renderpfad. Tonemapping/Exposure können der Produktkamera entsprechen. Kein neuer Schattenpass, kein Z-Fighting mit Terrain, keine Sky-Textur.
- Farbregie: tagsüber klare frische Cyan-/Blautöne und sanfte, milchige Horizontaufhellung; warmes Pfirsich-/Bernsteinband am echten Sonnenhorizont; polar-kaltes tiefes Blau mit zarten türkisen Vorhängen und lila ausdünnenden Spitzen. Keine plötzlichen Weißblitze. Weich auslaufende Vorhänge und optisch dünne atmosphärische Wolkenstriche werden aus Kugelrichtungen statt Kartenkoordinaten gebildet. Feste Sternrichtungen rotieren stetig aus dem gelieferten Tag um die planetare Polachse. Die reduzierte Bewegung friert die dekorative Phase (Aurora/Wolkendrift) ein, ohne die vom Host gelieferten echten Solarwerte einzufrieren.
- E176: kann optische Transmission/Clarity und Intensität aus dem Wetteradapter variieren; tatsächliche Niederschlags- und Nebelpasses, Blitze, Qualitätsstufen gehören E176. Kein zusätzliches Wetter hier. E180: kann die bereitgestellte Tageszeit/Wetterwerte aus derselben externen Quelle übernehmen, keine Audio-Engine hier. E189 registriert die fertigen Module, E191 nimmt das Produkt ab.

## Eigenprüfung / native Szene
```powershell
cargo test --example studio_e169
cargo build --example studio_e169
$env:WGPU_BACKEND='vulkan'
cargo run --example studio_e169 -- C:/<new-absolute-proof-folder>
python tools/studio/e169/review.py --raw C:/<same-proof-folder> --archive C:/<new-archive-folder> --ffmpeg C:/<existing-ffmpeg.exe>
```
Headless Bevy/Vulkan, echte Bildausgabe auf 1280×720-Textures. 17 native vorhandene GLB-Ladevorgänge. Eine geerdete Kamerakomposition auf einem echten Kugelkörper rotiert von Äquator zur exakten Pol-Orientierung; derselbe Orts-/Sichtbezug für die jeweiligen 49 Tagesphasen. Der Polar-Tag nutzt für die Probe Winterdeklination von -17° (tatsächliche Polarnacht), der Äquator zeigt Morgen, Tag und Dämmerung. 25 Phasen eines 360°-Polarpans über die Peilnaht, Freeze-A/B bei identischer Tagesphase; zwei identische OFF-Bilder und Replays mit unveränderten Baseline-Rig-Feldern. Benchmarks OFF/ON/OFF-Replay jeweils 120 echte headless Frame-Zeitintervalle ohne Capture in der Messphase. Das ist eine native Vorschau und lokale Regressionsmessung, **kein** realer E191-Gameplay-Lauf oder isoliertes GPU-Profiling. Der Adapter fürs Licht befindet sich ausschließlich in der Beispielszene. Kein vorweggenommenes E226-Terrain: die Kugel/Thaw-Fläche ist nur kontrollierte optische Probe.

## Herkunft / Lizenzen
- Eigene Shader-/Palette-/Beispiellogik, keine übernommenen Bildtexturen oder fremden Figuren.
- Bevy 0.20.1, vorhandener Projektstand: die tatsächliche installierte, gepinnte Dokumentation von Material, AsBindGroup, Kamera(View) und Bevy-Skybox-Richtungsrekonstruktion dient als technische Referenz (Bevy MIT/Apache-2.0; https://github.com/bevyengine/bevy).
- Referenz E226: [Garden of the Sea (IGN-Screenshot)](https://sm.ign.com/t/ign_za/video/g/garden-of-/garden-of-the-sea-official-nintendo-switch-trailer-wholesome_xyam.1200.jpg), nur Farbstimmung und weiche Lesbarkeit, kein Spielasset daraus.
- Native Probe nutzt bestehende E92 Nature-Modelle gemäß assets/nature/manifest.toml (u.a. Quaternius, CC0; jeweilige Einzelnachweise dort) und das originale Projektfahrzeug models/transport/g_klasse.glb. Keine neuen Downloads/Lizenzen.

## Abnahme
**PASS der eigenständigen Bevy-Probe R5 am 27.12.2026.** Noch keine E191-Produktintegration.

### Von der ersten Sichtprobe zur fertigen Farbregie
[Direkter Vorher/Nachher-Vergleich (R3/R5, unveränderte Kamera, Zeit und vorhandene GLB-Positionen)](proof-r5/comparison-r3-r5.jpg). R3 war noch entsättigt, Wolken verwaschen und das Gelände in der Dämmerung beinahe schwarz. R4/R5 erhöhen das Blau und die Wolkenkontur, machen das Sonnen-Keylight wärmer und die optionale ambient fill lesbarer. Polarnacht bleibt dunkelblau, erhält deutlich konturierte, weich auslaufende türkis-grüne und violette Vorhänge sowie weniger, feinere Sterne. Das Vorhandensein des Lichtadapters in der Probe ist explizit: er setzt keine neuen Spielwerte und ist nicht Teil des Hintergrundplugins.

[Kontaktbogen](proof-r5/contact.jpg) · [Äquator-Tag (49 reale Render-Samples)](proof-r5/eq.mp4) · [Polarnacht (49)](proof-r5/pole.mp4) · [360°-Polarkamera (25)](proof-r5/pan.mp4). Die Clips bestehen aus den tatsächlichen 1280×720-Frames, als 12-fps-Zeitraffer in Original-Reihenfolge; keine KI-Bilder, kein Morphing, keine Zwischenframes. 17/17 vorhandene Modelle und ihre Abhängigkeiten geladen, 127 vollständig bereite Screenshots (keine leeren gespeichert), 130 Fälle inklusive Benchmarks abgeschlossen. Bei allen ON-Samples tatsächliche Himmelsvarianz, bei allen Samples sichtbare Boden-/Objektvarianz. Die ursprüngliche R4-Warmstartprobe enthielt zwei echte **nicht bereite**, blanke Frames; verworfen, nicht als Abnahme benutzt. R5 verlangt Realzeit-Warm-up (2 s am ersten OFF/ON), geladenen Zustand und sichtbare Meshes, prüft die tatsächlichen ScreenshotCaptured-Pixel und wiederholt fehlende Renderbereitschaft am unveränderten Phaseneingang. Unabhängige CPU-Nachkontrolle ist ebenfalls bestanden.

### Technische Bild-/Stetigkeitsprüfung
| A/B (unkomprimierte native PNGs) | RGB-MAE von 255 | Befund |
| --- | ---: | --- |
| [OFF vorher](proof-r5/off-before.jpg) / [OFF nachher](proof-r5/off-after.jpg) | **0** | Pixelidentisch, unveränderte vorhandene Skybox und Baseline-Beleuchtung |
| [Stillstellung a](proof-r5/reduced-a.jpg) / [Stillstellung b](proof-r5/reduced-b.jpg) | **0** | Identische Pixel bei unterschiedlicher gelieferten dekorativen Phase; Tageszeit gleich |
| Äquator 0% / 100% | **0** | Nahtloser Tagesübergang |
| Pol 0% / 100% | **0** | Nahtloser Tagesübergang |
| Kamera 0° / 360° | 0,000166 | Nur 0,0131 % minimale Pixelabweichung beim Rundumschwenk, keine sichtbare wandernde Naht |
| Äquator Mitternacht/Mittag, obere Sky-ROI | 140,99 | Deutlich unterscheidbare Tagesfarben |

Die Testszene behauptet nicht, dass die Sonne innerhalb einer Polarnacht aufgeht: am exakten Pol bleibt die Sonnenhöhe bei -17°, ihre Peilrichtung wandert. Die 49 Äquator-Samples (30-Minuten-Abstand der gelieferten Uhrzeit) haben die stärksten natürlichen Himmelsfarbänderungen bei Morgen/Abend; der obere ROI-MAE je 30-Minuten-Schritt beträgt bis 68,95/255, Median 0,548. Pol-Median 0,849, maximal 1,072. Diese Zeitraffer-Zahlen sind **keine angeblichen Echtzeit-Einzelframesprünge**. Smoothstep-/periodische Shaderfunktionen und Licht-Sampling sind stetig; der Unit-Test prüft die ganze Sonnenhöhenkurve in 0,1°-Schritten. Produktadapter soll E126-Werte ebenfalls stetig pro Frame liefern. Die 360°-native Rotation einschließlich Polarbandauslauf und Wiederantritt ohne UV-Kanten wurde visuell geprüft.

### Lokale Performance
RTX 5080, Vulkan, Windows 11 / Ryzen 7 9800X3D, 1280×720, identische Kamera, Welt und **identisches** Baseline-Licht in allen drei Durchläufen. Je 90 Warm-up-Frames und 120 gemessene reale headless Update/Render-Intervalle ohne Screenshot-Capture:
| Zustand | p50 ms | p95 ms |
| --- | ---: | ---: |
| OFF | 2,396 | 3,110 |
| ON | 2,303 | 3,161 |
| OFF Replay | 2,429 | 2,979 |

Kein belastbarer Performance-Nachteil außerhalb der kleinen Run-to-Run-Schwankung in dieser Probe. Kein Speedup-Claim, keine isolierte GPU-Zeit und keine allgemeine Spieler-FPS-Garantie. Ein Hintergrund-Draw aus drei Vertices, keine atmosphärischen Texturen, keine neue Sichtbarkeits-/Schattenmap, sechs Vec4-Uniformfelder. E190/E191 messen den Verbund und die tatsächliche Produktkamera separat; bei erster Aktivierung muss der Kernadapter im Lade-/Menüablauf die Pipeline vorbereiten, bevor er die vollständige Spielansicht freigibt. Eine ausgelassene/noch nicht kompilierte Darstellung lässt das existierende Skybox- und Lichtsystem stehen. HDR/AgX ist nativer Prüfmodus; orthografische Kartenkameras und fremde Extra-Layer bleiben ausdrücklich nicht opt-in.

Build- und Testlogs (4/4 grün) und tatsächliche Quell-/Bild-/Binär-SHAs: [Provenienz](proof-r5/PROVENANCE.json), [Rohbildmessungen](proof-r5/metrics.json), [Bereitschaft](proof-r5/ready.json), [Eingabe-/Lichtproben](proof-r5/samples.csv). Bestehende EOS-Overlay-Manifestmeldung in Vulkan-Log, keine Projektasset-/Shader-/Pipeline-Fehler. Native Prüf-R5-EXE SHA256 93ADFD8A801B5919EC9D73B3617D8512E4A2FB015AA917226B662EEFF30ADCEF. Rohsequenz verbleibt extern; JPEG-Vorschauen und geprüfte kurze MP4s liegen im Repo. Subjektives späteres Produkt-Playtest-Feedback separat. Übergabe an E176/E180 und E189/E191 möglich.
