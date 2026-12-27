"""Executable tests for E194's actual volumetric Python model."""
import copy
import json
import math
import sys
import unittest

sys.dont_write_bytecode=True
from volume import (FROZEN_E111_PROFILE, Field, IDS, Model, PROFILE_DIR, ProfileError, Settings,
                    compare, controlled, load_model, simulate)


class VolumeTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.model=load_model(FROZEN_E111_PROFILE)
        cls.evidence=json.loads((PROFILE_DIR/"baseline-e111.json").read_text(encoding="utf-8"))

    def test_no_area_currency_or_free_deeper_layers(self):
        m=self.model
        f=Field([(1.,[("schwarzeis",.25),("schnee",.5)])])
        self.assertEqual(f.heat(m,"atem",100.,0),(0.,0.))
        self.assertEqual(sum(f.direct.values()),0.)
        earned,used=f.heat(m,"plasma",m.materials["schwarzeis"].heat*.1,0)
        self.assertAlmostEqual(f.direct["schwarzeis"],.1)
        self.assertAlmostEqual(earned,10.)
        self.assertEqual(f.direct["schnee"],0.)
        self.assertAlmostEqual(used,1.4)
        g=Field([(1.,[("eis",.4)])])
        snow=Field([(1.,[("schnee",.4)])])
        g.heat(m,"atem",.1,0);snow.heat(m,"atem",.1,0)
        self.assertAlmostEqual(g.direct["eis"],.1*.55/2)
        self.assertAlmostEqual(snow.direct["schnee"],.1)
        self.assertNotEqual(g.direct_money,snow.direct_money)

    def test_capped_rare_rest_and_no_duplicate_bonus(self):
        m=self.model
        d=copy.deepcopy(m.data);d["eisschichten"]["rest_bezahlen"]=False
        unpaid=Model(d,"test-no-rest")
        area=4*math.pi/12  # controlled small-sphere regular mean field area
        fields=[Field([(area,[("gletschereis",3.),("alien_eis",.04)])]) for _ in range(2)]
        results=[]
        for f,p in zip(fields,(m,unpaid)):
            money,_=f.heat(p,"flamme",10_000.,0)
            self.assertTrue(f.done)
            self.assertAlmostEqual(sum(f.direct.values())/f.initial,p.threshold)
            self.assertLessEqual(sum(f.rest.values())/f.initial,1-p.threshold+1e-10)
            self.assertAlmostEqual(f.rest["alien_eis"],area*.04)
            self.assertEqual(f.bonus,p.base_bonus)
            self.assertEqual(f.heat(p,"flamme",10_000.,1),(0.,0.))
            results.append((money,f))
        self.assertEqual(results[0][1].direct,results[1][1].direct)
        self.assertEqual(results[0][1].rest,results[1][1].rest)
        self.assertGreater(results[0][1].auto_money,0)
        self.assertEqual(results[1][1].auto_money,0)
        self.assertAlmostEqual(results[0][0]-results[1][0],results[0][1].auto_money)
        self.assertLessEqual(results[0][1].auto_money,sum(results[0][1].rest.values())*m.rest_cap+1e-8)
        f=Field([(1.,[("schnee",.01)])]);f.heat(m,"atem",2.,1)
        self.assertAlmostEqual(f.bonus,m.base_bonus+m.bonus_step)

    def test_e111_pulse_fit_and_heldout_duo(self):
        m=self.model
        result=compare(m,self.evidence,duration=15.)
        refs=result["comparisons"]
        fitted=[r for r in refs if r["variant"]=="fit-capture"]
        self.assertEqual(len(fitted),12)
        for row in fitted:
            self.assertLess(abs(row["delta_s"]),1/30)
            self.assertLess(abs(row["predicted_income"]-row["measured_income"]),.01)
        self.assertFalse(result["native_duo_available"])
        self.assertAlmostEqual(result["rare_rest_control"]["alien_auto_m3_delta"],0.,delta=1e-8)
        self.assertIsNone(result["rare_rest_control"]["time_comparison"])
        self.assertEqual([x["role"] for x in refs if x["route"].startswith("native-")],["fit-only"]*4)
        self.assertEqual(controlled(m,1,{} )[0]["pulse_count"],30)

    def test_supply_cost_time_and_conservation(self):
        for available in (False,True):
            cfg=Settings(strategy="supply",seconds=5000.,supply_available=available)
            r=simulate(self.model,cfg)
            q=r["supply"]
            self.assertEqual(q["vehicle"],"unimog")
            self.assertEqual(q["station"],available)
            self.assertAlmostEqual(120+q["station_delivery_l"]-q["gas_used_l"],q["tank_l"],delta=1e-5)
            if available:
                self.assertGreater(q["station_delivery_l"],0.)
                self.assertGreater(r["refuel_trip_s_elapsed"],0.)
                # At least the actual flow time was spent stationary, plus trips.
                self.assertGreaterEqual(r["refuel_trip_s_elapsed"],q["station_delivery_l"]/2.)
                self.assertIn("gasanschluss+pipeline",r["milestones_s"])
            else:
                self.assertEqual(q["station_delivery_l"],0.)
                self.assertAlmostEqual(q["gas_used_l"],120.)
                self.assertEqual(r["refuel_trip_s_elapsed"],0.)
            self.assertLessEqual(r["idle_s"],r["elapsed_s"]+1e-8)
            self.assertAlmostEqual(self.model.start_money+r["income"]["total"]-r["spent"],r["cash"],delta=1e-5)

    def test_seed_and_profile_copy_isolation(self):
        data_before=copy.deepcopy(self.model.data)
        copy_model=self.model.compare_copy("eis",1.25)
        self.assertEqual(self.model.materials["eis"].tariff,25.)
        self.assertEqual(copy_model.materials["eis"].tariff,31.25)
        c=Settings(seconds=800.,players=2,seed=43)
        a=simulate(self.model,c);b=simulate(self.model,c)
        self.assertEqual(a,b)
        self.assertNotEqual(a["volume"]["initial_m3"],simulate(self.model,Settings(seconds=800.,seed=44,players=2))["volume"]["initial_m3"])
        self.assertEqual(data_before,self.model.data)
        for result in (a,simulate(copy_model,c)):
            self.assertLessEqual(result["volume"]["maximum_completed_field_rest_fraction"],1-self.model.threshold+1e-8)
        with self.assertRaises(ProfileError):self.model.compare_copy("eis",float("inf"))
        with self.assertRaises(ProfileError):simulate(self.model,Settings(seconds=float("nan")))
        with self.assertRaises(ProfileError):Field([(-1.,[("eis",1.)])])

    def test_wrong_profile_fails_reference_binding(self):
        altered=self.model.compare_copy("eis",1.25)
        with self.assertRaises(ProfileError):compare(altered,self.evidence,duration=1.)
        wrong=dict(self.evidence);wrong["native_lf_sha256"]="bad"
        with self.assertRaises(ProfileError):compare(self.model,wrong,duration=1.)


if __name__=="__main__":
    unittest.main()
