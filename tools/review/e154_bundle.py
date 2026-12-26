"""Bundle only verified native E154 evidence (never user profiles or raw strips).

Full unretouched frame JPEGs are archival copies of verified native PNGs;
the runner's report and the manifest retain original PNG SHA256/frame IDs.
Native motion MP4 and original GPU/phase logs are preserved losslessly.
"""
from __future__ import annotations

import argparse
import csv
import gzip
import hashlib
import json
from pathlib import Path
import shutil
import sys
from PIL import Image

sys.dont_write_bytecode = True


def digest(path: Path) -> str:
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def read(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def dump(path: Path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")


def zip_log(source: Path, dest: Path):
    # Deterministic gzip metadata; the contents are the untouched raw process log.
    with source.open("rb") as f, dest.open("wb") as target, gzip.GzipFile(
        filename="", mode="wb", fileobj=target, mtime=0
    ) as zipped:
        shutil.copyfileobj(f, zipped)


def jpg_copy(source: Path, dest: Path):
    with Image.open(source) as picture:
        if picture.format != "PNG":
            raise ValueError(f"{source}: not a verified native PNG")
        picture.convert("RGB").save(dest, format="JPEG", quality=90, subsampling=0, optimize=True)
        return picture.size


def raw_image_checks(sources: dict[tuple[str, str], Path]):
    """Fixed ROIs from the actual full 1920x1080 native captures.
    Inspect screenshots visually first. Metrics are corroboration only.
    """
    def source(case,state,phase):
        return Image.open(sources[(case,state)] / f"phase-{phase}.png").convert("RGB")
    nozzle={}
    for state in ("off","on"):
        for phase in ("cold","release","cooled"):
            pixels=source("tool-partner",state,phase).crop((765,535,820,590)).getdata()
            nozzle[f"{state}_{phase}"]=sum(r>g+20 and r>b+30 and r>90 for r,g,b in pixels)
    pipe={}
    values={}
    coords=[(x,y) for x in range(480,930) for y in range(530,600)
            if 579-.034*x <= y < 586-.034*x]
    def percentile(sorted_data,q):
        i=(len(sorted_data)-1)*q
        lo=int(i)
        hi=min(lo+1,len(sorted_data)-1)
        return sorted_data[lo]*(hi-i)+sorted_data[hi]*(i-lo) if hi!=lo else sorted_data[lo]
    for phase in ("dry","flow","flow_end","dry_again"):
        pic=source("pipe","on",phase)
        values[phase]=[pic.getpixel(xy) for xy in coords]
    initial=values["dry"]
    brightness=lambda rgb:sum(rgb)/3
    for phase,px in values.items():
        bright=[brightness(v) for v in px]
        pipe[phase]={"p95_mean_RGB":percentile(sorted(bright),.95),
                     "fraction_brightness_over_initial_plus_8":sum(
                         brightness(v)-brightness(o)>8 for v,o in zip(px,initial))/len(px),
                     "pixels_different_from_initial":sum(v!=o for v,o in zip(px,initial))}
    cabin={}
    for case,phase,box in (
        ("vehicle-cabin","cabin_cold",(660,650,1240,950)),
        ("station-bench","station_cold",(850,350,1450,700)),
    ):
        a=list(source(case,"off",phase).crop(box).getdata())
        b=list(source(case,"on",phase).crop(box).getdata())
        cabin[case]={"box":box,"pixels":len(a),"different_pixels":sum(x!=y for x,y in zip(a,b)),
                     "mean_abs_channel_delta":sum(abs(x[i]-y[i]) for x,y in zip(a,b) for i in range(3))/(3*len(a))}
    return {"nozzle":{"box":[765,535,820,590],"criterion":"R>G+20, R>B+30, R>90", "pixel_count":nozzle},
            "pipe":{"ROI":"x=480..929, 579-.034*x <= y < 586-.034*x; no couplers or gas markers",
                    "pixel_count":len(coords),"phases":pipe},
            "interiors":cabin,
            "note":"Raw image check only. Nozzle and pipe use the same camera at all phases. Actual mesh state/real flow/visual judgement are separately required."}


def bundle(visual_dirs: list[Path], perf_dir: Path, output: Path):
    output.mkdir(parents=True, exist_ok=False)
    manifest = {"visual_runs": [], "performance": [], "note": "JPEG copies are full-frame (90 quality, 4:4:4, optimized), no crop, no retouch. MP4/VFR and stdout/stderr are exact. Raw PNG strips remain in their isolated source directory."}
    binary_hashes = set()
    sources = {}
    for parent in visual_dirs:
        for report in sorted(parent.glob("*/report.json")):
            data = read(report)
            if data["perf"]:
                raise ValueError("visual inputs must not include perf runs")
            binary_hashes.add(data["binary_sha256"])
            case = data["name"]
            state = "on" if data["wear"] else "off"
            folder = output / f"{case}-{state}"
            folder.mkdir(exist_ok=False)
            source = report.parent
            sources[(case,state)] = source
            shutil.copyfile(report, folder / "report.json")
            shutil.copyfile(source / "launch.json", folder / "launch.json")
            clip = source / data["motion"]["file"]
            if digest(clip) != data["motion"]["sha256"]:
                raise ValueError(f"{clip}: motion hash mismatch")
            shutil.copyfile(clip, folder / "native-motion.mp4")
            frames = {}
            for phase, info in data["selected_native_frames"].items():
                native = source / f"phase-{phase}.png"
                if digest(native) != info["sha256"]:
                    raise ValueError(f"{native}: phase PNG hash mismatch")
                dest = folder / f"phase-{phase}.jpg"
                dimensions = jpg_copy(native, dest)
                if tuple(data["physical_target"]) != dimensions:
                    raise ValueError(f"{native}: physical dimensions mismatch")
                frames[phase] = {
                    "source_frame": info["frame"],
                    "source_png": info["source"],
                    "native_png_sha256": info["sha256"],
                    "archive_jpeg_sha256": digest(dest),
                    "size": list(dimensions),
                }
            for name in ("stdout.log", "stderr.log"):
                zip_log(source / name, folder / (name + ".gz"))
            manifest["visual_runs"].append({
                "case": case, "wear": data["wear"], "directory": folder.name,
                "binary_sha256": data["binary_sha256"], "frames": frames,
                "clip_sha256": digest(folder / "native-motion.mp4"),
            })
    required = {(case,state) for case in ("tool-ego","tool-partner","vehicle-exterior","vehicle-cabin",
                "pipe","network","station-roof","station-bench") for state in ("off","on")}
    if set(sources) != required:
        raise ValueError(f"Missing/extra visual comparisons: {required ^ set(sources)}")
    manifest["raw_image_checks"] = raw_image_checks(sources)
    dump(output / "image-checks.json", manifest["raw_image_checks"])

    bench = output / "gpu"
    bench.mkdir()
    comparison = read(perf_dir / "comparison.json")
    shutil.copyfile(perf_dir / "comparison.json", bench / "comparison.json")
    provenance = perf_dir / "baseline-assets" / "baseline-provenance.json"
    if provenance.is_file():
        shutil.copyfile(provenance, bench / "baseline-provenance.json")
    all_runs = read(perf_dir / "runs.json")
    if len(all_runs) not in (6, 9):
        raise ValueError("expected three balanced comparisons")
    rows = []
    for index, data in enumerate(all_runs, 1):
        binary_hashes.add(data["binary_sha256"])
        name = f"{index:02d}-gpu-{data['condition']}"
        folder = bench / name
        folder.mkdir()
        source = perf_dir / name
        shutil.copyfile(source / "report.json", folder / "report.json")
        shutil.copyfile(source / "launch.json", folder / "launch.json")
        for log in ("stdout.log", "stderr.log"):
            zip_log(source / log, folder / (log + ".gz"))
        size = jpg_copy(source / "final.png", folder / "final.jpg")
        if tuple(data["physical_target"]) != size:
            raise ValueError("native perf screenshot dimensions mismatch")
        if data["gpu"]["n"] < 180:
            raise ValueError("insufficient measured GPU samples")
        for sample, read_frame, ms in data["gpu"]["samples"]:
            rows.append((index, data["condition"], sample, read_frame, ms))
        manifest["performance"].append({
            "directory": f"gpu/{name}", "condition": data["condition"],
            "n": data["gpu"]["n"], "p50_ms": data["gpu"]["p50_ms"], "p95_ms": data["gpu"]["p95_ms"],
            "native_png_sha256": digest(source / "final.png"),
            "archive_jpeg_sha256": digest(folder / "final.jpg"),
        })
    with (bench / "samples.csv").open("w", newline="", encoding="utf-8") as f:
        writer = csv.writer(f)
        writer.writerow(("run", "condition", "sample", "frame_read", "whole_render_graph_gpu_ms"))
        writer.writerows(rows)

    if len(binary_hashes) != 1:
        raise ValueError(f"Different executables in visual/perf proof: {binary_hashes}")
    manifest["binary_sha256"] = binary_hashes.pop()
    manifest["comparison"] = comparison
    dump(output / "manifest.json", manifest)
    print(f"{len(manifest['visual_runs'])} verified visual runs, {len(all_runs)} GPU runs, {len(rows)} samples")


def main():
    parser = argparse.ArgumentParser(__doc__)
    parser.add_argument("--visual", type=Path, nargs="+", required=True)
    parser.add_argument("--perf", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    bundle(args.visual, args.perf, args.out)


if __name__ == "__main__":
    main()
