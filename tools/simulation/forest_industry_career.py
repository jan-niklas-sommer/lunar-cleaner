"""Pure, conditional current-career resource accounting; no game or network authority.
Only the actual ForestSurfaceV1 supply/robot/Jetpack terms are read. Finite
site assumptions are separate from immutable tracked source terms.
"""
from __future__ import annotations
from dataclasses import dataclass
import math
from progression import ProfileError, number, table

GUEST_EQUIPMENT = ("hauch", "v9", "v10")
ROBOT_IDS = ("kleiner_roboter", "grosser_roboter")
NATIVE_LINK_M = 16.0

@dataclass(frozen=True)
class RobotTerms:
    key: str
    price: float
    width: float
    speed: float
    operating_kw: float | None = None  # None only for the historical profile

@dataclass(frozen=True)
class IndustryTerms:
    gas_price: float
    pipe_eur_m: float
    gas_l_s: float
    solar_price: float
    solar_kw: float
    storage_price: float
    storage_kwh: float
    source_kw: float
    build_reach_m: float
    supply_radius_m: float
    build_gap_m: float
    cable_max_m: float
    scanner_m: float
    jetpack_price: float
    jetpack_reserve_s: float
    jetpack_regen_s_s: float
    jetpack_ignition_s: float
    jetpack_climb_m_s: float
    jetpack_air_m_s: float
    robots: tuple[RobotTerms, ...]
    energy_free_players: bool = False


def parse_industry(data: dict) -> IndustryTerms:
    u=table(data,"versorgung"); a=table(data,"automatisierung"); j=table(data,"jetpack")
    n=lambda key:number(u,key,"versorgung")
    free=table(data,"waldflotte").get("energy_free_players",False)
    if type(free) is not bool:raise ProfileError("waldflotte.energy_free_players must be bool")
    power=table(data,"waldroboter_strom") if free else None
    if power is not None and set(power)!={k+"_kw" for k in ROBOT_IDS}:
        raise ProfileError("Unexpected E288 robot power terms")
    robots=tuple(RobotTerms(k,number(table(a,k),"preis",k),number(table(a,k),"breite_m",k),number(table(a,k),"tempo_m_pro_s",k),
                            number(power,k+"_kw","waldroboter_strom") if free else None) for k in ROBOT_IDS)
    terms=IndustryTerms(n("gasanschluss_preis"),n("pipeline_preis_pro_m"),n("gas_l_pro_s"),n("solarzelle_preis"),n("solarzelle_kw"),
        n("speicher_preis"),n("speicher_kwh"),n("ladeleistung_kw"),n("baureichweite_m"),n("versorgungsradius_m"),n("bauabstand_m"),n("kabel_max_m"),
        number(table(data,"eisschichten"),"scanner_reichweite_m","eisschichten"),number(j,"preis","jetpack"),number(j,"reserve_s","jetpack"),
        number(j,"regeneration_s_pro_s","jetpack"),number(j,"zuendverzoegerung_s","jetpack",zero=True),number(j,"max_steigrate_m_pro_s","jetpack"),number(j,"lufttempo_m_pro_s","jetpack"),robots,free)
    if any(not math.isfinite(16*r.width*r.width) or not math.isfinite(r.width*r.speed) for r in robots):
        raise ProfileError("Robot terms overflow")
    return terms

