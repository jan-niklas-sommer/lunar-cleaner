"""E269/E275 conditional ForestSurfaceV1 career comparator, NOT game execution.
Actual tracked balance/research terms and source gates; continuous cash-flow
forecast plus existing E275 discrete route estimates. Native acceptance separate.
"""
from __future__ import annotations
import argparse
from dataclasses import asdict, dataclass, replace
import hashlib
import json
import math
from pathlib import Path
import random
import re
import statistics
import sys
import tomllib
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
# Existing forest_m2 uses standalone imports, E275 uses package-relative ones.
for directory in (HERE,ROOT):
    if str(directory) not in sys.path:sys.path.insert(0,str(directory))
from forest_m2 import DEFAULT_PROFILE, Profile, parse_profile as parse_forest
from progression import ProfileError, number, table
from tools.simulation.waldflotte import validate as validate_fleet, route, can_heat

TRACKS = ("thermodynamik", "geologie", "maschinenbau", "robotik", "plasmatechnologie")
T, G, E, R, P = TRACKS
PLASMA = frozenset(("plasmapistole", "plasmagewehr", "plasmawerfer"))
STRATEGIES = ("tools", "roi", "station")
CAMPAIGNS = {"standard": ROOT / "assets/campaign-profiles/standard.toml",
             "playtest_kompakt": ROOT / "assets/campaign-profiles/playtest_kompakt.toml"}
# FrozenIndustryEnvironment currently requires bit-identical standard day terms.
STANDARD_DAY = (720.0, 23.0, .30)

@dataclass(frozen=True)
class Mode:
    key: str
    fleet: bool
    industry: bool
    station: bool
    native_players: tuple[int, ...]
    contract: str

MODES = {
    "normal_tools": Mode("normal_tools", False, False, False, (1,), "Selected normal Homebase+HD tools/research only"),
    "normal_station": Mode("normal_station", True, False, True, (1,), "Selected normal Solo research/Fleet/paid Workshop+Hangar; no industry/storage"),
    "coop_tools": Mode("coop_tools", False, False, False, (2,), "Explicit extended Host/Gast tools, no guest Fleet authority"),
    "industry_fleet": Mode("industry_fleet", True, True, False, (1,), "Explicit separate local Solo industry/Fleet candidate, no selected normal paid station"),
}

@dataclass(frozen=True)
class Curve:
    base: float
    price_factors: tuple[float, ...]
    effect_factors: tuple[float, ...]
    def price(self, level: int) -> float:return self.base * self.price_factors[level-1]
    def factor(self, level: int) -> float:return self.effect_factors[level]

@dataclass(frozen=True)
class Campaign:
    key: str
    profile_id: str
    digest: str
    curves: dict[str, Curve]
    workshop: float
    hangar: float
    day: tuple[float, float, float]

@dataclass(frozen=True)
class Terms:
    forest: Profile
    fleet_rows: tuple[dict, ...]
    pulse: float
    campaigns: tuple[Campaign, ...]

@dataclass(frozen=True)
class Scenario:
    goal: float = 100_000.
    hours: float = 6.
    duty: float = .65
    jitter: float = .15
    overlap: float = .15
    configured: bool = True
    assume_site_access: bool = True
    distance: float = 200.
    work_window: float = 90.
    old_share: float = .10
    # Current normal example movement_settings() is 3.5 m/s, not generic 4.
    # Exposed as scenario input, never a new authority or modified balance.
    walk_m_s: float = 3.5
    def validate(self, p: Profile):
        vals=(self.goal,self.hours,self.duty,self.jitter,self.overlap,self.distance,self.work_window,self.old_share,self.walk_m_s)
        if not all(map(math.isfinite,vals)) or not (0<self.goal<=p.nominal_area and 0<self.hours<=10000 and
            0<self.duty<=1 and 0<=self.jitter<self.duty and self.duty+self.jitter<=1 and
            0<=self.overlap<1 and 0<=self.distance<=1_000_000 and 0<self.work_window<=86400 and
            0<=self.old_share<1 and 0<self.walk_m_s<=30):
            raise ValueError("Invalid bounded career scenario")

def _increasing_numbers(values,size,where):
    if not isinstance(values,list) or len(values)!=size or any(type(x) not in (int,float) or not math.isfinite(x) or x<=0 for x in values):
        raise ProfileError(where+": positive finite array expected")
    out=tuple(map(float,values))
    if any(a>=b for a,b in zip(out,out[1:])):raise ProfileError(where+": exact increasing source curve required")
    return out

