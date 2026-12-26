# Gelände-Landmarke: Basaltgruppe

Eigenes kompaktes Modell für freigelegte, abgeschlossene Felder. Gestaltung: verwitterte kantige Basaltbruchstücke, abgeflachte, helle Bruchflächen und dunkle Unterseiten. Die drei durchgängigen Einzelkörper haben geschlossene, mit ihren jeweiligen Seiten verbundenen Kronen; keine aufgeklebten Deckschalen. Der Fuß jedes Körpers reicht 16 cm unter den Nullpunkt `Ground`, damit auch das gröbere Planetenmesh nicht zu einem schwebenden Sockel führt. Maße in Metern, GLB Y-oben, -Z-vorn.

- `basalt_cluster.glb`: eigene prozedurale Geometrie, drei Materialien, keine Drittanbietertextur.
- `generate.py`: reproduzierbare stdlib-Python-Quelle; erzeugt GLB und Prüfkontaktbogen.
- `terrain_geometry_contact.png`: zwei Ansichten desselben geometrischen Modells mit Bodendatum (links Übersicht, rechts flache Kontaktansicht). Dies ist **keine Bevy-Importaufnahme**, sondern ein unabhängiger Geometrieprüfbogen.
- Die Felsen sind rein visuell und erscheinen nur auf vollständig abgetauten Feldern; Startquelle/Gasfelder und Versorgungsbauten verwenden weiterhin deren eigene, autoritative Platzierung. Im unmittelbaren Spieler-/Fahrzeugbereich blendet die Dekoration aus. Kein zweites Bodenmesh, keine Kollisionsänderung.

Sichtabnahme im importierten Bevy-Spiel aus Nähe, Fahrzeug und Fernsicht bleibt bis zu einer tatsächlichen Aufnahme ausdrücklich zu erledigen.

Die tatsächliche Bevy-Importaufnahme wurde am 26.12.2026 geprüft: `bevy-overview.png` (drei vollständige, kantige Basaltkörper mit kalten Bruchflächen), `bevy-detail.png` (Nahansicht der durchgehenden Facetten, keine sichtbaren offenen Nähte). Die Viewerbeleuchtung hellt das Gestein auf. Diese Aufnahme zeigt noch nicht den Planetenkontakt, ein bewegtes Fahrzeug oder den Schmelzshader. Die getrennte in-world Sichtabnahme bleibt offen.


## E71: Orientierung auch aus der Luft

Die bisherige kleine Basaltgruppe bleibt als E56-Referenz erhalten; das
Spiel instanziiert nun drei eigene größere, klar verschiedene Formen:
- Doppelzacken (zwei ungleiche, hohe Bruchspitzen mit Sockelgeröll):
  600/180 Dreiecke nah/fern, max. Grundrissradius 4,61 m.
- Stufenrücken (langer, gestaffelter gezahnter Rücken, seitliches Geröll):
  720/216 Dreiecke, max. Radius 5,45 m.
- Sichel (tiefer offener, asymmetrischer Bogen aus Basaltblöcken):
  720/216 Dreiecke, max. Radius 5,01 m.
Die High-/Low-GLBs nutzen dasselbe 12er-Winkelgitter und gemeinsame
Kontakt-, Schulter- und Kronenringe. Grobe Modelle reduzieren diese
Geometrie, statt die Silhouette durch eine generische Kugel zu ersetzen.
Jeder geschlossene Felskörper reicht mindestens 48 cm unter den Ground-
Anker, damit die Kugel und das gröbere Mesh den Sockel nicht freilegen.
Der Generator `generate_formations.py` prüft alle Dreiecks-Kanten auf
zweifache Benutzung, Abmessungen und versenkten Kontakt. Reine
stdlib-Python-Quelle, keine Drittanbieter-Assets.

Die Feld-/Seed-bestimmte Platzierung reserviert den Feldmittelbereich
und Grenzen, prüft Feldvollendung und Abstand zu Gas, Homebase und
Bauten. Bevy VisibilityRange auf den tatsächlich importierten GLB-
Meshknoten blendet die Detailstufen von 95 bis 130 m, begrenzt
Fernsicht weich 510–650 m und blendet nah vor optischer Durchfahrt aus.
Die Szene-Assets sind vorab geladen, Instanzen werden erst jenseits der
Fadegrenze freigegeben. Keine neue Kollisionsgeometrie, keine zweite
Bodenfläche.

E71 Spiel-Sichtabnahme und technische Tests stehen bis integriert ausgeführt
noch aus. Der ältere E56-Viewer-Nachweis allein genügt nicht.
