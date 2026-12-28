# Eisplanet · Game-Design-Spec

> **Bindende Entscheidung 28.12.2026:** [Waldplanet (ForestSurfaceV1)](docs/waldplanet.md) ist das einzige Hauptspiel. Voxel-/Volume-Architektur als Produkt verworfen und ausschließlich historisch archiviert, kein zweiter Modus. [Altticket-Zuordnung](docs/waldplanet-ticketmigration.md), [Konzeptregal](docs/waldplanet-konzeptregal.md). Einziger aktiver Zielgraph E250, erstes Ziel E247. Keine alten Aufträge/Reste neu starten.

## Historische ursprüngliche Spielregeln (nur Konzeptquelle)

Bei Widerspruch gelten die Wald-Spezifikation und E241+. Die folgende Originalbeschreibung bleibt als Konzept- und Entwicklungshistorie erhalten; weder ehemalige Eisdicke noch frühere Abnahmeziele werden erneut beauftragt.

**Ziel** · Gemeinsam einen vollständig vereisten Planeten auftauen. Jeder freigelegte Quadratmeter bringt Geld. Jedes abgeschlossene Hexagon bringt zusätzlich einen Bonus, der mit jedem weiteren Abschluss wächst.

**Priorität** · Online-Koop für zwei Personen von Anfang an. Die gleichen Regeln sollen auch solo funktionieren. „Eisplanet“ ist eine Projektbezeichnung. Geschichte, endgültiger Titel und Look bleiben offen.

Die folgenden Abschnitte halten die vereinbarten Spielregeln fest. **Vorschlag** kennzeichnet offene Entscheidungen und Beispielwerte für Spieltests.

