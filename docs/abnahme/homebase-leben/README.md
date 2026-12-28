# Leben in der Homebase

Szene: spielbarer Waldplanet `forest_planet_play`, Haus an der Startposition. Der Globus stellt bisher keine Homebase auf, dort ändert sich nichts.

| Vorher | Nachher |
|---|---|
| Starre Kristallflammen, kein Feuerschein | Gemalte Flammen in drei Ebenen, Funken und flackerndes Licht im Raum |
| Kupfertopf mit Lava, stehender Dampf | Emailletopf mit Gemüsesuppe, Blasen, rührendem Löffel und Dampf |
| Niemand zu Hause | Rote Katze mit Körbchen und eigenem Tagesablauf |

![Vorher links, nachher rechts](vorher-nachher.jpg)

![Stationen der Katze](katze.jpg)

Bewegung aus dem laufenden Spiel: [Feuer](feuer.gif), [Suppe](suppe.gif), [Laufen](laufen.gif), [Putzen](putzen.gif).

## Rundgang

Die Runde dauert knapp fünf Minuten: am Feuer sitzen und putzen, vor dem Herd warten, neben dem Teppich putzen, aus der Haustür schauen, an den Sesseln vorbei, im Körbchen schlafen. Mit `FOREST_CAT_SECONDS=<Sekunde>` startet eine Prüfaufnahme an einer beliebigen Stelle.

## Geprüft

- Alle Tests von `forest_planet_play`, darunter drei neue: Runde geschlossen und ohne Sprünge, weiche Übergänge zwischen den Bewegungen, Funken bleiben im Kamin.
- Haus: Modellprüfung in drei Stufen, 17 Bewegungsprüfungen, Maße und Laufwege ohne Fehler.
- `texturen/pruefung.json` nennt für die Homebase drei Abweichungen in Form, Knoten und Clips. Das ist der neue Suppentopf gegenüber dem festen Vergleichsstand `1c5d6d6f`.
- Die Katze wurde an sechs Stationen im Spiel angesehen. Das Körbchen hat einen Kollisionskörper, die Katze bewusst nicht.

## Offen

- Kein Ton für Feuer, Suppe oder Katze.
- Feuer und Katze laufen bei jedem Spieler für sich. Im Koop kann die Katze bei beiden an verschiedenen Stellen sein.
- Bildrate nicht gemessen.
- Playtest-Feedback ausstehend.
