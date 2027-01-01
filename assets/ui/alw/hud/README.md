# A Little Warmer · HUD material family (E348)

Original editable artwork: `paint.py` (Pillow offline generator, fixed seeds, original painted enamel/copper and faceted frost geometry). Project-owned newly drawn art, no downloaded textures, marks or fonts baked into these masters. Font runtime uses the shared E345 Fira Sans/Fira Mono OFL assets, not images of text. PNGs are individual RGBA @2x masters; no runtime generation, all static images. Original legacy HUD preserved at `assets/studio/cozy/hud/`.

| Asset | Logical px | PNG px | Purpose |
|---|---:|---:|---|
| pouch | 232×54 | 464×108 | Engraved warm coin / confirmed funds |
| price | 232×44 | 464×88 | Frozen-to-thawed droplet / confirmed progress |
| radio | 190×48 | 380×96 | Cabin emblem / confirmed base distance |
| instrument | 252×78 | 504×156 | Equipment socket and painted gauge track |
| scan | 244×76 | 488×152 | Actual frost readback and icon socket |
| notice | 400×62 | 800×124 | Generic message token, never fake severity |
| reticle | 23×23 | 46×46 | Neutral dark/cream contrast, exact viewport centre |
| track | 166×7 | 332×14 | Clipped, never stretched, actual meter fill |

`python assets/ui/alw/hud/paint.py` recreates PNG art plus **static** 1280×720 before/after study (historical environment capture; identical illustrative labels; no native run, no economy evidence). Existing historic source capture is `docs/abnahme/natur-einbau/nahsicht.jpg`. E346 bank provides runtime equipment/status icons via exact role IDs.

**01.01.2027:** `pouch`, `price`, `radio`, `instrument`, `scan`, `notice`, `track` und neu `vehicle` kommen jetzt aus `tools/ui_art/platten.html` (Hauptmenü-Plakette, dunkle Schrift). Logische Größen: price 232×52, instrument 252×92, scan 244×90, notice 400×68, track 140×5, vehicle 344×108; PNGs jeweils doppelt. Die Tabelle oben beschreibt die früheren Petrolplatten. `paint.py` bleibt als Quelle des Fadenkreuzes und als Historie erhalten und darf nicht über die neuen Platten laufen.
