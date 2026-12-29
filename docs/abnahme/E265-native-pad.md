# E265 native Wald-Controller (Quelladapter)

Einmalige native Abfrage realer Bevy-Gamepads vor bestehendem ControlFrame.
Gleiche E121-Standards: radial 0,18, 2 rad/s Look (50ms Cap), South Sprung,
RT Werkzeug, LS Sprint, LB/RB Werkzeugwahl, Start Pause, D-Pad Up Karte,
D-Pad Right Shop, West Interaktion, East Zurück. Maus/Keyboard haben
Vorrang bei aktiver Bewegung/Blick; keine künstlichen Tastaturereignisse.
Focus-/Scene-/Menu-/Map-/Fahrer-/Reconnect-Gates mit Neutral-Release-Arming,
kein Trigger-Hold über einen echten Menü-/Fokuswechsel. Nur ein tatsächlich
bedienter Controller; echter Native-Owner entscheidet Werkzeug-/Shop-/Map-
Aktion und konsumiert Kanten einmal, dieselbe Session tickt danach.

Keine Fahrzeugsteuerung überschrieben (bestehende Fleet nutzt eigenes
identisches Pad-Gerät nur wenn tatsächlich im Fahrzeug). Keine behauptete
Rebinding-/Controller-Hardware-Abnahme; tatsächliche native Registrierung
und Gameplay-/Map-/Pause-Kanten sind der nächste Anschluss. Regressionen
geschrieben, keine Tests/Builds ausgeführt.

Statische QA: Re-Arm benötigt echte neutrale RT/LT-Analogwerte ≤0,12, nicht nur digitale Triggerfreigabe. Nichtfinite Rohsticks/Trigger sperren Eingabe und verlangen neue Neutralfreigabe.

## Tatsächlicher Feldbuch-Native-Anschluss (Quellstand)

Der vorherige pure Adapter ist jetzt am echten `FOREST_FIELDBOOK=1`-
Native-Input eingetragen. Keine Ausführung/Compilation/Geräteabnahme.
Einmaliges neutral-gegatetes Pad-Sample nach tatsächlichen InputSystems und
Feldbuch-Intents vor Map/Kamera/ControlFrame. Nur akzeptierte reale Entity aus
zurückgegebenem Frame, keine beliebige erste Pad-Wahl. Capture bei wirklichem
Controller-Input. Tatsächlicher Fokus-/Scene-/Frost-/Pose-/Modal-Gate und
Default-Deadzone 0,18, Maus/Tastatur-Priorität beim Merge. Start echte Pause,
D-Pad Up bestehende Karte, East/Karte schließt in eigenem Modal, D-Pad Right
bestehende Werkbank mit normalem Pause-Back-Stack nur mit lokaler Economy.
Kein Gastkauf, keine gefälschte Taste. Karten-Navigation verwendet dieselbe
neutral-gegatete Probe genau einmal und verwirft alle Motion-/Action-Werte;
beim tatsächlichen Schließen wird erneut disarmt, auch wenn die Karte per
Tastatur statt per Controller geöffnet/geschlossen wurde. Bumper wählen ausschließlich
bereits besessene unterstützte echte Katalogeinträge über die existierende
`ShopAction::Select`-Authority; keine Kauf- oder gleichzeitige Wärmeaktion.
Der echte RT-Zustand der akzeptierten Entity ergänzt den Map-Rearm-Latch;
neutraler Pad-Rearm bleibt auch bei ausbleibender Probe verpflichtend.

Offen: tatsächliche Native-/Hardware-/Fokus-/Controller-Abnahme, Fleet-Sitz-
und Garagekontext derselben akzeptierten Entity; keine zwei Input-Owner.