def parse_campaign(key:str,raw:bytes)->Campaign:
    c=table(tomllib.loads(raw.decode("utf-8")),"kampagne")
    profile_id=c.get("profil_id")
    if not isinstance(profile_id,str) or not profile_id or (key in CAMPAIGNS and key!=profile_id):
        raise ProfileError("Selected actual campaign ID mismatch")
    f=table(c,"forschung","kampagne")
    if set(f)!=set(TRACKS):raise ProfileError("Actual five research tracks differ")
    curves={}
    for t in TRACKS:
        row=table(f,t,"kampagne.forschung")
        if set(row)!={"basis_preis","preisfaktoren","wirkungsfaktoren"}:raise ProfileError("Unexpected actual research terms")
        price=_increasing_numbers(row["preisfaktoren"],3,t+".preisfaktoren")
        effect=_increasing_numbers(row["wirkungsfaktoren"],4,t+".wirkungsfaktoren")
        if effect[0]!=1.:raise ProfileError("Rank-zero effect must be exact one")
        curve=Curve(number(row,"basis_preis",t),price,effect)
        if not all(math.isfinite(curve.price(i)) for i in (1,2,3)):raise ProfileError("Research price overflow")
        curves[t]=curve
    station=table(c,"station","kampagne");day=table(c,"tag_nacht","kampagne")
    day_terms=(number(day,"tageslaenge_s","kampagne.tag_nacht"),number(day,"achsenneigung_grad","kampagne.tag_nacht",zero=True,maximum=90),number(day,"startphase","kampagne.tag_nacht",zero=True,maximum=1))
    return Campaign(key,profile_id,hashlib.sha256(raw).hexdigest(),curves,
                    number(station,"werkstatt_preis","kampagne.station"),number(station,"hangar_preis","kampagne.station"),day_terms)

def load_terms(balance:Path,campaigns:tuple[str,...])->Terms:
    raw=balance.read_bytes();forest=parse_forest(raw);fleet=validate_fleet(tomllib.loads(raw.decode("utf-8")))
    if not campaigns or any(c not in (*CAMPAIGNS,"balancing") for c in campaigns) or len(set(campaigns))!=len(campaigns):
        raise ValueError("Unknown or duplicate campaign source")
    selected=tuple(parse_campaign(c,raw if c=="balancing" else CAMPAIGNS[c].read_bytes()) for c in campaigns)
    return Terms(forest,tuple(dict(row) for row in fleet["tiers"]),float(fleet["pulse_s"]),selected)

# Exact global_research::prerequisites TREE_VERSION=1. These are ranks, not
# tool unlock gates: preview_economy permits any supported affordable tool.
def prerequisites(track:str,level:int)->tuple[tuple[str,int],...]:
    if track not in TRACKS or not 1<=level<=3:raise ValueError("Invalid actual research node")
    prev=((track,level-1),) if level>1 else ()
    extra={(E,2):((T,1),),(E,3):((G,1),),(R,1):((E,1),),(R,2):((E,2),),(R,3):((T,2),),
           (P,1):((T,1),(G,1)),(P,2):((T,2),(G,2)),(P,3):((T,3),(E,2))}
    return prev+extra.get((track,level),())

def consumer(mode:Mode,configured:bool,track:str)->str|None:
    if track==T:return None
    if track==P:return None if configured else "Configured heat capability off"
    if track in (G,R):return None if mode.industry else "Actual industry scanner/robot owner absent in this profile"
    if track==E:return None if mode.fleet else "Actual local Solo Fleet consumer absent in this profile"
    raise ValueError("Unknown research track")

def capability(mode:Mode,campaign:Campaign,scenario:Scenario,players:int)->dict:
    blocked_mode="Selected industry daylight differs from accepted standard terms" if mode.industry and campaign.day!=STANDARD_DAY else None
    reached=set()
    if blocked_mode is None:
        while True:
            new={(t,l) for t in TRACKS for l in (1,2,3) if consumer(mode,scenario.configured,t) is None and set(prerequisites(t,l))<=reached}
            if new<=reached:break
            reached|=new
    ranks=[]
    for t in TRACKS:
        for l in (1,2,3):
            node=(t,l);reason=blocked_mode or consumer(mode,scenario.configured,t)
            if node not in reached and reason is None:reason="Unreachable prerequisite: "+", ".join(f"{a}:{b}" for a,b in prerequisites(t,l) if (a,b) not in reached)
            ranks.append({"track":t,"level":l,"price":campaign.curves[t].price(l),"factor":campaign.curves[t].factor(l),
                          "prerequisites":[f"{a}:{b}" for a,b in prerequisites(t,l)],"structurally_reachable":node in reached,
                          "blocked_reason":reason,"conditional_site_access":node in reached})
    station=[]
    for key,cost in (("workshop",campaign.workshop),("hangar",campaign.hangar)):
        reachable=mode.station and (E,1) in reached and not blocked_mode
        station.append({"key":key,"price":cost,"prerequisite":"maschinenbau:1" if key=="workshop" else "workshop",
                        "structurally_reachable":bool(reachable),"conditional_site_access":bool(reachable),
                        "blocked_reason":None if reachable else (blocked_mode or "Actual paid selected normal station profile absent")})
    return {"mode":mode.key,"campaign":campaign.key,"players":players,"source_contract":mode.contract,
            "native_role_matches_source_contract":players in mode.native_players,"all_runs_are_forecasts":True,
            "blocked_mode":blocked_mode,"ranks":ranks,"station":station,"physical_site_access_assumed":scenario.assume_site_access,
            "robot_income_modelled":False,"storage_income_modelled":False,
            "fleet_purchase_prerequisite":"Exact next owned predecessor and actual field access; paid wing ownership is not a fabricated purchase unlock",
            "role_note":("Source role matches; native validation still pending" if players in mode.native_players else "Counterfactual comparison only: combined native role not admitted")}

