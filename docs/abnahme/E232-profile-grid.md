# E232 Kernanteil: exakte geodätische Profilgrenze

Isolierter Kernauftrag auf Basis `b9c60d4`, ohne Änderungen an tatsächlichen Spielwerten, Shop-/Wirtschaftsrechnung, Doti-Simulator oder Asset-Dateien. Der Doti-Simulatoranteil hat seine eigene Abnahme und Berichte. E194 bleibt eine getrennte Volumenkalibrierung.

## Befund und Korrektur

Vorher verglichen `Balancing::check_world` und `WorldProfile::validate` die theoretische Kugelfläche/Zielfläche mit 100.000. Die echte Rasterfeinheit ist aber `n = max(1, round(sqrt(max(0, wanted − 2) / 10)))`, die tatsächliche ganzzahlige Feldzahl `10 n² + 2` (inklusive zwölf Fünfecken). Bei wanted=99.800 entstehen damit 100.002 Felder. Ein theoretisch unter dem Limit liegendes Profil wurde zunächst angenommen. Das Ergebnis durfte auch nicht durch einen separat gerundeten V4-Decoder anders interpretiert werden.

`planet/grid.rs::checked_resolution` ist jetzt die einzige Rust-Quelle der bisherigen Rundung und der exakten ganzzahligen Feldzahl. Die Arithmetikreihenfolge des bisherigen Generators bleibt erhalten; keine Änderung von IDs, Grundfläche, Subdivision oder Mesh-Algorithmus akzeptierter Raster. Der tatsächliche Grenzwert 100.000 bleibt unverändert. Endliche positive Eingabe und darstellbare Kugelfläche werden vor der Berechnung geprüft. Überlauf/Sättigung bei extremen Verhältnissen und zu große tatsächliche Feldzahlen werden vor einer Mesh-Allokation verworfen. `Balancing`, unabhängig erhaltenes `WorldProfile`, V4-Decoder/Staging und `PlanetGrid::new` verwenden dieselbe geprüfte Feldzahl. `welt.hex_ziel_m2` bzw. `weltprofil.hex_ziel_m2` benennen den Fehler mit tatsächlicher Feldzahl. Keine Save-/Netz-Schemaänderung; vorhandene gültige Welten behalten ihre Geometrie.

## Gegenprobe mit vorhandenem Simulator

Lesender tatsächlicher Aufruf des auf `b9c60d4` gelieferten `tools/simulation/progression.py::parse_profile` (Python `-B`, nur in-memory-Kopien der originalen TOML, keine Simulator-/Profiländerung). R=2.000 m; für Grenzproben ist die Zielfläche `4πR² / wanted`.

| Theoretisches wanted | `feldzahl` (tatsächliche Anzahl) | Tatsächlicher Simulator |
|---:|---:|---|
| Standardprofil (10.000 m²) | 4.842 | akzeptiert |
| 99.004,49 | 98.012 | akzeptiert |
| 99.004,5 | 100.002 | abgelehnt |
| 99.004,51 | 100.002 | abgelehnt |
| 99.800 | 100.002 | abgelehnt |
| 100.001 | 100.002 | abgelehnt |

Das ist eine Feldzahl-/Profilprüfung, kein neuer Ökonomie-Simulationslauf. Die Python-Rechenhilfe nutzt bereits dieselbe geodätische Rundungsregel; kein Eingriff in `tools/simulation` oder Preise nötig.

## Rust-Regressionsprüfungen (integrierter Lauf ausstehend)

- `planet::grid::tests::e232_rounded_field_limit_matches_mesh_and_rejects_before_allocation`: n=99 tatsächliche `geodesic_mesh`-Zentren/20n² Dreiecke, n=100 (einschließlich exakter Rundungsgrenze und Audit-Fall) abgelehnt, ungültige/extreme Eingaben abgelehnt, Standardwelt real 4.842 Felder/12 Fünfecke, kleinste zulässige Topologie 12 Felder. Direkter fehlerhafter `PlanetGrid::new`-Aufruf wird vor Mesh-Bau abgefangen.
- `balancing::tests::e232_config_and_frozen_profile_agree_on_exact_rounded_bound`: gültige TOML- und eingefrorene Standardwelt, Grenze unmittelbar darunter akzeptiert, exakte/obere Grenze mit Feldzahl abgelehnt, unabhängig deserialisiertes eingefrorenes Profil erneut abgelehnt.
- `save::format_v4::tests::e232_v4_expected_field_count_uses_checked_profile_geometry`: Standard-, gültige obere und abgelehnte geodätische Feldzahl im tatsächlichen V4-Pfad.

Gemeinsamer Cargo-Slot beim Hauptagenten. Rust-Prüfungen werden erst nach dem tatsächlichen integrierten Lauf als bestanden bezeichnet; bestehende V4-/Koop-Regressionspfade mitprüfen. Kein Ticketabschluss allein aufgrund der lesenden Python-Gegenprobe. Der getrennte Preisvergleich wird durch den zuständigen Kernagenten umgesetzt.
