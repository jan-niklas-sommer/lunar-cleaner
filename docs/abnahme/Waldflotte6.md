# Waldflotte 6 · Vorrang für Dächer und Bäume

**28. Dezember 2026** · Windows-Gesamtprobe `56d7cf6e`, Fahrzeugcode `9986d899`. In [Waldflotte 5](Waldflotte5.md) räumte die Front während der Gebäudesuche weiter den Boden. Bäume fehlten in der Zielwahl und der Zielkreis verdeckte beim manuellen Zielen einen Teil der Dachkante.

## Probefahrt

1. Im entpackten Ordner `Gesamtprobe-Start.cmd` öffnen und ins Fenster klicken. Am Hof mit **3** den Unimog oder mit **4** das Hovercraft wählen.
2. In Reichweite eines verschneiten Hauses und eines Baums **M** drücken. Verschneite Dächer und Baumkronen haben Vorrang. Die Front pausiert. Der Blick bleibt frei beweglich. Hinter einer Mauer verdeckte Stellen sollen keine Treffer erhalten.
3. Sobald die erreichbaren Stellen frei sind, räumt das Dachgerät den Boden ringsum vom Fahrzeug nach außen. Bei neu auftauchendem Dach- oder Baumschnee wechselt es wieder nach oben.
4. Noch einmal **M** drücken. Den kleinen roten Punkt mit der Maus auf eine Dachkante führen und die linke Maustaste halten. Mit **V** zur Zieloptik wechseln. Die Front bleibt in Fahrtrichtung. **X** schaltet die Wärme aus.

## Umsetzung

Die [Zielwahl](../../src/forest_planet/fleet/houses.rs) kombiniert Gebäudeflächen mit den [Schneeauflagen](../../src/forest_planet/fleet/trees.rs) aktuell geladener Nadelbäume, Laubbäume und Birken. Gras und niedriger Bewuchs blockieren den Bodenmodus nicht. Pro Suchdurchlauf werden zunächst verschiedene Objekte berücksichtigt. Die Suche setzt sich bei verdeckten Stellen über mehrere Durchläufe fort. Die Automatik hält ein ergiebiges Ziel, bevorzugt kurze Schwenks und prüft während der Bodenarbeit weiter auf neue Ziele. Beim Schwenk durch eine Lücke erhält der Boden keine Wärme für einen anvisierten Baum. Die [Dämpfung und Kameraführung](Waldflotte5.md) bleiben erhalten.

Die [Zielanzeige](../../src/forest_planet/fleet/art.rs) verwendet den ersten Kontakt des geraden Dachstrahls. Bei freier Sicht ins Leere liegt der Punkt am Reichweitenende. Der helle Kern, die rote Fläche und der dunkle Rand bilden einen zusammenhängenden Punkt von ungefähr zwölf logischen Bildpunkten Durchmesser. Die Projektion berücksichtigt Blickwinkel und Entfernung. Der Punkt ist nur im manuellen Modus an beiden Dachgeräten sichtbar. Die Darstellung des senkrechten UFO-Strahls bleibt erhalten.

## Technische Prüfung

- [44 Rust-Tests und 9 Python-Tests](Waldflotte6/Logik.txt) bestanden. Die [Baumprobe](../../src/forest_planet/fleet/trees_test.rs) prüft eine echte Schneekappe im Kontaktsystem, den Wechsel vom Boden zur Krone und zurück, den ersten Treffer vor dem Boden, wiederholte Wärmeimpulse und die Abrechnung ohne Bodengutschrift. Die [Hausprobe](../../src/forest_planet/fleet/houses_test.rs) prüft ein geladenes Dach und eine blockierende Wand.
- Der Test für den Zielpunkt prüft die Geometrie, Deckkraft und projizierte Größe. Für die optische Beurteilung die Dachkante vor Schnee und dunkler Wand im Stand und während des Schwenks mit aktivem Strahl vergleichen.

## Windows-Paket

`Eisplanet-Test-56d7cf6e.zip` entpacken und im Ordner `Gesamtprobe-56d7cf6e` den Starter öffnen. Er nutzt die relativen Pfade des Pakets und startet `forest_planet_global_play.exe --gesamtprobe --fahrzeuge --probefahrt` ohne Karrierespeicherung. Details und Prüfsummen liegen im Paket unter `package-proof.json`. Die Anleitung liegt daneben in `Fahrzeuge.txt`.

- Mit `cargo build --locked --offline --example forest_planet_global_play -j 1` aus dem sauberen Integrationsstand erstellt. SHA-256 der EXE `9C3AC0E8108AA568431C63EB5E77B8F2E74EC1110787429939385D3CA99D4C11`.
- 661 Laufzeitdateien mit 370.706.434 Byte gegen den Git-Stand und die Paketliste geprüft. Die 44 freigegebenen Naturfamilien mit 132 Detailstufen entsprechen der Auswahl aus Waldflotte 5. Keine Änderung der Balancing-Datei.
- ZIP vollständig auf Lesbarkeit geprüft. Die entpackten Inhalte von EXE, Starter und Assetliste stimmen mit den Prüfsummen des Pakets überein. SHA-256 des Archivs `3ca2578d845896d3dd6c364a76028570885f115b0d449c34c46ad7fd55954769`.

**Ausstehend** · Die neue Windows-Probe wurde für den Beta-Test vorbereitet. Keine neue GPU-Sitzung, keine Bildabnahme und kein Zwei-PC-Nachweis. E273 und E284 bleiben offen. Playtest-Feedback ausstehend.
