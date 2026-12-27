# Hovercraft (vom Auftraggeber freigegeben, noch nicht eingebaut)

- Eigenes, markenfreies Modell ohne Online-Vorlage. Maße aus `work/hovercraft.glb`.
- Ursprung wie bisher: Der Boden liegt bei y = -0,5 (Schwebehöhe), die Schürze endet bei -0,39.
- Gelenk- und Ankernamen wie bisher, einschließlich `Joint_Propeller`, `Joint_Beam_L/R` und `Joint_Nozzle_0..8`.
- Der Balken ist 10 m breit und schiebt auf einem festen Innenrohr, das bis rund 18 m Breite reicht. Der Gasschlauch endet am festen Mittelteil und muss nicht animiert werden.
- Abweichend, bei der Integration anpassen:
  - Geschlossene Kabine statt offenem Fahrstand: Dach bis y 2,56, die Statusanzeige in `fx/machines.rs` (y 2,13, z -1,1) läge jetzt im Innenraum
  - Steuer (-0,60, 1,545, -2,29) statt (-0,60, 1,755, -2,28), Kamera y 2,20 statt 2,24, Anzeigen y rund 1,67
