"""Authored E269 regressions; run only in the approved shared CPU batch."""
import unittest
import math
from forest_m2 import DEFAULT_PROFILE, PLANET_SIZES, forecast, parse_profile, report, size_goal
from progression import ProfileError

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

    def test_e289_sizes_change_nominal_area_not_metric_progression(self):
        raw=DEFAULT_PROFILE.read_bytes()
        profiles=[parse_profile(raw,key) for key in PLANET_SIZES]
        self.assertEqual([(p.planet_size.radius_m,p.planet_size.face_resolution) for p in profiles],
                         [(1000.,131072),(2000.,262144),(6250.,1048576)])
        self.assertEqual(profiles[1],self.p)
        self.assertAlmostEqual(profiles[0].nominal_area,4*math.pi*1000**2)
        self.assertAlmostEqual(profiles[2].nominal_area/profiles[1].nominal_area,9.765625)
        for p in profiles:
            self.assertEqual((p.start,p.income,p.tools,p.fleet,p.robots),
                             (self.p.start,self.p.income,self.p.tools,self.p.fleet,self.p.robots))
            self.assertTrue(p.energy_free_players)
            self.assertAlmostEqual(size_goal(p,goal_fraction=.25),p.nominal_area*.25)
            self.assertEqual(size_goal(p,goal_m2=100.),100.)
            self.assertLessEqual(2*p.planet_size.radius_m/p.planet_size.face_resolution,.020)
        # Identical local income path on each selected globe, paired seed.
        args=dict(seed=0,players=1,goal=1000.,strategy="next",duty=.6,jitter=.1,
                  overlap=0.,planned=False,max_hours=1.)
        self.assertEqual(forecast(profiles[0],**args),forecast(profiles[2],**args))

    def test_e289_rejects_bad_geometry_and_old_profile_nonmedium(self):
        raw=DEFAULT_PROFILE.read_bytes()
        bad=raw.replace(b"face_resolution = 1048576",b"face_resolution = 524288")
        self.assertNotEqual(bad,raw)
        # Even choosing medium validates the whole tracked table.
        self.assertRaises(ProfileError,parse_profile,bad,"medium")
        archived=raw.split(b"[waldplanet_sizes]")[0]
        self.assertIsNone(parse_profile(archived).planet_size)
        self.assertRaises(ProfileError,parse_profile,archived,"small")
        self.assertRaises(ProfileError,size_goal,self.p,goal_fraction=1.1)
        self.assertRaises(ProfileError,size_goal,self.p,goal_m2=10.,goal_fraction=.1)
        self.assertRaises(ProfileError,size_goal,self.p,goal_m2=self.p.nominal_area+1.)
        r=report(self.p,seeds=1,goal=.02,duty=1.,jitter=0.,overlap=0.,planned=False,hours=1.)
        self.assertEqual(r["selected_world"]["geometry"]["key"],"medium")
        for row in r["comparisons"]:
            self.assertEqual(row["goal_reached"],1)
            self.assertGreater(row["goal_reached_time_s"]["median"],0.)
            self.assertLessEqual(row["median_nominal_fraction"],.02/self.p.nominal_area)

    def test_seed_determinism(self):
        kw = dict(seeds=5, goal=1000., duty=.6, jitter=.1, overlap=.1, planned=False, hours=1.)
        self.assertEqual(report(self.p, **kw), report(self.p, **kw))

if __name__ == "__main__":
    unittest.main()
