# Frostline 02 – Fahrzeug- und Cockpitoberflächen (E152)

Originales, deterministisch reproduzierbares Fahrzeug-Trim für Geländewagen,
Hochdecker, Geräteträger, Hovercraft und Raumschiff; keine übernommenen Fremdtexturen.
Vorhandene Projektgeometrie mit allen Ankern, realen Fensterstärken,
Instrumenten und mechanischen Baugruppen bleibt erhalten. Der physische
Alterungsbereich ist semantisch vom Innenraum und den Instrumenten getrennt.

| Register | Material | Sichere V-Texelzentren |
|---|---|---|
| 0 | EPDM-Wetterdichtung, geformte Dichtlippen | 16.5–111.5 / 512 |
| 1 | Gedämpftes Carbon-Verbundgewebe an harten Instrumententrägern | 144.5–239.5 / 512 |
| 2 | Machinierte, dunkel hinterlegte Kühlöffnungen | 272.5–367.5 / 512 |
| 3 | Umgelegte Blechkante, Nickel/Stahl | 400.5–495.5 / 512 |

[E150-Vertrag](../common/README.md): 512², vier extrudierte 128-px-Register,
16 px Schutzrand je Seite, periodisches U/geklemmtes V. Standard glTF
Basisfarbe (sRGB), OpenGL-+Y-Normale (linear), ORM (linear R AO/G Rauheit/B Metall).
Drei externe PNGs und ein Sampler; native trilineare Minifizierung mit
fünf guard-sicheren Mips (512..32). Die strukturelle Detailmaske ist vom
Lack getrennt. Das Kühlgitter suggeriert eine geringe Tiefe auf bereits
bestehenden dunklen, massiven Trägern, nicht eine frei erfundene Durchdringung.

Normalstärken werden im Quellatlas pro Register gebacken und mit
glTF-Normalskala 1 exportiert: Bevy 0.20.1 setzt die standardmäßige
`normal_texture.scale` noch nicht um. Die abgesenkte Normalprägung
und Rauheitskorrektur verhindert zu aggressive Glanzpunkte auf feinen
Fenster-/Kühlrändern. Alle exportierten UV-Dreiecke beider Detailstufen
erreichen in der tatsächlichen SVD-Verzerrungsprüfung < 1,4.

## Integration und Geometrie

- Gemeinsamer Exporter `tools/models/vehicle_models.py`; UV- und
  Tangentenquelle `tools/models/vehicle_trim.py`. Keine zusätzliche
  Overlay-Geometrie. Türunterbau und Radlauf-Rückläufe tragen echte längs
  entfaltete Register; Fenster-U folgt exakt der umlaufenden Kante. Die
  Schlaufen an großen Rundungen verwenden Bogenlänge, nicht eine
  achsenparallele Projektion über die gesamte Karosserie. Die U/V-Charts
  der geraden Flächen richten sich nach den vollen Konstruktionsmaßen,
  unabhängig von der Fasenbreite des GLB-LODs. Breitseitige
  Instrumentengehäuse tragen nur auf planen Flächen Composite, nicht auf
  Fasen. Der breite V-Querschnitt wird passend zum Register skaliert,
  statt auf kilometerlange Streifen zu quetschen.
- Geländewagen und Unimog: reale Fenster- und Türanschlussflächen,
  gedämpfte Kühlerfläche hinter bestehenden Lamellen, saubere
  Radhaus-Rückläufe und eingebaute Saumkanten. Die mechanischen Rad-,
  Federungs- und Sitzgeometrien sind identisch.
- Hochdecker: bereits gefertigte Schalen-Reveals mit Dichtlippe und
  freier Sichtscheibe, separate Seitenkühlkörper, hartes Instrumentenbrett.
- Hovercraft: kontinuierlich entlang der echten Schürzenfläche gezogene
  Dichtungsregister, separate gerundete Gehäusekappen, Windschutzdichtung,
  Gehäusekanten. Kein Material auf der Rotoröffnung oder den Flammendüsen.
- Raumschiff: Dichtungen des gläsernen Cockpits, instrumententragendes
  Composite, Kühlgehäuse des Aufbaus und eingefasste Halterungen.
  Glühende Auslässe und Glasteile bleiben exakt unverändert.
- Geländewagen und Hochdecker: LOD-Hysteresezentrum 100 m; Arbeitsfahrzeuge
  140 m. Bei gewichteten UVs bleiben Schutzränder und Tangenten in beiden
  Stufen erhalten. Unterschiedliche alte Tessellierung bleibt beabsichtigt,
  nicht durch versetzte Textur-Overlays kompensiert.

## Material-API für spätere Effekte (E154)

`Vehicle Exterior Paint <ursprüngliche Farbe>` ist ausschließlich bei
explizit zugeordneten Karosserieteilen gültig; tintbar ohne neue UVs.
`Vehicle Exterior Trim <Seal|Grille|Hem>` sind explizite Außenteile.
`Vehicle Cabin Trim <Seal|Composite|Hem>` bleibt von Frost/Ruß ausgenommen.
Originale Reifen, Lenkradgriffe, Gläser, Sitzbezug, Licht, Displays und
Instrumentenzeiger bleiben unangetastet. Nicht anhand generischer
Legacy-Namen auf Witterung schließen; nach außen gewandte Flächen und
lokale Höhen müssen bei dynamischem Schnee zusätzlich geprüft werden.

## Reproduktion

Vom Repository-Stamm: `python assets/materials/trims/vehicles/atlas.py`
und `python tools/models/vehicle_models.py --assets-only` exportieren alle
10 aktuellen Modelle, ohne die älteren CPU-Kontaktbögen zu überschreiben.
`python assets/materials/trims/vehicles/atlas.py --check` wiederholt
Bevel/Normal/Mip-Randprüfung auf die Originaldateien;
`python tools/models/check_vehicle_trims.py --baseline 43872f2` vergleicht
alle orientierten Dreiecke, Knoten/Anker und erhaltenen Materialdefinitionen
sowie die tatsächlich exportierten UVs und Tangentenvorzeichen.
`python tools/models/validate_vehicle_models.py` prüft die frühere
Artikulations- und ergonomische Geometrieabnahme erneut.

Source: ursprüngliche Projektmodelle, NumPy/Pillow-artwork, keine
externen Bitmap-Lizenzen. Allgemeine Material-/Formquellen zum Vergleich:
[ambientCG CC0](https://docs.ambientcg.com/license/),
[Poly Haven CC0](https://polyhaven.com/license),
[Khronos glTF 2.0](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html).
Die freien Phototexturen wurden nicht übernommen: Sie erzeugen auf den
kompakten stilisierten Dichtungen und instrumentennahen Flächen unnötig
realistische Körnung statt klarer mechanischer Kanten.

Die separaten Sichtnachweise werden unter [E152](../../../../docs/review/e152/README.md) geführt.
