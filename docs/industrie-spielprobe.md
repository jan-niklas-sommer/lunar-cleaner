# E137 – Industrie-Spielprobe (technische Headless-Vorstufe)

**Stand:** R27 `6187aa18`, neue isolierte Testquelle `src/game/industry_playtest.rs`. Noch keine gemeinsame native Spielabnahme. Keine Modell-, Tuning-, Preis-, Energie- oder Gameplay-Änderung. Kein erfundener Werkstatt-, Schlepp- oder Anhängerbeleg.

## Reproduzierbare Pfade

Nach der zentralen Registrierung `#[cfg(test)] mod industry_playtest;` in `src/game.rs`:

```powershell
cargo test --locked --offline --bin eisplanet e137_normal_stock_first_confirmed_work_and_blocked_station_no_grant -- --nocapture
cargo test --locked --offline --bin eisplanet e137_controlled_two_paid_research_paths_and_true_garage_night_supply_gates -- --ignored --nocapture
```

Die zweite, bewusst isoliert anzustoßende CPU-Probe ist eine größere kontrollierte echte E97-Arbeit, **nicht** das übliche schnelle Regressionstest-Set. Beiden gemeinsam: echter Seed 42 und technische kleine Review-Geometrie (128 m Radius / 100 m² Zielfeld), tatsächliches eingefrorenes Kampagnenprofil `standard`, unveränderte Material-, Werkzeug-, Stations-, Fahrzeug- und Forschungspreise. Normale tatsächliche Starterausstattung, kein Geldsetzen, keine Dev-/Sandbox-Konsolenbefehle, keine angenommene Werkstattberechtigung. Zwei vorhandene echte Spieler-IDs im Autoritäts-Fixture; keine behauptete zweite Verbindung/zweiter Rechner.

| Station | Was geprüft wird | Was ausdrücklich nicht behauptet wird |
| --- | --- | --- |
| Start | Tatsächliche Starterausstattung/Konto, kontrollierte echte E100-Atemangebote für beide verbundenen Spieler, E97 physische Menge und E101 Zahlung, E123-Produktionszähler, Fehlkauf Forschung/Workshop ohne Abbuchung. | Menschliche Geschwindigkeit, vollständige Koop-Verbindung. |
| Kontrollierter Aufbau | Tatsächliches normales E100-Budget der jeweils wirklich gekauften Hand-Wärmewerkzeuge; echte autoritative Shop-Käufe, echte E97-Eisschichten und bestätigte E101-Einnahmen. Kaufzeit als repräsentierte Arbeitssekunden; Anzahl Nullabtragsgruppen ausdrücklich ausgegeben. Kein direktes Wallet-/Inventory-/Fleet-Setzen. | Bündelwärme und frei gesetzte Prüfziele überspringen Bewegung/Zielsuche und leisten keinen gemessenen Spielzeitnachweis. |
| Gemeinsamer Vergleichsstand | Tatsächliches CP02 Save/Load, gleicher Seed und exakte vorherige bestätigte Konto-/Materialbilanz in zwei separaten Runden. Echt bezahlte R1 Thermodynamik vs. Geologie. Danach jeweils 120 echte einzelne Festticks mit identischen Prüfzielflächen und tatsächlichem E100-Emissionstakt, E128-Faktoren, E97/E101, gemessene m³/s und Einkommen/s. | Kein synthetischer Repricing-Vergleich; kein Ersatz fürs Spielen von zwei Forschungswegen auf zwei PCs. |
| Werkstatt/Upgrades | Tatsächlicher Ingenieur-Rang gekauft, tatsächlicher Stationsbesitzer und echte ausreichend bezahlbare Werkstatt. Fehlende originale Freigabe lässt Kauf und Garage geschlossen, exakt unveränderte Geldbörse. Tatsächlich gekaufter G-Klasse-Wagen, echter abgelehnter Motor-Auftrag ohne Abbuchung. | Keine erfundene `GarageProof`, kein fake Blockout, kein bestandener Einbau. |
| Nachtfahrt | Prüfakteur wird zur tatsächlich dunklen Planetenseite im aktuellen autoritativen E126-Simulationstick positioniert (nur Testaufbau, kein vorgetäuschter Anfahrtsweg). Echte Fahrzeuganschaffung, Einsteigen und Drive-Input, tatsächliche Straßenbewegung und gemessene negative Sonnenhöhe/Distanz. | Kein abgefilmtes Cockpit, keine Nebel-/Scheinwerfersichtabnahme. |
| Versorgung | Tatsächlich existierende entdeckte Startgasquelle, echte bezahlte Wärme zum Freilegen des Fundaments. Nur tatsächliches `Place`/Host-Owner-Ergebnis zulässig. Wenn gebaut: Geldabzug zum Originalpreis, echte gemeinsame Gas-Tickgrenze und anschließend echte Unimog-Anschaffung samt serienmäßigem Starttank. Die echte Engineering-Kapazität schafft normalen Tankbedarf, actual `FlameVehicles`-Refuel-Owner muss ohne manuelles Leeren/Setzen nachfüllen. Bei blockiertem Fundament: konkrete Quittung, unveränderte Börse, keine behauptete gebaute Quelle. | Keine Anhängerlieferung ohne echtes Anhängermodell, keine magischen Treibstoffmengen. |

