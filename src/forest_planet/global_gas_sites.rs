//! E268 deterministic near-settlement gas resources for ForestSurfaceV1.
//! No random reveal, scanner, wallet, heat or rendered state. Site identity
//! derives from the existing frozen seeded village node plus a fixed slot.
use crate::{global_supply::GasFieldId,layout::{ForestLayout,ForestLayoutSettings,NodeId,VegetationAnchor,VegetationKind,VillageAnchor},
    terrain::{ForestTerrain,ForestTerrainSettings,WaterKind},preview_streaming_mesh::LocalFrame};
use bevy::math::DVec3;
use std::collections::BTreeMap;

pub(crate) use crate::global_supply::GAS_CATALOG_VERSION;
// The real gasfeld.glb's transformed footprint fits inside this reserved
// square (verified by the native actual-loaded asset witness). No gameplay
// field size inferred from an arbitrary model name.
pub(crate) const GAS_HALF_M:f64=4.;
pub(crate) const GAS_SITE_RADIUS_M:f64=5.8;
const SLOTS:u32=2;
const CANDIDATES:usize=32;
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct GasSite{pub id:GasFieldId,pub village:NodeId,pub direction:DVec3,pub ground:DVec3}
#[derive(Debug)]
pub(crate) struct GasCatalogue{
    version:u32,seed:u64,radius:f64,layout:ForestLayoutSettings,terrain:ForestTerrainSettings,
    sites:BTreeMap<GasFieldId,GasSite>,
}
fn mix(mut x:u64)->u64{x^=x>>30;x=x.wrapping_mul(0xbf58476d1ce4e5b9);x^=x>>27;x=x.wrapping_mul(0x94d049bb133111eb);x^(x>>31)}
fn unit_phase(seed:u64)->f64{(mix(seed)>>11) as f64/(1u64<<53) as f64}
fn distance(a:DVec3,b:DVec3,r:f64)->f64{a.cross(b).length().atan2(a.dot(b))*r}
fn tangent_basis(q:DVec3)->Option<(DVec3,DVec3)>{let e=q.cross(if q.y.abs()>0.9{DVec3::X}else{DVec3::Y}).try_normalize()?;Some((e,q.cross(e).try_normalize()?))}
fn offset(q:DVec3,t:DVec3,metres:f64,r:f64)->DVec3{let a=metres/r;(q*a.cos()+t*a.sin()).normalize()}
fn patch(q:DVec3,x:f64,z:f64,r:f64)->Option<DVec3>{let (a,b)=tangent_basis(q)?;let d=a*x+b*z;Some(if let Some(t)=d.try_normalize(){offset(q,t,d.length(),r)}else{q})}
fn fit(terrain:&ForestTerrain,layout:&ForestLayout,q:DVec3,cache:&mut BTreeMap<NodeId,Vec<VegetationAnchor>>)->Option<DVec3>{
    if layout.road_near(q,GAS_SITE_RADIUS_M+0.8).is_some()||layout.village_near(q,GAS_SITE_RADIUS_M+0.8).is_some(){return None;}
    let center=terrain.sample(q)?;if center.water!=WaterKind::Dry||center.slope_radians().to_degrees()>5.{return None;}
    let ground=center.ground_position();let r=terrain.radius_m();let frame=LocalFrame::from_radial(ground,q).ok()?;
    // Real low embedded deposit must rest in dry shallow terrain. The
    // entire reservation is conservative relative to the original mesh.
    for x in [-GAS_HALF_M,-2.,0.,2.,GAS_HALF_M]{for z in [-GAS_HALF_M,-2.,0.,2.,GAS_HALF_M]{
        let d=frame.local_to_body(DVec3::new(x,0.,z)).try_normalize()?;let s=terrain.sample(d)?;
        if s.water!=WaterKind::Dry||s.slope_radians().to_degrees()>7.||frame.body_to_local(s.ground_position()).y.abs()>0.23{return None;}
    }}
    // Stable vegetation cells, including neighbouring cube faces, derived
    // through the existing layout's exact mapper. Live mesh clearance is
    // checked again before an actual reveal. Never remove a generated tree.
    let mut ids=std::collections::BTreeSet::new();
    for x in [-16.,-8.,0.,8.,16.]{for z in [-16.,-8.,0.,8.,16.]{ids.insert(layout.cell_for(patch(q,x,z,r)?)?);}}
    for id in ids{
        let anchors=cache.entry(id).or_insert_with(||layout.vegetation_for_cell(terrain,id));
        for a in anchors{
            let broad=match a.kind{VegetationKind::Conifer|VegetationKind::Broadleaf|VegetationKind::Birch=>7.5,
                VegetationKind::Deadwood|VegetationKind::AridRock=>2.8,_=>1.5};
            if distance(q,a.direction,r)<GAS_SITE_RADIUS_M+broad*a.scale_hint{return None;}
        }
    }Some(ground)
}
fn choose(terrain:&ForestTerrain,layout:&ForestLayout,v:&VillageAnchor,slot:u32,
    cache:&mut BTreeMap<NodeId,Vec<VegetationAnchor>>,prior:&BTreeMap<GasFieldId,GasSite>)->Option<GasSite>{
    let id=GasFieldId(v.node.0.checked_mul(SLOTS)?.checked_add(slot)?.checked_add(1)?);
    let phase=unit_phase(layout.seed()^u64::from(id.0).rotate_left(17)^0x6761735f76315f31)*std::f64::consts::TAU;
    let q=v.direction;let east=(v.access_heading-q*v.access_heading.dot(q)).try_normalize()?;let north=q.cross(east).try_normalize()?;
    // Near-settlement source groups, never on a road or village plot. Slot
    // 0 starts closest; the fixed deterministic fallback rings keep failed
    // candidate sites absent, not a random position chosen on discovery.
    for i in 0..CANDIDATES{
        let ring=(i/8) as f64;let angle=phase+(i%8) as f64*std::f64::consts::TAU/8.+ring*0.19;
        let dist=v.clearing_radius_m+GAS_SITE_RADIUS_M+3.+f64::from(slot)*16.+ring*12.;
        let dir=offset(q,east*angle.cos()+north*angle.sin(),dist,terrain.radius_m());
        if prior.values().any(|a|distance(dir,a.direction,terrain.radius_m())<2.*GAS_SITE_RADIUS_M+6.){continue;}
        if let Some(ground)=fit(terrain,layout,dir,cache){return Some(GasSite{id,village:v.node,direction:dir,ground});}
    }None
}
impl GasCatalogue{
    pub(crate) fn derive(terrain:&ForestTerrain,layout:&ForestLayout)->Result<Self,String>{
        if !layout.matches_terrain(terrain){return Err("gas catalogue requires matching frozen forest terrain/layout".into());}
        let mut sites=BTreeMap::new();let mut cache=BTreeMap::new();let mut villages=layout.villages().to_vec();
        villages.sort_by_key(|v|(!v.is_homebase,v.node));
        for v in &villages {for slot in 0..SLOTS {if let Some(site)=choose(terrain,layout,v,slot,&mut cache,&sites){
            if sites.insert(site.id,site).is_some(){return Err("duplicate deterministic gas site".into());}
        }}}
        Ok(Self{version:GAS_CATALOG_VERSION,seed:layout.seed(),radius:layout.radius_m(),layout:layout.settings(),terrain:terrain.settings(),sites})
    }
    pub(crate) fn matches(&self,terrain:&ForestTerrain,layout:&ForestLayout)->bool{
        self.version==GAS_CATALOG_VERSION&&layout.matches_terrain(terrain)&&layout.seed()==self.seed&&layout.radius_m().to_bits()==self.radius.to_bits()
            &&layout.settings()==self.layout&&terrain.settings()==self.terrain
    }
    pub(crate) fn site(&self,id:GasFieldId)->Option<&GasSite>{self.sites.get(&id)}
    pub(crate) fn sites(&self)->impl Iterator<Item=&GasSite>{self.sites.values()}
    pub(crate) fn confirms(&self,id:GasFieldId,ground:DVec3)->bool{self.site(id).is_some_and(|s|s.ground==ground)}
}
