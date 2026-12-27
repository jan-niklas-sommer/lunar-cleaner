# E191: Lokaler Fehlerbericht folgt der Menüsprache

**Vorher:** [Echter EN-Playtest mit deutschem Bericht](../review/e191/4384a40/report-review.png): Nach Wahl von Englisch blieben Überschrift, Szenenname, Messwerte, Datenschutz und Abschlussbestätigung deutsch.

**Produktionspfad:** `src/playtest_report.rs` liest die vorhandene lokale `Preferences.language` beim Öffnen und bei einem Sprachwechsel. `ReportPanel::set_language(ReportLanguage::{De,En})` aktualisiert nur Text und zugängliche Namen der vorhandenen Bevy/Lunex-Bedienelemente. Der Konstruktor und deutsche Standard bleiben für eigenständige Studio-Beispiele kompatibel. Ein Sprachwechsel lässt Benutzertext, Sensitivitätsklasse, Bildfreigabe, Daten, Auswahl und offene Bestätigung unverändert. Selbst ein redigierter Schritt wechselt nur in der Vorschau die Sprache. Dateinamen, HTML/TXT-Inhalte, Freigabe und Screenshot-Sperre der Produktion bleiben unverändert.

**Regressionen:**

- `cargo test --bin eisplanet report_controls_relabel_live_without_releasing_data_or_capture`: echte Bevy-UI-Entities Deutsch → Englisch → Deutsch; zugängliche Schaltflächennamen und ausgewählte Messwerte; keine Datei vor Bestätigung; separater EN-/DE-Export mit byteidentischem lokalem TXT und HTML, keine fremden Daten oder Bilddateien.
- `cargo test --bin eisplanet actual_adapter_blocks_images_and_discards_on_snapshot_change`: tatsächliche Spracheinstellung beim Öffnen und bei laufendem Wechsel; unveränderte Ansichtssperre und Abbruch bei Epochwechsel.
- `src/e191_local_review.rs`: Der bestehende native Lauf darf das Review-Bild erst erfassen, wenn die EN-Texte und semantisch beschrifteten/aktivierten bzw. gesperrten Bedienelemente tatsächlich Layout-Fläche besitzen. Er erwartet weiterhin null Exporte bis zur expliziten Bestätigung, keine tatsächliche Screenshot-Freigabe und nach Bestätigung ausschließlich HTML + TXT. Start mit frischem expliziten E191-Prüfprofil, siehe [Runner](E191-E226-review-runner.md).
- Im Einzelworktree ausgeführt: alle **8 E187-Tests** des unveränderten Daten-/Datenschutzkerns erfolgreich (`rustc --edition 2024 --test src/studio/report/data.rs`); eigenständiges `examples/studio_e187.rs` inklusive neuer UI-Tests mit den lokal vorhandenen Bevy/Lunex/Serde-Bibliotheken Rust-typgeprüft, ohne GPU.

**Abnahmegrenze:** Die Typprüfung ist kein ausgeführter UI-Test und kein Screenshot. Der koordinierte integrierte Testlauf und der native DE→EN-Vorher-/Nachher-Beleg werden getrennt geführt; die gemeinsame E191-Abnahme bleibt offen, bis die produktiven Gates erfüllt sind. Neue Modelle, Assets, Fonts, Übersetzung von Exportdateien oder Änderungen am Spielstand sind nicht Teil dieses Pakets.
