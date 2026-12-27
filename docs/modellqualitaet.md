# Modellqualität und Sichtabnahme

Gilt für eigene und importierte Modelle, prozedurale Geometrie und spätere Änderungen. Ziel ist eine glaubwürdige Konstruktion, die auch aus der Nähe und in Bewegung funktioniert. Ein Modell bleibt offen, solange sichtbare Baufehler bestehen oder seine Sichtprüfung fehlt.

## Erst die Konstruktion klären

1. Vor dem Modellieren eine passende Konstruktionsreferenz betrachten. Silhouette, tragende Teile, Griffpunkte, Materialwechsel und Bewegungsraum festlegen. In der Übergabe die Referenz und die prägende Konstruktionsentscheidung nennen.
2. Zuerst Proportion und Lastpfad aufbauen. Wo sitzt das Gewicht, was trägt die Baugruppe, wie bewegen sich die Teile? Erst danach Fasen, Bedienelemente und kleine Details ergänzen. Auch stilisierte Formen brauchen plausible Wandstärken.
3. Jede sichtbare Verbindung bewusst lösen. Ein angeformter Griff geht mit einem modellierten Radius in die Schale über. Ein angeschraubter Griff braucht eine passende Auflage und Befestigung. Ein beweglicher Griff braucht Achse, Lager und Freiraum. Aufgesteckte Grundformen, schwebende Anbauten und Rohre, die einfach durch geschlossene Wände laufen, fallen bei der Abnahme durch.

## Flächen und Übergänge

- Durchgehende Körper mit gemeinsamer Kontur und sauberer Topologie ausarbeiten. Nach Booleans Schnittreste, Innenflächen, dünne Splitter und doppelte Vertices bereinigen. Absichtlich getrennte Baugruppen mit passender Fuge, Einfassung oder Dichtung erhalten. Verdecktes Einstecken in eine Buchse ist sinnvoll.
- Kanten nach Werkstoff und Maßstab fasen. Glatte Übergänge im Streiflicht auf Dellen und wandernde Glanzbrüche prüfen. Harte Kanten, Normalen, UV-Nähte, Tangenten und Flächenausrichtung nach dem Export kontrollieren. Auch Rückseite, Unterboden und sichtbare Öffnungen ausarbeiten.
- Keine deckungsgleichen Flächen. Unter Verkleidungen überflüssige Flächen entfernen, Öffnungen ausschneiden und Glas in eigene Falze setzen. Markierungen möglichst ins Material integrieren. Ein winziger Positionsversatz kann in der Ferne wieder flimmern. Blockout und fertiges Modell nie gleichzeitig zeichnen.
- Drehpunkte in die tatsächlichen Lager legen. Den ganzen Bewegungsweg einschließlich Zwischenstellungen, kombinierter Bewegungen und Anschläge freihalten. Bei Durchdringungen zuerst Geometrie, Aufnahmen oder Bewegungsbahnen korrigieren. Kameratricks dürfen keine fehlerhaften Verbindungen kaschieren.

## Kurze Sichtabnahme pro Modell

- Im importierten Bevy-Modell einmal langsam rundherum und in flachem Licht über kritische Nähte fahren. Nahansicht, normale Spielentfernung und Fernsicht mit bewegter Kamera prüfen. Auf flackernde Flächen, offene Spalten, durchscheinende Rückseiten und sichtbare LOD-Sprünge achten. Bei Planetenkontakt auch fern vom Startpunkt prüfen.
- Bewegliche Baugruppen einmal durchfahren und an der engsten Stelle anhalten. Relevante Ego-, Partner- und Fahrzeugansichten prüfen. Kontaktflächen dürfen weder sichtbar schweben noch durch andere Oberflächen schlagen.
- Pro Modell eine Übersichts- und eine Detailansicht des kritischsten Anschlusses in der Übergabe zeigen oder verlinken. Für Bewegung genügt eine kurze Aufnahme oder Bildfolge der kritischen Stellungen. Varianten dürfen auf einen Kontaktbogen. Keine großen Rohvideos ins Repository legen.
- Sichtbare Fehler beheben und die betroffene Stelle erneut ansehen. Bei fehlender Darstellungs- oder Prüfoption die offene Ansicht konkret nennen und das Ticket offen lassen. Ein erfolgreicher Import allein belegt keine optische Qualität.

### LOD-/Impostor-Wechsel

Harte sichtbare Detailstufenwechsel sind keine Qualitätsfreigabe. Bestehende Dither-/Crossfade-Übergänge (oder bei zusammenhängenden Oberflächen echte nahtlose Geomorphs) wiederverwenden; stabile Weltanker, Kontaktflächen, Schatten und Materialidentität dabei erhalten. Unsichtbare Ladefenster, Doppelsilhouetten, sichtbare Pops und unnötige dauerhafte Doppelrenderkosten vermeiden. Systemübergreifende Nachprüfung und Restumsetzung: [E239](../tickets/E239.md).
