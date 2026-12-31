# Zwei Teams nach E155

> **Prioritätswechsel 28.12.2026:** [Waldplanet](waldplanet.md) ist ausschließlich das Hauptspiel, Legacy-Volume ist als Produkt verworfen. Der aktive Zielgraph ist E250 (zuerst E247); E01–E240 sind historische Referenzen, keine Neuvergabe. [Migration](waldplanet-ticketmigration.md), [Konzeptregal](waldplanet-konzeptregal.md). Kein Quellcode, Nachweis, Save oder fremder Worktree wird durch diese Planung gelöscht. Bestehende aktive E247–E264-Pakete laufen unverändert. Neue E265–E271 nur mit disjunkter Reservierung. Kernteam produktive Laufzeit, Doti Studio/UI, Claude Originalassets gemäß Teamgrenzen.

## Waldplanet · Soundvarianten bei jeder Einbindung erhalten

**Für Kernteam, UI und Asset-Team ab 31.12.2026.** Die [26 Klanggruppen](../assets/audio/variants/README.md) aus `f7b53dda` sind auf Main. Bei neuen oder umgebauten Wiedergabepfaden die vorhandenen Handles wiederverwenden. Bei eigenem Laden einmal `PcmClip::from_wav(&bytes).and_then(|clip| clip.with_variants(path))` mit dem relativen Pfad `audio/…wav` aufrufen und das Handle behalten. Auch für Schritte, Feuerzeugzündung und Freischmelzen gilt die zufällige Auswahl ab dem ersten Start. Pro Vierergruppe jede Fassung einmal spielen und direkte Wiederholungen ausschließen. Dauerklänge bis zum nächsten echten Start laufen lassen.

Die Auswahl übernimmt der [Decoder](../src/audio/variants.rs) lokal. Kein zweiter Zufallsmechanismus in der UI oder im Netzwerk. Bei Klangänderungen Original, zugehörige Varianten, Register und Anbindung gemeinsam prüfen und committen. Den [gemeinsamen Hörtest](abnahme/aufgeschobene-pruefungen.md) bei der E250-Prüfung berücksichtigen.

## Historische Teamaufteilung und Übergaben (E01–E240, nicht automatisch starten)

Die Ticketnummer bestimmte den Besitzer. Beide Teams arbeiten auf demselben origin/main. Die lokale Worktree-Liste zeigt fremde Rechner nicht an. Deshalb gilt diese Zuteilung auch dann, wenn das Ticketwerkzeug einen Auftrag als bereit meldet.

| Zuständig | Aufgaben | Dateien |
| --- | --- | --- |
| Dot | E145–E155, danach E167–E190 | Nach E155 ausschließlich src/studio/, assets/studio/, tools/studio/, docs/studio/, examples/studio*.rs und eigene Ticketdateien |
| Kernteam | Laufender Spielausbau, E91–E144 und E191 | Produktive Registrierung, Cargo, Simulation, Mixer, Input, UI, Save, Netzwerk, Balancing, Build-Anbindung und eigene Tickets |
| Spätere Runde | E156–E166 | Kein automatischer Start durch einen dieser beiden Aufträge |

## Übergabe ohne Doppelarbeit

Vor Beginn jedes Tickets den Stand auf origin/main prüfen. Bereits vorhandene Produkte weiterverwenden. Bei einem fehlenden Anschluss die Schnittstelle in der eigenen Ticketdatei beschreiben. Das Kernteam kann fertige Pakete vor E190 lesend nutzen und Adapter außerhalb der Studio-Verzeichnisse erstellen. E191 ist die gemeinsame Endabnahme durch das Kernteam. Sie blockiert weder E112 noch E144.

| Dot liefert | Kernteam behält |
| --- | --- |
| E168 und E188 liefern Naturgruppen, geprüfte Varianten und Vorschau | E92 besitzt das Naturmanifest, E104/E107 die Platzierung. Bestehende Modelle über Assetpfade referenzieren. |
| E169/E176 liefern Licht und Wetterdarstellung | E126/E127 bestimmen Zeit und Wetter. Keine eigene Weltuhr. |
| E177–E180 liefern Darstellung, Probeszenen und Klangquellen | E118/E119 besitzen Stimmen und Pool. Der Host liefert bestätigte Aktionen. |
| E170/E181/E182/E184 liefern Texte, Eingabe- und Anzeigeproben | E120/E121 behalten aktive Sprache und Gerätesteuerung. Lokale Einstellungen zentral speichern. |
| E185 liefert SVG-Quellen | E164 verwendet die Quelle oder den bestehenden Katalog ohne doppelte Kopien. Vergabe bleibt E163. |
| E171/E186/E187 liefern lokale Playtest-Werkzeuge | E191 übernimmt Versionsanzeige und Berichtsanbindung. Keine Veröffentlichung, kein Upload. |

## Arbeitsweise

- Für E167–E190 je Ticket feature/eNN ab aktuellem origin/main in eigenem Worktree anlegen. Nur der jeweilige Hauptagent integriert und pusht. Keine fremden Worktrees, laufenden Prozesse, Stashes oder ungesicherten Dateien anfassen.
- Pro Auftrag darf Dot zusätzlich zum genannten Pfad examples/studio_eNN.rs, assets/studio/eNN/ und docs/studio/eNN/ nutzen. Eigene lokale Proben mit echten Spielassets und der gepinnten Bevy-Version ausführen. E189 bündelt die Module. E190 prüft den Verbund. Erst E191 zählt als vollständige Abnahme im laufenden Spiel.
- Keine neue gemeinsame Abhängigkeit ohne Koordination. Standalone-Werkzeuge isolieren. Fehlende Cargo- oder Spielanschlüsse im eigenen Ticket melden. Die Hauptagenten prüfen bei jedem Pull die neu integrierten Tickets des anderen Teams.
- Vor jeder Integration origin/main aktualisieren, Konflikte fachlich lösen, betroffene Prüfungen wiederholen und normal pushen. Bei konkurrierendem Push zuerst den neuen Stand integrieren. Kein Force-Push. Keine parallelen Änderungen am Ticketindex für Statusmeldungen.

