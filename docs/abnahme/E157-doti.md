# E157 – Typisiertes Freeplay-Weltprofil (Teilübergabe)

Basis origin/main 8fb4c48. Nur src/balancing/freeplay.rs und diese
Dokumentation. Kampagnen-balancing.toml, standard.toml und alle bestehenden
Spielstände unverändert. Kein Eingriff in laufende Spielregeln, keine
Datei-/Netzregistrierung, kein GPU-Build.

## Vollständiger Katalog und tatsächlicher CPU-Nachweis

Isolierter CPU-Audit mit demselben Rust-Metadatenklassifikator, echter
unveränderter assets/balancing.toml, den tatsächlichen Raster-/Tickkonstanten
und vorhandener toml-Bibliothek ausgeführt:

- **752/752 tatsächliche TOML-Blattwerte** erfasst.
- **446 editierbar, 306 bewusst gesperrt**, 0 unbekannte Pfade,
  0 Standardwerte außerhalb der angegebenen Bereiche.
- Der vollständige typisierte Lauf erfasst zusätzlich den exakten u64-Seed,
  alle tatsächlich serialisierten Defaultwerte und die nicht anwendbaren
  optionalen Tool-/Fahrzeug-Slots. Keine erfundenen Option-Werte.
- Fehlende Metadaten oder nur im TOML vorhandene, aber nicht typisierte
  Schlüssel sind Fehler im Katalogabgleich; nicht heimlich editierbar.

Dieser CPU-Audit belegt die Roh-TOML-Klassifizierung tatsächlich ausgeführt,
nicht den vollständigen Spiel-/Generatorlauf. Das vollständig neue
Spielmodul einschließlich echter Regressionen wurde mit vorhandenen
Bibliotheken per Rust-Metadaten geprüft; zentral ausführen.

Parameter-Metadaten: stabiler Schlüssel (inkl. Feldindizes), Kategorie,
physische oder ausdrücklich fiktive Spiel-Einheit, Number-/Integer-Bereich,
Bool/u64-Seed, Änderungszeitpunkt, betroffene abhängige Felder/Validatoren,
konkreter Sperrgrund. Deutsche/englische Kategorie- und Sperrgrundtexte
über category_label / Parameter::reason_text. Gesperrt bleiben insbesondere
Katalog-/Material-/Algorithmusidentitäten, akzeptierte Kontakt-/Modell- und
Antriebsgeometrien, nicht vorhandene Transport-Arbeitsgeräte, Basiswirkung=1,
falsche Ausrüstungs-Optionen und noch nicht fachlich integrierte
Folgeplanetenparameter. Kein verstecktes Aufweichen der Modellverträge.

## API für E158/E159/E160/E161

- FreeplayDraft::standard(WorldSeed): aus kompilierten kanonischen Regelwerten
  inklusive echtem Strata-/CampaignSettings; kein lokales Überschreiben der
  Kampagnen-TOML.
- FreeplayDraft::from_frozen_copy(&Balancing,&WorldProfile,
  Option<&FrozenCampaignProfile>): echte validierte Quell-Profilwerte als
  **neuer** Weltentwurf übernehmen, exakte Übereinstimmung des Volumenprofils
  mit Regelwerten und Seed verlangen. Keine neue Migration eines alten
  Flächen-Spielstands und keine Änderung eines laufenden Spiels.
- catalog(), baseline_catalog(), standard_coverage(), revision(), seed(),
  derived(), freeze() für Editor, Suche, Vorschau und Vergleich.
- edit_batch(expected_revision, &[Edit{key,value:ParameterValue}]) atomar:
  jede freie Zahl inkl. Grenzen/Typ/Endlichkeit, kein doppelter/unbekannter/
  gesperrter Schlüssel; danach tatsächlicher Balancing::parse_campaign_bundle-
  Validator, WorldProfile-Freeze, Katalog-/Homebase-/Biom-/Thermalprüfung
  und technische Prüfung. Bei Fehler bleibt der gesamte bisherige Entwurf
  inkl. Seed, Revision, Vorschau und eingefrorener Kandidat unverändert.
  Nur bei wirksamer Änderung wird die Revision erhöht.
- reset_field, reset_category, reset_profile für den Ausgangsstand des
  jeweiligen Entwurfs. Gewicht-Reset hält die tatsächliche normierte
  Verteilung/Zeile gültig. Andere gekoppelten ungültigen Kombinationen
  lehnt der Validator ab; passende gemeinsame Änderung im Batch möglich.
- set_material_weight (acht echte Materialien), set_habitat_weight (native
  6x5 Biom-/Habitat-Matrix): proportionaler Rest auf Summe 1 in derselben
  Transaktion, einschliesslich exaktem Nullfall. Kein Zwischenprofil mit
  falscher Summe im Spiel.
