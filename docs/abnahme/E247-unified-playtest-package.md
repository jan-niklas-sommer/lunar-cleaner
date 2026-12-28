# E247 – Gemeinsame Gesamtprobe (Windows, 28.12.2026)

**Build-Grundlage:** exakt `69bd575aa4a231e35d12ec08abc1640f1e6a7be3` auf sauberem isoliertem E:-Sparse-Worktree; keine Produktionsspielstaende, keine laufenden anderen Worktrees, keine GPU-Nutzung im Packaging. Build einmal aus dieser Revision, shared E:-Target, kein alter Teil-Build kopiert.

## Reproduzierbarkeit

- `cargo build --locked --offline --example forest_planet_global_play -j 1`, `CARGO_TARGET_DIR=E:\lunar-cleaner-cache\target-run`, Debug=0, incremental=false; optimiertes Dev-Profil, Exit 0, 3m17s. Zwei unbenutzte Imports als Warnungen, kein Fehler.
- Build-EXE nach Startzeit neu geschrieben, in separaten Playtest kopiert und SHA256 gegen das Build-Original verifiziert.
- Finaler Paketordner `E:\lunar-cleaner-playtests\Gesamtprobe-69bd575a`, EXE `forest_planet_global_play.exe` (269739813 Bytes), SHA256 `89F6C92C9C8FE0CA5392906830420E18EB62DFF32EEB7AE15C4680D90530730B`.
- `python tools/forest_fleet_assets.py --out <Paket>/runtime-assets --rev 69bd575aa4a231e35d12ec08abc1640f1e6a7be3` in wirklich neuem Ziel. Dieselbe Revision mit `--verify-only` erneut voll verifiziert. SHA256 des Manifestes `CD1E626C665D8C31D22C293029831632B51253F32C44A52624B465D4E5609E4F`.
- Unabhaengige strikte Abnahme `python tools/test_forest_approved_nature.py --rev 69bd575aa4a231e35d12ec08abc1640f1e6a7be3 --stage <Paket>/runtime-assets --fleet`: Exit0, errors=0, exact_git_manifest_disk=true.

## Exakte Asset-Evidenz

661 versionierte Dateien, 370706195 Bytes: 476 GLB, 142 PNG, 34 WAV, 3 TTF, 5 WESL, 1 TOML; 3393 externe GLB-Referenzen, 67 unterschiedliche Abhaengigkeiten. 44 vom Owner freigegebene Original-Naturfamilien mit 132 exakt passenden LODs, 0 Claude-Naturaliases. Fleet 15/15 GLBs und 15/15 Audio sowie 3/3 Kartenicons. Separate erforderliche 84 Pfade gegen Manifest und SHA-Disk verifiziert:

| Gruppe | Exakt |
|--|--:|
| Aktueller Host/Gast stehend/sitzend LOD0/1/2 | 12/12 |
| Aktuelle Host-/Gasthandschuhe | 4/4 |
| Aktuelle Figurenmaterialien | 12/12 |
| Homebase, Katze/Korb LOD0/1/2, Kaminfeuer/Dampf | 11/11 |
| Waldflotte (5 Familien, 3 LOD) | 15/15 |
| Cozy HUD-PNG Panels | 8/8 |
| Cozy Ausruestungsicons | 19/19 |
| Kartenicons | 3/3 |

Die 12 neuen Runtime-Koerper/Sitzvarianten in `assets/models/player` haben jeweils bin-identische Meshes und gleiches parsed GLB-JSON bis auf den notwendigen relativen Material-URI-Prefix zu `art/claude-cozy/figur`; alle vier Handschuh-Assets und alle zwoelf Material-PNGs exakt SHA-identisch zu der aktuellen Figur. Damit keine alte Infrastruktur-Figur als Ersatz belegt.

## Eine kombinierte Probe

Starter `Gesamtprobe-Start.cmd`, SHA256 `A00304645B51D99B9D4155D1FAE9A4E014FB819AC8624F1AEBD4BBC3486CDAF2`, setzt lokalen Paket-CWD, `FOREST_ASSET_ROOT` auf den exakten frischen Runtime-Stage und startet `forest_planet_global_play.exe --gesamtprobe --fahrzeuge --probefahrt`. Alle historischen Proof-Einstellungen werden geloescht; Sandbox ist aktiv. Die Gesamtprobe startet laut kombiniertem Quellstand zu Fuss in Homebase-Naehe neben der G-Klasse, mit entsperrter Fahrzeugauswahl. Der Fleet-Sandboxpfad ueberspringt produktiven Restore und Save; getrenntes Paket bleibt unabhaengig von existierenden Fahrstaenden. Keine zweite GPU-Instanz aus diesem Arbeitspaket gestartet.

**Grenze:** Packaging/Build sind reproduzierbar nachgewiesen. Die eigentliche sichtbare GPU- und Benutzerabnahme (Homebase, Katze, HUD, aktuelle Figur, Fahrzeuge und Schmelze) liegt bei Root in der genau diesem Paket folgenden Einzelinstanz; dieses Dokument behauptet keine native visuelle Abnahme, kein finales Release und keine vollständige Online-Koop-Abnahme.
