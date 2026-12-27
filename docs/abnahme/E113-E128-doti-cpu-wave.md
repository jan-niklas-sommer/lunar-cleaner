# Erste integrierte Kampagnen-Welle (27.12.2026)

Rust-Quellstand `f6e56f999b47` (mit E113/114/115/118/119/120/123/126/195, E191-Report). `cargo test --offline --locked --bin eisplanet -- --test-threads=4 --nocapture`: **622 bestanden, 0 Fehler, 13 gezielt ignorierte Probes**. Tatsächlicher normaler Debug-Spielbuild erfolgreich, SHA256 `850C3030E066EF09F9AA35ED95447AC3553CE7A5CDA4B489ED41A98FAD443EBD`. Der neue Titel/Cozy-Hauptmenü rendert tatsächlich auf RTX 5080, Bild und Benutzerführung im real gestarteten isolierten Spiel geprüft. Der getrennte E191-Review-Harness hat den vollständigen DE/EN/Report-Restart-Pfad bei Stage 0 wegen Windows-DPI verworfen (actual 1920×1080 statt requested 1280×720); keine falsche Native-Report-Abnahme. Fix ist gezielt review-only vorzubereiten. Dev-dynamic-linking-Feature benötigt noch das lokale `bevy_dylib` Paket; Default-CPU-Test kompiliert und prüft Dev-Module, beweist nicht echten F11-Lauf.

- E113 57 exakte Preise je Profil (Rust, dekodierter Host-Payload, Python), 2389 unveränderte Legacy-Bytes. Neue Profilwerte sind additiv, eingefrorene Hostprofil-Persistenz/Transport folgt.
- E114 V5-Archiv und Backup/Cancellation, V1–V4-Migration und Golden-V4 zweimal erfolgreich, kein automatisches Downgrade oder neue V4-Layoutänderung; echte Mehrplanet-Menüauswahl und Kampagnenprofil-Anschluss noch offen.
- E115 echte drei CPU-Tests; Seed 77 kompakt 11/12 Abschluss, 94,596 %, 11423,680850 m³ echter Abtrag. Keine normalen Saves/Spielerpreise verändert.
- E118 96 Fahrzeuge, 768 logische Sounds; 0 in der Ferne und 5 bei Rückkehr, tatsächliche PCM-Rückkehr und Fade; Mixer-CPU P50/P95 179/326 µs in der 194-Layer-Probe. Kein Hörurteil, E110 physischer Hörnachweis bleibt offen.
- E119 reale ECS-Allokationen alt 4096, kleine Retention 3588, große 32; Budgetvariante 1/180 erzeugt gleiche tatsächliche Eisbilanz. Kein GPU-Benchmark.
- E120 echter zweisprachiger Shop/Kauf mit einem Host-Debit, sprachwechselnde Darstellung und stabile Schlüssel; native E191 Langtextprüfung und Zweitrechner bleiben offen.
- E123 echte simultane Receipts, Fahrerwechsel, Ledger/Bonus, Legacy-m² und bounded Verlauf, alle vier Tests bestanden; tatsächliche E124-Menüanbindung und persistenter Verlauf getrennt.
- E126 vier CPU-Tests mit echter gespeicherter VolumeRound-Zeit, keine zweite Weltuhr. Anbindung an eingefrorenes Profil und bestehendes SunKey/E235 bleibt offen.
- E195 zwei echte getrennte CPU-Tests, markierter Replay-Pfad, erste Abweichung und Quittungen stimmen; tatsächliche native Erfassung mit Dev-Feature bleibt offen.
- E194 historische E111-Profilkopie SHA exakt normalisiert, 6/6 Python-Tests auf dem integrierten Stand, 40 Szenariofälle, keine Balanceänderung; reguläre native Duo-Messung fehlt.

Teilpakete absichtlich unabhängig von physischer E112/E110-Gesamtabnahme integriert. Keine formale Ticket-Schließung ohne jeweils echte offene Gates. E227 getrennte optisch noch nicht abgenommene Grafik-Iteration bleibt auf Feature-Branch.
