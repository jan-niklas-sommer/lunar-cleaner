# Glütchens Feldzeichen

[Zeichenatlas](Zeichenatlas.jpg) · [Unskalierte Kleinansichten, Hell/Dunkel und Vorher/Nachher](Kleingroessen.png) · [Werkzeugbuch und Emotionen](Werkstatt.jpg)

Der Scanner sammelt keine abstrakten Kategorien, sondern Fundstücke: Schwarzeis bricht an einer scharfen Kerbe, in Uralt-Eis steckt eine gekrümmte Einschlusstextur, Alien-Eis hat ein geschlossenes farbiges Auge. Das sind illustrative Erkennungsmerkmale im Feldbuch, keine neu erfundenen Gameplay-Eigenschaften. Die vier Ziele sind Dinge, die zur Expedition gehören: Basis mit Schornstein, Faltkarte, tatsächlich bestückte Werkbank und Messprotokoll. Kein pauschales Abzeichen hinter jedem Gegenstand.

**Referenz:** Jans abgenommenes Glütchen-Feldbuch. Petrol-Tinte, wenige Mineralmint-Flächen, warmes Emaille, cremefarbene Reflexe und auf die Materialflächen begrenzte kurze Pinselspuren. Objekte werden gezeichnet, nicht mit einer globalen Papiertextur überzogen. Weißer Papierbeschnitt nur dort, wo die Kante auf dunklem Hintergrund sonst verschwinden würde. Die detailreicheren Werkzeugkataloge behalten ihre echte Projekt-Silhouette. Neu gezeichnet sind u.a. Atem (Helm, Schal, Wolke), das kleine Feuerzeug (Rad, Windblech, kleines Typenschild) und der dreiviertelansichtige Geländewagen. 16 weitere E146-Illustrationen verwenden die bestehenden einzelnen Baugruppen, mit neuer Tinte, begrenzter Pigmentierung und kantenbezogenem Glanz. Die 5 E149-Posen behalten ausdrücklich Fratz, Handschuhe und Körper von Glütchen.

## Anschluss ohne Übernahme von Core-Dateien

Bevy lädt **PNG**, nicht SVG. Relativ zum Asset-Root:

`studio/cozy/icons/{status,equipment,heater}/raster/{id}{variant}-{px}.png`

- Semantische IDs, Anzeigenamen, Eingabebehandlung und Zeitpunkt bleiben bei den bestehenden Core-Systemen. `StatusIcon::asset_id(Variant)` muss nicht geändert werden; für diese Familie reicht ein anderer Asset-Prefix.
- `variant` bei Status: leer = farbig, Papierkante für dunkles Feld/HUD; `-light` = auf dem hellen Feldbuch; `-ink` / `-snow` = Monochrom mit transparenten Aussparungen. Ausrüstung und Glütchen haben kein Suffix. Alle Familien: 16/24/48/96 px, nächsthöhere Stufe zur tatsächlichen Darstellungsgröße verwenden. Beispiele: `status/raster/ice-crystal-light-48.png`, `equipment/raster/atem-24.png`, `heater/raster/frieren-96.png`. [Explizites Manifest mit allen Pfaden](../../../../assets/studio/cozy/icons/manifest.json).
- Inhalt: 22 Statusmotive (4 Navigation / 4 Ressourcen / 8 Eisarten / 5 Wetter / 1 Warnung), 19 echte Einträge in den aktuellen Tabellen `werkzeuge` und `fahrzeuge`, 5 emotionsspezifische Glütchen-Illustrationen. Erweiterte Shop-Katalogaufnahmen von Infrastruktur sind **nicht** Teil dieser semantischen E146/E147-Familien. Keine neue Datenquelle oder Registrierungslogik.
- Pro Begleiterzustand hier ein Standbild. Für animiertes E149-Maskottchen behält das Spiel seinen gepackten Bewegungsatlas, Reduced-Motion–Regeln und echten Auslöser. Kein alternativer Animationstakt, synthetischer Coop-Zustand oder neue Verkaufspreise. Textbeschriftungen/Tooltips beibehalten, besonders bei 16-px-Eisproben.
- Demo & Produktion: Der Zeichenatlas ist ein Kontaktbogen echter Assets, **kein** Screenshot eines integrierten Spiels. Die separaten HUD-/Menüproben dürfen diese Pfade laden. Produktive Registrierung und E191-Abnahme bleiben beim Kernteam. Hier keine neue GPU-Abnahme beansprucht.