@dataclass(frozen=True)
class IndustryScenario:
    guest_equipment: str = "hauch"
    robot_jobs_per_kind: int = 4  # explicitly assigned fresh patches; no automatic next planet or infinite income
    robot_permit: float = .75     # fraction of time all actual site/actor/receiver conditions would hold
    robot_fresh: float = .65      # fraction of nominal patch disjoint from prior/human/other work
    robot_approach_m: float = 10.
    robot_retask_s: float = 15.
    assume_gas_site: bool = False # not a discovery simulator
    gas_site_distance_m: float = 20.
    pipe_length_m: float = 10.
    solar_link_m: float = 10.
    solar_lat_deg: float = 0.    # assumed radial, not evidence of seeded site
    solar_longitude_deg: float = 0. # east of actual frozen home noon meridian
    storage_vehicle_service: bool = True # parked/unseated and physical return site assumed separately

    def validate(self, terms: IndustryTerms):
        vals=(self.robot_permit,self.robot_fresh,self.robot_approach_m,self.robot_retask_s,self.gas_site_distance_m,
              self.pipe_length_m,self.solar_link_m,self.solar_lat_deg,self.solar_longitude_deg)
        if (self.guest_equipment not in GUEST_EQUIPMENT or type(self.robot_jobs_per_kind) is not int or not 0<=self.robot_jobs_per_kind<=64
            or type(self.assume_gas_site) is not bool or type(self.storage_vehicle_service) is not bool or not all(map(math.isfinite,vals))
            or not (0<self.robot_permit<=1 and 0<self.robot_fresh<=1 and 0<self.robot_approach_m<=20 and 0<self.robot_retask_s<=3600
                    and 0<=self.gas_site_distance_m<=200 and 0<self.pipe_length_m<=NATIVE_LINK_M and 0<self.solar_link_m<=NATIVE_LINK_M
                    and -90<=self.solar_lat_deg<=90 and -180<=self.solar_longitude_deg<=180)):
            raise ValueError("Invalid bounded current-career physical assumptions")
        # Eligibility, not invalid scenario: custom balance may disable these links.


def positive_solar_seconds(day: tuple[float,float,float], lat_deg:float, lon_deg:float, start:float, end:float)->float:
    """Integral of max(0, radial dot sun) over a conditional continuous clock.
    Matches daylight_core.rs one frozen meridian/declination; no weather/irradiance bonus.
    Constant-time for arbitrarily many complete days, no per-tick simulation.
    """
    period,declination,phase=day
    lat,dec,lon=map(math.radians,(lat_deg,declination,lon_deg))
    a=math.cos(lat)*math.cos(dec); b=math.sin(lat)*math.sin(dec)
    dt=end-start
    if dt<=0:return 0.
    if a<=1e-14:return max(0.,b)*dt
    omega=math.tau/period
    if b<=-a:return 0.
    if b>=a:
        lo=math.tau*(phase-.5)+lon+omega*start
        return max(0.,min(dt,b*dt+a*(math.sin(lo+omega*dt)-math.sin(lo))/omega))
    half=math.acos(-b/a); total=2*(a*math.sin(half)+b*half)
    # Primitive from [-pi,pi) with whole cycles separated, bounded at both roots.
    def primitive(t):
        x=math.tau*(phase-.5)+lon+omega*t
        cycles=math.floor((x+math.pi)/math.tau); r=x-cycles*math.tau
        cut=max(-half,min(half,r))
        return (cycles*total+a*(math.sin(cut)+math.sin(half))+b*(cut+half))/omega
    return max(0.,min(dt,primitive(end)-primitive(start)))

@dataclass
class Storage:
    owned: bool=False
    panel: bool=False
    stock: float=0.
    incoming: float=0.
    overflow: float=0.
    delivered: float=0.

    def advance(self,terms:IndustryTerms,s:IndustryScenario,day,start,end):
        if self.owned and self.panel and end>start:
            generated=terms.solar_kw*positive_solar_seconds(day,s.solar_lat_deg,s.solar_longitude_deg,start,end)/3600
            accepted=min(generated,max(0.,terms.storage_kwh-self.stock))
            self.stock+=accepted; self.incoming+=accepted; self.overflow+=generated-accepted

    def deliver(self,requested:float)->float:
        amount=max(0.,min(self.stock,requested)); self.stock-=amount; self.delivered+=amount
        return amount

    def no_stock_window_s(self,terms:IndustryTerms,s:IndustryScenario,day,start:float)->float:
        """One conditional conservative generation window, at most one day.
        No processing during this interval: solar is integrated only once the
        elapsed interval has passed, then paid storage can fund the next event.
        Skip whole polar nights or unavailable links rather than spinning on
        zero-kWh events. This isn't a new native tick or weather simulation.
        """
        if not (self.owned and self.panel) or positive_solar_seconds(day,s.solar_lat_deg,s.solar_longitude_deg,start,start+day[0])<=1e-9:
            return math.inf
        step=day[0]/16.
        for i in range(1,17):
            end=start+i*step
            produced=terms.solar_kw*positive_solar_seconds(day,s.solar_lat_deg,s.solar_longitude_deg,start,end)/3600.
            if produced>1e-8:return end-start
        return math.inf

