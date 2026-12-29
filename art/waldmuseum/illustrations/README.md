# Zeichnungen für das Waldmuseum

Die sieben Fundfamilien folgen dem [E200-Katalog](../../../assets/studio/discoveries/proof/contact-sheet.webp). Die gezeichneten Formen und Details richten sich nach den [Cozy-Modellen](../../claude-cozy/discoveries/review/uebersicht.jpg), die Farbgebung nach [Glütchens Feldbuch](../../../docs/studio/cozy/README.md). Alle Linien, Farbflächen, Schraffuren und Pflanzen sind neue, frei bearbeitbare Vektoren für Eisplanet. Es gibt keine fremden Bilder, Schriften oder verknüpften Grafikdateien.

| Unbekannt | Geborgen | SVG-Quelle und Erkennungsmerkmale |
| --- | --- | --- |
| <img src="../../../assets/museum/illustrations/fossil_unknown.png" width="72" alt="Umriss"> | <img src="../../../assets/museum/illustrations/fossil.png" width="144" alt="Ammonit"> | [`fossil`](fossil.svg) · Großer Ammonit, Jungtier, Trilobit und Farnabdruck über einer Schicht Schiefer. |
| <img src="../../../assets/museum/illustrations/dinosaur_unknown.png" width="72" alt="Umriss"> | <img src="../../../assets/museum/illustrations/dinosaur.png" width="144" alt="Saurier"> | [`dinosaur`](dinosaur.svg) · Der Schwanz der kleinen Echse kringelt sich um ein Nest mit zwei Eiern. |
| <img src="../../../assets/museum/illustrations/giant_creature_unknown.png" width="72" alt="Umriss"> | <img src="../../../assets/museum/illustrations/giant_creature.png" width="144" alt="Schlafender Riese"> | [`giant_creature`](giant_creature.svg) · Auf dem blauen Rücken wachsen kleine Bäume, Pilze und Korallen. |
| <img src="../../../assets/museum/illustrations/treasure_unknown.png" width="72" alt="Umriss"> | <img src="../../../assets/museum/illustrations/treasure.png" width="144" alt="Zederntruhe"> | [`treasure`](treasure.svg) · Zwischen Krone und Perlen liegt ein Brief mit rotem Siegel. |
| <img src="../../../assets/museum/illustrations/wreck_unknown.png" width="72" alt="Umriss"> | <img src="../../../assets/museum/illustrations/wreck.png" width="144" alt="Messkapsel"> | [`wreck`](wreck.svg) · Orangefarbene Nase, gesprungenes Bullauge, Moospolster und ein abgerissenes Triebwerk. |
| <img src="../../../assets/museum/illustrations/research_station_unknown.png" width="72" alt="Umriss"> | <img src="../../../assets/museum/illustrations/research_station.png" width="144" alt="Messstation"> | [`research_station`](research_station.svg) · Windmesser, Solardach, Papierstreifen und kleine Laterne auf Holzbohlen. |
| <img src="../../../assets/museum/illustrations/alien_technology_unknown.png" width="72" alt="Umriss"> | <img src="../../../assets/museum/illustrations/alien_technology.png" width="144" alt="Jadekern"> | [`alien_technology`](alien_technology.svg) · Zwei Ringe umschließen den geschliffenen Kern zwischen drei dunklen Stützen. |

## Weitere Fundgeschichten

Die sieben Grundmotive gehören jeweils zum ersten Fundplatz der Familie (Slot 0). Neun weitere Buchseiten ergänzen sie passend zur [Fundgeschichte](../../../src/forest_planet/museum/notes.rs). Die Nummer im Dateinamen bezeichnet den Platz innerhalb der Familie. Die Reihenfolge der Bergung spielt dabei keine Rolle.

