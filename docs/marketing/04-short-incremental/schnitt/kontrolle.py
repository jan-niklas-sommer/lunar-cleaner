"""Reconcile both finished edits with the four included purchase receipts and real test runs."""
import argparse, csv, hashlib, json
from decimal import Decimal
from pathlib import Path


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def rows(path):
    with path.open("r", encoding="utf-8", newline="") as f:
        return list(csv.DictReader(f))


def event(raw, take, marker):
    records=(raw/take/"ereignisse.txt").read_text(encoding="utf-8").splitlines()
    return [s.split() for s in records if s.startswith(marker+" ")]


def events(raw, take, start, end, tool):
    bills = [a for a in event(raw,take,"BILL") if start<=int(a[1])<end]
    assert bills and all(a[4]=="Some(%d)"%tool and Decimal(a[5])>0 for a in bills), take
    return {"take": take, "tool":tool, "first":int(bills[0][1]), "last":int(bills[-1][1]),
            "count":len(bills), "new_m2":str(sum(Decimal(a[5]) for a in bills))}


def common(raw, takes):
    hashes={}
    for file in ("controls.tsv","rail.tsv"):
        hashes[file],={digest(raw/t/file) for t in takes}
    return hashes


def check(base):
    package=base/"04-short-incremental"
    raw=base/"02-capture"/"raw"
    ledger={r["take"]:r for r in rows(package/"nachweis"/"salden.csv")}
    edits={}
    for letter in ("a","b"):
        p=package/"projekte"/("spur-"+letter)
        timeline=rows(p/"frames.csv")
        assert [int(r["timeline30"]) for r in timeline]==list(range(900))
        assert digest(Path(__file__).with_name(p.name+".json"))==read(p/"export.json")["edit_sha256"]
        assert read(p/"schnitt.json")==read(Path(__file__).with_name(p.name+".json"))
        assert all(r[5:7]==[1,30] for r in read(p/"lineage.json")["cuts"])
        edits[letter]=[r["raw_png"] for r in timeline]
    assert edits["a"][60:]==edits["b"][60:]
    for take in ("waage0p","waage6p","spurtag1","spurtag2"):
        data=read(raw/take/"take.json")
        assert not data["returncode"] and data["assets"]=="bots"
        assert data["director"]["FPS"]==30 and data["director"]["EVERY"]==1
    comparison=read(package/"projekte/spur-a/vergleich.json")[0]
    assert comparison["scale"]==1 and comparison["timeline_frame"]==0
    assert [(s["take"],s["start"],s["frames"]) for s in comparison["sources"]]==[
        ("waage0p",246,60),("waage6p",246,60)]
    assert common(raw,("waage0p","waage6p"))==comparison["common_sha256"]
    proof={"intro":[events(raw,"waage0p",246,306,0),events(raw,"waage6p",246,306,6)],
           "intro_camera":comparison["common_sha256"],"progress":[]}
    text=read(package/"projekte/spur-a/schnitt.json")["text"]
    entry=[("eisern08",3,"docht04"),("eisern10",4,"schwung02"),
           ("eisern14b",6,"bogen03"),("eisern16",7,"wolke01")]
    for take,tool,effect in entry:
        row=ledger[take]
        receipt,=event(raw,take,"EARN PURCHASE")
        values=dict(item.split("=",1) for item in receipt[2:])
        assert values["selected"]==values["owned"]=="true"
        assert int(values["index"])==tool and values["id"]==row["selected_tool"]
        assert Decimal(values["paid"])==Decimal(row["payment"])
        assert Decimal(values["before"])-Decimal(values["after"])==Decimal(row["payment"])
        assert values["clock"]==row["owned_clock"]
        rounded=f'{Decimal(row["total_m2"]):.2f}'
        p=read(raw/effect/"take.json")
        assert p["resumed"]==take and p["source_sha256"]==read(raw/take/"take.json")["checkpoint_sha256"]
        cut,=[r for r in read(package/"projekte/spur-a/lineage.json")["cuts"] if r[2]==effect]
        action=events(raw,effect,cut[3],cut[4],tool)
        order=f'{take}/f-{int(row["order_clock"]):07}.png'
        owned=f'{take}/f-{int(row["owned_clock"]):07}.png'
        i,j=(edits["a"].index(k) for k in (order,owned))
        assert j>i and j+1==cut[0]
        assert any(t[0]<=i<j<t[1] and rounded in t[4] and rounded.replace(".",",") in t[3] for t in text)
        proof["progress"].append({"take":take,"tool":values["id"],"payment":row["payment"],
            "order_film_frame":i,"ownership_film_frame":j,"receipt":values["clock"],
            "m2":row["total_m2"],"effect":action})
    proof["village_camera"]=common(raw,("spurtag1","spurtag2"))
    states=[read(raw/t/"take.json") for t in ("spurtag1","spurtag2")]
    assert [s["resumed"] for s in states]==["eisern16","angerdorf03b"]
    assert states[0]["profile"]==states[1]["profile"]
    assert edits["a"][808:810]==["spurtag1/f-0000198.png","spurtag2/f-0000199.png"]
    return proof


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("base",type=Path)
    opt=cli.parse_args()
    print(json.dumps(check(opt.base),indent=2,ensure_ascii=False))
