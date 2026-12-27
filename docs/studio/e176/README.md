# E176 – Kugelrelativer Wetterlook

## Vertrag und Integration
Reiner lokaler Darstellungsadapter, off per Default; kein eigenes Wetter-/Zonen-/Zeit-/Schmelz-/Save-/Netzwerksystem. E126/E127 liefern die Uhr, Wetterwerte, Wind und bestätigte Ereignisse, E191 integriert. E180 konsumiert dieselben gelieferten Werte für Audio, kein Ton/Mixer hier. Alle Maße sind optische Vorschauwerte, keine Spielbalance.

```rust
use studio::weather_fx::{StudioWeatherPlugin,WeatherPresentation,WeatherInput,WEATHER_LAYER};
app.add_plugins(StudioWeatherPlugin);
// Kamera-Adapter fügt WEATHER_LAYER zu den existierenden RenderLayers hinzu.
// WeatherPresentation.enabled = user_weather_option;
// WeatherPresentation.quality = GroundLow oder VolumeHigh;
// WeatherPresentation.precipitation = user_precipitation_option;
// WeatherPresentation.reduced_motion = accessibility_option;
// WeatherPresentation.reduce_flashes = accessibility_flash_option;
// WeatherPresentation.input = WeatherInput { origin_world,radial_up_world,
//     east_hint_world,camera_world,camera_right_world,camera_up_world,
//     wind_world_mps,visual_time_s,fog,snow,ice_rain,storm,thunder_flash,
//     exterior,shelters };
// let optic = weather.optics();
// E169-Kamera-/Lichtbesitzer multipliziert seine Baselines explizit:
// sky.input.clarity = base_clarity * optic.sky_clarity;
// sky.input.intensity = base_sky_gain * optic.sky_gain;
// key.illuminance = base_lux * optic.sun_key_multiplier;
// ambient.brightness = base_fill * optic.ambient_multiplier;
// Blitz selbst verändert damit nur den Himmel und Nebel; nicht den globalen Key.
// let request = weather.fog_view();  // Some(VolumetricFog) bei gültigem Außennebel
// Nur die ausgewählte Wetterkamera übernimmt/entfernt die eigene Fog-Komponente;
// bereits vorhandenes Kamera-Fog beim Abschalten vom Besitzer restaurieren.
// Markiere den existierenden geeigneten SunKey mit VolumetricLight (native Bevy-API).
```

