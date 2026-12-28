# Waldplanet · Detailfarben am Boden

Eigene Projektarbeit für E257 und E258. Die Pinselkonturen in
[paint.py](../../../tools/studio/ground/paint.py) sind die editierbaren
Vektororiginale. Das Skript verteilt, dreht, skaliert und schichtet sie
deterministisch. Keine fremden Texturen oder Modelländerungen.

Vom Projektstamm aus mit Python, Pillow und NumPy erzeugen.

    python tools/studio/ground/paint.py --preview swatches.png

Der optionale Kontaktbogen zeigt einen Ausschnitt je Schicht mit beispielhaften
Farben. Die Makrofarbe und das Licht liefert erst das Spiel.

'detail.bin' enthält zehn lineare RGBA8-Basisschichten ohne Header, je
512 × 512 Texel für 3 × 3 m. Reihenfolge ab Index 0 ist Gras, Laub, Moos,
Erde, Lehm, Kies, Stein, Sand, Schlamm, organische Ablagerungen.
R moduliert die Helligkeit, G die Wärme und B die Reliefhöhe, jeweils mit
Neutralwert 128. A enthält die Rauheit von 0 bis 255. Alle vier Kanäle sind
unabhängig. Beim Filtern keine sRGB-Konvertierung oder Alphagewichtung anwenden.

Für nahtlose Übergänge zeichnet der Master jede über den Rand reichende
Kontur auch auf der Gegenseite und mittelt anschließend 3 × 3 Subtexel.
