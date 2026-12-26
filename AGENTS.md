# Arbeitsweise für Eisplanet

**Maximales Entwicklungstempo ist bis kurz vor Feature Complete oberste Priorität.** Baut den kürzesten spielbaren Weg durch das angefragte Feature. Bleibt bei einer reinen Designaufgabe in den Dokumenten.

## Orientierung

- [Game-Design-Spec](GAME_DESIGN.md) für Spielregeln, Geld und Fortschritt.
- [Ausrüstung](docs/ausruestung.md) für die Leistungskurve, Werkzeuge, Fahrzeuge und Versorgung.
- [Koop-Plan](docs/koop-test.md) für die erste gemeinsame Runde und die spätere Abnahme.
- [Ticketplan](tickets/README.md) für parallele Aufträge. Bei Ticketarbeit mit `python tools/tickets.py --ziel E61` die nächste Arbeit für die erste Ausbaurunde auswählen. Für den gesamten Ausbau E62 verwenden.
- Rust und Bevy wie in `Cargo.toml` verwenden. Der technische Ausgangspunkt ist der Eisplanet-Blockout.

## Sofort anfangen und sinnvoll parallel arbeiten

- Direkt nach der kurzen Bestandsaufnahme umsetzen. Routineentscheidungen selbst treffen und unabhängige Arbeiten bei einem Blocker fortsetzen.
- **Subagenten einsetzen, sobald parallele Arbeit Zeit spart oder die Qualität verbessert.** Gleich zu Beginn unabhängige Aufgaben aufteilen. Bei einem neuen Werkzeug können etwa Auftaulogik und Blockout parallel entstehen.
- Pro Subagent ein klares Ergebnis, eigene Dateien und die gemeinsame Schnittstelle festlegen. Der Hauptagent arbeitet währenddessen am nächsten notwendigen Schritt und führt die Ergebnisse zusammen. Kleine, eng gekoppelte Änderungen direkt erledigen.
- Bei parallelen Tickets pro Auftrag einen eigenen Git-Worktree mit Branch `feature/eNN` verwenden. Nur der Hauptagent teilt Arbeit zu, integriert zentrale Dateien, setzt erledigte Tickets im jeweiligen Feature-Commit auf `erledigt` und pusht. Sobald ein Platz frei wird, den nächsten unabhängigen Auftrag innerhalb des vereinbarten Ziels vergeben.
- Ein gewünschtes Feature so weit durchziehen, dass man es im Spiel benutzen kann. Unabhängige Aufräumarbeiten, vorsorgliche Abstraktionen und Feinschliff verschieben.
- Online-Koop für zwei von Beginn an mitdenken. Beide Spieler verändern dieselbe Welt. Auftauen, 98-%-Abschluss und Auszahlung haben eine gemeinsame Berechnung, auch für spätere Fahrzeuge und Roboter.

## Git bei jedem Auftrag mit Änderungen

**Jedes neue Feature bekommt vor der ersten Änderung einen eigenen Branch. Jede abgeschlossene Änderung wird selbstständig committet, in `main` integriert und nach `origin/main` gepusht.** Das gilt auch für Fixes, Balancing und Dokumentation. Dafür ist keine weitere Routinefreigabe nötig.

1. Mit `git status --short --branch` und `git fetch origin main` starten. Neue Features mit `git switch --no-track -c feature/<kurzname> origin/main` vom aktuellen Hauptstand abzweigen. Laufende Arbeit am selben Feature auf seinem Branch fortsetzen.
2. Der Hauptagent koordiniert Git. Subagenten wechseln im gemeinsamen Arbeitsverzeichnis keinen Branch und führen dort weder Staging noch Commit, Merge oder Push aus.
3. Nur die zum Auftrag gehörenden Änderungen gezielt stagen, den vorgemerkten Diff kurz prüfen und mit einer aussagekräftigen Nachricht committen. Fremde Änderungen und fremde lokale Commits aus dem Push heraushalten. Bei Bedarf einen separaten Worktree nutzen.
4. Vor der Integration `origin/main` aktualisieren. Auf `main` wechseln, mit `git merge --ff-only origin/main` aktualisieren und den Feature-Branch mergen. Bei parallelen Änderungen beide Arbeitsstände erhalten. Niemals per Force-Push überschreiben.
5. `git push origin main` ausführen und prüfen, dass der Abschluss-Commit auf `origin/main` angekommen ist. Bei zwischenzeitlichen Änderungen den neuen Stand integrieren und erneut pushen.
6. Im Abschluss kurz Commit und Push-Status nennen. Falls Branchschutz einen Pull Request verlangt, den Feature-Branch pushen und den vorgesehenen PR-Weg nutzen. Verbleibende Blocker konkret benennen und einen offenen Merge klar als offen melden.

## Balancing muss ohne Neukompilieren gehen

