# Winterfiguren und Handschuhe

- `host.glb` (orange Jacke, türkiser Schal) und `guest.glb` (violett, gelb) mit `_lod1` und `_lod2`: Parka mit Fellkapuze, Mütze, Schneebrille, Stiefel. 132.000, 52.000 und 16.000 Dreiecke, Umschalten bei 9 und 30 m. Der Mesh `Rucksack` ist getrennt und wird unter dem Jetpack ausgeblendet.
- `host_seated.glb` und `guest_seated.glb` mit denselben Stufen: Sitzhaltung ohne Rucksack, Hände um das Lenkrad geschlossen.
- `hand_r.glb`, `hand_l.glb` (Host) und `hand_r_gast.glb`, `hand_l_gast.glb`: Ich-Hände mit Ärmelende, Wurzel ist das Griffzentrum.

## Steuerung

Gleiche Gelenknamen und Lagen wie der frühere Anzug. Der Handschuh hat drei Teile: Daumen (`Joint_Thumb`), Zeigefinger (`Joint_Finger_1`, `_Tip`) und ein Fach für die übrigen Finger (`Joint_Finger_3`, `_Tip`). Die Gelenke 2 und 4 bleiben für den gemeinsamen Vertrag erhalten.

Winkel um die lokale Y-Achse, rechts positiv, links negativ: 0 ist die offene Hand der Koop-Geste, positive Winkel schließen. Griff: Fach 0,62, Zeigefinger 0,36 bis 0,62 am Abzug, Spitzen jeweils mal 0,76, Daumen 0. Eine Stange liegt 39 mm neben der Handmitte.

## Herkunft

Eigene prozedurale Modelle und Texturen aus `art/claude-cozy/figur` und `art/claude-cozy/texturen`, keine fremden Assets. Erzeugen mit `build.py --lod 0|1|2`, `ego.py` und `einbauen.py`. Die Körper teilen sich `texturen/`, die Ich-Hände tragen ihre Texturen eingebettet.

Die PNG-Dateien und `bevy_contact.jpg` in diesem Ordner zeigen den früheren Anzug. Ältere Abnahmen verweisen darauf. Aktuelle Bilder liegen in `art/claude-cozy/figur/review`.
