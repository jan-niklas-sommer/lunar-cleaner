# Raumschiff (vom Auftraggeber freigegeben, noch nicht eingebaut)

Eigenes, markenfreies Plasma-Arbeitsschiff im Stil der übrigen Fahrzeuge. Freigegeben ist der zweite Entwurf: Tropfennase mit Lichtband und gewölbter Panoramakanzel statt der Geländewagen-Front. Keine Online-Vorlage: Die Modellsuche war nicht erreichbar.

- Bauen: `python -B raumschiff/build.py` (im Ordner `art`), Test auf schwebende Teile mit `--schweben`
- Vorschau: `vorschau.html?m=raumschiff`

## Bewegliche Teile
Namen und Drehpunkte wie im alten Spielmodell, soweit unten nicht anders genannt.
- `Joint_Engine_L_F/R_F/L_R/R_R`: rotation.x 0 = Schweben (Strahl nach unten), -90° = Flug (Strahl nach hinten)
- `Joint_Beam_L/R`: scale.x = Spannweite/20; `Joint_Nozzle_0..10`: wandern in x mit und drehen beim Einfahren um x bis 90°

## Beim Einbau beachten
- Höher als das alte Modell (Leitwerk bis rund 5,2 m statt 3,44 m) und etwas länger (z rund -9,5 bis 9,6). Die Statusleuchten des Spiels bei (0, 3.36, 4.0) lägen jetzt im Rumpf und müssen versetzt werden.
- Steuerhorn und Anzeigen sitzen etwas anders: `Joint_Control` (-.65, 2.30, -5.68); Anzeigen Speed (-.80, 2.49), Energy (-.50, 2.49), Work (-.65, 2.555), Height (0, 2.445), z rund -5.94.
- `Seat_Helper` liegt wie im alten Modell auf dem Fahrersitz, sichtbar ist auch ein zweiter Sitz rechts (+.65).
- Noch keine LOD-Stufen.