@dataclass(frozen=True)
class State:
    tools:tuple[str,...]=("atem",)
    ranks:tuple[int,...]=(0,0,0,0,0)
    fleet_count:int=0
    station:int=0
    def rank(self,t):return self.ranks[TRACKS.index(t)]

@dataclass(frozen=True)
class Purchase:
    kind:str
    key:str
    price:float
    level:int=0

@dataclass(frozen=True)
class Rate:
    key:str
    area_s:float
    charge_cost_s:float
    kwh_s:float
    income_s:float

def hand_factor(campaign:Campaign,state:State,key:str)->float:
    track=P if key in PLASMA else T
    return campaign.curves[track].factor(state.rank(track))

def effective_fleet(row:dict,engineering:float)->dict:
    # E269: capacity grows; actual drive AND heat expenditure divide once.
    # Charge, purchase terms, width and speed unchanged.
    out=dict(row);out["capacity_kwh"]*=engineering;out["drive_kw"]/=engineering;out["heat_kw"]/=engineering
    return out

def _hand(terms,campaign,state):
    tool=max((t for t in terms.forest.tools if t.key in state.tools),key=lambda t:(t.rate*hand_factor(campaign,state,t.key),-t.price,t.key))
    return tool.key,tool.rate*hand_factor(campaign,state,tool.key)

def earning(terms:Terms,campaign:Campaign,mode:Mode,state:State,scenario:Scenario,players:int,active:float)->Rate:
    name,hand=_hand(terms,campaign,state);money=terms.forest.income
    area=hand*active*(1. if players==1 else 2.-scenario.overlap)*(1-scenario.old_share)
    best=Rate("tool:"+name,area,0.,0.,area*money)
    if not mode.fleet or not scenario.assume_site_access:return best
    args=SimpleNamespace(anfahrt_m=scenario.distance,einsatz_s=scenario.work_window,ueberlappung=scenario.overlap,altanteil=scenario.old_share,rest_m2=None)
    factor=campaign.curves[E].factor(state.rank(E))
    # One selected work vehicle plus a hypothetical foot partner, not two
    # unverified live vehicles. Transport tiers never generate heat.
    for raw in terms.fleet_rows[:state.fleet_count]:
        if not can_heat(raw):continue
        try:r=route([effective_fleet(raw,factor)],terms.pulse,active,args,on_foot=(hand,scenario.walk_m_s) if players==2 else None)
        except ValueError:continue # impossible modeled return battery reserve
        if r.cycle_s<=0:continue
        candidate=Rate("fleet:"+raw["id"],r.area/r.cycle_s,r.cost/r.cycle_s,r.energy/r.cycle_s,(r.area*money-r.cost)/r.cycle_s)
        if candidate.income_s>best.income_s:best=candidate
    return best

def candidates(terms,campaign,mode,state,scenario):
    _,old=_hand(terms,campaign,state)
    out=[Purchase("tool",t.key,t.price) for t in terms.forest.tools if t.key not in state.tools and (t.direct or scenario.configured) and t.rate*hand_factor(campaign,state,t.key)>old]
    if not scenario.assume_site_access:return out
    for t in TRACKS:
        l=state.rank(t)+1
        if l<=3 and consumer(mode,scenario.configured,t) is None and all(state.rank(a)>=b for a,b in prerequisites(t,l)):
            out.append(Purchase("research",t,campaign.curves[t].price(l),l))
    if mode.fleet and state.fleet_count<len(terms.fleet_rows):
        row=terms.fleet_rows[state.fleet_count];out.append(Purchase("fleet",row["id"],float(row["price"])))
    if mode.station and state.station==0 and state.rank(E)>=1:out.append(Purchase("station","workshop",campaign.workshop))
    if mode.station and state.station==1:out.append(Purchase("station","hangar",campaign.hangar))
    return out

