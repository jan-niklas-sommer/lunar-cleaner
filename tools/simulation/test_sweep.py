"""E193 regression tests (no source profile writes)."""
from dataclasses import asdict
import csv
import hashlib
import json
from pathlib import Path
import tempfile
import tomllib
import unittest

import sweep
from progression import Assumptions
from verify_sweep import verify


class SweepTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.rows,cls.info,cls.products=sweep.sweep(sweep.BASELINE,sweep.SCENARIO,seeds=3,stress_seeds=1)

    def test_paired_grid_and_actual_stalls(self):
        rows=self.rows
        # 4 nonstalled groups x 3 seeds x 12 comparisons, 2 stress x 1 x12.
        self.assertEqual(len(rows),168)
        self.assertEqual(len(set(r["id"] for r in rows)),len(rows))
        pairs={}
        for r in rows:
            pairs.setdefault(r["pair"],[]).append(r)
        self.assertTrue(all(len(p)==2 and {r["profile"] for r in p}=={"A","B"} for p in pairs.values()))
        normal=[r for r in rows if not sweep.COHORTS[r["cohort"]]["stress"]]
        blocked=[r for r in rows if r["end_reason"].startswith("stalled")]
        self.assertEqual(len(blocked),24)
        self.assertTrue(all(r["first_paid_s"] is None and r["income_total"]==0 for r in blocked))
        self.assertTrue(all(r["end_reason"]=="horizon" for r in normal))
        self.assertTrue(any("not_affordable" in r["status"] for r in normal))
        self.assertTrue(any("skipped_or_dominated" in r["status"] for r in normal))
        self.assertTrue(all("vehicle:unimog" not in self.products for _ in rows))
        self.assertTrue(all("vehicle:unimog" in v["not_modelled"] for v in self.info.values()))

    def test_profile_only_hypothetical_price(self):
        a,b=[tomllib.loads(p.read_text(encoding="utf-8-sig")) for p in (sweep.BASELINE,sweep.SCENARIO)]
        self.assertEqual(a["werkzeuge"]["feuerstock"]["preis"],.30)
        self.assertEqual(b["werkzeuge"]["feuerstock"]["preis"],.24)
        b["werkzeuge"]["feuerstock"]["preis"]=.30
        self.assertEqual(a,b)
        self.assertIn("eisschichten",a)
        self.assertIn("eisschichten",self.info["A"]["ignored_sections"])
        self.assertEqual(self.info["A"]["sha256"],"ca169b099c895c0de8e570dd9d20f4bdb45cb8617ecb4a3cf40e40f987b2d1a0")
        self.assertEqual(self.info["B"]["sha256"],"00c57aae7c8e387a1c7319ab210c56535626fa9692b0cc806cc286e387f4e039")
        self.assertEqual(self.info["A"]["sha256"],sweep.sha(sweep.BASELINE))
        self.assertEqual(self.info["B"]["sha256"],sweep.sha(sweep.SCENARIO))

    def test_pairing_stats_and_nonbuyers(self):
        self.assertEqual(sweep.percentile([None,1.,2.,3.],.9),2.8)
        self.assertIsNone(sweep.percentile([None],.5))
        normal=[r for r in self.rows if not sweep.COHORTS[r["cohort"]]["stress"]]
        summary=sweep.summaries(self.rows,self.products)
        self.assertEqual(summary["normal"]["runs"],len(normal))
        self.assertEqual(summary["stress"]["first_paid"]["n"],0)
        self.assertEqual(summary["stress"]["first_unbought"],24)
        self.assertEqual(summary["paired_normal"]["n"],len(normal)//2)
        for group in (summary["normal"],summary["stress"]):
            for _,values in group["upgrades"].items():
                self.assertEqual(sum(values["statuses"].values()), group["runs"])

    def test_replay_exact_row(self):
        for run in (self.rows[0],self.rows[-1],next(r for r in self.rows if r["profile"]=="B" and r["strategy"]=="automation")):
            replay=sweep.run_replay(run["id"],sweep.BASELINE,sweep.SCENARIO,3,1,7200.)
            self.assertEqual(run,replay["row"])
            self.assertIn("--seed "+str(run["seed"]),replay["replay_command"])
            self.assertEqual(replay["result"]["profile_sha256"],self.info[run["profile"]]["sha256"])
        with self.assertRaisesRegex(ValueError,"Unbekannter Lauf"):
            sweep.run_replay("A-N15-P1-instant-S999",sweep.BASELINE,sweep.SCENARIO,3,1,7200.)

    def test_output_reproducibility_and_csv(self):
        # Temp artifacts contained within the simulation tree, removed by the
        # scoped context manager; neither input TOML is modified.
        before={p:sweep.sha(p) for p in (sweep.BASELINE,sweep.SCENARIO)}
        other,info,products=sweep.sweep(sweep.BASELINE,sweep.SCENARIO,3,1)
        self.assertEqual(other,self.rows)
        with tempfile.TemporaryDirectory(prefix="sweep-test-",dir=sweep.HERE) as d:
            folder=Path(d)
            a=sweep.write_results(folder/"one",self.rows,self.info,self.products,3,1,7200.)
            b=sweep.write_results(folder/"two",other,info,products,3,1,7200.)
            self.assertEqual(a,b)
            for name,digest in a["files"].items():
                self.assertEqual(sweep.sha(folder/"one"/name),digest)
            with (folder/"one"/"E193-Runs.csv").open(encoding="utf-8-sig",newline="") as stream:
                exported=list(csv.DictReader(stream))
            self.assertEqual(len(exported),len(self.rows))
            self.assertEqual(exported[0]["id"],self.rows[0]["id"])
            self.assertEqual(json.loads(exported[0]["assumptions"])["seed"],self.rows[0]["seed"])
            self.assertIn("time_feuerstock_s",exported[0])
            html=(folder/"one"/"E193-Report.html").read_text(encoding="utf-8")
            self.assertNotIn("__E193_DATA__",html)
            self.assertNotIn("__E193_JS__",html)
            self.assertNotIn('src="http',html)
            self.assertNotIn('href="http',html)
            self.assertIn("Balance Lab",html)
        self.assertEqual(before,{p:sweep.sha(p) for p in before})

    def test_robot_limit_reaches_cli_csv_html_and_replay(self):
        # Same seed, profiles and horizon; only robot_limit_per_kind changes.
        # Neither run can afford a robot: unavailable must not mean unaffordable.
        for limit, expected in ((0, "disabled_by_assumption"), (1, "not_affordable")):
            with self.subTest(limit=limit), tempfile.TemporaryDirectory(prefix="status-test-", dir=sweep.HERE) as d:
                opts = {"robot_limit_per_kind": limit}
                rows, info, products = sweep.sweep(sweep.BASELINE, sweep.SCENARIO, 1, 1, 5., **opts)
                sweep.write_results(d, rows, info, products, 1, 1, 5., **opts)
                proof = verify(d, generate=False)
                self.assertEqual(proof["html_csv_status_rows_verified"], 72)
                robots = [k for k, item in info["A"]["products"].items() if item["category"] == "robot"]
                self.assertEqual(len(robots), 2)
                for replay in proof["replays"]:
                    self.assertTrue(all(replay["status"][k] == expected for k in robots))
                summary = sweep.summaries(rows, products)
                for group in (summary["normal"], summary["stress"]):
                    for k in robots:
                        self.assertEqual(group["upgrades"][k]["statuses"][expected], group["runs"])

    def test_exact_ledger_samples_and_boundary(self):
        from progression import load_profile, simulate
        profile=load_profile(sweep.BASELINE)
        cfg=Assumptions(activity=1.,hand_overlap=0.,variation=0.,start_walk_m=0.,setup_s=0.,purchase_delay_s=0.,target="feuerstock",duration_s=31.)
        result=simulate(profile,cfg,sample_times=[0.,15.,30.,31.])
        bare=simulate(profile,cfg)
        self.assertEqual({k:v for k,v in result.items() if k!="ledger_samples"},{k:v for k,v in bare.items() if k!="ledger_samples"})
        points=result["ledger_samples"]
        self.assertAlmostEqual(points[1]["income_total"],.15)
        self.assertAlmostEqual(points[1]["spent"],.01)
        self.assertAlmostEqual(points[2]["income_total"],.30)
        self.assertAlmostEqual(points[2]["spent"],.31)
        self.assertAlmostEqual(points[2]["cash"],0.)
        self.assertTrue(points[3]["carried_after_end"])
        self.assertEqual(points[3]["spent"],points[2]["spent"])
        # Pay 98% threshold, then automatic rest & bonus, not before.
        from dataclasses import replace
        tiny=replace(profile,field_area=1.,direct_per_field=.98,field_count=1,
                     tools=tuple(replace(p,price=1e8) if p.key!="atem" else p for p in profile.tools))
        r=simulate(tiny,replace(cfg,target=None,duration_s=100.),sample_times=[97.,98.,100.])
        before,at,end=r["ledger_samples"]
        self.assertAlmostEqual(before["income_total"],.97)
        self.assertAlmostEqual(at["income_total"],101.)
        self.assertEqual(end["income_total"],at["income_total"])
        self.assertTrue(end["carried_after_end"])
        for row in self.rows:
            time,income,spent,cash,direct,completed,carried=row["timeline"][-1]
            self.assertEqual(time,7200.)
            for field,value in (("income_total",income),("spent",spent),("cash",cash),("direct_m2",direct),("completed_hexes",completed)):
                self.assertEqual(row[field],value)
            self.assertEqual(carried,row["elapsed_s"]<time-1e-9)
            self.assertTrue(all(b[1]>=a[1] and b[2]>=a[2] for a,b in zip(row["timeline"],row["timeline"][1:])))

    def test_invalid_args_and_same_profile(self):
        for seeds,stress,duration in ((0,1,60),(2,3,60),(2,1,-1)):
            with self.assertRaises(ValueError):
                list(sweep.policies(seeds,stress,duration))
        with self.assertRaisesRegex(ValueError,"byte-identisch"):
            sweep.load_both(sweep.BASELINE,sweep.BASELINE)


if __name__=="__main__":
    unittest.main()