## Verbindliche Restgates

- `game::station_runtime::StationAssets`, `GarageProof`: echte original-GLBs für `models/home_base/workshop_right.glb` / `workshop_left.glb` und ausgelegten Hangar, lizenzierte native Mesh-/Collider-/Anker-/Türprüfung und E109-gestützte Übergänge; `APPROVED_PAID_CONTENT` noch leer. Bei fehlender Originalkunst muss normaler Kauf scheitern, danach zweiter echter nativer Einbau-/Fahrtvergleich. Kein Asset-Ersatz.
- E135-Kernkollege bestätigt 0 echte Tow/Winch/Hook/Hitch-Node-Referenzen in allen 15 bestehenden Fahrzeug-LODs. Originalautoren müssen passende eindeutige `Tow_Front`/`Tow_Rear` vergeben; kanonische RecoveryRules und tatsächlicher autoritativer Produktanschluss fehlen. Vorhandener `e135_actual_melt_trench_two_vehicle_recovery_consent_bounded_motion_and_rejoin` ist echte E97/Fleet-Logik **mit nur für diesen isolierten Test synthetischen Ankern**, nicht Produktfreigabe. E137 setzt keine solchen Anker ein.
- E136 benötigt autorisierte echte Anhänger-GLBs/Deichsel/Kupplung/Serviceport, LOD-Kontakte, kanonische TrailerRules und E135-/E133-Host-Anschluss. `TrailerAssets` ohne verifizierten Import bleibt leer; die bestehende stationäre E54/E203-Gasroute ist unabhängig davon nachweisbar, nicht mit mobilem Anhänger verwechselt.
- E134 Cockpit-Sichtfahrt und E127 tatsächliche Nacht-/Wetterdarstellung gemeinsam nativ prüfen, kein Schatten-/UI-HUD-Urteil aus CPU-Test. E124 Produktionsbericht mit tatsächlicher Produktionskurve, Such-/Wartezeiten und menschlichen Irrwegen am gemeinsamen Rechnerpaar nachziehen.
- Kein Konsolenpfad in den normalen Stockpreis-Messungen. Separater E115-Entwicklermodus später ausschließlich in markierter isolierter Sandbox mit eigenen Zeit-/Budgetbelegen ausführen; niemals als normale Progression ausgeben.

## Bestehende Belege und Status

[E111 Volumenbalance](volumen-balance.md) und dessen native Kaufbelege vom 26./27.12. zeigen bereits zwei tatsächlich bezahlte Startwerkzeuge aus dem normalen Konto (Feuerstein 0,30, Feuerzeug 2,40, native Solo-Starterprobe). E137 verwendet diese Erkenntnisse, behauptet aber keine neue gemessene volle Industrietime ohne echten kombinierten Lauf. Die unabhängigen bestehenden E128/E129/E132/E133/E135/E136/E203 Kernprüfungen bleiben gültig nur in ihren jeweils dokumentierten Grenzen.

**Neu:** Git-diff und Rustfmt der isolierten Testdatei geprüft. Kein eigener paralleler Cargo/GPU-Lauf; tatsächliche neue Logs/Messwerte erst nach zentralem Build hier ergänzen. Das gemeinsame Ticket bleibt offen bis die relevanten produktiven Art-/Regelanschlüsse und tatsächliche 2-Rechner-Spielprobe vorhanden sind. Keine falsche Abnahme.

## R30b-Folgeprüfung: reale Startgasfreilegung

Der gezielte echte CPU-Lauf auf `1c8cd139` erreichte die tatsächlich bezahlte
Werkzeugleiter bis Doppel-Unkrautbrenner (1560 kontrollierte repräsentierte
Arbeitssekunden), den echten CP02-A/B-Vergleich (Thermodynamik 0,033927602 m³/s
und 1,130920050 Geld/s; Geologie gleiche Masse, 1,221393654 Geld/s), die
finanzierbare gesperrte Werkstatt ohne Abbuchung und die tatsächliche negative
Sonnenhöhe/Nachtfahrt (-87,25°, 2,083531 m). Der anschließende alte Test
verlangte fälschlich das bereits freigelegte Startgas _vor_ dem Schmelzpfad.

Korrektur ausschließlich am Fixture: Die genuine Seed-42-Startquelle ist
bekannt, aber vom echten Profil noch eisbedeckt (kein Gratisanschluss). Erst
echter `Place`-Fehlversuch ohne Debet, dann vorhandenes bezahltes E100-Budget
über E97/E101 und den tatsächlichen `GasPlugin`-AfterThaw-Owner. Stabile
Feld-ID/Position, tatsächliche Null-Resttiefe und Bett-Radius sind zwingend;
auch das echte Fundament-Kontaktprofil wird geprüft. Kein Feld-/Ledger-Setzen,
keine angenommene Werkstatt. Die erneute CPU-Ausführung und der reale
Versorgungsnachweis sind zentral offen; der vorherige Lauf gilt nur bis zur
Nachtfahrt als tatsächlich belegt.
