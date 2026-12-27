"""E193 deterministic paired progression sweeps and offline HTML report.

Python 3.11+, no third-party dependencies. Run from repository root:
  python -B tools/simulation/sweep.py
  python -B tools/simulation/sweep.py --replay A-N45-P1-instant-S000
Two complete TOML profiles are only read. No game files are modified.
"""
from __future__ import annotations

import argparse
from dataclasses import asdict, replace
import csv
import hashlib
import itertools
import inspect
import json
import math
from pathlib import Path
import sys

sys.dont_write_bytecode = True
from progression import Assumptions, DATEI, ESTIMATE_LIMITS, STRATEGIES, load_profile, simulate, feldzahl, leistung

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
BASELINE = HERE / "profiles" / "baseline-8733283.toml"
SCENARIO = HERE / "profiles" / "what-if-feuerstock.toml"
OUT = HERE / "out" / "e232"
DEFAULT_ROBOT_LIMIT = Assumptions().robot_limit_per_kind
TEMPLATE = HERE / "report-template.html"
SCHEMA = "eisplanet-sweep/1"

# The same seed/assumptions apply to both profiles. Values are scenario
# assumptions, not statistical observations of actual human play.
COHORTS = {
    "N15": {"label": "Gelegentlich · 15 %", "stress": False, "activity": .15, "hand_overlap": .45, "duo_overlap": .50},
    "N45": {"label": "Vorsichtig · 45 %", "stress": False, "activity": .45, "hand_overlap": .24, "duo_overlap": .40},
    "N72": {"label": "Normal · 72 %", "stress": False, "activity": .72, "hand_overlap": .12, "duo_overlap": .20},
    "N95": {"label": "Effizient · 95 %", "stress": False, "activity": .95, "hand_overlap": .04, "duo_overlap": .07},
    "Z00": {"label": "Stress · keine Aktivität", "stress": True, "activity": 0., "robot_activity": 0., "variation": 0.},
    "X99": {"label": "Stress · vollständige Überlappung", "stress": True, "activity": 1., "hand_overlap": 1., "robot_overlap": 1., "variation": 0.},
}
METRICS = (
    "id", "pair", "profile", "cohort", "players", "strategy", "seed", "activity",
    "end_reason", "elapsed_s", "completed_hexes", "field_count", "direct_m2", "auto_m2", "human_m2", "robot_m2",
    "income_direct", "income_rest", "income_bonus", "income_total", "spent", "cash", "peak_cash",
    "first_paid_s", "first_key", "best_tool", "n_bought", "never_selected_n", "never_affordable_n", "end_goal",
    "end_gap", "time_start_s", "time_travel_s", "time_assignment_s", "time_shopping_s", "time_work_s",
    "effective_human", "effective_robot", "purchases", "buy_times", "status", "wait_s", "timeline",
)
# purchases = [ID, time, affordable time, cost, cash after, gain m²/s, payback work seconds]
PURCHASE_COLUMNS = ("key", "time_s", "affordable_s", "cost", "cash_after", "marginal_effective_m2_s", "payback_work_s")
LEDGER_COLUMNS = ("time_s", "income_total", "spent", "cash", "direct_m2", "completed_hexes", "carried_after_end")
STATUS = ("purchased", "not_affordable", "skipped_or_dominated", "affordable_never_selected", "disabled_by_assumption", "not_modelled")


def sample_grid(duration_s):
    # Denser first five minutes and fixed ten-minute checkpoints thereafter.
    return sorted({0.,duration_s,*[float(t) for t in (60,120,300) if t < duration_s], *[float(t) for t in range(600,int(duration_s)+1,600) if t < duration_s]})

def policies(seeds=60, stress_seeds=4, duration_s=7200, *, robot_limit_per_kind=DEFAULT_ROBOT_LIMIT):
    """Yield stable pair IDs and identical Assumptions across both profiles."""
    if type(seeds) is not int or seeds <= 0 or seeds > 10000:
        raise ValueError("seeds: integer 1..10000")
    if type(stress_seeds) is not int or stress_seeds <= 0 or stress_seeds > seeds:
        raise ValueError("stress-seeds: integer 1..seeds")
    if not math.isfinite(duration_s) or duration_s <= 0:
        raise ValueError("duration-s: positive finite")
    for cohort, desc in COHORTS.items():
        overrides = {k:v for k,v in desc.items() if k not in ("label", "stress")}
        for seed, players, strategy in itertools.product(range(stress_seeds if desc["stress"] else seeds), (1,2), STRATEGIES):
            pid = f"{cohort}-P{players}-{strategy}-S{seed:03d}"
            yield pid, cohort, Assumptions(seed=seed, players=players, strategy=strategy, duration_s=duration_s, robot_limit_per_kind=robot_limit_per_kind, **overrides)