## Bearbeiten und testen

Die ausgelieferten SVGs unter `assets/studio/cozy/icons/{status,equipment,heater}` sind kanonische editierbare Master. Komponenten, Schraffuren und Materialgrenzen bleiben echte Vektoren; keine verlinkten Fotos, Fonts oder Skripte. `optical16/` enthält die optischen Kleingrößen, separat editierbar. Deren Statusfassungen lassen die feinen Glanzstriche weg und verbreitern die Hauptkontur. E146-Kleinvarianten beruhen auf den kompakten Equipment-Silhouetten, nicht auf 96-px-Bitmaps.

Werkzeugumgebung dieser Stilfamilie: Python 3.14, resvg-py **0.5.0** (wie in der freigegebenen Feldbuchstudie), Pillow **12.3.0**. Der alte E145-Exporter mit eigener Version wird nicht geändert. Laufzeit: keine neue Abhängigkeit. Aus Repository-Root:

    python -B tools/studio/cozy_icons/build.py
    python -B tools/studio/cozy_icons/build.py --check
    python -B tools/studio/cozy_icons/proof.py

Der erste Aufruf erzeugt fehlende Master und exportiert Änderungen am SVG. **Nur** `--redraw` überschreibt bestehende SVG-Master mit den Konstruktionen in `motifs.py`, `equipment_plates.py` und den E146/E149-Vektorvorlagen. Keine Downloads oder Systemschriftabhängigkeit beim Assetexport. Für Beschriftungen der Dokumentationsbögen wird die bereits im Projekt lizenzierte Fira Sans benutzt.

## Ergebnis der isolierten Prüfung

- 219 editierbare SVGs: 112 Hauptvarianten + 107 optische Varianten. 448 geprüfte PNGs. Alle vier Größen zusammen **819.859 Byte** PNGs; rechnerisch 5.533.696 Byte reine RGBA8-Pixel ohne Mips, wenn unnötigerweise alle Stufen zugleich geladen würden. Im Spiel genutzte Stufen nach Bedarf laden. Kein Versprechen über gemessene GPU-Zeit.
- `build.py --check`: tatsächliche SVGs erneut unter resvg gerastert, Rasterbytes und Manifest gegen das Lieferpaket geprüft. Jedes Bild hat mindestens eine volle transparente Randspalte/-zeile rundherum. Selbst die schlankste 16-px-Glyphe enthält 27 Pixel mit Deckkraft ≥ 128. Quelle/Mapping geprüft, keine verwaisten IDs aus dem 22/19/5-Vertrag.
- Kontrast bei Vollton: Tinte auf Papier **10,51:1**, Tinte auf Mineralmint **9,19:1**, Schneeweiß auf Tinte **10,17:1**, Tinte auf Apricot **6,45:1**. Keine pauschale WCAG-/Spielabnahme über alle Hintergründe.
- Visueller Befund am echten Raster: Blaueis und Schwarzeis waren anfangs fast gleich geformt; der schwarze Splitter hat jetzt eine aufgebrochene Zackenform. Kleine monochrome Striche wurden verbreitert. Harte Randberührung am Taschenfeuerzeug behoben; garantierter Schutzrand bei jeder Größe. Das leichte Hell-/Dunkel-Relief ergibt Materialwirkung, ohne 16 px mit Dekor zu verstellen.

**Herkunft:** Neue E147-Feldbuchzeichnungen und drei Equipment-Platten für Eisplanet; übrige Geräte- und Maskottchen-Baugruppen abgeleitet vom eigenen E146/E149-Quellmaterial (`assets/ui/svg/equipment/README.md`, `assets/ui/svg/heater/CREDITS.md`). Keine fremden Grafiken oder fremden Charaktere. Keine Änderungen an GLBs, produktiven Materialtexturen oder den Dateien von Claude.
