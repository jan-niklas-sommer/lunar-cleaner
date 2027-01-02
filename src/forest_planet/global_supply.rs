//! E268 host-side ForestSurfaceV1 supply. Real litres, kWh, ground metres
//! and stable supply IDs; no terrain mutation, old volume cells, wallet or
//! area payout. The native host supplies grounded scene witnesses and the
//! existing authenticated purchase/receipt owner.
use bevy::math::DVec3;
use serde::{Deserialize, Deserializer, Serialize, Serializer, ser::SerializeTuple, de::{self, SeqAccess, Visitor}};
use std::{collections::{BTreeMap, BTreeSet}, marker::PhantomData, sync::Arc};

// Explicit next selected generator proof; historical supply/checkpoint types below are unchanged.
#[path = "global_gas_generator.rs"]
pub(crate) mod gas_generator;
#[path = "global_generator_power.rs"]
pub(crate) mod generator_power;
use self::gas_generator::FrozenGasGeneratorTerms;
use self::generator_power::{GeneratorLink,GeneratorPowerSnapshot};

pub(crate) const GAS_CATALOG_VERSION:u32=1; // shared actual immutable seeded catalogue recipe
pub(crate) const MAX_BUILDINGS: usize = 512; // bounded topology/query work, not pricing
const MAX_REQUESTS: usize = 128;
pub(crate) const MAX_POWERED_ROBOTS:usize=64;
pub(crate) const MAX_TICK_S: f64 = 1.0; // no unbounded offline catch-up
pub(crate) const MIN_PIPE_M: f64 = 1.0; // existing supply/placement.rs route minimum