def path_label(path):
    path = Path(path).resolve()
    try:
        return path.relative_to(ROOT).as_posix()
    except ValueError:
        return path.as_posix()


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def profile_info(path, profile):
    return dict(file=path_label(path), sha256=profile.sha256,
                start_budget=profile.start_money, money_per_m2=profile.money_per_m2,
                base_bonus=profile.base_bonus, bonus_step=profile.bonus_step,
                pay_rest=profile.pay_rest, field_count=profile.field_count,
                field_area=profile.field_area, direct_per_field=profile.direct_per_field,
                ignored_sections=list(profile.ignored_sections),
                products={p.key: dict(price=p.price, nominal_m2_s=p.rate, category=p.category)
                          for p in (*profile.tools, *profile.robots)},
                not_modelled=dict(profile.unsupported))


def row(label, pair, cohort, cfg, result, products):
    bought = result["purchases"]
    first = bought[0] if bought else {}
    state = result["candidate_status"]
    statuses = [state.get(k, "not_modelled") for k in products]
    # simulate() is the only classifier; not_modelled means absent from this profile.
    q = result["effective"]
    output = dict(id=f"{label}-{pair}", pair=pair, profile=label, cohort=cohort, players=cfg.players,
                  strategy=cfg.strategy, seed=cfg.seed, activity=cfg.activity,
                  end_reason=result["end_reason"], elapsed_s=result["elapsed_s"],
                  completed_hexes=result["completed_hexes"], field_count=result["field_count"],
                  direct_m2=result["direct_m2"], auto_m2=result["auto_m2"], human_m2=result["human_m2"],
                  robot_m2=result["robot_m2"], income_direct=result["income"]["direct_area"],
                  income_rest=result["income"]["automatic_rest"], income_bonus=result["income"]["hex_bonus"],
                  income_total=result["income"]["total"], spent=result["spent"], cash=result["cash"],
                  peak_cash=result["peak_cash"], first_paid_s=first.get("time_s"), first_key=first.get("key"),
                  best_tool=result["best_tool"], n_bought=len(bought),
                  never_selected_n=sum(s not in ("purchased","not_modelled") for s in statuses),
                  never_affordable_n=statuses.count("not_affordable"),
                  end_goal=(result["end_goal"] or {}).get("key"),
                  end_gap=(result["end_goal"] or {}).get("gap"),
                  time_start_s=result["time_s"]["start"], time_travel_s=result["time_s"]["travel"],
                  time_assignment_s=result["time_s"]["assignment"], time_shopping_s=result["time_s"]["shopping"],
                  time_work_s=result["time_s"]["work"], effective_human=q["human_rate_multiplier"],
                  effective_robot=q["robot_rate_multiplier"],
                  purchases=[[p[k] for k in PURCHASE_COLUMNS] for p in bought],
                  buy_times=[result["buy_time_s"].get(k) for k in products],
                  status=statuses, wait_s=[result["time_working_towards_s"].get(k, 0.) for k in products],
                  timeline=[[stamp[k] for k in LEDGER_COLUMNS] for stamp in result["ledger_samples"]])
    return output


def percentile(values, q):
    """Linear interpolation between consecutive sorted ranks; None for no samples."""
    seq = sorted(x for x in values if x is not None)
    if not seq:
        return None
    j = (len(seq)-1)*q
    a = int(j)
    return seq[a] + (seq[math.ceil(j)]-seq[a]) * (j-a)


def stats(values):
    seq = [v for v in values if v is not None]
    return dict(n=len(seq), median=percentile(seq,.5), p90=percentile(seq,.9), p95=percentile(seq,.95))


