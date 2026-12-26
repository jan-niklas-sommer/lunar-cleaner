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


### GPU-Import und Gelenkprüfung

- [Bevy-GPU-Kontaktbogen](../vehicle_previews/bevy_ec4e2c3.png): Original/LOD, jeweils Übersicht und Nahansicht, Modellrevision `ec4e2c3`, tatsächlich durch Bevy importiert und vom Integrationsagenten gerendert; von mir betrachtet. Beide Transportmodelle blieben im nachfolgenden Geometrieexport byteidentisch. Die Revision des Kontaktbogens ist im Bild gekennzeichnet.
- [Gelenkstellungen Geländewagen](../vehicle_previews/g_klasse_motion.png): links bis rechts −0,42 / 0 / +0,42 rad Lenkwinkel und abweichende Radstellungen; [Gelenkstellungen Hochdecker](../vehicle_previews/cessna_motion.png): 0 / 90 / 180 Grad Propellerwinkel; jeweils oben Front, unten Unterseite; Offline-Darstellung derselben exportierten Gelenke. Alle sechs Stellungen visuell betrachtet.
- `python -B tools/models/validate_vehicle_models.py`: Stichproben an mehreren Lenkwinkeln/Radrotationen ergeben mindestens 0,175 m Abstand des Reifens zum zentralen Fahrgestell und 0,102 m Radlaufprofilreserve des Geländewagens. Propellerkreis am ebenen Referenzpunkt mindestens 0,277 m über Boden. Die Modellprüfung arbeitet ausschließlich mit den Modellflächen, nicht mit einer realen Fahrzeugphysik. Exportaufbau, Puffer, Normalen und identische Gelenk-/Ankernamen beider LODs bestanden. G-Klasse 14.008/5.756 Dreiecke, Hochdecker 6.060/2.732.


## E73 Überarbeitung

Die oben genannte ältere GPU- und Grenzwertprüfung bezieht sich auf den vorherigen Modellstand. Der aktuelle Stand umfasst neu konstruierte Winterkabinen, echte Fahreraugen, bewegte Steuergelenke, zweigelenkige Armführung, gepolsterte Pack-/Fußfreiräume und die sitzenden Originalanzüge des Host/Gasts/Helfers. Aktuelle Anker, Maße, Prüfanweisung und Beleggrenzen: [E73](../../../docs/abnahme/E73.md).
