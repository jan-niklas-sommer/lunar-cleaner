# Katze der Homebase

Rote Hauskatze mit Weidenkörbchen, eigene prozedurale Form ohne Fremdmaterial. Farbe liegt in den Eckpunkten, es gibt keine Texturen. +Y oben, -Z vorn, Meter.

| Modell | LOD0 | LOD1 | LOD2 |
|---|---|---|---|
| `katze` | 39.060 Dreiecke | 18.028 | 8.004 |
| `koerbchen` | 4.048 | 1.392 | 800 |

Clips der Katze: `Gehen` 0,84 s (Schrittlänge 0,2581 m je Durchlauf), `Stehen` 6 s, `Sitzen` 12 s, `Putzen` 5,2 s, `Schlafen` 4,4 s. Alle laufen als Schleife. Ändern sich Längen oder Schritt, müssen `LENGTH` und `STRIDE_M` in [homebase_life.rs](../../../src/forest_planet/homebase_life.rs) mitgezogen werden.

Das Spiel nutzt derzeit LOD0. Rundgang und Posen hängen nur von der Zeit ab und laufen bei jedem Spieler für sich.

Neu erzeugen: `python -B katze.py` (braucht numpy).
