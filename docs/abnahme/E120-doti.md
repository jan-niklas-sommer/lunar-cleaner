# E120 · Produktive lokale DE-/EN-Präsentation

Ausgangsstand 3350ac6: Hauptmenü und Einstellungen waren zweisprachig (E191), aber die produktiven HUD-/Scanner-/Shop-/Karten-/Siegtexte waren weitgehend auf Deutsch festgelegt. Die lokalen Einstellungen bleiben die einzige Sprachquelle; keine zweite Resource für die Hostsprache, keine Übertragung per Netzwerk.

## Umsetzung

- \`src/ui/locale.rs\`: typisierte Material- und Ausrüstungsnamen auf stabilen Spielschlüsseln, DE-/EN-Zahlenformat für vorhandene rein numerische Werte, compilergeprüfte Paare für interpolierte Sätze, E170-Katalogzugriff mit deduplizierter Missing-Key-Warnung im Entwicklungsbuild. Bekannte ältere Spielmeldungen werden nur am Anzeige-Rand umgesetzt; unbekannte echte Fehlerursachen bleiben lesbar und unverändert. Kein Code/Adresse/eingegebener Text wird durch einen allgemeinen Übersetzer verändert.
- \`src/ui/hud.rs\`: fünf statische Überschriften getrennt von den 27 bestehenden dynamischen Werten; Ausrüstung, Kaufbarkeit, Material, Tiefe, Schichten, Scannerstatus, Einheiten, Fahrzeug/Jetpack/Bonus mit Singular/Plural, wichtige bekannte HUD-Hinweise und tatsächliches Pfeiltastenprofil; keine neue Geometrie oder Finanz-/Weltberechnung.
- \`src/shop.rs\`: alle fünf Reiter, Artikelnamen, Preis-/Fehlbeträge, Stufen, Ausstattung, Baustoffe, Roboter/Zuordnung, Kauf-/Retry-/Unknown-/Bestätigungsdarstellung. Bei aktivem Sprachwechsel werden nur View-Entities neu aufgebaut. Katalogschlüssel, Quote, Click, PendingPurchase-Token, Feedback, Host-Ledger und replizierter Bestand unberührt. Meldungstitel aus stabiler Kauf-ID, Anzeige in jeweiliger Sprache.
- \`src/menu/first_steps.rs\`, \`src/ui/join_ready.rs\`, \`src/ui/session.rs\`: Erstspielerhilfe, Ladeoverlay, Menü-/Verbindungsstatus und Einstellungs-/Eingabehinweis. Vorhandene Settings-Persistenz unverändert.
- \`src/planet_map.rs\`, \`src/victory.rs\`: Karte beim Öffnen, Legende, Materialproben, Restfelder, Navigation, Abschluss- und Auszahlungsansicht in aktiver Sprache. Kein Eingriff in Marker-, Geometrie-, Treffer- oder Siegermittlung.

## Prüfpfad

- Ganzes Rust-Spiel inkl. Tests mit vorhandenen lokalen Bevy-Bibliotheken über \`rustc --test --emit metadata\` typgeprüft, ohne neuen Cargo-/GPU-Build.
- Neu: \`cargo test --bin eisplanet e120_distinct_client_locales_share_one_authoritative_purchase\` erzeugt tatsächliche deutsch-/englischsprachige Stock-Views und native Bevy-Shop-Entities, aktives Activate, echten Gastauftrag/Host-Kauf, unveränderte Token-Korrelation nach UI-Sprachwechsel, einen einzigen Abzug und replizierten Bestand. Keine echten Speicherstände.
- \`cargo test --bin eisplanet known_equipment_and_materials_keep_identity\`, \`downgraded_scanner_display_cannot_print_cached_deep_information\` (beide Sprachen, keine Anzeige gesperrter Scannerinformationen), bestehende E191-Settings-/Shop-/HUD-Regressionsprüfungen.

## Noch offen im gemeinsamen Abnahme-Gate

Die neu hinzugefügten Rust-Tests wurden in diesem Worktree typgeprüft, jedoch nicht neu gelinkt/ausgeführt (zentraler Testlauf). Der tatsächliche native 720p-/Ultrawide-Vergleich für lange Texte, der Neustart-/Prefs- und lokale Menü-Sprachwechselbeleg und die echte Zwei-Rechner-Kaufprobe sind separat zu prüfen. Einige fachfremde, dynamisch erzeugte Legacy-Meldungen aus Gameplay/Verbindung/Saves können noch deutsch sein; unbekannte Ursachen werden bewusst nicht umformuliert. Die lokalisierte statische Legende/Overlay-Kopie wird beim nächsten normalen Öffnen frisch dargestellt; die dynamischen HUD- und Shop-Texte reagieren auf laufenden Sprachwechsel. E120 erst nach den realen Abnahme-Gates schließen.
