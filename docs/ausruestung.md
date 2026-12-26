# Werkzeuge, Fahrzeuge und Versorgung

[Zur Game-Design-Spec](../GAME_DESIGN.md)

Die Tabellen sind Beispiele für das angestrebte Spielgefühl. Für neue Playtests nur [balancing.toml](../assets/balancing.toml) ändern. Die [Rechenhilfe](../README.md#nach-einem-playtest) berechnet die aktuellen Leistungswerte und Kaufzeiten.

Alle Anschaffungen und Verbesserungen kosten Geld. Die Einnahmen stammen aus neu aufgetauter Fläche und den Abschlussboni. **Handwerkzeuge funktionieren ohne Nachladen. Fahrzeuge müssen versorgt werden.** Die Infrastruktur wird deshalb erst mit den Fahrzeugen wichtig.

## 1. Handwerkzeuge

**Vorschlag für die Leistungskurve** · Die Werte zeigen, wie viel frisches Eis ein Spieler im Schnitt pro Sekunde freilegt. Bei Schüssen zählt die Zeit zwischen zwei Treffern mit. Überlappungen, Abschlussboni und die automatisch aufgetauten Reste sind aus dem Vergleich herausgerechnet.

| Stufe | Werkzeug | m²/s | So spielt es sich |
| ---: | --- | ---: | --- |
| 1 | Atem | 0,01 | Einen Fleck von 10 × 10 cm freihauchen. |
| 2 | Feuerstock mit Reibung | 0,06 | Durch Reiben Glut erzeugen und einen Punkt erhitzen. |
| 3 | Feuerzeug | 0,18 | Eine kleine, gleichmäßige Flamme über das Eis führen. |
| 4 | Sturmfeuerzeug | 0,45 | Mit einer kurzen, gebündelten Flamme gezielt Eiskanten bearbeiten. |
| 5 | Bunsenbrenner | 1 | Einen schmalen, längeren Flammenstrahl führen. Eine Sekunde ersetzt 100 Atemzüge. |
| 6 | Unkrautbrenner | 2,5 | Beim Gehen eine breite Bahn freilegen. |
| 7 | Doppelte Unkrautbrenner | 5 | Zwei Bahnen gleichzeitig freilegen. |
| 8 | Flammenwerfer | 10 | Einen breiten Feuerkegel über eine Fläche schwenken. |
| 9 | Großer Flammenwerfer | 20 | Mit einem längeren und breiteren Kegel große Eisflächen bearbeiten. |
| 10 | Lava-Gun | 35 | Mit einem dünnen, durchgehenden Lavastrahl lange Linien ziehen. |
| 11 | Lavawerfer | 60 | Lavabälle werfen, die am Einschlag eine Fläche auftauen. |
| 12 | Plasmapistole | 100 | Einzelne Plasmaschüsse abgeben. |
| 13 | Plasmagewehr | 200 | Dieselben Schüsse wie die Pistole mit doppelter Kadenz abgeben. |
| 14 | Plasmawerfer | 400 | Alle zwei Sekunden einen großen Plasmaball auf 800 m² Eis schießen. |

Auch Gas-, Lava- und Plasma-Handwerkzeuge brauchen weder Tank noch Ladestation. Die Stärke eines Werkzeugs kann sich über Breite, Reichweite, Flächeneffekt oder Schussfolge verändern.

**Vorschlag für das erste Upgrade** · Der Feuerstock kostet den Erlös aus 0,30 m². Bei einem Flächensatz von 1 Geldeinheit pro m² bringt jeder Atemstoß 0,01 ein und der Stock kostet 0,30. Das Team kann ihn vor dem ersten Hexagonabschluss kaufen. Der erste Bonus bleibt dadurch eine zusätzliche Belohnung.

## 2. Fahrzeuge

Jedes Fahrzeug erhält zwei getrennte Verbesserungen mit **je drei Stufen** für **Auftaubreite** und **Geschwindigkeit**. Jede Stufe kostet Geld.

| Fahrzeug | Aufgabe | Besondere Regel |
| --- | --- | --- |
| Transport-G-Klasse | Transport am Boden | Frühe Überlandfahrten |
| Transport-Cessna | Lufttransport | Weite Strecken über vereiste Gebiete überbrücken |
| Unimog | Erste motorisierte Flächenarbeit | Flammenwerfer an der Front |
| Flammenwerfer-Hovercraft | Schwebend Flächen bearbeiten | Mit Flammenwerfern auftauen |
| Plasma-Raumschiff | Großflächiges Auftauen und schnelles Verlegen | Nur im Schwebemodus auftauen. Im Flugmodus ausschließlich den Standort wechseln. |

**Vorschlag für die Eskalation** · Der Unimog wird schon in der Flammenwerferphase bezahlbar, das Hovercraft in der Lavaphase. So fährt eine Person bereits breite Bahnen, während die andere mit der Handwaffe die Ränder bearbeitet. Später übernimmt ein Helfer dieselbe Maschine.

| Fahrzeug auf frischem Eis | Beispiel für Breite × Geschwindigkeit | m²/s | Atemzüge pro Sekunde ersetzt |
| --- | ---: | ---: | ---: |
| Unimog | 5 m × 8 m/s | 40 | 4.000 |
| Hovercraft | 10 m × 16 m/s | 160 | 16.000 |
| Ausgebautes Plasma-Raumschiff im Schwebemodus | 50 m × 20 m/s | 1.000 | 100.000 |

**„Das waren 100.000 Atemzüge.“** Diese Einblendung könnte nach der ersten Sekunde im Raumschiff erscheinen. Die Zahl ergibt sich aus der wirklich freigelegten Fläche. Wer über eine alte Spur fliegt, sieht entsprechend weniger.

**Offen** · G-Klasse und Cessna sind als Transportfahrzeuge beschrieben. Was ihre Auftaubreite verbessert, muss noch festgelegt werden. Ein möglicher Ansatz wäre ein nachrüstbares Auftaugerät. Bis dahin bleibt die Vorgabe der drei Stufen für beide Werte bestehen.

## 3. Versorgung

| Netz | Aufbau | Entscheidung für die Spieler |
| --- | --- | --- |
| Gas | Gasquelle anzapfen, Pipeline verlegen und Fahrzeuge betanken | Die bestehende Leitung verlängern oder nach einem näheren Gasfeld suchen? |
| Plasma | Solarzellen bauen, an einen Akku anschließen und Fahrzeuge aus dem Akku laden | Wo sollte der nächste Akku stehen, damit das Raumschiff kurze Ladewege hat? |

Beim Auftauen werden gelegentlich **Gasfelder** frei. Ein freigelegtes Gasfeld lässt sich anzapfen und wird zum lokalen Ausgangspunkt für weitere Leitungen. So kann das Team in einem neuen Gebiet arbeiten, ohne eine Pipeline quer über den Planeten ziehen zu müssen.

**Vorschlag für den Einstieg** · Beim Kauf des ersten Gasfahrzeugs ist eine erste Gasquelle bekannt. Weitere Gasfelder entdeckt ihr beim Freischmelzen. So hängt der erste Einsatz des Unimogs nicht von einem Zufallsfund ab.

**Noch offen** · Welche Versorgung die Transportfahrzeuge und Roboter benötigen, wie das Tanken vor Ort funktioniert und ob neben dem Bau auch der laufende Verbrauch Geld kostet.

## 4. Automatisierung

| Anschaffung | Aufgabe |
| --- | --- |
| Kleiner Flammenwerfer-Roboter | Fährt selbstständig Bahnen wie ein Mähroboter. Seine Form soll als eigenständige Maschine für den Eisplaneten erkennbar sein. |
| Großer Flammenwerfer-Roboter | Bearbeitet größere Flächen selbstständig. |
| Fahrzeughelfer | Übernimmt ab dem Unimog ein vorhandenes Fahrzeug und taut damit automatisch auf. Das gilt auch für das Hovercraft und das Plasma-Raumschiff. |

Auch bei automatischer Arbeit gelten die gleichen Regeln für Vergütung, Feldabschluss und Fahrzeugversorgung. Ein Helfer kann das Plasma-Raumschiff im Flugmodus verlegen und muss zum Auftauen in den Schwebemodus wechseln.

**Vorschlag für einen späteren Koop-Test** · Eine Person fährt den Unimog, die andere legt die Pipeline zu einem gerade entdeckten Gasfeld. Sobald das Gebiet versorgt ist, übernimmt ein Helfer den Unimog. Beide Spieler können gemeinsam das nächste Gebiet erschließen.
