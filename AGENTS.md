# Arbeitsweise für Eisplanet

> **Bindende Entscheidung 28.12.2026:** [Waldplanet (ForestSurfaceV1)](docs/waldplanet.md) ist das einzige Hauptspiel. Voxel-/Volume-Architektur als Produkt verworfen und ausschließlich historisch archiviert, kein zweiter Modus. [Altticket-Zuordnung](docs/waldplanet-ticketmigration.md), [Konzeptregal](docs/waldplanet-konzeptregal.md). Einziger aktiver Zielgraph E250, erstes Ziel E247. Keine alten Aufträge/Reste neu starten.

**Aktueller lokaler Arbeitsmodus (Auftraggeber 29./30.12.2026):** Auf Jans Rechner ausschließlich den einen bestehenden Checkout `C:\dev\lunar-cleaner` verwenden; keine zusätzlichen Git-Worktrees, Repo-Kopien oder Buildcaches. Der Hauptagent koordiniert getrennte Dateigrenzen und normal gepushte Featurebranches im selben Checkout; bei zentralen Schnittstellen serialisieren. Nur statische Quell-/Syntaxprüfung, schwere Compile-/CPU-/GPU-/Spiel-/Zweirechnertests gesammelt beim Kernteam nach tatsächlicher Prüfplanung. Diese aktuelle Regel hat Vorrang vor der allgemeinen Worktree-Regel unten, bis der Auftraggeber sie ändert.

**Spielqualität hat Vorrang vor Durchsatz.** Der Prototyp ist integriert. Jetzt zählt, was Spieler tatsächlich sehen, hören, verstehen und steuern können. Parallelisierung spart Zeit, Abkürzungen bei Gestaltung und Abnahme sind tabu. Reine Planungsaufträge bleiben in den Dokumenten.

## Orientierung

- [Game-Design-Spec](GAME_DESIGN.md) für Spielregeln, Geld und Fortschritt.
- [Ausrüstung](docs/ausruestung.md) für die Leistungskurve, Werkzeuge, Fahrzeuge und Versorgung.
- [Koop-Plan](docs/koop-test.md) für die erste gemeinsame Runde und die spätere Abnahme.
- [Ticketplan](tickets/README.md): `python tools/tickets.py` zeigt ausschließlich den aktiven E250-Graphen, `--ziel E247` den ersten Slice. E01–E240, E238 und alte Ziele nur als historische Referenz (`--historisch`).
- Rust und Bevy wie in `Cargo.toml` verwenden. Bestehende Systeme im laufenden Spiel prüfen und gezielt verbessern.

## Sofort anfangen und sinnvoll parallel arbeiten

- Direkt nach der kurzen Bestandsaufnahme umsetzen. Routineentscheidungen selbst treffen und unabhängige Arbeiten bei einem Blocker fortsetzen.
- **Subagenten einsetzen, sobald parallele Arbeit Zeit spart oder die Qualität verbessert.** Gleich zu Beginn unabhängige Aufgaben aufteilen. Bei einem neuen Werkzeug können etwa Auftaulogik und Modellierung parallel entstehen.
- Pro Subagent ein klares Ergebnis, eigene Dateien und die gemeinsame Schnittstelle festlegen. Der Hauptagent arbeitet währenddessen am nächsten notwendigen Schritt und führt die Ergebnisse zusammen. Kleine, eng gekoppelte Änderungen direkt erledigen.
- Bei parallelen Tickets pro Auftrag einen eigenen Git-Worktree mit Branch `feature/eNN` verwenden. Nur der Hauptagent teilt Arbeit zu, integriert zentrale Dateien, setzt erledigte Tickets im jeweiligen Feature-Commit auf `erledigt` und pusht. Sobald ein Platz frei wird, den nächsten unabhängigen Auftrag innerhalb des vereinbarten Ziels vergeben.
- Ein gewünschtes Feature so weit durchziehen, dass man es im Spiel benutzen kann. Feinschliff, Fehlerzustände und das Zusammenspiel mit den übrigen Systemen gehören zum Auftrag.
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

## Qualität im Spiel nachweisen