- **Keine Eingriffe in vorhandene Lichter/Kameras** durch das Modul. Optische Faktoren sind reine Samples; OFF/Innenraum exakt neutral (Clarity/Gain/Key/Fill jeweils 1), Flash = 0. Die native Beispielszenen-Integration nutzt explizit E169s echte Sky-API, nicht einen zweiten Himmel. Die globalen Laufzeitressourcen werden nur vom jeweiligen Besitzer verändert. E176 entfernt beim Abschalten/Indoors nur seine eigene FogVolume-Entität und versteckt zwei eigene Niederschlagsmeshes; keine anderen Fremdvolumen anfassen. In Bevy 0.20.1 sind native FogVolume-Objekte für jede Kamera mit VolumetricFog sichtbar, nicht per RenderLayer filterbar. Der Produktadapter darf daher nur die gewünschten lokalen Wetterperspektivkameras opt-in schalten; Karten/Minimap bleiben außen vor. Keine Zusage zu unabhängigen gleichzeitigen Split-Screen-Wettervolumen.
- Ursprung und Up/East-Tangente sind im aktuellen Floating-Origin-Renderraum; wiederverwenden E169 RadialFrame. Eingabe-Prüfung auf endliche Vektoren, nicht degenerierte Achsen, gültige Intensitäten, Region und maximal acht Shelter. Region stabil über den Kamerapfad gewählt; Geometrie-Änderung regeneriert zwei kleine Texturen in bestehenden Handles. Kein Resampling von Gameplayzonen und keine eigene Zeit; reine Funktion der gelieferten Wetter-/Zeitwerte. Niederschlag driftet in Metern pro Sekunde, Weltperiodik mit Randfade verhindert abruptes kameraabhängiges Reseeding.
- ShelterBox ist eine AABB in lokalen Osten/Oben/Süden-Metern im gegebenen RadialFrame, nicht ein Collider oder eine gameplayrelevante Zone. Vollständige Quads mit konservativer Radius-Marge werden vor dem Aufbau ausgeschlossen, nicht nur der Mittelpunkt. Der Adapter liefert tatsächliche überdachte Volumen und setzt exterior=false für Innenkameras. Konservativ unterdrückt Innenmodus sämtliche lokalen E176-Effekte; das explizite spätere Durch-Fenster-Rendering externer Atmosphäre in einem getrennten View ist nicht Bestandteil dieses Tickets. Kein Niederschlag oder Blitz in der Innenkamera; die Außenkamera kann beim Blick auf den Unterstand ausgeschlossene Innenpartikel beobachten. Auch Fahrzeugkabinen können als Shelter eingegeben werden.
- Ein Host-Blitz ist ein extern gelieferter weicher Envelope 0..1. Das Modul glättet/beschränkt den optischen Gain auf höchstens 18 % relativ zum aktuellen Sturm-Sky-Gain; Nebelstreulicht erhält ebenfalls nur eine begrenzte optische Aufhellung. Keine selbst generierten Blitze, plötzliche Vollbild-Overlays, strobende Lichter oder Richtlichtänderung durch den Blitz. Reduce flashes macht den Flash-Wert vollständig 0. Reduced motion friert dekorative Drift/Partikelphase ein und reduziert die dargestellte Menge; keine Simulation angehalten.

## Zwei echte Nebelprofile (kein flaches Billboarding)
Die PBR-Bevy-Volumetrie wurde anhand der gepinnten 0.20.1-Beispielquellen fog_volumes / volumetric_fog (MIT/Apache-2.0) verwendet. Beide Pfade nutzen native perspektivische Tiefe und Schattensampling; Low ist ein bewusst eingeschränktes, kugelgebogenes Bodennebelprofil, High ein höheres dreidimensional strukturiertes Sturmvolumen. Sie werden bei identischer Kamera/Wettervorgabe verglichen, nicht durch unterschiedliche Kamera-Materialien gescheitert. Bodenhöhe wird als stabile Kugelwurzelformel aus bereitgestelltem Radius berechnet; keine neue Terrainlogik.

| | GroundLow | VolumeHigh |
|---|---:|---:|
| Native Raymarch-Schritte | 10 | 32 |
| Optische Obergrenze über Tangentenhöhe | 5,8 m | 24 m |
| Eigene R8-Unorm-3D-Dichtemaske | 32 × 20 × 32 = 20.480 B | 48 × 32 × 48 = 73.728 B |
| Harte Partikelkapazität (Schnee/Eisregen) | 280 / 220 | 900 / 650 |

Beide Masken haben reale Null-Dichte-Randtexel, stetige Höhen-/Randfades, prozedurale dreidimensionale Struktur und kleine zeitlich geglättete windgerichtete Drift. Es wird nur **ein** FogVolume gerendert, niemals beide Profile gestapelt. Keine eigenen Alpha-Nebelplatten über Boden. Native Volume-Pass muss opt-in von einer VolumetricFog-Kamera und vorhandenem VolumetricLight mit Schattenmaps gerendert werden; der Produktadapter konfiguriert das vor Nutzung. Der High-/Low-Vergleich umfasst bewusst unterschiedliche räumliche Nebelprofile, nicht nur die gleiche Dichte mit zwei Samplecounts.