## Historischer Prompt für Dot (E190, nicht starten)

Arbeite in C:\dev\lunar-cleaner nach AGENTS.md und docs/teamarbeit.md mit sechs Astra 6.2 Ultra Agenten. Hole origin/main, prüfe laufende Worktrees und führe E145–E155 ohne Neustart laufender Tickets zu Ende. Nach bestätigtem E155 wechsle selbstständig zu python tools/tickets.py --ziel E190. Starte E167 bis E172 parallel mit je einem Agenten. Besetze freie Plätze nach Abhängigkeiten neu. Bearbeite ausschließlich deine Ticketbereiche. Nutze eigene Worktrees, Bevy-Proben und Belege. Integriere als Hauptagent laufend geprüfte Änderungen und pushe auf main. Melde bei E190 die Übergabe an das Kernteam und stoppe vor E191.

## Historischer Prompt für das Kernteam (nicht starten)

Hole origin/main im bestehenden Projekt lunar-cleaner und lies AGENTS.md sowie docs/teamarbeit.md. Setze laufende Arbeit ohne Neustart bis zu deinem bisherigen Ziel fort. E145–E155 und E167–E190 gehören Dot. Lass seine Dateien unverändert. Bleibe für die produktive Integration zuständig. Prüfe bei passenden Aufträgen die bereits gelieferten Studio-Tickets und nutze ihre Assets und Module über Adapter. Halte die bestehende Spiellogik und Standardschnittstellen funktionsfähig. Warte bei fehlender Übergabe nicht mit unabhängigen Arbeiten. Sobald E190 integriert ist, übernimm E191, prüfe im echten Koop, behebe Überschneidungen und pushe nach AGENTS.md. Ist E190 bei Ende deines Auftrags offen, melde E191 ausdrücklich als ausstehend.

## Drittes Team: Claude-Assets (27.12.2026)

Aufteilung durch den Auftraggeber: Claude bearbeitet ausschliesslich Texturen und Modelle, einschliesslich Fahrzeug-Assets. Kernteam bleibt verantwortlich fuer Gameplay, Fahrzeugphysik, Simulation, Economy, Koop, Saves, produktive Modell-/Material-Registrierung, E191 und E226-Szenengestaltung (Licht, Farbkonzept, Code-Parameter, echte Spielansicht). Es erstellt oder aendert nicht parallel die von Claude betreuten Texturdaten, GLB-/Modell- und Fahrzeug-Assetdateien. E226 nutzt vorhandene oder fertig gelieferte Assets; technische Geometrie, genuine Schmelze und Kontaktphysik bleiben unveraendert. Weitere Bedarfe als klare Asset-Schnittstelle/Handoff dokumentieren statt konkurrierend bauen. Bereits gepruefte Assets und stabile IDs / Anker aus E40/E92 und Modellvertrag erhalten; neue Assetversionen nach dokumentiertem Importvertrag und echter Sichtprobe integrieren. Das Studio-Paket und die bisherigen Teamgrenzen bleiben bestehen. Alle Teams holen origin/main, eigene Worktrees/Feature-Branches, keine Force-Pushes.

## Doti: Audit-Folgetickets (27.12.2026)

Doti besitzt die isolierten Teile von E232–E234: `tools/simulation/`, Studio-Visor-/Overlay-Adapter unter `src/studio/` und Lizenzbeilagen/Paketpruefung unter `tools/studio/build/`. Das Kernteam aendert diese Bereiche nicht parallel; es besitzt produktiven Shop, Profilvalidierung, Core-UI/Audio, Save/Netzwerk, Testwelten, E228–E231 sowie E191. Doti arbeitet in eigenen Worktrees. Die gemeinsam besetzten E232–E234 bleiben offen, bis beide Teilbereiche nachweislich erledigt und integriert sind. Abhaengigkeiten und bereits laufende E112/E191/E226-Arbeit bleiben unveraendert. Auf origin/main regelmaessig aktuelle Lieferungen pruefen und ohne Force-Push integrieren.

## Git-Auftragskanal fuer beide Dots

Der abgestimmte [Koordinationskanal](koordination/README.md) mit getrennten Teamdateien und Konfliktpruefung ist vor neuen Agentenstarts, bei Blockern und nach jedem Paketabschluss zu lesen. Ticketstatus/Abnahme und Zustandsbereiche bleiben wie oben definiert.

## Doti: Cozy-Artstyle-Pass (27.12.2026, 14:52)

Doti uebernimmt isoliert Lunex-Menuedesign, HUD-Gestaltung, UI-Icons/Illustrationen sowie Tech-, Fahrzeug- und Homebase-Trim-Sheets und Decals nach der abgenommenen handgezeichneten Gluetchen-Feldbuch-Probe. Lieferpfade: assets/studio/, src/studio/, docs/studio/, examples/studio*.rs. Stabile UV-Vertraege, Asset-IDs und Schnittstellen erhalten. Keine parallele Neugestaltung durch das Kernteam. Produktive Menues, HUD-Anbindung, Materialregistrierung und E226/E191 bleiben beim Kernteam, Gameplay und Simulation unveraendert. Claude behaelt die Fahrzeug- und Werkzeugmodelle. Doti meldet gepruefte Uebergabe mit Commit und Assetpfaden; unabhaengige Kernarbeit laeuft weiter.
