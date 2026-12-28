"""Waldflotte E272 / E282 / E283. Run python -B art/waldflotte/front/build.py [model ...].

Derive each variant from the approved meshkit builder, leaving the original
source, art GLBs and E226 exports untouched. Node 22+ as for tools/models/lod_e226.py.
"""
import argparse
from concurrent.futures import ProcessPoolExecutor
from hashlib import sha256
import json
import math
from pathlib import Path
import runpy
import struct
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path[:0] = [str(ROOT / "art"), str(ROOT / "tools/models")]
import lod_e226 as lod
import modules

OUT = ROOT / "assets/models/waldflotte/front"
BUDGETS = (45000, 12000, 3000)


def verify_originals():
    for line in (HERE / "originals.sha256").read_text(encoding="utf-8").splitlines():
        digest, rel = line.split("  ", 1)
        data = (ROOT / rel).read_bytes()
        if rel.endswith(".py"):
            data = data.replace(b"\r\n", b"\n")
        if sha256(data).hexdigest() != digest:
            raise ValueError(f"{rel}: original changed, recheck construction and update reference")


def between(source, first, last, substitute=""):
    """Replace a construction section between two unique source markers."""
    if source.count(first) != 1 or source.count(last) != 1:
        raise ValueError(f"Ambiguous source section {first!r} .. {last!r}")
    start = source.index(first)
    return source[:start] + substitute + source[source.index(last, start):]


def variant(name, work):
    # Work in a private copy. Never run the original builder in its directory.
    source = (ROOT / "art" / name / "build.py").read_text(encoding="utf-8")
    source = source[:source.index("\nout = os.path.join(")]
    # G-Class uses the unmodified original winch, tow eyes and bumper.
    if name == "unimog":
        # Shift the existing roof horn beside the stationary kingpost.
        source = source.replace("(.0, YR+.19, -1.60)", "(.63, YR+.19, -1.60)")
        source = source.replace("(0, YR+.15, -1.42)", "(.63, YR+.15, -1.42)")
        source = between(source, " Brennertraeger: feste Fuehrungsschiene", "HX, HY = -.70",
                         " Leitung entlang des Rahmens\n")
        # End the existing feed *inside* the bumper. Keep valve, clamps and bulkhead.
        source = between(source, "(-.58, .862, -2.86)", "], .028, 14, .12)",
                         "(-.58, 1.045, -2.89), (-.58, 1.045, -3.04), (0, 1.045, -3.04), (0, 1.045, -3.195)")
        source = between(source, "m.lathe('Steel', [(0, 0), (.038, 0), (.038, .05)",
                         "for z in (-1.02, -2.12)")
        source = between(source, "m.box('Trim', (0, .815, -3.305)", " Innenraum", "#")
    if name == "hovercraft":
        # Shorter aft-raked whip clears the swept volume of the roof fans.
        source = source.replace("(.55, RY+.95, -.72)", "(.82, RY+.504, -.54)")
        # The orange deck line now terminates in the collector at the bow.
        source = between(source, "(-.45, .84, -3.42)", "], .028, 14, .14)",
                         "(0, .84, -3.42), (0, .84, -3.575), (0, .64, -3.62)")
        source = between(source, "; m.lathe('Steel', [(0, 0), (.038, 0)", "for z in (-.95, -1.75", "\n")
        source = between(source, "m.lathe('Steel', [(.024, -.016), (.037, -.013), (.037, .013), (.024, .016)], (-.45",
                         " Motorhaus, Luefterturm", "#")
        source = between(source, " Brennertraeger am Bug", " Innenraum")
    if name in ("unimog", "hovercraft"):
        source = source[:source.index(" Bewegliche Balkenhaelften")]
    # Use run_path so that even an unintentional write through __file__ would
    # resolve into the temporary build folder. Retain all original non-heater joints.
    copied = work / "variant.py"
    copied.write_text(source, encoding="utf-8")
    original = runpy.run_path(str(copied))
    m, mats = original["m"], original["MATS"]
    modules.mount(name, m, mats)
    path = work / (name + ".glb")
    m.save(path, mats)
    return path


