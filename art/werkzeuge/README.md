# Werkzeuge und Waffen (noch nicht ins Spiel eingebaut)

Eigene, markenfreie Modelle im Stil von Ticket E226, einzeln zur Freigabe.

- Bauen: `python -B werkzeuge/<name>/build.py` (im Ordner `art`); Baukasten `handkit.py`, gebaut in Dezimetern, gespeichert in Metern
- Prüfen: `--pruef <pfad.glb>` schreibt eine 10-fach vergrößerte Kopie für `pruefen.py` (6 mm dort = 0,6 mm echt); `--schweben` sucht lose Teile
- Vorschau: `werkzeug.html?m=<name>`
- Achsen: +X rechts, +Y oben, -Z vorn, Ursprung = rechte Hand (`Grip_R`); Ankernamen wie im alten Spielmodell

| Nr. | Gerät | Stand |
|---|---|---|
| 1 | feuerstock | freigegeben |
| 2 | feuerzeug | freigegeben |
| 3 | sturmfeuerzeug | freigegeben |
| 4 | bunsenbrenner | freigegeben |
| 5 | unkrautbrenner | freigegeben |
| 6 | doppel_unkrautbrenner | freigegeben |
| 7 | flammenwerfer | freigegeben |
| 8 | grosser_flammenwerfer | freigegeben |
| 9 | lava_gun | freigegeben |
| 10 | lavawerfer | freigegeben |
| 11 | plasmapistole | freigegeben |
| 12 | plasmagewehr | freigegeben |
| 13 | plasmawerfer | freigegeben |

## Feuerstock
Stein (`Joint_Stone`) und Schlagstahl (`Joint_Strike`) sind getrennt; beim Schlagen wandert der Stahl 8,3 cm nach links. Beide sind etwas größer als im alten Modell, dazu kommt eine hängende Schlaufe hinten am Stahl.

## Feuerzeug
Austritt wie im alten Modell bei (0, 0.083, -0.045). `Joint_Dial` ist jetzt die Achse des Reibrads (0, 0.0765, 0.009), Drehung um +X (Daumen zieht oben zum Spieler). Feuerstein, Funkenbahn und Trichter liegen in einer Linie; `build.py` prüft Freilauf und Funkenbahn.

## Sturmfeuerzeug
Eigene Form statt umgefärbtem Feuerzeug. Austritt wie bisher bei (0, 0.083, -0.045), die Düse selbst sitzt im Korb bei z -0.030. `Joint_Dial` ist jetzt der Flammenregler links am Gehäuse (Drehung um X), neu ist `Joint_Button` (Zündknopf, 3,5 mm Hub nach -Z). Die Handschlaufe hängt rund 5 cm unter dem Boden.

## Bunsenbrenner
Austritt wie im alten Modell bei (0, 0.045, -0.20). Gasweg: Kartusche, Schlauch, Ventil im Gehäuse (Abzug), Luftring, Brennrohr. Neu sind `Joint_Dial` (Luftring, Drehung um Z, 0° = offen und blaue Flamme, 45° = zu und gelbe Flamme) und `Joint_Trigger` (Abzug, 4 mm Hub nach +Z). Kartusche und Schlauch ragen unten und links über das alte Modell hinaus.

## Unkrautbrenner
Austritt wie im alten Modell bei (0, 0.04, -0.48), der Flammkopf ist rund 10 cm breit. Gasweg: Quertank, Ventilblock, Kupferleitung, Vorwärmspirale, sieben Düsen. Zündung: `Joint_Button` (Knopf hinten, 3,5 mm nach -Z) zündet die kleine Zündflamme oben am Kopf bei (-0.0215, 0.060, -0.484), `Joint_Trigger` (4 mm nach +Z) gibt die Hauptflamme frei.

## Doppel-Unkrautbrenner
Anker wie im alten Modell: Austritte bei (±0.15, 0.04, -0.48), linke Hand bei (-0.16, 0.04, -0.25) an einem senkrechten Griff. Jede Bahn hat Tank, Rohrarm und Kopf mit Zündkerze für sich, der gemeinsame Abzug `Joint_Trigger` (4 mm nach +Z) öffnet beide.

