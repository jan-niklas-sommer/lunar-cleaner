"""Run from the repository with python -B -m unittest tools.simulation.waldflotte.test_routes."""
import tomllib
import unittest
from types import SimpleNamespace

from ..progression import DATEI
from . import rate, route, validate


class Routes(unittest.TestCase):
    def setUp(self):
        with DATEI.open("rb") as source:
            self.data = tomllib.load(source)
            fleet = validate(self.data)
        self.car = fleet["tiers"][0]
        self.pulse = fleet["pulse_s"]
        self.ufo, self.hover = reversed(fleet["tiers"][-2:])
        self.args = SimpleNamespace(anfahrt_m=0, einsatz_s=3 * self.pulse, rest_m2=None,
                                    altanteil=0, ueberlappung=1)

    def test_g_class_never_works(self):
        for duty in (0, 0.5, 1):
            trip = route([self.car], self.pulse, duty, self.args)
            self.assertEqual(trip.area, 0)
            self.assertAlmostEqual(trip.energy, self.args.einsatz_s * self.car["drive_kw"] / 3600)
        self.car.update(heat_kw=1, width_m=1, work_speed_m_s=1)
        self.assertEqual(rate(self.car), 0)
        with self.assertRaisesRegex(ValueError, "g_klasse.work_speed_m_s"):
            validate(self.data)

    def test_fixed_front_only_on_boat_and_truck(self):
        for tier in self.data["waldflotte"]["tiers"]:
            self.assertEqual(tier["front_lead_m"] > 0, tier["id"] in ("hovercraft", "unimog"))
        self.data["waldflotte"]["tiers"][0]["front_lead_m"] = 1
        with self.assertRaisesRegex(ValueError, "g_klasse.front_lead_m"):
            validate(self.data)

    def test_swivel_stops(self):
        car = self.data["waldflotte"]["tiers"][2]
        car["aux_pitch_limit_deg"] = 0
        with self.assertRaisesRegex(ValueError, "unimog.aux_pitch_limit_deg"):
            validate(self.data)

    def test_overlap_costs_both_drivers(self):
        solo = route([self.ufo], self.pulse, 1, self.args)
        pair = route([self.ufo, self.hover], self.pulse, 1, self.args)
        self.assertAlmostEqual(solo.area, self.args.einsatz_s * rate(self.ufo))
        self.assertAlmostEqual(solo.area, pair.area)
        self.assertGreater(pair.cost, solo.cost)

    def test_finite_supply_and_finish(self):
        capacity = self.ufo["capacity_kwh"]
        self.args.einsatz_s = 2 * capacity * 3600 / (self.ufo["drive_kw"] + self.ufo["heat_kw"])
        work = route([self.ufo], self.pulse, 1, self.args)
        self.assertLessEqual(work.energy, capacity + 1e-10)
        self.assertLess(work.active_s, self.args.einsatz_s)
        self.args.rest_m2 = rate(self.ufo) * self.pulse / 2
        self.assertAlmostEqual(route([self.ufo], self.pulse, 1, self.args).area, self.args.rest_m2)
        transport = route([self.ufo], self.pulse, 0, self.args)
        self.assertEqual(transport.area, 0)
        self.assertGreater(transport.energy, 0)
        self.args.altanteil = 1
        self.assertEqual(route([self.ufo], self.pulse, 1, self.args).area, 0)
