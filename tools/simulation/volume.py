"""E194: volumetric economy estimates, not the E192/E193 area model.

Uses the read-only E111 thermal formulas and frozen material profiles.
CLI emits deterministic JSON; no game-side writes or artificial playtest data.
"""
from __future__ import annotations

import argparse
from dataclasses import dataclass, asdict
from copy import deepcopy
import hashlib
import json
import math
from pathlib import Path
import random
import sys
import tomllib

sys.dont_write_bytecode = True
from progression import ProfileError, number, table
from balancing import DATEI, feldzahl, rund_positiv, volumen_waermeraten, wirkungsgrad

ROOT = Path(__file__).resolve().parents[2]
PROFILE_DIR = Path(__file__).with_name("volume_profiles")
FROZEN_E111_PROFILE = PROFILE_DIR / "e111-frozen-balancing.toml"
IDS = ("schnee", "eis", "gletschereis", "blaueis", "schwarzeis",
       "kristalleis", "uralt_eis", "alien_eis")
TICK_HZ = 30  # Rust session::TICK_HZ; benchmarks only
EPS = 1e-10


@dataclass(frozen=True)
class Material:
    key: str
    heat: float
    tariff: float
    efficiency: dict[str, float]


@dataclass(frozen=True)
class Tool:
    key: str
    family: str
    price: float
    heat_s: float
    interval: float | None = None

    def heat_pulse(self) -> float:
        if self.interval is None:
            raise ProfileError(f"{self.key}: no discrete pulse")
        return self.heat_s * self.interval


class Model:
    def __init__(self, data: dict, digest: str, lf_digest=None):
        self.data = deepcopy(data)
        self.digest = digest
        self.lf_digest = lf_digest or digest
        ice, eco, world = (table(data, k) for k in ("eisschichten", "wirtschaft", "welt"))
        m = table(ice, "materialien")
        self.materials = {}
        for key in IDS:
            row = table(m, key, "eisschichten.materialien")
            self.materials[key] = Material(
                key, number(row, "waerme_pro_m3", key),
                number(row, "erloes_pro_m3", key, zero=True),
                {family: wirkungsgrad(row, family) for family in
                 ("atem", "funke", "flamme", "lava", "plasma", "gasmaschine", "roboter")})
        self.tools = {k: Tool(k, family, number(data["werkzeuge"][k], "preis", k),
                              heat, data["werkzeuge"][k].get("intervall_s"))
                      for k, (family, heat) in volumen_waermeraten(data).items()}
        if set(self.tools) != set(data["werkzeuge"]):
            raise ProfileError("missing E100 tool profiles")
        self.start_money = number(eco, "startgeld", "wirtschaft", zero=True)
        if self.start_money < self.tools["atem"].price:
            raise ProfileError("startgeld cannot buy breath")
        self.threshold = number(world, "abschluss_prozent", "welt", maximum=100)/100
        self.base_bonus = number(eco, "bonus_grundwert", "wirtschaft", zero=True)
        self.bonus_step = number(eco, "bonus_anstieg", "wirtschaft", zero=True)
        self.rest_cap = number(ice, "rest_basis_erloes_pro_m3", "eisschichten", zero=True)
        self.pay_rest = ice["rest_bezahlen"]
        if type(self.pay_rest) is not bool:
            raise ProfileError("rest_bezahlen: boolean expected")
        if not math.isfinite(self.threshold) or self.threshold <= 0:
            raise ProfileError("invalid completion threshold")
        self.radius = number(world, "radius_m", "welt")
        self.field_area = 4*math.pi*self.radius**2 / feldzahl(
            4*math.pi*self.radius**2, number(world, "hex_ziel_m2", "welt"))
        self.start_layers = self.column_spec(ice["start"])
        self.deep_layers = self.column_spec(ice["tiefgletscher"])
        self.walk_speed = number(data["bewegung"], "gehtempo_m_pro_s", "bewegung")

    def column_spec(self, values):
        result = []
        for layer in values:
            key = layer["material"]
            if key not in self.materials:
                raise ProfileError(f"unknown layer {key}")
            mm = rund_positiv(number(layer, "dicke_m", key)*1000)
            if mm <= 0:
                raise ProfileError(f"zero mm {key}")
            result.append((key, mm/1000))
        if not result:
            raise ProfileError("empty layer specification")
        return result

    def compare_copy(self, material: str, multiplier: float):
        if material not in self.materials or not math.isfinite(multiplier) or multiplier < 0:
            raise ProfileError("invalid tariff comparison")
        d = deepcopy(self.data)
        d["eisschichten"]["materialien"][material]["erloes_pro_m3"] *= multiplier
        digest = hashlib.sha256(json.dumps(d, sort_keys=True, ensure_ascii=True).encode()).hexdigest()
        return Model(d, digest)

    def vehicle(self, key: str) -> tuple[Tool, float, float, float, float]:
        """Actual E100 family/rate on nominal lane width x speed; tank plus supply."""
        v = table(self.data["fahrzeuge"], key)
        supply = self.data["versorgung"]
        thermal = self.data["eisschichten"]["thermal"]
        family = "gasmaschine"
        # This model intentionally handles gas working vehicles only.
        if key not in ("unimog", "hovercraft"):
            raise ProfileError("unsupported vehicle supply path")
        width, velocity = v["breite_m"][0], v["tempo_m_pro_s"][0]
        if any(not isinstance(x,(int,float)) or not math.isfinite(x) or x<=0 for x in (width,velocity)):
            raise ProfileError("invalid vehicle lane dimensions")
        depth = number(thermal["maschinen_tiefe_m"],family,"maschinen_tiefe_m")
        ref = self.materials[thermal["referenzmaterial"]].heat
        heat = rund_positiv(width*velocity*depth*ref*1_000_000)/1_000_000
        return (Tool(key,family,number(v,"preis",key),heat), number(v,"tank_l",key),
                number(v,"gas_l_pro_s",key),number(supply,"gas_l_pro_s","versorgung"),velocity)