def apply(state:State,p:Purchase)->State:
    if p.kind=="tool":return replace(state,tools=state.tools+(p.key,))
    if p.kind=="research":
        rows=list(state.ranks);rows[TRACKS.index(p.key)]=p.level;return replace(state,ranks=tuple(rows))
    if p.kind=="fleet":return replace(state,fleet_count=state.fleet_count+1)
    if p.kind=="station":return replace(state,station=state.station+1)
    raise ValueError("Unknown career purchase")

def choose(terms,campaign,mode,state,scenario,players,active,strategy,rate,rows):
    if not rows:return None
    cheapest=lambda rs:min(rs,key=lambda p:(p.price,p.kind,p.key,p.level)) if rs else None
    tools=[p for p in rows if p.kind=="tool"]
    if len(state.tools)==1 and tools:return cheapest(tools)
    if strategy=="tools" and tools:return cheapest(tools)
    if strategy=="station" and mode.station:
        if state.rank(E)<1:
            a=[p for p in rows if p.kind=="research" and p.key==E]
            if a:return cheapest(a)
        a=[p for p in rows if p.kind=="station"]
        if a:return cheapest(a)
        a=[p for p in rows if p.kind=="fleet"]
        if a:return cheapest(a)
    # Transport/prerequisites earn zero themselves. Advance the next actual
    # Fleet tier when no directly profitable purchase remains.
    scored=[]
    for p in rows:
        estimate=earning(terms,campaign,mode,apply(state,p),scenario,players,active)
        benefit=(estimate.income_s-rate.income_s)/p.price
        if benefit>1e-12:scored.append((benefit,p))
    if scored:return max(scored,key=lambda x:(x[0],-x[1].price,x[1].kind,x[1].key))[1]
    return cheapest([p for p in rows if p.kind=="fleet"]) or cheapest(rows)


def run(terms:Terms,campaign:Campaign,mode:Mode,scenario:Scenario,seed:int,players:int,strategy:str)->dict:
    scenario.validate(terms.forest)
    if players not in (1,2) or strategy not in STRATEGIES or type(seed) is not int:raise ValueError("Invalid career comparison")
    if mode.industry and campaign.day!=STANDARD_DAY:raise ValueError("Industry profile rejected by actual frozen daylight guard")
    active=random.Random(seed).uniform(scenario.duty-scenario.jitter,scenario.duty+scenario.jitter)
    p=terms.forest;state=State();spent=p.tools[0].price;cost=kwh=area=seconds=0.
    balance=lambda:p.start+area*p.income-spent-cost
    start_rate=earning(terms,campaign,mode,state,scenario,players,active)
    events=[{"kind":"tool","key":"atem","level":0,"price":spent,"time_s":0.,"area_m2":0.,"balance":balance(),"rate":asdict(start_rate)}]
    reason="horizon";pending=None
    # At most 13 additional tools, 15 ranks, five Fleet tiers, two station
    # stages. No game tick loop, no repeating purchases.
    for _ in range(37):
        rate=earning(terms,campaign,mode,state,scenario,players,active)
        if rate.area_s<=0 or rate.income_s<=0 or not all(map(math.isfinite,(rate.area_s,rate.income_s))):
            reason="no_positive_rate";break
        if seconds>=scenario.hours*3600 or area>=scenario.goal-1e-9:break
        next_buy=choose(terms,campaign,mode,state,scenario,players,active,strategy,rate,candidates(terms,campaign,mode,state,scenario))
        wait=math.inf if next_buy is None else max(0.,next_buy.price-balance())/rate.income_s
        max_time=min((scenario.goal-area)/rate.area_s,scenario.hours*3600-seconds)
        bought=next_buy is not None and wait<=max_time
        dt=wait if bought else max_time
        area=min(scenario.goal,area+rate.area_s*dt);seconds+=dt;cost+=rate.charge_cost_s*dt;kwh+=rate.kwh_s*dt
        if not bought:
            reason="goal" if area>=scenario.goal-1e-8 else "horizon"
            if next_buy is not None and reason!="goal":
                pending={**asdict(next_buy),"currency_gap":max(0.,next_buy.price-balance()),"wait_s":max(0.,next_buy.price-balance())/rate.income_s}
            break
        if balance()+1e-7*max(1.,next_buy.price)<next_buy.price:raise ValueError("Career purchase cannot be financed")
        spent+=next_buy.price;state=apply(state,next_buy)
        now_rate=earning(terms,campaign,mode,state,scenario,players,active)
        events.append({**asdict(next_buy),"time_s":seconds,"area_m2":area,"balance":max(0.,balance()),"rate":asdict(now_rate)})
    else:raise ValueError("Career purchase loop exceeded finite actual catalogue")
    if area>=scenario.goal-1e-8:reason="goal";pending=None
    if not all(map(math.isfinite,(area,seconds,spent,cost,kwh,balance()))) or balance() < -1e-6*max(1.,spent+cost):raise ValueError("Invalid career ledger")
    return {"seed":seed,"players":players,"strategy":strategy,"active_fraction":active,"reason":reason,
            "area_m2":area,"time_s":seconds,"purchase_spent":spent,"charging_spent":cost,"energy_kwh":kwh,
            "balance":max(0.,balance()),"events":events,"next_purchase":pending,"state":asdict(state),
            "last_rate":asdict(earning(terms,campaign,mode,state,scenario,players,active))}

