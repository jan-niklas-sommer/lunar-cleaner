# Lunex – spätere Handrequisiten E43

Eigenständige, ausdrücklich nicht funktionsfähige Fantasy-Spielmodelle.
Die Formfamilie verwendet dunkelblaue, gefaste Schalen, elfenbeinfarbene
Deckflächen und orange bzw. violett leuchtende Grafiken. Größere Varianten
haben massigere Silhouetten und zweite dekorative Griffe; Strahl- und
Geschossvarianten unterscheiden sich in Frontform und Farbmotiv.
Keine reale Waffenkonstruktion, kein Innenmechanismus, keine technischen
Funktions- oder Leistungsmaße.

- Autor: OpenAI-Codierassistent, für dieses Lunex-Projekt generiert.
- Quelle: `tools/make_hand_models.py`, lokal und deterministisch.
- Lizenz/Weitergabe: eigene Projektassets, zur Nutzung, Bearbeitung und
  Weitergabe mit Lunex freigegeben; keine Drittanbieter-Credits erforderlich.
- Koordinaten nur für die Spielvisualisierung: +Y oben, +X rechts, -Z vor;
  `Grip_R` am Root, `Grip_L` bei zweihändigen Varianten,
  `Nozzle`, `NozzlePivot`, `Effect` als dekorative Effektanker.

Kontaktbogen, zwei gegenüberliegende Ansichten je Modell:
![Spätere Werkzeuge](kontaktbogen.png)

Lesereihenfolge: kleiner und großer Flammenwerfer, Lava-Gun, Lavawerfer,
Plasmapistole, Plasmagewehr, Plasmawerfer. Die Software-Vorschau mit
Tiefenpuffer wurde angesehen; überlagerte Zierkränze und verdeckte
Farbmarken korrigiert. Zweiter Nachweis: alle sieben importierten Modelle in echten statischen
Bevy-GPU-Übersichts- und Detailansichten.
![Spätere Werkzeuge, Bevy-GPU](bevy-kontaktbogen.png)

Die sichtbaren Zierkränze, Grafikflächen und Außenformen sind im Import
erkennbar. Ego-/Partneransicht mit animierten Griffen, durchgehend freie
Bewegungsbögen, Gegenlicht und bewegte Fernsicht **sind noch offen**.
Die gerenderte Geschossbahn bleibt Teil des vorhandenen Spielsystems.
