"""Check delivered E193 files and reproduce every byte in a temporary output.
Run: python -B tools/simulation/verify_sweep.py
No profile or gameplay writes. Optionally --proof writes only verification JSON.
"""
from pathlib import Path
import argparse
import csv
import json
import tempfile
import time
import subprocess
import sys
import zlib

import sweep


def verify(out, generate=True):
    out=Path(out)
    manifest=json.loads((out/"E193-Manifest.json").read_text(encoding="utf-8"))
    spec=manifest["spec"]
    profiles={k:sweep.ROOT/m["file"] for k,m in spec["profiles"].items()}
    assert all(sweep.sha(profiles[k])==m["sha256"] for k,m in spec["profiles"].items())
    assert all(sweep.sha(sweep.ROOT/p)==digest for p,digest in spec["source_hashes"].items())
    assert all(sweep.sha(out/p)==digest for p,digest in manifest["files"].items())
    begin=time.perf_counter()
    if generate:
        with tempfile.TemporaryDirectory(prefix="sweep-recheck-",dir=sweep.HERE) as d:
            rows,info,products=sweep.sweep(profiles["A"],profiles["B"],spec["seeds"],spec["stress_seeds"],spec["duration_s"])
            new=sweep.write_results(Path(d),rows,info,products,spec["seeds"],spec["stress_seeds"],spec["duration_s"])
            assert json.loads((Path(d)/"E193-Manifest.json").read_text(encoding="utf-8"))==manifest, "manifest regenerated differently"
            assert (Path(d)/"E193-Manifest.json").read_bytes()==(out/"E193-Manifest.json").read_bytes()
    seconds=time.perf_counter()-begin
    summary=json.loads((out/"E193-Summary.json").read_text(encoding="utf-8"))
    with (out/"E193-Runs.csv").open(encoding="utf-8-sig",newline="") as stream:
        samples=list(csv.DictReader(stream))
    assert len(samples)==manifest["runs"]
    by_id={r["id"]:r for r in samples}
    assert len(by_id)==len(samples)
    for r in samples:
        series=json.loads(r["sampled_ledger_json"])
        assert [p[0] for p in series]==spec["sample_times"]
        for field,index in (("income_total",1),("spent",2),("cash",3),("direct_m2",4),("completed_hexes",5)):
            assert series[-1][index]==float(r[field]),(r["id"],field)
        assert all(b[1]>=a[1] and b[2]>=a[2] for a,b in zip(series,series[1:]))
        assert series[-1][6]==(float(r["elapsed_s"])<spec["duration_s"]-1e-9)
    # Exact replay of observed worst, deliberately stalled, and B counterpart.
    slow=summary["slowest_first_purchase"][0]["id"]
    replay_ids=[slow,"B-"+slow[2:],summary["stalled_run_ids"][0]]
    replayed=[]
    for run_id in replay_ids:
        old=by_id[run_id]
        rr=sweep.run_replay(run_id,profiles["A"],profiles["B"],spec["seeds"],spec["stress_seeds"],spec["duration_s"])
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
        replayed.append(dict(id=run_id,first_paid_s=rr["row"]["first_paid_s"],end_reason=rr["row"]["end_reason"],cash=rr["row"]["cash"],direct_m2=rr["row"]["direct_m2"],profile_sha256=old["profile_sha256"]))
    return dict(result="pass",runs=len(samples),normal=summary["normal"]["runs"],stress=summary["stress"]["runs"],
                bytes_reproduced=generate,rebuild_wall_s=round(seconds,4),ledger_end_values_verified=len(samples),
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