Zwei begrenzte native Meshes statt Tausender Entities: Schnee aus weich gezeichneten hexagonalen Flocken, Eisregen aus schmalen, von physischer Wind-/Fallrichtung ausgerichteten transparenten Streaks. Nah-, Rand- und Bodenkontakt-Fades; kein Sudden-Spawning, wenn die nächste periodische Kopie ausgewählt wird. Quads überlappen keine Shelter; sie sind kein gameplayrelevanter Niederschlag, keine Ansammlung auf der tatsächlichen Schmelzmaske. Keine zusätzliche Schattenmap, kein GlobalLight-Mutation, keine fremde Textur.

## Reproduktion / native Prüfszene
```powershell
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_INCREMENTAL='0'
cargo test --locked --offline --example studio_e176 -j4
cargo build --locked --offline --example studio_e176 -j4
$env:WGPU_BACKEND='vulkan'
cargo run --locked --offline --example studio_e176 -- C:/<new-absolute-proof-folder>
python tools/studio/e176/review.py --raw C:/<same-proof-folder> --archive C:/<new-archive-folder> --ffmpeg C:/<existing-ffmpeg.exe>
```

Die Bevy-native 720p-Probe nutzt existierende E168-Lichtungsrezepte (E92 GLBs) und das originale Cessna-Modell (Ground-/Propeller-/Radanker), reale Kugel, farbige Eisbahn und einen geerdeten offenen optischen Prüf-Unterstand mit Trägern, Dach und sichtbarer warmer Lampe. Der Unterstand ist ausschließlich eine Testgeometrie, kein Ersatz für E153/Homebase. Die Kamera folgt einem extern geskripteten Anflug mit sichtbarem Schatten, Radkontakt und anschließender Bewegung am Boden. Das ist keine neue Flugphysik oder Spielszene. Gleiches Licht und gleiche Kamera innerhalb der A/B-Fog-Qualitäten; beispiel-eigener E169-Adapter steuert Key/Fill nur über reine Wettersamples. Zusätzlich Tests für OFF/Innen-ON/OFF, reduzierte Blitz- und Stillstellungs-A/B, Schnee-/Eisregen-Varianten und explizite Shelter-Ausschlusszahlen. Der native Ready-Gate setzt vollständige GLB-Abhängigkeiten, sichtbare Meshes, echte erste Pipeline-Aufwärmzeit und tatsächlich nicht-blanke Capture-Pixel voraus.

Native Leistungsprobe: Bevy RenderDiagnostics und echte wgpu TimestampQueries (E154-Bildgraph-Bracket-Pattern, gleiche Hardware und Szene, warm-up, ohne Screenshot-Aufwand in Messphase); Gesamtbildgraph und native volumetric_lighting GPU-Spanne werden getrennt dokumentiert. Keine fiktive GPU-Wertung aus Wallclock; CPU/Render-Frame-Intervalle separat. Userfeedback aus späterer E191-Produktintegration bleibt offen.

## Herkunft / Lizenzen
- Eigene Dichtemasken, Shader-/Partikellogik, API, optische Farben und Prüfszenen. Keine Downloads oder fremden Musik-/Bilddateien. Bevy gepinnt 0.20.1 (MIT/Apache-2.0) vorhandene Open-Source-Fog-Pipeline.
- E168 `assets/studio/nature/groups.toml`, tatsächliche E92-Pfade und ihre bereits dokumentierten Einzelnachweise unter `assets/nature/manifest.toml` (u.a. Quaternius CC0), keine neue Assetkopie.
- Cessna aus repo-eigenem `models/transport/cessna.glb`, geprüfte Anker und ursprüngliche Rechte in assets/models/transport/README.md. Kein Markendesignimport.
- E226-Referenz Garden of the Sea nur für höfliche kalte/warm akzentuierte Farben und klare Formen; kein Fremdasset davon.

## Abnahme
**PASS der eigenständigen nativen R3-Probe am 27.12.2026.** Hauptspieladapter/E191 weiterhin separat.

