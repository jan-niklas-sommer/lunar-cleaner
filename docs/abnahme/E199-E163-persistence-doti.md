# E199/E163: Produktiver Welt-, Speicher- und Gastanschluss

## Integration (Source proof, native Abschluss bleibt offen)

* Neue explizite Welten aus dem E156/E157/E160-Modus-Editor frieren die tatsächlich
  validierten optionalen `ExpeditionSettings` ein. Die vorhandenen HomeBase- und
  Gas-Erzeugungssysteme laufen vor dem Host-Port-Wechsel in einer getrennten ECS;
  auf dem echten E97-Volumen wird das feste E199-Layout erstellt. Falls die
  vorgegebenen Fundfamilien nicht platziert werden können, wird kein alter
  Spielstand geändert und keine schlecht passende Ersatzwelt erzeugt.
* `AchievementThresholds` und ein echtes E163-Archiv werden nur bei neuem,
  offiziell eligible E156-Kampagnenmodus mit exakt kompiliertem Stock-Expeditionsprofil
  und normalem Kontext installiert. Freies Spiel, Sandbox, geänderte Expedition,
  ältere Welt ohne Config, Review und Demo erhalten keine Achievements.
  Der bisherige E163-Live-Katalog vergibt tatsächlich nur Mundgeruch; weitere
  Kriterien werden nicht als implementiert ausgegeben.
* Beide Speicher-Capture-Wege und der tatsächliche Host-Snapshot verwenden
  optional `__expedition_v1` innerhalb des vorhandenen V4 StateBlob-Kanals:
  kanonische Settings, E199-Layoutreservierungen+Journal und optionales
  validiertes E163-Archiv. Das Tag ist auf 2 MiB begrenzt; unbekannte Version,
  Dublette, Restbytes, fehlender Volume-/Mode-/Gas-Anschluss oder inkonsistente
  Empfangssequenz werden vor Veröffentlichung verworfen. CP01/CP02/SV41,
  Forschung/Verlauf und historischer Zustand ohne Tag behalten ihre Formate.
  Ein bestehender Save/Planeten-Slot kann die eingefrorenen Einstellungen nicht
  nachträglich austauschen oder verlieren. Fehlender alter Abschnitt ist wirklich
  absent, niemals Defaults aus der lokalen TOML.
* Der Netzwerk-Deltaweg sendet nur `__expedition_delta_v1` mit kleinem,
  begrenztem Journal-/Award-Snapshot, nicht erneut das Gas-Reservierungsarray
  oder die Regeln. Der echte E97-Undo-Checkpoint bleibt bis zur Validierung
  der Kandidaten-Terrainfelder und des exakt prospektiven E101-Receipt-Floors
  offen; auf Fehler werden Tiefenkacheln und Feldbilanzen zurückgerollt,
  Accounting/Fleet/Players/Inventar/Journal/Achievements nicht veröffentlicht.
  Verifiziert werden nur betroffene Fundflächen; vorhandene Einträge bleiben
  unveränderbar, neu auftauchende Einträge müssen auf tatsächlich geänderten
  freigeschmolzenen Feldern mit neuem Beleg liegen. Geänderte Gasfelder werden
  gegen die initialen Reservierungen verglichen. Kein Planet-/Ledger-Vollclone.
  Baseline/Rejoin werden stumm installiert. Live-Gast übernimmt ausschließlich
  bestätigte Host-Auszeichnungen; alte Bestätigungen können keine neuen Toasts
  auslösen. Gleiche Netzwerkverbindung erlaubt weder neue/fehlende Regeln
  noch zurückgeschriebene Entdeckungen oder Fortschritte.
* Die alte E156-Modus-Roundtrip-Regression verwendet ausdrücklich den E157
  Legacy-Copy ohne historische Expedition; Test-Kontext genau einmal erzeugen,
  weil erneute Fixture::context()-Preflight nach Schreiben des ersten Saves
  zu Recht eine nicht mehr frische Testwelt verweigert.

## Regressionspfade

- `save::tests::e199_e163_actual_explicit_world_save_restore_and_no_legacy_upgrade`:
  Seed 42, echtes eingefrorenes Stock-Layout, separater markierter Sandbox-Slot,
  vollständiger Save/Load, stabile Config+Journal, keine Sandbox-Awards,
  historische absence ohne Re-Seed und unveränderter bestehender Save.
- `net::depth_sync::tests::e199_e163_live_host_snapshot_sparse_delta_and_real_receipt_rollback`:
  realer paralleler Host/Gast in RAM, echtes E97/E101-Fossil-Freilegen,
  Host-Snapshot, doppelte Tag-Ablehnung, fehlende Deltaextension rollt
  tatsächliche Tiefenkacheln+Feldbilanz+Wallet+Journal unverändert zurück;
  anschließender echter Deltaabschluss identisch. Separater offizieller
  Kampagnenstart liefert echte leere Award-Baseline an Gast, stumm.
- Fachlich vorhandene E163-Regression des echten persönlichen direkten
  Atemabtrags und E199/200-Regression tatsächlicher Freilegung bleiben erhalten.

Rustfmt-Parser, `cargo metadata --offline --no-deps --format-version 1` und
`git diff --check` sind bestanden. Die eigentliche Cargo-/Native-Prüfung läuft
zentral; die hier genannten neuen Rust-Tests sind noch nicht ausgeführt.
Noch offen: tatsächliche native Funddarstellung, Scanner-/Journal-UI im normalen
Spiel, weitere echte Achievement-Kriterien, Zweitrechner-Koop-Abnahme.
Keine persönlichen Saves oder rendernden GPU-Tests wurden in diesem Worktree
ausgeführt.