def _time(rows,predicate):
    values=[v for r in rows if (v:=next((e["time_s"] for e in r["events"] if predicate(e)),None)) is not None]
    return {"count":len(values),"min_s":min(values) if values else None,"median_s":statistics.median(values) if values else None,"max_s":max(values) if values else None}

def _comparison(terms,campaign,mode,scenario,seeds,players,strategy,gate):
    base={"campaign":campaign.key,"mode":mode.key,"players":players,"strategy":strategy,
          "native_role_matches_source_contract":gate["native_role_matches_source_contract"]}
    if gate["blocked_mode"]:return {**base,"runs":0,"blocked_reason":gate["blocked_mode"]}
    runs=[run(terms,campaign,mode,scenario,s,players,strategy) for s in range(seeds)]
    median=lambda k:statistics.median(r[k] for r in runs)
    return {**base,"runs":seeds,"goal_reached":sum(r["reason"]=="goal" for r in runs),
            "median_area_m2":median("area_m2"),"median_time_s":median("time_s"),"median_balance":median("balance"),
            "median_charging_spent":median("charging_spent"),"median_energy_kwh":median("energy_kwh"),
            "first_upgrade":_time(runs,lambda e:e["kind"]=="tool" and e["key"]!="atem"),
            "first_rank":_time(runs,lambda e:e["kind"]=="research"),
            "workshop":_time(runs,lambda e:e["kind"]=="station" and e["key"]=="workshop"),
            "hangar":_time(runs,lambda e:e["kind"]=="station" and e["key"]=="hangar"),
            "first_work_vehicle":_time(runs,lambda e:e["kind"]=="fleet" and e["key"]=="unimog"),
            "ufo":_time(runs,lambda e:e["kind"]=="fleet" and e["key"]=="ufo"),
            "median_last_rate_m2_s":statistics.median(r["last_rate"]["area_s"] for r in runs),"representative_seed0":runs[0]}

def report(terms:Terms,scenario:Scenario,modes:tuple[str,...],seeds:int,*,receipts=None)->dict:
    scenario.validate(terms.forest)
    if not 1<=seeds<=10_000 or not modes or len(set(modes))!=len(modes) or any(m not in MODES for m in modes):raise ValueError("Use 1..10000 paired seeds and explicit supported modes")
    gates=[];comparisons=[];tier_rows=[]
    for campaign in terms.campaigns:
        for m in modes:
            mode=MODES[m]
            for players in (1,2):
                gate=capability(mode,campaign,scenario,players);gates.append(gate)
                for strategy in STRATEGIES:comparisons.append(_comparison(terms,campaign,mode,scenario,seeds,players,strategy,gate))
        for raw in terms.fleet_rows:
            for rank in (0,1,2,3):
                factor=campaign.curves[E].factor(rank);v=effective_fleet(raw,factor)
                tier_rows.append({"campaign":campaign.key,"tier":raw["id"],"engineering_rank":rank,"price":raw["price"],
                                  "capacity_kwh":v["capacity_kwh"],"full_load_kw":v["drive_kw"]+v["heat_kw"],"travel_m_s":v["travel_speed_m_s"],
                                  "max_m2_s":raw["width_m"]*raw["work_speed_m_s"] if can_heat(raw) else 0.,"transport_only":not can_heat(raw)})
    supported=[t for t in terms.forest.tools if t.direct or scenario.configured]
    tools=[{"key":t.key,"price":t.price,"max_average_m2_s":t.rate,"configured":not t.direct,
            "supported_in_scenario":t in supported,"price_per_nominal_rate":t.price/t.rate if t.rate>0 else None,
            "nominal_rank_zero_dominated_by":[o.key for o in supported if o.key!=t.key and o.price<=t.price and o.rate>=t.rate
                and (o.price<t.price or o.rate>t.rate)] if t in supported else []} for t in terms.forest.tools]
    result={"schema":"forest-career-forecast/1","status":"uncalibrated_conditional_model_not_native_proof",
            "balance_sha256":terms.forest.digest,"campaigns":[{"key":c.key,"profile_id":c.profile_id,"sha256":c.digest,"day":c.day} for c in terms.campaigns],
            "assumptions":{**asdict(scenario),"paired_seeds_per_comparison":seeds,"credit_euros_per_new_m2":terms.forest.income,
                           "initial_currency":terms.forest.start,"no_story_bonus":True,"no_free_automation":True,"same_team_hypothetical_wallet":True},
            "limitations":["All results conditional forecasts, not actual save, game, receipt or native test evidence.",
                "Tool-earning continuous; configured offer averages true source pulse area/cadence, no fake flight/target/impact physics.",
                "Fleet uses existing E275 modeled discrete route pulses and return reserve; career averages complete charge cycles and costs, no free energy.",
                "Research changes only actual terms: ordinary vs plasma once; Engineering capacity/consumption, not area/speed. Sensor/robot ranks do not mint income.",
                "Actual site/scene/story/access/coop/repair/robot/utility geometry, regional frost and payout bonuses not modeled. Optional paid station has no invented income benefit.",
                "Solo-only selected normal/industry modes with two players are counterfactual, never admitted native vehicle authority.",
                "No simulated robot/storage progression or second planet. G-Klasse/Cessna are transport under current tracked terms.",
                "Goals are hypothetical new m2, not calculated walkable world or finished village. Receipt samples are user/QA-supplied, shown separately."],
            "capabilities":gates,"tool_terms":tools,"fleet_terms":tier_rows,"comparisons":comparisons,"receipt_samples":[]}
    if receipts is not None:result["receipt_samples"]=validate_receipts(receipts,result)
    return result

