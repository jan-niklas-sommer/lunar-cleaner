# E232 – HUD/Host-Preisparität (Kernteam, Nachprüfung)

Konkreter Restbefund nach der vorherigen E232-Shop-/Profilabnahme: Das HUD `src/ui/hud.rs` verglich `money + 1e-9 >= price` separat. Der tatsächliche Kauf verwendet `Ledger::affordability` mit `(price * 1e-12).max(1e-9)` und weist ungültige Preise/Kontostände zurück. Beispiel aus realer Werkzeugkategorie: Plasmawerfer 60.000, Guthaben 59.999,99999997 – Host akzeptiert innerhalb der proportionalen Toleranz, der alte HUD-Text und -Balken nicht. Bei ungültigem Geld/Preis konnte der alte Balken zudem NaN bzw. falsch gefüllt sein.

## Änderung

- Preistext und Werkzeug-Füllbalken greifen beide direkt auf die bestehende autoritative `Ledger::affordability` zurück. Nur akzeptierte Angebote zeigen „kaufbar im Shop“ und den vollen Balken. Ein gültiger Gratispreis ist auch bei 0 Guthaben kaufbar.
- Ungültiger Preis bzw. ungültiger Kontostand werden ausdrücklich benannt; Balken 0 px. Kein Teilen durch 0/NaN, keine falsche Freigabe für negatives/infinites Guthaben. Ein gültiger, noch nicht bezahlbarer Preis behält die tatsächliche, abgerundete Teilfüllung.
- Keine Änderung am Ledger, Shop, Preis/TOML, Profil, Simulator, Studio, Netz oder Spielstand. Ausschließlich HUD-Präsentation; keine erneute UI-/Host-Entscheidungsduplizierung.

## Technische Regression

Die zwei inline CPU-Tests in `ui::hud::affordability_parity_tests` führen die echten `refresh_texts`- und `refresh_nodes`-ECS-Systeme aus, lesen `Text` und `Node.width` der tatsächlichen Werkzeuganzeige und vergleichen die Entscheidung mit dem echten `Ledger::buy` auf einer isolierten Ledger-Kopie. Das Anzeigenkonto selbst bleibt bitgenau unverändert. **30 Fälle:** real konfigurierte kleine/große Werkzeugpreise (0, halber Preis, unterhalb/innerhalb Toleranz, exakt, oberhalb), zwei ausdrückliche 150.000-Auditgrenzen, gültiger Nullpreis sowie negative/nichtfinite Preise und Guthaben. Preisüberschreibungen nur im Test; kein Eingriff in Spielwerte. Kein UI-Fenster, keine behaupteten neuen GPU-Bilder.

Prüfkommando: `cargo test --offline affordability_parity_tests -- --nocapture`. Rustfmt-Parser und isolierter Diff-Check erfolgreich; integrierter CPU-Lauf durch Hauptagent steht bei Abgabe dieses Feature-Commits noch aus.


**Tatsaechliche zentrale Pruefung 18ce95b, 27.12.2026:** gesamte integrierte CPU-Suite 516 bestanden, 0 fehlgeschlagen, 11 ignoriert, 10,75 s Testlauf. Gezielte Wiederholung desselben Testprogramms: beide echten HUD-ECS-Tests 2/2 bestanden (30 Faelle), 0,05 s; identische Ledger-Kaufentscheidung und sicherer Text/Fuellstand. Keine Preis- oder Produktionsdaten geaendert. Keine neue GPU-Probe fuer diese rein logische Korrektur.