def group_summary(rows, products):
    summary = dict(runs=len(rows), end_counts={},
                   first_paid=stats(r["first_paid_s"] for r in rows),
                   first_unbought=sum(r["first_paid_s"] is None for r in rows),
                   direct=stats(r["direct_m2"] for r in rows), income=stats(r["income_total"] for r in rows),
                   cash=stats(r["cash"] for r in rows), completed=stats(r["completed_hexes"] for r in rows),
                   upgrades={})
    if rows:
        summary["income_timeline"] = [dict(time_s=s[0], median=percentile((r["timeline"][i][1] for r in rows),.5), carried=sum(r["timeline"][i][6] for r in rows)) for i,s in enumerate(rows[0]["timeline"])]
    for r in rows:
        key = r["end_reason"]
        summary["end_counts"][key] = summary["end_counts"].get(key,0)+1
    for i, key in enumerate(products):
        summary["upgrades"][key] = dict(times=stats(r["buy_times"][i] for r in rows),
                                         statuses={s: sum(r["status"][i]==s for r in rows) for s in STATUS},
                                         total_work_wait_s=sum(r["wait_s"][i] for r in rows))
    return summary


def paired(rows):
    by_pair = {}
    for r in rows:
        by_pair.setdefault(r["pair"], {})[r["profile"]] = r
    pairs = [p for p in by_pair.values() if set(p)=={"A","B"}]
    return dict(n=len(pairs),
                both_first_paid=sum(p["A"]["first_paid_s"] is not None and p["B"]["first_paid_s"] is not None for p in pairs),
                first_paid_delta_s=stats(p["B"]["first_paid_s"]-p["A"]["first_paid_s"] for p in pairs
                                         if p["A"]["first_paid_s"] is not None and p["B"]["first_paid_s"] is not None),
                area_delta_m2=stats(p["B"]["direct_m2"]-p["A"]["direct_m2"] for p in pairs),
                income_delta=stats(p["B"]["income_total"]-p["A"]["income_total"] for p in pairs))


def replay_command(info, cfg, *, duration=None):
    def shell(s):
        return "'" + str(s).replace("'", "''") + "'"
    args = ["python", "-B", "tools/simulation/progression.py", "--profile", shell(info["file"])]
    for key,value in asdict(cfg).items():
        if value is not None:
            args += ["--" + key.replace("_","-"), str(value)]
    times=sample_grid(cfg.duration_s)
    return " ".join(args + ["--sample-times", ",".join(format(t,"g") for t in times), "--format", "json", "--summary-only"])


def load_both(a, b):
    paths = {"A": Path(a), "B": Path(b)}
    profiles = {k: load_profile(path) for k,path in paths.items()}
    info = {k: profile_info(paths[k],p) for k,p in profiles.items()}
    if info["A"]["sha256"] == info["B"]["sha256"]:
        raise ValueError("Die zwei Vergleichsprofile sind byte-identisch; zwei unterschiedliche TOML-Szenarien angeben.")
    products = sorted(set(info["A"]["products"])|set(info["B"]["products"]),
                      key=lambda key: ((info["A"]["products"].get(key) or info["B"]["products"][key])["category"]=="robot",
                                       (info["A"]["products"].get(key) or info["B"]["products"][key])["price"],key))
    return profiles, info, products


def sweep(a, b, seeds=60, stress_seeds=4, duration_s=7200, *, robot_limit_per_kind=DEFAULT_ROBOT_LIMIT):
    profiles, info, products = load_both(a, b)
    rows = []
    for pair, cohort, cfg in policies(seeds, stress_seeds, duration_s, robot_limit_per_kind=robot_limit_per_kind):
        for label in ("A","B"):
            r = simulate(profiles[label], cfg, include_events=False, sample_times=sample_grid(duration_s))
            rows.append(row(label, pair, cohort, cfg, r, products))
    # Abort on mid-run file modification, rather than mislabeling the report.
    for label, path in (("A",a),("B",b)):
        if sha(path)!=info[label]["sha256"]:
            raise ValueError(f"{path}: Profil während Sweep verändert")
    return rows, info, products


