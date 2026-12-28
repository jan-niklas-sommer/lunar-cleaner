# Kollision und Türen der Gebäude

Maschinenlesbar in [kollision.json](kollision.json), erzeugt und gegen die Modelle geprüft mit `python -B kollision.py`. Alle Maße in Metern im Modellraum des GLB (+Y oben, −Z vorn). Die Planetenkrümmung der E81-Basis ist nicht eingerechnet.

![Grundriss: orange und blau Collider, grün begehbar bei geschlossenen Seitentüren, gelb Tür zu, violett Tür offen](review/base/kollision.jpg)

## Blockhaus

`homebase.kaesten` (min/max), `homebase.zylinder` (Mitte x/z, Radius, y-Bereich) und `homebase.rampe`. Die Körper stehen nur in der JSON-Datei, im GLB liegt weiterhin nur `COL_Lavatopf`.

- **Boden** 12 × 14 m, Oberkante y 2,80. Der Raum darunter ist gemauert, also als voller Block behandeln.
- **Rampe** von (0, 2,80, −7) nach (0, −0,10, −17), 4 m breit, Geländer bei x ±2,08.
- **Portal** 2,60 m zwischen den Wandkästen, Sturz bei y 5,20.
- **Erdball** als Zylinder mit Radius 1,50 um (0, −1,25). Die Ausweichstartplätze (±1,2, −2) liegen darin und müssen verlegt werden. Frei sind zum Beispiel (±2,2, −3), (±1,2, 0,9) und (±1,2, 2).
- **Fensterrahmen, Vorhänge und Fensterläden** ragen bis 0,2 m vor die Wand und haben bewusst keinen Collider. Topfregal und Hochregal hängen über Möbeln.
- **Galerie** auf y 5,45 ist Dekoration. Die Leiter blockiert nur.

Geprüft mit Spielerradius 0,35 m (`collision_radius_m`): Halle, Küche, Kamin, Esstisch, Leseecke, Werkbankplatz und Schlafzimmer sind erreichbar. Beide Seitendurchgänge sind offen begehbar und geschlossen dicht. Auf Körperhöhe liegen 0,03 % der Modellfläche außerhalb der Collider.

## Türen im Blockhaus

Keine Clips im GLB. Das Spiel dreht die Knoten um lokal +Y, Dauer 0,65 s, Kurve `3t² − 2t³`. Der Winkel ersetzt die Rotation des Knotens. Der Türcollider ist `blatt_lokal` und dreht mit.

| Knoten | geschlossen | offen | Lage im GLB | Versatz offen (z) |
|---|---|---|---|---|
| `Haustuer_0` | 0° | −98,55° | offen | 0 |
| `Haustuer_1` | 0° | 98,55° | offen | 0 |
| `Seitentuer_L_0` | −90° | 0° | geschlossen | +0,11 |
| `Seitentuer_L_1` | −90° | −180° | geschlossen | −0,11 |
| `Seitentuer_R_0` | −90° | −180° | geschlossen | +0,11 |
| `Seitentuer_R_1` | −90° | 0° | geschlossen | −0,11 |
| `Schlafzimmertuer` | 0° | 145° | 100,27° | 0 |

- Die Seitentüren hängen in der Wandmitte. **Den Versatz mit derselben Kurve auf die Knotenposition addieren**, sonst schneidet das Blatt ab etwa 45° in die Leibung.
- Die Schlafzimmertür auf 145° stellen. In der gelieferten Lage von 100° ist der Durchgang zum Bett für den Spieler zu eng.
- Bei Host und Gast nur den Zustand offen/geschlossen übertragen, der Winkel folgt daraus.

Alle Schwenkwege sind in 25 Schritten gegen das Modell geprüft und frei.

## Werkstatt und Hangars

Die `COL_*`-Netze (Boden, Rampe, Dach, Pfosten, Werkbank) und die Clips stammen unverändert aus dem Vertrag: `Door_service_cycle`, `Lift_service_cycle`, `Authoring_Door_Sweep_Open_Close_Open`. Der Hangarclip bewegt die Torsektionen.

**Lücke:** Die sichtbaren Fachwerkwände haben im Vertrag keinen Collider. Vorgeschlagene Kästen stehen je Gebäude unter `nebengebaeude.*.sichtbare_waende_ohne_collider`. Kisten, Fässer und Öfen in den Hangars sind ebenfalls ohne Collider und nicht erfasst.
