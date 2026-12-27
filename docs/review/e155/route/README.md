# E155 – vom Startmenü bis zur Torfahrt

Zwei **unabhängig gestartete native Solo-Runden** unter Windows 11 / Vulkan (RTX 5080), je eine pro Auflösung bei 150 % Windows-Skalierung. Kein Teleport, kein Kamerasprung durch den Prüfer, kein geladenes Autosave. Dies ist ein Sicht- und Interaktionstest, kein FPS-Benchmark und kein Koop-Test.

| Native Pixel | Startmenü | Erster Kauf | Eingestiegen | In Fahrt | Bewegt |
|---|---|---|---|---|---|
| 1280 × 720 | [Heizroboter](720p-menu.webp) | [Feuerstein](720p-shop.webp) | [Stand](720p-enter.webp) | [7 km/h](720p-drive.webp) | [29 Bilder](720p-motion.webp) |
| 2520 × 1080 | [Heizroboter](ultrawide-menu.webp) | [Feuerstein](ultrawide-shop.webp) | [Stand](ultrawide-enter.webp) | [7 km/h](ultrawide-drive.webp) | [23 Bilder](ultrawide-motion.webp) |

## Was wirklich passierte

1. Im echten Menü mit sichtbarem Heizrobotermaskottchen „Solo spielen“ über die native Eingabe ausgelöst. Zur offenen Eisfläche gelaufen und mit dem Startwerkzeug **0,30 tatsächlich verdient**. Nach **35,282 s / 35,284 s** im Shop „Feuerstein und Stahl“ erworben; Erfolgsmeldung, Teamkonto 0,00. Der Spielzustand und der Beleg bestätigen den Kauf.
2. Shop geschlossen; per Bewegungstasten zu einer sicheren Startposition vor der Rampe gelaufen und mit normaler Maus-Eingabe zum Tor gedreht. **Erst jetzt** bekam das ausdrücklich markierte, isolierte Testkonto **300,00** für den Fahrzeugkauf. Die Route behauptet nicht, dass die G-Klasse in 35 Sekunden verdient wurde. Kein Schreibzugriff auf persönliche Spielstände.
3. Der Solo-Host verarbeitet den normalen Kauf und den Einstieg. Echtes Fahrzeugmodell und fein aufgelöster Boden unter Fahrzeug und Kamera geprüft. Nach wenigstens einer Sekunde stabiler echter Verfolgerkamera betätigt der Prüfer die normale W-Taste: aus dem Stillstand anfahren, bei 2,35 m/s vom Gas, unter 1,45 m/s erneut anrollen. Kein Überschreiben des Tempos oder der Fahrzeugposition. **In beiden Runden 5,058 m** auf die Torachse zugefahren, Schlussgeschwindigkeit **1,869 m/s (Anzeige 7 km/h, Gang 1)**. Tormitte und obere Torecken bleiben innerhalb der Kamera-Sicherheitsränder. Beide Fenster und alle vier Belegbilder je Format haben die verlangten physischen Pixelmaße.
4. Sichtkontrolle: In beiden Formaten ist der bestätigte Werkzeugkauf lesbar. Das Fahrzeug verdeckt weder das Tor noch wird es von den HUD-Panels verdeckt; Stand- und Fahrtbild zeigen die Annäherung. Das Heck liegt im Schatten, Umriss und Dach sind erkennbar. Der sichtbare frühe Stationsbau ist die tatsächlich geladene Rampe/Überdachung; das ist **keine** Behauptung, dass ein detailliertes Rolltor oder die finale Homebase bereits im Spiel sind. Die gesonderte E153-Material-/Torprobe ergänzt diese Fahrt.

**Abgelehnte Vorprobe:** Die erste Prüfsteuerung gab ab Stand nur 24 % Gas. Rund 0,034 m/s pro Schritt unterschritten die 0,035-m/s-Anfahrschwelle des echten Getriebes. Die erfolgreiche R2 benutzt stattdessen normales W samt Ausrollen. Keine Änderung an Getriebe oder Spielbalance.

