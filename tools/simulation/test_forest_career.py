"""E269 career source regressions; only run in grouped Core CPU QA."""
import unittest
from forest_career import (DEFAULT_PROFILE, MODES, E, G, P, Scenario, capability,
                           effective_fleet, load_terms, prerequisites, run, report, render_html, validate_receipts)

class CareerTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.terms=load_terms(DEFAULT_PROFILE,("standard","playtest_kompakt"))
        cls.standard,cls.compact=cls.terms.campaigns

    def test_exact_station_research_gates_and_profile_prices(self):
        g=capability(MODES["normal_station"],self.standard,Scenario(),1)
        reachable={(r["track"],r["level"]) for r in g["ranks"] if r["structurally_reachable"]}
        self.assertIn((E,1),reachable);self.assertIn((E,2),reachable);self.assertNotIn((E,3),reachable)
        self.assertNotIn((G,1),reachable);self.assertNotIn((P,1),reachable)
        self.assertEqual(prerequisites(P,1),(("thermodynamik",1),("geologie",1)))
        self.assertEqual([x["price"] for x in g["station"]],[1500.,6500.])
        self.assertEqual([self.compact.workshop,self.compact.hangar],[750.,3250.])
        self.assertFalse(capability(MODES["normal_station"],self.standard,Scenario(),2)["native_role_matches_source_contract"])
        self.assertIsNotNone(capability(MODES["industry_fleet"],self.compact,Scenario(),1)["blocked_mode"])

    def test_same_terms_engineering_does_not_increase_heat_or_speed(self):
        raw=self.terms.fleet_rows[2];out=effective_fleet(raw,1.28)
        self.assertAlmostEqual(out["capacity_kwh"],raw["capacity_kwh"]*1.28)
        self.assertAlmostEqual(out["drive_kw"],raw["drive_kw"]/1.28)
        self.assertAlmostEqual(out["heat_kw"],raw["heat_kw"]/1.28)
        self.assertEqual(out["width_m"],raw["width_m"]);self.assertEqual(out["work_speed_m_s"],raw["work_speed_m_s"])
        self.assertEqual([v.rate for v in self.terms.forest.fleet[:2]],[0.,0.])

    def test_deterministic_exact_first_and_one_wallet(self):
        s=Scenario(goal=10000.,hours=3.,duty=1.,jitter=0.,overlap=0.,old_share=0.)
        mode=MODES["normal_station"]
        a=run(self.terms,self.standard,mode,s,3,1,"tools")
        b=run(self.terms,self.standard,mode,s,3,2,"tools")
        self.assertEqual(a,run(self.terms,self.standard,mode,s,3,1,"tools"))
        p=self.terms.forest
        first=(p.tools[1].price-(p.start-p.tools[0].price))/p.income/p.tools[0].rate
        self.assertAlmostEqual(a["events"][1]["time_s"],first)
        self.assertAlmostEqual(b["events"][1]["time_s"]*2,first)
        for r in (a,b):
            self.assertLessEqual(r["area_m2"],s.goal);self.assertGreaterEqual(r["balance"],0.)
            self.assertAlmostEqual(r["balance"],p.start+r["area_m2"]*p.income-r["purchase_spent"]-r["charging_spent"],places=5)
            purchases=[e["key"] for e in r["events"] if e["kind"]=="fleet"]
            self.assertEqual(purchases,list(v.key for v in p.fleet[:len(purchases)]))

    def test_no_assumed_site_access_and_offline_report(self):
        s=Scenario(goal=100.,hours=1.,assume_site_access=False)
        r=report(self.terms,s,("normal_station","industry_fleet"),2)
        for row in r["comparisons"]:
            if row["runs"]:self.assertTrue(all(e["kind"]=="tool" for e in row["representative_seed0"]["events"]))
        html=render_html(r)
        self.assertNotIn("__CAREER_DATA__",html);self.assertNotIn('src="http',html)
        self.assertIn("KEINE native Abnahme",html)
        self.assertRaises(ValueError,validate_receipts,{"schema":"forest-career-receipts/1","samples":[{"balance_sha256":"foreign"}]},r)

if __name__=="__main__":unittest.main()
