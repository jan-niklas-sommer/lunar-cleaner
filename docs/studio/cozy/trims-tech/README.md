# Feldwerk · Emaille aus Glütchens Werkstatt

Optionale Studio-Materialfamilie für **Frostline / E150** und **Space-Tech / E151**. Gestaltungsreferenz: die von Jan abgenommene Feldbuch-Probe. Gleiche Tusche, Aprikose und textile Petrolfarbe, aber auf Metall übersetzt: dünne Einbrennlack-Linierung, cremefarbener Lack, kupferne Fassungen, gedämpftes Nickel, keramische Rippen und eine kleine gezeichnete Bergmarke statt Papiermaserung auf Stahl. Die Gravuren folgen den vorhandenen technischen Bauteilen. Die von Claude betreuten GLBs bleiben unverändert.

- [Drei echte Originalmodelle: vorher / nachher](modelle-vergleich.jpg)
- [Acht Register im tatsächlichen Arbeitsausschnitt](register.jpg)
- [Bearbeitbare Pigmente, Pinselzüge und Materialschichten](../../../../tools/studio/cozy_trims_tech/paint.py)

## Anschluss für das Kernteam

| Aktueller Pfad unter assets/ | Opt-in-Alternative | Vorhandene Bildrollen |
|---|---|---|
| materials/trims/common/ | studio/cozy/trims/common/ | base_color, normal, orm |
| materials/trims/tech/ | studio/cozy/trims/tech/ | base_color, normal, orm, emissive |

Den **vollständigen** Bildpfad inklusive Familie umleiten, nicht bloß den Dateinamen. Geometrie, Node-Namen, GLB-Materialnamen, UV0, Tangenten, UV1-Verschleißmaske und aktive Signalschaltung bleiben im Besitz der jeweiligen Produktionssysteme. Dieselben gecachten Handles weiterverwenden; keine Instanzmaterialien nur für den neuen Stil erzeugen. Der dekorative Wärmezustand reagiert weiter ausschließlich auf den bestehenden Zustand. Das neue Emissionsbild entspricht dem ursprünglichen E151-Maskeninhalt *pixelgenau*, inklusive weicher Ränder. Die Glasfarbe im AUS-Zustand bleibt Pigment, keine versteckte Lichtquelle.

**Wichtig:** Der produktive Filter in `src/models/early/trim_mips.rs::usage` erkennt aktuell nur `materials/trims/**`. Bei einem neuen Studio-Pfad muss das Kernteam den exakten Cozy-Pfad freigeben, oder beim Paketbau die geprüften Maps **anstelle** der alten Maps auf die kanonischen virtuellen Pfade abbilden. Nicht einfach sieben PNGs unter anderen Namen laden: Dann würde Bevy hier nur Mip 0 vorbereiten. Sampler und Farbraum bewusst übernehmen: U Repeat, V ClampToEdge, vier 128px-Register, sRGB für Farbe und Emission, linear für Normal und ORM (AO/Rauheit/Metall). Native V-Min/Max: `(i*128+16.5)/512` bis `(i*128+111.5)/512`. Bounded Mips: 512, 256, 128, 64, 32. 7×RGBA8 × fünf Stufen: 9.777.152 Byte Nutzdaten für eine geladene Familie aus beiden Atlanten. Beim Wechsel nicht beide Stile unnötig resident halten.

## Abnahme auf Stand 932d401

Sieben reproduzierbare RGB-PNGs: 204.792 Bytes insgesamt. Alle Guard-Zeilen und Normalen geprüft (+Y, Z > 0, Länge 1 ± 0,007). Tatsächlicher Downsample jeder Karte: sRGB → linear → sRGB, normalisiert für Normalen, linear für ORM. Verglichen gegen vier isolierte Bandpyramiden und den bilinearen Fußabdruck der sicheren Register bei allen 5 Mips. Kein Überlauf ins Nachbarband. Die gesamte Lichtmaske stimmt mit E151 überein.

Für das A/B: zwei exakt gleiche Studioansichten pro überprüftem Original-GLB in Blender 5.2/Cycles auf der CPU. Zwischen den Aufnahmen wurden nur die Image-Nodes der importierten Mesh-Materialien ausgetauscht, keine Shader-Verstärkung, kein neuer Umriss und keine Postproduktion je Variante. Mesh, Licht, Kamera, Belichtung und Sampler wurden innerhalb eines Paars nicht verstellt. Am Bunsenbrenner war der Bergstempel in der ersten Variante an der modellierten Rückwand angeschnitten: jetzt zentriert bei U=57, Breite innerhalb der Überlappung beider Seitencharts. Auch der Drittanschnitt eines Lüfterfelds im Retourregister wurde entfernt. Der Blick auf den Werkstatthelfer zeigt, wie die ruhige Lackfläche auf der Flanke lesbar bleibt; am Speicher bleibt die Keramik vom Metallrahmen unterscheidbar. Drei Original-Szenen mit 3/7/7 gebundenen Karten und 4/21/17 umgeleiteten Bildknoten; ORM wird mehreren Materialeingängen zugeführt.

Diese Bilder belegen **Materialansicht am echten GLB**, nicht produktive Spielintegration, aktive Spielzustände oder native Bevy-Abnahme. Beim Anschluss einmal bei heller Eisfläche und flachem Abendlicht auf tatsächlich zugewiesene Materialhandles und die vorhandenen Mip-/Emissionseinstellungen prüfen. Keine zusätzliche GPU-Dauerschleife oder parallelen nativen Builds nötig.

## Reproduktion (aus der Repository-Wurzel)

```powershell
python -B tools/studio/cozy_trims_tech/paint.py
python -B tools/studio/cozy_trims_tech/check.py
blender -b --factory-startup -t 2 -P tools/studio/cozy_trims_tech/proof_blender.py -- "$env:TEMP/feldwerk-proof"
python -B tools/studio/cozy_trims_tech/proof_sheet.py "$env:TEMP/feldwerk-proof"
```

Pigmente, Bergzeichen, schmale Lasuren und lackierte Schraubenmarkierungen sind originale Projektarbeit. Die optische Maskengeometrie und die UV-Maße übernehmen die bestehenden E150/E151-Konventionen. Keine Dritttextur. Die Beschriftung der **Prüfbögen**, nicht die eigentlichen Texturen, verwendet das vorhandene Fira Sans unter der [OFL des Projekts](../../../../assets/fonts/FiraSans-License.txt).
