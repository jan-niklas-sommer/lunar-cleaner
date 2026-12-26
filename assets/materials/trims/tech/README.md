# E151 – EIS-01 Space-Tech

Eigene, editierbare PBR-Veredelung auf vorhandenen, rein dekorativen Spielformen. Keine zusätzlichen Bauteile, Überlagerungsflächen, Funktionsgeometrie oder Dritttexturen. Gestalterisches Ziel: ruhige kaltblaue Email-/Metalloberflächen, sparsame industrielle Markierungen, eingelassene Linsen und isolierende Keramik. [Vier Originalregister und getrennte Emissionsmaske](preview_sheet.jpg).

| Register | Verwendung |
|--|--|
| 0 Inspektions-/Gehäuseblech | Serviceklappen, sichtbare Gehäusepaneele, ausgewählte feste Versorgungshüllen |
| 1 Gefasster Lichtstreifen | vorhandene Zier-/Kontrolllinsen, vorhandene gefasste Anzeige-Rahmen |
| 2 Isolierkeramik | Schutzschale/Deckel der späten Werkzeuge, Speicher |
| 3 Optikring | vorhandene rein visuelle Zier-/Austrittsringe, Roboter-Austrittsblende |

**UV-Vertrag:** [E150 Industrial Metal](../common/README.md) bleibt maßgeblich; 512×512 je Karte, vier 128px-Register, 16px unabhängig extrudierte Ränder, U periodisch, V begrenzt, fünf Mips bis 32². Base Color und Emissive sRGB, Normal +Y und ORM linear (R Ao, G Roughness, B Metallic). Alle Charts pro tatsächlicher Flächenebene orthonormal, Röhren-/Ringcharts an Naht getrennt. Nominal 1024 px/m für hero-nahe Teile, bei breiten/kleinen Bauteilen lokal isotrop an tatsächliche Registerbreite angepasst. E151s Originalteile haben nachbindende unveränderte Vertexpositionen, Flächennormalen und Anker; keine koplanaren Decals. Bevel-/Rücklaufränder dürfen ihren originalen Finish behalten. Die Rohrsegmente sind im Spiel 1–10 m lang skaliert: der Mantel besitzt die separate Verschleißsemantik/UV, aber absichtlich seine ursprüngliche unbedruckte Grundfarbe; keine gedehnten Schilder. Feste Riser und Kupplungen verwenden das Trim mit eigenen zylindrischen Charts.

## Tatsächlich gebundene Modelle und Semantik für E154

11 sichtbare Werkzeugstufen (Feuerzeug, Sturmfeuerzeug, Einzel-/Doppelunkrautbrenner; alle sieben späten Kunstformen), beide Arbeitsroboter, sechs Versorgungs-GLBs (Gasanschluss, Pipeline, Rohr, Muffe, Solarzelle, Speicher). Bunsenbrenner E150 bleibt unangetastet, Feuerstein und Stahl sowie Figuren, Fahrzeuge, Gelände, Gasfeld und Rohrauflager ebenfalls. Alle ausgewählten GLBs verwenden die Originalgeometrie, Teilenamen, Anker und Gelenke.

- `E151_ExteriorPanel`, `E151_Enamel`, `E151_Ceramic`, `E151_Industrial`: statische originale Bauteilflächen. Scharniere, Griffe, Anzeigen/Optik und Gummidichtungen nicht pauschal übermalen.
- `E151_Optical{Ring,Strip,Core}_{Warm,Plasma,Teal}`: tatsächliche importierte sichtbare Optikteile. Originale GLTF-Emissionsfaktoren Null; aktives Material nur im vorhandenen tatsächlichen Nutzungszustand. Optikring/-strip verwenden Emissionsmaske, optischer Kern nur ursprüngliche benannte Linsenform. Keine zusätzliche Lichtquelle/Geometrie. Existing Status-Signal-Logik beider Roboter und echte Liefer-/Ladeinstrumente unverändert.
- `E154_SootExterior_common`, `E154_SootExterior_tech`, `E154_HeatFinish`, `E154_CondensationOuter`: ausdrücklich markierte, nicht emittierende, vorhandene Außen-/Metallflächen. Rohrmantel taggt nur äußerste Wanddreiecke, nicht Innenwand oder Stirnflächen. E154 darf lokale Oberflächenänderungen nur anhand dieser Semantik zuweisen; dynamische E151_Optical-Handles nicht umbiegen, da E151 sie unabhängig schaltet.

**Laufzeit:** `src/models/tech_finish.rs` liest die tatsächlichen Owner-IDs vom importierten Material, nicht übersetzte Labels. Ein inaktiver Quellhandle und ein eigener gecachter aktiver Handle pro Originalmaterial, unabhängig von Instanzanzahl. Keine zusätzliche Materialkopie pro Partikel, kein Originalmaterial mutiert. ToolMount/Players/LocalAim+gültiger Blick bzw. bestätigter ToolMotion-Lichtimpuls; Roboter ausschließlich `working`; Versorgung über GasFlow, SolarFlow und PowerNetwork. Bei Wechsel, Fahrzeug oder despawn kein falsches Restlicht; ModelTint/Ghost niemals überschreiben. Cooldown und kosmetischen Verschleiß behandelt E154 separat.

## Reproduktion

```text
python -B assets/materials/trims/tech/atlas.py
python -B assets/materials/trims/tech/validate_atlas.py
python -B assets/materials/trims/tech/rebuild.py
python -B assets/materials/trims/tech/check.py --against 23e3b33
```

`atlas.py` erzeugt alle vier Karten vollständig deterministisch aus NumPy/Pillow, nutzt Fira Sans (Projektfont SIL OFL 1.1) ausschließlich für den beschrifteten Previewbogen. `rebuild.py` ruft nur die vorhandenen Generatoren für die 19 E151-GLBs auf. Deren Hooks in `tools/make_hand_models.py` und `tools/model_art.py` binden die Originaltrims via `finish.py` nach dem frischen geometrischen Export; E150-Bunsen bleibt byteidentisch. Alle 19 GLBs und vier PNGs waren im tatsächlichen Rebuild exakt bytegleich. (Das direkte `finish.py` ist nur für frische, untexturierte Exportdateien; absichtlich keine doppelte Bindung.)

`check.py` vergleicht optional jede tatsächliche Vertex-/Normalen-Dreiecksmultimenge und alle Node-/Anchor-Daten gegen den Originalstand, prüft alle UV-Tangenten/Abstände, Texturpfade, Sampler und die originale Null-Emission. Die reine Blender-Swatch-Vorschau `preview_pbr.py` ist eine Materialstudie, nicht native Spielabnahme.

**Rechte:** Originale Projektarbeit auf den eigenen Eisplanet-Modellen. ambientCG/Poly Haven/Lucide waren nur zuvor geprüfte freie Alternativquellen; keine Texture, kein fremder Mesh, kein Drittlogo übernommen. Bevy 0.20.1/glTF 2.0 Originalmaterial-Pipeline; keine neue Laufzeitbibliothek.