macro_rules! id {
    ($name:ident) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
        pub struct $name(pub u32);
    };
}
id!(BuildingId);
id!(GasFieldId);
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct OrderId {
    pub player: u8,
    pub seq: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildKind {
    Gasanschluss { field: GasFieldId },
    Pipeline { from: BuildingId },
    Speicher,
    Solarzelle { speicher: BuildingId },
    // Append only: original enum tags 0..3 retain their exact old bytes.
    GasGenerator { from: BuildingId, speicher: BuildingId },
}
/// Exact actual resolved ground anchors. Old witness callbacks deliberately
/// cannot accept a generator by silently dropping one of its connections.
#[derive(Clone,Copy,Debug,PartialEq)]
pub enum BuildLinks{None,One(DVec3),Generator{gas_from:DVec3,storage:DVec3}}
impl BuildLinks{
    pub(crate) fn legacy(self)->Option<Option<DVec3>>{match self{Self::None=>Some(None),Self::One(p)=>Some(Some(p)),Self::Generator{..}=>None}}
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct SupplySettings {
    pub gasanschluss_preis: f64,
    pub pipeline_preis_pro_m: f64,
    pub gas_l_pro_s: f64,
    pub solarzelle_preis: f64,
    pub solarzelle_kw: f64,
    pub speicher_preis: f64,
    pub speicher_kwh: f64,
    pub ladeleistung_kw: f64,
    pub baureichweite_m: f64,
    pub versorgungsradius_m: f64,
    pub bauabstand_m: f64,
    pub kabel_max_m: f64,
}
impl SupplySettings {
    pub fn from_toml(source: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Config { versorgung: SupplySettings }
        let cfg: Config = toml::from_str(source).map_err(|e| e.to_string())?;
        cfg.versorgung.validate()?;
        Ok(cfg.versorgung)
    }
    fn validate(&self) -> Result<(), String> {
        let terms = [
            self.gasanschluss_preis, self.pipeline_preis_pro_m, self.gas_l_pro_s,
            self.solarzelle_preis, self.solarzelle_kw, self.speicher_preis,
            self.speicher_kwh, self.ladeleistung_kw, self.baureichweite_m,
            self.versorgungsradius_m, self.bauabstand_m, self.kabel_max_m,
        ];
        if terms.iter().any(|v| !v.is_finite() || *v <= 0.0) {
            return Err("invalid frozen supply settings".into());
        }
        Ok(())
    }
}

pub(crate) fn surface_distance(a: DVec3, b: DVec3, radius_m: f64) -> Option<f64> {
    let a = a.try_normalize()?;
    let b = b.try_normalize()?;
    let d = a.cross(b).length().atan2(a.dot(b)) * radius_m;
    d.is_finite().then_some(d)
}
fn valid_position(p: DVec3) -> bool {
    p.is_finite() && p.try_normalize().is_some()
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Building {
    pub id: BuildingId,
    pub kind: BuildKind,
    pub ground: DVec3,
}

/// Bounded serde visitor for optional checkpoint rows. Refuse an oversized
/// length before allocating, including nested route vectors in automation.
pub(crate) fn bounded_rows<'de, D, T, const LIMIT: usize>(d: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Rows<T, const LIMIT: usize>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const LIMIT: usize> Visitor<'de> for Rows<T, LIMIT> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            write!(f, "at most {LIMIT} checkpoint rows")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
            if seq.size_hint().is_some_and(|n| n > LIMIT) {
                return Err(de::Error::custom("checkpoint row count exceeds limit"));
            }
            let mut rows = Vec::new();
            while let Some(row) = seq.next_element()? {
                if rows.len() == LIMIT {
                    return Err(de::Error::custom("checkpoint row count exceeds limit"));
                }
                rows.push(row);
            }
            Ok(rows)
        }
    }
    d.deserialize_seq(Rows::<T, LIMIT>(PhantomData))
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) struct PaidOrder {
    pub(crate) order: OrderId,
    pub(crate) euros: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct BuildingRow {
    building: Building,
    paid: PaidOrder,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct SupplySnapshot {
    settings: SupplySettings,
    radius_m: f64,
    #[serde(deserialize_with = "bounded_buildings")]
    buildings: Vec<BuildingRow>,
    #[serde(deserialize_with = "bounded_fields")]
    revealed: Vec<(GasFieldId, DVec3)>,
    #[serde(deserialize_with = "bounded_stocks")]
    stored_kwh: Vec<(BuildingId, f64)>,
    next_id: u32,
    revision: u64,
    orders: [Option<u32>; 2],
    last_tick: Option<u64>,
}
impl SupplySnapshot {
    /// Both states are detached-restore validated. Discovered fields and
    /// purchased stationary buildings cannot disappear or change location.
    /// Stored energy may legitimately rise or fall across frames.
    pub(crate) fn validate_successor(&self,new:&Self)->Result<(),String> {
        fn same_ground(a:DVec3,b:DVec3)->bool {
            a.x.to_bits()==b.x.to_bits()&&a.y.to_bits()==b.y.to_bits()&&a.z.to_bits()==b.z.to_bits()
        }
        if self.settings!=new.settings||self.radius_m.to_bits()!=new.radius_m.to_bits()
            ||self.next_id>new.next_id||self.revision>new.revision||self.last_tick>new.last_tick
            ||self.buildings.len()>new.buildings.len()||self.revealed.len()>new.revealed.len()
            ||self.orders.iter().zip(new.orders).any(|(a,b)|*a>b)
            ||!self.buildings.iter().zip(&new.buildings).all(|(a,b)|
                a.building.id==b.building.id&&a.building.kind==b.building.kind
                &&same_ground(a.building.ground,b.building.ground)
                &&a.paid.order==b.paid.order&&a.paid.euros.to_bits()==b.paid.euros.to_bits())
        {return Err("restored supply loses or changes accepted stationary topology".into());}
        for (id,ground) in &self.revealed {
            let i=new.revealed.binary_search_by_key(id,|(id,_)|*id)
                .map_err(|_|"revealed gas field removed")?;
            if !same_ground(*ground,new.revealed[i].1) {return Err("revealed gas field anchor rewritten".into());}
        }
        Ok(())
    }
}
fn bounded_buildings<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<BuildingRow>, D::Error> {
    bounded_rows::<D, BuildingRow, MAX_BUILDINGS>(d)
}
fn bounded_fields<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(GasFieldId, DVec3)>, D::Error> {
    bounded_rows::<D, (GasFieldId, DVec3), MAX_BUILDINGS>(d)
}
fn bounded_stocks<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(BuildingId, f64)>, D::Error> {
    bounded_rows::<D, (BuildingId, f64), MAX_BUILDINGS>(d)
}

/// One validated placement proposal. Consumed on purchase; obsolete topology
/// cannot be charged. The debit callback is the canonical host's existing
/// transaction owner, not a balance implemented here.
pub struct BuildQuote {
    owner: Arc<()>,
    revision: u64,
    building: Building,
    price: f64,
    gas_root: Option<BuildingId>,
    generator_link:Option<GeneratorLink>,
}
impl BuildQuote {
    pub fn price(&self) -> f64 { self.price }
    pub fn building(&self) -> &Building { &self.building }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum ConsumerId {
    Vehicle(u32),
    Robot(u32),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Commodity { Gas, Power }

// Paid service endpoints on the unit sphere: the components of two points
// inside the same service radius differ by at most their chord length.
// One padded chord-wide Cartesian bin therefore needs only its 26 neighbours.
// No chart seam or polar singularity, and the original arc/rank still decides
// every grant. Keeping ID lists also provides the small-network fast path.
#[derive(Clone,Copy,Debug)]
struct ServiceTap{id:BuildingId,ground:DVec3}
#[derive(Clone,Debug)]
struct ServiceTapIndex{
    width:f64,
    full_scan:bool,
    all:[Vec<ServiceTap>;2],
    bins: BTreeMap<(Commodity,[i32;3]), Vec<usize>>,
}
impl ServiceTapIndex{
    fn new(reach:f64,radius:f64)->Self{
        let angle=(reach/radius).min(std::f64::consts::PI);
        let width=(2.*(angle*0.5).sin()+64.*f64::EPSILON).max(1./65536.);
        Self{width,full_scan:radius<f64::MIN_POSITIVE*65536.||angle>=std::f64::consts::PI,
            all:Default::default(),bins:BTreeMap::new()}
    }
    fn bin(&self,p:DVec3)->Option<[i32;3]>{
        let p=p.try_normalize()?;
        // Never reinterpret a degenerate normalized axis as a valid cell.
        if !p.is_finite()||(p.length_squared()-1.).abs()>32.*f64::EPSILON{return None;}
        Some(p.to_array().map(|x|(x/self.width).floor() as i32))
    }
    fn install(&mut self,b:&Building){
        let kind=match b.kind{BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..}=>Commodity::Gas,
            BuildKind::Speicher=>Commodity::Power,_=>return};
        self.insert(kind,ServiceTap{id:b.id,ground:b.ground});
    }
    fn insert(&mut self, kind:Commodity, tap:ServiceTap){
        let index=self.all[kind as usize].len();
        self.all[kind as usize].push(tap);
        if self.full_scan{return;}
        if let Some(cell)=self.bin(tap.ground){self.bins.entry((kind,cell)).or_default().push(index);}
        else{self.full_scan=true;} // exceptional unit conversion: use exact old scan
    }
    fn near(&self,kind:Commodity,p:DVec3)->impl Iterator<Item=ServiceTap>+'_{
        let all=self.all[kind as usize].as_slice();
        let base=if all.len()>12&&!self.full_scan{self.bin(p)}else{None};
        let cells=if base.is_some(){27}else{0};
        let [x,y,z]=base.unwrap_or([0;3]);
        let linear=if cells==0{all}else{&[]};
        linear.iter().copied().chain((0..cells).flat_map(move |i|{
            self.bins.get(&(kind,[x+i%3-1,y+i/3%3-1,z+i/9-1]))
                .into_iter().flatten().map(move |&i|all[i])
        }))
    }
    /// Conservative broad phase for a swept spherical arc, never endpoints
    /// alone. A cap touching the arc is within reach + HALF its length of the
    /// midpoint (triangle inequality). Cartesian bins avoid chart seams. Large
    /// windows / tiny networks deliberately fall back to the exact full scan.
    fn sweep(&self,a:DVec3,b:DVec3,theta:f64)->impl Iterator<Item=ServiceTap>+'_ {
        let kind=Commodity::Power;
        let all=self.all[kind as usize].as_slice();
        let k=1.+((2.*(theta*0.25).sin()+64.*f64::EPSILON)/self.width).ceil();
        let window=(!self.full_scan && all.len()>12 && k<=3.)
            .then(||self.bin(a+b)).flatten().map(|base|(base,k as i32));
        let ([x,y,z],r)=window.unwrap_or(([0;3],0));
        let n=2*r+1;
        let cells=if window.is_some(){n*n*n}else{0};
        let linear=if cells==0{all}else{&[]};
        linear.iter().copied().chain((0..cells).flat_map(move|i|{
            self.bins.get(&(kind,[x+i%n-r,y+i/n%n-r,z+i/(n*n)-r]))
                .into_iter().flatten().map(move|&j|all[j])
        }))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ServiceNeed {
    GasLitres(f64),
    PowerKwh(f64),
}
impl ServiceNeed {
    fn parts(self) -> (Commodity, f64) {
        match self {
            Self::GasLitres(v) => (Commodity::Gas, v),
            Self::PowerKwh(v) => (Commodity::Power, v),
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct ServiceRequest {
    pub consumer: ConsumerId,
    pub ground: DVec3,
    pub need: ServiceNeed,
}
/// Non-Clone, one returned grant per accepted demand in one monotone host
/// tick. The canonical consumer consumes it once, never converts litres or
/// kWh directly to thaw metres squared.
#[derive(Debug)]
pub struct ServiceGrant {
    owner: Arc<()>,
    tick: u64,
    consumer: ConsumerId,
    source: BuildingId,
    tap: BuildingId,
    delivered: ServiceNeed,
}
impl ServiceGrant {
    pub fn source(&self) -> BuildingId { self.source }
    pub fn tap(&self) -> BuildingId { self.tap }
}
/// Actual consumed source debit. Private contents retain the exact supply
/// owner and one pending frame until the canonical vehicle installation.
pub(crate) struct ConsumedServiceGrant(ServiceGrant);
impl ConsumedServiceGrant{
    pub(crate) fn tick(&self)->u64{self.0.tick}
    pub(crate) fn consumer(&self)->ConsumerId{self.0.consumer}
    pub(crate) fn source(&self)->BuildingId{self.0.source}
    pub(crate) fn delivered_kwh(&self)->f64{match self.0.delivered{ServiceNeed::PowerKwh(v)=>v,_=>0.}}
    /// Actual representable battery increase cannot exceed source withdrawal.
    /// Sub-ULP loss is retained explicitly in the two different totals.
    pub(crate) fn confirm_installed(self,added:f64)->Result<InstalledServiceGrant,String>{
        let withdrawn=self.delivered_kwh();
        if !added.is_finite()||added<0.||withdrawn<=0.||added>withdrawn{return Err("invalid actual storage installation".into());}
        Ok(InstalledServiceGrant{consumed:self,added})
    }
}
pub(crate) struct InstalledServiceGrant{consumed:ConsumedServiceGrant,added:f64}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct PowerDeliveryRead{pub source:BuildingId,pub consumer:ConsumerId,pub withdrawn_kwh:f64,pub installed_kwh:f64,pub frame:u64}
#[derive(Clone,Copy,Debug,Default,PartialEq,Serialize,Deserialize)]
pub(crate) struct VehiclePowerFrontier{pub(crate) withdrawn:f64,pub(crate) installed:f64,pub(crate) count:u64,pub(crate) last_frame:u64}
impl VehiclePowerFrontier{
    fn valid(self,tick:u64)->bool{
        self.withdrawn.is_finite()&&self.withdrawn>=0.&&self.installed.is_finite()&&self.installed>=0.
            &&self.installed<=self.withdrawn&&self.last_frame<=tick&&self.count<=self.last_frame
            &&(self.count==0)==(self.last_frame==0)&&(self.count==0)==(self.withdrawn==0.)
    }
}
#[derive(Clone,Copy,Debug,Default,PartialEq,Serialize,Deserialize)]
struct SourcePower{generated:f64,withdrawn:f64,gen_count:u64,out_count:u64,last_gen:u64,last_out:u64}
#[derive(Clone,Debug)]
pub(crate) struct StoragePowerSnapshot{
    schema:u16,
    sources:Vec<(BuildingId,SourcePower)>,
    solar_links:Vec<(BuildingId,BuildingId)>, // actual ordered paid panel -> storage IDs
    vehicles:[VehiclePowerFrontier;5],
    // Only the explicit E288 schema adds a bounded, sorted robot receipt map.
    // Zero legacy vehicle records are proof of no player-energy debit, not
    // a battery value used by live movement or presentation.
    robots:Vec<(u32,VehiclePowerFrontier)>,
}
#[derive(Deserialize)]
struct PowerRows(#[serde(deserialize_with="bounded_power_rows")]Vec<(BuildingId,SourcePower)>);
#[derive(Deserialize)]
struct SolarLinks(#[serde(deserialize_with="bounded_solar_links")]Vec<(BuildingId,BuildingId)>);
#[derive(Deserialize)]
struct RobotPowerRows(#[serde(deserialize_with="bounded_robot_power_rows")]Vec<(u32,VehiclePowerFrontier)>);
fn bounded_robot_power_rows<'de,D:Deserializer<'de>>(d:D)->Result<Vec<(u32,VehiclePowerFrontier)>,D::Error>{
    bounded_rows::<D,(u32,VehiclePowerFrontier),MAX_POWERED_ROBOTS>(d)
}
// The actual checkpoint uses postcard (tuples have no length prefix).
// Preserve the exact old four-field struct encoding for schema1 and add a
// fifth field only for explicitly selected schema2. Reject unknown schemas
// before attempting to interpret the remainder of an outer checkpoint.
impl Serialize for StoragePowerSnapshot{
    fn serialize<S:Serializer>(&self,s:S)->Result<S::Ok,S::Error>{
        if self.schema!=1&&self.schema!=2{return Err(serde::ser::Error::custom("unknown storage receipt schema"));}
        let mut seq=s.serialize_tuple(if self.schema==1{4}else{5})?;
        seq.serialize_element(&self.schema)?;
        seq.serialize_element(&self.sources)?;
        seq.serialize_element(&self.solar_links)?;
        seq.serialize_element(&self.vehicles)?;
        if self.schema==2{seq.serialize_element(&self.robots)?;}
        seq.end()
    }
}
impl<'de> Deserialize<'de> for StoragePowerSnapshot{
    fn deserialize<D:Deserializer<'de>>(d:D)->Result<Self,D::Error>{
        struct PowerVisitor;
        impl<'de> Visitor<'de> for PowerVisitor{
            type Value=StoragePowerSnapshot;
            fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("versioned storage receipt proof")}
            fn visit_seq<A:SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{
                let schema:u16=seq.next_element()?.ok_or_else(||de::Error::custom("missing storage schema"))?;
                if schema!=1&&schema!=2{return Err(de::Error::custom("unknown storage receipt schema"));}
                let PowerRows(sources)=seq.next_element()?.ok_or_else(||de::Error::custom("missing storage sources"))?;
                let SolarLinks(solar_links)=seq.next_element()?.ok_or_else(||de::Error::custom("missing solar links"))?;
                let vehicles=seq.next_element()?.ok_or_else(||de::Error::custom("missing historical vehicle receipts"))?;
                let robots=if schema==2{
                    let RobotPowerRows(rows)=seq.next_element()?.ok_or_else(||de::Error::custom("missing robot receipts"))?;
                    rows
                }else{Vec::new()};
                Ok(StoragePowerSnapshot{schema,sources,solar_links,vehicles,robots})
            }
        }
        d.deserialize_tuple(5,PowerVisitor)
    }
}
fn bounded_power_rows<'de,D:Deserializer<'de>>(d:D)->Result<Vec<(BuildingId,SourcePower)>,D::Error>{
    bounded_rows::<D,(BuildingId,SourcePower),MAX_BUILDINGS>(d)
}
fn bounded_solar_links<'de,D:Deserializer<'de>>(d:D)->Result<Vec<(BuildingId,BuildingId)>,D::Error>{
    bounded_rows::<D,(BuildingId,BuildingId),MAX_BUILDINGS>(d)
}
/// A full store may round `stock-offered` downward, withdrawing *above*
/// the actual power cap forever. Round its representable remainder upward
/// instead, only in the explicitly selected V4 path. No fabricated kWh.
fn bounded_withdrawal(stock:f64,offered:f64)->Option<(f64,f64)>{
    if !stock.is_finite()||stock<=0.||!offered.is_finite()||offered<=0.||offered>stock{return None;}
    let mut next=stock-offered;
    if stock-next>offered{next=f64::from_bits(next.to_bits()+1);}
    let amount=stock-next;
    (next>=0.&&next<stock&&amount>0.&&amount<=offered).then_some((next,amount))
}
fn power_add(old:f64,value:f64)->Result<f64,String>{
    let next=old+value;
    if !value.is_finite()||value<0.||!next.is_finite()||value>0.&&next<=old{return Err("storage energy no longer representable".into());}
    Ok(next)
}
fn power_count(c:u64)->Result<u64,String>{c.checked_add(1).ok_or("storage evidence counter exhausted".into())}
fn energy_close(a:f64,b:f64,n:u64)->bool{
    let eps=(n as f64+64.)*f64::EPSILON;
    a.is_finite()&&b.is_finite()&&eps<1e-4&&(a-b).abs()<=4.*eps/(1.-eps)*a.abs().max(b.abs()).max(1.)
}
fn deadline_count(mut rows:Vec<(u64,u64)>,capacity:u64)->Result<u64,String>{
    rows.sort_unstable();let mut count=0u64;let mut previous=0;
    for (frame,n) in rows{
        if n==0{continue;}
        if frame==0||capacity==1&&frame==previous{return Err("duplicate storage delivery confirmed frame".into());}
        count=count.checked_add(n).ok_or("storage delivery count overflow")?;
        if count>frame.saturating_mul(capacity){return Err("impossible storage delivery chronology".into());}
        previous=frame;
    }Ok(count)
}
fn frontier_successor(a:VehiclePowerFrontier,b:VehiclePowerFrontier,old_frame:u64)->Result<Option<(u64,u64)>,String>{
    if a.withdrawn>b.withdrawn||a.installed>b.installed||a.count>b.count{return Err("storage transfer rollback".into());}
    if a.count==b.count{
        if a.withdrawn.to_bits()!=b.withdrawn.to_bits()||a.installed.to_bits()!=b.installed.to_bits()||a.last_frame!=b.last_frame{
            return Err("rewritten prior storage receipt".into());
        }
        return Ok(None);
    }
    if b.last_frame<=old_frame||b.withdrawn<=a.withdrawn||b.count-a.count>b.last_frame-old_frame{
        return Err("retroactive storage delivery".into());
    }
    if b.installed-a.installed>b.withdrawn-a.withdrawn&&!energy_close(b.installed-a.installed,b.withdrawn-a.withdrawn,b.count){
        return Err("storage installation exceeds new withdrawal".into());
    }
    Ok(Some((b.last_frame-old_frame,b.count-a.count)))
}
impl StoragePowerSnapshot{
    fn fresh()->Self{Self{schema:1,sources:Vec::new(),solar_links:Vec::new(),vehicles:[VehiclePowerFrontier::default();5],robots:Vec::new()}}
    fn fresh_robot()->Self{Self{schema:2,..Self::fresh()}}
    pub(crate) fn robot_only(&self)->bool{self.schema==2}
    pub(crate) fn vehicles(&self)->&[VehiclePowerFrontier;5]{&self.vehicles}
    pub(crate) fn robot_rows(&self)->impl Iterator<Item=(u32,f64,u64)>+'_{
        self.robots.iter().map(|(id,r)|(*id,r.installed,r.count))
    }
    fn accepts_power(&self,id:ConsumerId)->bool{
        if self.robot_only(){matches!(id,ConsumerId::Robot(i) if i<MAX_POWERED_ROBOTS as u32)}
        else{self.schema==1&&matches!(id,ConsumerId::Vehicle(0..=4))}
    }
    fn delivery_capacity(&self)->u64{if self.robot_only(){MAX_POWERED_ROBOTS as u64}else{1}}
    fn source_mut(&mut self,id:BuildingId)->Result<&mut SourcePower,String>{
        let i=match self.sources.binary_search_by_key(&id,|(id,_)|*id){
            Ok(i)=>i,Err(i)=>{if self.sources.len()>=MAX_BUILDINGS{return Err("storage source evidence full".into());}
                self.sources.insert(i,(id,SourcePower::default()));i}
        };Ok(&mut self.sources[i].1)
    }
    fn generation(&mut self,id:BuildingId,tick:u64,delta:f64)->Result<(),String>{
        if delta<=0.{return Ok(());}
        let r=self.source_mut(id)?;
        r.generated=power_add(r.generated,delta)?;r.gen_count=power_count(r.gen_count)?;r.last_gen=tick;Ok(())
    }
    fn installed(&mut self,read:PowerDeliveryRead)->Result<(),String>{
        if !self.accepts_power(read.consumer)||read.frame==0{return Err("foreign typed storage consumer".into());}
        let (mut next,robot_index)=match read.consumer{
            ConsumerId::Vehicle(tier)=>{
                if self.vehicles.iter().any(|r|r.last_frame>=read.frame){return Err("duplicate/old storage installation frame".into());}
                (self.vehicles[tier as usize],None)
            }
            ConsumerId::Robot(id)=>{
                if read.installed_kwh.to_bits()!=read.withdrawn_kwh.to_bits(){return Err("robot use must settle actual consumed energy".into());}
                let at=self.robots.binary_search_by_key(&id,|(key,_)|*key);
                let next=match at{Ok(i)=>self.robots[i].1,Err(_)=>VehiclePowerFrontier::default()};
                if next.last_frame>=read.frame||at.is_err()&&self.robots.len()>=MAX_POWERED_ROBOTS{
                    return Err("duplicate/old/full robot receipt".into());
                }
                (next,Some(at))
            }
        };
        next.withdrawn=power_add(next.withdrawn,read.withdrawn_kwh)?;
        next.installed=power_add(next.installed,read.installed_kwh)?;
        next.count=power_count(next.count)?;next.last_frame=read.frame;
        if !next.valid(read.frame){return Err("invalid cumulative storage installation".into());}
        let r=self.source_mut(read.source)?;
        let withdrawn=power_add(r.withdrawn,read.withdrawn_kwh)?;let count=power_count(r.out_count)?;
        r.withdrawn=withdrawn;r.out_count=count;r.last_out=read.frame;
        match (read.consumer,robot_index){
            (ConsumerId::Vehicle(tier),None)=>self.vehicles[tier as usize]=next,
            (ConsumerId::Robot(_),Some(Ok(i)))=>self.robots[i].1=next,
            (ConsumerId::Robot(id),Some(Err(i)))=>self.robots.insert(i,(id,next)),
            _=>return Err("invalid storage consumer index".into()),
        }
        Ok(())
    }
    fn validate(&self,supply:&GlobalSupply)->Result<(),String>{
        let tick=supply.last_tick.unwrap_or(0);
        if self.schema!=1&&self.schema!=2||self.sources.len()>MAX_BUILDINGS||self.sources.windows(2).any(|p|p[0].0>=p[1].0)
            ||self.vehicles.iter().any(|r|!r.valid(tick))
            ||(!self.robot_only()&&!self.robots.is_empty())
            ||(self.robot_only()&&(self.vehicles.iter().any(|r|*r!=VehiclePowerFrontier::default())
                ||self.robots.len()>MAX_POWERED_ROBOTS||self.robots.windows(2).any(|r|r[0].0>=r[1].0)
                ||self.robots.iter().any(|(id,r)|*id>=MAX_POWERED_ROBOTS as u32||!r.valid(tick)||r.count==0||r.withdrawn.to_bits()!=r.installed.to_bits()))){
            return Err("invalid storage power evidence".into());
        }
        let capacity=self.delivery_capacity();
        let source_count=deadline_count(self.sources.iter().map(|(_,r)|(r.last_out,r.out_count)).collect(),capacity)?;
        let consumer_count=deadline_count(if self.robot_only(){
            self.robots.iter().map(|(_,r)|(r.last_frame,r.count)).collect()
        }else{self.vehicles.iter().map(|r|(r.last_frame,r.count)).collect()},capacity)?;
        let source_total=self.sources.iter().map(|(_,r)|r.withdrawn).sum::<f64>();
        let consumer_total=if self.robot_only(){self.robots.iter().map(|(_,r)|r.withdrawn).sum::<f64>()}
            else{self.vehicles.iter().map(|r|r.withdrawn).sum::<f64>()};
        if source_count!=consumer_count||!energy_close(source_total,consumer_total,source_count){
            return Err("unmatched real storage source and consumer withdrawals".into());
        }
        let actual_links:Vec<_>=supply.buildings.values().filter_map(|b| match b.kind{
            BuildKind::Solarzelle{speicher}=>Some((b.id,speicher)),_=>None}).collect();
        if actual_links!=self.solar_links{return Err("storage generation misses exact paid solar topology".into());}
        let mut linked=BTreeMap::<BuildingId,u64>::new();
        for &(_,speicher) in &actual_links{*linked.entry(speicher).or_default()+=1;}
        // Sum generator rows once, in exactly the original per-storage order.
        let generated_by_store=supply.generator_power.as_ref().map(GeneratorPowerSnapshot::generated_by_storage).transpose()?.unwrap_or_default();
        for (id,r) in &self.sources{
            let panels=linked.get(id).copied().unwrap_or(0);
            let stock=*supply.stored_kwh.get(id).ok_or("energy evidence without paid storage")?;
            let terms_valid=r.generated.is_finite()&&r.generated>=0.&&r.withdrawn.is_finite()&&r.withdrawn>=0.
                &&r.last_gen<=tick&&r.last_out<=tick&&r.gen_count<=r.last_gen.saturating_mul(panels)
                &&(r.generated==0.)==(r.gen_count==0)&&(r.gen_count==0)==(r.last_gen==0)
                &&(r.withdrawn==0.)==(r.out_count==0)&&(r.out_count==0)==(r.last_out==0);
            let generator=generated_by_store.get(id).copied().unwrap_or_default();
            let operations=r.gen_count.checked_add(r.out_count).and_then(|n|n.checked_add(generator.count)).ok_or("storage evidence count overflow")?;
            let max_generated=supply.settings.solarzelle_kw*MAX_TICK_S/3600.*r.gen_count as f64;
            let max_withdrawn=supply.settings.ladeleistung_kw*MAX_TICK_S/3600.*r.out_count.min(r.last_out) as f64;
            // Initially all stores are empty. No solar panel => no generation;
            // observed actual retained energy (not nominal solar output)
            // must close against the genuine delivered stock.
            if !terms_valid||!max_generated.is_finite()||r.generated>max_generated&&!energy_close(r.generated,max_generated,r.gen_count)
                ||!max_withdrawn.is_finite()||r.withdrawn>max_withdrawn&&!energy_close(r.withdrawn,max_withdrawn,r.out_count)
                ||!energy_close(r.generated+generator.installed_kwh,r.withdrawn+stock,operations){
                return Err("invalid actual stored solar/generator energy closure".into());
            }
        }
        for (&id,&stock) in &supply.stored_kwh{
            let generated=generated_by_store.get(&id).copied().unwrap_or_default();
            if (stock>0.||generated.count>0)&&self.sources.binary_search_by_key(&id,|(id,_)|*id).is_err(){
                return Err("stored energy misses source evidence".into());
            }
        }Ok(())
    }
    /// Both old/new evidence sections must pass the actual detached source
    /// validation. No retroactive production/charge insertions into closed
    /// frames or rewrites of existing cumulative transfer receipts.
    pub(crate) fn validate_successor(&self,new:&Self,old_frame:u64)->Result<(),String>{
        if self.schema!=new.schema{return Err("storage evidence schema changed".into());}
        if !new.solar_links.starts_with(&self.solar_links){return Err("paid solar topology rewritten".into());}
        let mut linked=BTreeMap::<BuildingId,u64>::new();
        for &(_,store) in &new.solar_links{*linked.entry(store).or_default()+=1;}
        let fits_new_generation=|id:&BuildingId,count:u64,last:u64|count==0||
            last>old_frame&&count<=(last-old_frame).saturating_mul(linked.get(id).copied().unwrap_or(0));
        let mut source_suffix=Vec::new();
        for (id,a) in &self.sources{
            let b=&new.sources[new.sources.binary_search_by_key(id,|(id,_)|*id).map_err(|_|"storage source evidence removed")?].1;
            if a.generated>b.generated||a.withdrawn>b.withdrawn||a.gen_count>b.gen_count||a.out_count>b.out_count
                ||(a.gen_count==b.gen_count&&(a.generated.to_bits()!=b.generated.to_bits()||a.last_gen!=b.last_gen))
                ||(a.out_count==b.out_count&&(a.withdrawn.to_bits()!=b.withdrawn.to_bits()||a.last_out!=b.last_out))
                ||(a.gen_count<b.gen_count&&(b.last_gen<=old_frame||b.generated<=a.generated))
                ||(a.out_count<b.out_count&&(b.last_out<=old_frame||b.withdrawn<=a.withdrawn)){
                return Err("rewritten solar or withdrawal evidence".into());
            }
            if !fits_new_generation(id,b.gen_count-a.gen_count,b.last_gen){return Err("solar generation inserted into closed frames".into());}
            if b.out_count>a.out_count{source_suffix.push((b.last_out-old_frame,b.out_count-a.out_count));}
        }
        for (id,b) in &new.sources{
            if self.sources.binary_search_by_key(id,|(id,_)|*id).is_err(){
                if b.gen_count>0&&b.last_gen<=old_frame||b.out_count>0&&b.last_out<=old_frame{
                    return Err("retroactive new source evidence".into());
                }
                if !fits_new_generation(id,b.gen_count,b.last_gen){return Err("new solar generation exceeds open frames".into());}
                if b.out_count>0{source_suffix.push((b.last_out-old_frame,b.out_count));}
            }
        }
        let mut suffix=Vec::new();
        if self.robot_only(){
            for (id,a) in &self.robots{
                let b=new.robots.get(new.robots.binary_search_by_key(id,|(id,_)|*id).map_err(|_|"robot storage receipt removed")?)
                    .ok_or("robot storage receipt missing")?.1;
                if let Some(row)=frontier_successor(*a,b,old_frame)?{suffix.push(row);}
            }
            for (id,b) in &new.robots{
                if self.robots.binary_search_by_key(id,|(id,_)|*id).is_err(){
                    if let Some(row)=frontier_successor(VehiclePowerFrontier::default(),*b,old_frame)?{suffix.push(row);}
                }
            }
        }else{
            for (a,b) in self.vehicles.iter().zip(new.vehicles){
                if let Some(row)=frontier_successor(*a,b,old_frame)?{suffix.push(row);}
            }
        }
        let capacity=self.delivery_capacity();
        if deadline_count(suffix,capacity)?!=deadline_count(source_suffix,capacity)?{
            return Err("storage source/consumer successor count mismatch".into());
        }
        Ok(())
    }
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct GeneratorDeliveryRead{pub generator:BuildingId,pub gas_from:BuildingId,pub root:BuildingId,pub storage:BuildingId,
    pub consumed_l:f64,pub installed_kwh:f64,pub frame:u64}
pub struct SupplyFrame {
    pub generator_flow:Vec<GeneratorDeliveryRead>,
    pub grants: Vec<ServiceGrant>,
    pub gas_flow: BTreeSet<BuildingId>,
    pub solar_flow: BTreeSet<BuildingId>,
    pub storage_flow: BTreeSet<BuildingId>,
}

struct GeneratorProduction{
    stocks:BTreeMap<BuildingId,f64>,storage:StoragePowerSnapshot,generators:GeneratorPowerSnapshot,
    solar_flow:BTreeSet<BuildingId>,gas_flow:BTreeSet<BuildingId>,gas_used:BTreeMap<BuildingId,f64>,receipts:Vec<GeneratorDeliveryRead>,
}
/// Read-only geometric coverage of actual paid robot-only storage taps.
/// Empty storage may later be replenished by real generation, but this
/// geometry is NOT a kWh grant, battery, mobile vehicle or supply clock.
/// No public constructor: only the current authoritative GlobalSupply.
#[derive(Clone,Debug)]
pub(crate) struct RobotPowerCoverage{
    radius_m:f64,reach_m:f64,taps:Arc<ServiceTapIndex>,
}
impl RobotPowerCoverage{
    #[cfg(test)]
    fn fixture(radius_m:f64,reach_m:f64,sources:&[(BuildingId,DVec3)])->Self {
        let mut taps=ServiceTapIndex::new(reach_m,radius_m);
        for &(id,ground) in sources { taps.insert(Commodity::Power,ServiceTap{id,ground}); }
        Self{radius_m,reach_m,taps:Arc::new(taps)}
    }
    pub(crate) fn covers(&self,point:DVec3)->bool{
        self.taps.near(Commodity::Power,point).any(|tap|surface_distance(tap.ground,point,self.radius_m)
            .is_some_and(|distance|distance<=self.reach_m))
    }
    /// Exact union of the paid spherical storage caps along the actual
    /// shortest great-circle segment. The old 25 cm samples could require
    /// one cap to cover two endpoints even when two overlapping caps cover
    /// the entire segment. Never bridge a gap by endpoint-only coincidence.
    pub(crate) fn covers_motion(&self,from:DVec3,towards:DVec3)->bool{
        let Some(a)=from.try_normalize()else{return false;};
        let Some(b)=towards.try_normalize()else{return false;};
        if !self.radius_m.is_finite()||self.radius_m<=0.
            ||!self.reach_m.is_finite()||self.reach_m<=0.
            ||self.reach_m>=std::f64::consts::FRAC_PI_2*self.radius_m{return false;}
        let cross=a.cross(b);
        let theta=cross.length().atan2(a.dot(b));
        // Preserve the original bounded-motion envelope (128 x 25 cm).
        if !theta.is_finite()||theta*self.radius_m>32.
            ||!self.covers(a)||!self.covers(b){return false;}
        if theta==0.{return true;}
        // Convex cap with both endpoints already owns the entire geodesic.
        // Common same-store movement stays allocation-free.
        if self.taps.near(Commodity::Power,a).any(|tap|
            surface_distance(tap.ground,a,self.radius_m).is_some_and(|d|d<=self.reach_m)
            &&surface_distance(tap.ground,b,self.radius_m).is_some_and(|d|d<=self.reach_m)){
            return true;
        }
        let Some(normal)=cross.try_normalize()else{return false;};
        let Some(tangent)=normal.cross(a).try_normalize()else{return false;};
        let alpha=self.reach_m/self.radius_m;
        let (sin_alpha,cos_alpha)=alpha.sin_cos();
        let mut intervals=Vec::new();
        for tap in self.taps.sweep(a,b,theta) {
            let Some(s)=tap.ground.try_normalize()else{return false;};
            // For a*cos(t)+tangent*sin(t), dot(s,p)>=cos(alpha).
            // Project the cap axis into the great-circle plane. Calculating
            // the angular half-width from the cross-track sine avoids
            // subtracting nearly equal cosines on large-radius planets.
            let lateral=s.dot(normal).abs();
            if lateral>sin_alpha {continue;}
            let half=((sin_alpha-lateral)*(sin_alpha+lateral)).max(0.).sqrt().atan2(cos_alpha);
            let center=s.dot(tangent).atan2(s.dot(a));
            if !center.is_finite()||!half.is_finite(){return false;}
            for shift in [-std::f64::consts::TAU,0.,std::f64::consts::TAU] {
                let lo=(center+shift-half).max(0.);
                let hi=(center+shift+half).min(theta);
                if lo<=hi{intervals.push((lo,hi));}
            }
        }
        intervals.sort_unstable_by(|a,b|a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut covered=0.;
        for (lo,hi) in intervals {
            // No positive gap tolerance: a genuine break cannot fund motion.
            if lo>covered{return false;}
            covered=f64::max(covered,hi);
            if covered>=theta{return true;}
        }
        false
    }
}
/// Only the host owns this state. Read-only render/replica adapters consume
/// the actual accepted topology and flow, not an extra simulated supply net.
pub struct GlobalSupply {
    taps:Arc<ServiceTapIndex>, // derived, never serialized or used as payment authority
    owner: Arc<()>, // ephemeral provenance for quotes, not a saved object identity
    settings: SupplySettings,
    radius_m: f64,
    buildings: BTreeMap<BuildingId, Building>,
    paid: BTreeMap<BuildingId, PaidOrder>,
    revealed: BTreeMap<GasFieldId, DVec3>,
    gas_roots: BTreeMap<BuildingId, BuildingId>,
    stored_kwh: BTreeMap<BuildingId, f64>,
    next_id: u32,
    revision: u64,
    orders: [Option<u32>; 2],
    last_tick: Option<u64>,
    pending:BTreeSet<(ConsumerId,Commodity)>,
    storage_power:Option<StoragePowerSnapshot>,
    generator_terms:Option<FrozenGasGeneratorTerms>,
    generator_power:Option<GeneratorPowerSnapshot>,
    awaiting_power:Option<(u64,ConsumerId,BuildingId,u64)>,
}
impl GlobalSupply {
    pub fn new(settings: SupplySettings, radius_m: f64) -> Result<Self, String> {
        Self::new_with_generator(settings,radius_m,None)
    }
    pub(crate) fn new_with_generator(settings:SupplySettings,radius_m:f64,generator_terms:Option<FrozenGasGeneratorTerms>)->Result<Self,String>{
        settings.validate()?;
        if !radius_m.is_finite() || radius_m <= 0.0 {
            return Err("invalid supply sphere".into());
        }
        let taps=Arc::new(ServiceTapIndex::new(settings.versorgungsradius_m,radius_m));
        let generator_power=generator_terms.map(|t|GeneratorPowerSnapshot::fresh(t,settings.gas_l_pro_s,settings.speicher_kwh)).transpose()?;
        Ok(Self {
            owner: Arc::new(()), taps, settings, radius_m, buildings: BTreeMap::new(), paid: BTreeMap::new(), revealed: BTreeMap::new(),
            gas_roots: BTreeMap::new(), stored_kwh: BTreeMap::new(), next_id: 0,
            revision:0,orders:[None;2],last_tick:None,pending:BTreeSet::new(),
            storage_power:None,generator_terms,generator_power,awaiting_power:None,
        })
    }
    pub fn buildings(&self) -> &BTreeMap<BuildingId, Building> { &self.buildings }
    pub(crate) fn next_building_id(&self)->BuildingId{BuildingId(self.next_id)}
    pub(crate) fn storage_power_enabled(&self)->bool{self.storage_power.is_some()}
    pub(crate) fn generator_enabled(&self)->bool{self.generator_terms.is_some()&&self.generator_power.is_some()&&self.storage_power.is_some()}
    fn generator_links(&self)->Result<Vec<GeneratorLink>,String>{
        self.buildings.values().filter_map(|b|match b.kind{
            BuildKind::GasGenerator{from,speicher}=>Some((b.id,from,speicher)),_=>None}).map(|(generator,gas_from,storage)|{
                let root=*self.gas_roots.get(&gas_from).ok_or("generator actual upstream gas root absent")?;
                if self.buildings.get(&storage).is_none_or(|b|b.kind!=BuildKind::Speicher){return Err("generator actual storage absent".into());}
                Ok(GeneratorLink{generator,gas_from,root,storage})
            }).collect()
    }
    pub(crate) fn generator_snapshot(&self)->Result<Option<&GeneratorPowerSnapshot>,String>{
        if self.awaiting_power.is_some()||!self.pending.is_empty(){return Err("unsettled generator/storage transfer".into());}
        match (self.generator_terms,self.generator_power.as_ref()){
            (None,None)=>Ok(None),
            (Some(t),Some(proof)) if self.storage_power.is_some()=>{
                proof.validate(t,self.settings.gas_l_pro_s,self.settings.speicher_kwh,&self.generator_links()?,self.last_tick.unwrap_or(0))?;
                self.storage_power.as_ref().ok_or("selected storage proof missing")?.validate(self)?;Ok(Some(proof))
            },_=>Err("generator requires actual typed storage capability".into()),
        }
    }
    pub(crate) fn resolved_build_links(&self,kind:BuildKind)->Result<BuildLinks,String>{
        let ground=|id:&BuildingId|self.buildings.get(id).map(|b|b.ground).ok_or("missing actual supply link ground");
        Ok(match kind{
            BuildKind::Pipeline{from}|BuildKind::Solarzelle{speicher:from}=>BuildLinks::One(ground(&from)?),
            BuildKind::GasGenerator{from,speicher}=>BuildLinks::Generator{gas_from:ground(&from)?,storage:ground(&speicher)?},
            _=>BuildLinks::None,
        })
    }
    pub(crate) fn storage_power_evidence(&self)->Option<&StoragePowerSnapshot>{self.storage_power.as_ref()}
    pub(crate) fn robot_power_coverage(&self)->Option<RobotPowerCoverage>{
        if self.storage_power.as_ref().is_none_or(|p|!p.robot_only())||!self.pending.is_empty()
            ||self.awaiting_power.is_some()||self.settings.versorgungsradius_m>=std::f64::consts::FRAC_PI_2*self.radius_m{return None;}
        let taps=&self.taps.all[Commodity::Power as usize];
        if taps.len()!=self.stored_kwh.len(){return None;}
        for tap in taps{
            let b=self.buildings.get(&tap.id)?;
            if b.kind!=BuildKind::Speicher || b.ground!=tap.ground{return None;}
            let stock=*self.stored_kwh.get(&b.id)?;
            if !self.paid.contains_key(&b.id)||!stock.is_finite()||stock<0.||stock>self.settings.speicher_kwh
                ||!b.ground.is_finite()||b.ground.length_squared()<=0.{return None;}
        }
        Some(RobotPowerCoverage{radius_m:self.radius_m,reach_m:self.settings.versorgungsradius_m,taps:Arc::clone(&self.taps)})
    }
    pub(crate) fn enable_storage_power(&mut self)->Result<(),String>{
        if self.storage_power.is_some()||self.last_tick.is_some()||!self.buildings.is_empty(){return Err("storage power needs fresh actual industry".into());}
        self.storage_power=Some(StoragePowerSnapshot::fresh());Ok(())
    }
    pub(crate) fn enable_robot_power(&mut self)->Result<(),String>{
        if self.storage_power.is_some()||self.last_tick.is_some()||!self.buildings.is_empty(){return Err("robot power needs fresh actual industry".into());}
        self.storage_power=Some(StoragePowerSnapshot::fresh_robot());Ok(())
    }
    pub(crate) fn restore_storage_power(&mut self,snap:StoragePowerSnapshot)->Result<(),String>{
        self.restore_selected_power(snap,false)
    }
    pub(crate) fn restore_robot_power(&mut self,snap:StoragePowerSnapshot)->Result<(),String>{
        self.restore_selected_power(snap,true)
    }
    fn restore_selected_power(&mut self,snap:StoragePowerSnapshot,robot_only:bool)->Result<(),String>{
        if self.storage_power.is_some()||self.awaiting_power.is_some()||!self.pending.is_empty()||snap.robot_only()!=robot_only{
            return Err("storage proof needs matching explicit detached power profile".into());
        }
        snap.validate(self)?;self.storage_power=Some(snap);Ok(())
    }
    pub(crate) fn storage_power_snapshot(&self)->Result<Option<StoragePowerSnapshot>,String>{
        if self.awaiting_power.is_some()||!self.pending.is_empty(){return Err("unsettled storage grant".into());}
        if let Some(s)=self.storage_power.as_ref(){s.validate(self)?;}
        Ok(self.storage_power.clone())
    }
    /// Actual confirmed discoveries only, never a renderer's guessed field.
    pub(crate) fn revealed_fields(&self)->&BTreeMap<GasFieldId,DVec3>{&self.revealed}
    pub fn stored_kwh(&self, id: BuildingId) -> Option<f64> { self.stored_kwh.get(&id).copied() }

    /// The canonical field discovery owner calls this after actual exposure;
    /// never reveal an invented field from a render query.
    pub fn reveal_confirmed(&mut self, id: GasFieldId, ground: DVec3) -> Result<(), String> {
        if !valid_position(ground) { return Err("invalid exposed field anchor".into()); }
        if let Some(old) = self.revealed.get(&id) {
            return if *old == ground { Ok(()) } else { Err("field identity changed".into()) };
        }
        if self.revealed.len() >= MAX_BUILDINGS { return Err("field capacity exceeded".into()); }
        let revision = self.revision.checked_add(1).ok_or("supply revision exhausted")?;
        self.revealed.insert(id, ground);
        self.revision = revision;
        Ok(())
    }

    /// Resolve actual ground/clearance via the native scene witness, including
    /// the complete pipeline/cable segment where applicable. Paths use the
    /// same stable topology and great-circle distance as the old supply owner.
    pub fn quote(
        &self, player_ground: DVec3, requested: DVec3, kind: BuildKind,
        verified_placement: impl FnOnce(DVec3, BuildKind, Option<DVec3>) -> bool,
    ) -> Result<BuildQuote, String> {
        self.quote_links(player_ground,requested,kind,|p,k,l,_|l.legacy().is_some_and(|legacy|verified_placement(p,k,legacy)))
    }
    pub(crate) fn quote_links(&self,player_ground:DVec3,requested:DVec3,kind:BuildKind,
        verified_placement:impl FnOnce(DVec3,BuildKind,BuildLinks,&BTreeMap<BuildingId,Building>)->bool)->Result<BuildQuote,String>{
        if self.buildings.len() >= MAX_BUILDINGS
            || !valid_position(player_ground) || !valid_position(requested)
        {
            return Err("invalid or full supply placement".into());
        }
        let id = BuildingId(self.next_id);
        let mut ground = requested;
        let mut source = None;
        let mut link = BuildLinks::None;
        let mut generator_link=None;
        let price = match kind {
            BuildKind::Gasanschluss { field } => {
                ground = *self.revealed.get(&field).ok_or("gas field not exposed")?;
                if self.buildings.values().any(|b| b.kind == kind) {
                    return Err("gas field already connected".into());
                }
                source = Some(id);
                self.settings.gasanschluss_preis
            }
            BuildKind::Pipeline { from } => {
                let b = self.buildings.get(&from).ok_or("missing upstream tap")?;
                source = Some(*self.gas_roots.get(&from).ok_or("upstream is not gas")?);
                let length = surface_distance(b.ground, ground, self.radius_m).ok_or("invalid pipe")?;
                if length < MIN_PIPE_M || length > std::f64::consts::PI * self.radius_m - MIN_PIPE_M {
                    return Err("invalid pipe length".into());
                }
                link = BuildLinks::One(b.ground);
                length * self.settings.pipeline_preis_pro_m
            }
            BuildKind::Speicher => self.settings.speicher_preis,
            BuildKind::Solarzelle { speicher } => {
                let b = self.buildings.get(&speicher).ok_or("missing storage")?;
                if b.kind != BuildKind::Speicher
                    || !surface_distance(b.ground, ground, self.radius_m)
                        .is_some_and(|d| d <= self.settings.kabel_max_m)
                {
                    return Err("invalid solar connection".into());
                }
                link = BuildLinks::One(b.ground);
                self.settings.solarzelle_preis
            }
            BuildKind::GasGenerator{from,speicher}=>{
                let terms=self.generator_terms.filter(|_|self.generator_enabled()).ok_or("selected actual generator/storage capability unavailable")?;
                let upstream=self.buildings.get(&from).ok_or("generator upstream gas connection missing")?;
                let root=*self.gas_roots.get(&from).ok_or("generator upstream is not an actual gas source")?;
                let store=self.buildings.get(&speicher).filter(|b|b.kind==BuildKind::Speicher).ok_or("generator paid storage missing")?;
                let length=surface_distance(upstream.ground,ground,self.radius_m).ok_or("invalid gas generator tie-in length")?;
                if length<MIN_PIPE_M||length>std::f64::consts::PI*self.radius_m-MIN_PIPE_M
                    ||surface_distance(store.ground,ground,self.radius_m).is_none_or(|d|d>self.settings.kabel_max_m){
                    return Err("invalid generator actual gas/cable span".into());
                }
                link=BuildLinks::Generator{gas_from:upstream.ground,storage:store.ground};
                generator_link=Some(GeneratorLink{generator:id,gas_from:from,root,storage:speicher});
                terms.quote(length,self.settings.pipeline_preis_pro_m)?
            }
        };
        let connected = match kind { BuildKind::Pipeline { from } => Some(from), _ => None };
        let close = |p| surface_distance(p, ground, self.radius_m)
            .is_none_or(|d| d < self.settings.bauabstand_m);
        if !price.is_finite() || price <= 0.0
            || !surface_distance(player_ground, ground, self.radius_m)
                .is_some_and(|d| d <= self.settings.baureichweite_m)
            || self.buildings.values().any(|b| Some(b.id) != connected && close(b.ground))
            || self.revealed.iter().any(|(field, p)| {
                kind != (BuildKind::Gasanschluss { field: *field }) && close(*p)
            })
            || !verified_placement(ground, kind, link,&self.buildings)
        {
            return Err("unverified or obstructed supply placement".into());
        }
        Ok(BuildQuote { owner: Arc::clone(&self.owner), revision: self.revision, building: Building { id, kind, ground }, price, gas_root: source,generator_link })
    }

    /// After rechecking the quote's topology frontier, call the authenticated
    /// host order once. All fallible local validation precedes the debit; only
    /// an accepted real receipt installs a building. The external ledger
    /// must also enforce the shared cross-category order-ID frontier.
    pub fn confirm_purchase(
        &mut self, quote: BuildQuote, order: OrderId, current_player_ground: DVec3,
        verified_placement: impl FnOnce(DVec3, BuildKind, Option<DVec3>) -> bool,
        debit_once: impl FnOnce(OrderId, f64) -> Result<(), String>,
    ) -> Result<BuildingId, String> {
        self.confirm_purchase_links(quote,order,current_player_ground,|p,k,l,_|l.legacy().is_some_and(|legacy|verified_placement(p,k,legacy)),debit_once)
    }
    pub(crate) fn confirm_purchase_links(&mut self,quote:BuildQuote,order:OrderId,current_player_ground:DVec3,
        verified_placement:impl FnOnce(DVec3,BuildKind,BuildLinks,&BTreeMap<BuildingId,Building>)->bool,
        debit_once:impl FnOnce(OrderId,f64)->Result<(),String>)->Result<BuildingId,String>{
        let idx = usize::from(order.player);
        if !Arc::ptr_eq(&quote.owner, &self.owner) || order.seq == 0 || idx >= self.orders.len() || self.orders[idx].is_some_and(|n| order.seq <= n)
            || quote.revision != self.revision || quote.building.id != BuildingId(self.next_id)
            || self.buildings.contains_key(&quote.building.id)
        {
            return Err("stale or duplicate supply order".into());
        }
        // Scene occupancy and actor reach can change without altering this
        // supply topology. Recheck the same proposal against the currently
        // authenticated actor and actual geometry, before charging anything.
        let current = self.quote_links(
            current_player_ground, quote.building.ground, quote.building.kind,
            verified_placement,
        )?;
        if current.building.ground != quote.building.ground
            || current.gas_root != quote.gas_root ||current.generator_link!=quote.generator_link|| current.price.to_bits() != quote.price.to_bits()
        {
            return Err("supply purchase quote changed".into());
        }
        let next = self.next_id.checked_add(1).ok_or("supply id exhausted")?;
        let revision = self.revision.checked_add(1).ok_or("supply revision exhausted")?;
        // The fallible append is checked before the one canonical paid debit.
        let generator=if let Some(link)=quote.generator_link{
            let mut proof=self.generator_power.clone().ok_or("missing actual generator purchase evidence")?;proof.append_link(link)?;Some(proof)
        }else{None};
        debit_once(order, quote.price)?;
        if let Some(proof)=generator{self.generator_power=Some(proof);}
        let id = quote.building.id;
        if let Some(root) = quote.gas_root { self.gas_roots.insert(id, root); }
        if quote.building.kind == BuildKind::Speicher { self.stored_kwh.insert(id, 0.0); }
        if let (Some(proof),BuildKind::Solarzelle{speicher})=(self.storage_power.as_mut(),quote.building.kind){
            // Actual monotone paid building ID; no independent producer row.
            proof.solar_links.push((id,speicher));
        }
        Arc::make_mut(&mut self.taps).install(&quote.building);
        self.buildings.insert(id, quote.building);
        self.paid.insert(id, PaidOrder { order, euros: quote.price });
        self.orders[idx] = Some(order.seq);
        self.next_id = next;
        self.revision = revision;
        Ok(id)
    }

    /// Consume a genuine grant from this exact supply owner/frame. Old or
    /// foreign grants fail closed; the canonical consumer must install the
    /// delivered unit once during the same confirmed host tick.
    pub fn consume_grant(&mut self, grant: ServiceGrant) -> Result<(u64, ConsumerId, ServiceNeed), String> {
        if self.storage_power.is_some(){return Err("explicit storage power needs typed actual consumer".into());}
        if !Arc::ptr_eq(&self.owner, &grant.owner) || self.last_tick != Some(grant.tick)
            || !self.pending.remove(&(grant.consumer, grant.delivered.parts().0))
        {
            return Err("foreign or stale supply grant".into());
        }
        Ok((grant.tick, grant.consumer, grant.delivered))
    }

    pub(crate) fn consume_power_grant(&mut self,grant:ServiceGrant)->Result<ConsumedServiceGrant,String>{
        let ServiceNeed::PowerKwh(amount)=grant.delivered else{return Err("only actual kWh grants may power consumers".into());};
        if !self.storage_power.as_ref().is_some_and(|p|p.accepts_power(grant.consumer))||self.awaiting_power.is_some()||self.last_tick!=Some(grant.tick)
            ||!Arc::ptr_eq(&self.owner,&grant.owner)
            ||grant.source!=grant.tap||!amount.is_finite()||amount<=0.
            ||!self.pending.remove(&(grant.consumer,Commodity::Power)){
            return Err("foreign or unsettled actual power grant".into());
        }
        self.awaiting_power=Some((grant.tick,grant.consumer,grant.source,amount.to_bits()));
        Ok(ConsumedServiceGrant(grant))
    }
    pub(crate) fn confirm_power_install(&mut self,installed:InstalledServiceGrant)->Result<PowerDeliveryRead,String>{
        let amount=installed.consumed.delivered_kwh();
        let g=installed.consumed.0;
        if !Arc::ptr_eq(&self.owner,&g.owner)||self.last_tick!=Some(g.tick)
            ||self.awaiting_power!=Some((g.tick,g.consumer,g.source,amount.to_bits())){
            return Err("foreign or repeated actual battery installation".into());
        }
        let read=PowerDeliveryRead{source:g.source,consumer:g.consumer,withdrawn_kwh:amount,installed_kwh:installed.added,frame:g.tick};
        self.storage_power.as_mut().ok_or("storage capability missing")?.installed(read)?;
        self.awaiting_power=None;Ok(read)
    }
    /// One selected preflight over the same actual solar-first stock and all
    /// real generator offers. No live mutation until all exact cumulative
    /// records and physical paid root links are checked. Storage mode only.
    fn selected_generation(&self,tick:u64,dt_s:f64,gas_cap:f64,solar_inputs:&BTreeMap<BuildingId,f64>)->Result<Option<GeneratorProduction>,String>{
        let Some(terms)=self.generator_terms else{return Ok(None);};
        let original=self.generator_power.as_ref().ok_or("generator evidence unavailable")?;
        let storage=self.storage_power.as_ref().ok_or("generator needs actual typed storage capability")?;
        let links=original.links();
        if dt_s<=0.||links.is_empty()||!links.iter().any(|l|self.stored_kwh.get(&l.storage).is_some_and(|s|*s<self.settings.speicher_kwh)){
            return Ok(None);
        }
        let mut next=GeneratorProduction{stocks:self.stored_kwh.clone(),storage:storage.clone(),generators:original.clone(),
            solar_flow:BTreeSet::new(),gas_flow:BTreeSet::new(),gas_used:BTreeMap::new(),receipts:Vec::new()};
        // Preserve actual local-light solar ordering and solar v1 evidence.
        for b in self.buildings.values(){
            if let BuildKind::Solarzelle{speicher}=b.kind{
                let stock=next.stocks.get_mut(&speicher).ok_or("actual solar storage missing")?;
                let after=(*stock+solar_inputs[&b.id]).min(self.settings.speicher_kwh);
                if after>*stock{next.storage.generation(speicher,tick,after-*stock)?;*stock=after;next.solar_flow.insert(b.id);}
            }
        }
        // Stable sorted paid IDs, rotating just once per confirmed frame.
        // All generators sharing a root consume the same actual gas budget.
        let offset=(tick%links.len() as u64)as usize;
        for i in 0..links.len(){
            let link=links[(offset+i)%links.len()];
            if self.buildings.get(&link.generator).is_none_or(|b|b.kind!=(BuildKind::GasGenerator{from:link.gas_from,speicher:link.storage}))
                ||self.gas_roots.get(&link.gas_from)!=Some(&link.root){return Err("actual paid generator gas topology changed".into());}
            let stock=next.stocks.get_mut(&link.storage).ok_or("actual generator store missing")?;
            let used=next.gas_used.get(&link.root).copied().unwrap_or(0.);
            let Some(transfer)=terms.plan(dt_s,used,gas_cap,*stock,self.settings.speicher_kwh)? else{continue;};
            let accepted=transfer.consume(used,*stock)?;
            next.generators.record(terms,tick,dt_s,link,accepted)?;
            // Old SourcePower remains solar-only; actual generator stock comes
            // from the separately validated actual generator evidence.
            next.storage.source_mut(link.storage)?;
            *stock=accepted.storage_after_kwh;
            next.gas_used.insert(link.root,accepted.root_after_l);
            next.receipts.push(GeneratorDeliveryRead{generator:link.generator,gas_from:link.gas_from,root:link.root,
                storage:link.storage,consumed_l:accepted.consumed_l(),installed_kwh:accepted.installed_kwh(),frame:tick});
            let mut id=link.gas_from;let mut found=false;
            for _ in 0..self.buildings.len(){
                // Previous successful walks already certified this unchanged
                // suffix against its immutable upstream root in this frame.
                if !next.gas_flow.insert(id){
                    found=self.gas_roots.get(&id)==Some(&link.root);break;
                }
                match self.buildings.get(&id).map(|b|b.kind){
                    Some(BuildKind::Pipeline{from}) if from<id=>id=from,
                    Some(BuildKind::Gasanschluss{..}) if id==link.root=>{found=true;break;},
                    _=>break,
                }
            }
            if !found{return Err("actual generator flow cannot reach paid gas root".into());}
        }
        Ok(Some(next))
    }
    /// One bounded host tick: solar input and shared per-source/per-storage
    /// budgets. Rotate sorted consumers across ticks to avoid fixed ID
    /// preference; choose maximum actual transfer, then distance, then ID.
    pub fn tick(
        &mut self,tick:u64,dt_s:f64,sunlight:f64,requests:&[ServiceRequest],
    )->Result<SupplyFrame,String>{
        if !sunlight.is_finite()||!(0.0..=1.0).contains(&sunlight){return Err("invalid sunlight".into());}
        self.tick_with_local_sunlight(tick,dt_s,requests,|_|Ok(sunlight))
    }
    /// Real local solar incidence per already-paid actual building, from
    /// the one confirmed world phase. Validate all inputs before transfer.
    pub(crate) fn tick_with_local_sunlight(&mut self,tick:u64,dt_s:f64,requests:&[ServiceRequest],
        mut sunlight:impl FnMut(&Building)->Result<f64,String>)->Result<SupplyFrame,String>{
        if !self.pending.is_empty()||self.awaiting_power.is_some()||self.last_tick.is_some_and(|last|tick<=last)
            ||self.generator_terms.is_some()&&!self.generator_enabled()
            || !dt_s.is_finite() || !(0.0..=MAX_TICK_S).contains(&dt_s)
            || requests.len() > MAX_REQUESTS
        {
            return Err("invalid or replayed supply tick".into());
        }
        let mut sorted = requests.to_vec();
        sorted.sort_by_key(|r| (r.consumer, r.need.parts().0));
        if sorted.windows(2).any(|p| (p[0].consumer, p[0].need.parts().0) == (p[1].consumer, p[1].need.parts().0))
            || sorted.iter().any(|r| {
                let (_, amount) = r.need.parts();
                !valid_position(r.ground) || !amount.is_finite() || amount < 0.0
            })
        {
            return Err("invalid or duplicate service demand".into());
        }
        if self.storage_power.as_ref().is_some_and(|p|tick==0||sorted.len()>p.delivery_capacity() as usize
            ||sorted.iter().any(|r|!p.accepts_power(r.consumer)||!matches!(r.need,ServiceNeed::PowerKwh(_)))){
            return Err("storage mode rejects demand outside selected typed consumer profile".into());
        }
        let power_cap = self.settings.ladeleistung_kw * dt_s / 3600.0;
        let gas_cap = self.settings.gas_l_pro_s * dt_s;
        let solar_full=self.settings.solarzelle_kw*dt_s/3600.0;
        if !power_cap.is_finite()||!gas_cap.is_finite()||!solar_full.is_finite(){
            return Err("supply tick overflow".into());
        }
        let mut solar_inputs=BTreeMap::new();
        for b in self.buildings.values().filter(|b|matches!(b.kind,BuildKind::Solarzelle{..})){
            let light=sunlight(b)?;
            let input=solar_full*light;
            if !light.is_finite()||!(0.0..=1.0).contains(&light)||!input.is_finite(){
                return Err("invalid actual local solar incidence".into());
            }
            solar_inputs.insert(b.id,input);
        }
        // Preflight exact retained stock additions/cumulative evidence in
        // the same ordered solar loop before any actual mutation.
        let selected=self.selected_generation(tick,dt_s,gas_cap,&solar_inputs)?;
        let actual_solar_addition=selected.is_none()&&solar_inputs.values().any(|&v|v>0.)
            &&self.stored_kwh.values().any(|&v|v<self.settings.speicher_kwh);
        if let Some(existing)=self.storage_power.as_ref().filter(|_|actual_solar_addition){
            let mut proof=existing.clone();let mut projected=self.stored_kwh.clone();
            for b in self.buildings.values(){
                if let BuildKind::Solarzelle{speicher}=b.kind{
                    let stock=projected.get_mut(&speicher).ok_or("actual solar storage missing")?;
                    let next=(*stock+solar_inputs[&b.id]).min(self.settings.speicher_kwh);
                    if next>*stock{proof.generation(speicher,tick,next-*stock)?;*stock=next;}
                }
            }
            self.storage_power=Some(proof);
        }
        self.last_tick = Some(tick);
        let mut frame = SupplyFrame {
            grants: Vec::new(), gas_flow: BTreeSet::new(),
            solar_flow: BTreeSet::new(), storage_flow: BTreeSet::new(),generator_flow:Vec::new(),
        };
        let mut gas_used: BTreeMap<BuildingId, f64> = BTreeMap::new();
        if let Some(selected)=selected{
            self.stored_kwh=selected.stocks;self.storage_power=Some(selected.storage);self.generator_power=Some(selected.generators);
            frame.solar_flow=selected.solar_flow;frame.gas_flow=selected.gas_flow;frame.generator_flow=selected.receipts;gas_used=selected.gas_used;
        }else{
        for b in self.buildings.values() {
            if let BuildKind::Solarzelle { speicher } = b.kind {
                if let Some(stock) = self.stored_kwh.get_mut(&speicher) {
                    let next=(*stock+solar_inputs[&b.id]).min(self.settings.speicher_kwh);
                    if next > *stock {
                        *stock = next;
                        frame.solar_flow.insert(b.id);
                    }
                }
            }
        }
        }
        let mut power_used: BTreeMap<BuildingId, f64> = BTreeMap::new();
        let n = sorted.len();
        let offset = if n == 0 { 0 } else { (tick % n as u64) as usize };
        for i in 0..n {
            let r = sorted[(offset + i) % n];
            let (commodity, wanted) = r.need.parts();
            if wanted <= 0.0 { continue; }
            let mut best: Option<(f64, f64, BuildingId, BuildingId)> = None;
            for b in self.taps.near(commodity,r.ground) {
                let Some(distance) = surface_distance(b.ground, r.ground, self.radius_m) else { continue; };
                if distance > self.settings.versorgungsradius_m { continue; }
                let (root, amount) = match commodity {
                    Commodity::Gas => {
                        let Some(root) = self.gas_roots.get(&b.id).copied() else { continue; };
                        let used = gas_used.get(&root).copied().unwrap_or(0.0);
                        let offered = wanted.min((gas_cap - used).max(0.0));
                        (root, ((used + offered).min(gas_cap) - used).max(0.0))
                    }
                    Commodity::Power => {
                        let Some(stock) = self.stored_kwh.get(&b.id).copied() else { continue; };
                        let used = power_used.get(&b.id).copied().unwrap_or(0.0);
                        let offered = stock.min(wanted).min((power_cap - used).max(0.0));
                        let actual=if self.storage_power.is_some(){
                            let Some((_,amount))=bounded_withdrawal(stock,offered)else{continue;};amount
                        }else{stock-(stock-offered)};
                        (b.id, actual)
                    }
                };
                if amount <= 0.0 || amount > wanted { continue; }
                if commodity == Commodity::Power {
                    let used = power_used.get(&root).copied().unwrap_or(0.0);
                    if used + amount > power_cap || used + amount <= used { continue; }
                }
                let candidate = (amount, distance, b.id, root);
                if best.is_none_or(|old| {
                    amount > old.0 || (amount == old.0 && (distance, b.id) < (old.1, old.2))
                }) { best = Some(candidate); }
            }
            let Some((amount, _, tap, source)) = best else { continue; };
            let delivered = match commodity {
                Commodity::Gas => {
                    let used = gas_used.entry(source).or_default();
                    *used = (*used + amount).min(gas_cap);
                    let mut id = tap;
                    // Every link points to a previously installed building,
                    // so this walk terminates at the actual shared source.
                    for _ in 0..self.buildings.len() {
                        if !frame.gas_flow.insert(id){break;} // its entire upstream path is already present
                        match self.buildings[&id].kind {
                            BuildKind::Pipeline { from } => id = from,
                            _ => break,
                        }
                    }
                    ServiceNeed::GasLitres(amount)
                }
                Commodity::Power=>{
                    let stock=self.stored_kwh.get_mut(&source).expect("validated storage");
                    let (next,actual)=if self.storage_power.is_some(){
                        let Some((next,withdrawn))=bounded_withdrawal(*stock,amount)else{continue;};
                        let used=power_used.get(&source).copied().unwrap_or(0.);
                        if withdrawn<=0.||withdrawn>wanted||used+withdrawn>power_cap||used+withdrawn<=used{continue;}
                        (next,withdrawn)
                    }else{(*stock-amount,amount)};
                    *stock=next;*power_used.entry(source).or_default()+=actual;
                    frame.storage_flow.insert(source);
                    ServiceNeed::PowerKwh(actual)
                }
            };
            self.pending.insert((r.consumer, commodity));
            frame.grants.push(ServiceGrant {
                owner: Arc::clone(&self.owner), tick, consumer: r.consumer, source, tap, delivered,
            });
        }
        Ok(frame)
    }

    pub(crate) fn last_tick(&self) -> Option<u64> { self.last_tick }
    /// Read-only current settled ownership check, not a cloned checkpoint
    /// or a source/consumer mutation.
    pub(crate) fn confirmed_topology_revision(&self)->u64{self.revision}
    pub(crate) fn confirmed_read_settled(&self)->bool{
        self.pending.is_empty()&&self.awaiting_power.is_none()&&self.paid.len()==self.buildings.len()
            &&self.buildings.keys().all(|id|self.paid.contains_key(id))
    }
    pub(crate) fn paid_rows(&self) -> impl Iterator<Item = (&Building, PaidOrder)> {
        self.buildings.values().map(|b| (b, self.paid[&b.id]))
    }

    pub(crate) fn snapshot(&self) -> Result<SupplySnapshot, String> {
        if !self.pending.is_empty()||self.awaiting_power.is_some(){
            return Err("unconsumed supply grants cannot be checkpointed".into());
        }
        if self.paid.len() != self.buildings.len() {
            return Err("missing confirmed supply order identity".into());
        }
        Ok(SupplySnapshot {
            settings: self.settings.clone(), radius_m: self.radius_m,
            buildings: self.paid_rows().map(|(building, paid)| BuildingRow {
                building: building.clone(), paid,
            }).collect(),
            revealed: self.revealed.iter().map(|(&id, &p)| (id,p)).collect(),
            stored_kwh: self.stored_kwh.iter().map(|(&id, &v)| (id,v)).collect(),
            next_id: self.next_id, revision: self.revision,
            orders: self.orders, last_tick: self.last_tick,
        })
    }

    /// Detached reconstruction only. No quote, reveal callback, purchase,
    /// charging transfer, time catch-up or wallet mutation is replayed.
    pub(crate) fn restore_snapshot(
        snap: SupplySnapshot, expected: &SupplySettings, radius_m: f64,
        verified_field: impl FnMut(GasFieldId, DVec3) -> bool,
        mut verified_building: impl FnMut(&Building, Option<DVec3>) -> bool,
    ) -> Result<Self, String> {
        Self::restore_snapshot_links(snap,expected,radius_m,None,verified_field,
            |b,l,_|l.legacy().is_some_and(|legacy|verified_building(b,legacy)))
    }
    pub(crate) fn restore_snapshot_links(snap:SupplySnapshot,expected:&SupplySettings,radius_m:f64,
        generator:Option<(FrozenGasGeneratorTerms,GeneratorPowerSnapshot)>,mut verified_field:impl FnMut(GasFieldId,DVec3)->bool,
        mut verified_building:impl FnMut(&Building,BuildLinks,&BTreeMap<BuildingId,Building>)->bool)->Result<Self,String>{
        if snap.settings != *expected || snap.radius_m.to_bits() != radius_m.to_bits()
            || snap.buildings.len() > MAX_BUILDINGS || snap.revealed.len() > MAX_BUILDINGS
            || snap.stored_kwh.len() > MAX_BUILDINGS
            || snap.next_id as usize != snap.buildings.len()
            || snap.revision != (snap.buildings.len() + snap.revealed.len()) as u64
        {
            return Err("foreign or oversized supply snapshot".into());
        }
        let mut state = Self::new_with_generator(expected.clone(),radius_m,generator.as_ref().map(|(t,_)|*t))?;
        let mut last_field = None;
        for (id, p) in snap.revealed {
            if last_field.is_some_and(|old| id <= old) || !valid_position(p)
                || !verified_field(id,p)
            {
                return Err("invalid restored gas field identity/anchor".into());
            }
            state.revealed.insert(id,p);
            last_field = Some(id);
        }
        for (index, row) in snap.buildings.into_iter().enumerate() {
            let b = row.building;
            let order = row.paid.order;
            let i = usize::from(order.player);
            if b.id != BuildingId(index as u32) || !valid_position(b.ground)
                || order.seq == 0 || i >= state.orders.len() || state.orders[i].is_some_and(|seq| order.seq <= seq)
            {
                return Err("invalid restored supply id/order".into());
            }
            let mut root = None;
            let mut link = BuildLinks::None;
            let expected_price = match b.kind {
                BuildKind::Gasanschluss { field } => {
                    if state.revealed.get(&field) != Some(&b.ground)
                        || state.buildings.values().any(|old| old.kind == b.kind)
                    {
                        return Err("invalid restored gas field connection".into());
                    }
                    root = Some(b.id);
                    expected.gasanschluss_preis
                }
                BuildKind::Pipeline { from } => {
                    let upstream = state.buildings.get(&from).ok_or("restored pipe lacks prior tap")?;
                    root = Some(*state.gas_roots.get(&from).ok_or("restored pipe has no gas source")?);
                    let length = surface_distance(upstream.ground,b.ground,radius_m).ok_or("invalid restored pipe")?;
                    if length < MIN_PIPE_M || length > std::f64::consts::PI * radius_m - MIN_PIPE_M {
                        return Err("invalid restored pipe length".into());
                    }
                    link = BuildLinks::One(upstream.ground);
                    length * expected.pipeline_preis_pro_m
                }
                BuildKind::Speicher => expected.speicher_preis,
                BuildKind::Solarzelle { speicher } => {
                    let store = state.buildings.get(&speicher).ok_or("restored solar lacks prior store")?;
                    if store.kind != BuildKind::Speicher
                        || !surface_distance(store.ground,b.ground,radius_m).is_some_and(|d| d <= expected.kabel_max_m)
                    {
                        return Err("invalid restored solar connection".into());
                    }
                    link = BuildLinks::One(store.ground);
                    expected.solarzelle_preis
                }
                BuildKind::GasGenerator{from,speicher}=>{
                    let terms=state.generator_terms.ok_or("unselected restored generator")?;
                    let upstream=state.buildings.get(&from).ok_or("restored generator gas upstream missing")?;
                    state.gas_roots.get(&from).ok_or("restored generator lacks actual upstream gas root")?;
                    let store=state.buildings.get(&speicher).filter(|q|q.kind==BuildKind::Speicher).ok_or("restored generator storage missing")?;
                    let length=surface_distance(upstream.ground,b.ground,radius_m).ok_or("invalid restored generator gas tie")?;
                    if length<MIN_PIPE_M||length>std::f64::consts::PI*radius_m-MIN_PIPE_M
                        ||surface_distance(store.ground,b.ground,radius_m).is_none_or(|d|d>expected.kabel_max_m){
                        return Err("restored generator connection distance invalid".into());
                    }
                    link=BuildLinks::Generator{gas_from:upstream.ground,storage:store.ground};
                    terms.quote(length,expected.pipeline_preis_pro_m)?
                }
            };
            let connected = match b.kind { BuildKind::Pipeline { from } => Some(from), _ => None };
            if !expected_price.is_finite() || expected_price.to_bits() != row.paid.euros.to_bits()
                || state.buildings.values().any(|old| Some(old.id) != connected
                    && surface_distance(old.ground,b.ground,radius_m)
                        .is_none_or(|d| d < expected.bauabstand_m))
                || !verified_building(&b,link,&state.buildings)
            {
                return Err("invalid restored building ground/paid terms".into());
            }
            if let Some(root) = root { state.gas_roots.insert(b.id,root); }
            state.orders[i] = Some(order.seq);
            state.paid.insert(b.id,row.paid);
            Arc::make_mut(&mut state.taps).install(&b);
            state.buildings.insert(b.id,b);
        }
        if state.orders != snap.orders { return Err("supply order frontier mismatch".into()); }
        let mut previous = None;
        for (id, v) in snap.stored_kwh {
            if previous.is_some_and(|last| id <= last)
                || state.buildings.get(&id).map(|b| b.kind) != Some(BuildKind::Speicher)
                || !v.is_finite() || !(0.0..=expected.speicher_kwh).contains(&v)
                || (v > 0.0 && (snap.last_tick.is_none() || !state.buildings.values().any(|b| {
                    matches!(b.kind,BuildKind::Solarzelle{speicher}|BuildKind::GasGenerator{speicher,..} if speicher==id)
                })))
            {
                return Err("invalid stored supply energy".into());
            }
            state.stored_kwh.insert(id,v);
            previous = Some(id);
        }
        if state.buildings.values().filter(|b| b.kind == BuildKind::Speicher).count()
            != state.stored_kwh.len()
        {
            return Err("missing restored storage".into());
        }
        state.next_id = snap.next_id;
        state.revision = snap.revision;
        state.last_tick = snap.last_tick;
        if let Some((terms,proof))=generator{
            proof.validate(terms,expected.gas_l_pro_s,expected.speicher_kwh,&state.generator_links()?,state.last_tick.unwrap_or(0))?;
            state.generator_power=Some(proof);
        }
        Ok(state)
    }
}


#[cfg(test)]
mod service_tap_index_tests {
    use super::*;
    fn kind(i:u32)->BuildKind{match i%4{
        0=>BuildKind::Gasanschluss{field:GasFieldId(i)},1=>BuildKind::Pipeline{from:BuildingId(0)},
        2=>BuildKind::Speicher,_=>BuildKind::Solarzelle{speicher:BuildingId(2)}
    }}
    fn is_tap(b:&Building,k:Commodity)->bool{matches!((k,b.kind),
        (Commodity::Gas,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..})|(Commodity::Power,BuildKind::Speicher))}
    #[test]
    fn indexed_and_linear_candidates_match_at_edges_poles_and_mixed_scales(){
        // Include exact and +/- points around the original great-circle boundary,
        // bin seams at the equator and poles, clustered ties and ineligible panels.
        for (reach,radius) in [(40_f64,1000_f64),(40.,2000.),(40.,6250.),(7000.,2000.)]{
            let mut rows=Vec::new();
            for i in 0..192_u32{
                let base=[DVec3::X,-DVec3::X,DVec3::Y,-DVec3::Y,DVec3::Z,-DVec3::Z][(i as usize/4)%6];
                let axis=if base.x.abs()>0.5{DVec3::Z}else{DVec3::X};
                let fraction=[0.,0.999999999,1.,1.000000001,-1.,-0.8,2.1,0.5][(i as usize/24)%8];
                let angle=reach/radius*fraction;
                let p=(base*angle.cos()+axis*angle.sin())*(1.+i as f64);
                rows.push(Building{id:BuildingId(i),kind:kind(i),ground:p});
            }
            let mut index=ServiceTapIndex::new(reach,radius);
            for b in &rows{index.install(b);}
            for p in [DVec3::X,-DVec3::X,DVec3::Y,-DVec3::Y,DVec3::Z,-DVec3::Z,DVec3::new(1.,1.,1.)]{
                for k in [Commodity::Gas,Commodity::Power]{
                    let close=|b:&Building|surface_distance(p,b.ground,radius).is_some_and(|d|d<=reach);
                    let linear:BTreeSet<_>=rows.iter().filter(|b|is_tap(b,k)&&close(b)).map(|b|b.id).collect();
                    let mut near=Vec::new();
                    for tap in index.near(k,p){if close(&rows[tap.id.0 as usize]){near.push(tap.id);}}
                    let n=near.len();let selected=near.into_iter().collect::<BTreeSet<_>>();
                    assert_eq!(n,selected.len());assert_eq!(selected,linear);
                    if reach<radius{assert!(index.near(k,p).count()<index.all[k as usize].len());}
                }
            }
        }
    }
}

#[cfg(test)]
mod storage_power_rounding_tests {
    use super::*;
    #[test]
    fn full_store_never_starves_on_rounding_above_real_cap(){
        let mut stock=300.0;let cap=1.0/30.0;
        assert!(stock-(stock-cap)>cap); // historical rounded-up remainder bug
        for _ in 0..100{
            let (next,delivered)=bounded_withdrawal(stock,cap).expect("actual positive kWh");
            assert!(next<stock&&delivered==stock-next&&delivered<=cap&&delivered>0.);
            let (again,exact)=bounded_withdrawal(stock,delivered).unwrap();
            assert_eq!(next.to_bits(),again.to_bits());assert_eq!(exact,delivered);
            stock=next;
        }
    }
}

#[cfg(test)]
mod generator_domain_source_regressions{
    use super::*;
    fn ground(m:f64)->DVec3{let angle=m/2000.;DVec3::new(angle.sin(),angle.cos(),0.)*2000.}
    #[test]
    fn actual_paid_one_owner_gas_to_stock_and_detached_restore(){
        let settings=SupplySettings::from_toml(include_str!("../../assets/balancing.toml")).unwrap();
        let terms=FrozenGasGeneratorTerms::from_toml(include_str!("../../assets/forest-gas-generator.toml")).unwrap();
        let mut supply=GlobalSupply::new_with_generator(settings.clone(),2000.,Some(terms)).unwrap();supply.enable_storage_power().unwrap();
        supply.reveal_confirmed(GasFieldId(0),ground(0.)).unwrap();
        let mut debit_count=0;
        let mut buy=|s:&mut GlobalSupply,seq,kind,at|{
            let q=s.quote_links(ground(0.),ground(at),kind,|_,k,l,_|matches!(k,BuildKind::GasGenerator{..})==matches!(l,BuildLinks::Generator{..})).unwrap();
            s.confirm_purchase_links(q,OrderId{player:0,seq},ground(0.),|_,k,l,_|matches!(k,BuildKind::GasGenerator{..})==matches!(l,BuildLinks::Generator{..}),
                |_,_|{debit_count+=1;Ok(())}).unwrap()
        };
        let root=buy(&mut supply,1,BuildKind::Gasanschluss{field:GasFieldId(0)},0.);
        let store=buy(&mut supply,2,BuildKind::Speicher,10.);
        let kind=BuildKind::GasGenerator{from:root,speicher:store};
        assert!(supply.quote(ground(0.),ground(20.),kind,|_,_,_|true).is_err());
        for (i,at) in [20.,30.,40.].into_iter().enumerate(){buy(&mut supply,3+i as u32,kind,at);}
        assert_eq!(debit_count,5);assert_eq!(supply.stored_kwh(store),Some(0.));
        let first=supply.tick(1,1.,0.,&[]).unwrap();
        assert_eq!(first.generator_flow.len(),3);assert!(first.gas_flow.contains(&root));assert!(first.solar_flow.is_empty());
        let gas=first.generator_flow.iter().map(|r|r.consumed_l).sum::<f64>();
        let installed=first.generator_flow.iter().map(|r|r.installed_kwh).sum::<f64>();
        assert!(gas<=settings.gas_l_pro_s+1e-12&&installed>0.);assert!(energy_close(installed,supply.stored_kwh(store).unwrap(),3));
        let generator=supply.generator_snapshot().unwrap().unwrap().clone();let storage=supply.storage_power_snapshot().unwrap().unwrap();
        let snapshot=supply.snapshot().unwrap();
        assert!(GlobalSupply::restore_snapshot(snapshot.clone(),&settings,2000.,|_,_|true,|_,_|true).is_err());
        let mut restored=GlobalSupply::restore_snapshot_links(snapshot,&settings,2000.,Some((terms,generator.clone())),|_,_|true,
            |b,l,_|matches!(b.kind,BuildKind::GasGenerator{..})==matches!(l,BuildLinks::Generator{..})).unwrap();
        for (k,id) in [(Commodity::Power,store),(Commodity::Gas,root)]{
            assert_eq!(restored.taps.near(k,ground(0.)).map(|tap|tap.id).collect::<Vec<_>>(),vec![id]);
        }
        restored.restore_storage_power(storage).unwrap();assert_eq!(restored.stored_kwh(store),supply.stored_kwh(store));
        assert!(restored.tick(1,1.,0.,&[]).is_err());
        let next=restored.tick(2,1.,0.,&[]).unwrap();assert_ne!(next.generator_flow[0].generator,first.generator_flow[0].generator);
        generator.validate_successor(restored.generator_snapshot().unwrap().unwrap(),1).unwrap();
        let paused=restored.tick(3,0.,0.,&[]).unwrap();assert!(paused.generator_flow.is_empty()&&paused.gas_flow.is_empty());
    }
}


#[cfg(test)]
mod e288_robot_power_source_tests{
    use super::*;
    fn ground(m:f64)->DVec3{let angle=m/2000.;DVec3::new(angle.sin(),angle.cos(),0.)*2000.}
    #[test]
    fn legacy_storage_bytes_are_unchanged_in_nested_postcard_and_new_schema_is_distinct(){
        let old=StoragePowerSnapshot::fresh();
        let historical=postcard::to_stdvec(&(1u16,&old.sources,&old.solar_links,&old.vehicles,71u32)).unwrap();
        let current=postcard::to_stdvec(&(&old,71u32)).unwrap();
        assert_eq!(historical,current);
        let (decoded,tail)=postcard::from_bytes::<(StoragePowerSnapshot,u32)>(&historical).unwrap();
        assert!(!decoded.robot_only());assert_eq!(tail,71);
        let new=StoragePowerSnapshot::fresh_robot();
        let bytes=postcard::to_stdvec(&(&new,71u32)).unwrap();
        assert_ne!(bytes,historical);
        let (decoded,tail)=postcard::from_bytes::<(StoragePowerSnapshot,u32)>(&bytes).unwrap();
        assert!(decoded.robot_only());assert_eq!(tail,71);
    }
    #[test]
    fn paid_storage_coverage_never_crosses_unpowered_gap_and_expands_only_on_real_purchase(){
        let settings=SupplySettings::from_toml(include_str!("../../assets/balancing.toml")).unwrap();
        let reach=settings.versorgungsradius_m;
        let mut s=GlobalSupply::new(settings,2000.).unwrap();
        assert!(s.robot_power_coverage().is_none());
        s.enable_robot_power().unwrap();
        assert!(!s.robot_power_coverage().unwrap().covers(ground(0.)));
        let buy=|s:&mut GlobalSupply,seq,at|{
            let point=ground(at);
            let quote=s.quote(point,point,BuildKind::Speicher,|_,_,_|true).unwrap();
            s.confirm_purchase(quote,OrderId{player:0,seq},point,|_,_,_|true,|_,_|Ok(())).unwrap()
        };
        let first=buy(&mut s,1,0.);
        buy(&mut s,2,reach*2.+0.10);
        let from=ground(reach-0.10);let to=ground(reach+0.20);
        let before=s.robot_power_coverage().unwrap();
        assert!(before.covers(from)&&before.covers(to));
        assert!(!before.covers_motion(from,to)); // both endpoints are covered, gap is not
        assert_eq!(s.stored_kwh(first),Some(0.));
        let night=s.tick(1,1.,0.,&[ServiceRequest{consumer:ConsumerId::Robot(0),ground:from,need:ServiceNeed::PowerKwh(0.001)}]).unwrap();
        assert!(night.grants.is_empty()); // geometry is not energy
        buy(&mut s,3,reach);
        assert!(s.robot_power_coverage().unwrap().covers_motion(from,to));
        assert!(!before.covers_motion(from,to)); // old detached read never grows
    }
    #[test]
    fn exact_storage_arc_accepts_narrow_overlap_and_rejects_real_gap() {
        for radius in [1000.,2000.,6250.] {
            let reach=18.;
            let dir=|m:f64|{let a=m/radius;DVec3::new(a.cos(),a.sin(),0.)};
            let from=dir(reach-0.10);let to=dir(reach+0.10);
            let cover=|separation:f64|RobotPowerCoverage::fixture(radius,reach,
                &[(BuildingId(0),dir(0.)),(BuildingId(1),dir(separation))]);
            let overlap=cover(2.*reach-0.02);
            assert!(overlap.covers(from)&&overlap.covers(to));
            assert!(overlap.covers_motion(from,to)&&overlap.covers_motion(to,from));
            let gap=cover(2.*reach+0.02);
            assert!(gap.covers(from)&&gap.covers(to));
            assert!(!gap.covers_motion(from,to)&&!gap.covers_motion(to,from));
            assert!(overlap.covers_motion(from,from));
            assert!(!overlap.covers_motion(dir(-32.),from));
            // Crossing an off-axis storage boundary uses the projected cap,
            // not the equatorial reach guessed from the end points.
            let shifted=RobotPowerCoverage::fixture(radius,reach,
                &[(BuildingId(0),DVec3::new((2f64/radius).cos(),0.,(2f64/radius).sin()))]);
            assert!(shifted.covers_motion(dir(-1.),dir(1.)));
            assert!(!shifted.covers_motion(dir(-1.),dir(reach)));
        }
    }
    #[test]
    fn swept_index_keeps_cap_covering_only_the_middle_across_cube_seam() {
        let radius=2000.; let reach=6.1;
        let dir=|meters:f64|{
            let angle=std::f64::consts::FRAC_PI_4 + meters/radius;
            DVec3::new(angle.cos(),angle.sin(),0.)
        };
        // Enough paid fixture taps to select the real binned path.
        let mut taps:Vec<_>=(0..24).map(|i|(BuildingId(i),-dir(f64::from(i)))).collect();
        taps.extend([(BuildingId(24),dir(-12.)),(BuildingId(25),dir(12.))]);
        let a=dir(-12.);let b=dir(12.);
        let gap=RobotPowerCoverage::fixture(radius,reach,&taps);
        assert!(gap.covers(a)&&gap.covers(b)&&!gap.covers_motion(a,b));
        taps.push((BuildingId(26),dir(0.))); // outside either endpoint cap
        let full=RobotPowerCoverage::fixture(radius,reach,&taps);
        assert!(full.covers_motion(a,b)&&full.covers_motion(b,a));
    }

    #[test]
    fn two_paid_robot_demands_share_one_source_cap_and_never_admit_a_car(){
        let mut settings=SupplySettings::from_toml(include_str!("../../assets/balancing.toml")).unwrap();
        settings.ladeleistung_kw=36.;
        let mut s=GlobalSupply::new(settings.clone(),2000.).unwrap();
        s.enable_robot_power().unwrap();
        let buy=|s:&mut GlobalSupply,seq,kind,at|{
            let quote=s.quote(ground(0.),ground(at),kind,|_,_,_|true).unwrap();
            s.confirm_purchase(quote,OrderId{player:0,seq},ground(0.),|_,_,_|true,|_,_|Ok(())).unwrap()
        };
        let store=buy(&mut s,1,BuildKind::Speicher,0.);
        buy(&mut s,2,BuildKind::Solarzelle{speicher:store},10.);
        let demand=|consumer|ServiceRequest{consumer,ground:ground(2.),need:ServiceNeed::PowerKwh(0.008)};
        let requests=[demand(ConsumerId::Robot(0)),demand(ConsumerId::Robot(1))];
        let night=s.tick(1,1.,0.,&requests).unwrap();
        assert!(night.grants.is_empty()&&night.solar_flow.is_empty()&&night.storage_flow.is_empty());
        assert_eq!(s.stored_kwh(store),Some(0.));
        assert!(s.tick(2,1.,1.,&[demand(ConsumerId::Vehicle(0))]).is_err());
        assert_eq!(s.last_tick(),Some(1));
        let before=s.storage_power_snapshot().unwrap().unwrap();
        let day=s.tick(2,1.,1.,&requests).unwrap();
        assert_eq!(day.grants.len(),2);
        let mut actual_total=0.;
        for grant in day.grants{
            let consumed=s.consume_power_grant(grant).unwrap();
            let delivered=consumed.delivered_kwh();
            let installed=consumed.confirm_installed(delivered).unwrap();
            let read=s.confirm_power_install(installed).unwrap();
            assert!(matches!(read.consumer,ConsumerId::Robot(_)));
            actual_total+=read.withdrawn_kwh;
        }
        assert!(actual_total>0.008&&actual_total<=settings.ladeleistung_kw/3600.);
        let proof=s.storage_power_snapshot().unwrap().unwrap();
        assert!(proof.vehicles().iter().all(|r|*r==VehiclePowerFrontier::default()));
        assert_eq!(proof.robot_rows().count(),2);
        before.validate_successor(&proof,1).unwrap();
        assert!(before.validate_successor(&proof,2).is_err());
        let snapshot=s.snapshot().unwrap();
        let mut restored=GlobalSupply::restore_snapshot(snapshot,&settings,2000.,|_,_|true,|_,_|true).unwrap();
        assert!(restored.restore_storage_power(proof.clone()).is_err());
        restored.restore_robot_power(proof).unwrap();
        assert_eq!(s.stored_kwh(store),restored.stored_kwh(store));
        assert!(restored.tick(2,1.,1.,&requests).is_err());
    }
}
