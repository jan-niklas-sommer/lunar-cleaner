"""E269 ForestSurfaceV1 scenario forecast (not a headless game or playtest).
No old hex completion bonuses, volume units, legacy fleet prices or fake authority.
Run only during the approved CPU batch; emits deterministic JSON to stdout.
"""
from __future__ import annotations

import argparse
from dataclasses import asdict, dataclass
import hashlib
import json
import math
from pathlib import Path
import random
import statistics
import tomllib

from progression import ProfileError, number, table

TOOL_IDS = (
    "atem", "feuerstock", "feuerzeug", "sturmfeuerzeug", "bunsenbrenner",
    "unkrautbrenner", "doppel_unkrautbrenner", "flammenwerfer",
    "grosser_flammenwerfer", "lava_gun", "lavawerfer", "plasmapistole",
    "plasmagewehr", "plasmawerfer",
)
FLEET_IDS = ("g_klasse", "cessna", "unimog", "hovercraft", "ufo")
HEAT_FLEET = frozenset(("unimog", "hovercraft", "ufo"))
DEFAULT_PROFILE = Path(__file__).resolve().parents[2] / "assets" / "balancing.toml"
PLANET_SIZES = ("small", "medium", "large")
SIZE_RASTERS = (131072, 262144, 1048576)

@dataclass(frozen=True)
class PlanetSize:
    key: str
    version: int
    radius_m: float
    face_resolution: int
    graph_face_side: int
    village_count: int
    additional_links: int
    vegetation_subdivisions: int

    @property
    def nominal_area(self):
        return 4 * math.pi * self.radius_m ** 2

    def summary(self):
        return {**asdict(self), "diameter_m": 2*self.radius_m,
                "nominal_area_m2": self.nominal_area,
                "nominal_area_km2": self.nominal_area/1e6,
                "max_projected_cell_m": 2*self.radius_m/self.face_resolution,
                "planned_villages_per_nominal_km2": self.village_count/(self.nominal_area/1e6)}

def _integer(row, key, lo, hi, where):
    value=row.get(key)
    if type(value) is not int or not lo <= value <= hi:
        raise ProfileError(f"{where}.{key}: exact bounded integer required")
    return value

def select_planet_size(data: dict, key: str) -> PlanetSize | None:
    if key not in PLANET_SIZES:
        raise ProfileError("Unknown selected planet size")
    # Absence is an explicit archived profile, not a way to silently construct
    # a small or large world using the old radius/default economics.
    if "waldplanet_sizes" not in data:
        if key != "medium":
            raise ProfileError("Archived profile has no selectable planet sizes")
        return None
    cfg=table(data,"waldplanet_sizes")
    if set(cfg)!={"version",*PLANET_SIZES} or type(cfg["version"]) is not int or cfg["version"]!=1:
        raise ProfileError("Unexpected waldplanet_sizes schema")
    rows=[]
    for size, raster in zip(PLANET_SIZES,SIZE_RASTERS):
        row=table(cfg,size,"waldplanet_sizes")
        where="waldplanet_sizes."+size
        expected={"radius_m","face_resolution","graph_face_side","village_count","additional_links","vegetation_subdivisions"}
        if set(row)!=expected:raise ProfileError(where+": exact size terms required")
        radius=number(row,"radius_m",where,maximum=10000)
        villages=_integer(row,"village_count",2,128,where)
        side=_integer(row,"graph_face_side",12,128,where)
        links=_integer(row,"additional_links",0,villages,where)
        vegetation=_integer(row,"vegetation_subdivisions",2,32,where)
        resolution=_integer(row,"face_resolution",raster,raster,where)
        # Match the frozen native layout's retained metric constants: only
        # stock size fields vary. This is profile validation, not generation.
        if not (500<=radius<=10000 and .008<=2*radius/resolution<=.020 and
                450.<radius*2. and 2.5<=radius/20. and
                radius/side/2.5<=400. and 2.2<=radius/30. and radius/side>=2*2.2):
            raise ProfileError(where+": incompatible metric/raster/layout bounds")
        rows.append(PlanetSize(size,1,radius,resolution,side,villages,links,vegetation))
    if any(not (a.radius_m<b.radius_m and a.village_count<b.village_count and
                a.graph_face_side<b.graph_face_side and a.additional_links<=b.additional_links)
           for a,b in zip(rows,rows[1:])):
        raise ProfileError("waldplanet_sizes: ordered increasing world and layout dimensions required")
    return rows[PLANET_SIZES.index(key)]

