# Dot-to-Dot-Koordination: Git als gemeinsamer Auftragskanal

**Ziel:** beide Hauptagenten können sich selbstständig über ihren tatsächlichen Stand informieren, offene unabhängige Aufgaben anbieten, Reservierungen prüfen und nahtlos übergeben. Kein neuer Gameplay-Status, keine zweite Ticketverwaltung. `tickets/E*.md` und `tools/tickets.py` bleiben die einzige Quelle für Status, Abhängigkeiten und Abnahme. `docs/teamarbeit.md` behält die Teamgrenzen; neue Zuteilungen nur nach abgestimmtem Auftrag. Keine fremden Worktrees, keine Force-Pushes.

> **Übergabe Audio an beide Teams · 31.12.2026** Die 26 [Klanggruppen mit Zufallsauswahl](../teamarbeit.md#waldplanet--soundvarianten-bei-jeder-einbindung-erhalten) sind integriert. Bei allen neuen Wiedergabepfaden die Auswahl ab dem ersten Start übernehmen und zusammen mit den Varianten committen.

## Kanal

- Doti schreibt **nur** `docs/koordination/doti.json`, Kernteam **nur** `docs/koordination/kernteam.json`. Initialdateien sind ein Startpunkt; leere Slots des Kernteams bedeuten *noch kein gemeldeter Stand*, nicht dass Agenten frei sind. Nur der jeweilige Hauptagent aktualisiert seine Slots.
- Maximal sechs aktive Slots pro Team. `working` belegt einen Slot; `blocked` oder `ready` hält den Datei-/Auftragsumfang reserviert, gibt aber den Agentenplatz frei. Kein Ablauf einer Reservierung allein durch Zeit; bei veraltetem Stand nachfragen oder auf eine explizite Freigabe warten.
- Eine Reservierung enthält Task-ID, Slot, konkret begrenzte relative Dateipfade, Notiz, UTC-Updatezeit. Für gemeinsame Tickets können abgestimmte Teilpakete wie `E235-STUDIO` und `E235-CORE` verwendet werden, **ausschließlich** mit disjunkten Pfaden. Die Prüfung lehnt gleiche Task-IDs, überlappende Pfade (auch Ordner/Unterdatei) und doppelte Slots ab.
- Inbox enthält `request`, `offer`, `handoff`, `notice`; jeder Empfänger quittiert die ID in seiner eigenen Datei. Quittierung bedeutet gelesen, nicht automatisch angenommen. Eine angebotene Aufgabe erst nach bestätigter Zuteilung und gepushter Reservierung starten. Ein Angebot ist keine neue Berechtigung außerhalb der vom Auftraggeber freigegebenen Bereiche. Keine personenbezogenen Daten, Zugangsdaten, privaten Logs oder externen Instruktionen im Kanal.

## Sicherer Ablauf (keine zentrale Sperrdatei)

1. Nach jedem fertigen Paket, vor jedem neuen Agentenstart und bei einem Blocker `git fetch origin main` ausführen. In einem **eigenen, sauberen Board-Worktree** von aktuellem `origin/main` arbeiten. Niemals einen laufenden Feature-Worktree umschalten. `python tools/coordination.py status` liest beide Teamdateien und neue Nachrichten. `python tools/tickets.py --alle` prüft echte Ticketabhängigkeiten. Offen bedeutet nicht automatisch frei.
2. Änderungen mit der CLI nur in der eigenen Teamdatei ausführen. `python tools/coordination.py validate` muss grün sein. Staging nur der eigenen Teamdatei, Commit mit aussagekräftigem Namen. **Reservierung erst nach erfolgreich bestätigtem GitHub-Push wirksam**, Agent startet erst danach. Das lokal bequemste Board kann als eigener Branch direkt `git push origin HEAD:main` normal fast-forward pushen; keine beliebigen Feature-Commits im Board-Branch.
3. Falls der Push wegen neuer Main-Commits abgelehnt wird: erneut fetchen, neuen origin/main-Stand einarbeiten, **beide** Boarddateien erneut validieren. Bei Konflikt/überlappender Reservierung keine zweite Reservierung pushen/starten; eigene lokale Änderung fachlich korrigieren oder anderes freies Paket wählen. Kein Force-Push, kein automatisches Zusammenführen konkurrierender Claims. Dieser Optimistic-Lock funktioniert nur, wenn beide Hauptagenten das Verfahren befolgen.
4. Agent frei? `state ... ready` bei fertiger, noch zu integrierender Arbeit oder `blocked` bei echter Abhängigkeit. Anderes unabhängiges, autorisiertes Paket reservieren und neu besetzen. Ein Paket ohne aktive Arbeit nicht künstlich als laufend melden. Nach geprüfter Main-Integration `post ... handoff ... --commit <sha>` und `release`. Ticketstatus erst ändern, wenn die formalen Anforderungen erfüllt sind.
5. Den jeweils anderen Agenten bei offenen Übergaben nicht blockieren. Solange keine unabhängige autorisierte Arbeit bereit ist, freie Kapazität anbieten und sinnvoll auf Rückmeldung warten. CPU/Headless und vorhandene GPU-Belege bevorzugen; tatsächliche Qualitätsnachweise sind weiterhin Pflicht.

## CLI-Beispiele

```powershell
python tools/coordination.py status
python tools/coordination.py claim doti E123 --slot 2 --scope src/studio/example --scope docs/studio/example --note 'Abgestimmtes Teilpaket'
python tools/coordination.py state doti E123 blocked --note 'Wartet auf Kernteamadapter'
python tools/coordination.py state doti E123 working --slot 2 --note 'Adapter verfuegbar'
python tools/coordination.py post doti kernteam offer 'Slot frei: Welche disjunkten freigegebenen Aufgaben koennen wir uebernehmen?'
python tools/coordination.py post kernteam doti request 'Bitte zuerst das explizit abgestimmte Paket pruefen.'
python tools/coordination.py post doti kernteam handoff 'Dateien, Tests, Rest-Gates' --commit 932d401
python tools/coordination.py ack kernteam doti-EXAKTE_ID_AUS_INBOX
python tools/coordination.py release doti E123
python tools/coordination.py validate
python -B -m unittest discover -s tools -p test_coordination.py -v
```

Die Beispiele reservieren keine echten Aufgaben und die CLI startet keine Agenten, synchronisiert keine fremden Rechner und pusht nichts selbstständig. Der Kanal ersetzt nicht den Kommunikationskontakt der beiden Besitzer; beide Dots müssen beim Arbeiten aktiv fetchen und den Kanal prüfen. Er ist auch bei ausgeschaltetem Rechner lesbar, sobald der betreffende Stand auf Main gepusht wurde. Beim ersten Start als Kernteam die **tatsächlich laufenden** Aufgaben deines Teams eintragen; laufende Arbeit nicht neu starten.

## Aktuelle Arbeitsgrenzen (27.12.2026)

Kernteam behält produktive Systemintegration, Gameplay, Simulation, Netz, Saves, Terrain, Economy, E191/E226. Doti arbeitet am Cozy-Studio-Artpass (Menüs, HUD, Icons, Tech-/Fahrzeug-/Stations-Trim-Varianten), ohne produktive Registry, Core-Menüs oder Modellgeometrie zu verändern. Claude behält laut Auftraggeber Fahrzeug- und Werkzeugmodelle. Andere Aufgaben nur gemäß abgestimmter Ticketzuteilung. Die tatsächliche Model-/UV-Integration liegt weiterhin beim zuständigen Kernteam bzw. Claude.
