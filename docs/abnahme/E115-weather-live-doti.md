# E115 – echter lokaler Wetterbefehl und Flotten-Quittungen

Ausgang `2949dc2`. Zusatz zur bestehenden E115-Konsole, keine zweite Wetter-Engine, kein Studio-Sky-Preset als Ersatz für Weltwetter. **Debug + ausdrücklich gewähltes `dev-tools`**, reale E234-Lease im markierten Sandbox-Verzeichnis, `EISPLANET_DEV_CONSOLE=1`, nur Solo und lokaler HOST-Spieler, Offline und leere Netzwerk-Auftragswarteschlange. Im normalen Spiel, in Review/Demo, bei Host/Gast, fehlendem Kontext und vorstehendem Netzauftrag verweigert bereits der Konsolengate die Eingabe; der E127-Verbraucher prüft dieselben Voraussetzungen zusätzlich selbst. Keine Replikation, kein zusätzlicher Uhr- oder Audio-Eigentümer.

## Nutzbare Befehle in der Konsole

Ein neues markiertes Testprofil nach `E115-doti.md` anlegen. Mit neuer statischer Entwicklungsoption (zentraler Cargo-Anschluss erforderlich) starten:

```powershell
$env:EISPLANET_DEV_CONSOLE = '1'
$env:EISPLANET_DEV_SCENARIO = 'scenario weather 42'
cargo run --locked --offline --features dev-tools
```

F11, Enter; ASCII-Whitelist:

- `scenario weather 42` erzeugt eine echte neue markierte E156-Sandbox über den unveränderten `LocalRoundPlan::prepare_standard_mode`-Pfad, mit produktiven eingefrorenen E113/E114/E126/E127-Regeln und dauerhafter Sandbox-Herkunft/Finish-Gate. Alte `seed`-/`scenario start`-/`fleet`-/`near-free`-Verträge bleiben bestehen.
- `weather` zeigt die tatsächlich berechneten E127-Wetterwerte **am physischen Spielerstandort** mit bestätigtem Simulationstick. Die ortsabhängige echte Cockpit-/Orbitkamera kann legitimerweise andere Intensitäten erhalten. Ohne FrozenCampaignProfile/E97-Volumenrunde kein Eingriff; der Hinweis nennt das neue Wetterszenario.
- `weather clear|snow|sleet|fog|storm [1..60]` wählt ausschließlich eine überprüfbare zeitlich begrenzte Variante, ohne den normalen Wettercache, die Zeit, den Seed, die Eisgeometrie, das Konto oder ein TOML zu verändern. Standard 30 **Simulationssekunden**. Ein gültiger Preset-Befehl phasiert eine Kopie der existierenden seed-abhängigen Wetterfront zur aktuellen tatsächlichen Spielerposition ein. Stärke, Ausdehnung, Geschwindigkeit, Blitzphase, Wind und alle E127-Klima-/Oberflächen-/Höhenformeln bleiben erhalten. Clear entfernt die Fronten nur aus der temporären Kopie. Kein beliebiges numerisches Setzen von Nebel/Blitz/Audio; eine warme Stelle kann selbst bei aktiver Schneefront trocken bleiben. Eine wandernde Front verbleibt bewusst kein an die Kamera geklebter Effekt.
- `weather auto` entfernt die lokale Kopie. Nach Ablauf, Seed-/Profil-/SnapshotEpoch-Wechsel, Menü oder fehlender Sandbox-Berechtigung wird der normale unveränderte E127-Cache wieder verwendet. Save/Load serialisiert die temporäre Ressource nicht. Um dieselbe Wetterprobe nach Laden erneut zu sehen, denselben Preset-Befehl am gleichen bestätigten Tick/Spielerstandort wiederholen.
- Bestehendes `scenario fleet 42`: der gewöhnliche `Outbox::push_purchase`-Pfad registriert jetzt den konkreten Kauf-Token, prüft die tatsächliche Bezahlbarkeit und echte Aufstell-/Teleportbedingungen, wartet auf die exakt passende Host-Quittung und die erwartete Fahrzeug-ID sowie den unveränderten echten Kaufpreis im Konto. Keine gleichartige fremde/späte Quittung und kein bloßes Vorhandensein eines Modells zählt. Fehler/Timeout bricht ehrlich ab und räumt den lokalen Token auf. Die native Fleet lässt ihre eigentlichen Chassis-/Terrain-/Parkplatz-Hardgates unverändert vor der Buchung laufen.

## Build-Lücke und Anschluss

`Cargo.lock` enthält bereits `bevy_dylib 0.20.1`, Checksumme `9f3a45f45f8196c87013bf694a4603f70e894e2acfaa5b0c737c3dda7eeef3df`. Im lokalen Cargo-Cache war nur `bevy_dylib-0.20.0.crate` vorhanden. Die frühere `--features dev`-Voraussetzung koppelte Entwicklerhilfen unnötig an dynamisches Linken. Zentral vereinbarte schlanke Lösung: `dev-tools=[]`, `dev=["dev-tools","bevy/dynamic_linking"]`; die vorhandenen Dev-Guards in `main.rs` und `src/dev/replay.rs` ebenfalls auf `debug_assertions && feature="dev-tools"` umstellen. Gewöhnlicher Debug-Build ohne Feature sowie jeder Release-Build behalten die Sperre. Vorhandenes `dev` bleibt mit dynamischer Linkung kompatibel. Keine neue Crate, keine Änderung an Cargo.lock, kein Download in diesem Auftrag. Alternativ kann ein ausdrücklich zugelassener `cargo fetch --locked` das bereits gepinnte 0.20.1-Paket beschaffen; nicht für die statische Option erforderlich.

## Nachweis / Restprüfung

Quelltests `e115_weather_actual_fronts_are_transient_and_preserve_frozen_world`, `e115_weather_consumer_authority_requires_actual_local_offline_lease`, `e115_weather_unauthorized_resource_never_changes_real_campaign_feed` ergänzen die echte Seed42-Volumenprobe (alle 5 Varianten, echte örtliche Front und Höhenabklingung, unveränderte Profile/Dirty-/Volumenwerte, Rückfall, identischer normaler Wettercache, assertierte genaue Tickgrenze), Berechtigungsmatrix und tatsächlich laufenden E127/E235-App-Feed mit unbefugt platzierter Override-Ressource. Der Whitelist-Test in der Konsole deckt alle Grenzen und neue Szenarios ab. Keine Startreihenfolgen-/Build-/GPU-Abnahme behauptet: Agent führte rustfmt und `git diff --check` aus; zentrale Cargo-Test-Ausgabe ist nach Integration anzufügen. Empfehlung: `cargo test --locked --offline --bin eisplanet e115_ -- --nocapture`, statischen expliziten dev-tools-Build sowie regulären Build ohne Feature testen. Native F11-Interaktion im echten markierten Profil, klare Wolken-/Schnee-/Sturm-/Tonänderung (und `reduce_flash`), Rückkehr `auto`, bestätigte Flottenbuchungen, E234-Sandbox-Save/Load ohne die temporäre Kopie und unveränderte offizielle Datei weiter offen bis zu echten Belegen. Keine Live-Netzwerk-/offizielle-Freigabe behauptet.
