# Transportfahrzeuge (E44)

**Urheber:** im Projekt neu prozedural modelliert; Eisplanet / Lasse Löseke, mit KI-Unterstützung. Keine eingebundenen Drittmodelle, Texturen, Markenzeichen oder Fonts. Die GLB-Dateien und der Generator sind Originalteile des Projekts und dürfen zusammen mit dem Projekt bearbeitet und weitergegeben werden; keine zusätzliche Fremdlizenz/Credits. Generator: [vehicle_models.py](../../../tools/models/vehicle_models.py) (Python-Standardbibliothek, ohne Netz).

## Konstruktionsreferenzen (nur betrachtet, nicht kopiert)

- Kantiges Geländefahrzeug: [Detailaufnahme eines Geländewagens](https://collectingcars.com/for-sale/1990-mercedes-benz-w461-g240-wolf-7). Prägung: Radnabe/Achse, Radlauföffnung statt Vollquader hinter Rädern, eingefasste Scheiben und Chassisstoßfänger. Eigene generische Kontur, ohne Logo/Marken- oder Zulassungsdetails.
- Ziviler Hochdecker: [Ansicht der abgestrebten Tragfläche und des Fahrwerks](https://abpic.co.uk/pictures/registration/G-TIMP). Prägung: abgestrebte durchgehende Tragfläche, Rumpfquerschnitte mit tatsächlich eingesetzten transparenten Kabinensektoren, getrennte Nasenhaube/Spinner und freier Propellerkreis.

## Dateien / Achsen / Anker

- `g_klasse.glb`, `g_klasse_lod.glb`: Fahrwerk, durch Räderfreiräume unterbrochene Seitenbleche, Achsen, transparente Kabine, Innenraum, Spiegel, Stoßfänger. Radradius 0,43 m, tatsächliche Drehpunkte; Vorderräder: lenkende Elternknoten.
- `cessna.glb`, `cessna_lod.glb`: Propellerhochdecker, abgestrebte Tragfläche, Spitzhaube, Leitwerk, Dreibeinfahrwerk, Cockpit; Propellerradius ca. 0,97 m bei Nabenhöhe 1,25 m. Freigängigkeit im Modellstand, noch nicht im laufenden Spiel geprüft.
- Achsen: +X rechts, +Y oben, −Z vorwärts, Meter, Bezugspunkt Boden. GLB hat keine Skalen-Offsets. `Seat_Driver` und `Seat_Helper` haben die gleiche Position für den exklusiven gemeinsamen Sitz, `Camera`, `Ground`, `Nozzle`, `NozzlePivot`, `Effect` sind benannte Anker. Geländewagen (-0,44 / 1,26 / -0,45); Hochdecker (-0,30 / 1,55 / -0,65).
- `Joint_Steer_` → Drehpunkt Y; `Joint_Wheel_` → Drehpunkt X; `Joint_Propeller` → Drehpunkt Z. Hoch-/Niedrig-LOD besitzen dieselben Gelenke/Anker. LOD-Schwelle im Registry-Slot 100 m, Fallback bleibt bis fertigem Import.
- Drehzahl/Radspin aus replizierter Fahrzeuggeschwindigkeit; sichtbarer Lenkeinschlag max. 0,42 rad. Keine neue Physik, Eiswirkung oder Kontobuchung.

## Sichtnachweis

[Geländewagen, vier Ansichten](../vehicle_previews/g_klasse.png) · [Hochdecker, vier Ansichten](../vehicle_previews/cessna.png). Kontaktbögen: oben links Front-3/4, oben rechts Heck-3/4, unten links Unteransicht, unten rechts LOD. Software-Rasterung derselben exportierten Dreiecke (kein Ersatz für Bevy-Lauf/Bewegungsabnahme). Gesichtet; zunächst flimmernde überlappende Flügelspitze durch Materialnaht in einer zusammenhängenden Fläche ersetzt. In Bevy verbleiben Sichtabnahme aller Lenkwinkel, Landung fern vom Start, Cockpit/Partnerwechsel und bewegte LOD-Übergänge bis zum Integrationslauf.
