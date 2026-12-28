# Winterfigur (Host und Gast)

**Status: Modell zur Freigabe, noch nicht im Spiel eingebaut.** Ersetzt den Raumanzug: farbiger Parka mit Pelzkapuze, Strickmütze, Schneebrille und Schal, kein sichtbares Gesicht. Host orange, Gast violett (dazu eigene Farben für Schal, Mütze und Brillenglas).

- Stimmungsreferenz des Auftraggebers: We Were Here Together (Steam-Titelbilder angesehen). Form, Farben und Bauteile sind eigene Geometrie, nichts wurde übernommen.
- `host/guest_lod0.glb` stehend, `*_seated_lod0.glb` sitzend und ohne Rucksack, damit er nicht in der Lehne steckt. LOD1/2 und Ego-Hände folgen nach der Freigabe.
- Alle Gelenknamen und die Lagen von Körper, Armen und Handgelenken sind unverändert, ebenso der Handflächenpunkt der Koop-Gesten (0,0 mm Abweichung, 39 mm Luft zu den übrigen Teilen bei offener Hand, verlangt sind 4).
- Handschuh (`handschuh.py`): Aufbau nach echten Dreifinger-Winterhandschuhen. Eine geschlossene, weich gewichtete Hülle je Hand: Daumen, eigener Zeigefinger für den Abzug (`Joint_Finger_1`) und ein Fach für Mittel-, Ring- und kleinen Finger (`Joint_Finger_3`; 2 und 4 bleiben als leere Gelenke). Stoffrücken mit Steppwülsten (`gewebe`), Leder auf Handfläche, Kuppen und Daumen (`leder`), Paspel und Einzelstiche, Riemen mit Schnalle.
- Handhaltung: Winkel 0 = offene Hand der Koop-Geste. Griff: Daumen 0, Fach 0,62, Zeigefinger 0,42 (angelegt) bis 0,70 (gezogen), Spitzen jeweils × 0,76. Positiv heißt schließen, also rechts +Y und links −Y. `curl_fingers` in `src/models/player.rs` dreht bisher andersherum und krümmt alle Finger gleich; beides muss der Einbau anpassen. Den Daumen setzt das Spiel bisher gar nicht. Ohne Vorgabe hängt die Hand locker.
- Stehend 1,935 m hoch (bisher 1,902 m), Sohle genau auf 0 (bisher 2,3 cm im Boden). Sitzend 3,3 cm höher als bisher durch den Pelz; die knappste gemessene Helmreserve (Geländewagen) beträgt 3,8 cm. Vor dem Einbau in allen Kabinen nachprüfen.
- Rund 98.000 Dreiecke in LOD0, noch nicht reduziert.

`python -B build.py [host|guest] [--lod N]` baut, `belege.py` erzeugt `review/`, `posen.py` enthält die Spielposen (gleiche Rechnung wie `grip::arm_pose` und `animate_avatars`), `vorschau.html` zeigt die Figur drehbar und bewegt (über einen lokalen Webserver ab `art/`).