def validate_receipts(raw,result):
    """Optional caller-provided measured observations; no self-attested PASS."""
    if not isinstance(raw,dict) or raw.get("schema")!="forest-career-receipts/1" or not isinstance(raw.get("samples"),list) or len(raw["samples"])>1000:raise ValueError("Invalid receipt sample envelope")
    campaigns={c["sha256"]:c["key"] for c in result["campaigns"]};out=[]
    scope={(r["mode"],r["campaign"],r["players"]) for r in result["comparisons"] if r["runs"] and r["native_role_matches_source_contract"]}
    for s in raw["samples"]:
        if not isinstance(s,dict) or s.get("balance_sha256")!=result["balance_sha256"] or s.get("campaign_sha256") not in campaigns:raise ValueError("Receipt uses foreign tracked terms")
        name=campaigns[s["campaign_sha256"]];identity=(s.get("mode"),name,s.get("players"))
        if identity not in scope or not isinstance(s.get("commit"),str) or not re.fullmatch(r"[0-9a-f]{7,40}",s["commit"]):raise ValueError("Receipt mode/commit missing or foreign")
        if type(s.get("configured")) is not bool or s["configured"]!=result["assumptions"]["configured"]:
            raise ValueError("Receipt configured capability differs")
        if any(type(s.get(k)) is not int or not 0<s[k]<2**64 for k in ("world_epoch","world_profile","source_end")) \
            or type(s.get("source_start")) is not int or not 0<=s["source_start"]<s["source_end"]:
            raise ValueError("Actual receipt world/frontier provenance required")
        evidence=s.get("evidence")
        if not isinstance(evidence,str) or not evidence.strip() or len(evidence)>300:raise ValueError("Receipt evidence reference required")
        time=number(s,"seconds","receipt");area=number(s,"new_area_m2","receipt",zero=True)
        euros=number(s,"credited_euros","receipt",zero=True);charge=number(s,"charging_euros","receipt",zero=True)
        rates=(area/time,(euros-charge)/time)
        if not all(map(math.isfinite,rates)):raise ValueError("Nonfinite receipt observation")
        out.append({"mode":identity[0],"campaign":name,"players":identity[2],"commit":s["commit"],"evidence":evidence,
                    "configured":s["configured"],"world_epoch":s["world_epoch"],"world_profile":s["world_profile"],
                    "source_start":s["source_start"],"source_end":s["source_end"],
                    "seconds":time,"new_area_m2":area,"credited_euros":euros,"charging_euros":charge,
                    "measured_m2_s":rates[0],"measured_net_eur_s":rates[1],"status":"caller_supplied_not_verified_by_forecast"})
    return out


