# Eishaut auf vorhandenen Oberflächen

[Zur Bildprüfung](README.md) · [Außenflächen der Gebäude](exterior.md) · [Messung](leistung.md)

Die Schicht ist Teil der globalen Objektdarstellung. Sie benutzt die gerade aktive Szene des Waldplaneten. Das Original bleibt mit seinen Materialien und seiner Funktion als Hindernis im Spiel. Die Eisschicht liefert dem vorhandenen Werkzeugstrahl genau dort eine erkennbar vereiste Oberfläche, wo ihre eigenen Dreiecke noch Frost tragen.

## Datenweg eines Treffers

1. [GlobalBuildingFrostDeform](../../../src/forest_planet/global_building_frost_deform.rs) übernimmt nach der Szenensynchronisation einen konsistenten Stand aus `ConfirmedObjectFrostRead`. `presentation_stamp` vor und nach `visit_marks` muss übereinstimmen. Fehlt die Bestätigung oder wechselt die Quelle, räumt `clear` auch Eisschicht und Kontakt ab.
2. [Coatings](../../../src/forest_planet/ice_shell/mod.rs) bindet das Mesh an `DecorId`, `DecorBodyPose`, Wurzel, aktive Basisszene und bei Gebäuden zusätzlich die aktive Frostszene. Unsichtbarkeit, LOD-Wechsel, Ausladen und fehlende Quellen entziehen die Bindung. Beim Verschieben des Weltursprungs werden beide Zeichentransformationen und der gültige `LocalFrame` gemeinsam erneuert.
3. [IceFrostAttachment](../../../src/forest_planet/global_object_frost.rs) durchläuft `active_geometry`, `validated_pose` und `frost_contact_tag`. Ein Baum oder Fels gehört zur bestehenden `VegetationSnow`, eine Hütte zur `BuildingShell`. Eine falsche Basis, ein fremdes LOD-Paar oder ein veralteter Frame berechtigt keinen Treffer. Das rein optische Fernmesh trägt keinen Kontakttag. Es benutzt dieselben Positionen, Indizes und dieselbe Transformation wie sein Gegenstück.
4. `SceneContactQuery` sieht das aktuelle Dreieck und die interpolierte Bedeckung `ShaderVertexAlpha`. Die Grenze `0.0001` gilt auch im Shader. Die Beleuchtung, der Fresnel-Anteil, die gewählte Deckkraft und das Bildschirmraster ändern die Trefferreihenfolge nicht. Darunter bleibt die ursprüngliche `SolidBlocker`-Fläche aktiv. Es gibt keinen zusätzlichen Bewegungscollider.
5. [Die bestehende Wärmelogik](../../../src/forest_planet/global_object_heat.rs) entscheidet über Ziel, Reichweite und Verbrauch. `DeformedObjectRestMap` ordnet ein bewegtes Dreieck über seine baryzentrischen Gewichte der unverformten vereisten Fläche zu. Original- und Live-Handle müssen zusammenpassen. Das verhindert, dass die nächste Marke beim Rückzug Richtung Wand wandert. Die Freigabe für `VegetationSnow` erfordert bei dieser Rückprojektion ausdrücklich ein gültiges `IceFrostAttachment`.
6. Nur `coverage_at(canonical_site(...))` am unveränderten Ruhepunkt liefert das neue Soll. Der räumliche Vorfilter `overlaps` wählt ausschließlich Dreiecke für zusätzliche Abtastpunkte aus. `shown` nähert sich dem bestätigten Wert an. Beim Neuaufbau nach Ausladen startet es direkt mit dem bestätigten Wert. Vollständig freie Dreiecke entfallen, bei leerem Mesh verschwinden beide Zeichenobjekte, das private Mesh und der Kontakt.

Die Übergabe an einen Scanner erfolgt über aktive, vom Picker bestätigte Oberflächen. Weder ein Modellname noch ein blaues Pixel reichen als Fund. Der Fels in dieser Probe lieferte einen eigenen aktiven Treffer mit veränderter Objektrevision. Ein Modell ohne solchen Nachweis bleibt für einen Scanner ungeeignet.

Es gibt keine neuen Einträge in Spielstand, Protokoll, Konto, Flächen- oder Abschlussrechnung. Der Gast darf nur bestätigte Marken präsentieren. Ein persönlicher Grafikwechsel verändert die Reichweite des Werkzeugs und die gemeinsame Berechnung an keiner Stelle.