### Sichtabnahme
[Vorher/Nachher bei identischer Kamera und Wetterzeit](proof-r3/comparison-r2-r3.jpg): R2 war im Sturm noch zu sonnig. Die Revision reduziert über den **expliziten** Beispiel-Lichtadapter den Direkt-Key bei Bestandslicht-basierter Umgebungsaufhellung, zeichnet weichere Frostnebelstaffelung über Wald und Eis, erhöht die räumlich auslaufende Sturmfront und trennt Schnee und Eisregen sichtbarer. Keine willkürlichen globalen Blitzlichtmutationen. [Kontaktbogen aller Hauptansichten](proof-r3/contact.jpg), [echter Anflug und Landung bei zunehmender Sturmfront](proof-r3/flight.mp4) (73 echte gerenderte 720p-Samples bei 12 fps Wiedergabe, 6,08 s; keine interpolierten oder synthetisch erzeugten Frames). Die vorgegebene Flugbahn geht von 16 m über Grund bis zum Ground-Anker bei Sample 57, danach ausrollen; reale vorhandene Cessna-Rad-/Propelleranker im animierten Modell. Fog-Vorgabe steigt stetig von 0,14 auf 0,88. Im frühen Anflug sieht man die Waldgruppen, im dichten Nebel bleiben die näheren Silhouetten und Eisbahnkante lesbar. Keine behauptete neue Flugphysik oder fertig integrierte E226-Produktlandschaft.

[GroundLow ohne Niederschlag](proof-r3/ground-only.jpg) / [VolumeHigh ohne Niederschlag](proof-r3/volume-only.jpg) bei gleicher Position, Licht und externem Wetter: RGB-MAE 21,728 von 255; tatsächlich zwei räumliche Nebelprofile. [Schneeflocken](proof-r3/snow-only.jpg) und [Eisregen](proof-r3/ice-rain-only.jpg) sind getrennt erkennbar. Ausgebaute native Quads Low 158 Schnee/69 Regen; High 461/202 (deutlich unter den Maxima). In der jeweiligen Einzelvariante 592 Schnee/0 Regen bzw. 0 Schnee/383 Regen. [Außenkamera am Unterstand](proof-r3/outside-shelter.jpg) hat 29 ausgeschlossene Quads im Shelter-Test. Kein falscher Anspruch auf einen echten physikalischen Wettereinfluss auf Fahrzeug oder Boden: der Adapter verarbeitet rein visuelle Werte, die zentrale Schmelzmaske ist in dieser Fixture nicht vorhanden und ihre unveränderte Produktintegration gehört E191. Keine zentrale Spiellogik/Schmelzmaske wird importiert oder verändert.

### Technische Nullzustand-/Bildabnahme
| Vergleich echter Original-PNGs | RGB-MAE von 255 | Befund |
| --- | ---: | --- |
| [OFF vorher](proof-r3/off-before.jpg) / [OFF nachher, Host-Blitz vorhanden](proof-r3/off-after.jpg) | **0** | Pixelidentisch, native FogVolume/Partikel entfernt, Baseline-Licht und E169-Optik restauriert |
| [Innen OFF](proof-r3/inside-off.jpg) / [Innen ON](proof-r3/inside-on.jpg) | **0** | Pixelidentisch, 0 FogVolume, 0 Partikel, 0 Flash trotz Host-Blitz |
| [Flash 0](proof-r3/flash-none.jpg) / [Flash reduziert](proof-r3/flash-reduced.jpg) | **0** | Pixelidentisch, effektiver Blitz genau 0 |
| [Flash 0](proof-r3/flash-none.jpg) / [Flash aktiv](proof-r3/flash-visible.jpg) | 3,531 | Sanfte sichtbare Aufhellung, max. Kanaländerung 8/255, kein weißer Vollbildblitz |
| [Stillstellung a](proof-r3/still-a.jpg) / [Stillstellung b](proof-r3/still-b.jpg) | **0** | Eingefrorene dekorative Phase; reale mechanische Propellerprobe wird für diesen optischen A/B bewusst ebenfalls identisch gehalten |

