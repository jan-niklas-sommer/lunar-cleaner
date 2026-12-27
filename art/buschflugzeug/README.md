# Buschflugzeug (vom Auftraggeber freigegeben, noch nicht eingebaut)

- Eigenes, markenfreies Modell. Referenz nur als Vorschaubild betrachtet, keine Geometrie übernommen:
  „Cessna172“ von KOG_THORNS (CC BY), https://sketchfab.com/3d-models/cessna172-d1b15841c29c43d0862667300bad55a4
- Gelenk- und Ankernamen wie `transport/cessna.glb`. Propeller dreht um Z, Räder um X. Die Bugradgabel hängt an `Joint_Steer_N` und lenkt mit.
- Abweichend, bei der Integration anpassen:
  - Radradius 0,37 m (Bug 0,30 m) statt 0,26 m (0,23 m): `models/transport.rs` und `vehicles/terrain_contact.rs`
  - Reifenbreite 0,30 m (Bug 0,23 m)
  - Hauptradmitte x 1,24 / y 0,37 statt 1,22 / 0,26; Bugradmitte y 0,30 statt 0,23
  - Pilotenplatz x -0,32 statt -0,12, Kamera, Steuerhorn und Anzeigen entsprechend
  - Propellernabe y 1,44, z -3,16 statt 1,25, -3,30
  - Auspuffende (-0,20, 0,69, -1,90), der Effekt in `fx/machines.rs` steht noch auf y 0,93