Beim ersten Treffer wechselt die Instanz vom geteilten zum eigenen `Mesh3d`. Der native Einstieg registriert in [global_material_review.rs](../../../src/forest_planet/global_material_review.rs) die Reihenfolge `native_object_scene` vor `AssetEventSystems` in `PostUpdate`. Das gilt auch im normalen Spiel. Die private Geometrie muss zusammen mit dem neuen Handle in die Renderwelt gelangen. Den Reihenfolgeeintrag beim Umorganisieren der Plugins beibehalten, auch wenn keine Kamera für die Prüfung aktiv ist.

## Freigabe für Wind, Pollen und Szenenwechsel

`GlobalBuildingFrostDeform::original_ice_clear(&self, world: &World, id: DecorId, scene: Entity, frame: LocalFrame, stamp: ObjectPresentationStamp) -> bool` ist in [ice_shell/mod.rs](../../../src/forest_planet/ice_shell/mod.rs) der reine Lesezugriff für die aktive Vegetationsszene. Direkt nach der gemeinsamen Frostpräsentation mit derselben bestätigten Revision und demselben lokalen Bezugssystem abfragen. Die Methode erteilt keine Treffer-, Boden- oder Fortschrittsfreigabe.

Sie prüft die Identität vom aktiven GLB über den Slot bis zur sichtbaren Wurzel. Bei einer eisfähigen Art müssen die bestätigten Marken angewendet, der Rückzug beendet und beide Zeichenobjekte sowie das private Mesh abgebaut sein. Weitere Marken am selben Objekt lösen eine erneute Prüfung aus. Eine ausdrücklich ausgenommene Art wie Gras erfordert ebenfalls einen aktuellen, sichtbaren Szeneneintrag. Fehlende Daten, ein nicht geladenes Modell, eine alte Szene und ein veralteter Zeitstempel liefern keine Freigabe. Die [Tests](../../../src/forest_planet/ice_shell/clearance_tests.rs) wechseln hierzu Szene, Zustand, Frame und Bestätigung.

Für die integrierten Aufrufer ist dieses Ergebnis eine zusätzliche Bedingung zu den bestehenden Prüfungen für Bodeneis, Kappe und gegebenenfalls Zapfen. Die Prüfung gilt immer der aktiven Szene. Eine ausblendende Vorgängerinstanz bleibt ohne Trefferrecht. [Integrierte Aufrufer](integration.md)

## Form und Material

[Skin und Builder](../../../src/forest_planet/ice_shell/geometry.rs) lesen die tatsächlichen sichtbaren Dreiecke mit `SolidBlocker` aus dem aktiven GLB. Sie transformieren jedes Teil in den gemeinsamen Modellraum, gleichen gespiegelte Orientierung aus und verbinden zusammengehörige Eckpunkte über Material- und UV-Grenzen. Die Reihenfolge folgt der Quelle. Winkelgewichtete Normalen sorgen für weiche Lichtkanten. Die Dicke variiert im Modellraum und nimmt auf nach oben gerichteten Flächen unter dem Schnee ab. Offene Ränder laufen bis zum ursprünglichen Träger zurück.

Der Aufbau begrenzt den Hub an schmalen Flächen. Dazu prüft er pro Quelldreieck alle Kombinationen zwischen Grundfläche und vollem Hub. Die vorzeichenbehaftete projizierte Fläche ist für jedes der drei Gewichte bei festgehaltenen anderen Gewichten linear. So lassen sich auch Zwischenstände kontrollieren. Die [Tests mit Original-GLBs](../../../src/forest_planet/ice_shell/source_tests.rs) prüfen diese Bedingung für beide Auswahlen. Das ist ein lokaler Orientierungstest, keine allgemeine Garantie für die Kollisionsfreiheit beliebiger künftiger Modelle.

Bei einer bestätigten Änderung teilen benachbarte Dreiecke ihre gemeinsamen Kanten am selben Mittelpunkt. Die Auflösung folgt dem kleinsten betroffenen Markenradius bis zum bestehenden Stichprobenlimit. Die unveränderten Instanzen derselben GLB-Datei und Detailstufe teilen weiterhin Vorlage und Bevy-Mesh. Erst eine bearbeitete Instanz erhält private Daten. Die letzte freigegebene Instanz gibt auch ihre Vorlage frei.

| Eingabe am Mesh | Bedeutung |
| --- | --- |
| Position und Normale | Aktueller Hub und geglättete Flächennormale |
| UV0 und Farbe B | X/Z und Y im unveränderten vereisten Modellraum für ortsfeste Kristalle |
| Farbe R und G | Relative Restdicke und örtliche Struktur |
| Farbe A | Sichtbare Frostbedeckung für Dreieckspicker und Shader |

