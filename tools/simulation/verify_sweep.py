"""Check delivered E193 files and reproduce every byte in a temporary output.
Run: python -B tools/simulation/verify_sweep.py
No profile or gameplay writes. Optionally --proof writes only verification JSON.
"""
from pathlib import Path
import argparse
import csv
import json
import re
import tempfile
import time
import subprocess
import sys
import zlib

import sweep


def html_rows(path):
    """Read the actual data backing the interactive tables / browser CSV export."""
    html = Path(path).read_text(encoding="utf-8")
    match = re.search(r'<script id="data" type="application/json">(.*?)</script>', html, re.DOTALL)
    if not match:
        raise ValueError(f"{path}: embedded report dataset not found")
    dataset = json.loads(match.group(1))
    keys = dataset["spec"]["metrics"]
    return dataset["spec"], [dict(zip(keys, row, strict=True)) for row in dataset["rows"]]


def verify(out, generate=True):
    out=Path(out)
    manifest=json.loads((out/"E193-Manifest.json").read_text(encoding="utf-8"))
    spec=manifest["spec"]
    robot_options = {"robot_limit_per_kind": spec["base_assumptions"]["robot_limit_per_kind"]}
    profiles={k:sweep.ROOT/m["file"] for k,m in spec["profiles"].items()}
    assert all(sweep.sha(profiles[k])==m["sha256"] for k,m in spec["profiles"].items())
    assert all(sweep.sha(sweep.ROOT/p)==digest for p,digest in spec["source_hashes"].items())
    assert all(sweep.sha(out/p)==digest for p,digest in manifest["files"].items())
    begin=time.perf_counter()
    if generate:
        with tempfile.TemporaryDirectory(prefix="sweep-recheck-",dir=sweep.HERE) as d:
            rows,info,products=sweep.sweep(profiles["A"],profiles["B"],spec["seeds"],spec["stress_seeds"],spec["duration_s"],**robot_options)
            new=sweep.write_results(Path(d),rows,info,products,spec["seeds"],spec["stress_seeds"],spec["duration_s"],**robot_options)
            assert json.loads((Path(d)/"E193-Manifest.json").read_text(encoding="utf-8"))==manifest, "manifest regenerated differently"
            assert (Path(d)/"E193-Manifest.json").read_bytes()==(out/"E193-Manifest.json").read_bytes()
    seconds=time.perf_counter()-begin
    summary=json.loads((out/"E193-Summary.json").read_text(encoding="utf-8"))
    with (out/"E193-Runs.csv").open(encoding="utf-8-sig",newline="") as stream:
        samples=list(csv.DictReader(stream))
    assert len(samples)==manifest["runs"]
    by_id={r["id"]:r for r in samples}
    assert len(by_id)==len(samples)
    html_spec, browser_rows = html_rows(out/"E193-Report.html")
    assert html_spec == spec and len(browser_rows) == len(samples)
    for r, browser in zip(samples, browser_rows, strict=True):
        statuses = [r["status_" + key] for key in spec["products"]]
        assert browser["id"] == r["id"] and browser["status"] == statuses, r["id"]
        assert browser["never_affordable_n"] == int(r["never_affordable_n"]) == statuses.count("not_affordable")
        assert browser["never_selected_n"] == int(r["never_selected_n"]) == sum(s not in ("purchased", "not_modelled") for s in statuses)
        series=json.loads(r["sampled_ledger_json"])
        assert [p[0] for p in series]==spec["sample_times"]
        for field,index in (("income_total",1),("spent",2),("cash",3),("direct_m2",4),("completed_hexes",5)):
            assert series[-1][index]==float(r[field]),(r["id"],field)
        assert all(b[1]>=a[1] and b[2]>=a[2] for a,b in zip(series,series[1:]))
        assert series[-1][6]==(float(r["elapsed_s"])<spec["duration_s"]-1e-9)
    # Exact replay of observed worst, deliberately stalled, and B counterpart.
    slow_ids = summary["slowest_first_purchase"]
    pair = (slow_ids[0]["id"] if slow_ids else samples[0]["id"])[2:]
    replay_ids = list(dict.fromkeys(["A-" + pair, "B-" + pair, *summary["stalled_run_ids"][:1]]))
    replayed=[]
    for run_id in replay_ids:
        old=by_id[run_id]
        rr=sweep.run_replay(run_id,profiles["A"],profiles["B"],spec["seeds"],spec["stress_seeds"],spec["duration_s"],**robot_options)
        assert rr["row"]["timeline"]==json.loads(old["sampled_ledger_json"])
        assert rr["row"]["purchases"]==json.loads(old["purchase_ledger_json"])
        assert rr["result"]["profile_sha256"]==old["profile_sha256"]
        args=[sys.executable,"-B",str(sweep.HERE/"progression.py"),"--profile",str(profiles[old["profile"]])]
        for k,v in json.loads(old["assumptions"]).items():
            if v is not None:args.extend(["--"+k.replace("_","-"),str(v)])
        args+=["--sample-times",",".join(format(t,"g") for t in spec["sample_times"]),"--format","json","--summary-only"]
        standalone=json.loads(subprocess.check_output(args,cwd=sweep.ROOT,encoding="utf-8"))
        assert standalone["ledger_samples"]==rr["result"]["ledger_samples"]
        assert standalone["purchases"]==rr["result"]["purchases"]
        assert standalone["candidate_status"] == rr["result"]["candidate_status"]
        canonical = [standalone["candidate_status"].get(k, "not_modelled") for k in spec["products"]]
        assert rr["row"]["status"] == canonical == [old["status_" + k] for k in spec["products"]], run_id
        assert int(old["never_affordable_n"]) == len(standalone["never_affordable"])
        assert int(old["never_selected_n"]) == len(standalone["never_selected"])
        replayed.append(dict(status=standalone["candidate_status"],id=run_id,first_paid_s=rr["row"]["first_paid_s"],end_reason=rr["row"]["end_reason"],cash=rr["row"]["cash"],direct_m2=rr["row"]["direct_m2"],profile_sha256=old["profile_sha256"]))
    return dict(result="pass",runs=len(samples),normal=summary["normal"]["runs"],stress=summary["stress"]["runs"],
                bytes_reproduced=generate,html_csv_status_rows_verified=len(samples),rebuild_wall_s=round(seconds,4),ledger_end_values_verified=len(samples),
                sample_count=len(spec["sample_times"]),files=manifest["files"],formula_hashes=spec["calculator_formula_hashes"],
                replays=replayed,raw_bytes=sum((out/p).stat().st_size for p in manifest["files"]),
                estimated_zlib_bytes=sum(len(zlib.compress((out/p).read_bytes(),6)) for p in manifest["files"]))


if __name__=="__main__":
    p=argparse.ArgumentParser(__doc__)
    p.add_argument("--out",type=Path,default=sweep.OUT)
    p.add_argument("--proof",type=Path,help="optional verification JSON (separate from deterministic manifest)")
    args=p.parse_args()
    result=verify(args.out)
    print(json.dumps(result,indent=2,ensure_ascii=True))
    if args.proof: sweep.json_write(args.proof,result,pretty=True)
