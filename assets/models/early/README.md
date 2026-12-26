# Lunex – frühe Handrequisiten E42

Originalentwürfe für die Eiswelt, als bewusst stilisierte, massive und nicht
funktionsfähige Spielrequisiten. Keine externen Modelle oder Texturen.
Gemeinsame Formreferenz: eigener dunkelblau/elfenbeinfarbener Blockout,
orangefarbene Wärmeglyphen und eingefasste, runde Leuchtelemente.
Bevel-Profile sind geometrisch gerundet; Verzierungen sitzen auf der Schale.

- Autor: OpenAI-Codierassistent, für dieses Lunex-Projekt generiert.
- Quelle: `tools/make_hand_models.py`, lokal und deterministisch.
- Lizenz/Weitergabe: eigene Projektassets, zur Nutzung, Bearbeitung und
  Weitergabe mit Lunex freigegeben; keine Drittanbieter-Credits erforderlich.
- Maße nur für Spielkamera und Handpose in Metern; Achsen +Y oben, +X rechts,
  -Z Blickrichtung. `Grip_R` am Root, `Grip_L` sofern zweihändig,
  `Nozzle`, `NozzlePivot`, `Effect` und zweite Düse als `Nozzle_L` / `Effect_L`.
- Atem hat absichtlich kein Werkzeugmodell. Stein/Schlagteil liegen separat;
  `Joint_Strike` trägt die Kontaktmarke. Keine funktionalen Konstruktionsdetails.

Kontaktbogen (Software-Tiefenpuffer, jeweils zwei gegenüberliegende Ansichten):
![Frühe Werkzeuge](kontaktbogen.png)

Lesereihenfolge: Feuerstein und Stahl, Feuerzeug, Sturmfeuerzeug,
Bunsenbrenner, Unkrautbrenner, Doppelbrenner. Jede Variante belegt zwei Kacheln.
Die erste Geometrieübersicht wurde kontrolliert; sichtbare Sortierartefakte
durch Tiefenprüfung beseitigt und Kontaktmarke dem Gelenk zugeordnet.
Zweiter Nachweis: importierte echte GPU-Renderings aus der Bevy-Sichtprüfung.
![Frühe Werkzeuge, Bevy-GPU](bevy-kontaktbogen.png)

Alle sechs GLB-Dateien wurden als statische Bevy-Modelle dargestellt.
Bei Feuerzeug, Sturmfeuerzeug und Bunsenbrenner lag die Detailkamera
zu nah und schnitt die Schale; diese drei Details sind erneut zu prüfen.
Zielgerichtete Ego-/Partnerhandkontakte, Bewegungsanschläge, Nahgrenze
in Bewegung und ein vollständiger Rundenblick **sind noch offen**.
Die Bilder sind keine technische Fertigungszeichnung.
