# E248 – Kanonisches Story-Balancing

Die einzige Spielwertquelle ist `assets/balancing.toml`, neue versionierte Sektion `waldgeschichte`; kein zweites Konfigurationsfile, keine in der nativen Einbindung duplizierten Zahlen.

| Meilenstein | Stabile ID | Gebietsschwelle | Zusatzbelohnung |
|---|---:|---:|---:|
| Licht an | 8 | 20 % | 0 |
| Bewohnbar | 9 | 60 % | 0 |
| Restauriert | 10 | 98 % | 0 |
| Ganzer Planet vollständig aufgetaut | eigener vorhandener Schlüssel | exakt 100 % globale Fläche | 0 |

Die Siedlungsgrenze bleibt die echte Layout-Lichtung (Zusatzradius 0 m). Schwellen sind **vorläufige visuelle Werte**; nicht als abgenommene finale Spielbalance oder wiederbelebte NPCs zu verstehen. 98 % ist nur ein lokaler Darstellungsmeilenstein, kein zusätzlicher Planetensieg. Bestehende direkte Einnahmen für tatsächliche autoritative Fläche bleiben unverändert. Story-Bonus ist v1 ausschließlich null; selbst ein versehentlich nicht-null konfigurierter Wert wird abgelehnt. Neue Payout-Verträge erst nach freigegebener gemeinsamer Wallet-Integration; keine zweite Auszahlung anlegen. Nullwertige Schlüssel dürfen als Story-Ereignisse den vorhandenen Fortschrittsledger passieren.

## Einbindung

Native tatsächliche Typen:
```rust
#[path = "../src/forest_planet/global_story_settings.rs"]
mod global_story_settings;
// bestehende preview_story::StorySettings:
let settings: StorySettings = global_story_settings::load(&asset_root)?;
let story = PreviewStory::new(&layout, &frost, &settings)?;
```

Der Loader validiert genau dieselbe typisierte, versionierte TOML-Sektion, die auch am Legacy-Dateirand konsumiert wird, und deserialisiert die validierten Werte in den bestehenden nativen StorySettings-Typ. Kein Legacy-Dependency auf PreviewStory nötig. Fehlende Datei/Sektion, ungültige Version, unbekannte Felder, falsche Typen/Enum, fehlende oder zusätzliche Meilensteine, nicht steigende/ungültige ppm, doppelte/Null-IDs, ungültiger Zusatzradius, unzulässige Belohnung führen zu Fehler. Kein Fallback. Für historische Balancing-Dateien ohne neue Sektion bleibt der alte Legacy-Parser kompatibel; bei vorhandener ungültiger Sektion schlägt auch dieser fehl. Das bisherige positional Balancing-, Save- und Wire-DTO bleibt unverändert. Existing PreviewStory/Checkpoint bindet die Werte beim Save/Restore über seine validierte ProgressionConfig; bei Profiländerung keinen alten Save umdeuten.

## CPU-Belege

Fokussierter Einstieg `examples/forest_global_story_settings_cpu.rs` mit gemeinsamem Bevy-Cache, ohne GPU: **42/42 erfolgreich**, 26,92 s.

- Tatsächliche Datei in existierenden nativen StorySettings deserialisiert; 20/60/98 % in ppm und null Boni; tatsächliche Waldflotten-Typdaten mit/ohne neue Sektion bytegleich.
- 22 Negativfälle für fehlende/fehlerhafte Werte, Status, Version, Schema und Boni; 21 %-Variante wird tatsächlich als 21 % aus TOML übernommen.
- Reales seed42-R2000-Layout mit 24 Dörfern, echtem Produktions-Fine-FrostSurface; Heimdorf 1.809.532.820 mm² Einheiten. Exakt eine Einheit vor und an jeder Schwelle getestet (Progression-Vertrag auf tatsächlichen Layout-Kapazitäten, keine behauptete physische Wärmeabgabe). Zero-Bonus-Ereignisse, kein Planetensieg bei lokal 98 %, Pristine-Story-Restore identisch.
- Separates tatsächliches seed95-R2000-FrostSurface, gröberes CPU-Raster 2048: drei echte Before/After-Discs erzeugen Licht/Habitable/Restored; insgesamt 2.188,02736107 m²; ein wiederhergestelltes Dorf; Replays keine zweite Belohnung, Rejoin exakt, alle Story-Reward-Werte null. Kein Beleg für Produktions-Tooltempo/GPU.
- Bestehende Story-/Progression-/Layout-/Frost-/Fleet-Regressionen mitgeprüft.

Rest-Gate: vollständige native globale Einbindung, lokale visuelle Story-Übergänge (Licht/Ort), gemeinsame Host-Autorität und echte Koop-Session-/Save-Witness. Legacy-Hauptbinärdatei separat im normalen Bibliotheken-Cache prüfen; keine Layout-/Wallet-/Schemaänderungen außerhalb dieses Pakets.
