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

**Noch offene Abnahme:** Diese isolierte Eingabeschicht enthält keine zweite Spiellogik; produktive Registrierung der fachlichen Aufrufstellen, Editier-/Prefs-Verknüpfung und Symbolanzeige liegen beim Hauptagenten. Vollständige 1280×800 Runde ohne Maus inkl. Einladung/Paste, Bauen, Shop, Kamera und allen realen Fahrzeugmodi, Trennen/Reconnect und Einstellungen nach Neustart nativ prüfen. Physischer Controller und Steam Deck Hardwaretest sind nicht vorhanden; separat offen lassen, keine Hardwarezertifizierung aus Bevy-Eventtests ableiten. Kein Ticketabschluss allein aufgrund dieser CPU-Tests.
