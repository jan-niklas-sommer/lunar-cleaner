"""Bind the 20 s teaser to the action, not just the presence of a corresponding file."""
import argparse
import json
from decimal import Decimal
from pathlib import Path
from kontrolle import common, digest, event, events, read, rows


def fields(raw, name, key, clock=None):
    entries = event(raw,name,"EARN "+key)
    for entry in entries:
        d = dict(p.split("=",1) for p in entry if "=" in p)
        if clock is None or int(d["clock"])==clock:
            yield d


def exactly(raw, name, key, clock=None):
    row, = fields(raw,name,key,clock)
    return row


def verify(base):
    package=base/"04-short-incremental"
    raw=base/"02-capture"/"raw"
    p=package/"projekte"/"feierabend"
    cut=read(Path(__file__).with_suffix(".json"))
    movie=rows(p/"frames.csv")
    assert len(movie)==cut["frames"]==600
    assert [int(r["timeline30"]) for r in movie]==list(range(600))
    assert cut["size"]==[1080,1920]
    assert [r["raw_png"] for r in movie]==[
        f"{name}/f-{j:07d}.png" for name,f,n in cut["cuts"] for j in range(f,f+n)]
    assert movie[467]["raw_png"]=="morgen06/f-0000449.png"
    assert movie[468]["raw_png"]=="morgen05/f-0000450.png"
    checks={}
    for name,start,count in cut["cuts"]:
        data=read(raw/name/"take.json")
        assert data["returncode"]==0 and data["director"]["FPS"]==30
        assert data["director"]["EVERY"]==1 and not data["extra"]
        checks[name]=data["build"]["revision"]
        shots={int(x["frame"]) for x in rows(raw/name/"frames.csv")}
        assert all(i in shots for i in range(start,start+count))
    act=events(raw,"zwei02-host",465,533,0)
    assert act["count"]==2
    order=exactly(raw,"eisern14b","ORDER",248)
    bill=exactly(raw,"eisern14b","PURCHASE",322)
    assert order["id"]==bill["id"]=="doppel_unkrautbrenner"
    assert Decimal(bill["before"])-Decimal(bill["after"])==Decimal(bill["paid"])==Decimal(order["price"])==225
    assert bill["owned"]==bill["selected"]=="true"
    source=read(raw/"spur6sd"/"take.json")
    assert source["resumed"]=="eisern14b"
    assert source["source_sha256"]==read(raw/"eisern14b"/"take.json")["checkpoint_sha256"]
    effect=events(raw,"spur6sd",248,316,6)
    car=exactly(raw,"kurve05","VEHICLE",111)
    assert car["id"]=="g_klasse" and car["owned"]==car["selected"]=="true" and Decimal(car["paid"])==3600
    assert exactly(raw,"kurve05","TOUR_KEYS",238)["down"]=="[KeyW]"
    poses=[x for x in fields(raw,"kurve05","TOUR_POSE") if 238<int(x["clock"])<=305]
    assert len(poses)>20 and Decimal(poses[-1]["kwh"])<6
    distance=sum(Decimal(x["arc_m"]) for x in poses)
    assert distance>1
    robots=list(fields(raw,"duft12","INDUSTRY_PAID"))
    assert [int(x["clock"]) for x in robots]==[352,447]
    assert all(Decimal(x["paid"])==1500 and Decimal(x["before"])-Decimal(x["after"])==1500 for x in robots)
    working=[x for x in fields(raw,"duft12","ROBOT") if 730<=int(x["clock"])<=797 and x["status"]=="Working" and Decimal(x["last_m2"])>0]
    simultaneous=set(int(a["clock"]) for a in working if a["id"]=="0") & set(int(a["clock"]) for a in working if a["id"]=="1")
    assert {734,760}<=simultaneous
    takes=["morgen06","morgen05"]
    paths=common(raw,takes)
    before,after=[read(raw/t/"take.json") for t in takes]
    assert (before["resumed"],after["resumed"])==("eisern16","wohn04")
    assert before["profile"]==after["profile"]
    route=["eisern16","angerdorf01","angerdorf01b","angerdorf01c","angerdorf02","angerdorf03","angerdorf02b","angerdorf03b","wohn01","wohn02","wohn03","wohn04"]
    for a,b in list(zip(route,route[1:]))+[(route[0],takes[0]),(route[-1],takes[1])]:
        earlier,later=(read(raw/t/"take.json") for t in (a,b))
        assert later["resumed"]==a and earlier["checkpoint_sha256"]==later["source_sha256"]
    a,b=(exactly(raw,t,"HOLD") for t in (route[0],route[-1]))
    area=Decimal(b["m2"])-Decimal(a["m2"])
    assert area==Decimal("624.08589974") and a["spent"]==b["spent"]
    return dict(edit_sha256=digest(Path(__file__).with_suffix(".json")),frames_sha256=digest(p/"frames.csv"),
                builds=checks,breaths=act,burner=bill,trail=effect,car=car,sampled_arc_m=str(distance),
                robot_purchase_clocks=[352,447],small_pair_positive_in_view=sorted(simultaneous),
                camera=paths,progress_chain=route,credited_in_whole_run_m2=str(area))


if __name__=="__main__":
    if not __debug__: raise RuntimeError("Run without -O")
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("base",type=Path)
    print(json.dumps(verify(cli.parse_args().base),indent=2,ensure_ascii=False))
