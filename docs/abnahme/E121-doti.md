# E121 – produktiver Controller-Eingabeadapter

**Ausgangsstand 8f1e0ef:** E191 hatte Stickbewegung, Sprung, Fahrzeuglenkung und zwei Fahrzeugtasten, jedoch keine einheitliche Gerätewahl mit Neutralbarriere, keine produktive Controller-Menünavigation, keine vollständige Belegung, keine kontextgeprüfte Umbelegung. Bisherige E181-Nativbelege beweisen den Editor, nicht den physischen Controller.

## Schnittstelle und Grenzen

\`src/input/gamepad.rs\` liest reale Bevy-0.20.1-Gamepadzustände und -Verbindungsnachrichten einmal pro PreUpdate nach InputSystems. Ein gehaltenes Gerät bleibt Besitzer, auch wenn weitere Controller verbunden werden. Wechsel bei Trennung, lokaler Spieler-/Epoch-/Fokus-/Sitz-/Modalwechsel sowie Umbelegung erfordern neutralen Zustand, bevor neue Flanken möglich sind. Radiale Totzone 0..0,45 (Default 0,18), begrenzte Blickempfindlichkeit 0,2..3, analoge Trigger für Höhensteuerung. NaN und inaktive Modi liefern keine wirksamen Eingaben. Ein Menüwechsel hat Vorrang vor anderen Padaktionen im selben Bild, und Alternativtasten erzeugen keine zweite Flanke innerhalb derselben gehaltenen Aktion.

- \`input.rs\`: \`pub mod gamepad;\` und \`app.add_plugins(gamepad::ControllerInputPlugin)\`. Plugin initialisiert genau einen GamepadConfig, ControllerFrame und ControllerCapture. Bevy InputPlugin der Anwendung bleibt alleiniger Besitzer physischer Eingaben.
- In den **vorhandenen** Action-Produzenten einzelne Tastendruckflanken mit \`frame.pressed(ControlAction::...)\` per OR zusammenführen. Dauerzustände mit \`frame.held(...)\`. Bewegungsachsen mit \`frame.choose_move(keyboard)\` (keine zweite Totzone). \`frame.look_axes\` enthält schon die konfigurierbare Empfindlichkeit; dieselbe Zeitintegration wie die bestehende Stick-Kamera benutzen. \`frame.climb\` als Ersatz nur bei neutraler Tastatur-Höhenachse. Die alten direkten Gamepad-Abfragen in Walk/Drive ersetzen, nicht addieren. ControllerFrame ist **kein** zweites Outbox-System.
- \`navigate_native\` nutzt echte modale Bevy InputFocus/TabNavigation + Activate an aktivierten sichtbaren Buttons. Keyboard/Maus hat bei gleichzeitiger Modalbedienung Vorrang. Fokus auf deaktivierten Buttons wird übersprungen. Das Ergebnisfenster nutzt denselben Menüpfad.
- Back/Value/Paste/Scroll: lokale bestehende UI-Handler mit den zugeordneten Flanken erweitern, normaler Eingabefokus und erlaubte MenuAction bleiben verbindlich. \`UiPaste\` dem vorhandenen Paste-Feld zuweisen (kein fingierter Ctrl+V-Key, keine automatische Verbindung). \`frame.map_pan\`/ \`map_zoom\` in den vorhandenen Karten-View, \`MapSelect\` per Mittelpunkt-Raycast der gleichen Karte, \`MapPing\` und weitere Kartenaktionen in die vorhandenen fachlichen Gates einführen.
- \`GamepadConfig\` ist TOML-serialisierbar. Der zentrale Preferences-Besitzer lädt/speichert es beim bereits vorhandenen Einstellungs Apply/Cancel/Restart (keine zweite Datei). \`validate\` prüft Pflichtbelegung, endliche Grenzen und Kontextkonflikte. \`rebind\` / \`apply_controller_proposal\` prüfen Version, alte Slotbelegung, Gerätezuordnung und atomare Kollisionen. E181 verwendet stabile Action-ID (\`ControlAction::id\`), Token (\`PadControl::code\`), Kontextmasken (\`ControlAction::scope\`), ControllerCapture(true) während offener Controller-Capture; nur \`frame.candidate\` als InputCandidate einspeisen. Bei gleichzeitig gedrückten mehreren Buttons keine erfundene Einzelbelegung. Bestätigung durch E181-Editor, Persistenz durch existierende Preferences.
- \`frame.ui_symbol(config,action,keyboard)\` gibt aktuelle Symbole für zuletzt aktives Eingabegerät aus; Controller-Familie soweit echte Vendor-ID verfügbar (PlayStation, Nintendo, Steam Deck mit ABXY, ansonsten generisch). Bei Keyboard-/Mausaktivität wieder Tastaturhinweise. Keine neue Bilderbibliothek und keine Geräteerkennung aus übersetztem Text.

### Standardbelegung (physische Positionen, generische ABXY-Anzeige)

| Kontext | Bewegung / Blick | Aktionen |
|---|---|---|
| Hauptmenü / Report / Shop / Result | D↑↓ Fokus, D←→ Wert | A aktivieren, B zurück, X Einfügen, LB/RB blättern |
| Zu Fuß | LS / RS, LS drücken Sprint | A Sprung/Jetpack, RT Werkzeug, X Interaktion, D← Werkbank, LB/RB Werkzeuge, Menu Pause, D↑ Karte, D→ Shop, D↓ Ping, View Helfer |
| Bauen | LS / RS | A bestätigen, B abbrechen, Menu Pause |
| Geländewagen | LS / RS | X Ein/Aussteigen, RS drücken Kamera |
| Unimog / Hovercraft | LS / RS | A Auftaugerät, X Ein/Aussteigen, RS drücken Kamera |
| Cessna | LS / RS | RT/LT Höhe, X Ein/Aussteigen, RS drücken Kamera |
| Raumschiff | LS / RS | RT/LT Höhe, A Auftaugerät, Y Flug-/Schwebemodus, X Ein/Aussteigen, RS drücken Kamera |
| Karte | LS schwenken, RT/LT Zoom | A Mittelpunkt wählen, X Ping, Y Vorkommensmodus, View Homebase, D←→ Restfeld, B zurück |

## Echte CPU-Nachweise

Vollständiges Spiel + Tests mit temporärem Crate-Root, allen tatsächlichen Originalmodulen und dem neuen Adapter gegen die vorhandenen lokalen Rust-/Bevy-Bibliotheken typgeprüft. Kein gemeinsam laufender Cargo- oder GPU-Build. Separater kleiner CPU-Testharness bindet **denselben echten Adapter**, dieselben Bevy-Bibliotheken, E181-Modell und einen isolierten Fixture-Spielzustand (kein echter Spielverlauf). MSVC-Link mit vorhandener Windows-Importbibliothek. Ergebnis final **4/4 Tests / 0 Fehler**:

- \`scoped_bindings_and_atomic_swap_reject_conflicts_and_stale_revisions\` (radial, ungültige Werte, atomare kontextabhängige Belegung, repräsentativer TOML-Roundtrip)
- \`capture_and_confirmed_proposal_are_single_atomic_gui_transactions\`
- \`every_vehicle_context_and_neutral_barriers_are_exact\`
- \`native_gamepad_input_events_own_one_device_and_navigate_real_focus\`: tatsächliche Bevy GamepadConnectionEvent und RawGamepadEvent durch den Bevy InputPlugin, echte zwei Gamepad-Entities, gehaltene Flanke, Trennung, Wechsel auf gehaltenes zweites Gerät, Neutralisierung, Stickachse, deaktivierte native Taste übersprungen, nativer Focus und Activate genau einmal. Keine simulierten Keyboard-Events.

Reproduktion im zentral angebundenen Spiel: \`cargo test --locked --offline --bin eisplanet input::gamepad::tests::\`.

## Zweite Lieferwelle (4a0c533 + Adapter)

**Produktive Einbindung im Spielpfad** in \`src/input.rs\`, \`src/player/controller.rs\`, \`src/tools/use_tool.rs\`, \`src/vehicles/drive.rs\`, \`src/fly_camera.rs\`:

- ControllerInputPlugin im vorhandenen InputPlugin registriert; alte direkte Primary-Pad-Abfragen in Walk/Drive entfernt. Die Kompatibilitätstotzone delegiert an dieselbe radiale Funktion. ControllerFrame-Auswertung bleibt optional in isolierten vorhandenen Fachtests, die keinen physischen Input registrieren.
- Walk/Jetpack/Jump: reale ActionKind::Walk, Jump und JetpackHeld aus dem **ursprünglichen** Producer. Gemeinsame Hold-Flanke gegen zwei gleichzeitige Eingaben. Tastaturbewegung hat Vorrang, Mouse-Look wie bisher; Right-Stick-Winkel pro Sekunde, einmalige Empfindlichkeit.
- Werkzeug (fiktive Spiel-Wärmeinteraktion): derselbe bestehende lokale Producer und exakt die ursprüngliche Kameraquelle; eine UseTool-Action, auch wenn Maus und Pad gleichzeitig halten. Bestehende kurze Pulse bleiben erhalten. Geräte-/Fokus-/Epoch-/Modalwechsel beendet alten Controller-Einsatz sofort, solange keine gültige Mausaktion trägt.
- Fahrzeuge: bestehender Ein-/Aussteigen-, WorkToggle-/FlightToggle-, DriveIntent-, Kamera- und Cockpitpfad; keine zweite Fahr-Outbox. Analoge Höhe bei neutraler Tastatur. Persistente gewünschte Work-/Fly-Umschalter bleiben wie vorher; ein Gerätewechsel erzeugt keinen weiteren Umschaltimpuls. ControllerFrame übergibt zusätzlich Snapshot-Epoch, lokalen Spieler, genaue VehicleId und Fahrzeugkontext. Die tatsächlichen Producer prüfen diese unmittelbar erneut, weil zwischen PreUpdate und Update ein Host-Tick Sitz/Snapshot ändern kann.
- Bestehende chase-/cockpit-Kamera verwendet denselben Winkel-/Pitch-/Yaw-Pfad mit mausbasiertem Vorrang; beim Entwicklungs-F9-Freiflug LS/RS, Trigger Höhe, LB/RB Geschwindigkeit. Der Dev-Modus bleibt ausschließlich über die bestehende F9-Taste zugänglich, erzeugt aus Pad-Freiflug keine Gameplay-/Hostaktionen. Keine Spielregeln verändert.

**Neue CPU-Regressionen am echten fachlichen Producer** (vollständiges Spiel+Tests via Rust-Metadata-Check erfolgreich, keine neue zentrale Testbinary in diesem Worktree gelinkt):

1. \`e121_real_walk_producer_queues_one_jump_and_neutralizes_device_swap\`.
2. \`e121_real_heat_producer_releases_on_disconnect_and_does_not_duplicate\`.
3. \`e121_actual_vehicle_intents_and_stale_seat_reject_duplicate_controls\` (alle fünf echten Fahrzeugtypen, neuer gleichartiger Sitz nach Frame).
4. \`e121_existing_interaction_producer_combines_controller_and_keyboard_once\`.
5. \`e121_existing_chase_camera_accepts_real_right_stick_and_camera_toggle\`.
6. \`e121_existing_development_camera_uses_real_pad_without_host_intents\`.

Alle nutzen echte RawGamepadEvent-/ConnectionEvent-Eingabe und InputPlugin; die fachlichen Producer und \`begin_tick\` nummerieren die echten Actions in der vorhandenen Guest-ToHost-Queue. Die Tests verändern nur Fixture-Spielzustand. Zentral ausführen: \`cargo test --locked --offline --bin eisplanet e121_\`. Adapter-Beweis aus erster Welle 4/4 tatsächlich gelaufen; neue Produzententests müssen im zusammengeführten Build noch tatsächlich laufen.

**Noch offene Abnahme:** vollständige produktive Anbindung der übrigen, separat reservierten Menü/Shop/Map/Build/Paste/Prefs-/Symbolaufrufstellen; 1280×800 Runde ohne Maus inkl. Einladung/Paste, Bauen, Shop, Kamera und allen realen Fahrzeugmodi, Trennen/Reconnect und Einstellungen nach Neustart nativ prüfen. Physischer Controller und Steam Deck Hardwaretest sind nicht vorhanden; separat offen lassen. Kein Ticketabschluss allein aufgrund der CPU-/Typprüfungen.


## Dritte Lieferwelle (0154d3d + Adapter und reale Producer)

Preferences.gamepad bleibt die kompatible bestehende Ein-/Aus-Option; das neue
Feld Preferences.controller: GamepadConfig wird in derselben vorhandenen
einstellungen.toml mitgeschrieben. Das bestätigte Laden und Speichern normalisiert
endliche Totzone/Blickempfindlichkeit und validiert die gesamte kontextabhängige
Tastenbelegung. Ungültig gespeicherte Mappings werden mit Warnung durch gültige
Defaults ersetzt, gültige Empfindlichkeitswerte bleiben erhalten. Die UI-Einstellungen
(Controller-Totzone, Controller-Blickempfindlichkeit, deutsch/englisch) ändern
nur die vorhandene Settings-Draft. Das Sampling übernimmt einen bestätigten
Preferences-Stand vor der nächsten echten Eingabe; jeder Mappingwechsel durchläuft
erneut dieselbe Neutralbarriere. Kein zweiter Speicherpfad. Die typisierte atomare
rebind-/E181-Proposal-Schnittstelle ist an diese Konfiguration angeschlossen;
eine eigene produktive Capture-/Konfliktansicht für beliebige Umbelegungen ist
in diesem Paket nicht implementiert (vorhandene E181-Studioansicht allein ist
kein Nachweis der nativen Menünutzung).

- **Shop:** B/Pad OpenShop, Back nur im Shop-Kontext, native Bevy-Fokus-/Activate-Route
  auf exakt denselben ShopButton und vorhandenen Kaufobserver. D-Pad links/rechts
  wechselt Reiter über den bestehenden nativen Activate-Observer; LB/RB blättert,
  D-Pad hoch/runter navigiert. Bei gleichzeitigem Tab-/Wert-/Seitenwechsel keine
  Aktivierung eines möglicherweise alten Kaufbuttons. Keine alternative Transaktion,
  kein geänderter Kaufpreis, keine zweite Outbox. Native Schließen- und blättern-
  Hinweise passen sich dem Gerät und den gespeicherten Tasten an. Zu Fuß LB/RB
  an die vorhandene SelectTool-Reihenfolge (Mausrad/Tasten priorisiert).
- **Karte:** OpenMap/Back, LS-Drehung und analoge Zoomtrigger, Perspektiv-Mittelpunkts-
  Auswahl mit derselben Einheitssphären-Schnittfunktion, nur bei Controller ein
  sichtbares nicht klickfangendes Zielmark. Homebase-Sprung auf deren vorhandenen
  Anker, Materialmodus mit derselben Scanner-Stufenprüfung, Restfelder-Gate
  aus E18, gewählte Karte-Markierung über den vorhandenen Ping-Producer nach
  Kartenschwenk/-Auswahl. Keine neue Ping-Authority oder Netzlogik.
- **Weitere bestehende Producer:** Werkbank nur am ursprünglichen Nähe-/Boden-/
  Sitz-Gate; Helferzuweisung an den bestehenden H-Shortcut (Umschalt-
  Rückruf per Tastatur oder Shop weiterhin wie vorher); Bau-Bestätigung/-Abbruch
  über die reale Vorschau, Preis-/Positions-/Hostprüfung und ActionKind::Place.
  Controller-Gesten werden an den aktuellen lokalen Spieler/snapshot epoch
  gebunden. Der bestätigte Zustand des jeweiligen Spielmodus entscheidet.
- **HUD:** Kontextbezogene sichtbare Tastenhinweise und Hersteller-/Belegungszeichen
  passen sich dem zuletzt aktiven Eingabegerät an, inklusive vorhandener
  Werkbank-, Einstieg-, Fahrzeug-, Bau- und Jetpack-Hinweise. Bestehende
  dynamische Werte, Status und Kaufidentitäten bleiben unverändert.

### CPU-Regressionsnachweise

Der vollständige tatsächliche Spielcode einschließlich aller Tests wurde direkt
per Rust-Metadaten gegen die vorhandenen Bevy-Bibliotheken erfolgreich geprüft;
kein konkurrierender Cargo-/GPU-Build. Neu typgeprüft:

- e121_controller_prefs_legacy_default_draft_cancel_commit_and_restart_roundtrip
- e121_controller_settings_modify_only_the_draft_and_saturate_at_valid_limits
- e121_confirmed_preference_update_respects_held_neutral_barrier_and_glyphs
- e121_shop_real_native_controller_activation_preserves_purchase_identity
  (echte Bevy-Controllerflanke, echte Katalogzeile, ShopButton-Observer,
  nummerierte Guest-Kaufanfrage und ausstehende Bestätigung)
- e121_map_real_controller_opens_pans_zooms_selects_and_closes
- e121_map_ping_uses_the_existing_same_selected_field_producer_once
- e121_hud_actual_active_device_hints_follow_rebound_buttons_and_disconnect

Diese Regressionen sind im zusammengeführten Spielbuild tatsächlich auszuführen;
die ursprünglichen vier isolierten CPU-Adaptertests waren bereits gelaufen (4/4).
Kein neuer vollständiger Testlauf in diesem Worktree. Die native 1280x800-Runde mit
Menu/Paste, Bauen, Shop, Map, allen Fahrzeugen, Trennen/Reconnect und Neustart ist
weiterhin echter Nachweis der Gesamtfunktion; Steam Deck physisch separat. E128-
UI-Agent integriert die Menu/Pause-/Paste-/Wertpfade in src/ui/session.rs, nicht
in diesem Dateipaket. Kein Ticketabschluss auf Basis bloßer Typprüfung.


## Vierte Lieferwelle (a7aa4ee): produktive native Umbelegung

Die in der dritten Welle noch offene beliebige Umbelegung hat nun eine eigene
Ansicht im **selben** vorhandenen Cozy-Feldbuch unter Einstellungen →
Controllerbelegung. Alle 38 echten Controlleraktionen mit Primär-/Alternativslot,
Entfernen einer nicht letzten Taste, Defaults, abbrechbarer Aufnahme, DE/EN-
Beschriftung und nativen Tab-/Controller-Fokus sind vorhanden. Übersicht und
Aufnahme/Bestätigung verwenden denselben SettingsBook/Rand/ScrollArea; Back
bleibt im festen Fuß erreichbar. Der Adapter liefert genau einen frischen
physischen Button erst nach neutraler Barriere, auch nach Besitzerwechsel oder
Replug. Während Aufnahme entstehen keine normalen Menü-/Spielaktionen;
Back/Activate selbst sind frei belegbar. Auf der Bestätigungsseite muss der
Button erneut losgelassen werden, bevor die bisherige Belegung weiter navigiert.

**Tatsächlicher E181-Anschluss:** Die vorhandene BindingEditor-Transaktion erhält
die echten E121-Aktions-IDs, Kontextmasken, Defaults, aktuelle Zuordnung und
Revision. Die Aufnahme zeigt Konflikte mit Aktion und Slot; atomarer Tausch nur,
wenn sowohl E181 als auch E121 den vollständigen Vorschlag prüfen. Mehrfachkonflikt,
fehlende Pflichtbelegung oder veralteter Vorschlag kann nie übernommen werden.
Anpassung an den Controller-Hersteller bleibt lokale Präsentation, keine
Zuordnungsidentität.

**Persistenz:** Der Mapping-Entwurf wird erst mit dem erfolgreichen vorhandenen
Settings-Apply zur aktiven Preferences.controller-Konfiguration. Andere bereits
etablierte Einstellungs-Vorschauen (einschließlich Totzone/Empfindlichkeit) bleiben
live und werden bei Settings-Abbruch aus der bisherigen Kopie vollständig
wiederhergestellt. Das präzisiert die frühere Beschreibung der allgemeinen
Settings-Draft: nur die neu bestätigten Tastenbelegungen sind bis Apply wirklich
nicht aktiv. Bei Speicherversagen bleibt der bisherige aktive Mappingstand
erhalten. Keine neue Konfigurationsdatei. Beim Ausschalten des Controllers
innerhalb von Settings bleibt dessen Navigation bis zum Verlassen des Dialogs
erreichbar, damit niemand vor Apply/Cancel gestrandet ist.

**Ergänzte echte CPU-Regressionen (vollständiges Spiel und Tests typgeprüft,
zentral ausführen):**
- e121_native_e181_model_offers_actual_atomic_swap_and_rejects_multi_context_conflict
- e121_native_rebinding_capture_replug_conflict_swap_cancel_and_profile_reload:
  tatsächliche native Menü-Aktivierung mit physischem Bevy-Ereignis, alter Button
  gehalten, zweiter verbundener gehaltene Button, Besitzerverlust/Neuarmierung,
  Konfliktanzeige und atomarer Swap, nicht möglicher Mehrfachkonflikt, alternative
  Taste, Entfernung, Cancel und realer isolierter atomarer Speicher-/Reload-Pfad
  (kein Zugriff auf das Nutzerprofil). DE und EN.
- e121_toggle_off_in_settings_keeps_controller_cancel_reachable.

Neue Tests im integrierten Build ausführen. Die vollständige native Runde ohne
Maus sowie echte physische Hardware-/Steam-Deck-Abnahme bleiben noch geforderte
Gates. Keine bloßen Typprüfungen als tatsächliche native Abnahme ausgeben.
