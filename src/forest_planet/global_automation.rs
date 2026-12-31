//! E268 host-side ForestSurfaceV1 job routing. No parallel frost, wallet,
//! volume model or payment replay. Real support and service policy are inputs;
//! canonical Heat/Story/Wallet authority consumes each resulting work intent.
use crate::{
    global_supply::{OrderId, PaidOrder, bounded_rows, surface_distance},
    thaw::{FINE_FROST_VERSION, FROST_VERSION, FrostCell, FrostFace, FrostTileKey, FrostSurface, ThawDelta},
};
use bevy::math::DVec3;
use serde::{Deserialize, Deserializer, Serialize};
use std::{collections::{BTreeMap, BTreeSet, VecDeque}, sync::Arc};

pub(crate) const MAX_ROBOTS: usize = crate::global_supply::MAX_POWERED_ROBOTS;
pub(crate) const MAX_ROUTE_CELLS: usize = 2048;
const SCANS_PER_TICK: usize = 16;
pub(crate) const MAX_TICK_S: f64 = 1.0; // bounded frame work, not a balance rate
const DISTANCE_EPS_M: f64 = 1e-7;
// AreaMissionV1 is explicitly selected only by the actual compact native
// original-track request. The input markers are impossible canonical cells;
// they never enter traversal or the legacy persisted waypoint route.
const AREA_MISSION_REQUEST_V1:FrostCell=FrostCell{face:FrostFace::PosX,x:u32::MAX,y:1};
const AREA_MISSION_SEPARATOR:FrostCell=FrostCell{face:FrostFace::PosX,x:u32::MAX,y:2};
const AREA_MISSION_CURSOR_V1:u32=1<<31; // old valid cursors are <2048
pub(crate) const MAX_AREA_MISSION_CAPS:usize=1024;
const MAX_AREA_MISSION_WAYPOINTS:usize=100;
const MISSION_QUERY_NODES:usize=32_768;
const MISSION_QUERY_CELLS:usize=262_144;
/// Explicit native request envelope. Caller independently reproduces the
/// same immutable original work-cap centres before admitting the command.
pub(crate) fn area_mission_request(route:&[FrostCell],centres:&[FrostCell])->Result<Vec<FrostCell>,String>{
    if !(2..=MAX_AREA_MISSION_WAYPOINTS).contains(&route.len())||!(1..=MAX_AREA_MISSION_CAPS).contains(&centres.len())
        ||route.len()+centres.len()+2>MAX_ROUTE_CELLS{return Err("bounded area mission request exceeded".into());}
    let mut request=Vec::with_capacity(route.len()+centres.len()+2);
    request.push(AREA_MISSION_REQUEST_V1);request.extend_from_slice(route);
    request.push(AREA_MISSION_SEPARATOR);request.extend_from_slice(centres);Ok(request)
}
pub(crate) fn split_area_mission_request(request:&[FrostCell])->Result<Option<(&[FrostCell],&[FrostCell])>,String>{
    if request.first()!=Some(&AREA_MISSION_REQUEST_V1){
        if request.iter().any(|c|*c==AREA_MISSION_REQUEST_V1||*c==AREA_MISSION_SEPARATOR){return Err("invalid mission request marker".into());}
        return Ok(None);
    }
    let rest=&request[1..];let at=rest.iter().position(|c|*c==AREA_MISSION_SEPARATOR).ok_or("missing area mission separator")?;
    let (route,tail)=rest.split_at(at);let centres=&tail[1..];
    if !(2..=MAX_AREA_MISSION_WAYPOINTS).contains(&route.len())||!(1..=MAX_AREA_MISSION_CAPS).contains(&centres.len())
        ||request.len()>MAX_ROUTE_CELLS||rest.iter().filter(|c|**c==AREA_MISSION_SEPARATOR).count()!=1
        ||rest.contains(&AREA_MISSION_REQUEST_V1){return Err("invalid bounded area mission request".into());}
    Ok(Some((route,centres)))
}
#[derive(Clone,Copy)]
struct MissionCap{center:DVec3,chord:f64}
impl MissionCap{
    fn new(center:DVec3,radius_m:f64,planet_m:f64)->Option<Self>{
        if !radius_m.is_finite()||radius_m<=0.||!planet_m.is_finite()||planet_m<=0.||radius_m>=planet_m*std::f64::consts::FRAC_PI_2{return None;}
        Some(Self{center:center.try_normalize()?,chord:2.*(radius_m/planet_m*0.5).sin()})
    }
    fn contains(self,p:DVec3)->bool{self.center.distance_squared(p)<=self.chord*self.chord}
}
/// Exact remaining scalar witness in the *defined* mission region: each
/// canonical cell centre within a cap belongs to that cap, and all its actual
/// scalar frost must be zero. Not `cap_has_thawable` (which can report false
/// at a partial-brush edge while a positive scalar remains). A second cap,
/// when supplied, intersects with the genuine current physical work brush.
/// Conservative spherical quadtree rejection and clear-tile checks ensure
/// only local regions are visited, with one explicit shared query budget.
fn mission_cold(frost:&FrostSurface,cap:MissionCap,work:Option<MissionCap>)->Result<bool,String>{
    let(mut nodes,mut cells)=(MISSION_QUERY_NODES,MISSION_QUERY_CELLS);
    mission_cold_limited(frost,cap,work,&mut nodes,&mut cells)
}
fn mission_cold_limited(frost:&FrostSurface,cap:MissionCap,work:Option<MissionCap>,nodes:&mut usize,cells:&mut usize)->Result<bool,String>{
    *cells=cells.checked_sub(1).ok_or("mission local centre bound")?;
    let accepts=|p:DVec3|cap.contains(p)&&work.is_none_or(|w|w.contains(p));
    if let Some(c)=frost.cell_at(cap.center){
        let p=frost.cell_direction(c).ok_or("invalid mission centre")?;
        if accepts(p)&&frost.frost_cell(c).ok_or("invalid mission scalar")?>0{return Ok(true);}
    }
    for face in FrostFace::ALL{
        if mission_cold_node(frost,face,0,0,frost.face_resolution(),cap,work,nodes,cells)?{return Ok(true);}
    }
    Ok(false)
}
#[allow(clippy::too_many_arguments)]
fn mission_cold_node(frost:&FrostSurface,face:FrostFace,x:u32,y:u32,size:u32,cap:MissionCap,
    work:Option<MissionCap>,nodes:&mut usize,cells:&mut usize)->Result<bool,String>{
    *nodes=nodes.checked_sub(1).ok_or("mission local node bound")?;
    let res=f64::from(frost.face_resolution());let uv=|index:f64|-1.+2.*index/res;
    let p=face.direction(uv(f64::from(x)+f64::from(size)*0.5),uv(f64::from(y)+f64::from(size)*0.5));
    // Same 1-Lipschitz normalized cube-chart bound as canonical FrostSurface.
    let bound=2.0_f64.sqrt()*f64::from(size)/res;
    let outside=|c:MissionCap|p.distance(c.center)>c.chord+bound+1e-14;
    if outside(cap)||work.is_some_and(outside){return Ok(false);}
    let edge=frost.tile_edge();
    if size==edge{
        let tile=FrostTileKey{face,x:x/edge,y:y/edge};
        if frost.tile_is_clear(tile).ok_or("invalid mission tile")?{return Ok(false);}
        let full=|c:MissionCap|p.distance(c.center)+bound<=c.chord-1e-14;
        // A non-clear canonical tile contains a real positive scalar; here
        // every cell centre is strictly inside both requested caps.
        if full(cap)&&work.is_none_or(full){return Ok(true);}
        for cy in y..y+edge{for cx in x..x+edge{
            *cells=cells.checked_sub(1).ok_or("mission local cell bound")?;
            let c=FrostCell{face,x:cx,y:cy};
            if frost.frost_cell(c).ok_or("invalid mission cell")?==0{continue;}
            let p=frost.cell_direction(c).ok_or("invalid mission cell direction")?;
            if cap.contains(p)&&work.is_none_or(|w|w.contains(p)){return Ok(true);}
        }}return Ok(false);
    }
    let half=size/2;
    for(dx,dy)in [(0,0),(half,0),(0,half),(half,half)]{
        if mission_cold_node(frost,face,x+dx,y+dy,half,cap,work,nodes,cells)?{return Ok(true);}
    }
    Ok(false)
}
// Derived immutable index of the actual cap centres. A padded Cartesian
// bounding box rejects only points which provably cannot pass the original
// squared chord test, with no cube-chart seam/pole or new save semantics.
// Recursive median partitions bound depth (1024 caps / eight-cap leaves).
const MISSION_INDEX_LEAF:usize=8;
struct MissionCentreNode{
    min:DVec3,max:DVec3,start:usize,end:usize,right:Option<usize>,
}
struct MissionCentreIndex{order:Vec<usize>,nodes:Vec<MissionCentreNode>}
impl MissionCentreIndex{
    fn new(caps:&[MissionCap])->Self{
        let mut index=Self{order:(0..caps.len()).collect(),nodes:Vec::new()};
        if caps.len()>MISSION_INDEX_LEAF{index.build(caps,0,caps.len());}
        index
    }
    fn build(&mut self,caps:&[MissionCap],start:usize,end:usize)->usize{
        let mut min=DVec3::splat(f64::INFINITY);let mut max=DVec3::splat(f64::NEG_INFINITY);
        for &i in &self.order[start..end]{let p=caps[i].center;min=min.min(p);max=max.max(p);}
        let id=self.nodes.len();self.nodes.push(MissionCentreNode{min,max,start,end,right:None});
        if end-start>MISSION_INDEX_LEAF{
            let d=max-min;
            let axis=if d.x>=d.y&&d.x>=d.z{0}else if d.y>=d.z{1}else{2};
            let half=(end-start)/2;
            self.order[start..end].select_nth_unstable_by(half,|&a,&b|
                caps[a].center[axis].total_cmp(&caps[b].center[axis]).then(a.cmp(&b)));
            self.build(caps,start,start+half);
            let right=self.build(caps,start+half,end);
            self.nodes[id].right=Some(right);
        }
        id
    }
    fn any(&self,caps:&[MissionCap],center:DVec3,limit:f64,mut exact:impl FnMut(&MissionCap)->bool)->bool{
        // Degenerate/nonfinite query -> preserve the old narrow-phase result.
        if self.nodes.is_empty()||!center.is_finite()||!limit.is_finite()||limit<0.{
            return caps.iter().any(exact);
        }
        // Unit-sphere points: extra absolute padding covers roundoff of both
        // sqrt and endpoint arithmetic; exact comparisons still decide.
        let pad=DVec3::splat(limit.sqrt()+64.*f64::EPSILON);
        self.any_node(caps,0,center-pad,center+pad,&mut exact)
    }
    fn any_node(&self,caps:&[MissionCap],id:usize,min:DVec3,max:DVec3,
        exact:&mut impl FnMut(&MissionCap)->bool)->bool{
        let node=&self.nodes[id];
        if node.min.cmpgt(max).any()||node.max.cmplt(min).any(){return false;}
        if let Some(right)=node.right{
            return self.any_node(caps,id+1,min,max,exact)||self.any_node(caps,right,min,max,exact);
        }
        self.order[node.start..node.end].iter().any(|&i|exact(&caps[i]))
    }
    fn any_within(&self,caps:&[MissionCap],center:DVec3,limit:f64)->bool{
        self.any(caps,center,limit,|b|b.center.distance_squared(center)<=limit)
    }
}
struct AreaMission{
    centres:Vec<FrostCell>, // full immutable V1 recipe, incl already cleared
    caps:Vec<MissionCap>,
    index:MissionCentreIndex, // deterministic, derived from the exact immutable caps
    pending:VecDeque<usize>, // verified-clear retirement, rebuild on restore
    radius_m:f64,
    enclosing:MissionCap,
    failed:bool,
}
impl AreaMission{
    fn new(frost:&FrostSurface,route:&[FrostCell],centres:Vec<FrostCell>,width_m:f64)->Result<Self,String>{
        if !frost.is_compact()||!(2..=MAX_AREA_MISSION_WAYPOINTS).contains(&route.len())
            ||!(1..=MAX_AREA_MISSION_CAPS).contains(&centres.len())||route.len()+centres.len()+2>MAX_ROUTE_CELLS{
            return Err("area mission needs explicit bounded compact original route".into());
        }
        // V1 target area is the union of interior discs, radius .4 of the
        // frozen configured width, centred on every sampled original heater
        // path point. The real work disc remains .5 width, providing margin
        // for sub-cell centre quantization, snow and contact-plane changes.
        let radius_m=width_m*0.4;
        if !radius_m.is_finite()||radius_m<=0.||radius_m>4.{return Err("area mission local brush bound".into());}
        let planet=frost.radius_m();
        let route_dirs=route.iter().map(|&c|frost.cell_direction(c).ok_or("invalid mission route cell".to_string())).collect::<Result<Vec<_>,_>>()?;
        let mut unique=BTreeSet::new();let mut caps=Vec::with_capacity(centres.len());
        for &c in &centres{
            if !unique.insert(c){return Err("duplicate area mission centre".into());}
            let center=frost.cell_direction(c).ok_or("invalid area mission centre")?;
            // Native verifies the exact authored path; this independent
            // local bound prevents foreign remote targets even before that
            // complete actual geometry witness is installed on restore.
            if !route_dirs.iter().any(|&p|surface_distance(center,p,planet).is_some_and(|d|d<=24.)){
                return Err("mission target outside verified local route".into());
            }
            caps.push(MissionCap::new(center,radius_m,planet).ok_or("invalid mission cap")?);
        }
        let first=caps[0].center;
        let enclosing_m=caps.iter().map(|c|surface_distance(first,c.center,planet).unwrap_or(f64::INFINITY))
            .fold(0.,f64::max)+radius_m;
        let enclosing=MissionCap::new(first,enclosing_m,planet).ok_or("invalid bounded mission extent")?;
        let pending=(0..caps.len()).collect();
        let index=MissionCentreIndex::new(&caps);
        Ok(Self{centres,caps,index,pending,radius_m,enclosing,failed:false})
    }
    fn any_cold(&self,frost:&FrostSurface)->Result<bool,String>{
        // Bounded one-off assignment audit even for a wholly cleared path.
        // If a valid local recipe is too fragmented to certify, no false
        // clear result or unbounded main-thread work is permitted.
        let(mut nodes,mut cells)=(MISSION_QUERY_NODES*64,MISSION_QUERY_CELLS*16);
        for &cap in &self.caps{if mission_cold_limited(frost,cap,None,&mut nodes,&mut cells)?{return Ok(true);}}Ok(false)
    }
    fn has_power_demand(&self,frost:&FrostSurface)->bool{
        !self.failed&&self.pending.front().is_some_and(|&i|mission_cold(frost,self.caps[i],None)==Ok(true))
    }
    fn retire_one(&mut self,frost:&FrostSurface)->Result<(),String>{
        if let Some(i)=self.pending.pop_front(){match mission_cold(frost,self.caps[i],None){
            Ok(false)=>{},Ok(true)=>self.pending.push_back(i),Err(e)=>{self.pending.push_front(i);self.failed=true;return Err(e);}
        }}Ok(())
    }
    fn overlaps(&self,other:&Self,planet:f64)->bool{
        if self.enclosing.center.distance(other.enclosing.center)>self.enclosing.chord+other.enclosing.chord+1e-14{return false;}
        let chord=2.*((self.radius_m+other.radius_m)/planet*0.5).sin();let limit=(chord+1e-14).powi(2);
        let (small,large)=if self.caps.len()<=other.caps.len(){(self,other)}else{(other,self)};
        small.caps.iter().any(|a|large.index.any_within(&large.caps,a.center,limit))
    }
    fn contains_cell(&self,frost:&FrostSurface,c:FrostCell)->bool{
        // Unknown/invalid saved coordinates are never an overlap clearance.
        frost.cell_direction(c).is_none_or(|p|{
            // Every cap of one validated mission has its same fixed radius.
            let chord=self.caps[0].chord;
            self.index.any(&self.caps,p,chord*chord,|cap|cap.contains(p))
        })
    }
    fn accepts_contact(&self,frost:&FrostSurface,center:DVec3,radius_m:f64)->bool{
        if self.failed{return false;}
        let Some(work)=MissionCap::new(center,radius_m,frost.radius_m())else{return false;};
        let sum=2.*((radius_m+self.radius_m)/frost.radius_m()*0.5).sin();let limit=(sum+1e-14).powi(2);
        // Only one or a few nearby pending caps normally reach this expensive
        // actual local intersection query. Never use guessed target frost as
        // a positive receipt, nor scan the entire planet.
        let mut eligible=None;
        // Shared upper bound across all intersecting pending work caps (not
        // an independent full budget for each of up to 1024 overlapping caps).
        let(mut nodes,mut cells)=(MISSION_QUERY_NODES,MISSION_QUERY_CELLS);
        for &i in &self.pending{
            let cap=self.caps[i];if cap.center.distance_squared(work.center)>limit{continue;}
            if !*eligible.get_or_insert_with(||frost.cap_has_thawable(center,radius_m).is_ok_and(|yes|yes)){return false;}
            match mission_cold_limited(frost,cap,Some(work),&mut nodes,&mut cells){Ok(true)=>return true,Ok(false)=>{},Err(_)=>return false,}
        }
        false
    }
}