- [assets/balancing.toml](assets/balancing.toml) ist die einzige Quelle für einstellbare Spielwerte. Keine fest verdrahteten Preise, Größen, Reichweiten, Zeiten, Multiplikatoren, Wahrscheinlichkeiten oder Upgrade-Kurven in Rust, UI oder Modellen. Zahlen in der Spec sind Beispiele.
- Beim Einbau jedes Systems die benötigten Felder in [src/balancing.rs](src/balancing.rs) typisiert ergänzen. Einmal beim Start laden, Spielwerte aus der gemeinsamen Bevy-Ressource lesen. Unbrauchbare Werte mit dem betroffenen Schlüssel melden. Keine stillen Ersatzwerte.
- Pro Wert eine Einheit und eine eindeutige Bedeutung verwenden. Abhängige Werte berechnen. Etwa die Fahrzeugleistung aus Breite und Tempo ableiten und dieselbe Breite für Spur, Effekt und tatsächliche Auftaufläche verwenden.
- Im Koop gibt der Host die Werte der Runde vor. Weltgröße und Raster beim Erstellen des Planeten festhalten. Änderungen an der Geometrie gelten erst für eine neue Welt. Bestehende Spielstände und bereits ausgezahlte Boni bleiben erhalten.
- [tools/balancing.py](tools/balancing.py) bei geänderten Formeln und Schlüsseln passend halten. Die Rechenhilfe liest dieselbe Datei und braucht keinen Bevy-Build.

## Alles zuerst als Blockout

Für E32–E68 ist der Blockout vorhanden. In expliziten Modell-, Menü-, Animations- und Effektaufträgen die Platzhalter wie im Ticket beschrieben ausbauen.

- Welt, Figuren, Werkzeuge, Fahrzeuge, Leitungen, Gebäude, Effekte und UI zunächst mit einfachen Formen, Farben, Text und Platzhaltern bauen.
- Im Blockout müssen Maßstab, Bedienung und Wirkung stimmen. Beim Unimog reichen ein Kasten, vier Räder und ein farbiger Streifen, der die echte Auftaubreite zeigt.
- Spiellogik und Darstellung trennen, damit sich Platzhalter später austauschen lassen. Keine Zeit für finale Modelle, Texturen, Animationen oder aufwendige Menüs einplanen, solange die Funktionen noch entstehen.

### Verbindliche Qualität für Modellaufträge

Bei Modell- und Animationsaufträgen zuerst [Modellqualität](docs/modellqualitaet.md) lesen. Für diese Arbeiten haben saubere Konstruktion, integrierte Anschlüsse und Bewegungsfreiheit Vorrang vor Tempo. Der Blockout ist Maßvorlage und Ladefallback. Auch freie Assets anpassen, bis sie diese Kriterien erfüllen. Die kurze Sichtabnahme pro Modell ist ausdrücklich von der Minimaltestregel ausgenommen. Der Hauptagent prüft die Bildnachweise vor dem Abschluss. Bei sichtbarem Z-Fighting, Clipping oder fehlender Prüfung bleibt das Ticket offen.

## Freie Assets und Open Source bevorzugen

- Zuerst vorhandene Projektmittel und Bevy-Funktionen nutzen. Bei zusätzlichem Bedarf passende freie Assets, Open-Source-Bibliotheken und Plugins gegenüber Eigenentwicklungen bevorzugen.
- Entscheidend sind Eignung, Versionskompatibilität und schneller Einbau. Wenn die Suche oder die Integration länger dauert als ein brauchbarer Platzhalter, beim Blockout bleiben.
- Vor der Übernahme die Lizenz für die geplante Nutzung und Weitergabe prüfen. Bei externen Assets Quelle, Urheber, Lizenz und nötige Credits direkt beim Asset festhalten. Bei unklaren Rechten einen anderen Platzhalter wählen.

## Bis kurz vor Feature Complete extrem wenig testen

- **Standardmäßig keine Testläufe.** Keine Tests für jede neue Funktion schreiben. Keine routinemäßigen vollständigen Builds, Test-Suites, Clippy-Läufe, Benchmarks oder längeren Spielsessions. Keine neue Testinfrastruktur auf Vorrat.
- Bei reinen Änderungen an Text, Werten oder Layout genügt ein Blick auf die Änderung. Auch beim Programmieren keine Prüfserie nach jedem Zwischenschritt starten.
- Bei einem konkreten Blocker die kleinste hilfreiche Prüfung wählen, etwa einmal `cargo check` bei einem Integrationsproblem oder einen kurzen gezielten Spielstart bei einem Laufzeitfehler. Danach weiterbauen.
- Ausdrücklich gewünschte Prüfungen durchführen. Im Abschluss kurz angeben, was tatsächlich geprüft wurde. Ungeprüfte Funktionen nicht als getestet darstellen.

## Wann gründlicher getestet wird

Sobald die wesentlichen Funktionen gemeinsam vom ersten Atemzug bis zum letzten Hexagon spielbar sind, beginnt die Stabilisierungsphase. Dann die Prüffälle aus dem Koop-Plan durchgehen, kritische Regeln automatisiert absichern und Leistung, Spielstände, Verbindungsabbrüche sowie das Balancing im längeren Spiel prüfen.