**Grenze:** Dies ist die normale flächenbasierte Runde im geprüften Stand. Keine Abnahme des experimentellen Volumenpfads. Im Windows-Vulkan-Loader stand eine Warnung zum fehlenden externen EOS-Overlay-Manifest; Renderer, Spielassets, Belege und beide Läufe funktionierten. Der Routenprüfer zeichnet keine Tonspur auf; die Audioabnahmen sind separat.

## Nachweise / Herkunft

- [720p: native Protokollauszüge](720p-native.txt) · [Ultrawide: native Protokollauszüge](ultrawide-native.txt) · [Testausgabe](tests.txt)
- [Herkunft der Bilddateien](provenance.json): SHA-256 jedes ursprünglichen PNG, vollständigen nativen Logs, Vorschauen und der geprüften EXE; native Frame-Nummern und relative Dateispeicherzeiten.
- Geprüfter Quellstand: Basiskommit `3a4da172535e1559d0d006f2b558f87632e2da8f`, zusätzlich E155-Prüfer: `src/review_ui.rs` Git-Blob `ccfb2c49a6d981693ba9097021706021da5fc287`, `src/review_gate_route.rs` Git-Blob `2776147f37d6ace22c0ac7b09f9b1815018951f5`. R2-EXE SHA-256: `baa40ae734ab8a6fddbe05e82c8eac444cae0ff1435578cf3cc0a6a35aefe568`.
- **4/4** gezielte Routenprüfungen; vollständiger Binärtestlauf: **301 bestanden, 0 fehlgeschlagen, 7 ignoriert**. Die sieben opt-in Tests sind keine bestandenen Tests.
- Die acht WebP-Standbilder sind unveränderte Bildausschnitte in **voller Auflösung** (nur verlustbehaftete Codierung). Die beiden animierten WebPs zeigen **alle separat erfassten Fahrbilder**, auf halbe Breite skaliert und nach den Zeitstempeln der PNG-Speichermeldungen getaktet. Das sind Prüfvorschauen, **keine** vollständigen 30-fps-Screenrecordings. Keine nachgebaute Szene, keine Frame-Interpolation. Das Paket enthält weder Savegames noch persönliche Profile noch Rohvideos.

## Reproduzieren (PowerShell)

Auf einer echten GPU aus dem E155-Checkout starten, Fenster fokussiert lassen. Neue Ausgabepfade wählen; der Runner erstellt pro Größe ein eigenes, markiertes Testprofil und überschreibt keine Belege. Python ≥3.10, Pillow, Rust-Toolchain und lokal verfügbare gesperrte Cargo-Abhängigkeiten vorausgesetzt. Ohne gemeinsame Zielverzeichnis-Lease nicht parallel im selben Cargo-Ziel kompilieren.

```powershell
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_INCREMENTAL = '0'
# $env:CARGO_TARGET_DIR bei Bedarf auf ein eigenes freies Ziel setzen.
cargo rustc --locked --offline --bin eisplanet -j4 -- --cfg eisplanet_e155_audit
cargo test --locked --offline --bin eisplanet -j4 gate_route::tests
cargo test --locked --offline --bin eisplanet -j4

$exe = Join-Path ((cargo metadata --offline --locked --no-deps --format-version 1 | ConvertFrom-Json).target_directory) 'debug\eisplanet.exe'
$raw = 'C:\temp\e155-new-proof' # neuer, noch nicht existierender Ordner
python -B docs/review/e155/route/proof_gate.py --exe $exe --cwd . --out $raw --dpi 1.5
python -B docs/review/e155/route/proof_gate.py --exe $exe --cwd . --out $raw --verify-existing
```

Optional: `--one-size 720` / `--one-size ultrawide` beim Starten **und** beim Verifizieren; `--dry-run` startet keinen Prozess. Die vier nativen PNG-Meilensteine, das vollständige native Log, die Fahrsequenz und die JSON-Zusammenfassung liegen im gewählten Belegordner. Die kompakte Darstellungsform dieses Dossiers lässt sich separat mit `python -B docs/review/e155/route/pack_evidence.py <RAW_ORDNER> <NEUER_AUSGABEORDNER>` erzeugen.