**Balancing** · Alle veränderlichen Werte stehen in [assets/balancing.toml](assets/balancing.toml). Die folgenden Beispiele illustrieren die ursprüngliche Kurve. Über die [Rechenhilfe](README.md#nach-einem-playtest) lassen sich Varianten ohne Spielstart vergleichen.

## Homebase und Jetpack

**Vorschlag für die Spieltests** · Eine kleine, aufgeständerte Station mit zwei Startplätzen, Werkbank und Blick aufs Eis verbindet Menü und Spiel. Bei neuen Runden und erstmaligem Beitritt startet ihr dort. Beim Fortsetzen und Rejoin bleibt die letzte sichere Position erhalten. Unter der Station bleibt jedes Stück Eis erreichbar. Die Basis erzeugt weder Flächengewinn noch Bonus.

Das Team kauft nach dem ersten Werkzeugwechsel ein Jetpack für beide. Jeder fliegt mit eigener Schubreserve, die sich am Boden erholt. Sprung halten zündet die Düsen. Kurze Flüge helfen beim Wechsel zum Nachbarfeld. Für lange Strecken lohnen sich Fahrzeuge. Schub selbst taut nichts auf.

## Das Spielgefühl vom ersten Atemzug bis zum Raumschiff

Ihr startet gemeinsam in einer beheizten Homebase. Durch das offene Tor seht ihr direkt das erste Eis. Ihr tretet hinaus, schaut auf den Boden und haucht ein kleines Guckloch ins Eis. Dann zoomt ihr auf die Planetenkarte. Euer Fortschritt ist so klein, dass ihr die Stelle nur am Spielersymbol wiederfindet.

**Der Maßstab soll am Anfang lächerlich sein. Das erste Upgrade soll schnell kommen.** Jeder Atemstoß legt sofort ein Stück Boden frei und lässt den Kontostand sichtbar steigen. Auf der Planetenkarte kann der Fortschritt noch minutenlang unter 0,01 % liegen. Deshalb zeigt das Spiel vor Ort auch die gerade freigelegten Quadratzentimeter und den Preis des nächsten Werkzeugs.

**Vorschlag für die ersten 60 Sekunden** · Die Taste gedrückt halten genügt. Pro Sekunde taut ihr einen Fleck von 10 × 10 cm auf. Nach 30 solchen Flecken auf frischem Eis reicht das Geld für Feuerstein und Stahl. Solo dauert das etwa 30 Sekunden, zu zweit an verschiedenen Stellen 15 Sekunden. Mit Feuerstein und Stahl schafft ihr dieselbe Arbeit in fünf Sekunden. Plötzlich fühlt sich ein Funke nach Hightech an.

Bei jedem großen Sprung verändert sich, worauf ihr achtet. Erst zielt ihr auf einen Fleck, dann geht ihr Bahnen, später wählt ihr die beste Fahrspur. Zum Schluss versorgt ihr mehrere Maschinen gleichzeitig und sucht vom Raumschiff aus die letzten vereisten Regionen.

**Der Vergleich, der hängen bleiben soll** · Im [Beispiel für die Leistungskurve](docs/ausruestung.md) taut das schwebende Plasma-Raumschiff in **einer Sekunde** so viel Fläche auf wie ein Spieler in **100.000 Atemzügen**. Das wären knapp 28 Stunden durchgehendes Hauchen.

## 1. Was man im Spiel tut

1. Ihr sucht euch auf der gemeinsamen Karte ein vereistes Hexagon. Ihr könnt am selben Feld arbeiten oder euch aufteilen.
2. Ihr schmelzt dort, wo euer Werkzeug auf das Eis trifft. Der Boden wird sichtbar und bleibt frei. Für die neu aufgetaute Fläche wird sofort Geld gutgeschrieben.
3. Sobald ein Feld mindestens **98 %** erreicht, taut der Rest dieses Feldes automatisch auf. Ihr erhaltet den Abschlussbonus und seht, wie viel das nächste Feld wert ist.
4. Mit dem Geld kauft ihr Ausrüstung. Später könnt ihr größere Flächen mit Fahrzeugen bearbeiten, ihre Versorgung aufbauen und Helfer einsetzen.
5. Ihr habt gewonnen, wenn alle Felder vollständig frei sind.

Schon mit zwei Feldern müsst ihr abwägen. Sucht ihr die letzten Eisflecken für den Abschlussbonus oder finanziert ihr das nächste Werkzeug schneller mit einer breiten Spur durch frisches Eis?

## 2. Fortschritt pro Hexagon

Ein Hexagon ist eine Region mit vielen einzeln schmelzbaren Stellen. Man kann Streifen, Kurven und kleine Inseln im Eis hinterlassen. Die sichtbare Fläche und die abgerechnete Fläche müssen übereinstimmen.

| Größe | Regel |
| --- | --- |
| Fortschritt eines Feldes | Freigelegte Fläche im Feld geteilt durch seine anfängliche Eisfläche |
| Abschluss | Beim ersten Erreichen oder Überschreiten von 98 % springt genau dieses Feld auf 100 %. Maßgeblich ist der ungerundete Messwert. |
| Nachbarfelder | Bleiben beim Abschluss unverändert. Nur ein direkter Treffer kann dort Eis schmelzen. Es gibt keine Kettenreaktion. |
| Über die Grenze arbeiten | Trifft ein Werkzeug beide Seiten, zählt die tatsächlich getroffene Eisfläche für jedes Feld getrennt. |
| Gesamtfortschritt | Summe aller freigelegten Flächen geteilt durch die gesamte anfängliche Eisfläche des Planeten |
| Abgeschlossene Felder | Eigener Zähler für vollständig freie Felder. Er bestimmt die Höhe des nächsten Bonus. |

**Beispiel** · Feld A liegt bei 97,9 %, Feld B bei 41 %. Ihr taut in A noch 0,1 Prozentpunkte auf. A springt auf 100 %, B bleibt bei 41 %. Auch wenn beide Spieler gleichzeitig die Schwelle erreichen, gibt es für A nur einen Abschluss.

**Vorschlag für die Anzeige** · Beim Zielen sieht man den Prozentwert des aktuellen Feldes, die Marke bei 98 % und den nächsten Bonus. Die Planetenkarte zeigt offene und abgeschlossene Felder, den gemeinsamen Gesamtfortschritt und die Position des Mitspielers. Die Anzeige darf vor dem Abschluss nicht auf 98 % aufrunden.

## 3. Geld und Abschlussbonus

**Alles kostet Geld.** Werkzeuge, Fahrzeuge, ihre Verbesserungen, Roboter, Helfer und Versorgungsbauten haben einen Kaufpreis. Die Bezahlung erfolgt automatisch beim Auftauen. Es gibt keinen Transport von Schmelzwasser und keinen Verkaufsschritt.

### Laufende Vergütung

Für jede neu freigelegte Fläche gilt `Erlös = neue Fläche in m² × Preis pro m²`. Jede Stelle zählt genau einmal. Bereits freier Boden bringt auch dann kein weiteres Geld, wenn ein zweiter Spieler, ein Fahrzeug oder ein Roboter darüberfährt.

**Vorschlag** · Auch der bei 98 % automatisch aufgetaute Rest wird zum normalen Flächensatz bezahlt. Bruchteile der Währung werden mitgeführt, damit viele kleine Treffer genauso viel einbringen wie ein großer.

### Einmaliger Bonus pro Feld

Der erste Abschluss zahlt den Grundwert. Danach steigt der Bonus mit der Zahl der bereits abgeschlossenen Hexagone auf diesem Planeten. Die Reihenfolge der Felder spielt keine Rolle.

**Vorschlag für den ersten Test** · Ein fester Geldbetrag kommt pro Abschluss hinzu. So lässt sich der nächste Bonus direkt auf der Karte anzeigen.

`Nächster Bonus = Grundwert + bereits abgeschlossene Felder × Steigerung`

| Bereits abgeschlossen | Nächstes Feld | Beispiel bei 100 Grundwert und 25 Steigerung |
| ---: | ---: | ---: |
| 0 | 1 | 100 |
| 1 | 2 | 125 |
| 2 | 3 | 150 |
| 9 | 10 | 325 |

**Beispiel für eine Abrechnung** · Zwei Felder sind fertig. Im dritten Feld mit 1.000 m² liegen 970 m² frei und sind bereits bezahlt. Ihr schmelzt weitere 10 m². Bei 980 m² greift die Abschlussregel und legt die letzten 20 m² frei. Bei 1 Geldeinheit pro m² erhaltet ihr **30 für die Fläche und 150 Bonus**, insgesamt **180**. Das nächste Feld bringt 175 Bonus.

### Geld im Koop

**Vorschlag** · Beide Spieler teilen ein Konto und die Freischaltungen. Das Startbudget reicht genau für den Kauf des ersten Werkzeugs „Atem“ für beide. Die weiteren Käufe finanziert ihr mit den Flächenerlösen und den Boni. Wer den letzten Eisfleck trifft, spielt für die Auszahlung keine Rolle.

Schließen beide gleichzeitig verschiedene Felder ab, zählen beide Abschlüsse nacheinander. Beim obigen Beispiel wären das 150 und 175 Bonus. Ein späterer Beitritt oder eine erneute Verbindung zahlt bereits abgerechnete Flächen und Boni kein zweites Mal aus.

## 4. Reihenfolge der Entwicklung

| Schritt | Entscheidende Frage |
| --- | --- |
| [Erster Koop-Test](docs/koop-test.md) | Sehen beide dieselbe Schmelzspur, denselben Feldabschluss und dieselbe Auszahlung? |
| Erste Käufe | Ist der Wechsel vom Atem zu Feuerstein und Stahl spürbar und lohnt sich der Abschluss eines fast freien Feldes? |
| [Fahrzeuge und Versorgung](docs/ausruestung.md) | Ab welcher Entfernung lohnt sich eine lokale Gasquelle oder eine neue Ladestation? |
| Automatisierung | Können Helfer bereits erschlossene Gebiete bearbeiten, während die Spieler weiterziehen? |

Preise, Geschwindigkeit und Bonuskurve lassen sich getrennt anpassen. Planetenradius und Zielgröße der Hexagone bestimmen die ungefähre Feldzahl. Die Abschlussregel gilt standardmäßig bei **98 %** und betrifft immer nur das aktuelle Feld. Für die Entwicklung gilt die [Arbeitsweise in AGENTS.md](AGENTS.md).
