# Arbeitsfahrzeuge (E45)

**Urheber:** im Projekt neu prozedural modelliert; Eisplanet / Lasse Löseke, mit KI-Unterstützung. Keine Drittmodelle/-texturen, keine Markenlogos. GLB und Generator sind Originalbestandteile des Projekts; Bearbeitung und Weitergabe zusammen mit diesem erlaubt, keine zusätzliche Fremdlizenz. Generator: [vehicle_models.py](../../../tools/models/vehicle_models.py), Python-Standardbibliothek, offline.

Alle Düsen und Leitungen sind stilisierte **rein visuelle** Spielgeometrie, keine technische Auslegung eines realen Brenners/Antriebssystems.

## Betrachtete Konstruktionsreferenzen (keine Assets übernommen)

- Geräteträger: [winterliches Kommunalfahrzeug mit frontseitigem Arbeitsanbau](https://www.620ckrm.com/2025/12/11/snowplows-a-necessary-danger-on-the-prairies/). Formprinzip: Chassis, abgestützte Konsole statt frei schwebendem Anbau, getrennte Kabine/Ladung, sichtbare Radfreiräume. Eigene Ausstattung und Farben.
- Hovercraft: [segmentierte umlaufende Schürze und geschütztes Heckgebläse](https://britishhovercraft.com/products/the-coastal-pro-macv-range); offen sichtbarer Sitz, struktureller Schutzring samt Streben, gerundete Wanne.
- Raumschiff: eigenständiges fiktives Eisräum-Schwebefahrzeug statt reales Waffenmodell. Leitbild aus der Hebebühnen-/Geräteträger-Konsole der obigen Bilder: sichtbare Lager, Seitenforken, eingezogene Balken, klar getrennte Gehäusepaneele. Kein reales Triebwerksprinzip modelliert.

## Aufbau und Bewegungsanker

- `unimog.glb`, `unimog_lod.glb`: Fahrgestell und Achsen, separate Reifen, ausgesparte Radläufe, gerahmte Kabine mit Sitz und Instrumenten, eingefasster Ladekörper in Gurten, sichtbare abgestützte Konsole und ausziehbare Arbeitsfront. Sitz -0,52 / 1,85 / -1,50; Arbeitsbezug z=-3,4.
- `hovercraft.glb`, `hovercraft_lod.glb`: zusammenhängende Wanne und umlaufende Schürzenabschnitte, Cockpit mit Scheibe/Geländer, eingelagerter Rotor mit Schutzring und Schutzstreben, seitliche Ladekörper und flache Arbeitsfront. Sitz -0,60 / 1,35 / -1,80; Arbeitsbezug z=-5,0; Schürze reicht bis y=-0,39 m bei 0,5 m Schwebhöhe.
- `raumschiff.glb`, `raumschiff_lod.glb`: konsistenter gefaster Rumpf, durchscheinende eingesetzte Kanzel, Innenraum, Schulterflügel mit gelagerten sichtbaren schwenkbaren Pods, zurückziehbarer zentraler Arbeitsbalken. Sitz -0,65 / 2,25 / -5,20; Arbeitsbezug z=0. Die Düsen sind visuelle Auftau-Effektanker.
- Achsen +X rechts, +Y oben, −Z vorwärts, Meter. Alle `Seat_Driver` und `Seat_Helper` benennen denselben exklusiven Fahrerplatz; `Ground`, `Camera`, `Nozzle`, `NozzlePivot`, `Effect` stabil in allen LODs.
- `Joint_Beam_L/R` skaliert sichtbare Rail-Auszüge auf die wirkliche Breite. `Joint_Nozzle_0…` folgt einzeln, die Düsen selbst werden dabei nicht verbreitert. `Joint_Propeller`, `Joint_Steer_`, `Joint_Wheel_`, `Joint_Engine_` reagieren auf tatsächliche Fahrt bzw. Flugmodus. Auf dem Schiff zieht sich der Ausleger bei Flughöhe zusammen, und die alte sichtbare (echte) Arbeitszone bleibt unabhängig vom Modell-Ladevorgang. LOD-Schwelle 140 m; derselbe Knotenbestand.
- Keine Änderung der Spiellogik, des Auftauens oder der Preise durch ModelSlot.

## Sichtnachweis / Grenzen

[Geräteträger](../vehicle_previews/unimog.png) · [Hovercraft](../vehicle_previews/hovercraft.png) · [Raumschiff](../vehicle_previews/raumschiff.png). Kontaktbögen: Front-3/4, Heck-3/4, Unteransicht, niedriges LOD. Eigenes Software-Raster derselben exportierten Dreiecke. Nach Betrachtung wirkten die anfänglichen runden Tankgurte abstehend; nachgezogen an die elliptische Ladekörperkontur. Noch zu prüfen im Bevy-Import: vollständige Breiten-/Rotor-/Düsengelenk-Bewegungsfolge, Pilot-Körperkontakt, nach Fahrerwechsel im Koop und dynamische LOD-Abnahme.


### GPU- und Bewegungsnachweise

- [Bevy-GPU-Kontaktbogen](../vehicle_previews/bevy_ec4e2c3.png): tatsächlicher statischer Import aller Varianten und ihrer LODs, **ursprüngliche** GLB-Modellrevision `ec4e2c3`. Gesichtet: insbesondere Anbaubalken, Innenraum, Ring und Verbindungen. Danach verbessern wir separat die Schiebeführung am Geräteträger/Hovercraft und den Freigang der schwenkbaren Schiffspods durch außenliegende Gabelrahmen. Der alte GPU-Kontaktbogen wird nicht als Beleg dieser nachträglichen Änderung ausgegeben.
- Neu betrachtet: [Geräteträger mit sichtbarer Teleskopführung in 5/6/7/8 m](../vehicle_previews/unimog_motion.png), [Hovercraft mit 10/12/14/16 m und verschiedenen Rotorstellungen](../vehicle_previews/hovercraft_motion.png), [Schwebeschiff 20/30/40/50 m, halb eingefahren/Flugstellung](../vehicle_previews/raumschiff_motion.png); oben Front, unten Unteransicht. Die Ansichten sind Offline-Rasterungen der tatsächlichen Modell-/Gelenkdaten; Skalierung pro Teilbild zur Lesbarkeit angepasst.
- `python -B tools/models/validate_vehicle_models.py` bestanden: Stichproben Rad/Fahrgestell 0,236 m, Radlauf 0,105 m; Überlappung der sichtbaren Auszugführung bei Maximalbreite 0,300 m (Geräteträger) / 0,600 m (Hovercraft); Rotor-Ringreserve 0,050 m. Konservative Abstände der rein fiktiven Schiffspod-Modellgeometrie zum Flügel 0,550 m und zur oberen Gabelquerstrebe 0,024 m. Exportaufbau, Puffer/Normalen, gleiche Anker/Gelenke und reduzierte Dreiecke bestanden (Geräteträger 15.892/6.756, Hovercraft 10.096/3.848, Schiff 8.836/6.332). Keine Behauptung über reale Bauteilauslegung, Physik oder dynamische Bevy-/Pilotabnahme.


## E73 Überarbeitung

Die oben genannte ältere GPU- und Grenzwertprüfung bezieht sich auf den vorherigen Modellstand. Der aktuelle Stand umfasst neu konstruierte Winterkabinen, echte Fahreraugen, bewegte Steuergelenke, zweigelenkige Armführung, gepolsterte Pack-/Fußfreiräume und die sitzenden Originalanzüge des Host/Gasts/Helfers. Aktuelle Anker, Maße, Prüfanweisung und Beleggrenzen: [E73](../../../docs/abnahme/E73.md).
