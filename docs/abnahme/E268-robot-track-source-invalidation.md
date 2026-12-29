# E268 – Unveränderliche originale Roboter-Kontaktquelle: Laufzeit-Invalidierung

Ergänzung zum bereits eingefrorenen, ausgewählten Original-Track-Profil. Der
Dateistempel alleine kann eine Veränderung eines bereits geladenen Bevy-Assets
nicht erkennen. Ein solcher Wechsel darf weder die bisherigen zehn
Track-shoe-Stützflächen noch den Chassis-/Effektursprung weiter legitimieren.

- `forest_session_industry_runtime.rs` installiert die Beobachtung nur bei
der explizit ausgewählten und bereits quellgeprüften Original-Track-Variante.
Die historische Radialvariante erhält keine zusätzliche Asset-Überwachung.
- `RobotModels::watch_sources` verarbeitet `Modified`/`Removed` für die zwei
wirklichen Szene-Handles, die bei der echten Formprüfung gelesenen Mesh- und
StandardMaterial-IDs und passende Standard-Quellpfade der beiden gepinnten
GLB-Dateien mit den ursprünglichen Scene0-/Primitive-/Material-Labels. Damit
bleibt selbst eine entfernte Pfadzuordnung bei einmal gebundenen IDs erkennbar.
Fremde Assets, kosmetische Material-Kopien und normale Added-Ereignisse
widerrufen die Auswahl nicht.
- Die erstmalige ausgewählte Formprüfung verlangt neben dem originalen
Mesh-Handle auch das tatsächlich vorhandene StandardMaterial. Der bestehende
PreUpdate-Refresh prüft nach einem erfolgreichen Import zusätzlich die
weiterhin vorhandene Quellenkette (Scene, Meshes, Materialien), ohne erneut
Vertices oder eine Stützebene zu berechnen. Ein zwischenzeitlich fehlender
gebundener Original-Handle widerruft beide Formen permanent.
- Vor dem nächsten Owner-Frame macht ein solcher Widerruf beide Formcaches
unbrauchbar; `selected_source`, `ready`, physische Arbeit und die bestehenden
Support-/Save-Witnesses können daraus keine gültige Auswahl mehr ableiten. Die
bereits bezahlten Roboterzeilen bleiben erhalten. Ihre eigenen Root-Entitäten
werden verborgen, ready/moved und die bisherige Kontaktplane zurückgesetzt;
die vorhandene unbekannte Belegungsprüfung sperrt konservativ. Kein neuer
Roboter, keine Änderung an Kauf, Wallet, Frost oder World-Clock. Ein frischer
verifizierter Import ist notwendig; ein später erneut auftauchendes Asset
heilt den laufenden ausgewählten Bank-Witness nicht.

Prüfstatus: statische Quellprüfung und Diff-Hygiene. Keine lokale
Kompilierung, keine CPU-/GPU-/Spiel- oder Audio-Prüfung. Für die gemeinsame
Abnahme auf dem Kollegen-PC: ausgewählte Bank mit real importierten zwei
Original-GLBs/Track-shoes bestätigen, tatsächliches Scene-/Mesh-/Material-
Asset jeweils getrennt modifizieren/entfernen (einschließlich entferntem
Assetpfad), beide unveränderten Zeilen/Witnesses sofort sperren/verbergen,
Owner-Arbeit und Save/Audio sperren; getrennt fremdes Asset/Material-Derivat
und historische Radialvariante ohne Widerruf prüfen. Kein Testbeleg durch
bloße Quelldokumentation.