def load_model(path=DATEI) -> Model:
    raw = Path(path).read_bytes()
    return Model(tomllib.loads(raw.decode("utf-8-sig")), hashlib.sha256(raw).hexdigest(),
                 hashlib.sha256(raw.replace(b"\r\n", b"\n")).hexdigest())


class Field:
    """Finite column fronts. Each parcel represents a finite patch of parallel
    columns; upper layer must be paid in heat before a deeper layer can be hit.
    Not the native spherical voxel raster, no claim of E96 exact seed terrain.
    """
    def __init__(self, parcels):
        self.parcels = []
        for area,layers in parcels:
            if not math.isfinite(area) or area<=0 or not layers:
                raise ProfileError("invalid parcel area/layers")
            if any(k not in IDS or not math.isfinite(d) or d<=0 for k,d in layers):
                raise ProfileError("invalid parcel layer")
            self.parcels.append([[k,d*area] for k,d in layers])
        self.initial = sum(v for p in self.parcels for _, v in p)
        if not math.isfinite(self.initial) or self.initial <= 0:
            raise ProfileError("invalid field mass")
        self.direct = dict.fromkeys(IDS, 0.0)
        self.rest = dict.fromkeys(IDS, 0.0)
        self.done = False
        self.direct_money = self.auto_money = self.bonus = 0.

    def top_choices(self, tool, model):
        for i, stack in enumerate(self.parcels):
            if stack:
                m = model.materials[stack[0][0]]
                eta = m.efficiency[tool.family]
                if eta > 0:
                    yield (m.tariff*eta/m.heat, i, m, eta)

    def score(self, tool, model):
        if self.done:
            return 0.
        return tool.heat_s * max((x[0] for x in self.top_choices(tool, model)), default=-1.)

    def heat(self, model, family, swe, completed_fields, snow_capture=1.):
        """Continuous bounded E97/E101 approximation. Return only actual
        heat removed plus once-only capped rest and completion bonus.
        Unusable heat is lost at the blocked front, never melts deeper ice.
        """
        if self.done or swe <= EPS:
            return 0., 0.
        if not math.isfinite(snow_capture) or not 0<snow_capture<=1:
            raise ProfileError("invalid measured snow capture")
        money_before = self.direct_money+self.auto_money+self.bonus
        used = 0.
        tool = Tool("active", family, 0., 1.)
        while swe > EPS and not self.done:
            left_direct = max(0., self.initial*model.threshold-sum(self.direct.values()))
            if left_direct <= EPS:
                for p in self.parcels:
                    for m, v in p:
                        self.rest[m] += v
                        if model.pay_rest:
                            self.auto_money += v*min(model.rest_cap, model.materials[m].tariff)
                    p.clear()
                self.done = True
                self.bonus = model.base_bonus+model.bonus_step*completed_fields
                break
            choices = [(score*(snow_capture if mat.key=="schnee" else 1.),idx,mat,eta*(snow_capture if mat.key=="schnee" else 1.))
                       for score,idx,mat,eta in self.top_choices(tool,model)]
            if not choices:
                break
            _, idx, mat, efficiency = max(choices, key=lambda x:(x[0], -x[1]))
            stack = self.parcels[idx]
            v = min(stack[0][1], swe*efficiency/mat.heat, left_direct)
            need = v*mat.heat/efficiency
            swe = max(0., swe-need)
            used += need
            self.direct[mat.key] += v
            self.direct_money += v*mat.tariff
            stack[0][1] -= v
            if stack[0][1] <= EPS:
                stack.pop(0)
            # Finish immediately even when the last joule hits the threshold.
            if self.initial*model.threshold-sum(self.direct.values()) <= EPS:
                for p in self.parcels:
                    for m, amount in p:
                        self.rest[m] += amount
                        if model.pay_rest:
                            self.auto_money += amount*min(model.rest_cap, model.materials[m].tariff)
                    p.clear()
                self.done = True
                self.bonus = model.base_bonus+model.bonus_step*completed_fields
        return self.direct_money+self.auto_money+self.bonus-money_before, used