def summaries(rows, products):
    normal = [r for r in rows if not COHORTS[r["cohort"]]["stress"]]
    stress = [r for r in rows if COHORTS[r["cohort"]]["stress"]]
    groups = {}
    for profile, players, strategy in itertools.product(("A","B"),(1,2),STRATEGIES):
        selected = [r for r in normal if (r["profile"],r["players"],r["strategy"])==(profile,players,strategy)]
        groups[f"{profile}-{players}-{strategy}"] = group_summary(selected, products)
    # Worst observed first-buy and stalled runs are explicitly replayable.
    slow = sorted((r for r in normal if r["first_paid_s"] is not None),key=lambda r:(-r["first_paid_s"],r["id"]))[:10]
    no_purchase = [r["id"] for r in normal if r["first_paid_s"] is None]
    return dict(schema=SCHEMA, normal=group_summary(normal,products), stress=group_summary(stress,products),
                paired_normal=paired(normal), groups=groups,
                slowest_first_purchase=[dict(id=r["id"], seconds=r["first_paid_s"]) for r in slow],
                normal_no_purchase=no_purchase,
                stalled_run_ids=[r["id"] for r in rows if r["end_reason"].startswith("stalled")])


def json_write(path, data, pretty=False):
    path.write_text(json.dumps(data, ensure_ascii=False, allow_nan=False, sort_keys=True,
                               indent=2 if pretty else None, separators=None if pretty else (",",":"))+"\n", encoding="utf-8",newline="\n")


def safe_csv_cell(value):
    if isinstance(value, str) and value.startswith(("=","+","-","@","\t","\r")):
        return "'" + value
    return "" if value is None else value


def csv_export(path, rows, info, products, duration_s, *, robot_limit_per_kind=DEFAULT_ROBOT_LIMIT):
    scalar = METRICS[:-5]
    names = [*scalar,"profile_file","profile_sha256","stress_case","assumptions","replay_command"]
    names += [f"time_{k}_s" for k in products] + [f"status_{k}" for k in products] + [f"work_towards_{k}_s" for k in products]
    names += ["purchase_ledger_json", "sampled_ledger_json"]
    lookup = {pair:cfg for pair,cohort,cfg in policies(max(r["seed"] for r in rows)+1, max(r["seed"] for r in rows if COHORTS[r["cohort"]]["stress"])+1,duration_s,robot_limit_per_kind=robot_limit_per_kind)}
    with path.open("w",encoding="utf-8-sig",newline="") as stream:
        writer=csv.writer(stream,lineterminator="\n")
        writer.writerow(names)
        for r in rows:
            cfg=lookup[r["pair"]]
            meta=info[r["profile"]]
            values=[r[k] for k in scalar]+[meta["file"],meta["sha256"],COHORTS[r["cohort"]]["stress"],
                  json.dumps(asdict(cfg),sort_keys=True,separators=(",",":")),replay_command(meta,cfg)]
            values += r["buy_times"]+r["status"]+r["wait_s"]
            values += [json.dumps(r["purchases"],separators=(",",":")),json.dumps(r["timeline"],separators=(",",":"))]
            writer.writerow(map(safe_csv_cell,values))


def write_results(out, rows, info, products, seeds, stress_seeds, duration_s, *, robot_limit_per_kind=DEFAULT_ROBOT_LIMIT):
    out = Path(out)
    out.mkdir(parents=True,exist_ok=True)
    spec=dict(schema=SCHEMA, seeds=seeds, stress_seeds=stress_seeds, duration_s=duration_s,
              profiles=info, cohorts=COHORTS, base_assumptions=asdict(Assumptions(duration_s=duration_s,robot_limit_per_kind=robot_limit_per_kind)),
              products=products, metrics=METRICS, purchase_columns=PURCHASE_COLUMNS, ledger_columns=LEDGER_COLUMNS, sample_times=sample_grid(duration_s),
              limits=ESTIMATE_LIMITS, source_hashes={path_label(p):sha(p) for p in (HERE/"progression.py", HERE/"sweep.py", HERE/"report-template.html", HERE/"report.css", HERE/"report-core.js", HERE/"report-timeline.js", HERE/"report-detail.js")},
              calculator_formula_hashes={f"tools/balancing.py::{fn.__name__}": hashlib.sha256(inspect.getsource(fn).replace("\r\n","\n").encode("utf-8")).hexdigest() for fn in (leistung,feldzahl)})
    data=dict(spec=spec, rows=[[r[k] for k in METRICS] for r in rows])
    csv_export(out/"E193-Runs.csv",rows,info,products,duration_s,robot_limit_per_kind=robot_limit_per_kind)
    json_write(out/"E193-Summary.json",summaries(rows,products),pretty=True)
    # JSON is a non-executable script data block. Escape user-controlled strings
    # so even a custom path containing </script> cannot inject script markup.
    payload=json.dumps(data,ensure_ascii=False,allow_nan=False,separators=(",",":")).replace("<","\\u003c").replace(">","\\u003e").replace("&","\\u0026")
    source=TEMPLATE.read_text(encoding="utf-8")
    if source.count("__E193_DATA__")!=1:
        raise ValueError("report template missing unique data marker")
    css=(HERE/"report.css").read_text(encoding="utf-8")
    js="\n".join((HERE/p).read_text(encoding="utf-8") for p in ("report-core.js", "report-timeline.js", "report-detail.js"))
    for marker in ("__E193_CSS__", "__E193_JS__"):
        if source.count(marker)!=1: raise ValueError(f"missing report marker {marker}")
    (out/"E193-Report.html").write_text(source.replace("__E193_CSS__",css).replace("__E193_JS__",js).replace("__E193_DATA__",payload),encoding="utf-8",newline="\n")
    manifest=dict(spec=spec,runs=len(rows),files={p:sha(out/p) for p in ("E193-Runs.csv","E193-Summary.json","E193-Report.html")})
    json_write(out/"E193-Manifest.json",manifest,pretty=True)
    return manifest


