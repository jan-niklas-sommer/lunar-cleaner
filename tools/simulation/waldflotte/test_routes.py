"""Run from the repository with python -B -m unittest tools.simulation.waldflotte.test_routes."""
from contextlib import redirect_stdout
from io import StringIO
import tomllib
import unittest
from types import SimpleNamespace

from ..progression import DATEI
from . import bericht_waldflotte, rate, route, split_rate, validate


class Routes(unittest.TestCase):
    def setUp(self):
        with DATEI.open("rb") as source:
            self.data = tomllib.load(source)
            fleet = validate(self.data)
        self.car, self.plane, self.truck = fleet["tiers"][:3]
        self.pulse = fleet["pulse_s"]
        self.ufo, self.hover = reversed(fleet["tiers"][-2:])
        self.args = SimpleNamespace(anfahrt_m=0, einsatz_s=3 * self.pulse, rest_m2=None,
                                    altanteil=0, ueberlappung=1)

    def test_transport_ignores_stale_heat_values_even_when_active(self):
        for tier in (self.car, self.plane):
            original = tier.copy()
            tier.update(heat_kw=1, width_m=1, work_speed_m_s=1)
            for duty in (0, 0.5, 1):
                trip = route([tier], self.pulse, duty, self.args)
                self.assertEqual(trip.area, 0)
                self.assertAlmostEqual(trip.energy, self.args.einsatz_s * tier["drive_kw"] / 3600)
            self.assertEqual(rate(tier), 0)
            with self.assertRaisesRegex(ValueError, tier["id"] + ".work_speed_m_s"):
                validate(self.data)
            tier.update(original)

    def test_cessna_keeps_flight_reference_without_work_speed(self):
        fleet = self.data["waldflotte"]
        self.assertEqual(self.plane["work_speed_m_s"], 0)
        self.assertGreater(self.plane["work_altitude_m"], fleet["clearance_m"])
        self.assertGreater(self.plane["climb_m_s"], 0)
        fleet["min_flight_speed_m_s"] = self.plane["travel_speed_m_s"] + 1
        with self.assertRaisesRegex(ValueError, "min_flight_speed_m_s"):
            validate(self.data)

    def test_transport_rows_show_only_drive_and_flight(self):
        output = StringIO()
        self.args.manuell_anteil = 0.8
        with redirect_stdout(output):
            bericht_waldflotte(self.data, self.args)
        rows = [line.split()[:3] for line in output.getvalue().splitlines()
                if line.startswith(("g_klasse ", "cessna "))]
        self.assertEqual(rows, [["g_klasse", "Fahrt", "Solo"], ["cessna", "Flug", "Solo"]])

    def test_front_fan_changes_the_spread_without_adding_power(self):
        for tier in (self.truck, self.hover):
            self.assertGreater(tier["front_fan_m"], tier["front_width_m"])
            front, head = split_rate(tier)
            self.assertAlmostEqual(front + head, tier["width_m"] * tier["work_speed_m_s"])
            self.assertAlmostEqual(front, rate(tier) * tier["front_share"])
            before = route([tier], self.pulse, 1, self.args)
            tier["front_fan_m"] = tier["width_m"]
            validate(self.data)
            self.assertEqual(route([tier], self.pulse, 1, self.args), before)
            tier["front_fan_m"] = tier["front_width_m"]
            with self.assertRaisesRegex(ValueError, "front_fan_m"):
                validate(self.data)
            tier["front_fan_m"] = tier["width_m"]

    def test_tracking_limits_and_profile_scope(self):
        fleet = self.data["waldflotte"]
        for table, field, invalid in (
            (fleet, "auto_slew_rad_s", 0), (fleet, "auto_scan_s", float("inf")),
            (fleet, "auto_smooth_s", 0), (fleet, "auto_dwell_s", -1),
            (fleet, "auto_spray_deg", 90), (fleet, "auto_spray_deg", 0),
            (fleet, "manual_mouse_rad_px", -1), (self.plane, "aux_yaw_limit_deg", 1),
            (self.plane, "aux_rise_limit_deg", 1), (self.plane, "front_fan_m", 1),
            (self.truck, "aux_yaw_limit_deg", 181), (self.hover, "aux_rise_limit_deg", 90),
            (self.truck, "aux_clearance_deg", [[0, 30], [0, 15], [180, 15]]),
            (self.hover, "aux_clearance_deg", []), (self.truck, "aim_m", 61),
            (self.ufo, "front_fan_m", 1),
        ):
            with self.subTest(field=field, tier=table.get("id")):
                valid = table[field]
                table[field] = invalid
                with self.assertRaisesRegex(ValueError, field):
                    validate(self.data)
                table[field] = valid
        for tier in (self.truck, self.hover):
            self.assertEqual(tier["aux_yaw_limit_deg"], 180)
            self.assertGreater(tier["aux_rise_limit_deg"], 0)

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

    def test_e288_all_five_classes_ignore_tank_capacity_and_tariff(self):
        self.assertIs(self.data["waldflotte"].get("energy_free_players"),True)
        self.args.anfahrt_m=20000.
        self.args.einsatz_s=1200.
        for tier in (self.car,self.plane,self.truck,self.hover,self.ufo):
            with self.subTest(tier=tier["id"]):
                result=route([tier],self.pulse,1.,self.args,energy_free_players=True)
                self.assertEqual(result.active_s,self.args.einsatz_s)
                self.assertEqual((result.energy,result.cost,result.charge_s),(0.,0.,0.))
                self.assertAlmostEqual(result.area,rate(tier)*self.args.einsatz_s)
                if rate(tier):
                    self.args.rest_m2=rate(tier)*self.pulse/2
                    capped=route([tier],self.pulse,1.,self.args,energy_free_players=True)
                    self.assertAlmostEqual(capped.area,self.args.rest_m2)
                    self.args.rest_m2=None
        # Explicit historical route default is not silently rewritten.
        with self.assertRaises(ValueError):
            route([self.car],self.pulse,1.,self.args)
        self.data["waldflotte"]["energy_free_players"]="true"
        with self.assertRaisesRegex(ValueError,"energy_free_players"):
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
