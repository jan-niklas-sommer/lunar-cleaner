# Dorfbewohner (E331)

Eigene Originalgeometrie, eigene Texturen, eigene Animationen. Keine fremden Modelle, Bilder oder Bewegungsdaten.

- `<figur>_lod{0,1,2}.glb`: ein gemeinsames Skelett mit 51 Gelenken, alle Clips in jeder Datei. Boden y=0, Blick -Z, +X rechts, Meter.
- Requisite mit Einheitstransform an `Griff_R` haengen. Die Griffknoten sind je Clip animiert. Bei Clipwechseln mindestens 0,3 s ueberblenden, bei `Ausruhen` (Axt steht auf dem Kopf) 0,5 s.
- `bewohner.json`: Dateien mit SHA-256, Clips, Schrittlaenge, Ereigniszeiten, Huellen und Ankerplaetze. Wird erzeugt, nicht von Hand aendern.
- `Gehen` laeuft auf der Stelle: Tempo = `stride_m / sekunden`.
- `HolzGreifen`: Scheit bis `nimm` und ab `ablegen` lose zeigen (`start_figur`, `ziel_figur`), dazwischen an `Griff_R`.
- Angelschnur zeichnet die Laufzeit von `Spitze` (angelrute) zu `Leine` (schwimmer). `Flamme` (feuerstelle) ist nur der Ort des Feuers.

Neu bauen (Blender 4.5, kein Download): `blender -b --factory-startup -P bauen.py -- <figur> <0|1|2>` (Stufe 0 zuerst), nur Bewegungen `-- <figur> anim`, Requisiten `-P props.py -- [name]`, danach `python manifest.py` und `python bewohnerpruefung.py`. Bildboegen: `python boegen.py <figur> <satz,...> <ordner>`, dann `blender ... -P bild.py -- <ordner>/<figur>.json`.
