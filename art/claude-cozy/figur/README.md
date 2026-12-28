# Winterfigur (Host und Gast)

**Status: Modell zur Freigabe, noch nicht im Spiel eingebaut.** Ersetzt den Raumanzug: farbiger Parka mit Pelzkapuze, Strickmütze, Schneebrille und Schal, kein sichtbares Gesicht. Host orange, Gast violett (dazu eigene Farben für Schal, Mütze und Brillenglas).

- Stimmungsreferenz des Auftraggebers: We Were Here Together (Steam-Titelbilder angesehen). Form, Farben und Bauteile sind eigene Geometrie, nichts wurde übernommen.
- `host/guest_lod0.glb` stehend, `*_seated_lod0.glb` sitzend und ohne Rucksack, damit er nicht in der Lehne steckt. LOD1/2 und Ego-Hände folgen nach der Freigabe.
- Alle Gelenknamen, Gelenklagen, Handfläche und Fingernähte des bisherigen Skeletts sind unverändert. Die Kleidung ist eine gemeinsame gewichtete Haut (12 Gelenke, höchstens 4 je Punkt). Der alte Knoten `Flexible elbow sleeve` entfällt, weil der Ärmel durchgeht.
- Stehend 1,935 m hoch (bisher 1,902 m), Sohle genau auf 0 (bisher 2,3 cm im Boden). Sitzend 3,3 cm höher als bisher durch den Pelz; die knappste gemessene Helmreserve (Geländewagen) beträgt 3,8 cm. Vor dem Einbau in allen Kabinen nachprüfen.
- Rund 98.000 Dreiecke in LOD0, noch nicht reduziert.

`python -B build.py [host|guest] [--lod N]` baut, `belege.py` erzeugt `review/`, `posen.py` enthält die Spielposen (gleiche Rechnung wie `grip::arm_pose` und `animate_avatars`), `vorschau.html` zeigt die Figur drehbar und bewegt (über einen lokalen Webserver ab `art/`).
