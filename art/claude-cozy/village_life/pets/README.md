# Dorfhund

Freundlicher mittelgroßer Dorfhund für E335.

Eigene Originalgeometrie, eigene Texturen und eigene Bewegungen, vollständig aus den Skripten hier erzeugt. **Keine externen Quellen**, keine Fremdlizenz, keine Credits nötig.

- +Y oben, -Z vorn, Meter. Ursprung am Boden zwischen den Füßen.
- Je Datei ein Netz, ein Material, ein Skin (höchstens vier Gewichte), Farbe/Normal/ORM eingebettet (LOD0/1 1024, LOD2 512). Gelenknamen und Clipnamen sind über alle LODs gleich.
- Maße, Hüllen je Clip, SHA256 und Tempoempfehlung: [`../tiere.json`](../tiere.json).

| Modell | LOD | Dreiecke | Gelenke | KiB |
|---|---|---|---|---|
| hund | 0 | 36000 | 40 | 3534 |
| hund | 1 | 14500 | 40 | 2525 |
| hund | 2 | 6194 | 40 | 1324 |

| Modell | Clip | Dauer s | Schleife | Weg je Durchlauf m | Tempo m/s |
|---|---|---|---|---|---|
| hund | `Liegen` | 8,00 | ja | am Ort |  |
| hund | `LiegenKopfHeben` | 6,00 | ja | am Ort |  |
| hund | `Aufstehen` | 1,70 | einmalig | am Ort |  |
| hund | `Hinlegen` | 2,00 | einmalig | am Ort |  |
| hund | `Stehen` | 6,00 | ja | am Ort |  |
| hund | `Schlafen` | 6,00 | ja | am Ort |  |

`LiegenKopfHeben` beginnt und endet in der Liegepose. `Hinlegen` führt von `Stehen` nach `Liegen`, `Aufstehen` zurück. `Schlafen` ist halb eingerollt und braucht eine kurze Überblendung aus `Liegen`. Der Hund hat keinen Laufclip.

## Neu bauen

```sh
blender -b --factory-startup -t 2 -P pets/hund.py -- alles   # Netz, Texturen, Clips aller LODs
blender -b --factory-startup -t 2 -P pets/hund.py -- clips   # nur Clips, braucht den Zwischenstand in %TEMP%/tierkit
python tierkit.py manifest                                  # tiere.json
python wildlife/tierpruefung.py                             # Netz-, Clip- und LOD-Prüfung
python wildlife/boegen.py hund                               # Kontaktbögen nach review/
```

Aus `art/claude-cozy/village_life/`, mit Blender 4.5 und dessen Python (numpy).

Bildbelege: [`review/`](review/).
