# Feldemaille: Fahrzeug- und Cockpit-Trims im Feldbuch-Stil

**Abnahmebeleg:** [Sechs kontrollierte Ansichten auf dem echten Geländewagen](Feldemaille-Fahrzeug-Vergleich.jpg). Oben sieht man zwei Aufnahmen derselben Geometrie, in der Mitte den Karosserieanschluss und den Instrumententräger. Die vier Streifen unten stammen unmittelbar aus den beiden Basisfarbtexturen. Rechts sind **drei Trim-Maps und die optionale Emaille-Palette** aktiv; der Farbwechsel der großen Haubenflächen kommt nicht vom kleinen Trim.

## Was aus dem Feldbuch auf dem Fahrzeug landet

Petrol aus dem Buchrücken wird zur Gummidichtung. Deren gerundete Lippen bleiben dunkel und matt, damit man sie nicht mit lackiertem Stahl verwechselt. Die Kabineneinlage erhält einen gedämpften Köper mit warmer Webkante; der Kontrast der ersten Fassung wurde nach Sichtung am echten Instrumententräger bewusst zurückgenommen. Auf dem geprägten Kühlblech sitzen kleine unregelmäßige Kanten entlang der tatsächlichen Schlitze; die Rückseite bleibt dunkel. Die gerollte Blechkante bekommt eine aprikosenfarbene Zierlinie, warmes Email und an der Rückfalzung frei liegendes Metall. Die Richtung der Pinselzüge ist im Albedo angelegt, das Streiflicht **nicht**.

Die freigegebene UI-Palette ist keine Flächenschablone: Petrol `#173D42`, Aprikose `#F5B272` und Creme `#FFF1CF` werden als optionale Lackfarben übernommen. Das helle Papiermint `#D5E8D9` wird für lackiertes Blech bewusst dunkler/matter übersetzt (bei der G-Klasse `#70AC9D` mit Creme `#EED4A8`); im direkten Licht bleibt eine Kante sichtbar. Kein zusätzliches Logo auf jedem Bauteil. Kein globaler Comicfilter auf Glas, Instrumentennadeln oder Reifen.

## Schnittstelle zum Kernteam

Runtime: `assets/studio/cozy/trims/vehicles/{base_color.png,normal.png,orm.png}`, je 512² RGB. Quelle: `tools/studio/cozy_trims_vehicles/field_enamel.py`. [Maschinenlesbarer Materialvertrag](../../../../assets/studio/cozy/trims/vehicles/material-contract.json). Die **bestehenden** E152-GLBs lesen weiterhin die kanonischen Frostline-Dateien; das neue Set aktiviert sich nicht selbst.

| Register | Bestehende glTF-Semantik | V: sichere Pixelzentren / 512 |
|---|---|---|
| 0 EPDM | Vehicle Exterior Trim Seal, Vehicle Cabin Trim Seal | 16.5–111.5 |
| 1 Gewebe | Vehicle Cabin Trim Composite | 144.5–239.5 |
| 2 Kühlschlitze | Vehicle Exterior Trim Grille | 272.5–367.5 |
| 3 Falz | Vehicle Exterior Trim Hem, Vehicle Cabin Trim Hem | 400.5–495.5 |

- An den **bestehenden**, exakt benannten E152-Materialslots lediglich Bildhandles umschalten; AO und Metallic-Roughness **dieselbe** ORM-Textur. Basisfarbe sRGB, Normal und ORM linear. Normale ist Tangentenraum +Y, Stärke 1. Wrap U Repeat / V ClampToEdge; 16 px extrudierte Ränder je Seite. Basisfarb-, Metall-, Rauheits- und AO-Faktoren vorhandener Trims behalten. Keine Glas-/Sitz-/Display-/Rad-Tints und kein pauschales Ersetzen des Handles aller Fahrzeuge.
- Optionaler Außenlack: `optional_paint_srgb` liest sich als **sRGB**, vor dem Einsetzen in einen glTF-Faktor nach linear konvertieren. Nur `Vehicle Exterior Paint <exakter Schlüssel>` und dessen vorhandene ` / FrostTop`-Variante; kein Match auf generisches `sage` etc. FrostTop bekommt denselben Grundfarbton; lokale Verschleißmaske bleibt getrennt. Bestehende Semantik, UV0, UV1, Tangenten, Anker und LOD-Dateien bleiben unverändert. Keine GLB-Neuexporte.
- **Mip-Gate für Bevy:** `src/models/early/trim_mips.rs::usage` erkennt ausschließlich `materials/trims/**`. Für direkte Studio-Pfade muss der Core-Adapter diesen spezifischen Präfix zulassen (oder beim Packaging das alternative Set kontrolliert auf die existierenden kanonischen Pfade abbilden). Andernfalls liefert der Bevy-PNG-Import **nur Mip 0**. 512/256/128/64/32 sind erlaubt; tiefere Ebenen verletzen die Guard-Konvention. Kernteam vor Freigabe am Materialwechsel im echten Spiel Tageslicht/Dämmerung, Mipzahl und LOD-Ferne prüfen.

## Reproduktion und Nachweise

```powershell
python -B tools/studio/cozy_trims_vehicles/field_enamel.py
python -B tools/studio/cozy_trims_vehicles/field_enamel.py --check
$raw = Join-Path $env:TEMP 'eisplanet-cozy-vehicles-proof'
& 'C:/Program Files/Blender Foundation/Blender 5.2/blender.exe' -b --factory-startup --python-exit-code 1 -t 3 -P tools/studio/cozy_trims_vehicles/review.py -- $raw
python -B tools/studio/cozy_trims_vehicles/proof_sheet.py $raw
```

Bearbeitungs-/Prüfstand `932d401`: deterministischer Bytevergleich dreier Bilder + Vertrag; U-Periodizität, Länge der quantisierten Normalen, materielle Kanalgrenzen, Extrusion sowie beide V-Filtertaps an allen fünf Guard-sicheren Mipstufen geprüft. Bei allen zehn vorhandenen Voll-/LOD-GLBs mit Fahrzeugtrims die UVs **aus den echten binären Accessoren** gegen die jeweiligen sicheren Bänder gelesen; tatsächliche Tangenten, Sampler und Bildzuordnung geprüft.

Blender 5.2 Cycles CPU, 850×480, 6 Samples, 3 Threads, identischer Seed und AgX. Original `assets/models/transport/g_klasse.glb` (SHA-256 `BB3B7AF5F1246C70092AD2841B486612CCBE133CFECBBCF10887F98D614AF91D`) einmal normal importiert, im zweiten Durchgang alle Referenzen der drei Bilddaten im Arbeitsspeicher auf die Variante umgebunden. Sechs farbige, sechs Normal- und zwölf ORM-Verweise sowie vier existente Außenlack-Materialhandles wurden ersetzt. Kein Mesh geschrieben; keine produktive Registrierung und kein neuer nativer Bevy-GPU-Lauf behauptet.

Originale Projektgestaltung, numerisch editierbare Pinsel-/Relief-/Pigmentrezepte mit NumPy und Pillow. Kein Fremdbitmap, keine mitgelieferte Schrift und keine weiteren Laufzeitabhängigkeiten.
