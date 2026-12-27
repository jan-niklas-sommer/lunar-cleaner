# E233: Wann das Performance-Overlay wirklich Arbeit macht

**Geltung:** Studio-Metrikadapter und lokaler E172-Beobachter. Dies ist ein Teilnachweis zu E233, keine Abnahme des Spielmenüs, der Audio-Busse, von E191 oder des Release-ZIP.

Im Stand `9a7e1f7` schrieb der Adapter unveränderte Felder über `ResMut`. Schon ein mutabler Deref markiert bei Bevy eine Ressource als geändert. Bei sichtbarem Panel formatierte der Beobachter deshalb trotz 250-ms-Samplefenster in jedem so markierten Update sechs Texte und schrieb die 40 Balken erneut. Ein Blick allein auf `Changed<Text>` hätte das unterschätzt: Die bisherige Gleichheitsprüfung verhindert zwar eine Text-Zuweisung, nicht das vorangehende Formatieren.

Jetzt normalisiert der Adapter seine Eingabe vor `set_if_neq`: Keine Anfrage verbirgt das Panel und behält die letzte Skalierung; nicht endliche Skalierung wird 1, gültige wird auf 0,7–1,8 begrenzt. Ein identischer effektiver Zustand erzeugt keinen neuen Änderungstick. Sichtbar + neue Stichprobe oder frisch geöffnetes Panel führen zu genau einem Formatierdurchlauf. Eine reine Skalierungsänderung beeinflusst das Layout, nicht die Zahlen. Unveränderte Balkenhöhen und Farben erzeugen keine Komponenten-Schreibzugriffe mehr. Am Real-Frame-Ring, den 4-Hz-Snapshots für Reports und am GPU-Timer ändert sich nichts.

## Reproduktion

```powershell
cargo test --locked --offline --example studio -j4 overlay_ -- --nocapture
cargo build --locked --offline --example studio_e172 -j4
# Einen noch nicht existierenden Ausgabepfad unter vorhandenem Elternordner wählen.
pwsh -File tools/studio/metrics/run.ps1 -Exe "$env:CARGO_TARGET_DIR/debug/examples/studio_e172.exe" -OutDir C:/pfad/zur/neuen-messung -Interleaved -Frames 360
python tools/studio/metrics/verify_cycle.py C:/pfad/zur/neuen-messung
```

Die ECS-Regressionsprobe misst tatsächliche Aufrufe des Produktionsformatierers und tatsächliche Bevy-Änderungsticks unter einer deterministischen Uhr (64 Hz), keine FPS auf einem Spieler-PC. Der separate WGPU-Lauf misst die sichtbare Oberfläche gegen dieselbe Szene ohne Oberfläche, nicht die alte Implementierung gegen die neue. Ein günstiger Wandzeit-Messwert mit eingeblendetem Panel wäre kein Leistungsgewinn. Demo-Netzwerkzahlen sind synthetisch und keine Internetmessung.

## Nachweis am 27.12.2026

- Kombinierter Studio-Testlauf: 88 bestanden. 192 Updates mit unverändertem Feed (64-Hz-Testuhr, 12 echte Snapshot-Updates der Produktionslogik): verborgen 0, sichtbar 12 Formatierdurchläufe. In beiden Fällen genau 1 initialer Settings-Tick. In den letzten 64 Frames bei stabiler Kurve 0 Graph-Komponentenänderungen. Separater Test: ungültige/geklemmte Skalierung, Verbergen und sofortiges Wiederöffnen mit zwischenzeitlich geändertem Messwert.
- Nativer Lauf mit 4 ABBA-Blöcken pro Szene (aus/an/an/aus), je 120 Warmup + 360 Messframes, Gesamt 5.760 Messframes. Echte Bevy-/WGPU-Bildzeit und *frische* Rendergraph-Zeitstempel. GPU ist nicht mit der gesamten Frame-Zeit oder Auslastung gleichzusetzen. P50 aus je 720 Frames pro Zustand.

| Szene | Frame P50 aus → an (ms) | GPU-Graph P50 aus → an (ms) |
|---|---:|---:|
| base-1280x720 | 2.333 → 2.403 | 0.472 → 0.491 |
| forest-1280x720 | 2.205 → 2.143 | 0.644 → 0.677 |
| machines-1280x720 | 2.749 → 2.644 | 0.627 → 0.641 |
| base-2520x1080 | 2.194 → 2.191 | 0.611 → 0.627 |

Das Weltbild außerhalb des Panels ist in allen 16 nativen Screenshots der jeweiligen Szene pixelgleich; der letzte Aus-Zustand ist mit dem ersten vollständig identisch. Screenshot-Paar (verlustfrei): [aus](overlay-proof/native-off.webp) / [an](overlay-proof/native-on.webp). [Einzelläufe, P95/P99, Streuung der benachbarten Paare, GPU-Samplezahlen und SHA-256 der Rohdateien](overlay-proof/verification.json). Vollständiger lokaler Beleg: `target/e233-overlay-run` (nicht versioniert). Keine Aussage zur Änderung von Produktions-FPS gegenüber altem main. E233 bleibt für die separaten Core-Integrationsbelege offen.

**Sichtprüfung und Vergleich mit Vorzustand:** Beide 1280×720-Basisbilder selbst angesehen: Fahrzeuge, Solarflächen und Bäume sind sichtbar; rechts sind Zahlen, Sparkline und die Kennzeichnung „SIMULATION“ lesbar. Keine Leerbilder: verkleinerte Aus-Bilder enthalten je nach Schauplatz 3.494–7.082 verschiedene RGB-Farben. Alle vier ausgeblendeten Szenen sind im RGB-Vollvergleich mit den bereits versionierten [E172-Aufnahmen](../e172/proof/) pixelidentisch. Das ist eine Darstellungsregression, kein historischer FPS-Benchmark.

**Nebenauslastung:** Auf der RTX 5080 (Vulkan) liefen laut Prozessprotokoll 2–6 weitere Cargo-/rustc-Prozesse an den Messgrenzen. Die GPU-Graph-P50-Differenz *an minus aus* beträgt hier +0,014 bis +0,033 ms. Die wechselnden Frame-Zeit-Differenzen sind nicht als isolierte CPU-Kosten belastbar.