def controlled(model, players, capture, *, max_seconds=300):
    """E111 controlled fresh-snow target protocol. The CPU reference uses
    distinct target discs with no route delay, starting at tick 0. Geometry
    capture factors fit measured direct volume/heat, not elapsed times.
    """
    if players not in (1, 2):
        raise ProfileError("controlled player count must be 1/2")
    snow = model.materials["schnee"]
    wallet = model.start_money-model.tools["atem"].price
    stages = []
    for key, next_key in (("atem","feuerstock"),("feuerstock","feuerzeug")):
        tool, next_tool = model.tools[key], model.tools[next_key]
        pulse_m3 = (tool.heat_pulse()*snow.efficiency[tool.family]/snow.heat
                    * capture.get(key, 1.))
        if pulse_m3 <= 0 or snow.tariff <= 0:
            stages.append({"purchase":next_key,"seconds":None,"blocker":"no snow income"})
            break
        income = volume = 0.
        pulses = 0
        while wallet+EPS < next_tool.price:
            tick = math.ceil(pulses*tool.interval*TICK_HZ)
            if tick/TICK_HZ >= max_seconds:
                break
            volume += players*pulse_m3
            new = players*pulse_m3*snow.tariff
            income += new
            wallet += new
            pulses += 1
        if wallet+EPS < next_tool.price:
            stages.append({"purchase":next_key,"seconds":None,"blocker":"test time limit"})
            break
        seconds = (math.ceil((pulses-1)*tool.interval*TICK_HZ)+1)/TICK_HZ if pulses else 0.
        wallet -= next_tool.price
        stages.append({"purchase":next_key,"seconds":seconds,"pulse_count":pulses*players,
                       "direct_m3":volume,"income":income,"balance":wallet})
    return stages


@dataclass(frozen=True)
class Settings:
    seed: int = 42
    players: int = 1
    seconds: float = 7200.
    strategy: str = "instant"
    activity: float = .84
    overlap: float = .12
    start_delay_s: float = 6.36
    shop_s: float = 1.0
    switch_s: float = .65
    route_m: float = 65.
    fields: int = 4
    supply_vehicle: str = "unimog"
    supply_available: bool = True
    pipe_m: float = 25.
    station_trip_m: float = 60. # one way; no simulated collision / pathfinding


