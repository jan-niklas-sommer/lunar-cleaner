# Winterfigur (Host und Gast)

**Status: freigegeben und eingebaut (28.12.2026).** Ersetzt den Raumanzug: farbiger Parka mit Pelzkapuze, Strickmütze, Schneebrille und Schal, kein sichtbares Gesicht. Host orange, Gast violett (dazu eigene Farben für Schal, Mütze und Brillenglas).

- Stimmungsreferenz des Auftraggebers: We Were Here Together (Steam-Titelbilder angesehen). Form, Farben und Bauteile sind eigene Geometrie, nichts wurde übernommen.
- `host/guest_lod0.glb` stehend, `*_seated_lod0.glb` sitzend und ohne Rucksack, damit er nicht in der Lehne steckt. LOD1/2 mit rund 52.000 und 16.000 Dreiecken. Der Rucksack ist ein eigener Mesh und wird unter dem Jetpack ausgeblendet.
- Alle Gelenknamen und die Lagen von Körper, Armen und Handgelenken sind unverändert, ebenso der Handflächenpunkt der Koop-Gesten (0,0 mm Abweichung, 39 mm Luft zu den übrigen Teilen bei offener Hand, verlangt sind 4).
- Handschuh (`handschuh.py`): Aufbau nach echten Dreifinger-Winterhandschuhen. Eine geschlossene, weich gewichtete Hülle je Hand: Daumen, eigener Zeigefinger für den Abzug (`Joint_Finger_1`) und ein Fach für Mittel-, Ring- und kleinen Finger (`Joint_Finger_3`; 2 und 4 bleiben als leere Gelenke). Stoffrücken mit Steppwülsten (`gewebe`), Leder auf Handfläche, Kuppen und Daumen (`leder`), Paspel und Einzelstiche, Riemen mit Schnalle.
- Handhaltung: Winkel 0 = offene Hand der Koop-Geste. Positiv heißt schließen, also rechts +Y und links −Y. Griff: Daumen 0, Fach 0,62, Zeigefinger 0,36 (angelegt) bis 0,62 (gezogen), Spitzen jeweils × 0,76. Ohne Vorgabe hängt die Hand locker. Griffpunkte je Werkzeug stehen in `src/models/grip.rs` und `src/forest_planet/tool_vfx/mount.rs`, die Sitzanpassung je Fahrzeug in `driver_fit` in `src/models/transport.rs`.
- Ich-Hände (`ego.py`): derselbe Handschuh mit Ärmelende, je einmal für Host und Gast, Texturen eingebettet.
- Stehend 1,935 m hoch (bisher 1,902 m), Sohle genau auf 0 (bisher 2,3 cm im Boden). Sitzend 3,3 cm höher als bisher durch den Pelz; die knappste gemessene Helmreserve (Geländewagen) beträgt 3,8 cm. In allen fünf Kabinen nachgesehen (`review/kabinen.jpg`).
- Rund 132.000 Dreiecke in LOD0.

`python -B build.py [host|guest] [--lod N]` baut, `ego.py` die Ich-Hände, `einbauen.py` legt alles nach `assets/models/player`, `belege.py` erzeugt `review/`, `armpruefung.py` rechnet die Armhaltung aller Werkzeuge nach, `posen.py` enthält die Spielposen (gleiche Rechnung wie `grip::tool_arm` und `animate_avatars`), `vorschau.html` zeigt die Figur drehbar und bewegt (über einen lokalen Webserver ab `art/`).

## Schwimmen im Entenring

`schwimmring.py` baut den Ring, `schwimmbauch.py` die Jacke für die Ich-Ansicht, beide mit `--ablegen` ins Spiel. `schwimmposen.py` rechnet Paddeln und Treiben und prüft den Abstand zum Ring; `global_swim_pose.rs` rechnet dasselbe im Spiel. Bilder und Grenzen: [Abnahme](../../../docs/abnahme/schwimmen.md).