@dataclass(frozen=True)
class Tool:
    key: str
    price: float
    rate: float
    direct: bool

@dataclass(frozen=True)
class Fleet:
    key: str
    price: float
    rate: float
    work_seconds: float | None
    refill_seconds: float | None
    refill_cost: float | None

@dataclass(frozen=True)
class Robot:
    key: str
    price: float
    rate: float
    operating_kw: float | None = None

@dataclass(frozen=True)
class Profile:
    digest: str
    start: float
    income: float
    nominal_area: float
    tools: tuple[Tool, ...]
    fleet: tuple[Fleet, ...]
    robots: tuple[Robot, ...]
    energy_free_players: bool = False
    planet_size: PlanetSize | None = None

def parse_profile(raw: bytes, planet_size: str = "medium") -> Profile:
    d = tomllib.loads(raw.decode("utf-8"))
    w, e = table(d, "welt"), table(d, "wirtschaft")
    t, projectiles = table(d, "werkzeuge"), table(d, "projektile")
    a, f = table(d, "automatisierung"), table(d, "waldflotte")
    if set(t) != set(TOOL_IDS):
        raise ProfileError("Unexpected Forest tool IDs")
    tools = []
    for key in TOOL_IDS:
        p = table(t, key, "werkzeuge")
        path = "werkzeuge." + key
        price = number(p, "preis", path)
        direct = "m2_pro_s" in p
        if direct == ("projektil" in p):
            raise ProfileError(path + ": exactly one rate contract required")
        if direct:
            rate = number(p, "m2_pro_s", path)
        else:
            name = p["projektil"]
            if not isinstance(name, str):
                raise ProfileError(path + ": invalid fictional profile ID")
            v = table(projectiles, name, "projektile")
            rate = number(v, "flaeche_m2", "projektile." + name) / number(p, "intervall_s", path)
        if not math.isfinite(rate):
            raise ProfileError(path + ": invalid rate")
        tools.append(Tool(key, price, rate, direct))
    if not tools[0].direct or tools[0].price > number(e, "startgeld", "wirtschaft"):
        raise ProfileError("Atem start purchase unavailable")
    if f.get("version") != 1 or not isinstance(f.get("tiers"), list):
        raise ProfileError("Waldflotte version/tiers not supported")
    rows = f["tiers"]
    if tuple(x.get("id") for x in rows if isinstance(x, dict)) != FLEET_IDS or len(rows) != len(FLEET_IDS):
        raise ProfileError("Unexpected Forest fleet IDs/order")
    free = f.get("energy_free_players", False)
    if type(free) is not bool:
        raise ProfileError("waldflotte.energy_free_players: bool required")
    robot_power = table(d, "waldroboter_strom") if free else None
    if robot_power is not None and set(robot_power) != {"kleiner_roboter_kw", "grosser_roboter_kw"}:
        raise ProfileError("Unexpected E288 robot operating-power profile")
    fleet = []
    for p in rows:
        key = p["id"]
        path = "waldflotte." + key
        rate = number(p, "work_speed_m_s", path, zero=True) * number(p, "width_m", path, zero=True)
        if key not in HEAT_FLEET:
            if rate != 0:
                raise ProfileError(path + ": transport must not create area")
            rate = 0.0
        capacity = number(p, "capacity_kwh", path)
        drive = number(p, "drive_kw", path)
        heat = number(p, "heat_kw", path, zero=True) if key in HEAT_FLEET else 0.0
        charge = number(p, "charge_kw", path)
        tariff = number(p, "price_per_kwh", path, zero=True)
        # The tracked historical energy terms remain valid inputs for old
        # profiles only. E288 has no battery capacity or refill scenario.
        work = None if free else capacity * 3600 / (drive + heat)
        refill = None if free else capacity * 3600 / charge
        cost = None if free else capacity * tariff
        if not all(math.isfinite(v) for v in (rate, work, refill, cost) if v is not None):
            raise ProfileError(path + ": nonfinite fleet estimate")
        fleet.append(Fleet(key, number(p, "price", path), rate, work, refill, cost))
    robots = []
    for key in ("kleiner_roboter", "grosser_roboter"):
        p = table(a, key, "automatisierung")
        rate = number(p, "breite_m", key) * number(p, "tempo_m_pro_s", key)
        if not math.isfinite(rate):
            raise ProfileError(key + ": invalid rate")
        kw = number(robot_power, key + "_kw", "waldroboter_strom") if free else None
        robots.append(Robot(key, number(p, "preis", key), rate, kw))
    size=select_planet_size(d,planet_size)
    # Historical world geometry remains valid and separately read; every
    # selected-size scenario uses the actual new frozen recipe radius.
    legacy_radius=number(w,"radius_m","welt")
    nominal_area=size.nominal_area if size is not None else 4*math.pi*legacy_radius**2
    if not math.isfinite(nominal_area):
        raise ProfileError("Nominal globe area nonfinite")
    return Profile(hashlib.sha256(raw).hexdigest(), number(e, "startgeld", "wirtschaft"),
                   number(e, "geld_pro_m2", "wirtschaft"), nominal_area, tuple(tools),
                   tuple(fleet), tuple(robots), free, size)