331/331 echte vorhandene Asset-Instanzen inkl. Abhängigkeitsprüfung, 89 akzeptierte native Screenshots, 0 abgelehnte Leerbilder, 94 abgeschlossene Fälle inklusive fünf nativer GPU-Messläufe. 12/12 Rust-Tests grün (eigene + importierte E168/E169). Alle neun unabhängigen Daten-/Bild-/GPU-Kriterien bestanden. [Messwerte und Originalbild-Hashes](proof-r3/metrics.json), [semantische Quadzahlen und Phase](proof-r3/samples.csv), [Readiness](proof-r3/ready.json). Die Sichtprüfung zeigt keinen neu eingeführten Clipping-/Z-Fighting-Befund; tatsächliches Spiel-Playtest in E191 bleibt ausstehend.

### Echte lokale GPU-Zeitstempel
RTX 5080 / Vulkan / Ryzen 7 9800X3D / 1280×720. WGPU-TimestampQuery und InsideEncoders verfügbar. Je Stage mindestens 120 Warm-up-Frames und aktive dynamische externe Wetterphase; 90 frische Messungen des vollständigen RenderGraph-Brackets (ohne Present, CPU und spätere Screenshot-Readback), separate echte native Fog-Pass-Spanne. Bildszene, Kamera, Wetter-/Lichtwerte bei Low vs. High identisch, beide wiederholt. OFF verwendet neutrales Licht und Wetter aus. Zeit in ms, keine Addition überlappender Spans:

| Zustand | Gesamt GPU p50 / p95 | Volumetric Fog GPU p50 / p95 | frische Fog-Spans |
| --- | ---: | ---: | ---: |
| OFF | 0,563 / 0,634 | 0,000768 / 0,001024 (No-op) | 73 |
| GroundLow | 0,773 / 0,790 | 0,129 / 0,131 | 78 |
| VolumeHigh | 0,957 / 1,039 | 0,378 / 0,383 | 77 |
| GroundLow Replay | 0,696 / 0,701 | 0,126 / 0,126 | 70 |
| VolumeHigh Replay | 0,948 / 0,959 | 0,376 / 0,381 | 75 |

Die räumlich reichere Volumetrie kostet in beiden R3-Paaren ungefähr 0,25 ms mehr im echten GPU-Fogpass; Low ist die sinnvolle günstigere Qualitätsstufe. Gesamtgraph-Deltas nicht allein dem Volumen zurechnen (auch mehr Partikel). Echte GPU-Samples und CPU-/Render-Frame-Intervalle in den perf-JSONs; keine globale FPS-Aussage. R2 zeigte stärkere Gesamtgraph-Warm-up/Lastschwankung (OFF 1,137; Low 1,522/0,733; High 2,605/0,997 ms p50), getrennt von endgültigem R3. Volumetrie-Pass war auch R2 klar teurer in High (0,380–0,442 vs. Low 0,126–0,166 ms p50). Die abschließende R3-Messung liefert reproduzierbar engere Werte. Maximal 6.200 native Partikelvertices/9.300 Indices, zwei wiederverwendete Meshes, zwei winzige R8-Dichtemasken zusammen 94.208 Bytes (reine Texeldaten; plus Engine-Overhead), ein natives FogVolume. Kein neues Gameplay-Shader-/Chunk-/Materialstreaming.

[Quell-, Bild- und Binärprovenienz](proof-r3/PROVENANCE.json) inklusive komprimierter Test-, Build- und nativer Logs. SHA256 des geprüften R3-Binary: 3c314d798f2af13f70caa6cc84d65acb9b860145257c608125195e1481faa7ff. Kein Projektasset-/Pipeline-/Shaderfehler. Bekannte EOS-Vulkan-Overlay-Manifestmeldung und Headless-Canopy-Pointlight-Hinweis (keine Pointlight-Schattenmaps) dokumentiert. Alle archivierten Videos decodiert, Original-PNG-SHAs beibehalten, Rohsequenzen bleiben extern. Übergabe an E180/E189/E191 möglich; aktueller Produkt-Playtest separat.
