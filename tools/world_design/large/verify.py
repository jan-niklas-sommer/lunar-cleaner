#!/usr/bin/env python3
"""Verify shipped editorial TOML against a real probe; preserve compact witness.
This does not validate physical prop placement or native rendering.
"""
import argparse
import collections
import hashlib
import json
import statistics
import tomllib
from pathlib import Path
from curate import parse, curate, render, dist


def main():
    p=argparse.ArgumentParser();p.add_argument("probe",type=Path);p.add_argument("manifest",type=Path);p.add_argument("--witness",type=Path,required=True);args=p.parse_args()
    profile,actual_v,actual_r,actual_w,habs,surf=parse(args.probe)
    prof,vs,rs,ms,regions,roles,kinds,connected,_,_=curate(args.probe)
    source=args.manifest.read_bytes();data=tomllib.loads(source.decode("utf-8"))
    assert set(data)=={"version","size","seed","radius_m","village_count","title","theme","villages","landmarks"}
    assert (data["version"],data["size"],data["seed"],data["radius_m"],data["village_count"])==(1,"large",profile["seed"],profile["radius"],120)
    assert source.decode("utf-8").replace("\r\n","\n")==render(prof,vs,ms)
    byid={x["id"]:x for x in actual_v}; assert len(data["villages"])==len(byid)==120
    assert {v["id"] for v in data["villages"]}==set(byid)
    assert len({v["name"] for v in data["villages"]+data["landmarks"]})==len(data["villages"])+len(data["landmarks"])
    for v in data["villages"]:
        assert set(v)=={"id","name","role","description","direction"}
        a=byid[v["id"]]; assert tuple(v["direction"])==a["q"]
        assert (v["role"]=="homebase")==a["home"]
    authored={m["name"]:m for m in ms};assert len(data["landmarks"])==len(authored)
    road_dirs={r["q"]:r for r in actual_r};water_dirs={w["q"]:w for w in actual_w}
    for v in data["landmarks"]:
        assert set(v)=={"name","kind","description","direction","village_id"}
        q=tuple(v["direction"]);m=authored[v["name"]]; assert q==m["q"] and v["village_id"]==m["village_id"] in byid
        if v["kind"]=="lake":
            assert q in water_dirs and water_dirs[q]["kind"]=="Lake" and water_dirs[q]["road"]==m["road_id"]
        else:
            assert q in road_dirs and road_dirs[q]["water"]=="Dry" and road_dirs[q]["id"]==m["road_id"]
    r=profile["radius"]
    near=[min(dist(a["q"],b["q"],r) for b in actual_v if a["id"]!=b["id"]) for a in actual_v]
    routes=[m["route_m"] for m in ms if m["kind"]!="lake"]
    water_link_count=collections.Counter(w["kind"] for w in actual_w)
    witness={
        "profile":profile,"source_probe_normalized_sha256":hashlib.sha256(("\n".join(args.probe.read_text(encoding="utf-8-sig").splitlines())+"\n").encode()).hexdigest(),
        "manifest_sha256":hashlib.sha256(source).hexdigest(),"named_villages":len(vs),"regions":regions,"roles":roles,"landmarks":kinds,
        "connected_road_nodes":connected,"roads_by_kind":collections.Counter(x["kind"] for x in rs),
        "road_km_by_kind":{k:round(sum(x["length"] for x in rs if x["kind"]==k)/1000,3) for k in sorted({x["kind"] for x in rs})},
        "nearest_other_village_straight_m":{"min":round(min(near),3),"median":round(statistics.median(near),3),"max":round(max(near),3)},
        "road_landmark_route_from_nearest_village_m":{"min":round(min(routes),3),"median":round(statistics.median(routes),3),"max":round(max(routes),3)},
        "sparse_sphere_habitat_counts":habs,"sparse_sphere_surface_counts":surf,"cross_road_water_sample_counts":water_link_count,
        "village_witnesses":[{k:v[k] for k in ("id","home","q","elevation","moisture","water","biome","slope","relief","degree","region","name","role")} for v in vs],
        "landmark_witnesses":[{**{k:m[k] for k in ("name","kind","q","village_id","road_id","route_m")},"actual_row":water_dirs[m["q"]] if m["kind"]=="lake" else road_dirs[m["q"]]} for m in ms],
    }
    args.witness.write_text(json.dumps(witness,ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
    print(json.dumps({k:v for k,v in witness.items() if not k.endswith("_witnesses")},ensure_ascii=False,indent=2))
    print("WORLD_LARGE_VERIFY_OK exact_villages=120 linked_landmarks="+str(len(ms)))

if __name__=="__main__":main()
