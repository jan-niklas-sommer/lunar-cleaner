# E156–E158 · Produktive Modusauswahl und eingefrorene Identität

**Live-Adapter** auf den echten bestehenden Rundenkonstruktor, UI,
V4/CP02-Spielstände und Volume-Netzsnapshot. Keine Änderung an
Balancingwerten, Modell-/Terrain-/Schmelzalgorithmus oder bestehenden
Kauf-/Auszahlungsprotokollen.

## Native Bedienung und Weltstart

- In der produktiven Haupt- und Hostseite ist die primäre neue Welt
  ausdrücklich die 3D-Kampagne mit offiziell eingefrorenem Profil. Der
  sichtbare Modus benennt Freeplay als eigene Weltregeln ohne Erfolge; die
  markierte Testwelt zeigt Testmodus statt eines offiziellen Versprechens.
  Die alten CLI-/technischen Einstiegspunkte bleiben für bestehende
  Altspielstand- und Review-Fixtures bestehen.
- Freeplay/Sandbox öffnet E158 in der echten bestehenden Menüseite. Ein
  eigenes modales TabGroup besitzt Tastatur/Maus/Controller. Der vorherige
  Menü-Root wird entfernt; Legacy-Activate, Back, Submit, Fokus und
  Controller-Handler können nicht gleichzeitig auslösen. Abbrechen kehrt
  in dieselbe Solo-/Host-Seite zurück, ohne Welt oder Save anzulegen.
- Native Kampagne nutzt exakt E157s kompiliertes Standardprofil, Freeplay
  den validierten eingefrorenen E158-Kandidaten. Der tatsächliche
  `LocalRoundPlan::prepare_mode` prüft offizielle Regeln, Volumen,
  Herkunft, E234-Kontext vor jeder Mutation. Kontext wird beim Install
  erneut geprüft. `begin_volume_session_inner` erzeugt das echte Grid,
  Homebase, VolumeRound und Gasfelder. Erst nach echter Installation
  existiert der ModeRecord. Keine künstliche 2D-/Preview-Runde. Hoststart
  erhält ein lokales eindeutig gebundenes PendingModeHost mit geprüftem
  Port und WorldId; veraltete/mehrfache Aufträge werden nicht angewandt.
- Sandbox ist nur in markierter E234-Isolation möglich. Bestehende
  explizite Welt zeigt tatsächliches eingefrorenes Profil schreibgeschützt
  über E158; keine In-Place-Konvertierung offizieller Regeln.
- Alte Spielstände ohne explizite Modusmetadaten bleiben nutzbar und
  eindeutig erfolgsgesperrt (fehlender ModeRecord; UI benennt Altstand).
  Historische Byte-Fixtures werden nicht still in eine neue Identität
  umgewandelt; eine explizite Kopie/Migration mit neuer persistenter
  Identität bleibt E160/E161. Fehlende/alte Daten können nie offizielle
  Erfolge erhalten.

## Persistenz / Rejoin

- Optionaler reservierter StateBlob `__world_mode_v1` im bereits
  versionierten **Volumen**-V4-Body (WM01, max. 1024 Bytes). CP02 verwendet
  seine alten Archiv-/FCP1-/RCP1-/HCP1-Wrapper weiter. Kein geänderter
  positional Registry-Eintrag, keine Mode-Deltas, keine neuen
  obligatorischen Felder für alte V4/V5/CP02. Vor Registry-Staging werden
  ausschließlich exakt bekannte Metadaten entnommen; doppelte, unbekannte,
  falsche Regeln/Seed/Modus/Größe scheitern vor Installation. Archiv lädt
  dabei sein tatsächlich gespeichertes eingefrorenes Kampagnenprofil.
- Modusslot ist `{campaign|freeplay|sandbox}-<32hex>.campaign.eis`, oder
  `.eis` wenn kein eingefrorenes Kampagnenprofil vorliegt. Der normale
  Altspielstandname bleibt erhalten. Der native Slot-Katalog enthält nur
  begrenzte exakt benannte lokale Dateien; vollständige Validierung und
  Abgleich von Dateiname und gespeicherter Identität passieren erst beim
  echten Load. Der Save-Worker nutzt den aktuellen aktiven Modusslot;
  explizite falsche Zielidentitäten dürfen andere Welten nicht ersetzen.
  E234-Context isoliert Testdateien auch im detached Worker.
- Live HostDepth hängt WM01 am echten vorhandenen paginierten
  Volume-Snapshot an. Detached Guest-Worker validiert denselben
  gespeicherten Kontext und dieselben echten Regeln. Nach bestätigtem
  Modus einer Transportverbindung lässt `GuestDepth` bei Resync keinen
  Austausch/Wegfall der Herkunft, WorldId, Profil- oder Erfolgssperren zu.
  Eine neue Verbindung startet mit neuem Guard; alter Legacy-Host bleibt
  ohne ModeRecord. Neu eingebrachte Wahl ist nie ein Gast-Kauf/Spiel-Action.
  Die tatsächliche installierte ModeRecord-Ressource bleibt E163s
  fail-closed Voraussetzung; Laden oder Rejoin selbst vergibt nichts.
- Es entstehen keine neuen Abhängigkeiten, kein verändertes
  Kampagnen-TOML und kein Speicherstand des Spielers im Test.

## Regressionen und offene Gates

Neue Tests (zentral mit den kombinierten Modulen ausführen):
- `e156_e158_native_menu_excludes_old_actions_while_freeplay_owns_focus`
  prüft tatsächliche Menü-Entitäten/Activate und Wiederherstellung.
- `e156_e158_actual_mode_save_reopen_stable_identity_and_no_overwrite`
  nutzt echte VolumeRound im markierten Sandbox-Context, produktiven
  Save-/Load-/CP02-Pfad, zwei echte Worlds mit identischen Regeln aber
  unterschiedlichen IDs und verhindert Überschreiben des ersten Slots.
- `e156_explicit_mode_slots_parse_exact_namespace_only`.
- `e156_e158_actual_host_snapshot_keeps_mode_and_rejects_bad_identity`
  nutzt den wirklichen HostDepth-Snapshot, detached Guest-Validator,
  vollständige Übernahme und rejects doppelte/fremde Identität.

Der vollständige Metadatenpass auf 4f1a397 hatte ausschließlich dort schon
vorhandene Fremdfehler in models/discoveries.rs (private Rows/cell_center)
und ui/achievement_gallery.rs (Result<TabNavigation>); die Hauptintegration
hat diese separat korrigiert. Finaler kombinierter Testlauf und gezielte
native Sicht-/Controller-/Zweirechnerprüfung durch Hauptagent.
Keine GPU- oder Hardwareabnahme in diesem Paket behauptet. E144, E160/E161
(Kopieren/reset/prestige/gezielt autorisierte Regelnänderung), E163
(tatsächliche Vergabe-/Dedupe-Eignung) und E199-Expeditions-Datenadapter
bleiben echte Abhängigkeiten; ModeRecord allein gewährt keine Erfolge.