# E226 simplification folds narrow features first. Constrain the actual end
# edges and tyre contact, using the very same position arrays as its simplifier.
LOCKS = """
        const vehicle = basename(process.argv[2]);
        const farTruck = budget===3000 && vehicle==='unimog.glb';
        if (name==='Front_Heat' && vehicle==='buschflugzeug.glb') {
            let maxX = 0;
            for (let i=0;i<locks.length;i++) maxX=Math.max(maxX,Math.abs(P[3*i]));
            for (let i=0;i<locks.length;i++)
                if (Math.abs(P[3*i]) >= maxX) locks[i]|=1;
        }
        if (name==='Front_Heat' && vehicle!=='buschflugzeug.glb') {
            // Keep the rear plate seated in the bumper at long distance.
            if (budget===3000 && flags.includes('Prune'))
                flags.splice(flags.indexOf('Prune'),1);
            // Fixed central lens. Retain the convex pole and the nearby
            // compass points instead of relying on the outer bumper width.
            const truck = vehicle==='unimog.glb';
            const cy = truck ? 1.045 : .59;
            for (let i=0;i<locks.length;i++) {
                const x=P[3*i], y=P[3*i+1]-cy;
                if (budget===3000 && Math.abs(x)>.25 && Math.abs(y)<.025)
                    locks[i]|=1;
                if (P[3*i+2] < (truck ? -3.266 : -3.871) && Math.abs(x*y)<.00001)
                    locks[i]|=1;
            }
        }
        // Preserve the two fan hubs even when the vanes collapse to the
        // backing disc. Keep a tiny axial cap, not the full turbine detail.
        if (name==='Aux_TidalFans' && budget===3000) {
            if (flags.includes('Prune')) flags.splice(flags.indexOf('Prune'),1);
            for (let i=0;i<locks.length;i++) {
                const x=Math.abs(P[3*i])-.61, y=P[3*i+1];
                if (P[3*i+2]<-.28 && x*x+y*y<.008 && Math.abs(x*y)<.00001)
                    locks[i]|=1;
            }
        }
        if (name==='Aux_SteamBell' && budget===3000) {
            // Centre and four compass points keep the orange aperture on
            // the optical axis when the small decorative waves drop out.
            if (flags.includes('Prune')) flags.splice(flags.indexOf('Prune'),1);
            for (let i=0;i<locks.length;i++) {
                const x=P[3*i], y=P[3*i+1];
                if (P[3*i+2]<-.88 && x*x+y*y<.043 && Math.abs(x*y)<.00001)
                    locks[i]|=1;
            }
        }
        if (name.startsWith('Joint_Wheel_')) {
            let lowY=Infinity;
            for (let i=0;i<locks.length;i++) lowY=Math.min(lowY,P[3*i+1]);
            for (let i=0;i<locks.length;i++) {
                const y = P[3*i+1], z = P[3*i+2];
                const carcass = (farTruck && y < -.63) ||
                    (budget===3000 && name==='Joint_Wheel_N' && y < -.294);
                if (y===lowY || (carcass && Math.abs(z)<.00001)) locks[i]|=1;
            }
        }
"""


def far_truck(source):
    """Like E226's far rover, fold tread height into the rolling silhouette."""
    doc, data = source
    reduced = bytearray(data)
    for mesh in doc["meshes"]:
        if not mesh["name"].startswith("Joint_Wheel_"):
            continue
        for part in mesh["primitives"]:
            if doc["materials"][part["material"]]["name"] != "Rubber":
                continue
            a = part["attributes"]["POSITION"]
            start = doc["bufferViews"][doc["accessors"][a]["bufferView"]]["byteOffset"]
            for i, (x, y, z) in enumerate(lod.read(source, a)):
                r = math.hypot(y, z)
                if .61 < r < .65:
                    k = .48 / .442  # ratio between original tread and carcass
                    struct.pack_into("<3f", reduced, start + i*12, x, y*k, z*k)
    return doc, reduced


def build(name):
    with tempfile.TemporaryDirectory(prefix="waldflotte-") as directory:
        work = Path(directory)
        path = variant(name, work)
        source = lod.load(path)
        key = "        let [out] = s.simplifyWithAttributes"
        if lod.SIMPLIFY.count(key) != 1:
            raise ValueError("Check E226 simplifier hooks")
        (work / "reduce.mjs").write_text(lod.SIMPLIFY.replace(key, LOCKS + key), encoding="utf-8")
        (work / "optimizer.mjs").write_bytes(lod.optimizer())
        subprocess.run(["node", "reduce.mjs", path, *map(str, BUDGETS)], cwd=work, check=True)
        for level, budget in enumerate(BUDGETS):
            target = work / f"{name}_lod{level}.glb"
            parts = json.loads((work / str(budget)).read_bytes())
            model = far_truck(source) if name == "unimog" and level == 2 else source
            target.write_bytes(lod.encode(model, parts, name == "gelaendewagen" and level == 2))
            lod.check(source, target, budget)
        for target in work.glob("*_lod*.glb"):
            (OUT / target.name).write_bytes(target.read_bytes())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("models", nargs="*", default=list(modules.FLEET))
    args = parser.parse_args()
    if not set(args.models) <= modules.FLEET.keys():
        parser.error(f"select from {', '.join(modules.FLEET)}")
    verify_originals()
    OUT.mkdir(exist_ok=True, parents=True)
    lod.optimizer()  # validate the shared, pinned cache before starting workers
    with ProcessPoolExecutor(max_workers=2) as pool:
        list(pool.map(build, dict.fromkeys(args.models)))
