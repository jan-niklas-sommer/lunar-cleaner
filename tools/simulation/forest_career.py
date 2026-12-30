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
from forest_m2 import DEFAULT_PROFILE, PLANET_SIZES, Profile, parse_profile as parse_forest, size_goal, size_metadata
from progression import ProfileError, number, table
from tools.simulation.waldflotte import validate as validate_fleet, route, can_heat
from forest_industry_career import (GUEST_EQUIPMENT, IndustryTerms, IndustryScenario, RobotWork, Storage,
                                     NATIVE_LINK_M, parse_industry, plan_robot_power)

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
    current: bool=False
    host: bool=False
    storage: bool=False
    jetpack: bool=False

MODES = {
    "normal_tools": Mode("normal_tools", False, False, False, (1,), "Selected normal Homebase+HD tools/research only"),
    "normal_station": Mode("normal_station", True, False, True, (1,), "Selected normal Solo research/Fleet/paid Workshop+Hangar; no industry/storage"),
    "coop_tools": Mode("coop_tools", False, False, False, (2,), "Explicit extended Host/Gast tools, no guest Fleet authority"),
    "industry_fleet": Mode("industry_fleet", True, True, False, (1,), "Explicit separate local Solo industry/Fleet candidate, no selected normal paid station"),
    "combined_station_v7": Mode("combined_station_v7", True, True, True, (1,), "Explicit Normal+HD combined Station/Industry/Storage, V7 Jetpack selected, local Solo", current=True, storage=True, jetpack=True),
    "compact_host_v15": Mode("compact_host_v15", False, True, False, (1,2), "Actual configured non-HD Compact Extended Host V15; one Host before peer or Host+Guest after join", current=True, host=True),
    "compact_host_fleet_v15": Mode("compact_host_fleet_v15", True, True, False, (1,2), "Same V15 with explicit optional V6 Host-owned Fleet; Guest never drives, base rank only", current=True, host=True),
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
    industry: IndustryTerms | None = None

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
    current: IndustryScenario = IndustryScenario()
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

def load_terms(balance:Path,campaigns:tuple[str,...],*,current:bool=False,planet_size:str="medium")->Terms:
    raw=balance.read_bytes();forest=parse_forest(raw,planet_size);data=tomllib.loads(raw.decode("utf-8"));fleet=validate_fleet(data)
    if not campaigns or any(c not in (*CAMPAIGNS,"balancing") for c in campaigns) or len(set(campaigns))!=len(campaigns):
        raise ValueError("Unknown or duplicate campaign source")
    selected=tuple(parse_campaign(c,raw if c=="balancing" else CAMPAIGNS[c].read_bytes()) for c in campaigns)
    return Terms(forest,tuple(dict(row) for row in fleet["tiers"]),float(fleet["pulse_s"]),selected,parse_industry(data) if current else None)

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
    if track==R and mode.host:return "Actual robot owner requires local Solo"
    if track in (G,R):return None if mode.industry else "Actual industry scanner/robot owner absent in this profile"
    if track==E:return None if mode.fleet and not mode.host else "Actual local Solo Fleet consumer absent in this profile"
    raise ValueError("Unknown research track")

def capability(mode:Mode,campaign:Campaign,scenario:Scenario,players:int,*,energy_free_players:bool=False)->dict:
    blocked_mode="Selected industry daylight differs from accepted standard terms" if mode.industry and campaign.day!=STANDARD_DAY else None
    if mode.current:
        if campaign.key!="balancing":blocked_mode=blocked_mode or "Current native selects ResearchProfileSource::Balancing, not standalone campaign"
        elif players not in mode.native_players:blocked_mode="Selected native V7 is exclusively local Solo"
        elif mode.host and not scenario.configured:blocked_mode="Actual V15 requires configured heat"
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
    result={"mode":mode.key,"campaign":campaign.key,"players":players,"source_contract":mode.contract,
            "native_role_matches_source_contract":players in mode.native_players,"all_runs_are_forecasts":True,
            "blocked_mode":blocked_mode,"ranks":ranks,"station":station,"physical_site_access_assumed":scenario.assume_site_access,
            "robot_income_modelled":False,"storage_income_modelled":False,
            "fleet_purchase_prerequisite":"Exact next owned predecessor and actual field access; paid wing ownership is not a fabricated purchase unlock",
            "role_note":("Source role matches; native validation still pending" if players in mode.native_players else "Counterfactual comparison only: combined native role not admitted")}
    if mode.current:
        live=not blocked_mode
        result.update(native_role_matches_source_contract=bool(live),role_note=("Conditional selected Solo source" if not mode.host else
            ("Conditional Host only before peer joins, NOT local Solo" if players==1 else "Conditional Host+Guest, physical topology frozen while peer is connected")) if live else blocked_mode,
            robot_income_modelled=bool(live and not mode.host),storage_income_modelled=False,
            storage_charge_modelled=bool(live and mode.storage and not energy_free_players),
            robot_power_modelled=bool(live and mode.storage and not mode.host and energy_free_players),
            energy_free_players=energy_free_players,jetpack_transport=bool(live and mode.jetpack),
            paid_topology_allowed=bool(live and (not mode.host or players==1) and scenario.assume_site_access),
            guest_equipment=scenario.current.guest_equipment if mode.host and players==2 else None,
            guest_fleet=False)
    return result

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

def effective_fleet(row:dict,engineering:float,*,energy_free_players=False)->dict:
    # Legacy E269 capacity/consumption terms are inert in E288, with identical work rates.
    out=dict(row)
    if not energy_free_players:
        out["capacity_kwh"]*=engineering;out["drive_kw"]/=engineering;out["heat_kw"]/=engineering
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
        try:r=route([effective_fleet(raw,factor,energy_free_players=terms.forest.energy_free_players)],terms.pulse,active,args,on_foot=(hand,scenario.walk_m_s) if players==2 else None,energy_free_players=terms.forest.energy_free_players)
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
    if mode.current:return run_current(terms,campaign,mode,scenario,seed,players,strategy)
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


# Opt-in current profiles. Historical run() above deliberately retains its
# legacy conditional assumptions and result schema for existing evidence.
CURRENT_STRATEGIES=(*STRATEGIES,"industry","fleet")
MAX_CURRENT_FLEET_CYCLES=2048
MAX_CURRENT_ROBOT_POWER_EVENTS=4096  # conservative bounded forecast, not game operation


def current_hands(terms,campaign,state,mode,scenario,players):
    own=[t for t in terms.forest.tools if t.key in state.tools]
    def best(rows):
        t=max(rows,key=lambda t:(t.rate*hand_factor(campaign,state,t.key),-t.price,t.key))
        return t.key,t.rate*hand_factor(campaign,state,t.key)
    host=best(own)
    if not mode.host or players!=2:return host, None
    guest_mode=scenario.current.guest_equipment
    guest=best([t for t in own if t.key=="atem" or guest_mode=="v10" or (guest_mode=="v9" and t.direct)])
    return host,guest


def current_hand_rate(terms,campaign,state,mode,scenario,players,active):
    host,guest=current_hands(terms,campaign,state,mode,scenario,players)
    area=host[1]+(guest[1]-min(host[1],guest[1])*scenario.overlap if guest else 0.)
    area*=active*(1-scenario.old_share)
    return Rate("tool:"+host[0]+("+guest:"+guest[0] if guest else ""),area,0.,0.,area*terms.forest.income)


def current_candidates(terms,campaign,mode,state,scenario,players,storage,gas,pipe,robots,jetpack):
    cfg=terms.industry;s=scenario.current
    rows=candidates(terms,campaign,mode,state,scenario)
    # A bought shared direct tool can be worthwhile for a V9 peer even if
    # the Host already uses a stronger configured tool. Selection is per actor.
    if mode.host and players==2 and s.guest_equipment=="v9":
        _,guest=current_hands(terms,campaign,state,mode,scenario,players)
        seen={x.key for x in rows if x.kind=="tool"}
        rows.extend(Purchase("tool",t.key,t.price) for t in terms.forest.tools if t.direct and t.key not in state.tools
                    and t.key not in seen and t.rate*hand_factor(campaign,state,t.key)>guest[1])
    if mode.jetpack and not jetpack and len(state.tools)>1:rows.append(Purchase("transport","jetpack",cfg.jetpack_price))
    if not scenario.assume_site_access or (mode.host and players==2):return rows
    # This forecast does not add topology to an active V15 peer, nor guess
    # a gas field identity. Explicit source/route/site conditions only.
    if s.assume_gas_site and not gas and s.gas_site_distance_m<=min(cfg.build_reach_m,cfg.scanner_m*campaign.curves[G].factor(state.rank(G))):
        rows.append(Purchase("supply","gasanschluss",cfg.gas_price))
    if gas and not pipe and max(1.,cfg.build_gap_m)<=s.pipe_length_m<=min(NATIVE_LINK_M,cfg.build_reach_m):
        rows.append(Purchase("supply","pipeline",cfg.pipe_eur_m*s.pipe_length_m))
    if not storage.owned:rows.append(Purchase("supply","speicher",cfg.storage_price))
    if storage.owned and not storage.panel and cfg.build_gap_m<=s.solar_link_m<=min(NATIVE_LINK_M,cfg.cable_max_m,cfg.build_reach_m):
        rows.append(Purchase("supply","solarzelle",cfg.solar_price))
    if not mode.host:
        rows.extend(Purchase("robot",r.key,r.price) for r in cfg.robots if r.key not in robots and s.robot_jobs_per_kind>0)
    return rows


def current_choose(terms,campaign,mode,state,scenario,players,active,strategy,rows):
    if not rows:return None
    first=lambda rs:min(rs,key=lambda p:(p.price,p.kind,p.key,p.level)) if rs else None
    tools=[p for p in rows if p.kind=="tool"]
    hand=current_hand_rate(terms,campaign,state,mode,scenario,players,active)
    # Explicit, deterministic policy; not an optimizer or a claim that the
    # order is ideal. Progression-first prevents a multi-thousand-EUR purchase
    # from being the first milestone of an infrastructure/fleet comparison.
    nominal_host=current_hands(terms,campaign,state,mode,scenario,players)[0][1]
    priority=lambda kinds,keys=None:first([p for p in rows if p.kind in kinds and (keys is None or p.key in keys)])
    if len(state.tools)==1 and tools:return first(tools)
    if strategy=="tools" and tools:return first(tools)
    if strategy in ("industry","fleet"):
        if nominal_host<2.5 and tools:return first(tools)
        if strategy=="industry":
            if terms.forest.energy_free_players and mode.storage:
                ordered=(("transport",None),("supply",{"speicher"}),("supply",{"solarzelle"}),
                         ("robot",{"kleiner_roboter"}),("supply",{"gasanschluss","pipeline"}),("robot",None),("fleet",None))
            else:
                ordered=(("transport",None),("robot",{"kleiner_roboter"}),("supply",{"gasanschluss","pipeline"}),
                         ("supply",{"speicher"}),("supply",{"solarzelle"}),("robot",None),("fleet",None))
        else:
            storage_first=(("supply",{"speicher","solarzelle"}),) if mode.storage and state.fleet_count>=3 and not terms.forest.energy_free_players else ()
            ordered=(("transport",None),)+storage_first+(("fleet",None),("supply",None),("robot",None))
        for kind,keys in ordered:
            if choice:=priority({kind},keys):return choice
    if strategy=="station" and mode.station:
        if state.rank(E)<1 and (choice:=priority({"research"},{E})):return choice
        if choice:=priority({"station"}):return choice
        if choice:=priority({"fleet"}):return choice
    scored=[]
    for p in rows:
        if p.kind not in ("tool","research"):continue
        rate=current_hand_rate(terms,campaign,apply(state,p),mode,scenario,players,active)
        benefit=(rate.income_s-hand.income_s)/p.price
        if benefit>1e-12:scored.append((benefit,p))
    if scored:return max(scored,key=lambda x:(x[0],-x[1].price,x[1].kind,x[1].key))[1]
    return priority({"fleet"}) or first(rows)


def current_fleet_cycle(terms,campaign,mode,state,scenario,players,active,storage,batteries,clock,balance,remaining,horizon,hand):
    """Whole modeled route; E288 has no energy leg. Legacy charging remains
    conditional. Robot work is conservatively paused during a driver's route.
    """
    if not mode.fleet or not scenario.assume_site_access:return None
    cfg=terms.industry;s=scenario.current;free=terms.forest.energy_free_players
    factor=campaign.curves[E].factor(state.rank(E)); guest=current_hands(terms,campaign,state,mode,scenario,players)[1]
    on_foot=(guest[1],scenario.walk_m_s) if guest else None
    best=None
    for raw in terms.fleet_rows[:state.fleet_count]:
        if not can_heat(raw):continue
        row=effective_fleet(raw,factor,energy_free_players=free);cap=before=None
        if not free:
            # Historical purchase installs base battery only.
            cap=row["capacity_kwh"];before=batteries[raw["id"]]
            row["capacity_kwh"]=min(cap,before)
        args=SimpleNamespace(anfahrt_m=scenario.distance,einsatz_s=scenario.work_window,ueberlappung=scenario.overlap,altanteil=scenario.old_share,rest_m2=remaining)
        try:r=route([row],terms.pulse,active,args,on_foot=on_foot,energy_free_players=free)
        except ValueError:continue
        if r.area<=0 or (not free and r.energy>before+1e-8):continue
        travel_work=r.cycle_s-r.charge_s
        if travel_work<=0 or not math.isfinite(travel_work):continue
        when=clock+travel_work; stocked=replace(storage)
        stocked.advance(cfg,s,campaign.day,clock,when)
        paid=stored=cost=0.
        if not free:
            need=min(cap,max(0.,cap-before+r.energy)); stored=0.
            if mode.storage and s.storage_vehicle_service and stocked.owned and stocked.panel:
                # Current native source has one typed parked/unseated vehicle
                # consumer. Reserve only energy already generated/stored on return.
                stored=stocked.deliver(need)
                if stored>0:
                    dt=3600*stored/min(cfg.source_kw,row["charge_kw"])
                    stocked.advance(cfg,s,campaign.day,when,when+dt);when+=dt
            paid=max(0.,need-stored); cost=paid*row["price_per_kwh"]
            dt=3600*paid/row["charge_kw"]
            stocked.advance(cfg,s,campaign.day,when,when+dt); when+=dt
        elapsed=when-clock; income=r.area*terms.forest.income-cost
        if elapsed<=0 or when>horizon or income<0 or cost>balance+r.area*terms.forest.income+1e-8:continue
        rate=Rate("fleet:"+raw["id"],r.area/elapsed,cost/elapsed,r.energy/elapsed,income/elapsed)
        if rate.income_s>hand.income_s+1e-12 and (best is None or rate.income_s>best[0].income_s):
            best=(rate,elapsed,r.area,r.energy,cost,paid,stored,stocked,raw["id"],cap)
    return best


def run_current(terms,campaign,mode,scenario,seed,players,strategy):
    if type(seed) is not int or players not in (1,2) or strategy not in CURRENT_STRATEGIES:
        raise ValueError("Invalid current career comparison")
    cfg=terms.industry
    if cfg is None:raise ValueError("Current profiles require load_terms(..., current=True)")
    s=scenario.current;s.validate(cfg)
    p=terms.forest;free=p.energy_free_players
    if cfg.energy_free_players!=free:raise ValueError("Foreign robot/fleet energy policy")
    if blocker:=capability(mode,campaign,scenario,players,energy_free_players=free)["blocked_mode"]:raise ValueError(blocker)
    active=random.Random(seed).uniform(scenario.duty-scenario.jitter,scenario.duty+scenario.jitter)
    state=State();spent=p.tools[0].price;cost=kwh=area=clock=0.;charged_paid=charged_solar=robot_kwh=0.
    storage=Storage();gas=pipe=jetpack=False;robots={};batteries={};cycles=power_events=0
    horizon=scenario.hours*3600; pending=None
    balance=lambda:p.start+area*p.income-spent-cost
    def power_plan():
        source=storage if not free or (mode.storage and power_events<MAX_CURRENT_ROBOT_POWER_EVENTS) else Storage()
        return plan_robot_power(cfg,s,source,robots)
    def current_rate():
        hand=current_hand_rate(terms,campaign,state,mode,scenario,players,active)
        power=power_plan()
        extra=sum(j.rate(s)*power.fractions[key] for key,j in robots.items())
        return replace(hand,key=hand.key+("+robot" if extra else ""),area_s=hand.area_s+extra,
                       income_s=(hand.area_s+extra)*p.income,kwh_s=power.granted_kw/3600.)
    def options():return current_candidates(terms,campaign,mode,state,scenario,players,storage,gas,pipe,robots,jetpack)
    def choose_next():return current_choose(terms,campaign,mode,state,scenario,players,active,strategy,options())
    events=[{"kind":"tool","key":"atem","level":0,"price":spent,"time_s":0.,"area_m2":0.,"balance":balance(),"rate":asdict(current_rate())}]
    last=current_rate()
    # Bounded by real catalogue, explicit finite robot assignments and an
    # explicit modeled route budget. The tail after cycle budget stays on foot.
    max_events=100+6*s.robot_jobs_per_kind+MAX_CURRENT_FLEET_CYCLES+(MAX_CURRENT_ROBOT_POWER_EVENTS if free else 0)
    for _ in range(max_events):
        if clock>=horizon-1e-8 or area>=scenario.goal-1e-8:break
        next_buy=choose_next(); hand=current_rate()
        if next_buy is not None and balance()+8*math.ulp(max(1.,abs(area*p.income),spent,cost,next_buy.price))>=next_buy.price:
            spent+=next_buy.price
            if next_buy.kind in ("tool","research","fleet","station"):
                state=apply(state,next_buy)
                if next_buy.kind=="fleet" and not free:batteries[next_buy.key]=terms.fleet_rows[state.fleet_count-1]["capacity_kwh"]
            elif next_buy.kind=="robot":robots[next_buy.key]=RobotWork.start(next(r for r in cfg.robots if r.key==next_buy.key),s)
            elif next_buy.kind=="transport":jetpack=True
            elif next_buy.key=="gasanschluss":gas=True
            elif next_buy.key=="pipeline":pipe=True
            elif next_buy.key=="speicher":storage.owned=True
            elif next_buy.key=="solarzelle":storage.panel=True
            else:raise ValueError("Unknown current career purchase")
            last=current_rate()
            events.append({**asdict(next_buy),"time_s":clock,"area_m2":area,"balance":max(0.,balance()),"rate":asdict(last)})
            continue
        trip=current_fleet_cycle(terms,campaign,mode,state,scenario,players,active,storage,batteries,clock,balance(),scenario.goal-area,horizon,hand) if cycles<MAX_CURRENT_FLEET_CYCLES else None
        if trip is not None:
            last,dt,a,e,c,power_paid,power_solar,storage,key,cap=trip
            clock+=dt;area=min(scenario.goal,area+a);kwh+=e;cost+=c;charged_paid+=power_paid;charged_solar+=power_solar
            cycles+=1
            if not free:batteries[key]=cap
            continue
        if hand.area_s<=0 or hand.income_s<=0:raise ValueError("No positive current hand income")
        route_factor=campaign.curves[R].factor(state.rank(R))
        power=power_plan()
        boundary=min((r.time_to_boundary(s,route_factor)/power.fractions[key]
                      for key,r in robots.items() if power.fractions[key]>0.),default=math.inf)
        power_boundary=power.stock_until_s
        if free and mode.storage and power_events<MAX_CURRENT_ROBOT_POWER_EVENTS and power.demand_kw>0. and power.granted_kw==0.:
            power_boundary=storage.no_stock_window_s(cfg,s,campaign.day,clock)
        wait=max(0.,next_buy.price-balance())/hand.income_s if next_buy else math.inf
        dt=min(wait,boundary,power_boundary,(scenario.goal-area)/hand.area_s,horizon-clock)
        if not math.isfinite(dt) or dt<=0 or clock+dt==clock:raise ValueError("Current career event failed to advance")
        # Fund only with previously accepted stock. Solar arrives after this
        # elapsed interval, never borrowed in advance.
        requested=power.granted_kw*dt/3600.
        delivered=storage.deliver(requested) if free and requested>0. else 0.
        if requested>0. and abs(delivered-requested)>1e-10*max(1.,requested):
            raise ValueError("Robot forecast exceeded shared storage grant")
        ratio=min(1.,delivered/requested) if requested>0. else 1.
        new_robot=sum(r.advance(s,route_factor,dt*power.fractions[key]*(ratio if r.operating_demand_kw(s)>0. else 1.))
                      for key,r in robots.items())
        if free:
            robot_kwh+=delivered;kwh+=delivered;charged_solar+=delivered
            if power.demand_kw>0. and power_events<MAX_CURRENT_ROBOT_POWER_EVENTS:power_events+=1
        foot=current_hand_rate(terms,campaign,state,mode,scenario,players,active)
        area=min(scenario.goal,area+foot.area_s*dt+new_robot)
        storage.advance(cfg,s,campaign.day,clock,clock+dt);clock+=dt;last=hand
    else:raise ValueError("Current event budget exhausted")
    reason="goal" if area>=scenario.goal-1e-8 else "horizon"
    if reason!="goal" and (next_buy:=choose_next()) is not None:
        rate=current_rate();pending={**asdict(next_buy),"currency_gap":max(0.,next_buy.price-balance()),"wait_s":max(0.,next_buy.price-balance())/rate.income_s}
    tol=1e-7*max(1.,spent+cost+area)
    if (not all(map(math.isfinite,(area,clock,spent,cost,kwh,balance(),storage.stock,charged_paid,charged_solar))) or balance() < -tol
        or abs(storage.incoming-storage.delivered-storage.stock)>1e-7*max(1.,storage.incoming) or not 0<=storage.stock<=cfg.storage_kwh+1e-8
        or (free and (cost!=0. or charged_paid!=0. or batteries or kwh!=robot_kwh
                     or abs(storage.delivered-robot_kwh)>1e-7*max(1.,storage.delivered)))):
        raise ValueError("Invalid current-career resource ledger")
    return {"seed":seed,"players":players,"strategy":strategy,"active_fraction":active,"reason":reason,
            "area_m2":area,"time_s":clock,"purchase_spent":spent,"charging_spent":cost,"energy_kwh":kwh,
            "balance":max(0.,balance()),"events":events,"next_purchase":pending,"state":asdict(state),"last_rate":asdict(last),
            "current":{"host":mode.host,"guest_equipment":s.guest_equipment if mode.host and players==2 else None,
                "robot_new_area_m2":sum(r.area for r in robots.values()),"robots":[asdict(r) for r in robots.values()],
                "storage":asdict(storage),"solar_delivered_kwh":charged_solar,"tariff_delivered_kwh":charged_paid,
                "gas_connection":gas,"pipeline":pipe,"gas_capacity_l_s":cfg.gas_l_s if gas else 0.,"gas_delivered_l":0.,
                "jetpack_owned":jetpack,"whole_fleet_cycles":cycles,
                "fleet_cycle_budget_exhausted":cycles>=MAX_CURRENT_FLEET_CYCLES,
                **({"energy_free_players":True,"robot_energy_kwh":robot_kwh,"player_vehicle_energy_kwh":0.,
                    "robot_power_event_budget_exhausted":power_events>=MAX_CURRENT_ROBOT_POWER_EVENTS}
                   if free else {"fleet_battery_kwh":batteries})}}


def _time(rows,predicate):
    values=[v for r in rows if (v:=next((e["time_s"] for e in r["events"] if predicate(e)),None)) is not None]
    return {"count":len(values),"min_s":min(values) if values else None,"median_s":statistics.median(values) if values else None,"max_s":max(values) if values else None}

def _comparison(terms,campaign,mode,scenario,seeds,players,strategy,gate):
    size=terms.forest.planet_size
    base={"campaign":campaign.key,"mode":mode.key,"players":players,"strategy":strategy,
          "planet_size":size.key if size else "legacy_medium",
          "goal_m2":scenario.goal,"nominal_area_m2":terms.forest.nominal_area,
          "native_role_matches_source_contract":gate["native_role_matches_source_contract"]}
    if gate["blocked_mode"]:return {**base,"runs":0,"blocked_reason":gate["blocked_mode"]}
    runs=[run(terms,campaign,mode,scenario,s,players,strategy) for s in range(seeds)]
    median=lambda k:statistics.median(r[k] for r in runs)
    reached=[r["time_s"] for r in runs if r["reason"]=="goal"]
    median_area=median("area_m2")
    result={**base,"runs":seeds,"goal_reached":len(reached),
            "median_area_m2":median_area,"median_time_s":median("time_s"),"median_balance":median("balance"),
            "median_nominal_fraction":median_area/terms.forest.nominal_area,
            "goal_reached_time_s":{"min":min(reached),"median":statistics.median(reached),"max":max(reached)} if reached else None,
            "median_charging_spent":median("charging_spent"),"median_energy_kwh":median("energy_kwh"),
            "first_upgrade":_time(runs,lambda e:e["kind"]=="tool" and e["key"]!="atem"),
            "first_rank":_time(runs,lambda e:e["kind"]=="research"),
            "workshop":_time(runs,lambda e:e["kind"]=="station" and e["key"]=="workshop"),
            "hangar":_time(runs,lambda e:e["kind"]=="station" and e["key"]=="hangar"),
            "first_work_vehicle":_time(runs,lambda e:e["kind"]=="fleet" and e["key"]=="unimog"),
            "ufo":_time(runs,lambda e:e["kind"]=="fleet" and e["key"]=="ufo"),
            "median_last_rate_m2_s":statistics.median(r["last_rate"]["area_s"] for r in runs),"representative_seed0":runs[0]}
    if mode.current:
        result["current"]={"guest_equipment":gate["guest_equipment"],"median_robot_area_m2":statistics.median(r["current"]["robot_new_area_m2"] for r in runs),
            "median_solar_delivered_kwh":statistics.median(r["current"]["solar_delivered_kwh"] for r in runs),
            "median_tariff_delivered_kwh":statistics.median(r["current"]["tariff_delivered_kwh"] for r in runs),
            "first_robot":_time(runs,lambda e:e["kind"]=="robot"),"storage":_time(runs,lambda e:e["key"]=="speicher"),
            "solar":_time(runs,lambda e:e["key"]=="solarzelle"),"gas":_time(runs,lambda e:e["key"]=="gasanschluss"),
            "jetpack":_time(runs,lambda e:e["key"]=="jetpack"),"route_budget_runs":sum(r["current"]["fleet_cycle_budget_exhausted"] for r in runs)}
        if terms.forest.energy_free_players:
            result["current"].update(energy_free_players=True,
                median_robot_energy_kwh=statistics.median(r["current"]["robot_energy_kwh"] for r in runs),
                robot_power_budget_runs=sum(r["current"]["robot_power_event_budget_exhausted"] for r in runs))
    return result

def report(terms:Terms,scenario:Scenario,modes:tuple[str,...],seeds:int,*,receipts=None)->dict:
    scenario.validate(terms.forest)
    if not 1<=seeds<=10_000 or not modes or len(set(modes))!=len(modes) or any(m not in MODES for m in modes):raise ValueError("Use 1..10000 paired seeds and explicit supported modes")
    current=any(MODES[m].current for m in modes)
    if current:
        if terms.industry is None or terms.industry.energy_free_players!=terms.forest.energy_free_players:raise ValueError("Current modes require exact matching current supply terms")
        scenario.current.validate(terms.industry)
    gates=[];comparisons=[];tier_rows=[]
    for campaign in terms.campaigns:
        for m in modes:
            mode=MODES[m]
            for players in (1,2):
                gate=capability(mode,campaign,scenario,players,energy_free_players=terms.forest.energy_free_players);gates.append(gate)
                for strategy in CURRENT_STRATEGIES if mode.current else STRATEGIES:comparisons.append(_comparison(terms,campaign,mode,scenario,seeds,players,strategy,gate))
        for raw in terms.fleet_rows:
            for rank in (0,1,2,3):
                factor=campaign.curves[E].factor(rank);v=effective_fleet(raw,factor,energy_free_players=terms.forest.energy_free_players)
                tier_rows.append({"campaign":campaign.key,"tier":raw["id"],"engineering_rank":rank,"price":raw["price"],
                                  "travel_m_s":v["travel_speed_m_s"],
                                  "max_m2_s":raw["width_m"]*raw["work_speed_m_s"] if can_heat(raw) else 0.,"transport_only":not can_heat(raw),
                                  **({"energy_free_players":True} if terms.forest.energy_free_players else
                                     {"capacity_kwh":v["capacity_kwh"],"full_load_kw":v["drive_kw"]+v["heat_kw"]})})
    supported=[t for t in terms.forest.tools if t.direct or scenario.configured]
    tools=[{"key":t.key,"price":t.price,"max_average_m2_s":t.rate,"configured":not t.direct,
            "supported_in_scenario":t in supported,"price_per_nominal_rate":t.price/t.rate if t.rate>0 else None,
            "nominal_rank_zero_dominated_by":[o.key for o in supported if o.key!=t.key and o.price<=t.price and o.rate>=t.rate
                and (o.price<t.price or o.rate>t.rate)] if t in supported else []} for t in terms.forest.tools]
    result={"schema":"forest-career-forecast/1","status":"uncalibrated_conditional_model_not_native_proof",
            "balance_sha256":terms.forest.digest,"campaigns":[{"key":c.key,"profile_id":c.profile_id,"sha256":c.digest,"day":c.day} for c in terms.campaigns],
            "assumptions":{**asdict(scenario),"paired_seeds_per_comparison":seeds,"credit_euros_per_new_m2":terms.forest.income,
                           "initial_currency":terms.forest.start,"no_story_bonus":True,"no_free_automation":True,"same_team_hypothetical_wallet":True,
                           "energy_free_players":terms.forest.energy_free_players},
            "limitations":["All results conditional forecasts, not actual save, game, receipt or native test evidence.",
                "Tool-earning continuous; configured offer averages true source pulse area/cadence, no fake flight/target/impact physics.",
                "Fleet uses existing E275 modeled discrete route pulses and return reserve; career averages complete charge cycles and costs, no free energy.",
                "Research changes only actual terms: ordinary vs plasma once; Engineering capacity/consumption, not area/speed. Sensor/robot ranks do not mint income.",
                "Actual site/scene/story/access/coop/repair/robot/utility geometry, regional frost and payout bonuses not modeled. Optional paid station has no invented income benefit.",
                "Solo-only selected normal/industry modes with two players are counterfactual, never admitted native vehicle authority.",
                "No simulated robot/storage progression or second planet. G-Klasse/Cessna are transport under current tracked terms.",
                "Goals are hypothetical new m2, not calculated walkable world or finished village. Receipt samples are user/QA-supplied, shown separately."],
            "selected_world":size_metadata(terms.forest,scenario.goal),
            "capabilities":gates,"tool_terms":tools,"fleet_terms":tier_rows,"comparisons":comparisons,"receipt_samples":[]}
    if terms.forest.energy_free_players:
        result["limitations"][2]="E288 route pulses and area unchanged; the bounded work window and reposition legs have zero player vehicle energy, tariff or charging cost."
        result["limitations"][3]="Engineering battery factors no longer alter E288 vehicle terms. Other research retains actual admitted source effects."
    current_args=result["assumptions"].pop("current")
    if current:
        result["current_conditional_profiles"]={"schema":"forest-career-current/1","assumptions":current_args,"terms":asdict(terms.industry),
            "status":"source_only_no_actual_receipts","fleet_cycle_budget":MAX_CURRENT_FLEET_CYCLES}
        result["limitations"][6]="Historical modes have no robot/storage progression; current modes add separately labelled conditional models. G-Klasse/Cessna are transport under current tracked terms."
        result["limitations"].extend([
            "Current models explicitly use balancing campaign source; V7 is local Solo, V15 Host with optional Host Fleet; duo begins connected, so no new buildings/reveals and no co-op robots.",
            "Guest Hauch/V9-direct/V10-all14 are explicit independent hypothetical accepted equipment policies, not proof of actual selected equipment or a wire run.",
            "Current robot forecast uses at most one paid robot per kind, bounded manually reassigned fresh patches, explicit permit/fresh share, travel only Robotics bonus, no energy or gas conversion; no work during modeled Fleet trips/charging. Paid area still only conditional.",
            "Current solar uses actual frozen day incidence at explicitly assumed coordinates, accepted capped stock and overflow. Actual paid storage starts empty; only preexisting return-site stock can fund serial parked Solo vehicle charging, never a Guest or gas consumer. Remaining charge uses tracked tariff, no passive EUR generation.",
            "Current full fleet cycle is conservative: no partial-cycle payout at horizon, real initial base battery, reserve and top-up cost even after researched capacity increases; only whole return+recharge cycles up to explicit bound, then hand work. Hand purchases and robot retask time are modeled, not actual route/scene proof.",
            "Current conditional site assumptions include dry/ready original access, paid terrain/route witnesses not simulated. Gas discovery requires explicit hypothetical site within scanner range, one source/link only, zero delivery and zero cash benefit. Jetpack is transport milestone without heat or assumed travel benefit.",
            "Legacy /1 empirical receipt samples cannot be attached to these new current role/capability forecasts until a separate actual matching observation schema is defined."])
    if current and terms.forest.energy_free_players:
        current_args.pop("storage_vehicle_service",None)
        result["current_conditional_profiles"]["robot_power_event_budget"]=MAX_CURRENT_ROBOT_POWER_EVENTS
        result["limitations"][-5:] = [
            "E288 robot forecast: one paid robot per kind, bounded fresh routes; approach/work paid from existing storage at configured kW and shared source cap. Unfunded work pauses; manual retask is not powered. No actual receipt or co-op grant proof.",
            "Solar uses actual frozen day incidence at explicitly assumed coordinates. Paid capped storage accepts only elapsed generation; operating grants precede new generation. Zero player vehicle withdrawals, no tariff; empty/polar-night storage cannot power a robot. Site and generation windows are conservative scenarios.",
            "E288 modeled whole vehicle travel/work windows do not require a battery or charge stop; no partial-cycle payout at horizon, no robot work during the driver's modeled route. Explicit event budgets bound the forecast, not game operation.",
            "Gas conversion is not modeled by the selected comparison modes; gas connection/pipeline are hypothetical milestones without invented kWh or cash benefit. Actual generator-linked supply and native admission require separate shared QA. Jetpack remains separate transport.",
            "Legacy /1 empirical receipt samples cannot be attached to these current role/capability forecasts until a matching observation schema is defined."]
    if terms.forest.planet_size is not None:
        # The existing career mode models preserve their exact previous
        # conditional rules; they aren't proof the new selected E289
        # Generator Solo / V17 candidate route is running those conditions.
        for row in (*gates,*comparisons):
            row["source_role_matches_existing_model"]=row["native_role_matches_source_contract"]
            row["native_role_matches_source_contract"]=False
        result["limitations"].append("Selected E289 geometry is evaluated with identical prior career-mode rates, fixed travel/work windows and the explicitly bounded paid-robot assumptions; no claim that the old modeled role is admitted in a new-size native world. No new terrain generation or longer travel is invented.")
    if receipts is not None:result["receipt_samples"]=validate_receipts(receipts,result)
    return result

def report_world_sizes(terms:tuple[Terms,...],scenario:Scenario,modes:tuple[str,...],seeds:int,
                       *,goal_fraction:float|None=None)->dict:
    # Each supplied catalogue uses one exact frozen selected geometry, and
    # every other modeled input must be identical. This is a paired cohort
    # comparison, not separate price profiles or difficulty settings.
    if len(terms)!=3 or tuple(t.forest.planet_size.key if t.forest.planet_size else None for t in terms)!=PLANET_SIZES:
        raise ProfileError("Compare exactly the three validated selected world profiles")
    first=terms[0]
    for t in terms[1:]:
        if (t.forest.digest!=first.forest.digest or t.campaigns!=first.campaigns or
            t.fleet_rows!=first.fleet_rows or t.pulse!=first.pulse or t.industry!=first.industry or
            t.forest.tools!=first.forest.tools or t.forest.fleet!=first.forest.fleet or
            t.forest.robots!=first.forest.robots or t.forest.income!=first.forest.income or
            t.forest.start!=first.forest.start or t.forest.energy_free_players!=first.forest.energy_free_players):
            raise ProfileError("Different balancing inputs during selected size comparison")
    goals=[size_goal(t.forest,goal_m2=scenario.goal if goal_fraction is None else None,
                    goal_fraction=goal_fraction) for t in terms]
    worlds=[report(t,replace(scenario,goal=goal),modes,seeds) for t,goal in zip(terms,goals)]
    result={**worlds[1],"schema":"forest-career-size-comparison/1",
            "assumptions":{**worlds[1]["assumptions"],"goal":scenario.goal if goal_fraction is None else None,
                           "goal_basis":"same_absolute_m2" if goal_fraction is None else "same_nominal_fraction",
                           "goal_fraction":goal_fraction},
            "selected_world":None,"world_sizes":[r["selected_world"] for r in worlds],
            "comparisons":[row for r in worlds for row in r["comparisons"]]}
    result["limitations"]=[*result["limitations"],"The same seeds, rules, actual source prices and duty/overlap assumptions are reused across sizes. Goal-reached times are reported only for runs that completed the scenario; other runs are horizon-censored, not claimed completion times. The area denominator is a nominal sphere, not actual clearable land."]
    return result

def validate_receipts(raw,result):
    """Optional caller-provided measured observations; no self-attested PASS."""
    if not isinstance(raw,dict) or raw.get("schema")!="forest-career-receipts/1" or not isinstance(raw.get("samples"),list) or len(raw["samples"])>1000:raise ValueError("Invalid receipt sample envelope")
    selected=result.get("selected_world")
    if raw["samples"] and (result.get("world_sizes") or (selected and selected.get("geometry",{}).get("version") is not None)):
        raise ValueError("Legacy /1 receipt schema has no exact selected world-size binding")
    campaigns={c["sha256"]:c["key"] for c in result["campaigns"]};out=[]
    scope={(r["mode"],r["campaign"],r["players"]) for r in result["comparisons"] if r["runs"] and r["native_role_matches_source_contract"] and not MODES[r["mode"]].current}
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
        if result["assumptions"].get("energy_free_players",False) and charge!=0.:raise ValueError("Foreign historical vehicle charging receipt in E288 scenario")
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
<main><h1>Eisplanet Career Lab</h1><p>m2-Fortschritt · echte eingefrorene Angebotswerte · reproduzierbare Szenarien</p><div class="notice" id="status"></div><h2>Planetengrößen und Modellziele</h2><section class="scroll" id="worldsizes"></section><div class="filters" id="filters"></div><h2>Vergleiche</h2><section class="grid" id="cards"></section><h2>Repraesentativer Seed 0</h2><section id="timeline" class="scroll"></section><h2>Strukturelle Voraussetzungen</h2><section id="gates"></section><h2>Werkzeug-Angebote / nominale Vergleichswerte</h2><section class="scroll" id="tools"></section><h2>Fahrzeug-Tiers und Maschinenforschung</h2><section class="scroll" id="tiers"></section><h2>Separate Receipt-Beobachtungen</h2><section id="observed"></section><h2>Annahmen und Grenzen</h2><ul id="limits"></ul></main>
<script id="data" type="application/json">__CAREER_DATA__</script><script>
const d=JSON.parse(document.getElementById('data').textContent), $=x=>document.getElementById(x), nf=new Intl.NumberFormat('de-DE',{maximumFractionDigits:2});
function el(tag,txt){let e=document.createElement(tag);if(txt!==undefined)e.textContent=txt;return e}function num(n){return n==null?'—':nf.format(n)}function time(n){return n==null?'—':num(n/60)+' min'}
$('status').textContent='Nur konditioniertes Modell, KEINE native Abnahme. '+(d.assumptions.assume_site_access?'Standortfreigaben hypothetisch angenommen.':'Physische Standortfreigaben nicht angenommen.')+' '+d.assumptions.paired_seeds_per_comparison+' gepaarte Seeds je Vergleich.';
const filters=['planet_size','campaign','mode','players','strategy'];let choices={};for(const k of filters){let l=el('label',({planet_size:'Planet',campaign:'Profil',mode:'Modus',players:'Team',strategy:'Strategie'})[k]),s=el('select');s.append(new Option('Alle',''));for(const v of [...new Set(d.comparisons.map(r=>String(r[k])))])s.append(new Option(v,v));s.onchange=render;choices[k]=s;l.append(s);$('filters').append(l)}
function match(r,keys){return keys.every(k=>!choices[k].value||String(r[k])===choices[k].value)}function table(container,headers,rows){let t=el('table'),h=el('thead'),tr=el('tr');headers.forEach(x=>tr.append(el('th',x)));h.append(tr);t.append(h);let b=el('tbody');for(const r of rows){let tr=el('tr');r.forEach(x=>tr.append(el('td',x)));b.append(tr)}t.append(b);container.append(t)}
let selected=null;function render(){const rows=d.comparisons.filter(r=>match(r,filters));$('cards').replaceChildren();for(const r of rows){let a=el('article');a.append(el('strong',r.planet_size+' / '+r.campaign+' / '+r.mode+' / '+r.players+'P / '+r.strategy));if(!r.runs){a.append(el('p',r.blocked_reason));$('cards').append(a);continue}a.append(el('p',num(r.median_area_m2)+' / '+num(r.goal_m2)+' m2 · '+num(r.goal_reached)+' / '+r.runs+' Ziel'),el('p',num(100*r.median_nominal_fraction)+' % nominal · Zielzeit (erreicht) '+time(r.goal_reached_time_s?.median)));let bar=el('div');bar.className='bar';bar.style.width=(100*r.goal_reached/r.runs)+'%';a.append(bar);a.append(el('p','Erster Kauf '+time(r.first_upgrade.median_s)+' · Werkstatt '+time(r.workshop.median_s)),el('p','Unimog '+time(r.first_work_vehicle.median_s)+' · UFO '+time(r.ufo.median_s)),el('small',r.native_role_matches_source_contract?'Quellrollen stimmen; Pruefung offen':'Rollenvergleich nur hypothetisch'));if(r.current)a.append(el('p','Roboter '+num(r.current.median_robot_area_m2)+' m2'+(r.current.energy_free_players?' · Roboterstrom '+num(r.current.median_robot_energy_kwh)+' kWh':' · Solar an Fahrzeug '+num(r.current.median_solar_delivered_kwh)+' kWh')),el('p','Erster Roboter '+time(r.current.first_robot.median_s)+' · Speicher '+time(r.current.storage.median_s)+' · Jetpack '+time(r.current.jetpack.median_s)));let b=el('button','Seed 0 ansehen');b.onclick=()=>{selected=r;timeline()};a.append(b);$('cards').append(a)}if(!rows.includes(selected)||!selected?.runs)selected=rows.find(r=>r.runs);timeline();$('gates').replaceChildren();for(const g of d.capabilities.filter(r=>match(r,['campaign','mode','players']))){let a=el('article');a.className='scroll';a.append(el('strong',g.campaign+' / '+g.mode+' / '+g.players+'P'),el('p',g.role_note));if('paid_topology_allowed' in g)a.append(el('p','Neue Topologie '+(g.paid_topology_allowed?'bedingt moeglich':'gesperrt')+' · Gast-Ausstattung '+(g.guest_equipment||'-')+(g.energy_free_players?' · Roboterstrom '+(g.robot_power_modelled?'bedingt':'nicht aktiv'):' · Speicherladung '+(g.storage_charge_modelled?'bedingt':'nicht aktiv'))+' · Roboter '+(g.robot_income_modelled?'bedingt':'kein lokaler Owner')));table(a,['Rang','Preis','Faktor','Voraussetzung oder Blocker'],g.ranks.map(r=>[r.track+':'+r.level,num(r.price),num(r.factor),r.blocked_reason||r.prerequisites.join(', ')||'Zusätzlich tatsächlicher Standort']));table(a,['Station','Preis','Voraussetzung'],g.station.map(r=>[r.key,num(r.price),r.blocked_reason||r.prerequisite]));$('gates').append(a)}$('tiers').replaceChildren();table($('tiers'),d.assumptions.energy_free_players?['Profil','Tier','Rang','Preis','max. m2/s']:['Profil','Tier','Rang','Preis','kWh','kW','max. m2/s'],d.fleet_terms.filter(r=>match(r,['campaign'])).map(r=>d.assumptions.energy_free_players?[r.campaign,r.tier,r.engineering_rank,num(r.price),num(r.max_m2_s)]:[r.campaign,r.tier,r.engineering_rank,num(r.price),num(r.capacity_kwh),num(r.full_load_kw),num(r.max_m2_s)]));$('observed').replaceChildren();let obs=d.receipt_samples.filter(r=>match(r,['campaign','mode','players']));if(obs.length)table($('observed'),['Commit','Profil/Modus','m2/s','Netto EUR/s','Beleg'],obs.map(r=>[r.commit,r.campaign+'/'+r.mode,num(r.measured_m2_s),num(r.measured_net_eur_s),r.evidence]));else $('observed').append(el('p','Keine passenden gelieferten realen Messbelege.'))}
function timeline(){$('timeline').replaceChildren();if(!selected)return;let r=selected.representative_seed0;let a=el('article');a.append(el('strong',selected.planet_size+' / '+selected.campaign+' / '+selected.mode+' / '+selected.strategy),el('p','Ende: '+num(r.area_m2)+' / '+num(selected.goal_m2)+' m2 · '+time(r.time_s)+' · '+num(r.balance)+' EUR'));table(a,['Aktion','Preis EUR','Zeit','m2','Guthaben EUR','Modell m2/s'],r.events.map(e=>[e.kind+' '+e.key+(e.level?':'+e.level:''),num(e.price),time(e.time_s),num(e.area_m2),num(e.balance),num(e.rate.area_s)]));if(r.next_purchase)a.append(el('p','Offen: '+r.next_purchase.key+' · '+num(r.next_purchase.currency_gap)+' EUR · '+time(r.next_purchase.wait_s)+' bei Modelltempo'));if(r.current){let x=r.current;a.append(el('p','Bedingtes aktuelles Profil: '+(x.host?'Host':'Solo')+(x.guest_equipment?' · Gast '+x.guest_equipment:'')+' · '+num(x.whole_fleet_cycles)+' vollstaendige Fahrzyklen'),el('p','Roboter '+num(x.robot_new_area_m2)+' m2 · Speicher '+num(x.storage.stock)+' kWh'+(x.energy_free_players?' · Roboterstrom '+num(x.robot_energy_kwh)+' kWh':' · Solarstrom '+num(x.solar_delivered_kwh)+' kWh · Tarif '+num(x.tariff_delivered_kwh)+' kWh')),el('p','Gas: '+num(x.gas_capacity_l_s)+' l/s Nennkapazitaet, keine simulierte Abgabe / Einnahme. Jetpack '+(x.jetpack_owned?'gekauft':'nicht gekauft')+'.'));if(x.fleet_cycle_budget_exhausted)a.append(el('p','Modellgrenze fuer Fahrzyklen erreicht; danach Handarbeit.'));if(x.robot_power_event_budget_exhausted)a.append(el('p','Modellgrenze fuer Roboterstrom-Ereignisse erreicht; kein zusaetzlicher Roboterertrag.'))}$('timeline').append(a)}
const worlds=d.world_sizes||[d.selected_world].filter(Boolean);if(worlds.length){table($('worldsizes'),['Planet','Durchmesser km','Nominalfläche km²','Modellziel m²','Nominalziel %','Ideale Werkzeug-Stunden','Ideale Fahrzeug-Stunden','Ideale Roboterpaar-Stunden'],worlds.map(w=>[w.planet_size,num(w.geometry.diameter_m==null?null:w.geometry.diameter_m/1000),num(w.nominal_area_m2/1e6),num(w.goal_m2),num(100*w.goal_nominal_fraction),...w.fixed_rate_references.map(r=>num(r.ideal_hours_for_goal))]));$('worldsizes').append(el('p',worlds[0].reference_note))}table($('tools'),['Werkzeug','Preis','Max. mittlere m2/s','Preis / nominale Rate','Nominal dominiert durch'],d.tool_terms.map(t=>[t.key,num(t.price),num(t.max_average_m2_s),num(t.price_per_nominal_rate),t.supported_in_scenario?t.nominal_rank_zero_dominated_by.join(', '):'Nicht aktiviert']));for(const x of d.limitations)$('limits').append(el('li',x));render();</script></html>"""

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
    cli.add_argument("--planet-size",choices=(*PLANET_SIZES,"all"),default="medium")
    goals=cli.add_mutually_exclusive_group()
    goals.add_argument("--goal-m2",type=float)
    goals.add_argument("--goal-fraction",type=float,help="Fraction of theoretical nominal world; not measured walkable terrain")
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
    cli.add_argument("--guest-equipment",choices=GUEST_EQUIPMENT,default="hauch",help="Current V15 only, independent explicit guest selection")
    cli.add_argument("--robot-jobs",type=int,default=4)
    cli.add_argument("--robot-permit",type=float,default=.75)
    cli.add_argument("--robot-fresh",type=float,default=.65)
    cli.add_argument("--robot-approach-m",type=float,default=10.)
    cli.add_argument("--robot-retask-s",type=float,default=15.)
    cli.add_argument("--assume-gas-site",action="store_true",help="Explicit conditional validated site; never a discovery proof")
    cli.add_argument("--gas-site-distance-m",type=float,default=20.)
    cli.add_argument("--pipe-length-m",type=float,default=10.)
    cli.add_argument("--solar-link-m",type=float,default=10.)
    cli.add_argument("--solar-lat-deg",type=float,default=0.)
    cli.add_argument("--solar-longitude-deg",type=float,default=0.)
    cli.add_argument("--no-storage-vehicle-service",action="store_true")
    cli.add_argument("--receipts",type=Path)
    cli.add_argument("--html",type=Path,help="Write explicitly requested offline report in addition to JSON stdout")
    a=cli.parse_args(argv)
    try:
        modes=tuple(a.mode or ("normal_station",));current=any(MODES[m].current for m in modes)
        campaigns=tuple(a.campaign or (("balancing",) if current else CAMPAIGNS))
        selected_sizes=PLANET_SIZES if a.planet_size=="all" else (a.planet_size,)
        profiles=tuple(load_terms(a.profile,campaigns,current=current,planet_size=size) for size in selected_sizes)
        source=IndustryScenario(a.guest_equipment,a.robot_jobs,a.robot_permit,a.robot_fresh,a.robot_approach_m,a.robot_retask_s,a.assume_gas_site,
            a.gas_site_distance_m,a.pipe_length_m,a.solar_link_m,a.solar_lat_deg,a.solar_longitude_deg,not a.no_storage_vehicle_service)
        absolute=a.goal_m2 if a.goal_m2 is not None else (100000. if a.goal_fraction is None else None)
        goal=size_goal(profiles[0].forest,goal_m2=absolute,goal_fraction=a.goal_fraction)
        scenario=Scenario(goal,a.hours,a.duty,a.jitter,a.overlap,not a.direct_only,not a.no_assumed_site_access,a.distance_m,a.work_window_s,a.old_share,a.walk_m_s,source)
        measured=json.loads(a.receipts.read_text(encoding="utf-8")) if a.receipts else None
        if a.planet_size=="all":
            if measured is not None:raise ValueError("Legacy /1 observations cannot be used in a three-size comparison")
            result=report_world_sizes(profiles,scenario,modes,a.seeds,goal_fraction=a.goal_fraction)
        else:
            result=report(profiles[0],scenario,modes,a.seeds,receipts=measured)
        if a.html:a.html.write_text(render_html(result),encoding="utf-8",newline="\n")
    except (OSError,ValueError,TypeError,ProfileError) as e:cli.error(str(e))
    print(json.dumps(result,ensure_ascii=False,indent=2,allow_nan=False))

if __name__=="__main__":main()