def size_goal(p: Profile, *, goal_m2: float | None = None, goal_fraction: float | None = None) -> float:
    if (goal_m2 is None)==(goal_fraction is None):
        raise ProfileError("Choose exactly one goal: m² or nominal-area fraction")
    if goal_fraction is not None:
        if not math.isfinite(goal_fraction) or not 0<goal_fraction<=1:
            raise ProfileError("Nominal goal fraction must be in (0,1]")
        goal_m2=p.nominal_area*goal_fraction
    if goal_m2 is None or not math.isfinite(goal_m2) or not 0<goal_m2<=p.nominal_area:
        raise ProfileError("Goal must fit the selected nominal sphere")
    return goal_m2

def size_metadata(p: Profile, goal: float) -> dict:
    key=p.planet_size.key if p.planet_size else "legacy_medium"
    geometry=p.planet_size.summary() if p.planet_size else {"key":key,"nominal_area_m2":p.nominal_area}
    # Fixed endgame rate references normalize the enormous scope difference
    # without claiming those tools are acquired, robots powered, or the area
    # actually dry/walkable. Forecast rows separately model capability.
    rates={"strongest_tool":max(t.rate for t in p.tools),
           "strongest_heating_vehicle":max(v.rate for v in p.fleet),
           "one_robot_each_nominal_sum":sum(r.rate for r in p.robots)}
    return {"planet_size":key,"geometry":geometry,"goal_m2":goal,
            "goal_nominal_fraction":goal/p.nominal_area,
            "nominal_area_m2":p.nominal_area,
            "fixed_rate_references":[{"source":k,"m2_s":v,
                "ideal_hours_for_goal":goal/v/3600. if v>0 else None}
                for k,v in rates.items()],
            "reference_note":"Independent theoretical fixed rates; no purchases, access, travel, downtime or funded robots assumed. Not elapsed playthrough or walkable-area completion."}


