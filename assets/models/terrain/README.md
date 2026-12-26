# Gelände-Landmarke: Basaltgruppe

Eigenes kompaktes Modell für freigelegte, abgeschlossene Felder. Gestaltung: verwitterte kantige Basaltbruchstücke, abgeflachte, helle Bruchflächen und dunkle Unterseiten. Die drei durchgängigen Einzelkörper haben geschlossene, mit ihren jeweiligen Seiten verbundenen Kronen; keine aufgeklebten Deckschalen. Der Fuß jedes Körpers reicht 16 cm unter den Nullpunkt `Ground`, damit auch das gröbere Planetenmesh nicht zu einem schwebenden Sockel führt. Maße in Metern, GLB Y-oben, -Z-vorn.

- `basalt_cluster.glb`: eigene prozedurale Geometrie, drei Materialien, keine Drittanbietertextur.
- `generate.py`: reproduzierbare stdlib-Python-Quelle; erzeugt GLB und Prüfkontaktbogen.
- `terrain_geometry_contact.png`: zwei Ansichten desselben geometrischen Modells mit Bodendatum (links Übersicht, rechts flache Kontaktansicht). Dies ist **keine Bevy-Importaufnahme**, sondern ein unabhängiger Geometrieprüfbogen.
- Die Felsen sind rein visuell und erscheinen nur auf vollständig abgetauten Feldern; Startquelle/Gasfelder und Versorgungsbauten verwenden weiterhin deren eigene, autoritative Platzierung. Im unmittelbaren Spieler-/Fahrzeugbereich blendet die Dekoration aus. Kein zweites Bodenmesh, keine Kollisionsänderung.

Sichtabnahme im importierten Bevy-Spiel aus Nähe, Fahrzeug und Fernsicht bleibt bis zu einer tatsächlichen Aufnahme ausdrücklich zu erledigen.

Die tatsächliche Bevy-Importaufnahme wurde am 26.12.2026 geprüft: `bevy-overview.png` (drei vollständige, kantige Basaltkörper mit kalten Bruchflächen), `bevy-detail.png` (Nahansicht der durchgehenden Facetten, keine sichtbaren offenen Nähte). Die Viewerbeleuchtung hellt das Gestein auf. Diese Aufnahme zeigt noch nicht den Planetenkontakt, ein bewegtes Fahrzeug oder den Schmelzshader. Die getrennte in-world Sichtabnahme bleibt offen.
