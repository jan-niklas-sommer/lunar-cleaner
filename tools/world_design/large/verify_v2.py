#!/usr/bin/env python3
"""Summarize actual native direct-rustc V2 placement witness, never hide failures."""
import argparse
import collections
import hashlib
import json
from pathlib import Path
import tomllib


def main():
    p=argparse.ArgumentParser();p.add_argument("witness",type=Path);p.add_argument("asset_root",type=Path);args=p.parse_args()
    raw=args.witness.read_text(encoding="utf-8-sig").splitlines()
    assert raw and raw[-1].startswith("FULL_V2_END "),"Incomplete CPU proof"
    report={}; villages=collections.defaultdict(list); buildings=collections.defaultdict(list); omission=collections.defaultdict(collections.Counter); summaries={}; errors=[]
    for line in raw:
        fields=line.split("\t"); k=fields.pop(0)
        if k=="P":
            size,version,radius,res,count,roads,elapsed=fields
            report[size]={"recipe":int(version),"radius":float(radius),"frost_resolution":int(res),"sites":int(count),"roads":int(roads),"generation_s":float(elapsed)}
        elif k=="ATLAS":
            size,status,*values=fields;report[size]["atlas"]=dict(status=status,values=values)
        elif k=="V":
            size,id,home,kind,homes,count,service,plaza,pads,admitted,model_omissions,loaded,fail,step,repeat,ms=fields
            villages[size].append(dict(id=int(id),home=int(home),archetype=kind,homes=int(homes),buildings=int(count),service=int(service),plaza=int(plaza),pads=int(pads),admitted=int(admitted),model_omissions=int(model_omissions),loaded=int(loaded),entry_fail=int(fail),step=float(step),repeat=int(repeat),ms=float(ms)))
        elif k=="B":
            size,id,slot,model,route,steps,peak,result=fields
            buildings[size].append(dict(village_id=int(id),slot=int(slot),model=model,route_points=int(route),steps=int(steps),peak=float(peak),result=result))
        elif k=="O":
            size,id,slot,reason=fields;omission[size][f"slot_{slot}_{reason}"]+=1
        elif k=="SUM":size,values=fields;summaries[size]=values
        elif k in {"SFAIL","DFAIL"}:errors.append([k,*fields])
        elif k.startswith("FULL_V2_END "):continue
        else:raise ValueError(f"unknown witness {k}")
    for size,count in (("small",6),("medium",24),("large",120)):
        r=report[size]; vs=villages[size];bs=buildings[size]; design=tomllib.loads((args.asset_root/f"world_design/planet_{size}.toml").read_text(encoding="utf8"))
        actual_ids={v["id"] for v in vs};design_ids={v["id"] for v in design["villages"]}
        assert len(vs)==len(actual_ids)==r["sites"]==count and actual_ids==design_ids
        assert sum(v["home"] for v in vs)==1
        assert {v["id"] for v in vs if v["home"]}=={v["id"] for v in design["villages"] if v["role"]=="homebase"}
        assert len({(b["village_id"],b["slot"]) for b in bs})==len(bs)
        assert all(32<=b["slot"]<38 or 48<=b["slot"]<50 for b in bs)
        assert sum(v["loaded"] for v in vs)==len(bs)
        errors_b=[b for b in bs if b["result"]!="PASS"]
        assert len(errors_b)==sum(v["entry_fail"] for v in vs)
        r.update(homes=sum(v["homes"] for v in vs),home_distribution=collections.Counter(v["homes"] for v in vs),planned_buildings=sum(v["buildings"] for v in vs),loaded_buildings=len(bs),services=sum(v["service"] for v in vs),plazas=sum(v["plaza"] for v in vs),planner_pads=sum(v["pads"] for v in vs),detail_placements=sum(v["admitted"] for v in vs),model_omissions=sum(v["model_omissions"] for v in vs),detail_omission_reasons=omission[size],archetypes=collections.Counter(v["archetype"] for v in vs),exact_repeats=sum(v["repeat"] for v in vs),entry_pass=len(bs)-len(errors_b),entry_failed=len(errors_b),entry_failures=errors_b,max_sampled_step=max(b["peak"] for b in bs),max_placement_ms=max(v["ms"] for v in vs),raw_summary=summaries[size])
    print(json.dumps({"normalized_witness_sha256":hashlib.sha256(("\n".join(raw)+"\n").encode()).hexdigest(),"report":report,"support_or_detail_error_rows":errors},ensure_ascii=False,indent=2))

if __name__=="__main__":main()