def run_replay(run_id,a,b,seeds,stress_seeds,duration_s, *, robot_limit_per_kind=DEFAULT_ROBOT_LIMIT):
    profiles,info,products=load_both(a,b)
    label,sep,pair=run_id.partition("-")
    if not sep or label not in profiles:
        raise ValueError("Replay-ID: A- oder B- mit identischer Pair-ID erwartet")
    for pid,cohort,cfg in policies(seeds,stress_seeds,duration_s,robot_limit_per_kind=robot_limit_per_kind):
        if pid==pair:
            result=simulate(profiles[label],cfg,include_events=True,sample_times=sample_grid(duration_s))
            return dict(row=row(label,pair,cohort,cfg,result,products),
                        replay_command=replay_command(info[label],cfg), result=result)
    raise ValueError(f"Unbekannter Lauf {run_id}; Seeds und Horizont des Berichts angeben")


def main():
    if hasattr(sys.stdout,"reconfigure"): sys.stdout.reconfigure(encoding="utf-8")
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--profile-a",type=Path,default=BASELINE)
    p.add_argument("--profile-b",type=Path,default=SCENARIO)
    p.add_argument("--seeds",type=int,default=60)
    p.add_argument("--stress-seeds",type=int,default=4)
    p.add_argument("--duration-s",type=float,default=7200)
    p.add_argument("--out",type=Path,default=OUT)
    p.add_argument("--robot-limit-per-kind", type=int, default=DEFAULT_ROBOT_LIMIT,
                   help="Robotergrenze pro Typ und Lauf (0: deaktiviert), auch beim Replay angeben")
    p.add_argument("--replay",help="Lauf-ID, gibt Ergebnis inkl. Ereignissen aus; keine Ausgabedatei")
    args=p.parse_args()
    try:
        if args.replay:
            print(json.dumps(run_replay(args.replay,args.profile_a,args.profile_b,args.seeds,args.stress_seeds,args.duration_s,robot_limit_per_kind=args.robot_limit_per_kind),ensure_ascii=False,indent=2,allow_nan=False))
            return
        rows,info,products=sweep(args.profile_a,args.profile_b,args.seeds,args.stress_seeds,args.duration_s,robot_limit_per_kind=args.robot_limit_per_kind)
        manifest=write_results(args.out,rows,info,products,args.seeds,args.stress_seeds,args.duration_s,robot_limit_per_kind=args.robot_limit_per_kind)
        print(f"{manifest['runs']} reproduzierbare Läufe; HTML, CSV, Summary und Manifest: {args.out}")
        print(json.dumps({"normal":len([r for r in rows if not COHORTS[r["cohort"]]["stress"]]),
                          "stress":len([r for r in rows if COHORTS[r["cohort"]]["stress"]]),
                          "stalled":sum(r["end_reason"].startswith("stalled") for r in rows),
                          "profile_hashes":{k:v["sha256"] for k,v in info.items()}},indent=2))
    except (ValueError,OSError) as exc: p.exit(2,f"Sweep: {exc}\n")


if __name__=="__main__": main()
