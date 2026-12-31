//! V2 selected station adaptive footing geometry. Actual original source
//! contact/markers remain immutable; this is a deterministic measured adapter,
//! not terrain edits, a second paid station owner or native scene admission.
use super::{BuildingFrame,NormalHomebasePlan,NormalStationWing,StationContactSolid,StationPhysicalGeometry};
use crate::terrain::{ForestTerrain,WaterKind};
use bevy::math::DVec3;
use std::collections::BTreeMap;
const MAX_FOUNDATION_M:f64=1.50;
const GRID_M:f64=0.75;
const MAX_RAMP_SLOPE:f64=0.19435420683629084; // exact original Workshop lane slope
const CLEARANCE:f64=0.035;
// Same closed-face numeric precision as station contact geometry, not a
// gameplay alignment/grade/step tolerance. Exact shared seam uses max top.
const GEOMETRY_EDGE_EPS:f64=1e-7;
/// Neutral imported reference DTO: all points/bounds must come from the actual
/// verified original StationReference. No StationStage/sale/runtime dependency.
#[derive(Clone,Debug)]
pub(crate) struct FoundationReference{
    pub markers:BTreeMap<String,DVec3>,
    pub zones:BTreeMap<String,(DVec3,DVec3)>,
    pub ground_bounds:(DVec3,DVec3),
    pub lane_width_m:Option<f64>,
    pub aircraft_height_m:Option<f64>,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum FoundationArt{StoneFoot,TimberPier,GroundPlatform,GroundRamp}
/// Shared same analytic closed solid, eight visible vertices and triangles.
#[derive(Clone,Debug,PartialEq)]
pub(crate) struct FoundationPart{
    pub art:FoundationArt,
    pub solid:StationContactSolid,
}
impl FoundationPart{
    pub(crate) fn vertices(&self)->[DVec3;8]{
        let s=&self.solid;let a=s.min;let b=s.max;
        [DVec3::new(a.x,s.bottom[0],a.z),DVec3::new(b.x,s.bottom[0],a.z),
         DVec3::new(a.x,s.top[0],a.z),DVec3::new(b.x,s.top[0],a.z),
         DVec3::new(a.x,s.bottom[1],b.z),DVec3::new(b.x,s.bottom[1],b.z),
         DVec3::new(a.x,s.top[1],b.z),DVec3::new(b.x,s.top[1],b.z)]
    }
    /// Outward oriented closed render faces; same exact analytical contact
    /// solid, no separate visual approximate height or invisible collision.
    pub(crate) const TRIANGLES:[[u32;3];12]=[[0,2,1],[1,2,3],[4,5,6],[5,7,6],
        [0,4,2],[4,6,2],[1,3,5],[5,3,7],[0,1,4],[1,5,4],[2,6,3],[3,6,7]];
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct WorkshopRampWarp{
    pub z0:f64,pub z1:f64,pub x0:f64,pub x1:f64,pub toe_delta_m:f64,
    pub original_top:[f64;2],pub original_bottom:[f64;2],
}
impl WorkshopRampWarp{
    /// Actual ramp/attached trim mesh vertices only, in original base chart.
    /// Native adapter must prove original connected ramp role and apply the
    /// same shear to attached trim + normals; never deform roof or unrelated
    /// material-group vertices solely based on their broad asset bounds.
    pub(crate) fn offset_at(self,z:f64)->f64{
      self.toe_delta_m*((z-self.z0)/(self.z1-self.z0)).clamp(0.,1.)
    }
    pub(crate) fn transform_ramp_vertex(self,p:DVec3)->DVec3{p+DVec3::Y*self.offset_at(p.z)}
    pub(crate) fn transform_ramp_normal(self,n:DVec3,z:f64)->Option<DVec3>{
      if !n.is_finite()||!z.is_finite(){return None;}
      let k=if z>=self.z0&&z<=self.z1{self.toe_delta_m/(self.z1-self.z0)}else{0.};
      DVec3::new(n.x,n.y,n.z-k*n.y).try_normalize()
    }
}
#[derive(Clone,Debug,PartialEq)]
pub(crate) struct StationFoundationPlan{
    pub wing:NormalStationWing,pub lift_m:f64,
    pub parts:Vec<FoundationPart>,pub ramp_warps:Vec<WorkshopRampWarp>,
    pub adjusted_markers:BTreeMap<String,DVec3>,
    pub(crate) physical_solids:Vec<StationContactSolid>,
    pub(crate) neutral_contacts:Vec<StationContactSolid>,
    plan:Vec<u8>,source:(&'static str,u64),frame:BuildingFrame,
    original_solids:Vec<StationContactSolid>,original_neutral:Vec<StationContactSolid>,
}
impl StationFoundationPlan{
    pub(crate) fn matches(&self,plan:&NormalHomebasePlan,original:&StationPhysicalGeometry)->bool{
      self.plan==plan.frozen_selection_bytes()&&self.frame==plan.base().frame&&self.source==original.source()&&self.wing==original.wing()&&self.original_solids==original.solids&&self.original_neutral==original.neutral_contacts
    }
    /// Deterministic identity for selected recipe/frozen-source native owner.
    /// Enable only after this is included in selected paid station proof and
    /// exact visible generated mesh+adjusted marker/frost/contact binding.
    pub(crate) fn witness_bytes(&self)->Vec<u8>{
      let mut v=b"station-v2-adaptive-foundations-1".to_vec();
      v.extend_from_slice(&(self.plan.len() as u32).to_le_bytes());v.extend_from_slice(&self.plan);
      v.extend_from_slice(self.source.0.as_bytes());v.push(0);v.extend_from_slice(&self.source.1.to_le_bytes());
      v.push(self.wing.index() as u8);v.extend_from_slice(&self.lift_m.to_bits().to_le_bytes());
      for n in self.frame.origin.to_array().into_iter().chain(self.frame.right.to_array()).chain(self.frame.up.to_array()).chain(self.frame.back.to_array()){v.extend_from_slice(&n.to_bits().to_le_bytes());}
      for s in &self.physical_solids{
        v.extend_from_slice(s.name.as_bytes());v.push(0);
        for n in s.min.to_array().into_iter().chain(s.max.to_array()).chain(s.bottom).chain(s.top){v.extend_from_slice(&n.to_bits().to_le_bytes());}
      }
      for (name,p) in &self.adjusted_markers{
        v.extend_from_slice(name.as_bytes());v.push(0);
        for n in p.to_array(){v.extend_from_slice(&n.to_bits().to_le_bytes());}
      }
      v
    }
}
fn ground(t:&ForestTerrain,f:BuildingFrame,x:f64,z:f64)->Option<(f64,f64)>{
    // Match existing native terrain_fit radial sampling contract exactly.
    let dir=f.to_body(DVec3::new(x,0.,z)).try_normalize()?;let s=t.sample(dir)?;
    (s.water==WaterKind::Dry).then(||(f.to_local(s.ground_position()).y,s.slope_radians().to_degrees()))
}
#[derive(Clone,Copy)]
struct Rect{x0:f64,x1:f64,z0:f64,z1:f64}
impl Rect{
    fn from_bounds(a:DVec3,b:DVec3)->Result<Self,String>{
      if !a.is_finite()||!b.is_finite()||a.x>=b.x||a.z>=b.z||a.abs().max(b.abs()).max_element()>100.{return Err("invalid real station bounds".into());}
      Ok(Self{x0:a.x,x1:b.x,z0:a.z,z1:b.z})
    }
    fn samples(self,read:impl FnMut(f64,f64)->Result<(),String>)->Result<(),String>{self.samples_at(GRID_M,read)}
    fn samples_at(self,step:f64,mut read:impl FnMut(f64,f64)->Result<(),String>)->Result<(),String>{
      let nx=((self.x1-self.x0)/step).ceil().max(1.) as usize;
      let nz=((self.z1-self.z0)/step).ceil().max(1.) as usize;
      if nx>100||nz>100{return Err("station foundation sample budget".into());}
      for i in 0..=nx{for j in 0..=nz{read(self.x0+(self.x1-self.x0)*i as f64/nx as f64,self.z0+(self.z1-self.z0)*j as f64/nz as f64)?;}}
      Ok(())
    }
}
fn measured(t:&ForestTerrain,f:BuildingFrame,r:Rect,max_slope:f64)->Result<[f64;2],String>{
    let mut lo=f64::INFINITY;let mut hi=f64::NEG_INFINITY;
    r.samples(|x,z|{let(y,s)=ground(t,f,x,z).ok_or("wet or missing foundation earth")?;
      if !y.is_finite()||!s.is_finite()||s>max_slope{return Err("actual foundation grade exceeds original limit".into());}
      lo=lo.min(y);hi=hi.max(y);Ok(())})?;
    Ok([lo,hi])
}
fn solid(name:&str,r:Rect,bottom:[f64;2],top:[f64;2])->Result<StationContactSolid,String>{
    StationContactSolid::from_verified_reference(name,DVec3::new(r.x0,bottom[0].min(bottom[1]),r.z0),DVec3::new(r.x1,top[0].max(top[1]),r.z1),bottom,top)
}
fn make_part(name:&str,art:FoundationArt,r:Rect,bottom:[f64;2],top:[f64;2])->Result<FoundationPart,String>{
    if top[0].max(top[1])-bottom[0].min(bottom[1])>MAX_FOUNDATION_M{return Err(format!("{name}: actual footing exceeds bounded height"));}
    Ok(FoundationPart{art,solid:solid(name,r,bottom,top)?})
}
fn translated(s:&StationContactSolid,lift:f64)->StationContactSolid{
    let mut c=s.clone();c.min.y+=lift;c.max.y+=lift;c.bottom=c.bottom.map(|y|y+lift);c.top=c.top.map(|y|y+lift);c
}
fn flat_toe(t:&ForestTerrain,f:BuildingFrame,x0:f64,x1:f64,z:f64,max_slope:f64)->Result<f64,String>{
    // Exact 0.75m cross-lane checks including both edges. At the real toe,
    // the original <=0.12m alignment and slope requirements still apply.
    let n=((x1-x0)/GRID_M).ceil().max(1.) as usize;
    if n>100{return Err("station toe sample bound".into());}
    let mut lo=f64::INFINITY;let mut hi=f64::NEG_INFINITY;
    for i in 0..=n{
      let(y,s)=ground(t,f,x0+(x1-x0)*i as f64/n as f64,z).ok_or("missing dry ramp toe")?;
      if s>max_slope||!s.is_finite()||!y.is_finite(){return Err("ramp toe exceeds original grade".into());}
      lo=lo.min(y);hi=hi.max(y);
    }
    let y=hi+0.01;
    if y-lo>0.12{return Err(format!("uneven real ramp toe [{lo:.3},{hi:.3}] exceeds original alignment"));}
    Ok(y)
}
fn check_grade(t:&ForestTerrain,f:BuildingFrame,s:&StationContactSolid,slope:f64)->Result<(),String>{
    Rect::from_bounds(s.min,s.max)?.samples(|x,z|{
      let(y,g)=ground(t,f,x,z).ok_or("missing dry station route")?;
      if g>slope||y>s.at(z,s.top)+0.04{return Err("station floor/ramp intersects actual earth or exceeds original grade".into());}
      Ok(())
    })
}
/// Rare genuine longitudinal hump fallback. Retain the exact old straight
/// panel when it fits. For a failed bay only, rebuild all its width strips
/// with the same midpoint seam, using dense true terrain and exact original
/// deck/toe endpoints. Raising the midpoint envelope (never lowering terrain or
/// relaxing original tolerances) makes both visible and physical top continuous.
fn hangar_hump_panels(t:&ForestTerrain,f:BuildingFrame,straight:&[FoundationPart],bay:usize)->Result<Vec<FoundationPart>,String>{
    let mut mids=Vec::with_capacity(straight.len());
    for part in straight{
      let s=&part.solid;let rect=Rect::from_bounds(s.min,s.max)?;
      let mid=(rect.z0+rect.z1)*0.5;
      let mut need=(s.top[0]+s.top[1])*0.5;
      // Original .75m check remains for the old straight path. New raised
      // fallback samples finer <=.20m horizontal spacing, including endpoints.
      // No permitted earth intrusion on the newly generated hump surface.
      rect.samples_at(0.20,|x,z|{
        let(y,g)=ground(t,f,x,z).ok_or("wet or missing hump ramp ground")?;
        if !y.is_finite()||!g.is_finite()||g>12.{return Err("actual hump ramp exceeds original grade".into());}
        let (w,end)=if z<=mid{((z-rect.z0)/(mid-rect.z0),s.top[0])}else{((rect.z1-z)/(rect.z1-mid),s.top[1])};
        let required=y+0.002; // actual above-ground visible surface, not a penetration allowance
        if w<=GEOMETRY_EDGE_EPS{
          if required>end+GEOMETRY_EDGE_EPS{return Err("fixed actual ramp endpoint cannot clear ground".into());}
        }else{need=need.max((required-(1.-w)*end)/w);}
        Ok(())
      })?;
      mids.push(need);
    }
    // Shared transverse seam: raise only lower neighbouring midpoint
    // requirements until all discontinuities remain <= original 6cm.
    // Forward/backward maximum envelope gives deterministic minimal lift.
    for j in 1..mids.len(){mids[j]=mids[j].max(mids[j-1]-0.06);}
    for j in (1..mids.len()).rev(){mids[j-1]=mids[j-1].max(mids[j]-0.06);}
    let mut out=Vec::with_capacity(straight.len()*2);
    for (k,(part,mid_y)) in straight.iter().zip(mids).enumerate(){
      let s=&part.solid;let rect=Rect::from_bounds(s.min,s.max)?;
      let mid=(rect.z0+rect.z1)*0.5;
      for (j,(z0,z1,top)) in [(rect.z0,mid,[s.top[0],mid_y]),(mid,rect.z1,[mid_y,s.top[1]])].into_iter().enumerate(){
        if (top[1]-top[0]).abs()/(z1-z0)>12_f64.to_radians().tan(){return Err("actual hump ramp cannot meet original longitudinal grade".into());}
        let piece=Rect{x0:rect.x0,x1:rect.x1,z0,z1};
        let [lo,_]=measured(t,f,piece,12.)?;
        let part=make_part(&format!("COL_Foundation_Ramp_{bay}_{k}_{j}"),FoundationArt::GroundRamp,piece,[lo-0.045;2],top)?;
        piece.samples_at(0.20,|x,z|{
          let(y,g)=ground(t,f,x,z).ok_or("missing actual raised ramp ground")?;
          if g>12.||y>part.solid.at(z,part.solid.top)+GEOMETRY_EDGE_EPS{return Err("actual generated hump ramp cannot clear terrain".into());}
          // The bottom is a real embedded visible structural surface; dense
          // sampling must never find a floating underside.
          if part.solid.at(z,part.solid.bottom)>y+GEOMETRY_EDGE_EPS{return Err("actual generated hump ramp has floating underside".into());}
          Ok(())
        })?;
        out.push(part);
      }
    }
    Ok(out)
}
/// V2-only actual original geometry adapter. The caller must pass the measured
/// original station reference, not a guessed rectangle or fabricated marker.
pub(crate) fn prepare(
    t:&ForestTerrain,plan:&NormalHomebasePlan,original:&StationPhysicalGeometry,r:&FoundationReference
)->Result<StationFoundationPlan,String>{
    if t.selected_planet_recipe().is_none_or(|x|x.version()!=2)||!original.matches_plan(plan)||original.foundation.is_some()
      ||plan.base().seed!=t.seed(){return Err("foreign or non-V2 station foundation".into());}
    prepare_on_frame(t,plan.base().frame,plan.frozen_selection_bytes(),original,r)
}
fn prepare_on_frame(t:&ForestTerrain,f:BuildingFrame,plan_bytes:Vec<u8>,original:&StationPhysicalGeometry,r:&FoundationReference)->Result<StationFoundationPlan,String>{
    let wing=original.wing();
    let c=build_on_frame(t,f,wing,&original.solids,&original.neutral_contacts,r)?;
    Ok(StationFoundationPlan{wing,lift_m:c.lift_m,parts:c.parts,ramp_warps:c.ramp_warps,adjusted_markers:c.adjusted_markers,
      physical_solids:c.physical_solids,neutral_contacts:c.neutral_contacts,plan:plan_bytes,source:original.source(),frame:f,
      original_solids:original.solids.clone(),original_neutral:original.neutral_contacts.clone()})
}
/// The detached algorithm has no publication identity, asset pin, neutral scene
/// owner or paid station state. Native authenticated preparation wraps this
/// same result in the actual original/selection witness; site selection drops it.
struct FoundationGeometry{
    lift_m:f64,parts:Vec<FoundationPart>,ramp_warps:Vec<WorkshopRampWarp>,
    adjusted_markers:BTreeMap<String,DVec3>,physical_solids:Vec<StationContactSolid>,neutral_contacts:Vec<StationContactSolid>,
}
/// Explicit planning-only V2 eligibility for original pinned authoring COLs and
/// reference data. Caller must obtain these from the actual original authoring
/// record; this API cannot construct StationPhysicalGeometry, a source token or
/// publishable plan and never bypasses later native GLB/neutral/receipt proof.
pub(crate) fn probe_foundation_site(
    t:&ForestTerrain,f:BuildingFrame,wing:NormalStationWing,original:&[StationContactSolid],r:&FoundationReference,
)->Result<(),String>{
    if t.selected_planet_recipe().is_none_or(|recipe|recipe.version()!=2){return Err("foundation site probe requires selected V2 terrain".into());}
    // Site eligibility accepts only a genuine rigid radial body chart. A
    // scaled/sheared/reflected axis would measure smaller or displaced earth
    // footprints than the real physical model, even if samples happen to fit.
    const CHART_EPS:f64=1e-8;
    let Some(radial)=f.origin.try_normalize()else{return Err("invalid V2 foundation site chart".into());};
    if !f.origin.is_finite()||[f.right,f.up,f.back].iter().any(|a|!a.is_finite()||(a.length_squared()-1.).abs()>CHART_EPS)||
       f.right.dot(f.up).abs()>CHART_EPS||f.right.dot(f.back).abs()>CHART_EPS||f.up.dot(f.back).abs()>CHART_EPS||
       f.up.cross(f.back).distance(f.right)>CHART_EPS||radial.distance(f.up)>CHART_EPS{
        return Err("nonrigid or nonradial V2 foundation site chart".into());
    }
    let required:&[&str]=match wing{
      NormalStationWing::Workshop=>&["COL_Deck","COL_Ramp","COL_Roof","COL_Workbench","COL_Post_0","COL_Post_1","COL_Post_2","COL_Post_3"],
      NormalStationWing::Hangar=>&["COL_Roof","COL_Post_0","COL_Post_1","COL_Post_2","COL_Post_3","COL_Post_4","COL_Post_5","COL_Post_6","COL_Post_7"],
    };
    if original.len()!=required.len()||required.iter().any(|name|original.iter().filter(|s|s.name==*name).count()!=1)||
       r.markers.len()!=if wing==NormalStationWing::Workshop{38}else{61}||
       r.markers.values().any(|p|!p.is_finite()||p.abs().max_element()>100.)||
       r.zones.values().any(|(a,b)|!a.is_finite()||!b.is_finite()||!a.cmple(*b).all()||a.abs().max(b.abs()).max_element()>100.){
      return Err("incomplete original authoring site probe".into());
    }
    let(mut a,mut b)=original.iter().map(|s|(s.min,s.max)).chain(r.zones.iter().filter(|(k,_)|k.as_str()!="Zone_Join").map(|(_,b)|*b))
      .fold((DVec3::splat(f64::INFINITY),DVec3::splat(f64::NEG_INFINITY)),|(lo,hi),(a,b)|(lo.min(a),hi.max(b)));
    if (a.x+b.x)<0.{b.x=b.x.min(-6.7);}else{a.x=a.x.max(6.7);}
    if (a,b)!=r.ground_bounds{return Err("foreign original authoring frost footprint".into());}
    let _=build_on_frame(t,f,wing,original,&[],r)?;
    Ok(())
}
fn build_on_frame(t:&ForestTerrain,f:BuildingFrame,wing:NormalStationWing,original_solids:&[StationContactSolid],
    original_neutral:&[StationContactSolid],r:&FoundationReference)->Result<FoundationGeometry,String>{
    let footprint=Rect::from_bounds(r.ground_bounds.0,r.ground_bounds.1)?;
    let global=measured(t,f,footprint,14.)?;
    let mut parts=Vec::new();let mut warps=Vec::new();
    // Workshop stays at exact original MainBase-deck join; Hangar is raised
    // independently to an actual dry level pad, keeping all original door
    // neutral heights and aircraft clearance relative to new platform.
    let lift=if wing==NormalStationWing::Workshop{0.}else{global[1]+CLEARANCE};
    if !lift.is_finite()||lift.abs()>MAX_FOUNDATION_M{return Err("station lift out of bounded measured site".into());}
    let mut physical=original_solids.iter().map(|s|translated(s,lift)).collect::<Vec<_>>();
    let neutral_contacts=original_neutral.iter().map(|s|translated(s,lift)).collect::<Vec<_>>();
    let mut adjusted=r.markers.iter().map(|(k,p)|(k.clone(),*p+DVec3::Y*lift)).collect::<BTreeMap<_,_>>();
    let post_count=if wing==NormalStationWing::Workshop{4}else{8};
    if r.markers.keys().filter(|n|n.starts_with("Post_Foot_")).count()!=post_count{return Err("missing actual station foot markers".into());}
    for i in 0..post_count{
      let name=format!("Post_Foot_{i}");let p=*r.markers.get(&name).ok_or("missing original foot marker")?;
      let col=physical.iter().find(|s|s.name==format!("COL_Post_{i}")).ok_or("missing original post contact")?;
      if (p.x-(col.min.x+col.max.x)*0.5).abs()>1e-6||(p.z-(col.min.z+col.max.z)*0.5).abs()>1e-6||(p.y+lift-col.min.y).abs()>1e-6{return Err("original post marker/COL mismatch".into());}
      let rect=Rect{x0:(col.min.x-0.12).max(footprint.x0),x1:(col.max.x+0.12).min(footprint.x1),
          z0:(col.min.z-0.12).max(footprint.z0),z1:(col.max.z+0.12).min(footprint.z1)};
      let [low,high]=measured(t,f,rect,14.)?;
      let top=(high+0.04).max(p.y+lift+0.01);
      if top>col.max.y-0.10{return Err("post footing obstructs original structural top".into());}
      let part=make_part(&format!("COL_Foundation_Post_{i}"),FoundationArt::StoneFoot,rect,[low-0.045;2],[top;2])?;
      adjusted.insert(name,DVec3::new(p.x,top,p.z));parts.push(part);
    }
    if wing==NormalStationWing::Workshop{
      let index=physical.iter().position(|s|s.name=="COL_Ramp").ok_or("missing original workshop ramp")?;
      let ramp=physical.remove(index);
      let toe=*r.markers.get("Ramp_Toe").ok_or("missing actual ramp toe")?;
      let width=r.lane_width_m.ok_or("missing original lane width")?;
      if !(1.0..=12.0).contains(&width)||(toe.z-ramp.max.z).abs()>1e-6||(toe.y-ramp.top[1]).abs()>1e-6{return Err("original ramp/marker mismatch".into());}
      // Real crossfall at the fixed toe exceeds an entire flat lane slab;
      // replace only the original ramp with contiguous bounded timber panel
      // wedges. Each has the exact original deck join and source thickness.
      let n=((ramp.max.x-ramp.min.x)/0.60).ceil() as usize;
      let mut prior=None::<f64>;let mut toe_height=None;
      for i in 0..n{
        let x0=ramp.min.x+(ramp.max.x-ramp.min.x)*i as f64/n as f64;
        let x1=ramp.min.x+(ramp.max.x-ramp.min.x)*(i+1) as f64/n as f64;
        let landing=flat_toe(t,f,x0,x1,toe.z,14.)?.max(ramp.top[1]);
        if prior.is_some_and(|p|(p-landing).abs()>0.06){return Err("workshop transverse panel step exceeds 6cm".into());}prior=Some(landing);
        let delta=landing-ramp.top[1];if delta.abs()>1.0{return Err("ramp warp exceeds shallow site".into());}
        let slope=(ramp.top[0]-landing)/(ramp.max.z-ramp.min.z);
        if !(0.0..=MAX_RAMP_SLOPE+1e-8).contains(&slope){return Err("adapted workshop ramp steeper than original".into());}
        let rect=Rect{x0,x1,z0:ramp.min.z,z1:ramp.max.z};
        let s=solid(&format!("COL_Foundation_Ramp_{i}"),rect,[ramp.bottom[0],ramp.bottom[1]+delta],[ramp.top[0],landing])?;
        check_grade(t,f,&s,14.)?;
        // Precise panel mesh is the actual physical wedge, not invisible
        // overlay on the old ramp. Native visual owner must replace only
        // the original ramp boards and adapt the verified attached trim.
        parts.push(FoundationPart{art:FoundationArt::GroundRamp,solid:s});
        warps.push(WorkshopRampWarp{z0:rect.z0,z1:rect.z1,x0,x1,toe_delta_m:delta,original_top:ramp.top,original_bottom:ramp.bottom});
        if toe.x>=x0-GEOMETRY_EDGE_EPS&&toe.x<=x1+GEOMETRY_EDGE_EPS{toe_height=Some(toe_height.map_or(landing,|y:f64|y.max(landing)));}
      }
      adjusted.insert("Ramp_Toe".into(),DVec3::new(toe.x,toe_height.ok_or("ramp center panel absent")?,toe.z));
      // Actual generated pier extensions below the first/last adapted panel
      // where needed. Both physical and visible surfaces terminate at its
      // analytic top/bottom; no root shift and no terrain flattening.
      for (j,fraction) in [0.25,0.5,0.75].into_iter().enumerate(){for (k,x) in [ramp.min.x+0.5,ramp.max.x-0.5].into_iter().enumerate(){
        let z=ramp.min.z+(ramp.max.z-ramp.min.z)*fraction;let rect=Rect{x0:x-0.18,x1:x+0.18,z0:z-0.18,z1:z+0.18};
        let panel=parts.iter().find(|p|p.art==FoundationArt::GroundRamp&&p.solid.min.x<=x&&p.solid.max.x>=x).ok_or("missing actual pier panel")?;
        let [lo,hi]=measured(t,f,rect,14.)?;
        let top=[panel.solid.at(rect.z0,panel.solid.bottom),panel.solid.at(rect.z1,panel.solid.bottom)];
        if top[0].min(top[1])<=hi+0.03{continue;}
        let s=solid(&format!("COL_Foundation_Pier_{j}_{k}"),rect,[lo-0.045;2],top)?;
        if s.max.y-s.min.y>3.0{return Err("actual workshop pier too tall".into());}
        parts.push(FoundationPart{art:FoundationArt::TimberPier,solid:s});
      }}
      let deck=physical.iter().find(|s|s.name=="COL_Deck").ok_or("missing original workshop deck")?;
      check_grade(t,f,deck,14.)?;
    }else{
      let roof=physical.iter().find(|s|s.name=="COL_Roof").ok_or("missing original hangar roof")?;
      let aircraft=r.aircraft_height_m.ok_or("missing actual aircraft height")?;
      if !aircraft.is_finite()||aircraft<=0.||roof.bottom[0].min(roof.bottom[1])-lift<aircraft+0.10{return Err("insufficient actual raised aircraft clearance".into());}
      let deck_rect=Rect{x0:footprint.x0,x1:footprint.x1,z0:footprint.z0,z1:6.65};
      let [lo,hi]=measured(t,f,deck_rect,14.)?;
      if lift<hi+CLEARANCE-1e-8{return Err("hangar deck does not clear ground".into());}
      let deck=make_part("COL_Foundation_Deck",FoundationArt::GroundPlatform,deck_rect,[lo-0.045;2],[lift;2])?;
      parts.push(deck);
      for (i,key) in ["Aircraft","RobotLeft","RobotRight"].into_iter().enumerate(){
        let (a,b)=*r.zones.get(&format!("Bay_{key}_Corridor")).ok_or("missing actual hangar bay corridor")?;
        let rect=Rect::from_bounds(a,b)?;
        let name=format!("Exit_{key}");let p=*r.markers.get(&name).ok_or("missing exact berth exit marker")?;
        if p.x<rect.x0||p.x>rect.x1||p.z<deck_rect.z1||p.z>rect.z1{return Err("actual exit marker outside generated ramp".into());}
        let n=((rect.x1-rect.x0)/0.60).ceil() as usize;let mut prior=None::<f64>;let mut exit_height=None::<f64>;
        let mut straight=Vec::with_capacity(n);let mut needs_hump=false;
        for k in 0..n{
          let x0=rect.x0+(rect.x1-rect.x0)*k as f64/n as f64;let x1=rect.x0+(rect.x1-rect.x0)*(k+1) as f64/n as f64;
          let landing=flat_toe(t,f,x0,x1,rect.z1,12.)?;
          if prior.is_some_and(|p|(p-landing).abs()>0.06){return Err("hangar transverse panel step exceeds 6cm".into());}prior=Some(landing);
          let ramp_rect=Rect{x0,x1,z0:deck_rect.z1,z1:rect.z1};
          if ramp_rect.z1<=ramp_rect.z0||(lift-landing).abs()/(ramp_rect.z1-ramp_rect.z0)>12_f64.to_radians().tan(){return Err("hangar access ramp exceeds original grade".into());}
          let [low,_]=measured(t,f,ramp_rect,12.)?;
          let part=make_part(&format!("COL_Foundation_Ramp_{i}_{k}"),FoundationArt::GroundRamp,ramp_rect,[low-0.045;2],[lift,landing])?;
          if check_grade(t,f,&part.solid,12.).is_err(){needs_hump=true;}
          straight.push(part);
        }
        let panels=if needs_hump{hangar_hump_panels(t,f,&straight,i)?}else{straight};
        for part in panels{
          let s=&part.solid;
          if p.x>=s.min.x-GEOMETRY_EDGE_EPS&&p.x<=s.max.x+GEOMETRY_EDGE_EPS&&p.z>=s.min.z-GEOMETRY_EDGE_EPS&&p.z<=s.max.z+GEOMETRY_EDGE_EPS{
            let y=s.at(p.z,s.top);
            exit_height=Some(exit_height.map_or(y,|old|old.max(y)));
          }
          parts.push(part);
        }
        adjusted.insert(name,DVec3::new(p.x,exit_height.ok_or("no actual exit panel contact")?,p.z));
      }
      for (name,p) in &r.markers{if name.starts_with("Berth_")||name.starts_with("Exit_Store"){
        if p.x<deck_rect.x0||p.x>deck_rect.x1||p.z<deck_rect.z0||p.z>deck_rect.z1{return Err("actual berth marker outside grounded deck".into());}
        adjusted.insert(name.clone(),DVec3::new(p.x,lift,p.z));
      }}
    }
    if parts.len()>100{return Err("station foundation part budget".into());}
    // Canonical existing StationFrostScan/reference rectangle remains the
    // complete receipt footprint. Refuse any extra physical/visual extent.
    if parts.iter().any(|p|p.solid.min.x<footprint.x0-1e-8||p.solid.max.x>footprint.x1+1e-8||
       p.solid.min.z<footprint.z0-1e-8||p.solid.max.z>footprint.z1+1e-8){
        return Err("adaptive station generated support exceeds canonical frost footprint".into());
    }
    physical.extend(parts.iter().map(|p|p.solid.clone()));
    Ok(FoundationGeometry{lift_m:lift,parts,ramp_warps:warps,adjusted_markers:adjusted,physical_solids:physical,neutral_contacts})
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::terrain::{ForestTerrainSettings,SelectedPlanetRecipe};
    fn vec3(v:&toml::Value)->DVec3{
        let a=v.as_array().unwrap();DVec3::new(a[0].as_float().unwrap(),a[1].as_float().unwrap(),a[2].as_float().unwrap())
    }
    fn fixture(name:&str,wing:NormalStationWing)->(StationPhysicalGeometry,FoundationReference){
        let t:toml::Value=toml::from_str(include_str!("../../../docs/abnahme/E129-E130-station-authoring.toml")).unwrap();
        let m=t["model_assets"].as_array().unwrap().iter().find(|m|m["asset_path"].as_str()==Some(name)).unwrap();
        let markers=m["marker_translations_xyz_m"].as_table().unwrap().iter().map(|(k,v)|(k.clone(),vec3(v))).collect::<BTreeMap<_,_>>();
        let zones=m["measured_zones"].as_table().unwrap().iter().map(|(k,v)|(k.clone(),(vec3(&v["min_xyz_m"]),vec3(&v["max_xyz_m"])))).collect::<BTreeMap<_,_>>();
        let solids=m["colliders"].as_array().unwrap().iter().map(|v|{
           let a=vec3(&v["bounds"]["min_xyz_m"]);let b=vec3(&v["bounds"]["max_xyz_m"]);
           let name=v["name"].as_str().unwrap();
           let (lo,hi)=if name=="COL_Ramp"{let top=[2.8,markers["Ramp_Toe"].y];([top[0]-0.25,top[1]-0.25],top)}else{([a.y;2],[b.y;2])};
           StationContactSolid::from_verified_reference(name,a,b,lo,hi).unwrap()
        }).collect::<Vec<_>>();
        let (mut lo,mut hi)=solids.iter().map(|s|(s.min,s.max)).chain(zones.iter().filter(|(k,_)|k.as_str()!="Zone_Join").map(|(_,b)|*b))
           .fold((DVec3::splat(f64::INFINITY),DVec3::splat(f64::NEG_INFINITY)),|(lo,hi),(a,b)|(lo.min(a),hi.max(b)));
        if (lo.x+hi.x)<0.{hi.x=hi.x.min(-6.7);}else{lo.x=lo.x.max(6.7);}
        let r=FoundationReference{markers,zones,ground_bounds:(lo,hi),lane_width_m:m["details"].get("lane_width_m").and_then(toml::Value::as_float),
           aircraft_height_m:m["details"].get("cessna_height_m").and_then(toml::Value::as_float)};
        // Exact COL contract module, no native asset or neutral-mesh claim:
        // actual neutral envelopes still require native verification.
        (StationPhysicalGeometry{wing,path:"cpu-original-reference",fnv64:1,solids,neutral:Vec::new(),neutral_contacts:Vec::new(),foundation:None},r)
    }
    #[test]
    fn actual_large_station_hump_fallback(){
        let t=ForestTerrain::with_selected_recipe(42,6250.,ForestTerrainSettings::default(),SelectedPlanetRecipe{
           size_id:2,version:2,face_resolution:1048576,graph_face_side:128,village_count:120,additional_links:16,vegetation_subdivisions:11,
           biome_version:crate::terrain::biome::BIOME_RECIPE_VERSION}).unwrap();
        let f=BuildingFrame{origin:DVec3::new(5362.3616456308855,-1511.4843768277944,-2866.3058025520795),
           right:DVec3::new(-0.4952254959608223,-0.12720766698808064,-0.8594009062188656),
           up:DVec3::new(0.8558692284606171,-0.2412431411596232,-0.457481814521262),
           back:DVec3::new(-0.1491293798169051,-0.9620914490332548,0.22834288202726483)};
        let (g,r)=fixture("models/home_base/hangar_right.glb",NormalStationWing::Hangar);
        assert!(probe_foundation_site(&t,f,g.wing(),&g.solids,&r).is_ok());
        let plan=prepare_on_frame(&t,f,vec![],&g,&r).unwrap();
        assert_eq!(plan,prepare_on_frame(&t,f,vec![],&g,&r).unwrap());
        println!("actual Large hangar lift={} parts={}",plan.lift_m,plan.parts.len());
        assert!(plan.parts.len()>54&&plan.parts.len()<=100);
        let a=plan.parts.iter().find(|p|p.solid.name=="COL_Foundation_Ramp_0_0_0").unwrap();
        let b=plan.parts.iter().find(|p|p.solid.name=="COL_Foundation_Ramp_0_0_1").unwrap();
        assert_eq!(a.solid.max.z,b.solid.min.z);assert_eq!(a.solid.top[1],b.solid.top[0]);
        for (name,marker) in &plan.adjusted_markers{
          if name.starts_with("Berth_")||name.starts_with("Exit_"){
            let body=f.to_body(*marker);let radius=body.length();let dir=body/radius;
            let physical=plan.physical_solids.iter().filter_map(|s|s.floor_below(f,dir,radius+0.12)).max_by(f64::total_cmp).unwrap();
            assert!((physical-radius).abs()<1e-7,"{name} exact marker/actual support mismatch");
          }
        }
        // Previously failing actual ground point; no earth intrusion remains.
        let x=7.947754374;let z=13.365999859;let y=ground(&t,f,x,z).unwrap().0;
        let new_top=plan.parts.iter().filter(|p|p.art==FoundationArt::GroundRamp&&x>=p.solid.min.x-GEOMETRY_EDGE_EPS&&x<=p.solid.max.x+GEOMETRY_EDGE_EPS&&z>=p.solid.min.z&&z<=p.solid.max.z).map(|p|p.solid.at(z,p.solid.top)).max_by(f64::total_cmp).unwrap();
        assert!(new_top>=y,"actual hump still penetrates generated ramp");
    }
    #[test]
    fn actual_medium_station_adaptive_foundations(){
        let t=ForestTerrain::with_selected_recipe(42,2000.,ForestTerrainSettings::default(),SelectedPlanetRecipe{
           size_id:1,version:2,face_resolution:262144,graph_face_side:56,village_count:24,additional_links:5,vegetation_subdivisions:8,
           biome_version:crate::terrain::biome::BIOME_RECIPE_VERSION}).unwrap();
        let f=BuildingFrame{origin:DVec3::new(793.223648916119,934.3410518989446,-1591.3337070062212),
           right:DVec3::new(-0.8520955221705273,0.5078551662352184,-0.12655572379444158),
           up:DVec3::new(0.3949104670958085,0.4651664908583933,-0.7922536580923173),
           back:DVec3::new(-0.343480631295436,-0.7250539744810025,-0.5969236048391706)};
        for (name,wing) in [("models/home_base/workshop_right.glb",NormalStationWing::Workshop),("models/home_base/hangar_left.glb",NormalStationWing::Hangar)]{
            let (g,r)=fixture(name,wing);
            assert!(probe_foundation_site(&t,f,wing,&g.solids,&r).is_ok());
            for bad in [BuildingFrame{right:f.right*0.5,..f},BuildingFrame{right:-f.right,..f},
                BuildingFrame{back:(f.back+f.right*0.1).normalize(),..f},BuildingFrame{origin:f.origin+f.right,..f},
                BuildingFrame{origin:DVec3::NAN,..f}]{
                assert!(probe_foundation_site(&t,bad,wing,&g.solids,&r).is_err(),"invalid detached chart accepted");
            }
            assert!(probe_foundation_site(&t,f,wing,&g.solids[..g.solids.len()-1],&r).is_err());
            let result=prepare_on_frame(&t,f,vec![],&g,&r);
            println!("{name}: {:?}",result.as_ref().map(|p|(p.lift_m,p.parts.len(),p.ramp_warps.len())));
            let p=result.unwrap();
            assert!(p.parts.len()<=64&&p.parts.iter().all(|q|q.vertices().iter().all(|v|v.is_finite())));
            assert_eq!(p,prepare_on_frame(&t,f,vec![],&g,&r).unwrap());
            assert!(p.physical_solids.iter().any(|s|s.on_floor()));
            for part in &p.parts{
                let s=&part.solid;let v=part.vertices();
                assert!(s.min.cmplt(s.max).all());
                for tri in FoundationPart::TRIANGLES{let [a,b,c]=tri.map(|i|v[i as usize]);assert!((b-a).cross(c-a).length_squared()>1e-14);}
                if s.on_floor(){
                  let z=(s.min.z+s.max.z)*0.5;let x=(s.min.x+s.max.x)*0.5;
                  let y=s.at(z,s.top);
                  let exact=f.to_body(DVec3::new(x,y,z));let radius=exact.length();let dir=exact/radius;
                  assert!((s.floor_below(f,dir,radius+0.01).unwrap()-radius).abs()<1e-6);
                  let foot=DVec3::new(x,y+0.08,z);
                  assert!(!s.blocks_sweep(foot,foot,0.3,1.74,0.));
                }
            }
            // Exact source marker at a shared panel seam must resolve to
            // the highest actual closed-face support, never iteration order.
            for (name,marker) in &p.adjusted_markers{
              if name=="Ramp_Toe"||name.starts_with("Berth_")||name.starts_with("Exit_"){
                let body=f.to_body(*marker);let radius=body.length();let dir=body/radius;
                let physical=p.physical_solids.iter().filter_map(|s|s.floor_below(f,dir,radius+0.12)).max_by(f64::total_cmp).unwrap();
                assert!((physical-radius).abs()<1e-7,"{name} exact marker/actual support mismatch {}m",physical-radius);
              }
            }
            assert!(!p.witness_bytes().is_empty());
        }
    }
}
