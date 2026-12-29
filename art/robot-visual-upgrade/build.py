"""Generate the glTF work robots. Run with Python 3.11 or newer."""

import argparse
import math
import sys
import tomllib

sys.dont_write_bytecode = True
import cabins
import drive
import export_glb
import heater
from forge import ASSETS, REPO, Shell

MODELS = ("kleiner_roboter", "grosser_roboter")


def hull_width(key):
    profile = tomllib.loads((REPO / "assets/balancing.toml").read_text(encoding="utf-8"))
    unit = profile["eisschichten"]["fahrwerk"]["roboter"][key]["modell_breite_m"]
    if not math.isfinite(unit) or unit <= 0:
        raise ValueError(f"eisschichten.fahrwerk.roboter.{key}.modell_breite_m must be positive")
    return unit


def assemble(key, lod, editable=False):
    unit = hull_width(key)
    large = key == MODELS[1]
    m = Shell(lod, unit, editable=editable)
    m.anchor("Effect", (0, 0.06, -0.71))
    m.anchor("Joint_Signal", (0, 0.62, 0))
    m.use("Ground")
    drive.carriage(m, large)
    heater.gantry(m, large)
    for i, x in enumerate((-0.8 / unit, 0, 0.8 / unit) if large else (0,)):
        heater.burner(m, x, f"_{i + 1}" if i else "", large)
    if large:
        cabins.tender(m)
    else:
        cabins.pip(m)
    return m


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--modell", choices=MODELS)
    parser.add_argument("--lod", type=int, choices=range(3))
    opts = parser.parse_args()
    for key in [opts.modell] if opts.modell else MODELS:
        for lod in [opts.lod] if opts.lod is not None else range(3):
            m = assemble(key, lod)
            export_glb.write(m, ASSETS / "arbeitsroboter" / f"{key}_lod{lod}.glb")


if __name__ == "__main__":
    main()
