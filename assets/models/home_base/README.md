# Homebase / E81 – Eigenassets

Alle Modelle und die beiden Beschriftungen sind eigens für Eisplanet erstellt.
Keine externen Modelle, Bilder oder Texturen. Die PNG-Schilder sind eigene
grafische Kompositionen (Text + geometrische Piktogramme, Schrift aus der
bereits installierten Windows-UI-Schrift gerendert, keine Fontdatei verteilt).
Die PNGs sind reine Beschriftungen; sämtliche sichtbare Tragstruktur,
Materialtrennungen und Anschlussgeometrie entstehen aus dem versionierten
Runtime-Modell in `src/models/home_base.rs`.

## Konstruktionsreferenz und Aufbau

Referenz ist der im Projekt definierte E80-Industrieplattform-Querschnitt:
begehbares Tragdeck über ungefrorenem/auftaubarem Planetenboden, vier
durchgehende Stahlstützen, aufliegender Rost und beidseitige Geländer,
gedämmte geschlossene Dachkassette und frei zugängliche Ausgangsrampe.
Die sichtbare Lastkette ist Dach → Eckpfosten → auf dem Eis aufliegende
Flanschfüße; Deckrahmen und Unterzüge greifen in diese Pfosten ein. Die
eigene reduzierte E69-Palette verwendet dunkle Metallrahmen, verzinkte
Laufflächen, helle Isolierpaneele, amberfarbene Warn-/Stellplatzmarkierungen
und warmweiße Arbeitsleuchten. Die Parkfelder sind Bodenmaterial, keine
zweite deckungsgleiche Fläche.

Maße stammen ausschließlich aus `HomeBase.spec`, insbesondere tatsächliche
Deck- und Dachhöhen, Geländerdicke und -höhe, Werkbank, Rampenbreite und
radialer Rampenfuß. Am Rampenfuß und den Pfostenfüßen berechnet das Modell
die Planetenkrümmung aus `HomeBase.radius_m`. Das Modell baut keine lokalen
Kollisionsflächen nach: E80 bleibt für Bewegung/Speicher/Netz autoritativ.
Die Seiten sind offen; der zurückgezogene Lamellenabschluss sitzt bündig
im Dachrahmen. Der gesamte 4-m-Tunnel in der Nennauslegung bleibt frei.
Die zurückgesetzten Leuchten haben eine nur wenige Millimeter auftragende
Fassung; zwei gerichtete Spots mit Schatten verhindern Licht im Unterdeck,
eine dritte kurze Werkbank-Leuchte bleibt ohne Schatten. Keine Lichtquelle
an der Kamera, keine separate Kulisse im Menü.

Die Art-Erzeugung bündelt Flächen nach 15 Materialgruppen in Meshes.
Neue Spielrunde, Rückkehr zum Menü, Beitritt oder Laden mit gleichen
Maßen verwenden dasselbe Modell, gegebenenfalls neu am absoluten Anker
positioniert; der Menü-Anker ist eine rein lokale Vorschau. Maßeänderungen
erzeugen neue Meshes. Keinerlei Buchung, Fortschritt, Spielflächenänderung.

## Nachweis

`tickets/E81.md` führt die integrierte Sichtprüfung. Das alleinige
Erstellen, Rendern oder Testen dieser Geometrie ist keine Abnahme des
Laufwegs. Insbesondere Menü, Weg durch den Hangar, Rucksack, Geländer,
Rampenübergang und Schatten unter dem Deck müssen im Spiel geprüft
werden. Stand dieses Assets: eigener Modellbau und Geometrietest,
integrierte Sichtprüfung ausstehend.

### Nacharbeit nach dem integrierten Menübild

Die tatsächliche 720p-Sichtprobe zeigte einen klaren Rampenausgang, aber fast schwarze Dachunterseite und dunkle Bodenfläche trotz zwei sichtbarer Lampen. Die matte untere Kassettendecke ist jetzt konstruktiv innerhalb der Dachdicke segmentiert; weniger metallische Deckflächen empfangen tatsächliches warmes Licht. Bevy nutzt Lumen/4π, deshalb war die zunächst angesetzte Leistung sehr gering. Zwei größere abwärts gerichtete Spots bleiben die einzigen zusätzlichen Schattenkarten. Zwei befestigte Uplights am vorderen Pfostenpaar richten ihre Kegel ausschließlich nach oben, die kurze Werkbankleuchte nur auf die Arbeitsplatte. Der Menüblick liegt 0,20 m tiefer und leicht abwärts, ohne Änderung an der Spielerpose. Die Änderung ist nach der zentralen Integration erneut im Menü und unter dem Deck zu prüfen.
