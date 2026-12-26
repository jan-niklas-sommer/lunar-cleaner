# UI – Lunex, lokale Bedienung und Abnahme

## Technischer Stand

Bevy ist für E91 Schritt 1 exakt auf **0.20.1** gepinnt (vorher 0.20.0). [Lunex](https://github.com/bytestring-net/bevy_lunex) 0.8.0 ist als Git-Abhängigkeit auf [15fdc857d938a7aba138f07424a98890245e9779](https://github.com/bytestring-net/bevy_lunex/tree/15fdc857d938a7aba138f07424a98890245e9779) gepinnt (IDEDARY; MIT oder Apache-2.0). Das offizielle Manifest dieses Commits verwendet Bevy 0.20. Die optionale Text3D-Erweiterung wird nicht gebraucht. Cargo-Lock enthält weiterhin denselben Lunex-Commit; die Features blieben bei E91 Schritt 1 unverändert. Der erste E33-Integrationsstand auf 0.20.0 bestand Cargo Check; die Patch-Aktualisierung auf 0.20.1 ist separat in E91 dokumentiert.

Die gemeinsame Menüschicht verwendet echte Lunex-Layout-Entitäten (Viewport, Boundary) und deren berechnete Größe für das sichtbare Panel. Die nativen Bevy-Eingabefelder/Buttons und Tab-Fokus werden daran angebunden; das ist bewusst ein hybrider Bildschirm, kein behauptetes natives Lunex-Textfeld. Die Layout-Entitäten selbst fangen keine Klicks ab. Bei kleinen Fenstern ist das Panel scrollbar.

Referenz: [IDEDARY/Bevypunk](https://github.com/IDEDARY/Bevypunk) (Bevy 0.15, nicht als Abhängigkeit übernommen). Gelesen wurden README und öffentlich lizenzierte Rust-Quellen für Zustandsnavigation, Textanimation und Einstellungsgruppen. Vorbild sind klare Typografie, eine deutliche Hervorhebung der aktiven Aktion und trennbare Einstellungsgruppen. Eisplanet verwendet eigene Formen, kalte Eisfarben, warmes Orange und den bereits vorhandenen Fira-Sans-Font. Der Bevypunk-Code ist MIT/Apache-2.0, **seine Assets ausdrücklich nicht**. Keine Bilder, Videos, Musik oder Marken daraus übernommen.

## Bedienung

- Hauptmenü: Solo, Hosten, Beitreten. Fortsetzen nur mit einem validierten lokalen Spielstand; der Fortschritt und Kontostand werden angezeigt. Der Host-Code erscheint nur im Spiel, nicht im Log. Offline-Loopback ohne Tunnel bleibt möglich.
- Shop: Leistungsfaktor relativ zum ausgerüsteten Werkzeug, fehlendes Teamgeld und entsprechende neue Eisfläche aus den Rundenwerten; Kauf und Ausrüsten getrennt. Kauf wartet auf die eigene autoritative Quittung (kein Erfolg aus einer bloßen Änderung des gemeinsamen Bestands). Nicht bestätigte Käufe werden nach Wartezeit ausdrücklich als nicht bestätigt angezeigt.
- Pause: explizite Rückkehr, Speichern mit Überschreibdialog, Einstellungen mit live wirksamen lokalen Werten und Abbrechen, Verlassen mit Warnung im Koop. Einstellungen liegen neben dem lokalen Spielstand in Einstellungen.toml (Dateiname tatsächlich kleingeschrieben: einstellungen.toml), nicht im Koop-Spielstand. Lautstärke-, FOV- und Bewegungsoptionen werden von den Audio-/Kamerasystemen angewendet.
- Karte: M oder Esc und Klick auf Schließen; P markiert ein ausgewähltes Feld oder im Spiel einen direkten Bodentreffer. Host-Raute [H] und Gast-Ring [G] werden mit Oberflächendistanz und Richtung angezeigt. Markierungen laufen nach 20 s aus, nicht gespeichert.
- Einstiegshinweise sind lokal abschaltbar. Aufgetauter Boden zahlt nicht erneut aus; nominelle Werkzeugleistung und tatsächlich neu bearbeitete Fläche pro Sekunde werden getrennt angezeigt.
- Sieg: gemeinsamer Bilanzstand aus Eis, Ledger und Victory. Bilanz über V erneut erreichbar, auch nach Laden einer fertigen Welt. Visualisierte Feier ist getrennt von der Bilanz.

## Abnahme (Soll, nicht behaupteter Durchlauf)

1. 1280×720 und ein Ultrawide-Fenster (z. B. 3440×1440) testen. Hauptmenü, Hostdialog, Eingabefelder, Optionen und Shop vollständig per Tab/Enter, Maus und Esc bedienen. Kein unterer Knopf darf unerreichbar sein; eine Fokusänderung soll einmal akustisch gemeldet werden. Keine Eingabe hinter einem Bestätigungsdialog.
2. Ohne Save keine wirkungslose Fortsetzen-Schaltfläche; beschädigtes Save bleibt bestehen. Einen gültigen V1-Stand lesen und im V2-Format nur ausdrücklich neu speichern. Solo und Host am selben Stand ausprobieren; neuer Einladungscode nur im Spiel.
3. Zwei lokale Instanzen: gleichzeitig denselben Werkzeugkauf auslösen, je einen anderen Gegenstand mit unzureichendem Geld versuchen. Keine Doppelbuchung, tatsächliche Ablehnungsbegründung. Nach Rejoin kein alter Kauf-, Schritt- oder Sieg-Effekt.
4. Eine Markierung hinter dem Horizont setzen, Partner anhand Bogenlänge und Richtung folgen lassen. Ersetzen, nach Ablauf und Trennung prüfen.
5. Mit reduziertem Bewegungsmodus Popups und Kamera testen; Einstellungen nach Neustart prüfen und Partnerwerte unverändert lassen. Sieg mit einem aktiven Gast, Bilanz in beiden Fenstern und nach Laden der fertigen Welt testen.

Eine exemplarische Layoutberechnung und Fokus-Signaldeduplikation kann als Headless-Test laufen. Die vollständige grafische Bedienabnahme ist davon getrennt.

## E75 Design-Fortsetzung

Konkrete drei Bevypunk-Interaktionen, neue Schriften, tatsächliche Lunex-Innenraster- und Fokusgestaltung sowie getrennte technische/visuelle Abnahme: [Stationskonsole](abnahme/E75.md).