#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct RobotId(pub u32);
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct JobId(pub u32);
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum RobotKind { Small, Large }
impl RobotKind {
    pub fn key(self) -> &'static str {
        match self { Self::Small => "kleiner_roboter", Self::Large => "grosser_roboter" }
    }
}
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct RobotProfile {
    pub preis: f64,
    pub breite_m: f64,
    pub tempo_m_pro_s: f64,
}
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct RobotSettings {
    kleiner_roboter: RobotProfile,
    grosser_roboter: RobotProfile,
}
impl RobotSettings {
    pub fn from_toml(source: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Config { automatisierung: RobotSettings }
        let cfg: Config = toml::from_str(source).map_err(|e| e.to_string())?;
        cfg.automatisierung.validate()?;
        Ok(cfg.automatisierung)
    }
    fn validate(&self) -> Result<(), String> {
        for p in [&self.kleiner_roboter, &self.grosser_roboter] {
            if [p.preis, p.breite_m, p.tempo_m_pro_s].iter().any(|v| !v.is_finite() || *v <= 0.0)
                || !(p.breite_m * p.tempo_m_pro_s).is_finite()
            {
                return Err("invalid robot balance terms".into());
            }
        }
        Ok(())
    }
    pub fn profile(&self, kind: RobotKind) -> &RobotProfile {
        match kind { RobotKind::Small => &self.kleiner_roboter, RobotKind::Large => &self.grosser_roboter }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RobotActivity { Idle, Paused, WaitingSupply, Blocked, Travelling, Working, Complete }
struct Job {
    id: JobId,
    route: Vec<FrostCell>,
    remaining: VecDeque<FrostCell>, // historical unmarked route only
    mission:Option<AreaMission>,
    cursor: usize,
    reached_route: bool,
    paused: bool,
}
impl Job {
    fn pending(&self)->bool{match &self.mission{Some(m)=>!m.pending.is_empty(),None=>!self.remaining.is_empty()}}
}
pub struct Robot {
    pub id: RobotId,
    pub kind: RobotKind,
    pub ground: DVec3,
    pub activity: RobotActivity,
    pub last_confirmed_m2: f64,
    // Last actual accepted tangent; not a new saved pose schema. On old
    // restore (or before first actual movement) use the deterministic
    // original neutral heading just as before.
    heading_body:Option<DVec3>,
    job: Option<Job>,
}
impl Robot {
    pub fn job(&self) -> Option<JobId> { self.job.as_ref().map(|j| j.id) }
    pub(crate) fn route(&self)->Option<&[FrostCell]>{self.job.as_ref().map(|j|j.route.as_slice())}
    /// Immutable persisted original work-cap centres, never a renderer guess.
    pub(crate) fn mission_centres(&self)->Option<&[FrostCell]>{self.job.as_ref()?.mission.as_ref().map(|m|m.centres.as_slice())}
    pub(crate) fn heading_body(&self)->Option<DVec3>{self.heading_body}
    /// Exact same one-step proposal used by actual advance, for a native
    /// geometric/power-coverage preflight before drawing any source kWh.
    pub(crate) fn planned_direction(&self,frost:&FrostSurface,profile:&RobotProfile,
        seconds:f64,route_factor:f64)->Option<DVec3>{
        if !seconds.is_finite()||seconds<=0.||!route_factor.is_finite()||route_factor<1.{return None;}
        let job=self.job.as_ref().filter(|j|!j.paused&&j.pending()&&j.mission.as_ref().is_none_or(|m|!m.failed))?;
        let (_,working,target,distance)=next_job_target(job,self.ground,frost,frost.radius_m())?;
        let speed=if working{profile.tempo_m_pro_s}else{profile.tempo_m_pro_s*route_factor};
        suggested_step(self.ground,target,distance,speed,seconds,frost.radius_m()).map(|(d,_)|d)
    }
    /// Paid operating request only for a live unpaused job. When the same
    /// bounded retirement scan will complete the route, no power is drawn.
    pub(crate) fn needs_operating_power(&self,frost:&FrostSurface)->bool{
        self.job.as_ref().is_some_and(|job|!job.paused&&job.pending()&&match &job.mission{
            Some(m)=>m.has_power_demand(frost),
            None=>job.remaining.len()>SCANS_PER_TICK||job.remaining.iter().any(|&cell|frost.frost_cell(cell)!=Some(0)),
        })
    }
}
/// Read-only current frozen price and exact proposed spawn; cannot authorize
/// a payment or survive a changed spawn/ID/scene. Actual buy still validates.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct RobotQuote {
    pub id:RobotId,pub kind:RobotKind,pub ground:DVec3,pub euros:f64,
    pub width_m:f64,pub speed_m_s:f64,
}
/// Explicit E288 fresh-profile terms. Kept outside the historical serialized
/// RobotSettings/RobotRow so old saves cannot silently become powered jobs.
/// kW is total operating draw while moving or melting, never a thaw rate.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RobotPowerTerms {
    kleiner_roboter_kw: f64,
    grosser_roboter_kw: f64,
}
impl RobotPowerTerms {
    pub(crate) fn from_toml(source:&str)->Result<Self,String>{
        #[derive(Deserialize)]
        struct Config { waldroboter_strom:RobotPowerTerms }
        let terms=toml::from_str::<Config>(source).map_err(|e|e.to_string())?.waldroboter_strom;
        terms.validate()?;Ok(terms)
    }
    pub(crate) fn validate(self)->Result<(),String>{
        if [self.kleiner_roboter_kw,self.grosser_roboter_kw].iter()
            .any(|v|!v.is_finite()||*v<=0.||*v/3600.<=0.){
            return Err("invalid actual robot operating kW in waldroboter_strom".into());
        }
        Ok(())
    }
    pub(crate) fn kw(self,kind:RobotKind)->f64{
        match kind{RobotKind::Small=>self.kleiner_roboter_kw,RobotKind::Large=>self.grosser_roboter_kw}
    }
    pub(crate) fn kwh(self,kind:RobotKind,seconds:f64)->f64{(self.kw(kind)/3600.)*seconds}
    pub(crate) fn validate_efficiency(self,factor:f64)->Result<(),String>{
        if !factor.is_finite()||factor<1.||[RobotKind::Small,RobotKind::Large].into_iter()
            .any(|k|{let rate=self.kw(k)/factor/3600.;!rate.is_finite()||rate<=0.}){
            return Err("invalid actual paid robot operating efficiency".into());
        }Ok(())
    }
    pub(crate) fn kwh_with_efficiency(self,kind:RobotKind,seconds:f64,factor:f64)->f64{
        if factor==1.{self.kwh(kind,seconds)}else{(self.kw(kind)/factor/3600.)*seconds}
    }
    pub(crate) fn seconds_with_efficiency(self,kind:RobotKind,delivered:f64,requested_s:f64,factor:f64)->f64{
        if factor==1.{return self.seconds(kind,delivered,requested_s);}
        let rate=self.kw(kind)/factor/3600.;
        let mut seconds=(delivered/rate).min(requested_s);
        if self.kwh_with_efficiency(kind,seconds,factor)>delivered&&seconds>0.{
            seconds=f64::from_bits(seconds.to_bits()-1);
        }
        if seconds.is_finite()&&seconds>=0.&&self.kwh_with_efficiency(kind,seconds,factor)<=delivered{seconds}else{0.}
    }
    pub(crate) fn seconds(self,kind:RobotKind,delivered:f64,requested_s:f64)->f64{
        let rate=self.kw(kind)/3600.;
        let mut seconds=(delivered/rate).min(requested_s);
        // Keep representable permitted time strictly within the source grant.
        if self.kwh(kind,seconds)>delivered && seconds>0.{seconds=f64::from_bits(seconds.to_bits()-1);}
        if seconds.is_finite()&&seconds>=0.&&self.kwh(kind,seconds)<=delivered{seconds}else{0.}
    }
}
/// Work duration accepted by the actual host service/operating policy for
/// this robot in this frame. Old robot profiles expose NO robot kW/litre
/// consumption. Do not invent a conversion from supply to work area here.
#[derive(Clone, Copy, Debug)]
pub struct WorkPermit {
    pub robot: RobotId,
    pub seconds: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IntentId {
    pub tick: u64,
    pub robot: RobotId,
    pub job: JobId,
}
/// Non-Clone, one intent for an actually traversed ground section. The
/// canonical authority receives it by reference via dispatch_once, and
/// performs its single normal receipt/area transaction.
pub struct WorkIntent {
    owner: Arc<()>,
    id: IntentId,
    center: DVec3,
    radius_m: f64,
    budget_m2: f64,
}
impl WorkIntent {
    pub fn id(&self) -> IntentId { self.id }
    pub fn center(&self) -> DVec3 { self.center }
    pub fn radius_m(&self) -> f64 { self.radius_m }
    pub fn budget_m2(&self) -> f64 { self.budget_m2 }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct JobRow {
    id: JobId,
    #[serde(deserialize_with = "bounded_cells")]
    route: Vec<FrostCell>,
    #[serde(deserialize_with = "bounded_cells")]
    remaining: Vec<FrostCell>,
    cursor: u32,
    reached_route: bool,
    paused: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct RobotRow {
    id: RobotId,
    kind: RobotKind,
    ground: DVec3,
    paid: PaidOrder,
    job: Option<JobRow>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct AutomationSnapshot {
    settings: RobotSettings,
    radius_m: f64,
    face_resolution: u32,
    #[serde(deserialize_with = "bounded_robots")]
    robots: Vec<RobotRow>,
    next_robot: u32,
    next_job: u32,
    orders: [Option<u32>; 2],
    last_tick: Option<u64>,
}
fn bounded_cells<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<FrostCell>, D::Error> {
    bounded_rows::<D, FrostCell, MAX_ROUTE_CELLS>(d)
}
fn bounded_robots<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<RobotRow>, D::Error> {
    bounded_rows::<D, RobotRow, MAX_ROBOTS>(d)
}

pub struct GlobalAutomation {
    owner: Arc<()>, // no intent survives replacement of the host state
    settings: RobotSettings,
    radius_m: f64,
    face_resolution: u32,
    robots: BTreeMap<RobotId, Robot>,
    paid: BTreeMap<RobotId, PaidOrder>,
    next_robot: u32,
    next_job: u32,
    orders: [Option<u32>; 2],
    pending: BTreeMap<RobotId, IntentId>,
    last_tick: Option<u64>,
    faulted: bool,
}
fn normalized(p: DVec3) -> Option<DVec3> {
    p.is_finite().then(|| p.try_normalize()).flatten()
}
fn next_job_target(job:&Job,ground:DVec3,frost:&FrostSurface,radius_m:f64)->Option<(usize,bool,DVec3,f64)>{
    let mut cursor=job.cursor;let mut working=job.reached_route;
    let mut target=frost.cell_direction(*job.route.get(cursor)?)?;
    let mut distance=surface_distance(ground,target,radius_m)?;
    if distance<=DISTANCE_EPS_M{
        working=true;cursor=(cursor+1)%job.route.len();
        target=frost.cell_direction(job.route[cursor])?;
        distance=surface_distance(ground,target,radius_m)?;
    }
    Some((cursor,working,target,distance))
}
fn suggested_step(ground:DVec3,target:DVec3,distance:f64,speed:f64,seconds:f64,radius_m:f64)->Option<(DVec3,f64)>{
    let step=(speed*seconds).min(distance);
    if !step.is_finite()||step<=DISTANCE_EPS_M{return None;}
    if step==distance{Some((target,step))}
    else{Some((advance_direction(ground,target,step,radius_m)?,step))}
}

fn advance_direction(a: DVec3, b: DVec3, metres: f64, radius_m: f64) -> Option<DVec3> {
    let a = normalized(a)?;
    let b = normalized(b)?;
    let tangent = (b - a * a.dot(b)).try_normalize()?;
    let angle = metres / radius_m;
    let (sin, cos) = angle.sin_cos();
    normalized(a * cos + tangent * sin)
}
/// Historical/headless route fixture contact remains bit-identical.
pub(crate) fn default_work_contact(old:DVec3,reached:DVec3,frost:&FrostSurface)->Option<DVec3>{
    let end=reached.normalize();
    let mid=normalized(old.normalize()+end);
    if frost.frost_at(end).is_some_and(|v|v>0){Some(end)}
    else{mid.filter(|d|frost.frost_at(*d).is_some_and(|v|v>0))}
}
/// A genuine ground contact can lie on already clear earth while its actual
/// finite-radius work footprint still covers assigned remaining frost. Do
/// not re-aim or invent a contact. The existing canonical cap transaction is
/// still the only authority for changed cells and paid area. The historical
/// default contact remains centre-positive; this only admits the real native
/// scene's verified dry contact when an assigned live cell is in its brush.
fn brush_has_work(frost:&FrostSurface,center:DVec3,radius_m:f64,remaining:&VecDeque<FrostCell>)->bool{
    match frost.frost_at(center){Some(v) if v>0=>return true,Some(0)=>{},_=>return false}
    if !radius_m.is_finite()||radius_m<=0.||remaining.len()>MAX_ROUTE_CELLS{return false;}
    let Some(center)=normalized(center)else{return false;};
    // Same chord as apply_budgeted_disc. Use the actual assigned cell centre
    // (not an expanded arbitrary area or a whole raster/tile scan). Only a
    // current nonzero scalar can admit the stroke. Edge coverage and scalar
    // budget can still legitimately produce zero canonical payment.
    let chord=2.*((radius_m/frost.radius_m()).min(std::f64::consts::PI)*0.5).sin();
    let chord2=chord*chord;
    remaining.iter().any(|cell|frost.cell_direction(*cell).is_some_and(|point|point.distance_squared(center)<=chord2)
        &&frost.frost_cell(*cell).is_some_and(|v|v>0))
}
impl GlobalAutomation {
    pub fn new(settings: RobotSettings, frost: &FrostSurface) -> Result<Self, String> {
        settings.validate()?;
        Ok(Self {
            owner: Arc::new(()), settings, radius_m: frost.radius_m(), face_resolution: frost.face_resolution(),
            robots: BTreeMap::new(), paid: BTreeMap::new(), next_robot: 0, next_job: 0, orders: [None; 2],
            pending: BTreeMap::new(), last_tick: None, faulted: false,
        })
    }
    pub fn robots(&self) -> &BTreeMap<RobotId, Robot> { &self.robots }
    pub(crate) fn profile(&self,kind:RobotKind)->&RobotProfile{self.settings.profile(kind)}
    pub fn faulted(&self) -> bool { self.faulted }
    fn same_frost(&self, frost: &FrostSurface) -> bool {
        frost.radius_m().to_bits() == self.radius_m.to_bits()
            && frost.face_resolution() == self.face_resolution
    }

    fn spawn_available(&self,kind:RobotKind,ground:DVec3,verified_spawn:impl FnOnce(DVec3,RobotKind)->bool)->bool {
        !self.faulted&&self.robots.len()<MAX_ROBOTS&&self.next_robot.checked_add(1).is_some()
            &&normalized(ground).is_some()
            &&!self.robots.values().any(|r|surface_distance(r.ground,ground,self.radius_m)
                .is_none_or(|d|d<DISTANCE_EPS_M))
            &&verified_spawn(ground,kind)
    }
    pub(crate) fn quote_robot(&self,kind:RobotKind,ground:DVec3,
        verified_spawn:impl FnOnce(DVec3,RobotKind)->bool)->Result<RobotQuote,String> {
        if !self.spawn_available(kind,ground,verified_spawn){return Err("invalid or occupied robot spawn".into());}
        let p=self.settings.profile(kind);
        Ok(RobotQuote{id:RobotId(self.next_robot),kind,ground,euros:p.preis,width_m:p.breite_m,speed_m_s:p.tempo_m_pro_s})
    }
    /// The host authenticates the order, supplies the actual safe spawn
    /// position and owns payment. No ghost purchase or overlapping identical
    /// spawn anchor; caller must also check authored chassis/scene clearance.
    pub fn buy_robot(
        &mut self, kind: RobotKind, ground: DVec3, order: OrderId,
        verified_spawn: impl FnOnce(DVec3, RobotKind) -> bool,
        debit_once: impl FnOnce(OrderId, f64) -> Result<(), String>,
    ) -> Result<RobotId, String> {
        let i = usize::from(order.player);
        if order.seq == 0 || i >= self.orders.len() || self.orders[i].is_some_and(|seq| order.seq <= seq) {
            return Err("invalid or duplicate robot purchase/spawn".into());
        }
        let quote=self.quote_robot(kind,ground,verified_spawn)?;
        let id=quote.id;
        let next=self.next_robot.checked_add(1).ok_or("robot id exhausted")?;
        let euros=quote.euros;
        debit_once(order, euros)?;
        self.robots.insert(id, Robot {
            id, kind, ground, activity: RobotActivity::Idle, last_confirmed_m2: 0.0, heading_body:None, job: None,
        });
        self.paid.insert(id, PaidOrder { order, euros });
        self.orders[i] = Some(order.seq);
        self.next_robot = next;
        Ok(id)
    }

    /// The route represents a bounded, ordered sweep of real frost cells.
    /// No giant fine-grid scan, and no competing assignment of another active
    /// robot's cells. Clear waypoints can connect still-frozen portions.
    pub fn assign(
        &mut self, id: RobotId, frost: &FrostSurface, route: Vec<FrostCell>,
    ) -> Result<JobId, String> {
        if self.faulted || !self.same_frost(frost) || self.pending.contains_key(&id)
            || !self.robots.contains_key(&id) || !(2..=MAX_ROUTE_CELLS).contains(&route.len())
        {
            return Err("invalid robot area order".into());
        }
        let request=split_area_mission_request(&route)?;
        let (route,mission)=match request{
            Some((waypoints,centres))=>{
                let kind=self.robots.get(&id).ok_or("unknown actual robot")?.kind;
                let mission=AreaMission::new(frost,waypoints,centres.to_vec(),self.settings.profile(kind).breite_m)?;
                if !mission.any_cold(frost)?{return Err("area mission is already exactly clear".into());}
                (waypoints.to_vec(),Some(mission))
            },None=>(route.clone(),None),
        };
        let unique:BTreeSet<_>=route.iter().copied().collect();
        if unique.len()!=route.len()||route.iter().any(|c|frost.frost_cell(*c).is_none()){
            return Err("invalid robot route cells".into());
        }
        // Outstanding new area reservations exclude other jobs' actual
        // region, rather than only testing whether two waypoints coincide.
        if self.robots.values().any(|r|r.id!=id&&r.job.as_ref().is_some_and(|j|match (&mission,&j.mission){
            (Some(a),Some(b))=>a.overlaps(b,frost.radius_m()),
            (Some(a),None)=>j.remaining.iter().any(|&c|a.contains_cell(frost,c)),
            (None,Some(b))=>unique.iter().any(|&c|b.contains_cell(frost,c)),
            (None,None)=>j.remaining.iter().any(|c|unique.contains(c)),
        })){return Err("robot mission already reserved".into());}
        let remaining:VecDeque<_>=if mission.is_some(){VecDeque::new()}else{
            route.iter().copied().filter(|c|frost.frost_cell(*c).is_some_and(|v|v>0)).collect()
        };
        if mission.is_none()&&remaining.is_empty(){return Err("job is already clear".into());}
        // Reject literal antipodal route legs: their great circle is ambiguous.
        for n in 0..route.len() {
            let a = frost.cell_direction(route[n]).ok_or("bad route cell")?;
            let b = frost.cell_direction(route[(n+1)%route.len()]).ok_or("bad route cell")?;
            if a.dot(b) <= -1.0 + f64::EPSILON { return Err("antipodal robot route leg".into()); }
        }
        let job = JobId(self.next_job);
        self.next_job = self.next_job.checked_add(1).ok_or("job id exhausted")?;
        let robot = self.robots.get_mut(&id).expect("checked robot");
        robot.job = Some(Job { id: job, route, remaining, mission, cursor: 0, reached_route: false, paused: false });
        robot.activity = RobotActivity::Travelling;
        if robot.job.as_ref().is_some_and(|j|j.mission.is_some()){robot.last_confirmed_m2=0.;}
        Ok(job)
    }
    pub fn pause(&mut self, id: RobotId, paused: bool) -> Result<(), String> {
        if self.pending.contains_key(&id) { return Err("work receipt still pending".into()); }
        let robot = self.robots.get_mut(&id).ok_or("unknown robot")?;
        let job = robot.job.as_mut().ok_or("no current robot job")?;
        job.paused = paused;
        robot.activity = if paused { RobotActivity::Paused } else { RobotActivity::Travelling };
        if job.mission.is_some(){robot.last_confirmed_m2=0.;}
        Ok(())
    }
    pub fn cancel(&mut self, id: RobotId) -> Result<(), String> {
        if self.pending.contains_key(&id) { return Err("work receipt still pending".into()); }
        let robot = self.robots.get_mut(&id).ok_or("unknown robot")?;
        robot.job = None;
        robot.activity = RobotActivity::Idle;
        robot.last_confirmed_m2 = 0.0;
        Ok(())
    }

    /// One actual host frame. The support solver returns only a reached,
    /// grounded chassis position for the requested direction and time budget.
    /// It is not a teleport or permission to clear distant target cells.
    pub fn advance(
        &mut self, tick: u64, dt_s: f64, frost: &FrostSurface, permits: &[WorkPermit],
        traverse: impl FnMut(RobotId, RobotKind, DVec3, DVec3, f64) -> Option<DVec3>,
    ) -> Result<Vec<WorkIntent>, String> {
        self.advance_with_route_factor(tick,dt_s,frost,permits,1.0,traverse)
    }
    pub(crate) fn validate_route_factor(&self,factor:f64)->Result<(),String>{
        if !factor.is_finite()||factor<1.0||[RobotKind::Small,RobotKind::Large].into_iter().any(|kind|
            !(self.settings.profile(kind).tempo_m_pro_s*factor).is_finite()){
            return Err("invalid effective robot relocation factor".into());
        }Ok(())
    }
    /// Original E128 Robotics semantics: only non-work relocation is
    /// accelerated. Actual accepted ground traversal checks remain exact;
    /// no bonus to work travel, working m², heat rate, idle or parking.
    pub(crate) fn advance_with_route_factor(
        &mut self,tick:u64,dt_s:f64,frost:&FrostSurface,permits:&[WorkPermit],route_factor:f64,
        traverse:impl FnMut(RobotId,RobotKind,DVec3,DVec3,f64)->Option<DVec3>,
    )->Result<Vec<WorkIntent>,String>{
        self.advance_with_contact(tick,dt_s,frost,permits,route_factor,traverse,
            |_,_,old,reached,f|default_work_contact(old,reached,f))
    }
    /// Production scene may supply an actual original heat-anchor first
    /// ground contact. Missing/blocked contact never emits an unpaid intent.
    pub(crate) fn advance_with_contact(
        &mut self,tick:u64,dt_s:f64,frost:&FrostSurface,permits:&[WorkPermit],route_factor:f64,
        mut traverse:impl FnMut(RobotId,RobotKind,DVec3,DVec3,f64)->Option<DVec3>,
        mut contact:impl FnMut(RobotId,RobotKind,DVec3,DVec3,&FrostSurface)->Option<DVec3>,
    )->Result<Vec<WorkIntent>,String>{
        self.validate_route_factor(route_factor)?;
        if self.faulted || !self.same_frost(frost) || !self.pending.is_empty()
            || self.last_tick.is_some_and(|last| tick <= last)
            || !dt_s.is_finite() || !(0.0..=MAX_TICK_S).contains(&dt_s)
            || permits.len() > MAX_ROBOTS
        {
            return Err("invalid automation tick or unsettled receipt".into());
        }
        let mut allowed = BTreeMap::new();
        for permit in permits {
            if !self.robots.contains_key(&permit.robot) || !permit.seconds.is_finite()
                || !(0.0..=dt_s).contains(&permit.seconds)
                || allowed.insert(permit.robot, permit.seconds).is_some()
            {
                return Err("invalid or duplicate robot work permit".into());
            }
        }
        self.last_tick = Some(tick);
        let mut intents = Vec::new();
        for robot in self.robots.values_mut() {
            robot.last_confirmed_m2 = 0.0;
            let Some(job) = robot.job.as_mut() else { continue; };
            // V1: retire exactly one bounded geometrical cap per frame.
            // Historical unmarked routes retain their original scalar queue.
            if let Some(mission)=job.mission.as_mut(){
                if mission.failed||mission.retire_one(frost).is_err(){robot.activity=RobotActivity::Blocked;continue;}
            }else{
                for _ in 0..job.remaining.len().min(SCANS_PER_TICK){
                    let cell=job.remaining.pop_front().expect("bounded queue");
                    if frost.frost_cell(cell)!=Some(0){job.remaining.push_back(cell);}
                }
            }
            if !job.pending(){robot.job=None;robot.activity=RobotActivity::Complete;continue;}
            if job.paused { robot.activity = RobotActivity::Paused; continue; }
            let seconds = allowed.get(&robot.id).copied().unwrap_or(0.0);
            if seconds <= 0.0 { robot.activity = RobotActivity::WaitingSupply; continue; }
            let p = self.settings.profile(robot.kind);
            let Some((cursor,working,target,distance))=next_job_target(job,robot.ground,frost,self.radius_m)
                else{robot.activity=RobotActivity::Blocked;continue;};
            job.cursor=cursor;job.reached_route=working;
            let transit_speed=if !job.reached_route&&route_factor!=1.0 {
                p.tempo_m_pro_s*route_factor
            } else {p.tempo_m_pro_s};
            let Some((suggested,step))=suggested_step(robot.ground,target,distance,transit_speed,seconds,self.radius_m)
                else{robot.activity=RobotActivity::Blocked;continue;};
            let Some(reached) = traverse(robot.id, robot.kind, robot.ground, suggested, seconds) else {
                robot.activity = RobotActivity::Blocked;
                continue;
            };
            let traveled = surface_distance(robot.ground, reached, self.radius_m).unwrap_or(f64::INFINITY);
            let remaining = surface_distance(reached, target, self.radius_m).unwrap_or(f64::INFINITY);
            // Actual accepted direction must progress towards the route and
            // be limited to the configured reachable step. Fail closed on an
            // invalid scene witness instead of inventing movement or work.
            if normalized(reached).is_none() || traveled > step + DISTANCE_EPS_M
                || traveled <= DISTANCE_EPS_M || remaining >= distance
                || remaining + traveled > distance + DISTANCE_EPS_M
            {
                robot.activity = RobotActivity::Blocked;
                continue;
            }
            let old = robot.ground;
            let up=reached.normalize();let a=old.normalize();
            // The selected original sweep already validates this tangent.
            // A legacy numerical near-coincidence does not invalidate its
            // previously accepted canonical ground traversal or save format.
            if let Some(heading)=(up*up.dot(a)-a).try_normalize(){robot.heading_body=Some(heading);}
            robot.ground = reached;
            robot.activity = RobotActivity::Travelling;
            if !job.reached_route { continue; } // transport to the work area is not thaw work
            let radius_m=0.5*p.breite_m;
            let Some(center)=contact(robot.id,robot.kind,old,reached,frost).filter(|d|
                d.is_finite()&&(d.length_squared()-1.0).abs()<=1e-6
                    &&match &job.mission{
                        Some(m)=>m.accepts_contact(frost,*d,radius_m),
                        None=>brush_has_work(frost,*d,radius_m,&job.remaining),
                    })
                else{continue;};
            let budget_m2 = traveled * p.breite_m;
            if !budget_m2.is_finite() || budget_m2 <= 0.0 { continue; }
            let id = IntentId { tick, robot: robot.id, job: job.id };
            self.pending.insert(robot.id, id);
            intents.push(WorkIntent { owner: Arc::clone(&self.owner), id, center, radius_m, budget_m2 });
        }
        Ok(intents)
    }

    /// Consume the intent before calling the canonical host's real heat
    /// transaction ONCE. No monetary, area or story mutation from this module.
    /// A failed transaction/invalid receipt stops future automation; never retry
    /// an uncertain accepted pulse or pretend a positive area after zero heat.
    pub fn dispatch_once(
        &mut self, intent: WorkIntent,
        apply: impl FnOnce(&WorkIntent) -> Result<ThawDelta, String>,
    ) -> Result<ThawDelta, String> {
        if self.faulted || !Arc::ptr_eq(&intent.owner, &self.owner)
            || self.pending.get(&intent.id.robot) != Some(&intent.id) {
            return Err("stale or foreign automation intent".into());
        }
        self.pending.remove(&intent.id.robot);
        let delta = match apply(&intent) {
            Ok(delta) => delta,
            Err(error) => { self.faulted = true; return Err(error); }
        };
        let area = delta.newly_thawed_m2;
        let version = if self.face_resolution > 8192 { FINE_FROST_VERSION } else { FROST_VERSION };
        if delta.version != version || delta.radius_m.to_bits() != self.radius_m.to_bits()
            || delta.face_resolution != self.face_resolution
            || !area.is_finite() || area < 0.0
            || area > intent.budget_m2 + (intent.budget_m2 * 1e-10).max(1e-10)
            || (delta.changed_cells == 0) != (area == 0.0)
            || delta.changed_tiles.is_empty() != (area == 0.0)
        {
            self.faulted = true;
            return Err("foreign or invalid canonical automation receipt".into());
        }
        let robot = self.robots.get_mut(&intent.id.robot).expect("pending robot");
        robot.last_confirmed_m2 = area;
        robot.activity = if area > 0.0 { RobotActivity::Working } else { RobotActivity::Travelling };
        Ok(delta)
    }

    pub(crate) fn next_robot_id(&self) -> RobotId { RobotId(self.next_robot) }
    pub(crate) fn last_tick(&self) -> Option<u64> { self.last_tick }
    pub(crate) fn confirmed_job_frontier(&self)->u32{self.next_job}
    pub(crate) fn confirmed_read_settled(&self)->bool{
        !self.faulted&&self.pending.is_empty()&&self.paid.len()==self.robots.len()
            &&self.robots.keys().all(|id|self.paid.contains_key(id))
    }
    pub(crate) fn paid_rows(&self) -> impl Iterator<Item = (&Robot, PaidOrder)> {
        self.robots.values().map(|r| (r,self.paid[&r.id]))
    }

    pub(crate) fn snapshot(&self) -> Result<AutomationSnapshot, String> {
        if self.faulted || !self.pending.is_empty() || self.paid.len() != self.robots.len() {
            return Err("unsettled automation or missing purchase cannot be checkpointed".into());
        }
        Ok(AutomationSnapshot {
            settings: self.settings.clone(), radius_m: self.radius_m,
            face_resolution: self.face_resolution,
            robots: self.paid_rows().map(|(r,paid)| RobotRow {
                id: r.id, kind: r.kind, ground: r.ground, paid,
                job: r.job.as_ref().map(|j| JobRow {
                    id: j.id, route: j.route.clone(), remaining: match &j.mission{
                        Some(m)=>m.centres.clone(),None=>j.remaining.iter().copied().collect(),
                    },
                    cursor: j.cursor as u32|if j.mission.is_some(){AREA_MISSION_CURSOR_V1}else{0},
                    reached_route: j.reached_route, paused: j.paused,
                }),
            }).collect(),
            next_robot: self.next_robot, next_job: self.next_job,
            orders: self.orders, last_tick: self.last_tick,
        })
    }

    /// Reconstruct actual ownership, grounded positions and route progress
    /// into a detached state, with a new ephemeral intent provenance token.
    /// No purchase, work tick, area receipt, energy grant or payout is replayed.
    pub(crate) fn restore_snapshot(
        snap: AutomationSnapshot, expected: &RobotSettings, frost: &FrostSurface,
        mut verified_robot: impl FnMut(RobotId, RobotKind, DVec3) -> bool,
    ) -> Result<Self, String> {
        if snap.settings != *expected || snap.radius_m.to_bits() != frost.radius_m().to_bits()
            || snap.face_resolution != frost.face_resolution() || snap.robots.len() > MAX_ROBOTS
            || snap.next_robot as usize != snap.robots.len()
        {
            return Err("foreign or oversized automation snapshot".into());
        }
        let mut state = Self::new(expected.clone(),frost)?;
        let mut jobs = BTreeSet::new();
        let mut reserved = BTreeSet::new();
        for (index,row) in snap.robots.into_iter().enumerate() {
            let i = usize::from(row.paid.order.player);
            if row.id != RobotId(index as u32) || normalized(row.ground).is_none()
                || row.paid.order.seq == 0 || i >= state.orders.len() || state.orders[i].is_some_and(|seq| row.paid.order.seq <= seq)
                || row.paid.euros.to_bits() != expected.profile(row.kind).preis.to_bits()
                || state.robots.values().any(|r| surface_distance(r.ground,row.ground,frost.radius_m())
                    .is_none_or(|d| d < DISTANCE_EPS_M))
                || !verified_robot(row.id,row.kind,row.ground)
            {
                return Err("invalid restored robot identity/order/ground".into());
            }
            let job = if let Some(j) = row.job {
                // Explicit persisted recipe bit in private JobRow cursor.
                // No valid historical cursor can contain it. The V1 centre
                // list is immutable, never interpreted as legacy remaining
                // cells. Detached read rebuilds all local pending caps from
                // actual Frost; old rows retain exactly the old decoding.
                let area_v1=j.cursor&AREA_MISSION_CURSOR_V1!=0;
                let cursor=j.cursor&!AREA_MISSION_CURSOR_V1;
                if j.id.0>=snap.next_job||!jobs.insert(j.id)||!(2..=MAX_ROUTE_CELLS).contains(&j.route.len())
                    ||cursor as usize>=j.route.len()||(!j.reached_route&&cursor!=0){return Err("invalid restored job frontier".into());}
                let route:BTreeSet<_>=j.route.iter().copied().collect();
                if route.len()!=j.route.len()||j.route.iter().any(|c|frost.frost_cell(*c).is_none()){
                    return Err("invalid restored physical route".into());
                }
                let (remaining,mission)=if area_v1{
                    let mission=AreaMission::new(frost,&j.route,j.remaining,expected.profile(row.kind).breite_m)?;
                    if state.robots.values().any(|r|r.job.as_ref().is_some_and(|job|match &job.mission{
                        Some(other)=>mission.overlaps(other,frost.radius_m()),
                        None=>job.remaining.iter().any(|&c|mission.contains_cell(frost,c)),
                    })){return Err("overlapping restored area mission".into());}
                    (VecDeque::new(),Some(mission))
                }else{
                    let remaining:BTreeSet<_>=j.remaining.iter().copied().collect();
                    if j.remaining.is_empty()||j.remaining.len()>j.route.len()||remaining.len()!=j.remaining.len()
                        ||!remaining.is_subset(&route)||j.route.iter().any(|c|!remaining.contains(c)&&frost.frost_cell(*c)!=Some(0))
                        ||remaining.iter().any(|c|!reserved.insert(*c))
                        ||state.robots.values().any(|r|r.job.as_ref().and_then(|job|job.mission.as_ref()).is_some_and(|m|
                            remaining.iter().any(|&c|m.contains_cell(frost,c)))){
                        return Err("invalid restored historical job cells/reservations".into());
                    }
                    (j.remaining.into(),None)
                };
                for n in 0..j.route.len(){
                    let a=frost.cell_direction(j.route[n]).ok_or("bad restored route cell")?;
                    let b=frost.cell_direction(j.route[(n+1)%j.route.len()]).ok_or("bad restored route cell")?;
                    if a.dot(b)<=-1.0+f64::EPSILON{return Err("antipodal restored route".into());}
                }
                Some(Job{id:j.id,route:j.route,remaining,mission,cursor:cursor as usize,reached_route:j.reached_route,paused:j.paused})
            } else { None };
            let activity = match &job {
                Some(j) if j.paused => RobotActivity::Paused,
                Some(_) => RobotActivity::Travelling,
                None => RobotActivity::Idle,
            };
            state.orders[i] = Some(row.paid.order.seq);
            state.paid.insert(row.id,row.paid);
            state.robots.insert(row.id,Robot {
                id: row.id, kind: row.kind, ground: row.ground, activity,
                last_confirmed_m2: 0.0, heading_body:None, job,
            });
        }
        if state.orders != snap.orders {
            return Err("automation order frontier mismatch".into());
        }
        state.next_robot = snap.next_robot;
        state.next_job = snap.next_job;
        state.last_tick = snap.last_tick;
        Ok(state)
    }
}

#[cfg(test)]
mod remaining_brush_source_tests{
    use super::*;
    #[test]
    fn actual_dry_center_admits_only_current_assigned_frost_within_the_original_brush(){
        let mut frost=FrostSurface::new(2000.,crate::thaw::FINE_FACE_RESOLUTION).unwrap();
        let center=frost.cell_direction(frost.cell_at(DVec3::Y).unwrap()).unwrap();
        let inside=frost.cell_at((center+DVec3::X*0.00015).normalize()).unwrap();
        let outside=frost.cell_at((center+DVec3::X*0.00065).normalize()).unwrap();
        frost.apply_budgeted_disc(center,0.07,1.).unwrap();
        assert_eq!(frost.frost_at(center),Some(0));
        assert!(frost.frost_cell(inside).unwrap()>0&&frost.frost_cell(outside).unwrap()>0);
        assert!(default_work_contact(center,center,&frost).is_none()); // historical path unchanged
        assert!(brush_has_work(&frost,center,0.5,&VecDeque::from([inside])));
        assert!(!brush_has_work(&frost,center,0.5,&VecDeque::from([outside])));
        assert!(!brush_has_work(&frost,center,0.5,&VecDeque::new()));
        // Real canonical disc clears the in-brush assignment. A stale still
        // queued row is no longer sufficient; unassigned frost outside stays.
        let delta=frost.apply_budgeted_disc(center,0.5,10.).unwrap();
        assert!(delta.newly_thawed_m2>0.);
        assert_eq!(frost.frost_cell(inside),Some(0));
        assert!(!brush_has_work(&frost,center,0.5,&VecDeque::from([inside,outside])));
        assert!(frost.frost_cell(outside).unwrap()>0);
    }
}


#[cfg(test)]
mod e288_robot_operating_sources{
    use super::*;
    #[test]
    fn paid_engineering_rate_changes_real_kwh_not_funded_time_or_rank_zero(){
        let terms=RobotPowerTerms::from_toml("[waldroboter_strom]\nkleiner_roboter_kw=4.0\ngrosser_roboter_kw=18.0").unwrap();
        for kind in [RobotKind::Small,RobotKind::Large]{
            let original=terms.kwh(kind,0.5);
            assert_eq!(original.to_bits(),terms.kwh_with_efficiency(kind,0.5,1.).to_bits());
            let lower=terms.kwh_with_efficiency(kind,0.5,1.28);
            assert!(lower<original&&lower>0.);
            let funded=terms.seconds_with_efficiency(kind,lower,1.,1.28);
            assert!(funded>0.499&&funded<=0.5&&terms.kwh_with_efficiency(kind,funded,1.28)<=lower);
            assert_eq!(terms.seconds_with_efficiency(kind,0.,1.,1.28),0.);
        }
        assert!(terms.validate_efficiency(f64::NAN).is_err());
        assert!(terms.validate_efficiency(0.99).is_err());
    }
    #[test]
    fn same_route_preflight_and_accepted_heading_without_renderer(){
        let frost=FrostSurface::new(2000.,crate::thaw::FINE_FACE_RESOLUTION).unwrap();
        let settings=RobotSettings::from_toml(include_str!("../../assets/balancing.toml")).unwrap();
        let mut robots=GlobalAutomation::new(settings,&frost).unwrap();
        let start=DVec3::Y*2000.;
        let id=robots.buy_robot(RobotKind::Small,start,OrderId{player:0,seq:1},|_,_|true,|_,_|Ok(())).unwrap();
        let route=[(DVec3::Y+DVec3::X*0.005).normalize(),(DVec3::Y+DVec3::X*0.01).normalize()]
            .into_iter().map(|d|frost.cell_at(d).unwrap()).collect();
        robots.assign(id,&frost,route).unwrap();
        let expected=robots.robots()[&id].planned_direction(&frost,robots.profile(RobotKind::Small),0.25,1.17).unwrap();
        assert!(robots.advance_with_route_factor(1,1.,&frost,&[],1.17,|_,_,_,_,_|panic!("unfunded traversal")).unwrap().is_empty());
        assert_eq!(robots.robots()[&id].ground,start);
        assert!(robots.advance_with_route_factor(2,1.,&frost,&[WorkPermit{robot:id,seconds:0.25}],1.17,
            |_,_,_,toward,_|{assert_eq!(toward,expected);Some(toward*2000.)}).unwrap().is_empty());
        let r=&robots.robots()[&id];assert!(r.ground.distance(start)>0.);
        let heading=r.heading_body().unwrap();
        assert!(heading.is_normalized()&&heading.dot(r.ground.normalize()).abs()<1e-8);
        assert_eq!(r.last_confirmed_m2,0.);
    }
    #[test]
    fn explicit_kw_bounds_permit_and_empty_storage_waits_before_resume(){
        let terms=RobotPowerTerms::from_toml("[waldroboter_strom]\nkleiner_roboter_kw=4.0\ngrosser_roboter_kw=18.0").unwrap();
        assert!(RobotPowerTerms::from_toml("[waldroboter_strom]\nkleiner_roboter_kw=0.0\ngrosser_roboter_kw=18.0").is_err());
        for kind in [RobotKind::Small,RobotKind::Large]{
            let offered=terms.kwh(kind,0.25);
            let seconds=terms.seconds(kind,offered,0.8);
            assert!(seconds>0.249&&seconds<=0.25&&terms.kwh(kind,seconds)<=offered);
            assert_eq!(terms.seconds(kind,0.,1.),0.);
        }
        let frost=FrostSurface::new(2000.,crate::thaw::FINE_FACE_RESOLUTION).unwrap();
        let settings=RobotSettings::from_toml(include_str!("../../assets/balancing.toml")).unwrap();
        let mut robots=GlobalAutomation::new(settings,&frost).unwrap();
        let start=DVec3::Y;
        let id=robots.buy_robot(RobotKind::Small,start,OrderId{player:0,seq:1},|_,_|true,|_,_|Ok(())).unwrap();
        let route=[(start+DVec3::X*0.005).normalize(),(start+DVec3::X*0.01).normalize()]
            .into_iter().map(|dir|frost.cell_at(dir).unwrap()).collect();
        robots.assign(id,&frost,route).unwrap();
        assert!(robots.robots()[&id].needs_operating_power(&frost));
        assert!(robots.advance(1,1.,&frost,&[],|_,_,_,_,_|panic!("unfunded robot moved")).unwrap().is_empty());
        assert_eq!(robots.robots()[&id].activity,RobotActivity::WaitingSupply);
        assert_eq!(robots.robots()[&id].ground,start);
        let granted=terms.seconds(RobotKind::Small,terms.kwh(RobotKind::Small,0.25),1.);
        assert!(robots.advance(2,1.,&frost,&[WorkPermit{robot:id,seconds:granted}],|_,_,_,toward,_|Some(toward)).unwrap().is_empty());
        let traveled=surface_distance(start,robots.robots()[&id].ground,2000.).unwrap();
        assert!(traveled>0.&&traveled<=robots.profile(RobotKind::Small).tempo_m_pro_s*granted+1e-7);
        assert_eq!(robots.robots()[&id].activity,RobotActivity::Travelling);
        robots.pause(id,true).unwrap();
        assert!(!robots.robots()[&id].needs_operating_power(&frost));
    }
}


#[cfg(test)]
mod area_mission_regressions{
    use super::*;
    fn settings()->RobotSettings{RobotSettings::from_toml(include_str!("../../assets/balancing.toml")).unwrap()}
    fn actual_cell(frost:&FrostSurface,x_m:f64,z_m:f64)->FrostCell{
        frost.cell_at((DVec3::Y+(DVec3::X*x_m+DVec3::Z*z_m)/frost.radius_m()).normalize()).unwrap()
    }
    fn buy(state:&mut GlobalAutomation,frost:&FrostSurface,cell:FrostCell)->RobotId{
        state.buy_robot(RobotKind::Small,frost.cell_direction(cell).unwrap()*frost.radius_m(),OrderId{player:0,seq:1},|_,_|true,|_,_|Ok(())).unwrap()
    }
    #[test]
    fn centred_index_keeps_exact_overlap_at_boundaries_and_disjoint_tracks(){
        for planet in [1000.,2000.,6250.]{
            for axis in [DVec3::Y,DVec3::new(1.,1.,0.).normalize(),-DVec3::Z]{
                let u=if axis.z.abs()>0.5{DVec3::X}else{axis.cross(DVec3::Z).normalize()};
                let v=axis.cross(u).normalize();
                let direction=|x:f64,y:f64|(axis+(u*x+v*y)/planet).normalize();
                let caps:Vec<_>=(0..MAX_AREA_MISSION_CAPS).map(|i|
                    MissionCap::new(direction((i%32) as f64*0.8,(i/32) as f64*0.8),0.15,planet).unwrap()).collect();
                let index=MissionCentreIndex::new(&caps);
                for brush in [0.06,0.15,0.73,2.]{
                    let chord=2.*((brush+0.15)/planet*0.5).sin();
                    let limit=(chord+1e-14).powi(2);
                    for i in [0,5,31,255,488,1023]{
                        for n in [-1e-8,0.,1e-8,0.17,0.8]{
                            let p=direction((i%32)as f64*0.8+brush+0.15+n,(i/32)as f64*0.8);
                            let linear=caps.iter().any(|a|a.center.distance_squared(p)<=limit);
                            assert_eq!(index.any_within(&caps,p,limit),linear);
                        }
                        // Exact equality and immediately neighbouring
                        // representable squared-chord thresholds.
                        let p=direction((i%32)as f64*0.8+0.12,(i/32)as f64*0.8);
                        let d=caps[i].center.distance_squared(p);
                        for bound in [f64::from_bits(d.to_bits()-1),d,f64::from_bits(d.to_bits()+1)]{
                            let linear=caps.iter().any(|c|c.center.distance_squared(p)<=bound);
                            assert_eq!(index.any_within(&caps,p,bound),linear);
                            assert_eq!(linear,bound>=d);
                        }
                    }
                }
                // Interior hole of a lattice: no overlap, yet inside its
                // enclosing bounds. Confirm strict original predicates, with
                // far fewer actual cap comparisons than the full array.
                let p=direction(4.4,4.4);let r=2.*(0.15/planet*0.5).sin();let limit=r*r;
                let mut visits=0;
                let got=index.any(&caps,p,limit,|c|{visits+=1;c.contains(p)});
                assert_eq!(got,caps.iter().any(|c|c.contains(p)));assert!(!got);
                assert!(visits<caps.len()/8);
            }
        }
    }
    #[test]
    fn actual_mission_overlap_and_cell_membership_match_the_old_cartesian_oracle(){
        let frost=FrostSurface::new_compact(2000.,crate::thaw::FINE_FACE_RESOLUTION).unwrap();
        let route=[actual_cell(&frost,-2.,0.),actual_cell(&frost,2.,0.)];
        let centres=|z:f64|(0..12).map(|i|actual_cell(&frost,i as f64*0.35-2.,z)).collect();
        let a=AreaMission::new(&frost,&route,centres(0.),0.375).unwrap();
        for (z,w) in [(0.,0.375),(0.14,0.375),(0.4,0.375),(0.4,0.8),(2.,0.375)]{
            let b=AreaMission::new(&frost,&route,centres(z),w).unwrap();
            let chord=2.*((a.radius_m+b.radius_m)/frost.radius_m()*0.5).sin();
            let limit=(chord+1e-14).powi(2);
            let linear=a.caps.iter().any(|x|b.caps.iter().any(|y|x.center.distance_squared(y.center)<=limit));
            assert_eq!(a.overlaps(&b,frost.radius_m()),linear);
            assert_eq!(b.overlaps(&a,frost.radius_m()),linear);
            for j in 0..21{
                let c=actual_cell(&frost,j as f64*0.2-2.,z);
                let p=frost.cell_direction(c).unwrap();
                assert_eq!(b.contains_cell(&frost,c),b.caps.iter().any(|cap|cap.contains(p)));
                assert_eq!(a.contains_cell(&frost,c),a.caps.iter().any(|cap|cap.contains(p)));
            }
        }
        let invalid=FrostCell{face:FrostFace::PosX,x:u32::MAX,y:u32::MAX};
        assert!(a.contains_cell(&frost,invalid)); // strict original fail-closed
    }
    #[test]
    fn sparse_dry_waypoints_and_centres_do_not_retire_cold_band_or_suppress_work(){
        let mut frost=FrostSurface::new_compact(2000.,crate::thaw::FINE_FACE_RESOLUTION).unwrap();
        let route=[actual_cell(&frost,-0.5,0.),actual_cell(&frost,0.5,0.)];
        let middle=actual_cell(&frost,0.,0.);let between=actual_cell(&frost,0.25,0.15);
        let centres=[route[0],middle,route[1]];
        for &c in &centres{
            frost.apply_budgeted_disc(frost.cell_direction(c).unwrap(),0.07,1.).unwrap();
            assert_eq!(frost.frost_cell(c),Some(0));
        }
        assert!(frost.frost_cell(between).unwrap()>0);
        let settings=settings();let mut state=GlobalAutomation::new(settings.clone(),&frost).unwrap();
        let id=buy(&mut state,&frost,route[0]);
        assert!(state.assign(id,&frost,route.to_vec()).is_err()); // old sparse order regards it as clear
        let request=area_mission_request(&route,&centres).unwrap();
        state.assign(id,&frost,request).unwrap();
        assert_eq!(state.robots()[&id].mission_centres(),Some(centres.as_slice()));
        assert!(state.robots()[&id].needs_operating_power(&frost));
        // Clear *contact centre* but still-cold actual cap. The fixture
        // supplies a grounded 0.5m swept movement and real canonical cap
        // mutation. No area/payment is minted by the mission mask itself.
        let middle_dir=frost.cell_direction(middle).unwrap();let radius=frost.radius_m();
        let intents=state.advance_with_contact(1,0.25,&frost,&[WorkPermit{robot:id,seconds:0.25}],1.,
            |_,_,_,towards,_|Some(towards*radius),|_,_,_,_,_|Some(middle_dir)).unwrap();
        assert_eq!(intents.len(),1);
        let receipt=state.dispatch_once(intents.into_iter().next().unwrap(),|work|
            frost.apply_budgeted_disc(work.center(),work.radius_m(),work.budget_m2())).unwrap();
        assert!(receipt.newly_thawed_m2>0.);assert!(state.robots()[&id].job().is_some());
        // Store/restore all immutable mission centres; no pending-progress
        // or false completion replay. Exact bytes at the same actual cut.
        let bytes=postcard::to_stdvec(&state.snapshot().unwrap()).unwrap();
        let snapshot:AutomationSnapshot=postcard::from_bytes(&bytes).unwrap();
        let mut restored=GlobalAutomation::restore_snapshot(snapshot,&settings,&frost,|_,_,_|true).unwrap();
        assert_eq!(postcard::to_stdvec(&restored.snapshot().unwrap()).unwrap(),bytes);
        assert!(restored.robots()[&id].job().is_some());
        // Player/other owner clears the actual whole region. A bounded
        // retirement pass per frame completes without any heat intent.
        frost.apply_budgeted_disc(middle_dir,2.,100.).unwrap();
        for tick in 2..=4{
            let intents=restored.advance_with_contact(tick,0.25,&frost,&[],1.,
                |_,_,_,_,_|panic!("fully cleared mission cannot spend fresh power"),|_,_,_,_,_|None).unwrap();
            assert!(intents.is_empty());
        }
        assert!(restored.robots()[&id].job().is_none());assert_eq!(restored.robots()[&id].activity,RobotActivity::Complete);
    }
    #[test]
    fn mission_region_exact_cold_scalar_at_both_sides_of_cube_edge(){
        let mut frost=FrostSurface::new_compact(2000.,crate::thaw::FINE_FACE_RESOLUTION).unwrap();
        let direction=DVec3::new(1.,1.,0.).normalize();let tangent=DVec3::new(1.,-1.,0.).normalize();
        let a=frost.cell_at((direction+tangent*0.00006).normalize()).unwrap();
        let b=frost.cell_at((direction-tangent*0.00006).normalize()).unwrap();assert_ne!(a.face,b.face);
        let centre=frost.cell_direction(a).unwrap();let cap=MissionCap::new(centre,0.38,2000.).unwrap();
        assert!(cap.contains(frost.cell_direction(b).unwrap()));
        frost.apply_budgeted_disc(centre,0.05,1.).unwrap();assert_eq!(frost.frost_cell(a),Some(0));
        assert!(mission_cold(&frost,cap,None).unwrap());
        frost.apply_budgeted_disc(direction,1.,10.).unwrap();
        assert!(!mission_cold(&frost,cap,None).unwrap());
    }
}
