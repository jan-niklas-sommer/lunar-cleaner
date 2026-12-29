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
