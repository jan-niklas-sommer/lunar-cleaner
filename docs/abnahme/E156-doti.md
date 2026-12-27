# E156 – Weltmodus, Herkunft und dauerhafte Erfolgssperre (Teilübergabe)

Ausgangspunkt origin/main c1f0434. Isoliertes Modul src/session/mode.rs für
die tatsächlichen eingefrorenen Spielregeln; kein zweites Simulationssystem,
keine Benutzer-/Steam-Onlineaktion, keine Änderung bestehender Spielstände.
E144 bleibt tatsächliche Abhängigkeit. Ticket nicht abgeschlossen; Save,
Netzwerk, Menü, neue Speicherplatzwahl und E157+-Erfolgsereignisse integriert
der Hauptagent separat.

## Autoritative Schnittstelle

- Rules { seed: WorldSeed, balancing: &Balancing, volume: Option<&WorldProfile>,
  campaign: Option<&FrozenCampaignProfile> } aus dem bereits echten Host,
  validierten Staging-Snapshot oder explizit vorbereiteten Neuweltplan. Regeln,
  Katalog, Homebase, Seed und Weltparameter werden erneut validiert;
  Kampagnenprofil ohne Volumenwelt ist ungültig.
- ModePreview::inspect(requested: WorldMode, rules, &test_world::Context)
  bietet Kampagne / Freeplay / Sandbox, effektiven Modus, Herkunft,
  Gate, LockReasons, Profil-ID und eingefrorene Regelidentität. Kampagne
  nur mit exakten kompilierte offiziellen Regelwerten aus balancing.toml
  (einschließlich Katalog, Seed-gefrorenem Strata-Profil und FCP1
  Kampagnenprofil), bestätigt durch standard.toml. Kein bloßer Profilname,
  veränderliche lokale Datei oder Hash macht eine Welt offiziell.
  Eigene Regeln brauchen ausdrückliche Freeplay-Auswahl. Sandbox ohne
  markierten E234-Kontext wird nicht erzeugt. Markierte Review/Demo/Sandbox
  bleiben vollständig gesperrt.
- ModeRecord::create(&preview, rules, context) prüft explizite Gate-Freigabe
  und unveränderte tatsächliche Regelvorschau; generiert unabhängige
  zufällige 128-bit WorldId. Welt-ID, root/parent-Abstammung, Modus,
  ursprüngliche Herkunft, Übergangstyp, Seed, Regelprofil-Version 1,
  konkrete Generator-Version und Konfigurationsdigests sind private
  Felder der Ressource. Der existierende CampaignId/PlanetId des Containers
  hat eine andere Rolle und bleibt unverändert.
- Saverouter: ModeRecord::slot_stem liefert einen ausschließlich aus Modus
  und Welt-ID abgeleiteten stabilen Stem (campaign-/freeplay-/sandbox-).
  Der echte Speicherplatzbesitzer entscheidet vorhandene richtige
  Container-/V4-Erweiterung, Verzeichnis, Dateischreibregeln und E234-
  Netzwerk-/Pfad-Isolation. Kein aus Namen oder Profilnamen gebauter Pfad.
- ModeRecord::encode_for_snapshot(rules, context) erneut gegen die wirklichen
  Fakten prüfen, WM01-DTO (max. 1 KiB) eingebettet neben bestehenden
  Snapshot-/Save-Daten. restore_snapshot vor tatsächlichem Commit/Spawn
  gegen dieselben validierten Fakten und Kontext durchführen; unbekannte
  Version/ungültige Größe/Struktur/fehlende obligatorische Sperre oder
  unpassende tatsächliche Regel-Digests ablehnen. Unbekannte
  Regelprofil-Version erhält dauerhafte UnknownProfile-Sperre.
- ModeRecord::from_legacy(LegacySource::V4Standalone |
  CampaignArchiveWithoutMode | Unknown, rules, ctx) erzeugt spielbaren
  gesperrten Stand ohne rückwirkende Erfolge. Für alte Dateien ohne
  Welt-ID wird genau beim ersten realen Migrationsvorgang eine neue ID
  vergeben; der vorhandene Save-Adapter muss diese ID anschließend im
  neuen Speicherformat erhalten. Reines Lesen schreibt keine Altdatei.
