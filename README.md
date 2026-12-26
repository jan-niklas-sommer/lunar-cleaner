# Eisplanet

Ihr steht zu zweit auf einem Eisplaneten. Eure erste Ausrüstung ist euer Atem. Später zieht ihr mit einem Plasma-Raumschiff breite Schneisen ins Eis, während eure Helfer selbstständig ganze Regionen auftauen.

Für jede neu freigelegte Fläche gibt es automatisch Geld. Bei **98 %** taut der Rest dieses Hexagons auf. Die Nachbarfelder bleiben unverändert. Für jedes abgeschlossene Hexagon steigt der nächste Abschlussbonus.

| Dokument | Inhalt |
| --- | --- |
| [Game-Design-Spec](GAME_DESIGN.md) | Spielablauf, 98-%-Regel, Flächenvergütung, steigender Bonus und Koop |
| [Tickets und parallele Entwicklung](tickets/README.md) | Arbeitsaufträge, Abhängigkeiten und Startauftrag für das Agententeam |
| [Balancing bearbeiten](assets/balancing.toml) | Alle Startwerte und Größen an einer Stelle |
| [Werkzeuge, Fahrzeuge und Versorgung](docs/ausruestung.md) | Alle 14 Handwerkzeuge, 5 Fahrzeuge, Automatisierung, Gas und Plasma |
| [Erster Koop-Test](docs/koop-test.md) | Umfang, Prüffälle, Cloudflare Tunnel und Umgang mit dem alten Projekt |
| [Arbeitsweise für die Entwicklung](AGENTS.md) | Blockouts, freie Assets, Open Source und minimale Tests bis kurz vor Feature Complete |

**Stand** · Der Bevy-Blockout enthält eine Eiskugel, Licht, Sternenhimmel und eine Freiflugkamera. Schmelzen, Wirtschaft und Koop sind bisher spezifiziert. Name und Geschichte bleiben offen.

## Nach einem Playtest

1. [assets/balancing.toml](assets/balancing.toml) öffnen, einen Wert ändern und speichern. Dezimalzahlen mit Punkt schreiben.
2. Im Projektordner `python tools/balancing.py` ausführen. Die [Rechenhilfe](tools/balancing.py) zeigt ohne Spielstart die grobe Feldzahl, die Zeit bis zum nächsten Werkzeug solo und zu zweit sowie die Fahrzeugleistung je Stufe. Sie braucht Python ab 3.11 und keine zusätzlichen Pakete.
3. Die Werte für den nächsten Durchgang zusammen in Git festhalten. Spielwerte in den Designtabellen sind Rechenbeispiele. Für die aktuellen Zahlen gilt die TOML-Datei.

**Beispiel** · Ist der Feuerstock zu spät erreichbar, unter `[werkzeuge]` seinen Preis von `0.30` auf `0.20` setzen. Bei den übrigen Startwerten sinkt die Wartezeit von 30 auf 20 Sekunden solo und von 15 auf 10 Sekunden zu zweit. Der Atem bleibt genauso schwach.

Der Blockout liest aktuell nur `welt.radius_m` beim Start aus dem Projektordner. Der Radius steht im Fenstertitel. Die Kamera startet proportional weiter weg, sodass die Kugel zunächst gleich groß im Bild wirkt. Die restlichen Werte werden mit den jeweiligen Spielsystemen angebunden.