@dataclass(frozen=True)
class RobotPowerPlan:
    fractions: dict[str,float]
    demand_kw: float
    granted_kw: float
    stock_until_s: float


def plan_robot_power(terms:IndustryTerms, s:IndustryScenario, storage:Storage, robots:dict[str,RobotWork]) -> RobotPowerPlan:
    """One shared storage/source budget, deterministic purchase order.
    Only approach/work consumes energy and only from previously accepted
    stock. `robot_permit` is the conditional fraction of elapsed time with a
    geometry grant; rate and kWh both use that same fraction. This planner
    is source accounting, not an actual runtime grant/receipt or a second
    energy authority. Caller pays the grant before applying any movement.
    """
    fractions={}; demand=granted=0.
    if not terms.energy_free_players:
        return RobotPowerPlan({k:1. for k in robots},0.,0.,math.inf)
    available=terms.source_kw if storage.owned and storage.stock>1e-9 else 0.
    for key,robot in robots.items():
        if robot.terms.operating_kw is None or not math.isfinite(robot.terms.operating_kw) or robot.terms.operating_kw<=0.:
            raise ValueError("Missing or invalid E288 paid robot operating kW")
        wanted=robot.operating_demand_kw(s)
        demand+=wanted
        if wanted==0.:
            fractions[key]=1.  # manual retask/finished has no operating power
            continue
        actual=min(wanted,available)
        available=max(0.,available-actual);granted+=actual
        fractions[key]=actual/wanted
    end=storage.stock*3600./granted if granted>0. else math.inf
    return RobotPowerPlan(fractions,demand,granted,end)

@dataclass
class RobotWork:
    terms: RobotTerms
    phase: str="approach"
    remaining: float=0.
    assigned: int=0
    completed: int=0
    area: float=0.

    @classmethod
    def start(cls,terms,s:IndustryScenario):
        return cls(terms,"approach",s.robot_approach_m,1) if s.robot_jobs_per_kind else cls(terms,"finished")

    def operating_demand_kw(self,s:IndustryScenario)->float:
        if self.phase not in ("approach","work") or self.terms.operating_kw is None:
            return 0.
        return self.terms.operating_kw*s.robot_permit

    def speed(self,s:IndustryScenario,route_factor:float)->float:
        if self.phase=="approach":return self.terms.speed*route_factor*s.robot_permit
        if self.phase=="work":return self.terms.width*self.terms.speed*s.robot_permit*s.robot_fresh
        if self.phase=="retask":return 1.
        return 0.

    def time_to_boundary(self,s:IndustryScenario,route_factor:float)->float:
        speed=self.speed(s,route_factor)
        return self.remaining/speed if speed else math.inf

    def rate(self,s:IndustryScenario)->float:
        return self.speed(s,1.) if self.phase=="work" else 0.

    def advance(self,s:IndustryScenario,route_factor:float,dt:float)->float:
        """Only one phase per event, paused entirely while driver/garage is active."""
        v=self.speed(s,route_factor)
        if v==0:return 0.
        moved=min(self.remaining,v*dt); earned=moved if self.phase=="work" else 0.
        self.remaining=max(0.,self.remaining-moved); self.area+=earned
        if self.remaining<=1e-9:
            if self.phase=="approach":
                # Native 7x7 serpentine spacing width/2. Its nominal swept
                # tangential enclosure is 4w x 4w; use only explicit fresh share.
                self.phase="work";self.remaining=16*self.terms.width*self.terms.width*s.robot_fresh
            elif self.phase=="work":
                self.completed+=1
                self.phase="finished" if self.assigned>=s.robot_jobs_per_kind else "retask"
                self.remaining=s.robot_retask_s if self.phase=="retask" else 0.
            elif self.phase=="retask":
                self.assigned+=1;self.phase="approach";self.remaining=s.robot_approach_m
        return earned