- ModeRecord::copy_freeplay, reset, prestige: neue Welt-ID mit
  ursprünglicher root-ID, Vorgänger-ID, Herkunft und monotoner Sperrmenge.
  Kopie ist immer dauerhaft Freeplay/Copy oder isoliert Sandbox;
  geänderte Kampagnen-Resetregeln nur getrennte explizite Freeplay-Kopie.
  Ungeprüfte abweichende Prestige-/Folgeplanetenregeln werden vorsorglich
  gesperrt (kein vortäuschender offizieller Übergang vor tatsächlicher
  E143/E144-Abnahme). Reset/Prestige einer bereits gesperrten Welt kann
  keine Sperre entfernen. Sandbox-Ableitung in normalem Kontext
  ist abgelehnt.
- ModeRecord::restore_rejoin prüft gleiche Welt-/Abstammungs-IDs,
  Herkunft, Modus, Regeln und keine zurückgenommene Sperre. Nur für
  Ersatzsnapshots derselben Runde verwenden; echte neue Hostverbindung
  erhält ein eigenes validiertes Record über restore_snapshot.

Eligibility ist ausschließlich vorausschauende Klassifizierung per
prospectively_eligible; es gibt kein Ereignis, keinen AchievementStore-
Schreibzugriff und keine Rückdatierung. E157+ muss echte hostseitige
neue Ereignisse, Baseline/Identität/Duplikate und E234-Testweltprüfung
zusätzlich prüfen, insbesondere die Abwesenheit des Records = gesperrt.
Normaler Look/Audio/Sprache/Controller/Graphics kommen in Rules/DTO nicht vor.
FNV-Längenprüfungen erkennen Korruption und Regelabweichungen, sind **kein
Anti-Cheat-Sicherheitsbeweis** gegen böswillig selbst editierte lokale Dateien.
Die offizielle Version 1 entspricht dem kompilierten akzeptierten
Profil; zukünftige Regelversionen müssen alte Referenzwerte als eigene
unveränderliche Version erhalten oder alte Herkunft gesperrt behandeln.

## Tatsächliche CPU-Regressionsfälle

- e156_compiled_official_actual_rules_not_profile_name_or_local_edits:
  originale kompilierte Regeln, gleicher Seed unterschiedliche Welt-ID,
  geänderte reale Geldwerte, identischer Profilname mit geändertem
  Preis, reales playtest_kompakt-Profil, explizite Freeplay-/Sandbox-Gates.
- e156_real_marked_contexts_never_restore_official_eligibility: echte
  E234-markierte Sandbox / Review / Demo Context-Fixtures mit Preflight
  und isoliertem Profil; auch Umhüllen einer normalen Welt sowie
  Ableitung bleibt gesperrt.
- e156_immutable_golden_v4_migrates_locked_without_changing_original_bytes:
  tatsächliche unveränderte 70.877-byte E228 Golden-V4-Datei, bestehender
  Envelope-, Checksum- und V4-Codec, originale Profile/Seed, Legacy-
  Herkunft gesperrt; Original-Payload wird ohne Änderung re-encodiert.
- e156_copy_reset_prestige_rejoin_and_unknown_provenance_never_drop_locks:
  Herkunft ohne Modus/E156, Kopie, Reset, Prestige, IDs und monotone
  Sperren, abgelehnte Sperr-Entfernung in Ersatzsnapshot, unbekannte
  Profilversion.
- e156_typed_snapshot_actual_profile_mismatch_and_graphics_language_independence:
  reale veränderte Balancingwerte/Seed, falsche ID, Reste/Abschneiden,
  tatsächliche Preferences-Änderung für Grafik/Audio/Sprache im ECS.

Vollständiger Spielcode + neues Modul werden gemeinsam rein per Rust-
Metadaten typgeprüft, keine parallele GPU-/Cargo-Kompilierung. Der
integrierte Build muss die neuen Tests tatsächlich ausführen; nur dann
kann ein Ausführungsbeleg ergänzt werden. Produktive Menü-/Slot-/Save-/
Netz-/Achievement-Integration, echter Rejoin und E144 bleiben offen.
