# EIS-01 — Homebase und Beschriftungen

Eigene Baugruppenoberflächen für die bestehende prozedurale E81-Station. Kein externes Bildmaterial, keine zusätzliche Engine-Abhängigkeit, keine Veränderung an Stationsmaßen, Kollision, Ökonomie oder Speicherprotokoll. Die Optik folgt der bestehenden Eisplanet-Palette: frostiges Blau/Grau, Keramik, dunkles beschichtetes Metall, sparsam Amber und Teal.

## Materialregister (512 × 512 px)

| Reihe | Verwendung |
|---|---|
| 0 | Kaltgeprägter rutschhemmender Deckbelag, abgerundete Rippen |
| 1 | Gekantetes Rahmenblech, gefasste Verschraubungen |
| 2 | Gedämmte Kassetten, Dichtlippen und vorgestanzte Wartungsmulden |
| 3 | Geschlossenes Kabel-/Versorgungsprofil, verriegelte Kappen und Warnmarkierung |

`decals/` ist eine separate beschriftete Emaille-/Druckoberfläche (Heimatzone, Werkbank, Servicetor und Wärme-Warnschild). Piktogramme und Serienkennungen sind selbst gezeichnet. Schrift: die im Repo vorhandene Fira Sans/Fira Mono aus `assets/fonts/`, SIL OFL 1.1, [Quellen und Lizenzen](../../../fonts/QUELLE.md). Keine zusätzliche Schriftdatei oder Fremdtextur.

Gemeinsame [E150-Konvention](../common/README.md): 4 × 128 px, davon je 96 Zeichenfläche und 16 px extrudierte Schutzkante pro Seite. Farbtextur sRGB; Normalen linear (+Y, glTF); ORM linear R AO / G Rauheit / B Metall. Native Bevy-Assets verwenden trilineare Filterung mit 5 Mips (512–32), U Repeat, V Clamp; für die Schilder U Clamp. Der E150-Loader erkennt auch `materials/trims/station/decals/{base_color,normal,orm}.png`. Gesamter theoretischer RGBA8-Mipspeicher aller sechs 512² Texturen: **8.380.416 Bytes** (~7,99 MiB), zwischen Materialfarben geteilt, nicht je Fläche vervielfacht.

UV0 für die Station hat physische Texeldichte 320 px/m (1,6 m pro U-Periode, ~0,30 m pro V-Band). Breite echte Modulflächen werden innerhalb derselben Ebene unterteilt. Keine zusätzliche deckungsgleiche Fläche. Deck/Gehen/Parken behalten ihre Unterschiede, Rahmen und Kassetten verwenden nur passende schmale Bauteilflächen; Fasen und große ruhige Dachflächen bleiben einfarbig. Tangenten werden explizit mit der UV-Basis ausgegeben. Die Beschriftungen ersetzen die tatsächliche lackierte Fläche der soliden Plaketten, nicht die Geometrie in einer schwebenden Texturplane.

Die Werkbank erhält im rechten Unterschrank einen echten Wartungsraum, eine geführte Schiebelamelle und eine Abdeckung für deren Bewegungstasche. Die Deckplatte behält ihre Maße. Die beschriftete Lamelle bewegt sich als ein Child-Root samt ihren PBR-Teilmeshes; sie fährt innerhalb des Stationsmöbelvolumens, außerhalb des Laufwegs. Nahe tatsächlich verbundene Spielfiguren lösen rein visuell die Öffnung aus. Keine neue Kollisions- oder Spielaktion. Die Arbeitsfläche bleibt bewusst glatt; die physisch eingelassene Arbeitsleuchte am Tischrand bleibt lokal. Servicetor und Wärme-Warnschild verwenden kontrastreiche, matt gedruckte Emaille (Elfenbein mit dunkler Schrift bzw. Amber), die auch im vorhandenen tiefen Schatten lesbar ist. Kein zusätzliches Deckenspotlicht und keine emissive Vollfläche. Die Dachoberseiten werden als `Hangar / RoofExterior` ausdrücklich von der Innendecke getrennt (für E154). Kein pauschales Frostmaterial für alle Stahl- und Deckflächen.

## Quellen bearbeiten und exportieren

```text
python assets/materials/trims/station/atlas.py
python assets/materials/trims/station/validate_atlas.py
blender -b -t 4 --python assets/materials/trims/station/preview_pbr.py
```

Der Atlasquelltext enthält deterministische, bearbeitbare Formen und Schichtdefinitionen. Die Blender-Prüfbühne zeigt Material unter Streiflicht an echten abgeschrägten Flächen, ist jedoch keine Spielabnahme. [Blender-Prüfansichten](../../../../docs/review/e153/README.md) und native Spielprüfungen liegen separat.

[ambientCG-Lizenz](https://docs.ambientcg.com/license/) und [Poly Haven](https://polyhaven.com/license) wurden als freie CC0-Texturquellen geprüft. Keine Assets dieser Anbieter wurden übernommen: die aktuellen Kassetten, Servicezeichen und Warnstreifen sollen maßstäblich und einheitlich zum bereits bestehenden Modell passen.
