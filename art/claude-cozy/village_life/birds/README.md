# Singvogel

Kleiner Singvogel für E336, farblich zum vorhandenen Kronenvogel.

Eigene Originalgeometrie, eigene Texturen und eigene Bewegungen, vollständig aus den Skripten hier erzeugt. **Keine externen Quellen**, keine Fremdlizenz, keine Credits nötig.

- +Y oben, -Z vorn, Meter. Ursprung unter den Füßen auf dem Sitzplatz.
- Je Datei ein Netz, ein Material, ein Skin (höchstens vier Gewichte), Farbe/Normal/ORM eingebettet (LOD0/1 1024, LOD2 512). Gelenknamen und Clipnamen sind über alle LODs gleich.
- Maße, Hüllen je Clip, SHA256 und Tempoempfehlung: [`../tiere.json`](../tiere.json).

| Modell | LOD | Dreiecke | Gelenke | KiB |
|---|---|---|---|---|
| vogel | 0 | 8000 | 34 | 2113 |
| vogel | 1 | 3500 | 34 | 1713 |
| vogel | 2 | 2600 | 34 | 963 |

| Modell | Clip | Dauer s | Schleife | Weg je Durchlauf m | Tempo m/s |
|---|---|---|---|---|---|
| vogel | `Sitzen` | 6,00 | ja | am Ort |  |
| vogel | `Singen` | 3,00 | ja | am Ort |  |
| vogel | `Putzen` | 5,00 | ja | am Ort |  |
| vogel | `Abflug` | 0,60 | einmalig | am Ort |  |
| vogel | `Fliegen` | 0,20 | ja | am Ort |  |
| vogel | `Gleiten` | 1,00 | ja | am Ort |  |
| vogel | `Landen` | 0,70 | einmalig | am Ort |  |

`Abflug` beginnt in der Sitzpose und endet am Anfang von `Fliegen`; `Landen` beginnt in `Gleiten` und endet in der Sitzpose. In Flugclips bleibt der Vogel am Ursprung, die Laufzeit bewegt ihn.

## Neu bauen

```sh
blender -b --factory-startup -t 2 -P birds/vogel.py -- alles   # Netz, Texturen, Clips aller LODs
blender -b --factory-startup -t 2 -P birds/vogel.py -- clips   # nur Clips, braucht den Zwischenstand in %TEMP%/tierkit
python tierkit.py manifest                                  # tiere.json
python wildlife/tierpruefung.py                             # Netz-, Clip- und LOD-Prüfung
python wildlife/boegen.py vogel                               # Kontaktbögen nach review/
```

Aus `art/claude-cozy/village_life/`, mit Blender 4.5 und dessen Python (numpy).

Bildbelege: [`review/`](review/).

LOD2-Nacharbeit 30.12.: Acht Handschwingen und sieben Armschwingen bleiben
auch in der Fernstufe erhalten, bei vereinfachten Deckfedern und geringerem
Koerper-/Beinbudget. Unveraenderte Umrissgrenze 0,955 besteht in allen drei
Achsen. Der bisherige Bildbogen zeigt die vorherige LOD2-Fassung; der neue
Stand ist CPU-geprueft, nicht im Spiel gerendert.
