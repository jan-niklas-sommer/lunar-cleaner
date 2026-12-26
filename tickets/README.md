# Eisplanet · Aufträge für parallele Entwicklung

## Ausbau ab E32

**[E61](E61.md)** ist die erste gemeinsame Runde mit neuen Menüs, Bewegung, Händen, Funken und Ton. **[E62](E62.md)** umfasst den gesamten Ausbau. E01–E31 bilden den bestehenden Blockout.

Mit vier Plätzen startet die Integration mit [Lunex](E33.md), parallel laufen [Feuerstein und Stahl](E32.md), [Sprung](E38.md) und [Modellimport](E40.md). Den ersten freien Platz bekommt [Audio](E48.md). [Eis](E52.md) und [Maschineneffekte](E54.md) können bei mehr Plätzen sofort starten. Bei Verzögerungen in Lunex die unabhängigen Pakete weiterziehen.

Der Hauptagent integriert gemeinsame Dateien wie main.rs, Moduldeklarationen, Host-Protokoll, Balancing und Eventanbindungen bei jeder Übergabe. Fachagenten liefern dafür die benötigten Änderungen als Übergabenotiz. Neue Module gehören in den laufenden Spielablauf. Für Modellaufträge ist der bestehende Blockout die Maßvorlage und der Fallback.

**Motorensound** · [E63](E63.md) mit [Firing Order](https://github.com/Meenic/firing-order) kann sofort starten. Danach die drei Profilpakete parallel vergeben. E67 verbindet die Wiedergabe mit dem Mixer. Mit `python tools/tickets.py --ziel E68` nur diesen Bereich samt Voraussetzungen abrufen. E62 bleibt die Gesamtabnahme.

**Modellaufträge** · [Konstruktions- und Sichtabnahme](../docs/modellqualitaet.md) bei der Vergabe mitgeben. Pro Modell übernimmt ein Agent die gesamte Baugruppe bis zur geprüften Integration.

## Auftrag zum Kopieren

> Arbeite nach AGENTS.md bis E61. Nutze python tools/tickets.py --ziel E61 und pro Ticket einen eigenen Worktree. Verteile unabhängige Tickets parallel, integriere laufend und besetze freie Plätze neu. Benenne offene Spieltests ausdrücklich.

Für den gesamten Ausbau E61 an beiden Stellen durch E62 ersetzen.

| Ticket | Braucht |
| --- | --- |
| [E32 · Feuerstein und Stahl statt Feuerstock](E32.md) | E15 |
| [E33 · Lunex unter Bevy 0.20 und bedienbare Komponenten](E33.md) | E12 |
| [E34 · Hauptmenü, Fortsetzen und Koop ohne Umwege](E34.md) | E33 E31 |
| [E35 · Shop mit greifbarem Leistungsgewinn](E35.md) | E33 E32 |
| [E36 · HUD, Interaktionen und Karte](E36.md) | E33 |
| [E37 · Pause, Einstellungen und sicheres Verlassen](E37.md) | E33 E48 |
| [E38 · Springen auf der Kugel im Koop](E38.md) | E29 |
| [E39 · Präzises Laufen, Sprinten und Landen](E39.md) | E38 |
| [E40 · Modellstil und Import in Bevy](E40.md) | E29 |
| [E41 · Spielerfigur und Hände in der Egoperspektive](E41.md) | E40 |
| [E42 · Vom Atem bis zum Doppelbrenner](E42.md) | E40 E32 |
| [E43 · Flammenwerfer, Lava und Plasma](E43.md) | E40 |
| [E44 · Geländewagen und Propellerflugzeug](E44.md) | E40 |
| [E45 · Unimog, Hovercraft und Plasma-Raumschiff](E45.md) | E40 |
| [E46 · Roboter und sichtbare Fahrzeughelfer](E46.md) | E40 |
| [E47 · Gasfelder, Leitungen, Solarzellen und Speicher](E47.md) | E40 |
| [E48 · Audiomixer und gemeinsame Klangereignisse](E48.md) | E29 |
| [E49 · Lunex-Menüs hörbar bedienen](E49.md) | E48 E33 |
| [E50 · Vom Atem bis zum Plasmawerfer hörbar eskalieren](E50.md) | E48 E32 |
| [E51 · Schritte, Sprünge und Versorgung vertonen](E51.md) | E48 E39 |
| [E52 · Eis bricht auf und dampft an der Schmelzkante](E52.md) | E29 |
| [E53 · Werkzeuge mit Funken, Flammen und Plasma inszenieren](E53.md) | E29 E32 |
| [E54 · Maschinen und Versorgungsnetze in Bewegung zeigen](E54.md) | E29 |
| [E55 · Hexabschluss, steigenden Bonus und Sieg feiern](E55.md) | E48 E52 |
| [E56 · Planet, Licht und freigelegter Boden](E56.md) | E40 E52 |
| [E57 · Koop-Pings für Restflächen und Tankstellen](E57.md) | E36 |
| [E58 · Die erste Minute ohne Tutorialfenster](E58.md) | E35 E36 E49 E50 E52 |
| [E59 · Animationen und Werkzeuggefühl](E59.md) | E39 E41 E42 E43 E53 |
| [E60 · Letztes Feld und gemeinsamer Rückblick](E60.md) | E36 E55 |
| [E61 · Erste spielbare Ausbaurunde](E61.md) | E34 E37 E58 E59 |
| [E62 · Ausbau gemeinsam abnehmen](E62.md) | E61 E44 E45 E46 E47 E51 E54 E56 E57 E60 E30 E68 |
| [E63 · Firing Order als Klangquelle integrieren](E63.md) | E29 |
| [E64 · G-Klasse und Unimog mit eigenem Motorcharakter](E64.md) | E63 |
| [E65 · Cessna und Hovercraft mit Propellerlast](E65.md) | E63 |
| [E66 · Plasmaschiff mit hörbarem Moduswechsel](E66.md) | E63 |
| [E67 · Drehzahl, Last und räumliche Motorwiedergabe](E67.md) | E48 E63 |
| [E68 · Motoren im Fahrbetrieb abmischen und gegenhören](E68.md) | E64 E65 E66 E67 E51 |

## Archiv · Blockout E01–E31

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
