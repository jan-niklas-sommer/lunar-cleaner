# E256 – Low behält tatsächliche Bodenschnee-Materialität (Quellstand)

- Bislang führte Low in der realen nativen Fieldbook-Session stets das
  untexturierte originale Standardmaterial. Low verwendet nun wie Balanced
  und High **denselben** einzelnen vorhandenen `GroundSnow`-Pigment-Owner,
  dieselben tatsächlichen, freigegebenen Claude C/N/ORM-Herkunftspfade,
  nachgewiesene geladene Asset-Handles, Farbräume, Format, vollständige Mips
  und Repeat-Sampler. Die drei Originale bleiben auch bei Low erforderlich;
  kein fehlendes Original wird als erfolgreich geladener Effekt behauptet.
  Fehlende, unzulässige oder veränderte Bindung → bestehende eigene
  Materialsubstitution sicher zurücknehmen, echtes Original-Fallback.
- Low hat den tatsächlichen bestehenden body-space Chart mit Detail `.45`
  statt des alten vollständigen Abbruchs. Farb-Pigment und ORM AO/Roughness
  sind dieselben drei stetig gewichteten vorzeichenrichtigen triplanaren
  Originalcharts, gefilterte explizite Ableitungen vor Dither, keine harte
  dominante Achse, keine neue Detail-Textur/Cube-Naht oder UV. Der echte
  Geometrienormal und vorhandene Vertexpigment bleiben Grundlage. Nur
  6 statt 9 Original-Map-Samples im Nahdetail-Pfad: keine Normalmap-Samples
  oder Slope-Rekonstruktion, kein High-Mikrokristall/Scatter, engerer stetiger
  Distanz-Fade als Balanced (`.62`) und High (`1.0`). Nicht behauptet: exakt
  33% GPU-Zeit-Ersparnis, weniger VRAM oder bereits geprüfte Shader-Pipeline.
- Balanced und High behalten ihre unveränderten Detailwerte, tatsächlichen
  Normal-, Mikrofacet- und AO/PBR-Lichtpfade. Kein neuer Renderer, Asset,
  Materialslot, GPU-Pass, Shader-Dateipfad, Schmelz-/Welt-, Geometrie- oder
  Kontakt-Owner. Alter ausgewählter Balanced-Start sowie historische
  Nicht-Fieldbook-Routen unverändert. Ein Profilwechsel aktualisiert nur
  denselben tatsächlichen materialbezogenen Chart; keine Mesh-Neuerzeugung.
- Paired Terrain LOD bleibt exakt Medium/High wie zuvor: aktueller bestehender
  `terrain_paint_current`-Dither-Witness verweigert Low weiterhin. Bei
  Profilwechsel wird die echte alte Lease durch ihren bestehenden Renderer
  abgebrochen, niemals eine fremde Range oder Geometrie behalten. Low hat
  durchgehend das reale pigmentierte aktuelle Atomarpaar. E256 Terrain-
  Handoff, canonical Snow/Earth-Handles und PBR-VisibilityRange unverändert.

## E250/E256 spätere zusammengefasste tatsächliche Prüfung

Gleicher aktueller Seed/Kameraschwenk, Hauch-Nahaufnahme, weit verschneite
Straße/Hänge/Cube-/Chunk-Kanten, High→Low→Balanced und Rückkehr. Tatsächlich
sichtbare Original-Farb-/Roughness-Details mit niedrigerem Nahdetail,
keine Normalrelief-Falschbehauptung, keine Farb-/Mip-Sprünge oder grüne
Löcher/Überblendungsreste. Fehlende/abweichende Originaltextur verweigert
Pigment eindeutig. Gleiche echte Frost-/m²-/Kontaktdaten und Render-
Geometrie, aktuelle Asset-/View-Ownership, realer Shader-/P50/P95/GPU-/VRAM-
Vergleich und Kosten; kein Produktdefault geändert. Keine lokalen Tests,
Compilerläufe, GPU- oder sonstige tatsächliche Abnahme durchgeführt.