# Fixed trusted offline script plus safely embedded serialized data. No
# browser/network dependency and no code/string evaluation of input labels.
HTML=r"""<!doctype html><html lang="de"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Eisplanet | m2 Career Lab</title>
<style>body{margin:0;background:#142b36;color:#e5f1ee;font:15px system-ui}main{max-width:1180px;margin:auto;padding:28px}h1{font-size:clamp(28px,5vw,47px);margin:0}h2{font-size:22px;margin-top:30px;color:#c5e0dc}.notice{background:#32434c;padding:16px;border-left:4px solid #ffc178;border-radius:8px;margin:18px 0;color:#ffe0b0}.filters{display:flex;flex-wrap:wrap;gap:12px}.filters label{display:grid;gap:6px}select,button{background:#233e49;color:#e5f1ee;border:1px solid #65777b;border-radius:8px;padding:8px}article{background:#233b45;border:1px solid #415962;border-radius:14px;padding:16px;margin:12px 0}.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(230px,1fr));gap:15px}table{border-collapse:collapse;width:100%;font-size:14px}td,th{text-align:left;padding:9px;border-bottom:1px solid #48616a}thead{color:#b0d5d3}small,.muted{color:#aac0c0}.bar{height:8px;background:#ffc178;border-radius:8px;margin:7px 0}.scroll{overflow:auto}li{margin:5px 0}</style>
<main><h1>Eisplanet Career Lab</h1><p>m2-Fortschritt · echte eingefrorene Angebotswerte · reproduzierbare Szenarien</p><div class="notice" id="status"></div><div class="filters" id="filters"></div><h2>Vergleiche</h2><section class="grid" id="cards"></section><h2>Repraesentativer Seed 0</h2><section id="timeline" class="scroll"></section><h2>Strukturelle Voraussetzungen</h2><section id="gates"></section><h2>Werkzeug-Angebote / nominale Vergleichswerte</h2><section class="scroll" id="tools"></section><h2>Fahrzeug-Tiers und Maschinenforschung</h2><section class="scroll" id="tiers"></section><h2>Separate Receipt-Beobachtungen</h2><section id="observed"></section><h2>Annahmen und Grenzen</h2><ul id="limits"></ul></main>
<script id="data" type="application/json">__CAREER_DATA__</script><script>
const d=JSON.parse(document.getElementById('data').textContent), $=x=>document.getElementById(x), nf=new Intl.NumberFormat('de-DE',{maximumFractionDigits:2});
function el(tag,txt){let e=document.createElement(tag);if(txt!==undefined)e.textContent=txt;return e}function num(n){return n==null?'—':nf.format(n)}function time(n){return n==null?'—':num(n/60)+' min'}
$('status').textContent='Nur konditioniertes Modell, KEINE native Abnahme. '+(d.assumptions.assume_site_access?'Standortfreigaben hypothetisch angenommen.':'Physische Standortfreigaben nicht angenommen.')+' '+d.assumptions.paired_seeds_per_comparison+' gepaarte Seeds je Vergleich.';
const filters=['campaign','mode','players','strategy'];let choices={};for(const k of filters){let l=el('label',({campaign:'Profil',mode:'Modus',players:'Team',strategy:'Strategie'})[k]),s=el('select');s.append(new Option('Alle',''));for(const v of [...new Set(d.comparisons.map(r=>String(r[k])))])s.append(new Option(v,v));s.onchange=render;choices[k]=s;l.append(s);$('filters').append(l)}
function match(r,keys){return keys.every(k=>!choices[k].value||String(r[k])===choices[k].value)}function table(container,headers,rows){let t=el('table'),h=el('thead'),tr=el('tr');headers.forEach(x=>tr.append(el('th',x)));h.append(tr);t.append(h);let b=el('tbody');for(const r of rows){let tr=el('tr');r.forEach(x=>tr.append(el('td',x)));b.append(tr)}t.append(b);container.append(t)}
let selected=null;function render(){const rows=d.comparisons.filter(r=>match(r,filters));$('cards').replaceChildren();for(const r of rows){let a=el('article');a.append(el('strong',r.campaign+' / '+r.mode+' / '+r.players+'P / '+r.strategy));if(!r.runs){a.append(el('p',r.blocked_reason));$('cards').append(a);continue}a.append(el('p',num(r.median_area_m2)+' m2 · '+num(r.goal_reached)+' / '+r.runs+' Ziel'));let bar=el('div');bar.className='bar';bar.style.width=(100*r.goal_reached/r.runs)+'%';a.append(bar);a.append(el('p','Erster Kauf '+time(r.first_upgrade.median_s)+' · Werkstatt '+time(r.workshop.median_s)),el('p','Unimog '+time(r.first_work_vehicle.median_s)+' · UFO '+time(r.ufo.median_s)),el('small',r.native_role_matches_source_contract?'Quellrollen stimmen; Pruefung offen':'Rollenvergleich nur hypothetisch'));let b=el('button','Seed 0 ansehen');b.onclick=()=>{selected=r;timeline()};a.append(b);$('cards').append(a)}if(!rows.includes(selected)||!selected?.runs)selected=rows.find(r=>r.runs);timeline();$('gates').replaceChildren();for(const g of d.capabilities.filter(r=>match(r,['campaign','mode','players']))){let a=el('article');a.className='scroll';a.append(el('strong',g.campaign+' / '+g.mode+' / '+g.players+'P'),el('p',g.role_note));table(a,['Rang','Preis','Faktor','Voraussetzung oder Blocker'],g.ranks.map(r=>[r.track+':'+r.level,num(r.price),num(r.factor),r.blocked_reason||r.prerequisites.join(', ')||'Zusätzlich tatsächlicher Standort']));table(a,['Station','Preis','Voraussetzung'],g.station.map(r=>[r.key,num(r.price),r.blocked_reason||r.prerequisite]));$('gates').append(a)}$('tiers').replaceChildren();table($('tiers'),['Profil','Tier','Rang','Preis','kWh','kW','max. m2/s'],d.fleet_terms.filter(r=>match(r,['campaign'])).map(r=>[r.campaign,r.tier,r.engineering_rank,num(r.price),num(r.capacity_kwh),num(r.full_load_kw),num(r.max_m2_s)]));$('observed').replaceChildren();let obs=d.receipt_samples.filter(r=>match(r,['campaign','mode','players']));if(obs.length)table($('observed'),['Commit','Profil/Modus','m2/s','Netto EUR/s','Beleg'],obs.map(r=>[r.commit,r.campaign+'/'+r.mode,num(r.measured_m2_s),num(r.measured_net_eur_s),r.evidence]));else $('observed').append(el('p','Keine passenden gelieferten realen Messbelege.'))}
function timeline(){$('timeline').replaceChildren();if(!selected)return;let r=selected.representative_seed0;let a=el('article');a.append(el('strong',selected.campaign+' / '+selected.mode+' / '+selected.strategy),el('p','Ende: '+num(r.area_m2)+' m2 · '+time(r.time_s)+' · '+num(r.balance)+' EUR'));table(a,['Aktion','Preis EUR','Zeit','m2','Guthaben EUR','Modell m2/s'],r.events.map(e=>[e.kind+' '+e.key+(e.level?':'+e.level:''),num(e.price),time(e.time_s),num(e.area_m2),num(e.balance),num(e.rate.area_s)]));if(r.next_purchase)a.append(el('p','Offen: '+r.next_purchase.key+' · '+num(r.next_purchase.currency_gap)+' EUR · '+time(r.next_purchase.wait_s)+' bei Modelltempo'));$('timeline').append(a)}
table($('tools'),['Werkzeug','Preis','Max. mittlere m2/s','Preis / nominale Rate','Nominal dominiert durch'],d.tool_terms.map(t=>[t.key,num(t.price),num(t.max_average_m2_s),num(t.price_per_nominal_rate),t.supported_in_scenario?t.nominal_rank_zero_dominated_by.join(', '):'Nicht aktiviert']));for(const x of d.limitations)$('limits').append(el('li',x));render();</script></html>"""

