"""E269 career source regressions; only run in grouped Core CPU QA."""
import unittest
from dataclasses import replace
import math
from forest_industry_career import IndustryScenario, RobotWork, Storage, positive_solar_seconds, plan_robot_power
from forest_career import (DEFAULT_PROFILE, MODES, E, G, P, Scenario, capability,
                           effective_fleet, load_terms, prerequisites, run, report, render_html, validate_receipts,
                           State, R, current_hands, current_candidates, report_world_sizes)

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
        self.assertEqual(effective_fleet(raw,1.28,energy_free_players=True),raw)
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

    def test_e289_paired_nominal_fraction_and_absolute_area_forecast(self):
        sizes=("small","medium","large")
        terms=tuple(load_terms(DEFAULT_PROFILE,("standard",),planet_size=k) for k in sizes)
        scenario=Scenario(goal=.02,hours=.01,duty=1.,jitter=0.,overlap=0.,old_share=0.)
        r=report_world_sizes(terms,scenario,("normal_station",),1)
        self.assertEqual(r["schema"],"forest-career-size-comparison/1")
        self.assertEqual([x["planet_size"] for x in r["world_sizes"]],list(sizes))
        rows=[x for x in r["comparisons"] if x["players"]==1 and x["strategy"]=="tools"]
        self.assertEqual([x["goal_m2"] for x in rows],[scenario.goal]*3)
        self.assertEqual(len({x["median_time_s"] for x in rows}),1)
        self.assertTrue(all(not x["native_role_matches_source_contract"] for x in rows))
        f=report_world_sizes(terms,scenario,("normal_station",),1,goal_fraction=1e-10)
        rows=[x for x in f["comparisons"] if x["players"]==1 and x["strategy"]=="tools"]
        self.assertEqual([x["goal_reached"] for x in rows],[1,1,1])
        self.assertAlmostEqual(rows[2]["goal_m2"]/rows[1]["goal_m2"],9.765625)
        self.assertAlmostEqual(rows[2]["goal_reached_time_s"]["median"]/rows[1]["goal_reached_time_s"]["median"],9.765625)
        self.assertIn("planet_size",render_html(f))
        self.assertRaises(ValueError,validate_receipts,{"schema":"forest-career-receipts/1","samples":[{}]},f)

class CurrentCareerTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.terms=load_terms(DEFAULT_PROFILE,("balancing","standard"),current=True)
        cls.actual,cls.standalone=cls.terms.campaigns
        cls.cfg=cls.terms.industry

    def test_e289_robot_power_terms_and_bound_identical_for_all_sizes(self):
        terms=tuple(load_terms(DEFAULT_PROFILE,("balancing",),current=True,planet_size=k)
                    for k in ("small","medium","large"))
        self.assertTrue(all(t.industry==terms[0].industry and t.forest.energy_free_players for t in terms))
        scenario=Scenario(goal=.02,hours=.01,duty=1.,jitter=0.,overlap=0.,old_share=0.)
        r=report_world_sizes(terms,scenario,("combined_station_v7",),1)
        self.assertIn("robot_power_event_budget",r["current_conditional_profiles"])
        for row in r["comparisons"]:
            if row["runs"]:
                self.assertEqual(row["median_charging_spent"],0.)
                self.assertEqual(row["representative_seed0"]["current"]["player_vehicle_energy_kwh"],0.)
                self.assertGreaterEqual(row["current"]["median_robot_energy_kwh"],0.)
                self.assertEqual(row["goal_m2"],scenario.goal)

    def test_selected_profile_role_and_rank_gates(self):
        solo=MODES["combined_station_v7"]; host=MODES["compact_host_fleet_v15"]
        self.assertIsNone(capability(solo,self.actual,Scenario(),1)["blocked_mode"])
        self.assertIsNotNone(capability(solo,self.actual,Scenario(),2)["blocked_mode"])
        self.assertIsNotNone(capability(solo,self.standalone,Scenario(),1)["blocked_mode"])
        self.assertIsNotNone(capability(host,self.actual,Scenario(configured=False),2)["blocked_mode"])
        g=capability(host,self.actual,Scenario(),2)
        ranks={(r["track"],r["level"]) for r in g["ranks"] if r["structurally_reachable"]}
        self.assertIn((G,1),ranks);self.assertIn((P,2),ranks);self.assertNotIn((P,3),ranks)
        self.assertNotIn((E,1),ranks);self.assertNotIn((R,1),ranks)
        self.assertFalse(g["paid_topology_allowed"]);self.assertFalse(g["storage_charge_modelled"])
        self.assertTrue(capability(host,self.actual,Scenario(),1)["paid_topology_allowed"])

    def test_independent_guest_current_equipment_and_connected_topology(self):
        mode=MODES["compact_host_v15"]
        state=State(tools=tuple(t.key for t in self.terms.forest.tools))
        host,guest=current_hands(self.terms,self.actual,state,mode,Scenario(),2)
        self.assertEqual(guest[0],"atem");self.assertGreater(host[1],guest[1])
        v9=Scenario(current=IndustryScenario(guest_equipment="v9",assume_gas_site=True))
        _,direct=current_hands(self.terms,self.actual,state,mode,v9,2)
        self.assertTrue(next(t.direct for t in self.terms.forest.tools if t.key==direct[0]))
        _,all14=current_hands(self.terms,self.actual,state,mode,replace(v9,current=replace(v9.current,guest_equipment="v10")),2)
        self.assertEqual(all14,host)
        rows=current_candidates(self.terms,self.actual,mode,State(),v9,2,Storage(),False,False,{},False)
        self.assertFalse(any(x.kind in ("supply","robot","station","fleet","transport") for x in rows))
        rows=current_candidates(self.terms,self.actual,mode,State(),v9,1,Storage(),False,False,{},False)
        self.assertTrue(any(x.key=="gasanschluss" for x in rows));self.assertFalse(any(x.kind=="robot" for x in rows))

    def test_actual_solar_and_finite_robot_accounting(self):
        day=(720.,0.,0.)
        self.assertAlmostEqual(positive_solar_seconds(day,0.,0.,0.,720.),720/math.pi)
        self.assertAlmostEqual(positive_solar_seconds(day,0.,0.,0.,180.),0.)
        self.assertAlmostEqual(positive_solar_seconds(day,90.,0.,0.,720.),0.)
        s=IndustryScenario(robot_jobs_per_kind=1,robot_permit=1.,robot_fresh=.5)
        r=RobotWork.start(self.cfg.robots[0],s)
        self.assertEqual(r.time_to_boundary(s,1.25),r.time_to_boundary(s,1.)/1.25)
        self.assertEqual(r.advance(s,1.25,r.time_to_boundary(s,1.25)),0.)
        self.assertEqual(r.time_to_boundary(s,1.28),r.time_to_boundary(s,1.))
        m2=r.advance(s,1.,r.time_to_boundary(s,1.))
        self.assertAlmostEqual(m2,16*r.terms.width**2*s.robot_fresh)
        self.assertEqual(r.phase,"finished");self.assertEqual(r.advance(s,1.,1000.),0.)
        storage=Storage(owned=True,panel=True)
        self.assertEqual(storage.deliver(100.),0.)
        storage.advance(self.cfg,s,day,0.,720.*10000.)
        self.assertAlmostEqual(storage.stock,self.cfg.storage_kwh)
        self.assertGreater(storage.overflow,0.)
        self.assertEqual(storage.deliver(self.cfg.storage_kwh*2),self.cfg.storage_kwh)
        self.assertAlmostEqual(storage.incoming,storage.delivered+storage.stock)

    def test_e288_only_funded_robot_operating_seconds_and_daylight(self):
        s=IndustryScenario(robot_jobs_per_kind=1,robot_permit=1.,robot_fresh=.5)
        self.assertTrue(self.cfg.energy_free_players)
        self.assertEqual([x.operating_kw for x in self.cfg.robots],[4.,18.])
        jobs={x.key:RobotWork.start(x,s) for x in self.cfg.robots}
        empty=Storage(owned=True,panel=True)
        plan=plan_robot_power(self.cfg,s,empty,jobs)
        self.assertEqual(list(plan.fractions.values()),[0.,0.])
        self.assertEqual(plan.granted_kw,0.)
        self.assertEqual(sum(r.advance(s,1.,10.*plan.fractions[k]) for k,r in jobs.items()),0.)
        day=(720.,0.,0.)
        empty.advance(self.cfg,s,day,0.,180.)
        self.assertAlmostEqual(empty.stock,0.)
        self.assertGreater(empty.no_stock_window_s(self.cfg,s,day,0.),0.)
        empty.advance(self.cfg,s,day,180.,360.)
        self.assertGreater(empty.stock,0.)
        limited=replace(self.cfg,source_kw=10.)
        plan=plan_robot_power(limited,s,empty,jobs)
        self.assertEqual(plan.granted_kw,10.)
        self.assertEqual(list(plan.fractions.values()),[1.,6./18.])
        requested=plan.granted_kw/3600.
        self.assertAlmostEqual(empty.deliver(requested),requested)
        self.assertAlmostEqual(empty.incoming,empty.stock+empty.delivered)
        self.assertAlmostEqual(jobs["kleiner_roboter"].remaining,s.robot_approach_m)
        jobs["kleiner_roboter"].advance(s,1.,plan.fractions["kleiner_roboter"])
        self.assertLess(jobs["kleiner_roboter"].remaining,s.robot_approach_m)
        polar=replace(s,solar_lat_deg=-90.)
        self.assertTrue(math.isinf(Storage(owned=True,panel=True).no_stock_window_s(self.cfg,polar,(720.,23.,0.),0.)))

    def test_current_reproducibility_and_shared_cash_no_fake_observation(self):
        mode=MODES["combined_station_v7"]
        s=Scenario(goal=10000.,hours=6.,duty=1.,jitter=0.,old_share=0.)
        r=run(self.terms,self.actual,mode,s,3,1,"industry")
        self.assertEqual(r,run(self.terms,self.actual,mode,s,3,1,"industry"))
        self.assertTrue(r["current"]["jetpack_owned"])
        self.assertEqual(r["charging_spent"],0.)
        self.assertEqual(r["current"]["player_vehicle_energy_kwh"],0.)
        self.assertNotIn("fleet_battery_kwh",r["current"])
        self.assertAlmostEqual(r["energy_kwh"],r["current"]["robot_energy_kwh"])
        if r["current"]["robot_new_area_m2"]>0.:
            self.assertGreater(r["current"]["robot_energy_kwh"],0.)
        bound=sum(16*x.width*x.width*s.current.robot_fresh*s.current.robot_jobs_per_kind for x in self.cfg.robots)
        self.assertLessEqual(r["current"]["robot_new_area_m2"],bound+1e-8)
        self.assertAlmostEqual(r["balance"],self.terms.forest.start+r["area_m2"]*self.terms.forest.income-r["purchase_spent"]-r["charging_spent"],places=5)
        self.assertAlmostEqual(r["current"]["storage"]["delivered"],r["current"]["solar_delivered_kwh"])
        rep=report(self.terms,replace(s,goal=100.),("combined_station_v7","compact_host_v15"),1)
        self.assertEqual(rep["receipt_samples"],[]);self.assertIn("current_conditional_profiles",rep)
        self.assertTrue(all("capacity_kwh" not in row for row in rep["fleet_terms"]))
        self.assertIn("KEINE native Abnahme",render_html(rep))
        sample={"schema":"forest-career-receipts/1","samples":[{"balance_sha256":self.terms.forest.digest,
            "campaign_sha256":self.actual.digest,"mode":"compact_host_v15","players":2,"commit":"1234567"}]}
        self.assertRaises(ValueError,validate_receipts,sample,rep)

if __name__=="__main__":unittest.main()
