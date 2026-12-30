# Frostspuren auf dem Waldplaneten

**Ein kurzer Puls im Spiel, eine aufklappbare Seite in der Weltkarte und eine Lupe bis zur einzelnen Frostzelle.** Die Hilfe zeigt, wohin sich ein genauer Blick lohnt. Bewegung und Werkzeug bleiben in der Hand des Spielers.

![Frostspuren im bestehenden Feldbuch](belege/04-feldbuch.png)

[Zielzelle freischmelzen](belege/zelle/zielen.mp4) · [Karte und Route](belege/bedienung.mp4) · [Eiszapfen an der Hütte](belege/objekt.mp4) · [Prüfprotokoll](abnahme.md) · [Technik und Kosten](technik.md) · [Übergabe an Lasses Dot](uebergabe.md)

## Spielen

Im eigenen Checkout des Branches `feature/wald-restscanner` mit der Rust-, Bevy- und Python-Umgebung des Spiels ausführen.

```powershell
python -B tools/restscanner/play.py
```

Der erste Aufruf stellt die geprüften Feldbuch-Assets bereit und baut das Entwicklungsbeispiel. Der Start erfolgt über den vorhandenen [E247-Einstieg](../../examples/forest_planet_global_play.rs) in einem frischen Compact-Solospiel. Der Starter legt dafür unter `~/.eisplanet-restscanner/` einen neuen privaten Ordner an. Vorhandene Spielstände bleiben unberührt.

1. Im Feldbuch **Solo spielen** wählen. Falls die Größenauswahl erscheint, die Welt mit **Welt erstellen** starten. Nach dem Laden mit der linken Maustaste ins Spiel klicken.
2. Nach unten auf weißen Boden in Reichweite schauen, die linke Maustaste für einen Atemstoß halten und wieder loslassen. **V** zeigt für wenige Sekunden genau eine Peilung. Die Anzeige folgt der bestätigten Oberfläche.
3. **M** öffnet die bekannte Weltkarte. Den Reiter **Frostspuren** anklicken oder **V** drücken. Die aktuelle Zeile, die Nummer auf der Karte und die spätere Peilung gehören zusammen.
4. Eine Bodenzeile auswählen, **Z** drücken und die Kante betrachten. Weiß steht für vollen Frost, Blau für einen Rest und Grün für freien Boden. Ein Klick auf Frost wählt genau eine Zelle. Auch ein Wert von **1/255** bleibt ein Ziel. Freie Stellen ändern die Auswahl nicht.
5. Mit **M** oder **Esc** schließen. Den Ring mit der Maus ins Fadenkreuz bringen und selbst einen Atemstoß abgeben. Bei **Am Rand ansetzen** liegt der Ring auf einer erreichbaren Kante, deren Werkzeugspur die ausgewählte Zelle einschließt. Bei **Winkel wechseln** oder **Näher herangehen** den Standpunkt ändern und erneut mit **V** prüfen.

## Bedienelemente

| Eingabe bei Standardbelegung | Wirkung |
| --- | --- |
| **V** zu Fuß | Puls mit Abstand und einer Peilung. Außerhalb des Bilds zeigt der Pfeil die Richtung. |
| **M**, dann **V** oder Reiter anklicken | Zwischen regulärer Weltkarte und Frostspuren wechseln. |
| **Pfeiltasten**, Zeile, Zahl oder Blätterpfeil | Einen der bis zu zwölf Vorschläge wählen. Je vier sind sichtbar. |
| **Tab** | Reste zuerst, Nächste zuerst oder nur Objekte. In der Fernansicht stehen nur Bodenziele zur Verfügung. |
| **N** | Nahbereich und Weitblick wechseln. Die aktuellen Radien kommen aus dem Balancing. |
| **Z** | Boden unter der Lupe betrachten oder zur Übersicht zurückkehren. Die Mitte zeigt auf eine tatsächlich gefrorene Zelle. |
| **Linksklick in der Lupe** | Den Frostwert unter der Maus lesen und die Zielzelle auswählen. Beim Schließen peilt der Puls diese Zelle an. Die Kamera lässt sich weiterhin frei steuern. |
| **R** | Für die lokale Übersicht einen vorläufigen Fußweg mit bis zu vier Stationen prüfen oder ausblenden. Die angezeigte Strecke folgt der eingezeichneten Reihenfolge. |
| **O** | Standort, bestehende Karten-Wegmarke, nächstes Dorf mit Restfläche und einen gesicherten Fernfund durchschalten. Nicht verfügbare Ansichten entfallen. |

Die Karte folgt der Belegung aus [E294](../../tickets/E294.md). Ist **V** bereits für eine aktive Aktion belegt, bleibt diese erhalten und die Maus öffnet den Reiter. Die Demo unterstützt Maus und Tastatur. Die Menü-, Karten- und Werkzeugsperren des Spiels gelten weiter.

## Was die Angaben bedeuten

- **Frostrest** bezeichnet einen zusammenhängenden Ausschnitt in einer bereits bearbeiteten Bodenkachel. **Zielzelle** ist der von Hand gewählte Teil davon. Die Zeile ersetzt die Zusammenfassung des jeweiligen Sektors. Die Sektorfläche unten enthält diesen Teil bereits.
- **Zielzelle frei** beendet die laufende Peilung, sobald der bestätigte Wert dieser Zelle 0 erreicht. Das gilt auch bei einem Treffer des Mitspielers. Solange die Zelle Frost trägt, bleibt sie bei benachbarten Änderungen ausgewählt.
- **Zeit** ist die ideale reine Werkzeugzeit bei vollständiger Trefferausnutzung. Laufweg, Streuverlust und Versorgung können den tatsächlichen Aufwand erhöhen. Ohne bestätigtes Werkzeugprofil erscheint keine erfundene Dauer.
- **Bäume, Pflanzen und Gebäude** erscheinen nach einer echten Ersttrefferprüfung am geladenen Modell. Angezeigt wird der verbleibende Belag an diesem Punkt. Ein verdecktes Dach oder die Rückseite eines Baums kann einen anderen Blickwinkel erfordern. Die Hilfe bescheinigt keinem Objekt vollständige Freiheit von Frost. Für einen Versuch mit Atem bis auf einen halben Meter an einen tief hängenden Ast oder Eiszapfen herangehen, auf den Belag schauen und **V** drücken.
- **Dorf und Planet** zeigen die vorhandene Restfläche des Spiels. Auch nach dem Abschlussbonus können noch Ziele vorhanden sein. Eine leere Trefferliste beschreibt nur den geprüften Ausschnitt.
- **Weg unsicher** bedeutet, dass der Vorschlag bereits Gelände und verfügbare Hindernisse berücksichtigt, aber vor Ort geprüft werden muss. Bei fehlender Grundlage entfällt er. Eine Fernpeilung ist keine Aussage über Begehbarkeit.

![Ziel zwischen freiem Boden und Eis](belege/05-ziel.png)

![Vier geprüfte Wegabschnitte als vorsichtiger Vorschlag](belege/06-route.png)

![Ein einzelner Puls auf dem Ast am Nadelbaum](belege/baum/10-objektpuls.png)