def render_html(result:dict)->str:
    payload=json.dumps(result,ensure_ascii=False,allow_nan=False).replace("<","\\u003c").replace("&","\\u0026")
    if HTML.count("__CAREER_DATA__")!=1:raise ValueError("Invalid report template")
    return HTML.replace("__CAREER_DATA__",payload)

def main(argv=None):
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--profile",type=Path,default=DEFAULT_PROFILE)
    cli.add_argument("--campaign",choices=(*CAMPAIGNS,"balancing"),action="append")
    cli.add_argument("--mode",choices=MODES,action="append")
    cli.add_argument("--seeds",type=int,default=1000)
    cli.add_argument("--goal-m2",type=float,default=100000.)
    cli.add_argument("--hours",type=float,default=6.)
    cli.add_argument("--duty",type=float,default=.65)
    cli.add_argument("--jitter",type=float,default=.15)
    cli.add_argument("--overlap",type=float,default=.15)
    cli.add_argument("--direct-only",action="store_true",help="Exclude explicit configured capability")
    cli.add_argument("--no-assumed-site-access",action="store_true")
    cli.add_argument("--distance-m",type=float,default=200.)
    cli.add_argument("--work-window-s",type=float,default=90.)
    cli.add_argument("--old-share",type=float,default=.10)
    cli.add_argument("--walk-m-s",type=float,default=3.5)
    cli.add_argument("--receipts",type=Path)
    cli.add_argument("--html",type=Path,help="Write explicitly requested offline report in addition to JSON stdout")
    a=cli.parse_args(argv)
    try:
        terms=load_terms(a.profile,tuple(a.campaign or CAMPAIGNS))
        scenario=Scenario(a.goal_m2,a.hours,a.duty,a.jitter,a.overlap,not a.direct_only,not a.no_assumed_site_access,a.distance_m,a.work_window_s,a.old_share,a.walk_m_s)
        measured=json.loads(a.receipts.read_text(encoding="utf-8")) if a.receipts else None
        result=report(terms,scenario,tuple(a.mode or ("normal_station",)),a.seeds,receipts=measured)
        if a.html:a.html.write_text(render_html(result),encoding="utf-8",newline="\n")
    except (OSError,ValueError,TypeError,ProfileError) as e:cli.error(str(e))
    print(json.dumps(result,ensure_ascii=False,indent=2,allow_nan=False))

if __name__=="__main__":main()
