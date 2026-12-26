# Eisplanet · Aufträge für parallele Entwicklung

**Erstes Ziel ist [E13](E13.md).** Zwei Spieler verbinden sich von unterschiedlichen Rechnern aus, tauen dieselbe Fläche auf und erhalten für dasselbe Hexagon genau einen Abschlussbonus. **[E29](E29.md)** verbindet alle geplanten Mechaniken vom ersten Atemzug bis zum Sieg.

Die einzelnen Markdown-Dateien sind die Tickets. Jedes enthält den Arbeitsauftrag, die erlaubten Dateien, direkte Abhängigkeiten und beobachtbare Kriterien für die Übergabe. Die Reihenfolge unten priorisiert den Koop. Sobald die Voraussetzungen eines Tickets erfüllt sind, kann die Arbeit daran beginnen.

## Jetzt starten

| Rolle bei vier verfügbaren Agenten | Erstes Ticket | Nächster sinnvoller Auftrag |
| --- | --- | --- |
| Hauptagent und Integration | [E01 · Gemeinsame Schnittstellen](E01.md) | [E07 · Teamkonto und Boni](E07.md) |
| Planet | [E02 · Kugelraster](E02.md) | [E06 · Schmelzfläche](E06.md) |
| Spielwerte | [E03 · Balancing](E03.md) | [E08 · Atem](E08.md) |
| Verbindung | [E04 · WebSockets](E04.md) | [E11 · Host und Gast](E11.md) |

Die Rollen sind Startvorschläge. Wenn E02 noch läuft, können E05, E07, E08 und E10 schon mit E01 und E03 arbeiten. Wenn E04 wartet, können die anderen die lokale Runde weiterbauen. Bei knappen Plätzen hat der erste gemeinsame Spielablauf Vorrang.

## Auftrag zum Kopieren

> Arbeite nach AGENTS.md und tickets/README.md bis einschließlich E13. Prüfe mit `python tools/tickets.py --ziel E13` die verfügbaren Tickets. Übernimm selbst die Integration und ein freies Ticket. Verteile weitere unabhängige Tickets auf die verfügbaren Subagenten mit je einem eigenen Worktree. Sobald ein Ticket fertig ist, integriere es, pushe main und besetze den freien Platz neu. Ende mit dem Stand des ersten Koop-Spiels und benenne noch ungeprüfte Fälle.

Für den ganzen Funktionsumfang das Ziel im Auftrag auf **E29** setzen. E30 beginnt die Stabilisierung. E31 ist eine optionale Erweiterung.

## Ticketübersicht

| Bereich | Aufträge |
| --- | --- |
| Grundlagen | [E01 Schnittstellen](E01.md) · [E02 Raster](E02.md) · [E03 Spielwerte](E03.md) · [E04 Transport](E04.md) |
| Erste Spielminute | [E05 Bewegung](E05.md) · [E06 Eis](E06.md) · [E07 Geld](E07.md) · [E08 Atem](E08.md) |
| Sichtbares Feedback | [E09 Schmelzspuren](E09.md) · [E10 HUD](E10.md) |
| Online-Koop | [E11 Synchronisierung](E11.md) · [E12 Menü und Cloudflare](E12.md) · [E13 Gemeinsame Runde](E13.md) |
| Werkzeugwechsel | [E14 Shop](E14.md) · [E15 Feuerstock bis Lava-Gun](E15.md) · [E16 Lava- und Plasmaprojektile](E16.md) |
| Orientierung und Ziel | [E17 Planetenkarte](E17.md) · [E18 Restflächen und Sieg](E18.md) |
| Flotte | [E20 Steuerung und Upgrades](E20.md) · [E21 G-Klasse und Cessna](E21.md) |
| Bauen und Gas | [E19 Platzierung](E19.md) · [E22 Gasfelder und Pipelines](E22.md) · [E23 Unimog und Hovercraft](E23.md) |
| Strom | [E24 Solarzellen und Akku](E24.md) · [E25 Plasma-Raumschiff](E25.md) |
| Automatisierung | [E26 Roboter und Routen](E26.md) · [E27 Fahrzeughelfer](E27.md) |
| Zusammenspiel | [E28 Erweiterter Koop](E28.md) · [E29 Durchspielbare Runde](E29.md) |
| Danach | [E30 Stabilisierung](E30.md) · [E31 Optionaler Spielstand](E31.md) |

## Aufträge verteilen

Der Hauptagent führt diese Befehle im aktualisierten Hauptverzeichnis auf `main` aus. Die [Auftragsliste](../tools/tickets.py) braucht nur Python und Git. Sie liest Tickets und lokale Worktrees und nimmt selbst keine Änderungen vor.