- FrozenFreeplayProfile (nur an Root weiterreichen): balancing(), volume(),
  campaign(), seed(), derived(), into_parts(). Root prüft E156 ModePreview
  ausdrücklich mit WorldMode::Freeplay oder markiert Sandbox und erzeugt
  mit diesen vorhandenen tatsächlichen Profilen die reale VolumeRound.
  Ein späterer Draft-Edit kann einen bereits gefrorenen Kandidaten nicht
  ändern. Keine implizite Erfolgserlaubnis, keine übertragene Save-ID.
- Timing::BeforeCreation ist eingefroren; Timing::FutureHostActionCandidate
  kennzeichnet ausschließlich geeignete Kandidaten für späteren
  hostautorisierten Änderungs-Tick in E159/E161. Dieses Modul verändert
  **keine** laufende Welt, keine alte Buchung, keinen abgezahlten Bonus,
  keinen Fortschritt und erlaubt keine clientseitige Änderung. E161 muss
  vorhandene E156-Identität, irreversible Herkunftssperre und eine
  überprüfbare autoritative Regelrevision eigenständig integrieren.

E158 kann tatsächliche Wasser-/Klima-Bedienelemente direkt aus Relief-
Küstenhöhe und realer normalisierter Biomwärme/Feuchte/Habitate bauen.
Es gibt im vorhandenen ersten Planet **keine** globale Celsius-/Kelvin-
Temperaturvariable. Die tatsächliche normalisierte Wärme/Temperatur-
Höhenabzug-Steuerung ist editierbar; die ausschließlich in den zukünftigen
Folgeplaneten definierten absoluten Kelvin-Werte sind konkret gesperrt.
Keine erfundene Temperatur- oder Wettersimulation. Wetter-/Sturm-/
Licht- und Sandbox-Komfortoptionen gehören E159/E162, sofern die realen
nachgelagerten Regeln vorhanden sind.

## Technische Vorabgrenzen und Ableitungen

- tatsächliches PlanetGrid::checked_field_count inklusive derselben
  Rundungslogik und 100.000-Felder-Grenze (kein vorzeitiger Meshbau);
- Lambert-Projektion 2R + Sicherheitsmarge im vorhandenen signed-i16-
  PatchKey-Raster sowie conservative Editorobergrenze der mittleren
  Referenzfeldfläche 250.000 m²; keine neue globale Physikgrenze;
- echte RegrowthSampler-Kandidatenrastervalidierung schon vor Generierung;
- echte Strata-/Homebase-/Katalog-/WorldProfile-Validatoren, Schichtdicken-
  Quantisierung, endliche Zellzahl/Überlauf, Starterkorridor und Grundmaterial;
- Anzeige tatsächliche Feldzahl, Oberfläche, Umfang, mittlere Feldfläche,
  theoretische Referenzzellzahlen, geschätzter unterer statischer
  Raster-Speicher, DTO-Feldsatzbudget, reales MAX_PATCH_BYTES und
  MAX_SAVE_PAYLOAD, Starterdicke mm, Maximalsäule mm, Materialgewichtssumme.
  Sparse Patches sind nicht im Voraus dicht alloziert; diese Größen
  sind explizite Indikatoren, keine garantierte FPS-/RAM-/Endsave-Prognose.
- Tatsächliche vorhandene CampaignSettings::price_table, E28-
  Preisfunktionen und nominale Fahrzeug-Flächenleistung width * speed
  für alle unabhängigen Breite-/Tempostufen (kein tatsächlicher
  materialabhängiger Schmelzdurchsatz).

## Echte neue Regressionstests (im integrierten Build ausführen)

- e157_standard_catalog_every_source_effective_value_and_intentional_lock
- e157_atomic_world_edits_and_resets_never_touch_official_toml_or_published_profile
- e157_invalid_finite_grid_dependencies_and_unknowns_are_atomic
- e157_frozen_candidate_starts_real_small_volume_and_matches_seed_landmarks

Letzter Test verwendet die echte kleine PlanetGrid/VolumeRound/HomeBase
und stateless Relief-/Volumen-/Klima-Samples statt eines visuellen
Platzhalters, prüft dieselben Landmarken für die eingefrorenen
Quellprofilwerte. Tests neu typgeprüft, nicht als ausgeführt behauptet;
zentral registrieren (balancing.rs: pub mod freeplay) und ausführen.
Tatsächlicher Spielstart unter Freeplay, UI, Speicherplatz-/Save-
Integration, Host-Ticks und E156/E144-Abhängigkeiten bleiben offen.
