"""Run: python -B -m unittest discover -s tools/simulation -p test_progression.py"""
from dataclasses import replace
import unittest
import tomllib

from progression import Assumptions, DATEI, Product, ProfileError, _purchase_net, load_profile, parse_profile, simulate


def ideal(**overrides):
    defaults = dict(variation=0., activity=1., hand_overlap=0., duo_overlap=0.,
                    robot_activity=1., robot_overlap=0., start_walk_m=0., setup_s=0.,
                    field_travel_m=0., purchase_delay_s=0., robot_assignment_s=0.,
                    robot_limit_per_kind=0)
    return Assumptions(**(defaults | overrides))


class ProgressionTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.profile = load_profile()

    def check_ledger(self, r):
        self.assertAlmostEqual(r["start_budget"] + r["income"]["total"] - r["spent"],
                               r["cash"], delta=1e-5 + abs(r["cash"])*1e-10)
        self.assertGreaterEqual(r["cash"], 0)
        self.assertAlmostEqual(r["human_m2"] + r["robot_m2"], r["direct_m2"], delta=1e-5)
        self.assertAlmostEqual(sum(r["time_s"].values()), r["elapsed_s"], delta=1e-6)
        self.assertLessEqual(r["completed_hexes"], r["field_count"])
        self.assertTrue(all(b >= a for a,b in zip([e["time_s"] for e in r["events"]], [e["time_s"] for e in r["events"]][1:])))

    def test_solo_exact_purchase_at_horizon(self):
        r = simulate(self.profile, ideal(target="feuerstock", duration_s=30.))
        self.assertEqual(r["end_reason"], "target_reached")
        self.assertAlmostEqual(r["buy_time_s"]["feuerstock"], 30.)
        self.assertAlmostEqual(r["direct_m2"], .3)
        self.assertAlmostEqual(r["spent"], .31)
        self.assertAlmostEqual(r["cash"], 0.)
        self.check_ledger(r)

    def test_duo_budget_once_and_overlap(self):
        for overlap, time in ((0, 15.), (0.5, 20.), (1., 30.)):
            r = simulate(self.profile, ideal(players=2, target="feuerstock", duo_overlap=overlap))
            self.assertAlmostEqual(r["elapsed_s"], time)
            self.assertAlmostEqual(r["spent"], .31)
            self.check_ledger(r)

    def test_travel_activity_and_shop_cost(self):
        r = simulate(self.profile, ideal(start_walk_m=20., setup_s=1., activity=.5,
                                        hand_overlap=.2, purchase_delay_s=.4, target="feuerstock"))
        # 20/4 + 1 + .3/(.01 * .5 * .8) + .4 = 81.4s
        self.assertAlmostEqual(r["elapsed_s"], 81.4)
        self.assertAlmostEqual(r["time_s"]["start"], 6)
        self.assertAlmostEqual(r["time_s"]["shopping"], .4)
        self.check_ledger(r)

    def test_hex_bonus_residual_paid_and_once(self):
        # Three 1m² hexes, 0.5 m² direct each; no competing products affordable.
        tools = tuple(replace(p, price=1e8) if p.key != "atem" else p for p in self.profile.tools)
        for auto_paid in (True, False):
            p = replace(self.profile, field_count=3, field_area=1., direct_per_field=.5,
                        base_bonus=4., bonus_step=2., pay_rest=auto_paid, tools=tools)
            r = simulate(p, ideal(duration_s=120., field_travel_m=4.))
            # 2 completed: 100s work + two 1s walks; 18s fresh. Direct 1.18m².
            self.assertEqual(r["completed_hexes"], 2)
            self.assertAlmostEqual(r["auto_m2"], 1.)
            self.assertAlmostEqual(r["direct_m2"], 1.18)
            self.assertAlmostEqual(r["income"]["hex_bonus"], 10.)
            self.assertAlmostEqual(r["cash"], 12.18 if auto_paid else 11.18)
            self.check_ledger(r)
            end = simulate(p, ideal(duration_s=1000.))
            self.assertEqual(end["end_reason"], "planet_completed")
            self.assertEqual(end["completed_hexes"], 3)
            self.assertAlmostEqual(end["direct_m2"]+end["auto_m2"], 3.)
            self.assertAlmostEqual(end["income"]["hex_bonus"], 18.)

    def test_stalled_without_income_and_zero_overlap_work(self):
        for override in (dict(activity=0), dict(hand_overlap=1)):
            r = simulate(self.profile, ideal(**override))
            self.assertEqual(r["end_reason"], "stalled_no_productive_rate")
            self.assertEqual(r["income"]["total"], 0)
            self.assertEqual(r["end_goal"], None)  # all productive options disabled
            self.check_ledger(r)

    def test_shop_unfinished_and_travel_unfinished(self):
        r = simulate(self.profile, ideal(duration_s=30.2, purchase_delay_s=.35))
        self.assertNotIn("feuerstock", r["buy_time_s"])
        self.assertAlmostEqual(r["cash"], .3)
        self.assertEqual(r["end_reason"], "horizon")
        p = replace(self.profile, start_money=100_000.)
        r = simulate(p, ideal(duration_s=1., start_walk_m=20., robot_limit_per_kind=1, strategy="automation"))
        self.assertEqual(r["purchase_counts"]["kleiner_roboter"], 0)
        self.assertEqual(r["cash"], 99_999.99)
        self.assertEqual(r["time_s"]["start"], 1)

    def test_bot_assignment_downtime_and_path_prereq(self):
        # A player with zero time to thaw may still buy/place a robot if the
        # shared budget supports it, after reaching open ice and assigning.
        p = replace(self.profile, start_money=1500.01, field_count=2, field_area=3.,
                    direct_per_field=2., base_bonus=0., bonus_step=0.)
        cfg = ideal(activity=0., robot_limit_per_kind=1, strategy="automation",
                    duration_s=20., start_walk_m=4., field_travel_m=4.,
                    purchase_delay_s=.5, robot_assignment_s=2.)
        r = simulate(p, cfg)
        self.assertEqual(r["buy_time_s"]["kleiner_roboter"], 1.5)
        self.assertEqual(r["completed_hexes"], 2)
        self.assertAlmostEqual(r["robot_m2"], 4.)
        self.assertAlmostEqual(r["human_m2"], 0.)
        self.assertAlmostEqual(r["time_s"]["assignment"], 4.)
        self.assertAlmostEqual(r["time_s"]["travel"], 1.)
        self.assertAlmostEqual(r["elapsed_s"], 8.5)
        self.assertEqual(r["end_reason"], "planet_completed")
        self.check_ledger(r)

    def test_choices_reproducibility_and_truthful_scope(self):
        for players in (1, 2):
            for strategy in ("instant", "save", "automation"):
                cfg = Assumptions(players=players, strategy=strategy, seed=35)
                r = simulate(self.profile, cfg)
                self.assertEqual(r, simulate(self.profile, cfg))
                concise = simulate(self.profile, cfg, include_events=False)
                self.assertEqual(r["purchases"], concise["purchases"])
                self.assertEqual(r["cash"], concise["cash"])
                self.check_ledger(r)
                self.assertIn("vehicle:unimog", r["not_modelled"])
                self.assertNotIn("vehicle:unimog", r["never_affordable"])
                other = simulate(self.profile, replace(cfg, seed=36))
                self.assertNotEqual(r["effective"], other["effective"])
        a = simulate(self.profile, Assumptions(strategy="automation"))
        b = simulate(self.profile, Assumptions(strategy="instant"))
        self.assertLess(a["buy_time_s"]["kleiner_roboter"], b["buy_time_s"]["kleiner_roboter"])

    def counterfactual_profile(self, human_rate, bot_price, cash):
        # One unbroken field: no bonuses or travel. money_per_m2=2 checks
        # that the planner values both human and robot output in money, not area.
        return replace(self.profile, field_count=1, field_area=1e6, direct_per_field=1e6,
                       money_per_m2=2., start_money=1. + cash, base_bonus=0., bonus_step=0.,
                       tools=(Product("atem", 1., human_rate, "tool"),),
                       robots=(Product("bot", bot_price, 5., "robot"),))

    def test_net_purchase_matches_counterfactual_run_cash(self):
        # Compare actual account balances in paired buy / no-buy event runs.
        # (window, cash, price, shopping, assignment, expected net)
        cases = [(10, 20, 20, 1, 1, -140),   # old marginal-only answer: +60
                 (10, 20, 20, 0, 0, 80),     # identical to marginal gain less price
                 (10, 20, 320, 1, 1, -470),  # earns 300 during the wait in both runs
                 (2, 20, 20, 3, 0, -200),    # window ends mid-shopping; no charge
                 (2, 20, 20, 2, 1, -220),    # charged at exact shopping end
                 (2, 20, 20, 1, 8, -220),    # charged, but still assigning
                 (2, 20, 320, 1, 1, 0),      # never reaches the price
                 (2, 20, 220, 0, 0, -220)]   # free-duration shop at exact horizon
        for players in (1, 2):
            for duration, cash, price, shopping, assignment, expected in cases:
                with self.subTest(players=players, case=(duration, cash, price, shopping, assignment)):
                    profile = self.counterfactual_profile(50. / players, price, cash)
                    cfg = ideal(players=players, duration_s=duration, strategy="automation",
                                robot_limit_per_kind=1, purchase_delay_s=shopping,
                                robot_assignment_s=assignment)
                    buy = simulate(profile, cfg)
                    skip = simulate(profile, replace(cfg, robot_limit_per_kind=0))
                    wait = max(0., (price - cash) / 100.)
                    score = _purchase_net(baseline=100., gain=10., price=price, window=duration,
                                          wait=wait, shopping=shopping, assignment=assignment)
                    self.assertAlmostEqual(score, expected)
                    self.assertAlmostEqual(buy["cash"] - skip["cash"], score)
                    self.check_ledger(buy)
                    self.check_ledger(skip)
        self.assertEqual(_purchase_net(baseline=0., gain=10., price=20., window=10.,
                                       wait=float("inf"), shopping=1., assignment=1.), 0.)

    def test_save_uses_whole_team_rate_including_existing_robot(self):
        # A first robot lifts baseline revenue from 10/s to 100/s. From then on
        # a second robot's +10/s cannot repay a 2s all-team pause; buy the tool.
        profile = self.counterfactual_profile(5., 20., 100.)
        profile = replace(profile, tools=profile.tools + (Product("hand", 12., 6.5, "tool"),),
                          robots=(Product("first_bot", 0., 45., "robot"),) + profile.robots)
        def orders(strategy, assignment):
            r = simulate(profile, ideal(duration_s=12., strategy=strategy, robot_limit_per_kind=1,
                                        robot_assignment_s=assignment))
            return [p["key"] for p in r["purchases"]]
        self.assertEqual(orders("save", 2.)[:2], ["first_bot", "hand"])
        self.assertEqual(orders("save", 0.)[:2], ["first_bot", "bot"])
        # Explicit priorities of the other strategies are deliberately unchanged.
        self.assertEqual(orders("automation", 2.)[:2], ["first_bot", "bot"])
        self.assertEqual(orders("instant", 2.)[0], "hand")

    def test_disabled_robot_status_precedes_affordability(self):
        for cash in (0., 1000.):
            p = self.counterfactual_profile(50., 20., cash)
            for strategy in ("save", "instant", "automation"):
                r = simulate(p, ideal(duration_s=.01, strategy=strategy))
                self.assertEqual(r["candidate_status"]["bot"], "disabled_by_assumption")
                self.assertIn("bot", r["never_selected"])
                self.assertNotIn("bot", r["never_affordable"])
        enabled = simulate(self.counterfactual_profile(50., 20., 0.),
                           ideal(duration_s=.01, robot_limit_per_kind=1))
        self.assertEqual(enabled["candidate_status"]["bot"], "not_affordable")
        self.assertIn("bot", enabled["never_affordable"])

    def test_invalid_profiles_report_path(self):
        cases = [
            (lambda d: d["wirtschaft"].update(startgeld=.001), "wirtschaft.startgeld"),
            (lambda d: d["wirtschaft"].update(restflaeche_bezahlen="nein"), "wirtschaft.restflaeche_bezahlen"),
            (lambda d: d["welt"].update(radius_m=-2), "welt.radius_m"),
            (lambda d: d["welt"].update(hex_ziel_m2=1), "welt.hex_ziel_m2"),
            (lambda d: d["werkzeuge"]["atem"].update(m2_pro_s=float("nan")), "werkzeuge.atem.m2_pro_s"),
            (lambda d: d["werkzeuge"]["lavawerfer"].update(projektil="missing"), "werkzeuge.lavawerfer.projektil"),
            (lambda d: d["automatisierung"]["kleiner_roboter"].update(tempo_m_pro_s=0), "automatisierung.kleiner_roboter.tempo_m_pro_s"),
        ]
        for change, path in cases:
            d = tomllib.loads(DATEI.read_text(encoding="utf-8"))
            change(d)
            with self.subTest(path=path), self.assertRaisesRegex(ProfileError, path):
                parse_profile(d)
        with self.assertRaisesRegex(ProfileError, "unbekanntes Format"):
            parse_profile({"profile": {}})
        with self.assertRaisesRegex(ProfileError, "unbekanntes Dateiformat"):
            load_profile("save.eis")
        with self.assertRaisesRegex(ValueError, "target"):
            simulate(self.profile, Assumptions(target="unimog"))
        with self.assertRaisesRegex(ValueError, "activity"):
            simulate(self.profile, Assumptions(activity=1.01))


if __name__ == "__main__":
    unittest.main()