| Befehl | Ergebnis |
| --- | --- |
| `python tools/tickets.py` | Welche Tickets sind bereit oder lokal in Arbeit? |
| `python tools/tickets.py --ziel E13` | Nur die für die erste gemeinsame Runde nötigen Aufträge und der Fortschritt bis dahin |
| `python tools/tickets.py --ziel E29` | Freie Arbeit bis zum vollständigen Funktionsumfang |
| `python tools/tickets.py --alle` | Was ist fertig und welche Vorgänger fehlen noch? |
| `python tools/tickets.py E06` | Vollständiger Auftrag für einen einzelnen Agenten |

1. Ein Hauptagent teilt die Arbeit zu. Wähle nur bereite Tickets innerhalb des vereinbarten Ziels. Ein Auftrag pro Agent. Die Kennung bestimmt den Branch, etwa `feature/e06`.
2. Der Hauptagent legt für jedes Ticket ein eigenes Arbeitsverzeichnis an, auch für seinen eigenen Beitrag. Beispiel nach dem Fetch mit aktuellem `origin/main` — `git worktree add --no-track -b feature/e06 ../eisplanet-e06 origin/main`. Existiert der Branch bereits, zuerst den bisherigen Arbeitsstand prüfen und fortsetzen.
3. Übergib jedem Agenten Ticket, absoluten Worktree-Pfad und die eigenen Dateien. Nur dort schreiben. Gemeinsame Dateien wie `Cargo.toml`, `Cargo.lock`, `src/main.rs`, Modulregistrierungen und gemeinsame Typen koordiniert der Hauptagent. Fehlende Abhängigkeiten sofort an ihn melden. Die zentrale Wertedatei gehört zunächst E03.
4. Bei Übergabe benennt der Agent die geänderten Dateien, die Schnittstelle, offene Punkte und den Prüfstand. Der Hauptagent verbindet die Module im jeweiligen Feature-Branch und setzt dort im Ticket `**Status** erledigt`, sobald die Kriterien erfüllt sind. Dann gezielt committen, in `main` integrieren und pushen gemäß [AGENTS.md](../AGENTS.md).
5. Den sauberen Ticket-Worktree nach erfolgreicher Integration freigeben. Die Liste erneut ausführen und sofort den nächsten unabhängigen Auftrag vergeben. Wartet ein Agent auf Details eines anderen Moduls, mit kleinen Beispieldaten gegen dessen vereinbarte Schnittstelle arbeiten.

**Status** · `offen` wird automatisch zu „bereit“, wenn alle unter „Braucht“ genannten Tickets auf `main` erledigt sind. Ein lokaler Worktree auf `feature/e06` zeigt E06 als „in Arbeit“. Für weitere Rechner teilen sich die Entwickler die Zuteilung über den Hauptagenten, da fremde Worktrees lokal unsichtbar sind. `pausiert` und `optional` bleiben außerhalb der Auswahl, bis der Hauptagent sie auf `offen` stellt.

## Gemeinsame Schnittstellen

Diese Begriffe sind Arbeitsvereinbarungen für E01 und die folgenden Tickets. Die konkrete Rust-Definition liegt nach E01 im Code. Kein Agent legt eigene Kopien der gemeinsamen Typen an.

| Übergabe | Inhalt und Verantwortung |
| --- | --- |
| `PlayerId`, `HexId` | Stabile Kennungen für Spieler und Felder. E02 liefert die Feldnummern. Positionen gelten relativ zum Planeten und unabhängig vom lokalen Kameraursprung. |
| `Action` | Spielerkennung, fortlaufende Eingabenummer und Wunsch wie Bewegen, Werkzeug einsetzen oder Kaufen. Der Host prüft und entscheidet. |
| `SurfaceHit` | Verursacher, Position, Form und maximal betroffene Fläche. Alle Werkzeuge und Maschinen liefern Treffer an genau eine Instanz von E06. |
| `ThawDelta` | Feld, geänderte Teilfläche, direkt freigelegte m², automatisch ergänzte m² und erstmaliger Abschluss. E06 ermittelt die Änderung, E07 bezahlt sie einmal. |
| `GameSnapshot`, `WorldDelta` | Vollständiger Host-Stand bei Beitritt und nummerierte Folgeänderungen. E11 überträgt sie, E09 und E10 zeigen sie an. E28 ergänzt die späteren Systeme. |
| Kaufauftrag | E14 zeigt Preise und leitet den Wunsch weiter. Der zuständige Fachbereich prüft Platz, Besitz oder Stufe. E07 bucht pro Auftrag genau einmal. |

**Grenze zwischen Einzelauftrag und Integration** · E11 darf mit einem vorgegebenen Weltstand arbeiten. Erst E13 verbindet den echten Atem mit Oberfläche, Konto und Netzwerk. Das gleiche Prinzip gilt für die Fahrzeugsteuerung in E20 und die konkreten Fahrzeuge in E21, E23 und E25. Die Kriterien beschreiben das erwartete Verhalten. Für die Prüftiefe gilt weiterhin [AGENTS.md](../AGENTS.md).
