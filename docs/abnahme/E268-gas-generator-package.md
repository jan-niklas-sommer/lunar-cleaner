# E268 – explizite Gasgenerator-Asset-Kandidatenprüfung

Quellstand, **nicht ausgeführt**. Dies ist nur der getrennte Original-Asset-
Vertrag für den später ausdrücklich gewählten normalen HD-Solo-Kandidaten
mit Station/Fuhrpark, Jetpack, Roboterspur und Gasgenerator. Kein normaler
Start, keine Freigabe, kein Save-Umschreiben, keine Koop-Aktivierung.

Die historischen Asset-Profile (`fieldbook`, `normal-station-hd`,
`hd-network-v16`, `normal-station-hd-tracks`) behalten ihre bisherige
Inventarliste. Nur das zusätzliche ausdrückliche Staging `--gas-generator`
zusammen mit `--owner-trees --fieldbook --weather` in einem frischen Root
und der unabhängige Vertrag `normal-station-hd-tracks-gas-generator`
verlangen genau zwei zusätzliche Laufzeitdateien; gemeinsamer Marker:
`generator_profile = forest-stationary-gas-electric-v1`.

| Original Git-Quelle | Runtime-Pfad | Git-Blob | Bytes |
| --- | --- | --- | ---: |
| `assets/models/supply/gasgenerator.glb` (455837ab) | `models/supply/gasgenerator.glb` | `4d8b6525841088c7a97a086918f7ccc2dc4b0251` | 354184 |
| `assets/forest-gas-generator.toml` (769b7689) | `forest-gas-generator.toml` | `316ff3a023bfbbf61d2a5cffebaca6fe404fcd14` | 505 |

Der bearbeitbare Original-Quellcode `art/claude-cozy/infrastructure/supply/gasgenerator.py`
(Blob `abc05bbf7fadda68d1066b8445f7a556723a4cd9`, 8151 Bytes) bleibt reine
Quellprovenienz. Keine neue Modellvariante und kein editierbares Skript im
Runtime-Root. Der echte GLB hat 32 Nodes, 14 Meshes, 11 Originalmaterialien
und einen eingebetteten Buffer, keine externe Bild- oder Buffer-URI.
Die tatsächlichen benannten Ground-, Gas-, Strom- und Effect-Anker werden
im Staging und bei unabhängiger Kontrolle am GLB-Header geprüft. Das ist
kein Nachweis nativer Geometrie, Bau- oder Kollisionsprüfung.

Die Quellprüfung vergleicht beide unveränderlichen Ursprungscommits und
alle drei exakten Pins mit dem gewählten aktuellen Git-Commit, einschließlich
der tatsächlichen Rust-Konstanten für Modellpfad, -größe, -Blob sowie
Terms-Dateiname. Die unabhängige Asset-Prüfung validiert die echten Bytes,
Git-Blob-Hashes, vollständige exakte Inventory/URI-Closure, Original-Bank,
Stations-/Fleet- und Roboterspur-Pins. Generator-Originalnachweise sind
zusätzliche getrennte Provenienznotizen nur für diesen Vertrag und keine
kommerzielle Lizenzfreigabe.

Spätere E250-Prüfung auf dem Testrechner (keine Ausführung bei Erstellung):

1. `python -B tools/forest_fleet_assets.py --rev <commit> --out <frischer-root> --owner-trees --fieldbook --weather --gas-generator`
2. Dieselbe Auswahl mit `--verify-only` wiederholen.
3. `python -B tools/forest_candidate_assets.py --repo . --source-commit <commit> --manifest <frischer-root>/forest/asset-manifest.json --owner-trees --release-contract normal-station-hd-tracks-gas-generator`
4. Falsche/fehlende Marker, geänderte Bytes, falsche Native-Pins, doppelte
   oder alte Asset-Roots müssen abgelehnt werden; bisherige vier Verträge
   verifizieren wieder ihre genau vorherige Inventory ohne Generator.
5. Erst nach echter ausgewählter nativer Solo-Zuordnung, tatsächlichem
   zweifachem Anschluss, Gas-/Strombelegen und Save-Restore/QA kann der
   Kandidatenlauncher bzw. die eigentliche Produktfreigabe folgen.

Kein automatischer Start durch dieses Asset-Profil oder Dateipräsenz.
