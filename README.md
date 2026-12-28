# Eisplanet

> **Einziges Hauptspiel:** [Waldplanet (ForestSurfaceV1)](docs/waldplanet.md) ist die verbindliche aktuelle Richtung. Die dicke Voxel-Eiskugel wurde als Produkt verworfen; alter Stand und frühere Spielregeln unten sind historisch, keine zusätzliche Spielwelt. [Aktiver Ticketplan E250](tickets/README.md), [240 Altentscheidungen](docs/waldplanet-ticketmigration.md), [Konzeptregal](docs/waldplanet-konzeptregal.md). E265/E271 liefern den getesteten normalen Wald-Startpfad; bis dahin sind alte Startbefehle nur Legacy-Referenzen.

## Historischer Prototyp (Archivbeschreibung)

Ihr steht zu zweit auf einem Eisplaneten. Eure erste Ausrüstung ist euer Atem. Später zieht ihr mit einem Plasma-Raumschiff breite Schneisen ins Eis, während eure Helfer selbstständig ganze Regionen auftauen.

Für jede neu freigelegte Fläche gibt es automatisch Geld. Bei **98 %** taut der Rest dieses Hexagons auf. Die Nachbarfelder bleiben unverändert. Für jedes abgeschlossene Hexagon steigt der nächste Abschlussbonus.

| Dokument | Inhalt |
| --- | --- |
| [Game-Design-Spec](GAME_DESIGN.md) | Spielablauf, 98-%-Regel, Flächenvergütung, steigender Bonus und Koop |
| [Tickets und parallele Entwicklung](tickets/README.md) | Arbeitsaufträge, Abhängigkeiten und Startauftrag für das Agententeam |
| [Balancing bearbeiten](assets/balancing.toml) | Alle Startwerte und Größen an einer Stelle |
| [Werkzeuge, Fahrzeuge und Versorgung](docs/ausruestung.md) | Alle 14 Handwerkzeuge, 5 Fahrzeuge, Automatisierung, Gas und Plasma |
| [Erster Koop-Test](docs/koop-test.md) | Umfang, Prüffälle, Cloudflare Tunnel und Umgang mit dem alten Projekt |
| [Arbeitsweise für die Entwicklung](AGENTS.md) | Qualitätsziele, freie Assets, parallele Arbeit und Abnahme im Spiel |

**Ausbau** · [E32–E68](tickets/README.md) planen Modelle, Lunex-Menüs, Bewegung, Sound und Effekte. Stufe zwei wird Feuerstein und Stahl. Im aktuellen Build heißt sie noch Feuerstein und Stahl.

**Blockout** - Alle 31 ursprünglichen Entwicklungstickets sind implementiert und fachlich geprüft. Der Blockout umfasst Spielsteuerung, Schmelzflächen, Teamkonto, Shop, 14 Werkzeuge, fünf Fahrzeuge, Gas- und Stromversorgung, Roboter und Helfer, Karte, Sieg, Solo-/Koop-Menü und optionalen lokalen Spielstand. Die reguläre vollständige manuelle Spielrunde, das Balancing im langen Spiel und der Test auf zwei physischen Rechnern sind weiterhin separat abzunehmen. Siehe [Spielablauf und Abnahme](docs/spielablauf.md) sowie [Playtest-Bericht](docs/playtest.md).

## Nach einem Playtest

1. [assets/balancing.toml](assets/balancing.toml) öffnen, einen Wert ändern und speichern. Dezimalzahlen mit Punkt schreiben.
2. Im Projektordner `python tools/balancing.py` ausführen. Die [Rechenhilfe](tools/balancing.py) zeigt ohne Spielstart die grobe Feldzahl, die Zeit bis zum nächsten Werkzeug solo und zu zweit sowie die Fahrzeugleistung je Stufe. Sie braucht Python ab 3.11 und keine zusätzlichen Pakete.
3. Die Werte für den nächsten Durchgang zusammen in Git festhalten. Spielwerte in den Designtabellen sind Rechenbeispiele. Für die aktuellen Zahlen gilt die TOML-Datei.

**Beispiel** · Ist der Feuerstein und Stahl zu spät erreichbar, unter `[werkzeuge]` seinen Preis von `0.30` auf `0.20` setzen. Bei den übrigen Startwerten sinkt die Wartezeit von 30 auf 20 Sekunden solo und von 15 auf 10 Sekunden zu zweit. Der Atem bleibt genauso schwach.

Die Spielwerte werden beim Start aus `assets/balancing.toml` geladen und typisiert geprüft. Im Koop übernimmt der Gast den Balancing-Stand des Hosts. Für einen ersten Einzelstart im Projektordner `cargo run -- --solo` verwenden; weitere CLI- und Koop-Schritte stehen in [der Testanleitung](docs/koop-test.md).

## Spielstände
In einer Solo- oder Hostrunde über **Escape → Spielstand speichern/ersetzen** speichern. Im Hauptmenü **Spielstand solo laden** oder **Spielstand hosten** wählen. Nur ein ausdrückliches Speichern ersetzt den lokalen Speicherplatz; Einladungscodes und Tunnel bleiben sitzungsgebunden. [Details und CLI](tickets/E31.md).
