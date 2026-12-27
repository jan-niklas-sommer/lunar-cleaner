# E158 – Freeplay-Weltfeldbuch und tatsächliche Planetenvorschau

**Lieferung**: eigenes Modul in `src/menu/freeplay_world.rs`. Es ist ein
nativer Bevy/Lunex-Feldbuch-Editor, kein zusätzliches Spiel, kein zweiter
Generator und keine Änderung an `assets/balancing.toml`.

## Bedienung

- Papier, Tintenfarbe, Mint, Apricot und die vorhandenen originalen Cozy-
  Feldbuch-/Button-Assets. Gemeinsame `ShellPanel`- und
  `ResponsiveGroup`-Geometrie der aktuellen Lunex-Schicht, feste
  Kopf-/Aktionsleiste, eine echte scrollbare Inhaltsfläche und eigene modale
  native Tab-Gruppe. Kein neues Font-/Asset-Paket.
- Alle E157-Katalogeinträge bleiben über Kategorien, Suche (beide Sprachen
  und kanonische Schema-IDs), Seitenwahl und Detailfeld zugänglich. Für
  wesentliche Planeten-, Klima-, Wasser-, Schwerkraft- und Eisparameter
  gibt es klare DE-/EN-Bezeichnungen. Technische Pfade und Einheiten bleiben
  exakt, auch bei Locked/Unavailable.
- Nativer Bevy-Slider (lineare oder bei sehr großem positiven Wertebereich
  logarithmische Eingabe), zusätzlich genaue Zahleneingabe; Punkt oder
  Dezimalkomma, volle unsigned-64-Bit-Seed-Genauigkeit ohne Umweg über Float.
  Toggle-Button für Bool, konkrete Sperrbegründung für Locked. Die Slider
  ändern nur das editierte Textfeld; niemals direkt Spielparameter.
- "Wert vormerken", dann gemeinsam "Änderungen übernehmen": mehrere
  abhängige Werte können in einer validierten Transaktion gesetzt werden.
  Einzelnes Material-/Habitatgewicht wird über E157 verhältnismäßig
  normalisiert; mehrere explizite Gewichte einer Gruppe müssen sich zu 1
  ergänzen. Typfehler/NaN/Grenzverletzung und relationale Fehler ändern den
  letzten gültigen Entwurf nicht. Rücksetzen je Feld, Kategorie, gesamtes
  Profil; vorgemerkte Werte können verworfen werden.
- Ein vorhandener Weltstand wird ausschließlich schreibgeschützt gezeigt.
  Seed, Geometrie, Schichten bleiben auch nach Auswahl desselben Werts
  unveränderbar; kein Create-Button oder Edit-Adapter im lesenden Modus.
- Kontroller benutzt die vorhandenen echten E121-Aktionen/TabNavigation
  und nativen Activate-/ValueChange-/SetSliderValue-Ereignisse. Fokus,
  Slider +/- per D-Pad-Wertaktion, Scrollen/Page und Back/Paste sind
  an den modalen Editor gebunden. Keine künstlichen Tastaturereignisse,
  keine eigene Host-Aktion. Numerische exakte Eingabe über Native TextInput;
  der Gamepad-Nutzer kann Werte auch mittels Regler bewegen. Seed bleibt
  exaktes Textfeld (kein Float-Regler).

## Generator und Messwerte

`generate_preview` baut das **wirklich gerundete endgültige PlanetGrid**
(100.000-Felder-Grenze bereits E157), denn `HomeBase` bestimmt seinen
kanonischen Startanker anhand des tatsächlichen Grids. Das Raster wird
nicht verkleinert und dadurch auch nicht die Weltkarte erfunden. Reduziert
wird nur die Abtastauflösung: 128×64 Richtungen; diese werden mit
`VolumeRound::new`, `sample_full`, bestehendem Relief-/Biom-/Schicht-
Generator und tatsächlich quantisierten Baseline-Referenzzellen abgefragt.
Die farbige Karte zeigt Biom und **potenzielles Wasser nach Auftauen**
(über echtes `coast::water_sample` mit freigelegter Säule und geschütztem
Starterkorridor), separat tatsächliche initiale Eisdicke. Der orange
Stationsmarker ist die echte `HomeBase::preview`-Richtung. Es wird keine
falsche aktuelle Wasserfläche über ungeschmolzenem Eis behauptet.
Temperatur ist der vorhandene normierte Wärme-/Höhen-/Klimapfad,
nicht erfundene globale Kelvin-Temperatur.

