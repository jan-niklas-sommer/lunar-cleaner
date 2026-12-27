# Glütchens Feldbuch: Menüs

**Einsetzbares Darstellungspaket, keine zweite Session.** Start, Einladung, Einstellungen, Funkstation, Pause, Feldnotizen, Werkbank und Rückkehr zur Lichtung. Das Blatt liegt links über der echten Studio-Lichtung. Die rechte Seite bleibt bewusst frei; der Spieler soll den Ort sehen.

## Bedienung

Maus oder Tab/Enter; Escape blättert zurück und stellt den Tastaturfokus auf der zuvor gewählten Lasche her. Im Feld öffnet Escape die Pause. Der doppelte Tintenrand für Fokus und die innere rote Unterstreichung für fehlerhafte Eingaben können gleichzeitig sichtbar sein. Nicht ausführbare Aktionen werden getrennt schraffiert und aus der Tab-Reihenfolge genommen. Formularwerte bleiben beim Zurückblättern erhalten. Die `BookViewport`-Größe ist für Offscreen-Proben, im normalen Betrieb folgt das Buch der Fenstergröße. Der Maßstab ist lokal an das Buch gebunden: Es schreibt weder den globalen `UiScale` noch eine Spieleinstellung um.

Der Vergleich vor diesem Artpass liegt unter `docs/abnahme/E33-native/E33-Menue-Ueberblick.jpg`. Das abgenommene Feldbuch ist keine neue Interpretation: Alle 13 Grafikmaster und entsprechenden Raster der Probe wurden unverändert übernommen. Neu sind vier aus editierbaren Pfaden gezeichnete Vignetten: Funkhütte und Mast, Zeltplatz, Austrieb am Eisrand und das gefaltete Werkblatt. Sie tragen die einzelnen Seiten, ohne dass dekorative Papierschnipsel die Lesbarkeit dominieren. Beschriftungen sind echter Text in Fira Sans (Projektfonts), keine gebackenen Texte. Das Glütchen-Motiv stammt aus `assets/ui/svg/heater/erklaeren.svg`; bestehende Lizenzhinweise der Familie gelten fort. Kein externes Bildmaterial.

## Datenvertrag und Abgrenzung

`src/studio/cozy_menu/mod.rs` wird im Beispiel per `#[path]` eingebunden. Für die spätere Produktanbindung ist genau ein `FieldbookCamera`-Marker am geeigneten UI-Kameraziel vorgesehen. `FieldbookPlugin` erstellt keine Kamera und berührt keine Welt-, Terrain- oder Netzwerkressource. Dependency: bestehender Lunex-Pin und Bevy 0.20.1, keine Änderung an Cargo.

* `BookData`: lesendes Modell der realen Core-Seite, mit Portvorschlag, Validator für Adresse/Code und Katalogeinträgen. Die ID ist maschinenlesbar, die Texte inklusive Preis und Kaufbarkeit übergibt der Host; der Skin berechnet weder Geld noch Fortschritt. Der Menübau führt bei fehlendem Validator keinen Join aus. Eine gültige lokale Formularprüfung behauptet keine erfolgreich hergestellte Verbindung.
* `FieldIntent`: `StartSolo`, `Host`, `Join`, `Resume`, `Purchase` und `ReducedMotion`. Die Core-Schicht bleibt verantwortlich für Session, Spielzustände, Transport, authentische Kaufentscheidung, Preferences und Modalpriorität. Ein aktives Widget führt noch keine Transaktion aus. `FieldState::present` zeigt das vom Core angenommene Ergebnis; Fehler dürfen nicht in einen vorgetäuschten Erfolg übersetzt werden. Den Original-Validator durchreichen (mit der vorhandenen Normalisierung); das isolierte Beispiel akzeptiert zu Demonstrationszwecken nur lokale Adressen. Keine echten Verbindungsdaten in Prüfaufnahmen.
* Die Werkbank zeigt einen **Ausschnitt** des Katalogs, keinen zweiten Shop. Im Beispiel stammen drei Preise direkt aus `assets/balancing.toml`. Es ist kein Host-Ledger verbunden, daher bleibt der Kauf korrekterweise inaktiv. Die drei Portraits kommen vom gemeinsamen Cozy-Icon-Pack (`studio/cozy/icons/equipment/raster/{id}-96.png`), nicht aus einer zweiten Kopie im Menüpaket.
* Das Beispiel verwendet die vorhandenen E169/E235-Himmel, Pflanzen-GLBs und den Scout nur lesend. Der Schalter „Himmel“ gehört zur Studiovorschau, ist kein neues Produktionspreference. „Ruhige Bewegung“ stoppt den Zieraufkleber und geht als dynamische Eingabe an die vorhandene Darstellung. Keine neue Uhr und keine parallele Lichtsteuerung im Spiel.

## Reproduktion

```powershell
cargo test --locked --offline --example studio_cozy_menu -- book::tests::
cargo run --locked --offline --example studio_cozy_menu
# GPU-Nachweis: neuer, absoluter Zielordner:
cargo run --locked --offline --example studio_cozy_menu -- --proof C:\Temp\feldbuch-abnahme-neu
```

Assets: `assets/studio/cozy/menus/source/*.svg` lassen sich einzeln bearbeiten. `python assets/studio/cozy/menus/source/build.py` rastert sie mit dem bereits genutzten Autorenwerkzeug `resvg_py`; optionale Konstruktionsvorlagen nur mit bewusstem `--rebuild-masters` überschreiben. 17 PNGs, zusammen 161.605 Bytes, keine Runtime-Rasterisierung. Lesbarkeitswerte der übernommenen Hauptfarben: Tinte `#173D42` auf `#FFF1CF` 10,51:1; auf apricotfarbener Hauptlasche 6,45:1. Menschliche Lesbarkeit am echten Bild mitprüfen. Den tatsächlichen Lauf und seine Grenzen dokumentiert `ABNAHME.md`.
