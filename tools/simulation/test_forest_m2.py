"""Authored E269 regressions; run only in the approved shared CPU batch."""
import unittest
from forest_m2 import DEFAULT_PROFILE, forecast, parse_profile, report

class ForestForecastTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.p = parse_profile(DEFAULT_PROFILE.read_bytes())

    def run_case(self, **overrides):
        args = dict(seed=0, players=1, goal=10000., strategy="next", duty=1.,
                    jitter=0., overlap=0., planned=False, max_hours=4.)
        return forecast(self.p, **(args | overrides))

    def test_exact_start_and_first_purchase(self):
        p = self.p
        r = self.run_case()
        expected = (p.tools[1].price-(p.start-p.tools[0].price))/p.income/p.tools[0].rate
        self.assertAlmostEqual(r["events"][1]["time_s"], expected)
        self.assertAlmostEqual(r["balance"], p.start + r["area_m2"]*p.income-r["spent"])

    def test_two_people_no_overlap_half_first_purchase_time(self):
        a, b = self.run_case(), self.run_case(players=2)
        self.assertAlmostEqual(a["events"][1]["time_s"], 2*b["events"][1]["time_s"])

    def test_no_income_beyond_hypothetical_goal(self):
        r = self.run_case(goal=.02)
        self.assertAlmostEqual(r["area_m2"], .02)
        self.assertEqual(len(r["events"]), 1)

    def test_fleet_transport_and_profile(self):
        self.assertEqual(len(self.p.tools), 14)
        self.assertEqual([x.rate for x in self.p.fleet[:2]], [0., 0.])
        self.assertEqual(len([x for x in self.p.tools if x.direct]), 10)

    def test_e288_report_no_vehicle_charge_columns_and_robot_power_terms(self):
        self.assertTrue(self.p.energy_free_players)
        self.assertEqual([r.operating_kw for r in self.p.robots],[4.,18.])
        r=report(self.p,seeds=1,goal=100.,duty=1.,jitter=0.,overlap=0.,planned=False,hours=1.)
        for f in r["profiles"]["fleet_scenarios"]:
            self.assertNotIn("scenario_area_per_charge_m2",f)
            self.assertNotIn("refill_cost",f)
            self.assertLessEqual(f["scenario_area_m2"],100.)
        raw=DEFAULT_PROFILE.read_bytes()
        import re
        legacy=parse_profile(re.sub(rb"(?m)^energy_free_players\s*=.*$",b"",raw))
        self.assertFalse(legacy.energy_free_players)
        self.assertTrue(all(f.refill_seconds>0 for f in legacy.fleet))

    def test_seed_determinism(self):
        kw = dict(seeds=5, goal=1000., duty=.6, jitter=.1, overlap=.1, planned=False, hours=1.)
        self.assertEqual(report(self.p, **kw), report(self.p, **kw))

if __name__ == "__main__":
    unittest.main()