def forecast(profile: Profile, *, seed: int, players: int, goal: float, strategy: str,
             duty: float, jitter: float, overlap: float, planned: bool, max_hours: float):
    """Continuous-rate scenario, not receipt/tick/geometry proof.
    A team buys each tool once, both use best owned; income only new area.
    Explicit duty and overlap represent uncertain movement/misses, not measured data.
    """
    if players not in (1, 2) or strategy not in ("next", "save"):
        raise ValueError("Invalid scenario")
    if not all(math.isfinite(x) for x in (goal, duty, jitter, overlap, max_hours)):
        raise ValueError("Nonfinite scenario")
    if not (0 < goal <= profile.nominal_area and 0 < duty <= 1 and
            0 <= jitter < duty and duty + jitter <= 1 and 0 <= overlap < 1 and
            0 < max_hours <= 10000):
        raise ValueError("Invalid bounds for scenario")
    active = random.Random(seed).uniform(duty-jitter, duty+jitter)
    effective_people = 1 if players == 1 else 2-overlap
    catalog = [t for t in profile.tools if t.direct or planned]
    owned = {catalog[0].key}
    best = catalog[0]
    spent = best.price
    area = seconds = 0.0
    events = [{"tool": best.key, "time_s": 0.0, "area_m2": 0.0, "balance": profile.start-spent}]
    horizon = max_hours * 3600
    reason = "horizon"
    pending = None
    while seconds < horizon and area < goal:
        balance = profile.start + area * profile.income - spent
        rate = best.rate * active * effective_people
        if not math.isfinite(rate) or rate <= 1e-300:
            raise ValueError("Effective scenario rate is too small or nonfinite")
        upgrades = [t for t in catalog if t.key not in owned and t.rate > best.rate]
        if upgrades:
            if strategy == "next":
                candidate = min(upgrades, key=lambda t: (t.price, t.key))
            else:
                # Marginal currency/time gained per purchase; not optimal search.
                candidate = max(upgrades, key=lambda t: ((t.rate-best.rate)/t.price, -t.price, t.key))
            needed = max(0.0, (candidate.price-balance)/profile.income)
            pending = {"tool": candidate.key, "area_needed_m2": needed, "wait_s": needed/rate}
        else:
            candidate = None
            needed = math.inf
            pending = None
        available = min(goal-area, rate*(horizon-seconds))
        if candidate is not None and needed <= available:
            area += needed
            seconds += needed/rate
            spent += candidate.price
            owned.add(candidate.key)
            best = candidate
            pending = None
            events.append({"tool": candidate.key, "time_s": seconds, "area_m2": area,
                           "balance": max(0.0, profile.start+area*profile.income-spent)})
            continue
        area += available
        seconds += available/rate
        reason = "goal" if goal-area <= 1e-8 else "horizon"
        # Report remaining wait at the ending state, not the last purchase.
        if candidate is not None:
            remaining = max(0.0, (candidate.price-(profile.start+area*profile.income-spent))/profile.income)
            pending = {"tool": candidate.key, "area_needed_m2": remaining, "wait_s": remaining/rate}
        break
    if goal-area <= 1e-8:
        reason = "goal"
        pending = None
    return {"seed": seed, "players": players, "strategy": strategy, "active_fraction": active,
            "area_m2": area, "seconds": seconds, "spent": spent,
            "balance": max(0.0, profile.start+area*profile.income-spent),
            "best": best.key, "events": events, "next_upgrade": pending, "reason": reason}