def fields_for(model, cfg):
    """Explicit scenario columns, sampled from authored thickness limits.
    Distribution weights are NOT volume shares or actual E96 seed output.
    The RNG only varies authored sample thicknesses (not claimed native seeds).
    """
    rng = random.Random(cfg.seed)
    mat = model.data["eisschichten"]["materialien"]
    for i in range(cfg.fields):
        # The real starter cap is local, not an entire flat field.
        if i==0:
            frac = min(.8, math.pi*model.data["eisschichten"]["relief"]["start_korridor_radius_m"]**2/model.field_area)
        else:
            frac = 0.
        parcels=[]
        if frac>0:
            parcels.append((frac*model.field_area, model.start_layers))
        for zone in range(3):
            layers=[]
            for key, depth in model.deep_layers:
                p=mat[key]
                if zone==0 and key in IDS[4:]: continue
                if zone==1 and key in IDS[5:] and rng.random()>.35: continue
                d=min(p["dicke_max_m"],max(p["dicke_min_m"],depth*rng.uniform(.65,1.35)))
                layers.append((key,rund_positiv(d*1000)/1000))
            parcels.append(((1-frac)*model.field_area/3, layers))
        yield Field(parcels)


def simulate(model: Model, cfg: Settings, capture=None):
    """Finite-strata scenario for comparisons. Uses averaged heat rate over
    1s work slices (not the native 30Hz collision/route simulation).
    Explicit paid purchases and stationary supply; no free vehicle work.
    """
    if cfg.players not in (1,2) or cfg.strategy not in ("instant","save","automation","supply"):
        raise ProfileError("bad player count/strategy")
    if not math.isfinite(cfg.seconds) or cfg.seconds<=0 or type(cfg.fields)!=int or not 1<=cfg.fields<=128 or cfg.seconds>24*3600:
        raise ProfileError("bounded horizon/field count required")
    if not 0<cfg.activity<=1 or not 0<=cfg.overlap<1:
        raise ProfileError("invalid activity/overlap")
    if any(not math.isfinite(v) or v<0 for v in (cfg.start_delay_s,cfg.shop_s,cfg.switch_s,cfg.route_m,cfg.pipe_m,cfg.station_trip_m)):
        raise ProfileError("invalid downtime")
    capture=capture or {}
    fields=list(fields_for(model,cfg))
    tools=sorted(model.tools.values(),key=lambda z:(z.price,z.key))
    owned={"atem"}
    wallet=model.start_money-model.tools["atem"].price
    spent=model.tools["atem"].price
    t=0.;pause=cfg.start_delay_s;completed=0;index=0
    idle=0.;supply_s=0.;switches=0;reason=None
    milestones={"atem":0.}
    purchased_machine=False
    station=False
    fuel=gas_used=0.;gas_delivered=0.;refill_pending=False;refuel_remaining=0.;refuel_elapsed=0.
    machine,capacity,burn,delivery,travel_rate=model.vehicle(cfg.supply_vehicle)
    supply_cfg=model.data["versorgung"]
    station_cost=supply_cfg["gasanschluss_preis"]+cfg.pipe_m*supply_cfg["pipeline_preis_pro_m"]
    active="atem"
    while t < cfg.seconds-EPS and index<len(fields):
        dt=min(1.,cfg.seconds-t)
        t+=dt
        if pause>EPS:
            lost=min(pause,dt);pause-=lost;idle+=lost;dt-=lost
            if refill_pending:
                service=min(refuel_remaining,lost)
                refuel_remaining-=service;refuel_elapsed+=service
                if refuel_remaining<=EPS:
                    gas_delivered+=capacity;fuel=capacity;refill_pending=False
            if dt<=EPS:continue
        field=fields[index]
        # Automation strategy first unlocks all ordinary/rare material classes.
        eligible=[x for x in tools if x.key not in owned and x.price<=wallet+EPS]
        if cfg.strategy=="supply":
            eligible=[x for x in eligible if x.price<=27.]
        if cfg.strategy in ("automation","supply") and {"feuerstock","feuerzeug"}<=owned:
            if not purchased_machine and wallet+EPS>=machine.price:
                wallet-=machine.price;spent+=machine.price;fuel=capacity
                purchased_machine=True;milestones[machine.key]=t
                pause+=cfg.shop_s;idle+=dt;continue
            if purchased_machine and cfg.supply_available and not station and wallet+EPS>=station_cost:
                wallet-=station_cost;spent+=station_cost;station=True
                milestones["gasanschluss+pipeline"]=t;pause+=cfg.shop_s;idle+=dt;continue
            if not purchased_machine or cfg.supply_available and not station:
                eligible=[x for x in eligible if x.price<=27.]  # save towards paid machine/network
        if eligible:
            pick=eligible[0] if cfg.strategy=="instant" else max(eligible,key=lambda x:(field.score(x,model),-x.price,x.key))
            # Do not buy redundant tools unless they unlock a new family, or
            # offer increased rate on some supported material.
            if cfg.strategy=="save":
                eligible=[x for x in eligible if any(
                    x.heat_s*m.efficiency[x.family] > max(
                        model.tools[k].heat_s*m.efficiency[model.tools[k].family] for k in owned)+EPS
                    for m in model.materials.values())]
                pick=max(eligible,key=lambda x:(field.score(x,model),-x.price,x.key),default=None)
            if pick is not None:
                owned.add(pick.key);wallet-=pick.price;spent+=pick.price
                milestones[pick.key]=t;pause+=cfg.shop_s;idle+=dt;continue
        hand=max((model.tools[k] for k in sorted(owned)),key=lambda x:field.score(x,model))
        use_vehicle=purchased_machine and field.score(machine,model)>field.score(hand,model) and (fuel>EPS or station)
        tool=machine if use_vehicle else hand
        if tool.key!=active:
            active=tool.key;switches+=1;pause+=cfg.switch_s;idle+=dt;continue
        work=dt*cfg.activity
        idle+=dt-work
        if use_vehicle:
            if fuel<=EPS:
                # The actual station rate limits refuelling; no credit until
                # travel+station time has elapsed. Model one vehicle/driver.
                wait=2*cfg.station_trip_m/travel_rate+capacity/delivery
                pause+=wait;supply_s+=wait;refuel_remaining=wait;refill_pending=True
                idle+=work;continue
            vehicle_work=min(work,fuel/burn)
            used=vehicle_work*burn;fuel-=used;gas_used+=used
            money,_=field.heat(model,tool.family,tool.heat_s*vehicle_work,completed)
            wallet+=money
            # Other player remains on best hand tool. No double counting same stock.
            hand_work=work*(cfg.players-1)*(1-cfg.overlap)
            if hand_work>0 and not field.done:
                money,_=field.heat(model,hand.family,hand.heat_s*hand_work,completed,capture.get(hand.key,1.))
                wallet+=money
        else:
            heat=hand.heat_s*work*(1+(cfg.players-1)*(1-cfg.overlap))
            money,used=field.heat(model,hand.family,heat,completed,capture.get(hand.key,1.))
            wallet+=money
            if used<=EPS and not field.done:
                idle+=work
                reason="no accessible heat on current field with owned tools"
                # An alternative region is an explicit travel and different
                # finite field, not a bypass through a blocked material.
                alternate=next((j for j in range(index+1,len(fields)) if not fields[j].done and fields[j].score(hand,model)>0),None)
                if alternate is None:break
                fields[index],fields[alternate]=fields[alternate],fields[index]
                pause+=cfg.route_m/model.walk_speed
                continue
        if field.done:
            completed+=1;milestones[f"field_{completed}"]=t;index+=1
            pause+=cfg.route_m/model.walk_speed
    direct=sum(f.direct_money for f in fields);rest=sum(f.auto_money for f in fields);bonus=sum(f.bonus for f in fields)
    # No bonus paid twice; audit volume and money in the returned report.
    result={"settings":asdict(cfg),"profile_sha256":model.digest,"elapsed_s":t,"calibration_snow_capture":capture,
            "milestones_s":milestones,"cash":wallet,"spent":spent,
            "income":{"direct":direct,"rest":rest,"bonus":bonus,"total":direct+rest+bonus},
            "volume":{"initial_m3":sum(f.initial for f in fields),
                       "direct_by_material":{k:sum(f.direct[k] for f in fields) for k in IDS},
                       "maximum_completed_field_rest_fraction":max((sum(f.rest.values())/f.initial for f in fields if f.done),default=0.),
                       "rest_by_material":{k:sum(f.rest[k] for f in fields) for k in IDS}},
            "completed":completed,"switches":switches,"idle_s":idle,"refuel_trip_s_scheduled":supply_s,
            "refuel_trip_s_elapsed":refuel_elapsed,
            "supply":{"vehicle":machine.key if purchased_machine else None,"station":station,
                      "tank_l":fuel,"gas_used_l":gas_used,"station_delivery_l":gas_delivered,
                      "refill_pending":refill_pending},
            "blocker":reason}
    assert result["volume"]["maximum_completed_field_rest_fraction"]<=1-model.threshold+1e-8
    assert idle<=t+EPS
    assert refuel_elapsed<=supply_s+EPS
    assert math.isclose(wallet,model.start_money+direct+rest+bonus-spent,abs_tol=1e-5,rel_tol=1e-10)
    if purchased_machine:
        assert math.isclose(capacity+gas_delivered-gas_used,fuel,abs_tol=1e-6)
    return result


