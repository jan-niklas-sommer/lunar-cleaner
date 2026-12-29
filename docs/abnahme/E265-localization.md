# E265 - tatsaechliche DE/EN-Praesentation: Feldbuch und HUD

**Source-Slice:** kein lokaler Build, Test, GPU- oder Save-Lauf. Die eigentliche
native Auswahlbindung und die gruppierte Sicht-/Eingabeabnahme bleiben getrennt.

- Bestehendes E170 `locale::Language` bleibt die typisierte Sprache; German ist
  Default, `other`, `code` und `from_code` verwenden exakt DE/EN. Das alte
  `Preferences`/Voxel-UI und das Portfolio bleiben unveraendert. Die 14 originalen
  `catalog.<id>`-Eintraege aus `tools/studio/locale/catalog.toml` werden einmal
  gelesen, English-Namen per echtem stabilen ID nachgeschlagen, kein pro Frame
  erneutes TOML-Parsing oder geratenes Text-Replacement. Der deutsche kanonische
  Owner-Name und der Fallback fuer unbekannte IDs bleiben erhalten. `plain_decimal`
  behaelt die bisherige HUD-Ziffernform ohne Tausendertrennzeichen, nur Punkt/Komma.
- Das eine bereits vorhandene Lunex-Feldbuch verwendet optionales
  `cozy_menu::ForestBookLanguage(pub locale::Language)` aus der tatsaechlichen
  nativen Auswahl. Es lokalisiert bestehende statische Seiten, Navigation, Host/
  Join-Hinweise, Validierungen, reduzierte Bewegung, Grafik, Lautstaerke, Journal,
  Werkbank- und Stations-/Research-Aktionsverben. Die Einstellungen zeigen die
  Sprachwahl nur wenn dieser wirkliche Resource-Owner bereitgestellt ist; dieselbe
  `Activate`-/Tab-/Controller-Action sendet `ForestBookIntent::SetLanguage`.
  Kein lokaler optimistischer Wechsel: nur der echte Consumer aendert den Resource.
  Ein Sprachwechsel baut die bestehende Seite einmal neu und behaelt verfuegbare
  Action-Fokusidentitaet, ohne Daten oder Kauf-/Join-/Save-/Stations-IDs zu aendern.
  Ohne Auswahl bleibt die deutsche alte Geometrie inklusive vier Einstellungszeilen.
  Mit aktivem Sprachsetting passen fuenf Zeilen in dieselbe sichere Papierflaeche.
- `global_cozy_hud::snapshot_with_language(v, lang)` und
  `snapshot_with_homebase_language(v, home, lang)` formatieren dieselben
  bestaetigten m2/Geld/Frost/Story/Equipment-Daten (inklusive exaktem Story-Ende,
  Scan, Basisdistanz) ohne neue Autoritaet. Historische Snapshot-Funktionen bleiben
  deutsche Wrapper. Keine erfundene Gastdaten, Ziel-/Mengen-/Preisaenderung oder
  automatische Uebersetzung undurchsichtiger Owner-Fehler, privater Codes oder
  Dateipfade.
- Standalone `studio_cozy_menu`, `forest_global_cozy_hud_cpu` und der zentrale
  native `forest_planet_global_play` importieren dasselbe `studio/locale.rs` als
  `crate::locale`; kein zweites Sprachenmodell/zweites Menue.

## Anschluss / noch offene technische Belege

1. Der bestehende native Fieldbook-Intent-Owner liefert denselben typisierten
   Resource und akzeptiert `SetLanguage` ausschliesslich im wirklichen Options-
   Kontext. Optionaler lokaler Sprachwert aus der bestehenden privaten Preferences-
   Datei: keine neue konkurrierende Einstellungsdatei, kein Auslesen/Schreiben
   archivierter Spielstaende oder blindes Ueberschreiben fremder TOML-Felder.
   Source allein behauptet noch keine Speicherung.
2. Dieselbe Auswahl an nativen HUD-Adapter und vorhandenes `GlobalMapUi::set_language`
   uebergeben; bereits lokalisierte EN-Karte nicht kopieren. Native Owner-Strings
   (dynamische Angebote, Preise, Journale, Wetter/Status, Industry-/Station-
   Detailmeldungen, Fahrzeuge) am jeweiligen typisierten Erzeuger lokalisieren;
   GUI erhaelt keine Volltext-Substitution. Werkbank-Anzeige verwendet echte
   Equipment-ID plus kanonischen Owner-Namen; Verfuegbarkeits-/Preis-Strings und
   private Eingabe bleiben in der Verantwortung des vorhandenen Adapters.
3. Unausgefuehrte Source-Regressionspruefungen: 14 echte Katalogschluessel und
   Decimal-/DE-Default, vorhandene Action-Verben in beiden Sprachen, echtes HUD-
   Readout English und Deutsch auf identischem Frost/Wallet, keine Icon-/Reticle-
   Aenderung. Zwei-PC/echte UI-Belege: Neustart/Sprachpersistenz, Umschalten im
   Optionsmenue samt Maus/Tastatur/Controller, 720p/Ultrawide/klein ohne abgeschnittene
   Texte, Fokus/Back/disabled unveraendert, Karte/Gastdaten und dynamische Owner-
   Texte in beiden Sprachen. Keine neue visuelle oder technische Abnahme behauptet.