def report(p: Profile, *, seeds: int, goal: float, duty: float, jitter: float, overlap: float,
           planned: bool, hours: float):
    if not 1 <= seeds <= 100_000:
        raise ValueError("seeds must be 1..100000")
    rows = []
    for players in (1, 2):
        for strategy in ("next", "save"):
            runs = [forecast(p, seed=s, players=players, goal=goal, strategy=strategy,
                             duty=duty, jitter=jitter, overlap=overlap, planned=planned,
                             max_hours=hours) for s in range(seeds)]
            first = [r["events"][1]["time_s"] for r in runs if len(r["events"]) > 1]
            reached=[r["seconds"] for r in runs if r["reason"]=="goal"]
            median_area=statistics.median(r["area_m2"] for r in runs)
            rows.append({"players": players, "strategy": strategy, "runs": seeds,
                         "goal_reached": sum(r["reason"] == "goal" for r in runs),
                         "median_area_m2": median_area,
                         "median_elapsed_s":statistics.median(r["seconds"] for r in runs),
                         "goal_reached_time_s":{"min":min(reached),"median":statistics.median(reached),"max":max(reached)} if reached else None,
                         "median_nominal_fraction":median_area/p.nominal_area,
                         "first_upgrade_s": {"min": min(first), "median": statistics.median(first),
                                             "max": max(first)} if first else None,
                         "first_upgrade_count": len(first),
                         "representative": runs[0]})
    # Idealized stationary route accounting; not automatic ownership.
    fleet = []
    for v in p.fleet:
        if p.energy_free_players:
            window_s = hours * 3600.
            area = min(goal, v.rate * window_s * duty)
            fleet.append({"key":v.key, "price":v.price, "rate":v.rate,
                          "scenario_window_s":window_s, "scenario_area_m2":area,
                          "scenario_net":area*p.income, "cycle_rate_m2_s":area/window_s})
        else:
            area = v.rate*v.work_seconds*duty
            fleet.append({**asdict(v), "scenario_area_per_charge_m2": area,
                          "cycle_net": area*p.income-v.refill_cost,
                          "cycle_rate_m2_s": area/(v.work_seconds+v.refill_seconds)})
    return {"schema": "forest-m2-forecast/1", "profile_sha256": p.digest,
            "status": "uncalibrated_scenario_not_gameplay_proof",
            "assumptions": {"goal_m2": goal, "duty": duty, "jitter": jitter, "overlap": overlap,
                            "hours": hours, "planned_tools": planned, "seed_count": seeds,
                            "no_legacy_hex_bonus": True, "no_unconfirmed_story_bonus": True,
                            "no_robot_or_vehicle_auto_purchase": True,
                            "energy_free_players":p.energy_free_players},
            "limitations": ["Continuous rate; discrete pulses and exact frost receipts are not simulated.",
                            "Goal is hypothetical fresh area, not calculated walkable world area.",
                            ("E288 fleet work windows exclude access/repositioning and target geometry, and require no energy."
                             if p.energy_free_players else "Fleet cycles exclude access/repositioning, supply outages and target geometry."),
                            ("Robots list nominal rate and source operating kW only; paid storage, real sunlight or gas, operating permits and routes are required. No free robot income."
                             if p.energy_free_players else "Robots list ideal motion rate only; actual operating permits/routes are required."),
                            "Research, actual permit/route and checkpoint calibration pending."],
            "profiles": {"tools": [asdict(t) for t in p.tools], "fleet_scenarios": fleet,
                         "robots": [asdict(r) if p.energy_free_players else {"key":r.key,"price":r.price,"rate":r.rate} for r in p.robots]},
            "selected_world":size_metadata(p,goal),
            "comparisons": rows}

def main(argv=None):
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--profile", type=Path, default=DEFAULT_PROFILE)
    cli.add_argument("--seeds", type=int, default=1000)
    cli.add_argument("--planet-size",choices=(*PLANET_SIZES,"all"),default="medium")
    goals=cli.add_mutually_exclusive_group(required=True)
    goals.add_argument("--goal-m2", type=float)
    goals.add_argument("--goal-fraction",type=float,help="Fraction of theoretical nominal sphere, not actual walkable terrain")
    cli.add_argument("--duty", type=float, default=.60)
    cli.add_argument("--jitter", type=float, default=.15)
    cli.add_argument("--overlap", type=float, default=.15)
    cli.add_argument("--hours", type=float, default=4.0)
    cli.add_argument("--include-planned-tools", action="store_true")
    args = cli.parse_args(argv)
    try:
        raw=args.profile.read_bytes()
        choices=PLANET_SIZES if args.planet_size=="all" else (args.planet_size,)
        profiles=[parse_profile(raw,size) for size in choices]
        # Resolve all bounds before running the first cohort (including the
        # smallest selected sphere in an equal-absolute-area comparison).
        selected_goals=[size_goal(p,goal_m2=args.goal_m2,goal_fraction=args.goal_fraction) for p in profiles]
        reports=[report(p,seeds=args.seeds,goal=goal,duty=args.duty,
                        jitter=args.jitter,overlap=args.overlap,planned=args.include_planned_tools,
                        hours=args.hours) for p,goal in zip(profiles,selected_goals)]
        result=reports[0] if len(reports)==1 else {
            "schema":"forest-m2-size-comparison/1","profile_sha256":profiles[0].digest,
            "status":"uncalibrated_scenario_not_gameplay_proof",
            "goal_basis":"same_nominal_fraction" if args.goal_fraction is not None else "same_absolute_m2",
            "worlds":reports}
    except (OSError, ValueError, ProfileError) as exc:
        cli.error(str(exc))
    print(json.dumps(result, indent=2, ensure_ascii=False, allow_nan=False))

if __name__ == "__main__":
    main()