## Flammenwerfer
Anker wie im alten Modell: Austritt (0, 0.06, -0.42), linke Hand (-0.11, 0.02, -0.18) an einem senkrechten Holzgriff. Weg: Druckluftflasche, Brennstofftrommel, Ventil (`Joint_Trigger`, 4 mm nach +Z), Kühlrohr, Düse. Die Glühwendel im Trichter ist dauerhaft glühend modelliert (Material `Glow`).

## Großer Flammenwerfer
Anker wie im alten Modell: Austritt (0, 0.06, -0.60), linke Hand (-0.17, 0.04, -0.31) an einem Bügel. Weg: Kessel, Dampfdom, Brennstofftank rechts, Leitung, Düsenkranz. Gezündet wird am Glutkorb in der Mündung (dauerhaft glühend, Material `Glow`). `Joint_Trigger` (4 mm nach +Z), `Joint_Dial` ist das Handrad hinten (Drehung um Z). Die Rückwand reicht bis z +0.085, das Handrad bis z +0.097.

## Lava-Gun
Anker wie im alten Modell: Austritt (0, 0.06, -0.53), linke Hand (-0.14, 0.03, -0.23). Prinzip Heißklebepistole: Basaltstab hinten, Vorschub über den Abzug, Schmelzkammer mit Heizkabeln, Keramikspitze. `Joint_Trigger` (4 mm nach +Z), `Joint_Rod` ist der Basaltstab (wandert beim Auslösen bis 12 mm nach -Z). Lava und Tropfen: Material `Lava` (leuchtet).

## Lavawerfer
Anker wie im alten Modell: Austritt (0, 0.06, -0.46), linke Hand (-0.14, 0.03, -0.23). Weg: Schmelztiegel, Trommel mit fünf Lavakugeln, Schlagbolzen mit Feder, Krater. `Joint_Trigger` (4 mm nach +Z), `Joint_Plunger` (Schlagbolzen, 45 mm nach -Z), `Joint_Spring` (Feder, dabei in Z auf 2,25 strecken), `Joint_Drum` (je Schuss -72° um Z), `Joint_Ball` (Kugel vor dem Rohr, Kind der Trommel; beim Schuss ausblenden, unter dem Tiegel wieder wachsen lassen).

## Plasmapistole
Austritt (0, 0.06, -0.26), nur rechte Hand. Weg: Batterie links, Elektrode in der Glaskugel, Blitze, drei Kupferspulen, Mündung (der ganze Weg ist auf der Achse frei). `Joint_Trigger` (4 mm nach +Z), `Joint_Arcs` sind Elektrode und Blitze (zum Flackern sprunghaft um Z drehen). Material `Plasma` leuchtet; die Ladeanzeige hinten sind fünf feste Lampen.

## Plasmagewehr
Anker wie im alten Modell: Austritt (0, 0.06, -0.56), linke Hand (-0.13, 0.03, -0.24). Zwei Läufe bei x ±0.019, sie schießen abwechselnd (L zuerst), zusammen doppelt so schnell wie die Pistole. Weg: Blockbatterie rechts, Kippröhren oben, Glasläufe mit Spulen, Mündung. `Joint_Trigger` (4 mm nach +Z), `Joint_Cell_L/R` sind die Plasmafäden (beim Schuss in X und Y auf 2,6), `Joint_Tube_L/R` die Glühwendel (in X und Z auf 1,8).

## Plasmawerfer
Anker wie im alten Modell: Austritt (0, 0.06, -0.57), linke Hand (-0.13, 0.03, -0.24). Weg: Reaktor im Rumpf (Bullaugen), Kupferleitungen, drei Greifarme, Plasmaball. `Joint_Trigger` (4 mm nach +Z), `Joint_Ball` ist der geladene Ball (nach dem Schuss von 0 auf 1 wachsen lassen, 2 Sekunden), `Joint_Arcs` sind die Lichtbögen (in 120-Grad-Sprüngen um Z drehen), `Joint_Prop` ist der Kühlpropeller (dreht um Z beim Laden). Ball und Bögen schweben mit Absicht.