def compare(model, evidence, *, duration=7200.):
    # Compare measured outcomes only against the exact frozen profile.
    raw_match=evidence["balancing_sha256"].lower()==model.digest.lower()
    if not raw_match and evidence["balancing_lf_sha256"].lower()!=model.lf_digest.lower():
        raise ProfileError("reference profile SHA differs; use the frozen matching profile")
    doc=ROOT/evidence["cpu_reference"]
    native=ROOT/evidence["native_reference"]
    actual=json.loads(native.read_text(encoding="utf-8"))
    if not actual["mechanical_pass"] or not actual["wallet_exact"] or actual["balancing_sha256"].lower()!=evidence["balancing_sha256"].lower():
        raise ProfileError("native reference not verified / wrong profile")
    for key,path in (('cpu',doc),('native',native)):
        if hashlib.sha256(path.read_bytes().replace(b'\r\n',b'\n')).hexdigest()!=evidence[key+'_lf_sha256']:
            raise ProfileError(f"{key} evidence changed; re-audit the receipts")
    if not any(f"normal income {evidence['native_first_s']:.3f}s" in log for log in actual['native']):
        raise ProfileError("native first purchase not present in receipt")
    refs=evidence["controlled"]
    fit=refs[0]
    snow=model.materials["schnee"]
    capture={}
    for i,key in enumerate(("atem","feuerstock")):
        tool=model.tools[key]
        ms=fit["milestones"][i]
        ideal=ms["pulses"]*tool.heat_pulse()*snow.efficiency[tool.family]/snow.heat
        capture[key]=ms["income"]/snow.tariff/ideal
        if not 0<capture[key]<=1.:raise ProfileError("implausible calibration capture")
    comparisons=[]
    for ref in refs:
        measured=ref["milestones"]
        for label, factors in (("nominal",{}),("fit-capture",capture)):
            pred=controlled(model,ref["players"],factors)
            for i,(p,m) in enumerate(zip(pred,measured)):
                comparisons.append({"route":ref["name"],"role":ref["role"],"players":ref["players"],
                    "variant":label,"milestone":p["purchase"],"predicted_s":p["seconds"],"measured_s":m["seconds"],
                    "delta_s":p["seconds"]-m["seconds"],"delta_percent":100*(p["seconds"]/m["seconds"]-1),
                    "predicted_direct_m3":p["direct_m3"],"measured_income":m["income"],
                    "predicted_income":p["income"]})
    # Native route fitted from E111 measured walk/shops. Do not treat
    # reproducing two points on this same Solo run as an independent test.
    native_first=evidence["native_first_s"]
    native_second=actual["wallet"]["after_first_s"]
    predict=controlled(model,1,capture)
    native_overhead=[native_first-predict[0]["seconds"],native_second-predict[1]["seconds"]]
    for i,(p,m) in enumerate(zip(predict,(native_first,native_second))):
        for variant,overhead in (("controlled-only",0.),("solo-fit-overhead",native_overhead[i])):
            pred=p["seconds"]+overhead
            comparisons.append({"route":"native-solo-a1fe00d","role":"fit-only","players":1,"variant":variant,
                                "milestone":p["purchase"],"predicted_s":pred,"measured_s":m,"delta_s":pred-m,
                                "delta_percent":100*(pred/m-1)})
    # E111's rare-rest test uses a real disc touching neighbouring fields.
    # Its controlled target mass can be checked, but global direct income
    # and seconds cannot be compared to our single mean-face calculation.
    rr=evidence["controlled_rare_rest"]
    area=4*math.pi*rr["target_radius_m"]**2/rr["target_faces"]
    field=Field([(area,rr["layer_spec_m"])])
    field.heat(model,"flamme",100_000.,0)
    rare_check={"reference":rr,"target_only_predicted_alien_auto_m3":field.rest["alien_eis"],
                "alien_auto_m3_delta":field.rest["alien_eis"]-rr["measured_alien_auto_m3"],
                "target_only_auto_fraction":sum(field.rest.values())/field.initial,
                "target_only_bonus":field.bonus,
                "time_comparison":None,"scope":"target composition only; E111 disc reaches neighbouring fields, total native CPU heat/time not fitted"}
    overlay=evidence["comparison_copy"]
    altered=model.compare_copy(overlay["material"],overlay["multiplier"])
    simulations=[]
    for players in (1,2):
        for seed in (42,43,44):
            for strategy in ("instant","save","automation"):
                cfg=Settings(seed=seed,players=players,seconds=duration,strategy=strategy)
                a=simulate(model,cfg,capture);b=simulate(altered,cfg,capture)
                ma,mb=a["milestones_s"],b["milestones_s"]
                simulations.append({"baseline":a,"comparison":b,"cash_delta":b["cash"]-a["cash"],
                                    "income_delta":b["income"]["total"]-a["income"]["total"],
                                    "milestone_delta_s":{k:mb[k]-ma[k] if k in ma and k in mb else None for k in sorted(ma.keys()|mb.keys())}})
    supply_stress=[]
    for players in (1,2):
        for available in (False,True):
            cfg=Settings(seed=42,players=players,seconds=duration,strategy="supply",supply_available=available)
            supply_stress.append(simulate(model,cfg,capture))
    return {"schema":"eisplanet-volume/1","profile_sha256":model.digest,"native_profile_raw_match":raw_match,
            "supply_stress":supply_stress,"rare_rest_control":rare_check,
            "source_cpu":evidence["cpu_reference"],"source_native":evidence["native_reference"],
            "capture_factors":capture,"solo_fit_overhead_s":native_overhead,"comparisons":comparisons,
            "comparison_copy":overlay|{"derived_sha256":altered.digest},"runs":simulations,
            "native_duo_available":False,"limits":[
                "CPU Duo references E111 distinct scripted snow hits and snapshot parity, not native peer navigation or network latency.",
                "Native Solo fit uses same E111 route, not held-out native play; no human-regular Duo receipt available.",
                "Scenario RNG samples authored layered profiles, not exact E96 geometry/seeds; real 3D m3 and family resistance, no area-based currency.",
                "Scenario uses averaged work slices, explicit activity/overlap/path and one gas vehicle/station, no robotics, transport routing or solar/ship economy.",
                "Exact voxel/cell quantization and per-pulse overlap after benchmarks are approximated; continuous completion clamps to threshold, bounds auto rest.",
                "Separate exploratory comparison; no prices or gameplay changed."]}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--profile",help="read-only full balancing TOML; default frozen E111 for calibration, current game profile for scenario-only")
    parser.add_argument("--evidence",default=str(PROFILE_DIR/"baseline-e111.json"))
    parser.add_argument("--seconds",type=float,default=7200.)
    parser.add_argument("--scenario-only",action="store_true",help="unverified exploratory profile; no calibration claim")
    parser.add_argument("--players",type=int,choices=(1,2),default=1)
    parser.add_argument("--seed",type=int,default=42)
    parser.add_argument("--strategy",choices=("instant","save","automation","supply"),default="instant")
    parser.add_argument("--no-supply",action="store_true")
    parser.add_argument("--tariff",nargs=2,metavar=("MATERIAL","MULTIPLIER"),help="comparison copy; scenario-only")
    args=parser.parse_args()
    model=load_model(args.profile or (DATEI if args.scenario_only else FROZEN_E111_PROFILE))
    if args.scenario_only:
        cfg=Settings(seed=args.seed,players=args.players,seconds=args.seconds,strategy=args.strategy,supply_available=not args.no_supply)
        result={"schema":"eisplanet-volume/1","scope":"unverified scenario", "baseline":simulate(model,cfg)}
        if args.tariff:
            copy=model.compare_copy(args.tariff[0],float(args.tariff[1]))
            result["comparison"]=simulate(copy,cfg)
    else:
        if args.tariff: parser.error("--tariff requires --scenario-only; E111 calibration keeps frozen comparison")
        evidence=json.loads(Path(args.evidence).read_text(encoding="utf-8"))
        result=compare(model,evidence,duration=args.seconds)
    sys.stdout.reconfigure(newline="\n")
    print(json.dumps(result,sort_keys=True,indent=2,ensure_ascii=True,allow_nan=False))

if __name__=="__main__":
    main()
