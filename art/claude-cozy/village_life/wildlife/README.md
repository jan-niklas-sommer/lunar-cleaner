# Wildtiere: Fuchs, Hase, Reh

Scheue Waldtiere für E337/E338.

Eigene Originalgeometrie, eigene Texturen und eigene Bewegungen, vollständig aus den Skripten hier erzeugt. **Keine externen Quellen**, keine Fremdlizenz, keine Credits nötig.

- +Y oben, -Z vorn, Meter. Ursprung am Boden zwischen den Füßen.
- Je Datei ein Netz, ein Material, ein Skin (höchstens vier Gewichte), Farbe/Normal/ORM eingebettet (LOD0/1 1024, LOD2 512). Gelenknamen und Clipnamen sind über alle LODs gleich.
- Maße, Hüllen je Clip, SHA256 und Tempoempfehlung: [`../tiere.json`](../tiere.json).

| Modell | LOD | Dreiecke | Gelenke | KiB |
|---|---|---|---|---|
| fuchs | 0 | 32000 | 40 | 3171 |
| fuchs | 1 | 12994 | 40 | 2278 |
| fuchs | 2 | 5394 | 40 | 1046 |
| hase | 0 | 30000 | 37 | 3136 |
| hase | 1 | 12500 | 37 | 2304 |
| hase | 2 | 5000 | 37 | 1107 |
| reh | 0 | 36000 | 37 | 3184 |
| reh | 1 | 14500 | 37 | 2145 |
| reh | 2 | 7000 | 37 | 1123 |

| Modell | Clip | Dauer s | Schleife | Weg je Durchlauf m | Tempo m/s |
|---|---|---|---|---|---|
| fuchs | `Stehen` | 6,00 | ja | am Ort |  |
| fuchs | `Schnuppern` | 4,00 | ja | am Ort |  |
| fuchs | `Aufmerken` | 1,20 | einmalig | am Ort |  |
| fuchs | `Traben` | 0,38 | ja | 0,44 | 1,16 |
| fuchs | `Rennen` | 0,36 | ja | 1,30 | 3,61 |
| hase | `Sitzen` | 6,00 | ja | am Ort |  |
| hase | `Fressen` | 5,00 | ja | am Ort |  |
| hase | `Aufmerken` | 0,90 | einmalig | am Ort |  |
| hase | `Hoppeln` | 0,70 | ja | 0,34 | 0,49 |
| hase | `Rennen` | 0,30 | ja | 1,15 | 3,83 |
| reh | `Stehen` | 7,00 | ja | am Ort |  |
| reh | `Fressen` | 6,00 | ja | am Ort |  |
| reh | `Aufmerken` | 1,00 | einmalig | am Ort |  |
| reh | `Gehen` | 1,05 | ja | 0,88 | 0,84 |
| reh | `Rennen` | 0,60 | ja | 2,60 | 4,33 |

Laufclips treten am Ort. Für schlupffreie Schritte das Tier mit `Weg / Dauer` bewegen oder die Abspielrate proportional zum Tempo setzen. `Aufmerken` endet in gehaltener Wachpose und beginnt in der Ruhepose (`Stehen`, beim Hasen `Sitzen`).

## Neu bauen

```sh
blender -b --factory-startup -t 2 -P wildlife/fuchs.py -- alles   # Netz, Texturen, Clips aller LODs
blender -b --factory-startup -t 2 -P wildlife/fuchs.py -- clips   # nur Clips, braucht den Zwischenstand in %TEMP%/tierkit
python tierkit.py manifest                                  # tiere.json
python wildlife/tierpruefung.py                             # Netz-, Clip- und LOD-Prüfung
python wildlife/boegen.py fuchs                               # Kontaktbögen nach review/
```

Aus `art/claude-cozy/village_life/`, mit Blender 4.5 und dessen Python (numpy).

Bildbelege: [`review/`](review/).