| Buchbild | SVG-Ergänzung und Motiv |
| --- | --- |
| <img src="../../../assets/museum/illustrations/fossil_1.png" width="128" alt="Das Blättermeer"> | [Das Blättermeer](details/fossil_1.svg) · Ein gefiederter Farnzweig zieht sich als Abdruck quer über die Schale. |
| <img src="../../../assets/museum/illustrations/fossil_2.png" width="128" alt="Sanduhr im Stein"> | [Sanduhr im Stein](details/fossil_2.svg) · Aus der gekippten Kammer rieselt ein dünner Sandstrahl. |
| <img src="../../../assets/museum/illustrations/fossil_3.png" width="128" alt="Der kleine Mond"> | [Der kleine Mond](details/fossil_3.svg) · Zwei glatt geriebene Löcher tragen eine geflochtene Kordel mit Perlen und Mondanhänger. |
| <img src="../../../assets/museum/illustrations/dinosaur_1.png" width="128" alt="Winterschläfer"> | [Winterschläfer](details/dinosaur_1.svg) · Unter der Mondsichel kuschelt sich die Schwanzspitze ans Kinn. Durch die Rippen wächst weiches Moos. |
| <img src="../../../assets/museum/illustrations/treasure_1.png" width="128" alt="Blaue Fäden"> | [Blaue Fäden](details/treasure_1.svg) · Ein gemusterter Fäustling mit bunten Festtagsstreifen hängt über dem Truhenrand. |
| <img src="../../../assets/museum/illustrations/treasure_2.png" width="128" alt="Hinterlegte Schlüssel"> | [Hinterlegte Schlüssel](details/treasure_2.svg) · Vier unterschiedliche Schlüssel hängen mit einem Schild aus Birkenrinde am Ring. |
| <img src="../../../assets/museum/illustrations/treasure_3.png" width="128" alt="Regenkonzert"> | [Regenkonzert](details/treasure_3.svg) · Im ausgezogenen zweiten Boden kullern Eicheln. Die ersten Regentropfen fallen. |
| <img src="../../../assets/museum/illustrations/wreck_1.png" width="128" alt="Der Wolkensammler"> | [Der Wolkensammler](details/wreck_1.svg) · Im aufgeschlagenen Heft regnet es auf der letzten Seite. |
| <img src="../../../assets/museum/illustrations/research_station_1.png" width="128" alt="Kuckucksuhr"> | [Kuckucksuhr](details/research_station_1.svg) · Der vierte Schalter leuchtet auf. Ein Kuckuck ruft am Rand der Station. |

## Bearbeiten

Im SVG steht `specimen` für das Exponat. Zwischen `<!-- field -->` und `<!-- /field -->` liegen die Umgebung und kleine Details zum Fundort. Der Export lässt diese Bereiche im Abdruck weg. Der optionale Pfad `<path id="cut" …/>` unter `defs` spart prägende Öffnungen aus, etwa den Bogen der Spirale oder das Schlüsselloch. Beim Speichern diese Kommentare und IDs erhalten.

Eine Datei in `details/` zeigt für sich allein die zusätzlichen Bildteile. Beim Export setzt das Werkzeug an der Marke `<!-- plate -->` die unveränderte SVG-Zeichnung der Familie ein. So können Details davor und dahinter liegen. Eine Gruppe mit `transform` um die Marke bewegt die Grundzeichnung nur für diese Buchseite. Die fertige Seite ist eine einzige PNG-Datei.

[impression.svg](impression.svg) liefert die Schraffur für den Abdruck. Die Kontur entsteht aus der Zeichnung. Für die Freilegung in der Welt gehören [Cozy-GLB und seine Aufsichtsmaske](../../claude-cozy/discoveries/README.md) zusammen. Der schraffierte Abdruck bleibt im Buch.

## Export aus dem Projektordner

Das Autorenwerkzeug benötigt Node.js und ein auflösbares `sharp`-Modul. Der Export wurde mit Node 24.24.0, sharp 0.35.6 und librsvg 2.63.4 geprüft. Das Spiel lädt direkt die vorhandenen PNGs unter `assets/museum/illustrations/`.

```powershell
node art/waldmuseum/illustrations/export.cjs
node art/waldmuseum/illustrations/export.cjs --check
```

Ohne Auswahl erfasst jeder Aufruf alle 16 Fundbilder und sieben Silhouetten. Optional lassen sich einzelne Schlüssel anhängen. `fossil` wählt das Grundmotiv, die Silhouette und alle drei Ergänzungen aus. `fossil_2` wählt allein die Sanduhr. `--check` rendert erneut im Speicher und vergleicht alle ausgewählten PNGs bytegenau. Andere Rasterbibliotheken oder Versionen können abweichende Bytes liefern.

Die Rasterprüfung erfasst Bildformat (512 × 512 RGBA8), Motivfläche und Abstand zur Kante. Alle 23 Bilder wurden bei 48 und 86 Pixeln sowie als größere Buchmotive auf Feldbuchpapier (`#FFF1CF`) gesichtet. Die Silhouetten haben ringsum mindestens 32 transparente Pixel. Die Prüfung deckt die Buchgrafiken ab. Skalierung, Sichtbarkeit und Bedienung in Lunex benötigen den eigenen Spielnachweis.