Ein einzelner Hintergrund-Worker arbeitet begrenzt, mit monotonen
Anforderungstoken. Veraltete Anfragen stoppen vor/nach Grid und pro
Zeile; Ergebnisse älterer Revisionen werden auch dann verworfen, wenn der
Worker den Abbruch nicht rechtzeitig bemerkt. Ein neuer Worker startet
erst, wenn der vorige beendet ist. Preview-ID und Draft-Revision werden
vor Create abgesichert; eine noch ungültige oder ungelöste Vormerkung
erzeugt keine Welt. Zwei wiederverwendete Bildhandles, keine Bildasset-
Akkumulation. Vor Start tatsächliche Feldzahl, Fläche, mittlere Feldgröße,
theoretische Referenzzellen, geschätzte Rasteruntergrenze und konkrete
E157-Größen- und Speicherwarnungen. Keine Behauptung, alle Referenzzellen
seien gleichzeitig im Speicher.

## Integration durch Hauptagent

1. `pub mod freeplay_world;` in `src/menu.rs` und
   `freeplay_world::FreeplayWorldPlugin` in den bestehenden MenuPlugin-
   Satz. E157 braucht zuvor `pub mod freeplay;` in balancing.rs.
2. Startseite -> Freeplay/Sandbox-Auswahl -> bestehendes InputMode::Menu,
   `FreeplayEditor::open(WorldSeed, EditorIntent::{SoloFreeplay,
   HostFreeplay,SoloSandbox,HostSandbox})` (Result bei echter ungültiger
   Konfiguration anzeigen). Über `is_open()` bestehende Session-Mainmenu-
   Buttons, Escape/Back und Controller-Folgeaktionen während des Modals
   unterdrücken, ebenso den alten Fokus-Reset; kein doppeltes Activate.
   Native TabGroup::modal hält den Fokus im Feldbuch.
3. `take_outcome()` liefert einmalig `Cancelled` oder
   `Create { intent, profile: FrozenFreeplayProfile }`. Nur der
   tatsächliche Hauptagent-Adapter legt Welt/Mode/Save/Host anhand
   genau dieser eingefrorenen Werte an. E156s permanente Nichtkampagnen-
   Sperre bleibt auch für identische Standardwerte Pflicht. Keine
   Campaign-TOML-Umleitung oder unbestätigte Änderung eines laufenden
   Hoststands.
4. Zum Lesen eines vorhandenen validierten Weltprofils
   `open_existing(&Balancing, &WorldProfile, Option<&FrozenCampaignProfile>,
   EditorIntent)` oder `open_frozen(&FrozenFreeplayProfile, intent)`.
   Keiner dieser Adapter erteilt Rechte zum Umschreiben von Weltregeln.
   E159/E161 sind getrennte Host-/Admin-Admission.

## CPU-Nachweise

Tatsächliche Regressionen im Modul:
- `e158_real_preview_matches_created_world_landmarks_and_samples`:
  derselbe echte VolumeRound-Generator, exakt derselbe Stationsanker und
  alle reduzierten Stichproben, beide Karten-Pixelpuffer;
- `e158_stale_generation_cancels_and_cannot_create_unseen_draft`: Abbruch
  zwischen echten Generatorzeilen, veraltete Vorschau kann nicht erstellen;
- `e158_exact_local_input_search_and_readonly_boundary`: DE- und EN-Zahl,
  u64-Seed ohne Verlust, ungültige Eingabe, Suchbegriff, unveränderbare Welt;
- `e158_published_candidate_is_typed_atomic_and_does_not_mutate_source`:
  ungültiger Entwurf, unveränderte Revision, echte neue Kandidatenwerte,
  einmaliges typisiertes Ergebnis;
- `e158_native_widgets_accept_real_events_and_both_languages`: echte
  native Widgetentitäten und ValueChange-/Activate-Observer,
  DE-Eingabe und EN-Text, Create bei veralteter Vorschau deaktiviert.

Metadatenprüfung verwendet die tatsächlich gepinnten Bevy-Spieltypen;
zentraler Testlauf mit den übrigen parallel entwickelten Modulen und
visuelle Abnahme bei 720p / Ultrawide / UI-Skalierung und echtem Gamepad
bleiben beim Hauptagenten. Bis zur produktiven Weltmodus-Integration
und diesen Nachweisen Ticket offen. Kein nativer GPU-Lauf in diesem
isolierten Paket und keine Prüfung an realer Hardware behauptet.