- Vor dem Umbau die betroffene Szene aufnehmen, konkrete Schwächen und Referenz benennen. Eine repräsentative Szene bis zur Zielqualität ausarbeiten, kritisch vergleichen und sichtbare oder hörbare Schwächen überarbeiten, bevor Varianten entstehen.
- Blockouts nur intern für Maße oder als technischer Notfallfallback. Im normalen Spiel keine Platzhalter, Standardwidgets, unfertigen Materialien oder provisorischen Töne ausliefern. Fehlende Assets sichtbar im Log melden. Auch bestehende Platzhalter im bearbeiteten Bereich ersetzen.
- UI in Lunex gestalten. [Bevypunk](https://github.com/IDEDARY/Bevypunk) für Hierarchie, Typografie, Bewegung und Bedienreaktion studieren. Eigene Bildsprache, konsistente Zustände und verständliche Wege entwickeln. Maus und Tastatur, 720p und Ultrawide sowie lange deutsche Texte prüfen.
- Klang im echten Mix gegenhören. Für Motoren [Firing Order](https://github.com/Meenic/firing-order) verwenden. Fahrdaten, Bewegung, Effekte, Instrumente und Klang müssen dieselbe Aktion zum gleichen Zeitpunkt vermitteln.
- Für neue Inhalte eine überprüfbare Zielszene anstelle eines Vorherbildes festlegen. Technische Abnahmen und subjektives Spielurteil getrennt protokollieren.

### Verbindliche Qualität für Modellaufträge

Bei Modell- und Animationsaufträgen zuerst [Modellqualität](docs/modellqualitaet.md) lesen. Für diese Arbeiten haben saubere Konstruktion, integrierte Anschlüsse und Bewegungsfreiheit Vorrang vor Tempo. Der Blockout ist Maßvorlage und Ladefallback. Auch freie Assets anpassen, bis sie diese Kriterien erfüllen. Jedes Modell auch in seiner typischen Bewegung und Spielperspektive prüfen. Der Hauptagent prüft die Bildnachweise vor dem Abschluss. Bei sichtbarem Z-Fighting, Clipping oder fehlender Prüfung bleibt das Ticket offen.

## Freie Assets und Open Source bevorzugen

- Zuerst vorhandene Projektmittel und Bevy-Funktionen nutzen. Bei zusätzlichem Bedarf passende freie Assets, Open-Source-Bibliotheken und Plugins gegenüber Eigenentwicklungen bevorzugen.
- Entscheidend sind Eignung, Versionskompatibilität und stilistische Qualität. Assets anpassen oder selbst erstellen, wenn die Auswahl nicht überzeugt.
- Vor der Übernahme die Lizenz für die geplante Nutzung und Weitergabe prüfen. Bei externen Assets Quelle, Urheber, Lizenz und nötige Credits direkt beim Asset festhalten. Bei unklaren Rechten eine geklärte Alternative wählen.

## Abnahme vor dem Merge

**Feature-complete / Sammelabnahme:** Vollständig implementierte, auf Main integrierte und lokal belegte Features dürfen Folgearbeit mit Status `abnahmebereit` freigeben, wenn ausschließlich eine klar benannte gemeinsame Abschlussprüfung fehlt. Für neue Waldplanet-Tickets E241+ mit `Featurebeleg`, `Restnachweis` und `Sammelabnahme E250` im Ticket führen. E238 bleibt ausschließlich für historische E01–E240. Keine fehlenden Features, Assets, lokale Pflichtprüfung oder bekannte Qualitätsabweichungen delegieren. `erledigt` nur für vollständig nachgewiesene Tickets. E250 erst nach echten gemeinsamen Nachweisen abschließen; keine falsche Freigabe und keine doppelten GPU-Prüfungen.

**Beschleunigte Quellphase (Auftraggeber 29.12.2026):** `codefertig` ist ein zusätzlicher, ausschließlich im aktiven Waldplanet verwendeter Status. Er bedeutet: der gesamte Ticket-Funktionsumfang ist tatsächlich auf Main integriert, vorhandene Originalassets und alle produktiven Adapter sind vorhanden, statische QA hat keine bekannte substanzielle Lücke festgestellt. Technische, native, akustische oder Leistungs-Pflichtprüfungen dürfen auf ausdrückliche Anweisung ressourcenschonend gemeinsam in E250/`docs/abnahme/aufgeschobene-pruefungen.md` gesammelt werden. `Featurebeleg`, `Restnachweis` und `Sammelabnahme E250` im Ticket sind zwingend. Keine fehlende Implementierung, falsche Funktion, fehlendes Asset, nicht geschaltete produktive Anbindung oder bekannte Qualitätsabweichung als codefertig kennzeichnen. `codefertig` gibt ausschließlich unabhängige Quell-Folgeentwicklung frei; kein Laufzeit-, Release- oder Abnahme-PASS. `abnahmebereit` bleibt die oben definierte Stufe mit tatsächlichem lokalem Beleg, `erledigt` bleibt vollständig abgenommen. Sobald eine Prüfung einen konkreten Fehler ergibt: Ticket wieder `offen`, Fehler beheben, echten Nachweis nachholen. `python tools/tickets.py --alle` trennt alle drei Stufen im Produktziel, `--gesamt` zeigt zusätzlich unabhängige aktive Tickets; `--abnahme` listet die delegierten konkreten Restnachweise.
**Der Hauptagent nimmt Tickets eigenverantwortlich ab.** Für beide Teams gilt auch bei bestehenden Tickets und Sammelabnahmen: Keine persönliche Freigabe, gemeinsame Spielsession oder Rückmeldung der Projektinhaber abwarten. Sind alle fachlichen und technischen Kriterien erfüllt, die vorgeschriebenen Eigenprüfungen bestanden und die Belege geprüft, das Ticket auf `erledigt` setzen, integrieren und Folgearbeiten freigeben. Das gilt auch rückwirkend nach Einzelprüfung.

- Subjektive Eindrücke der Spieler separat als „Playtest-Feedback ausstehend“ dokumentieren. Spätere konkrete Befunde als eigene Verbesserungstickets erfassen. Niemals fremde Urteile vorwegnehmen.
- Diese Regel betrifft ausschließlich persönliche Rückmeldungen. Abhängigkeiten, Sicht- und Hörprüfungen, echte Koop-Nachweise und technische Übergaben bleiben verbindlich. Fehlt etwa ein vorgeschriebener zweiter Rechner, die konkrete Prüflücke nennen und unabhängige Arbeit fortsetzen.

- Pro Ticket die betroffenen Pfade gezielt prüfen. Bei Logikänderungen passende Regressionstests ausführen oder ergänzen. Für Integration den Spielbuild starten. Bei gemeinsamem Zustand Host und Gast einschließlich Wiedereinstieg prüfen. Reine Dokumentation über Diff, Links und gegebenenfalls Ticketgraph prüfen.
- Pro Ticket im Abschnitt „Abnahme“ Buildstand, Szene, Ergebnis und nachvollziehbare Belegpfade festhalten. Vergleichsbilder bei gleicher Kamera, kurze Clips für Bedienung und Bewegung, pegelangepasste Ingame-Aufnahmen für Ton. Keine privaten Codes in Belegen. Ein Build, Render eines Einzelmodells oder Pegelwert allein genügt nicht.
- Der Hauptagent prüft die Belege und den integrierten Ablauf vor dem Abschluss. Bei Mängeln nacharbeiten und erneut prüfen. Fehlende Pflichtprüfungen explizit nennen, Status offen lassen oder ausschließlich nach der ausdrücklich zugelassenen codefertig-Regel mit konkretem Restnachweis führen. Keine erfundenen Hörurteile, Messwerte oder Freigaben.
- Vor der Gesamtabnahme den Koop-Plan auf zwei Rechnern durchgehen. Performance gegen dieselbe Szene auf identischer Hardware vergleichen. Speicherstände, Abbrüche, Auszahlung und Langzeitbalance erneut prüfen.


## Finaler Shipping-Compilervertrag (Auftraggeber 30.12.2026)

- Entwicklung und iterative Bevy-/Playtest-Kandidaten bleiben im bestehenden schnellen `dev` bzw. `--release`-Profil. Kein globales Fat-LTO, keine globale `codegen-units=1`-Umstellung, kein erzwungener Linker und kein zusätzlicher Buildcache während der Quellphase.
- Ausschließlich das finale, freigegebene Waldplanet-Produkt verwendet Cargo `--profile shipping --features shipping`: `opt-level=3`, Fat LTO, `codegen-units=1` pro Crate, `incremental=false`, keine Debugdaten im ausgelieferten Artefakt. Andere Crates können weiter parallel kompiliert werden; das ist keine globale `--jobs 1`-Vorgabe. Keine unsicheren `target-cpu=native`-Annahmen für verteilte Windows-Builds.
- Final Windows x64 MSVC mit dem zur exakt verwendeten Rust-Toolchain gehörenden `rust-lld.exe` (MSVC-Lld-Flavour); gezielt nur im Shipping-Aufruf. Die final ausgelieferte EXE hat Windows-GUI-Subsystem (keine Konsole beim Direktstart); Fehler/Logs über tatsächlich vorgesehenen Diagnosepfad. Normales Entwicklungsprofil bleibt diagnostizierbar.
- `tools/studio/build/Build-ForestShipping.ps1` ist der getrennte finale Compiler-Aufruf und verweigert den historischen oder noch nicht freigegebenen Produktentry. Kein solcher Build vor tatsächlichen E271/E250-Gates und ausdrücklicher Build-Freigabe; keine Paket-/Steam-Veröffentlichung ohne eigenes Mandat. Detaillierte Abnahme einschließlich PE-Subsystem, Build-Fingerabdruck und Vergleich unter E295.