[IcePalette](../../../src/forest_planet/ice_shell/material.rs) verwendet zwei gemeinsame Forward-Materialien ohne eigenen Schattenwurf, Spiegelkamera oder Szenenbrechung. Der [Shader](../../../assets/forest_preview/ice_shell.wesl) kombiniert das vorhandene PBR-Licht mit kühlen, winkelabhängigen Rändern. Er filtert die feinen Adern nach Pixelgröße. Am räumlichen Gefälle der Bedeckung folgt eine helle, schmale Schmelzkante der aktuellen Fläche. In der Ferne entfallen die aufwendigen Kristallberechnungen. Dort schreibt die Schicht Tiefe mit Alpha-to-Coverage unter MSAA oder einem Rastertest ohne MSAA. Bevy überblendet die beiden Bereiche am gleichen Objektursprung über komplementäre `VisibilityRange`-Masken.

Die E256-Prüfungen unterscheiden die dauerhaft an der Eisschicht angebrachten Bereiche von einer zeitlich begrenzten Überblendung zweier Originalmodelle. `IcePalette::bind_pass` kennzeichnet den tatsächlich angelegten Nah- bzw. Ferneintrag. Erst wenn Entity, Material und der aktuelle Entfernungsbereich zusammenpassen, gilt er als eigener Eintrag. Ein Profilwechsel aktualisiert das Intervall am selben Eintrag. Die bisherigen Sicherheitsprüfungen für fremde und veraltete Überblendungen bleiben bestehen.

## Bereiche und Erweiterung

- Die Freigabe in `nature_family` umfasst Bäume, Nadelbäume, geeignete Büsche, Totholz, Stümpfe und Felsen. Grashalme, feine Blüten, reine Karten und Straßen bleiben außen vor.
- [Exterior](../../../src/forest_planet/ice_shell/exterior.rs) wählt die Außenflächen statischer Hauskörper anhand des vorhandenen Grundrisses, der Öffnungen, der Materialrolle und des GLB-Meshes `Root`. Die Auswahl erfasst auch Dachüberstände, Giebel und Balken, die von innen nach außen reichen. Bewegliche Türen, Leuchtglas und Innenflächen bleiben frei. Fenster können weiterhin ihr separat modelliertes Fenstereis tragen.
- Schneekappen, Dacheis und Eiszapfen bleiben bei ihren bisherigen Darstellern. `authored_deposit` ordnet kleine, tatsächlich benannte `Frost_*`-Auflagen wie Fenster-, Stufen- und Geländereis mit passendem GLB-Material dem vorhandenen Rückzug entlang der lokalen Y-Achse zu. Der Kamin bleibt separat. Das Anheben und das Schmelzen verändern kein Originalasset.
- Für ein neues Modell zuerst die echte Quelle mit allen drei LODs, Achsen und Materialrollen prüfen. Eine tragfähige statische Naturfamilie in `nature_family` aufnehmen oder die Gebäudeauswahl anhand der realen Öffnungen erweitern. Anschließend die GLB-Prüfung, einen kleinen Treffer, einen unmittelbar daneben liegenden Blocker sowie Rückkehr und Profilwechsel auf dem Original prüfen. Der Picker und die Marke bleiben dieselben.

## Einstellen ohne Neukompilieren

[`assets/balancing.toml`](../../../assets/balancing.toml) enthält die Gruppe `[eishaut]`. Der native Start liest sie über den bereits gebundenen `NATIVE_ASSET_ROOT` aus demselben Asset-Paket wie die Originale und prüft sie über [IceSettings](../../../src/forest_planet/ice_shell/settings.rs). Ein unbrauchbarer Wert nennt den betroffenen Schlüssel. Nach einer Änderung das Paket aktualisieren und das Spiel neu starten. `python -B tools/balancing.py --eishaut` zeigt die aktuell berechneten Bereiche. Die Kompatibilitätsprüfung in [balancing.rs](../../../src/balancing.rs) vergleicht die positionell serialisierten Spieldaten mit und ohne Grafikabschnitt.

| Schlüssel | Bedeutung und Stand der Aufnahmen |
| --- | --- |
| `baum_m`, `fels_m`, `haus_m` | Maximaler Grundhub im unskalierten Originalmodell von 34, 55 und 38 mm. Der Instanzmaßstab gilt auch für das Eis. |
| `schmelze_s` | 0,34 Sekunden für einen vollständigen sichtbaren Rückzug nach Bestätigung |
| `deckkraft`, `rauheit`, `kristalle` | 0,36 Grunddeckung, 0,23 wahrgenommene Rauheit und 0,64 Detailstärke |
| `nah_m`, `blende_m` | Beginn und Breite der Überblendung je Stufe. Low 6–10 m, Medium 10–16 m, High 15–23 m. Die CLI nennt Medium `balanced`. |
