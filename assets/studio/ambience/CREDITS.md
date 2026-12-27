# E180 · Klangquellen und Rechte

Die vier WAVs in diesem Ordner sind vollständig projekt-eigene,
nichtmusikalische, deterministisch prozedural gestaltete Klangwirkungen
(CC0-1.0, soweit eigene Rechte an der generierten Ausgabe bestehen).
Erzeugung: `tools/studio/ambience/generate.py`; Seed/Filter/Loop-Design
im bearbeitbaren Quellcode, SHA-256 und PCM-Metadaten in `manifest.json`.
Kein externer Download, keine Musik, keine fremden Aufnahmen oder Samples.

- `ice_wind.wav` bearbeitet eine kleine Texturschicht des eigenen
  `audio/world/wind.wav` zusätzlich zu neuen originalen Rauschbändern;
  Quelle/Lizenz: [world/CREDITS.md](../../audio/world/CREDITS.md).
- `released_forest.wav` enthält die zirkulär spektral bearbeitete
  E110-Projektquelle `audio/ice_layers/forest_wind.wav`, zusätzlich
  neuem eigenem Wind, Blatt- und Zweigrauschen; [E110 README](../../audio/ice_layers/README.md).
- `hangar_air.wav` und `ice_storm.wav` sind von Grund auf originale
  nichtmusikalische Rauschgestaltungen, keine imitierte Aufnahme.
- Unveränderte E110 `forest_call_0..2.wav` werden im nativen Prüfstand
  direkt aus ihrem bestehenden Pfad genutzt (CC0-1.0).
- Der native Prüfstand und die separat dokumentierte Offline-Hörprobe
  nutzen ausschließlich vorhandene Firing-Order-Motor-WAVs
  (G-Klasse, 1900 rpm Last, Außen/Kabine, eigene Projektausgabe mit
  gepinntem MIT-Simulator Meenic; siehe [Engine-Credits](../../audio/engines/CREDITS.md))
  und die ursprüngliche `audio/world/motion_reserve.wav` des Projekts.
  Die Vorlage des vorhandenen Motor-Simulators und sein MIT-Hinweis
  verbleiben unter `tools/firing_order/upstream/LICENSE`.
- Keine Vervielfältigung der Engine-, Alarm- oder E110-Ruf-Dateien
  als neue Laufzeit-Assets. Der vollständige native WAV-Beleg und die
  getrennte Offline-Referenz sind ausschließlich Prüfaufnahmen.

Keine Lizenz für externe Assets impliziert oder angenommen.
