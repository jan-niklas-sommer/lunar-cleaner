//! Exact, immutable authored station contact surfaces. No GLB, payment,
//! stage authority, World or renderer dependency here. The selected native
//! source must obtain this shape from already verified original COL meshes.
//! Physical support and station publication remain separate from ownership.
use super::{BuildingFrame,NormalHomebasePlan,OriginalShelterCandidate,OriginalShelterKind,VehicleContactBox,VehicleContactRead,VehicleContactStatus};
use super::vehicle_contact::wedge_box;
use bevy::math::DVec3;
use std::collections::{BTreeMap,BTreeSet};
#[path="world_design/station_foundations.rs"]
mod station_foundations;
pub(crate) use station_foundations::{FoundationReference,StationFoundationPlan,FoundationPart,FoundationArt,WorkshopRampWarp,probe_foundation_site};


const FLOOR_TOL:f64=0.055;
const SOLID_TOL:f64=0.015;
const GEOMETRY_TOL:f64=1e-7;
const MAX_MODEL_M:f64=100.;
const MAX_STATION_STEP_M:f64=0.35;

/// Geometry slot only; not a second paid station stage or order key.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum NormalStationWing{Workshop,Hangar}
impl NormalStationWing{
    pub(crate) fn index(self)->usize{match self{Self::Workshop=>0,Self::Hangar=>1}}
    fn original_path(self,plan:&NormalHomebasePlan)->&'static str{match self{
        Self::Workshop=>plan.yard().workshop().asset_path(),Self::Hangar=>plan.yard().hangar().asset_path(),
    }}
}
/// A real closed model-local cuboid/wedge, with bottom/top plane heights
/// at the two original z-endpoints. Only the exact named deck/ramp are
/// walkable supports. Roof, workbench and posts remain physical obstacles.
#[derive(Clone,Debug,PartialEq)]
pub(crate) struct StationContactSolid{name:String,min:DVec3,max:DVec3,bottom:[f64;2],top:[f64;2]}
impl StationContactSolid{
    /// Called only by the actual original COL verification adapter. This
    /// additionally rechecks the bounded model-local analytic shape: no
    /// Zone/Bay/corridor marker can be silently converted into a solid.
    pub(crate) fn from_verified_reference(name:&str,min:DVec3,max:DVec3,bottom:[f64;2],top:[f64;2])->Result<Self,String>{
        if !min.is_finite()||!max.is_finite()||!min.cmplt(max).all()||min.abs().max(max.abs()).max_element()>=MAX_MODEL_M
            ||!bottom.into_iter().chain(top).all(f64::is_finite)
            ||bottom[0]>=top[0]||bottom[1]>=top[1]
            ||(min.y-bottom[0].min(bottom[1])).abs()>GEOMETRY_TOL
            ||(max.y-top[0].max(top[1])).abs()>GEOMETRY_TOL
            ||!name.starts_with("COL_")||name.len()>32{
            return Err("invalid original station contact solid".into());
        }
        Ok(Self{name:name.to_string(),min,max,bottom,top})
    }
    fn on_floor(&self)->bool{matches!(self.name.as_str(),"COL_Deck"|"COL_Ramp"|"COL_Foundation_Deck")||self.name.starts_with("COL_Foundation_Ramp_")}
    fn at(&self,z:f64,ends:[f64;2])->f64{
        let t=((z-self.min.z)/(self.max.z-self.min.z)).clamp(0.,1.);
        ends[0]+(ends[1]-ends[0])*t
    }
    fn floor_below(&self,frame:BuildingFrame,dir:DVec3,cap:f64)->Option<f64>{
        if !self.on_floor(){return None;}
        let slope=(self.top[1]-self.top[0])/(self.max.z-self.min.z);let intercept=self.top[0]-slope*self.min.z;
        let denom=dir.dot(frame.up)-slope*dir.dot(frame.back);if denom<=0.{return None;}
        let rad=(frame.origin.dot(frame.up)+intercept-slope*frame.origin.dot(frame.back))/denom;
        let p=frame.to_local(dir*rad);
        // V2 generated panels share exact closed edges. Resolve numerical
        // body-space ray projection noise at those mathematical seams only;
        // never change original station tolerance or sample physical grade.
        let edge=if self.name.starts_with("COL_Foundation_"){GEOMETRY_TOL}else{0.};
        (rad.is_finite()&&rad>0.&&rad<=cap&&p.x>=self.min.x-edge&&p.x<=self.max.x+edge&&p.z>=self.min.z-edge&&p.z<=self.max.z+edge).then_some(rad)
    }
    fn overlaps_horizontal_rect(&self,a:DVec3,d:DVec3,mut lo:f64,mut hi:f64,radius:f64)->bool{
        // On this segment piece, nearest rectangle excess is affine in
        // t (breaks are at the actual x/z edges). Minimise its squared
        // distance exactly: a circular body, not an enlarged square corner.
        let mid=(lo+hi)*0.5;let p=a+d*mid;
        let x=if p.x<self.min.x{(a.x-self.min.x,d.x)}else if p.x>self.max.x{(a.x-self.max.x,d.x)}else{(0.,0.)};
        let z=if p.z<self.min.z{(a.z-self.min.z,d.z)}else if p.z>self.max.z{(a.z-self.max.z,d.z)}else{(0.,0.)};
        lo=lo.clamp(0.,1.);hi=hi.clamp(0.,1.);
        let rate=x.1*x.1+z.1*z.1;
        let t=if rate>0.{(-(x.0*x.1+z.0*z.1)/rate).clamp(lo,hi)}else{lo};
        let dx=x.0+x.1*t;let dz=z.0+z.1*t;
        dx*dx+dz*dz<=radius*radius
    }
    /// Continuous bounded body sweep through the actual authored solid.
    /// Split only where clamped z-edge heights or nearest x/z change; all
    /// vertical inequalities are affine per piece, so thin post/roof edges
    /// cannot vanish between movement substeps. No whole-world sampling.
    fn blocks_sweep(&self,a:DVec3,b:DVec3,radius:f64,height:f64,step:f64)->bool{
        let d=b-a;
        if a.x.min(b.x)>self.max.x+radius||a.x.max(b.x)<self.min.x-radius
            ||a.z.min(b.z)>self.max.z+radius||a.z.max(b.z)<self.min.z-radius
            ||a.y.min(b.y)>=self.max.y-SOLID_TOL||a.y.max(b.y)+height<=self.min.y+SOLID_TOL{return false;}
        // Fixed small collection; maximum 10 breakpoints (2 endpoints,
        // 2 x edges and 6 z edges incl. +/- body-radius slope extrema).
        let mut cuts=[0.;10];cuts[0]=0.;cuts[1]=1.;let mut n=2;
        for (start,delta,bounds,count) in [(a.x,d.x,[self.min.x,self.max.x,0.,0.,0.,0.],2),
            (a.z,d.z,[self.min.z,self.max.z,self.min.z-radius,self.min.z+radius,self.max.z-radius,self.max.z+radius],6)]{
            if delta.abs()<=f64::EPSILON{continue;}
            for edge in bounds.into_iter().take(count){let t=(edge-start)/delta;if t>0.&&t<1.{cuts[n]=t;n+=1;}}
        }
        cuts[..n].sort_by(f64::total_cmp);
        for pair in cuts[..n].windows(2){
            let (mut lo,mut hi)=(pair[0],pair[1]);
            if lo>hi{continue;}
            let vertical=|t:f64|->(f64,f64,f64){
                let p=a+d*t;
                let top=self.at(p.z-radius,self.top).max(self.at(p.z+radius,self.top));
                let bottom=self.at(p.z-radius,self.bottom).min(self.at(p.z+radius,self.bottom));
                // A grounded body may ascend only its actual step budget
                // onto a real deck/ramp. No cap when airborne. Under-deck
                // earth remains independent; high underside is solid.
                let floor=self.at(p.z,self.top)-FLOOR_TOL-step;
                (p.y+height-bottom-SOLID_TOL,top-p.y-SOLID_TOL,floor-p.y)
            };
            let (a0,a1,a2)=vertical(lo);let (b0,b1,b2)=vertical(hi);
            let (base_lo,base_hi)=(lo,hi);
            if !clip_positive(&mut lo,&mut hi,base_lo,base_hi,a0,b0)||!clip_positive(&mut lo,&mut hi,base_lo,base_hi,a1,b1){continue;}
            if self.on_floor()&&!clip_positive(&mut lo,&mut hi,base_lo,base_hi,a2,b2){continue;}
            if self.overlaps_horizontal_rect(a,d,lo,hi,radius){return true;}
        }
        false
    }
}
/// Intersect interval with a strictly positive affine inequality. Keep its
/// endpoints conservatively when interior overlap exists; a tangent-only
/// zero vertical penetration must not block standing at a floor surface.
fn clip_positive(lo:&mut f64,hi:&mut f64,a:f64,b:f64,va:f64,vb:f64)->bool{
    if va<=0.&&vb<=0.{return false;}
    if va>0.&&vb>0.{return *lo<=*hi;}
    let t=(a+(b-a)*(-va/(vb-va))).clamp(a,b);
    if va<=0.{*lo=(*lo).max(t);}else{*hi=(*hi).min(t);}
    if *lo>*hi{return false;}
    if *lo==*hi{let u=if b==a{0.}else{(*lo-a)/(b-a)};return va+(vb-va)*u>0.;}
    true
}

/// One actual visible original Gltf mesh primitive beneath a named neutral
/// mechanical joint. A conservative envelope of that individual real mesh
/// (not its whole sweep zone, not its aggregate sparse assembly). Neutral
/// contact is never a walkable surface and never changes paid ownership.
#[derive(Clone,Debug,PartialEq)]
pub(crate) struct StationNeutralPart{joint:String,min:DVec3,max:DVec3}
impl StationNeutralPart{
    pub(crate) fn from_actual_mesh(joint:&str,min:DVec3,max:DVec3)->Result<Self,String>{
        if !joint.starts_with("Joint_")||joint.len()>48||!min.is_finite()||!max.is_finite()
            ||!min.cmple(max).all()||(max-min).max_element()<0.01||min.abs().max(max.abs()).max_element()>=MAX_MODEL_M{
            return Err("invalid actual neutral station mesh envelope".into());
        }
        Ok(Self{joint:joint.to_string(),min,max})
    }
    pub(crate) fn joint(&self)->&str{&self.joint}
    pub(crate) fn bounds(&self)->(DVec3,DVec3){(self.min,self.max)}
    fn contact(&self)->StationContactSolid{
        // Exact visible primitive bounds; only a zero-thickness face gets
        // a small numeric collision thickness. No artificial full sweep.
        let margin=(DVec3::splat(0.002)-(self.max-self.min)).max(DVec3::ZERO)*0.5;
        let min=self.min-margin;let max=self.max+margin;
        StationContactSolid{name:self.joint.clone(),min,max,bottom:[min.y;2],top:[max.y;2]}
    }
}
/// No mutable scene or paid stage state. Whole actual measured COL set
/// for one original wing and exact source pin (validated before publication).
#[derive(Clone,Debug,PartialEq)]
pub(crate) struct StationPhysicalGeometry{
    wing:NormalStationWing,path:&'static str,fnv64:u64,solids:Vec<StationContactSolid>,
    neutral:Vec<StationNeutralPart>,neutral_contacts:Vec<StationContactSolid>,
    foundation:Option<StationFoundationPlan>,
}
impl StationPhysicalGeometry{
    pub(crate) fn from_verified_original(wing:NormalStationWing,path:&'static str,fnv64:u64,solids:Vec<StationContactSolid>,
        neutral:Vec<(String,DVec3,DVec3)>)->Result<Self,String>{
        if neutral.len()>42{return Err("bounded actual neutral joint primitives exceeded".into());}
        let mut neutral=neutral.into_iter().map(|(joint,min,max)|StationNeutralPart::from_actual_mesh(&joint,min,max)).collect::<Result<Vec<_>,_>>()?;
        let required:BTreeSet<_>=match wing{
            NormalStationWing::Workshop=>["COL_Deck","COL_Ramp","COL_Roof","COL_Workbench","COL_Post_0","COL_Post_1","COL_Post_2","COL_Post_3"].into_iter().collect(),
            NormalStationWing::Hangar=>["COL_Roof","COL_Post_0","COL_Post_1","COL_Post_2","COL_Post_3","COL_Post_4","COL_Post_5","COL_Post_6","COL_Post_7"].into_iter().collect(),
        };
        let actual:BTreeSet<_>=solids.iter().map(|s|s.name.as_str()).collect();
        let path_valid=match wing{
            NormalStationWing::Workshop=>matches!(path,"forest/claude/infrastructure/workshop/workshop_left_lod0.glb"|"forest/claude/infrastructure/workshop/workshop_right_lod0.glb"),
            // Actual selected Hangar LOD0 originals do not use the suffix.
            NormalStationWing::Hangar=>matches!(path,"forest/claude/infrastructure/hangar/hangar_left.glb"|"forest/claude/infrastructure/hangar/hangar_right.glb"),
        };
        if fnv64==0||!path_valid||actual!=required||solids.len()!=required.len(){return Err("incomplete original paid station contact set".into());}
        drop(actual); // release borrowed names before moving the physical solids
        // Exact counts from the selected original GLB primitives (both
        // sides share the count, never substitute a missing moving panel).
        let required_parts:BTreeMap<&str,usize>=match wing{
            NormalStationWing::Workshop=>[("Joint_Lift",6),("Joint_GarageDoor",8)].into_iter().collect(),
            NormalStationWing::Hangar=>[("Joint_Door_Aircraft",14),("Joint_Door_RobotLeft",14),("Joint_Door_RobotRight",14)].into_iter().collect(),
        };
        let counts={let mut counts=BTreeMap::new();for part in &neutral{*counts.entry(part.joint()).or_insert(0usize)+=1;}counts};
        if counts!=required_parts{return Err("incomplete actual neutral station joint primitives".into());}drop(counts);
        neutral.sort_by(|a,b|a.joint.cmp(&b.joint).then_with(||a.min.x.total_cmp(&b.min.x)).then_with(||a.min.y.total_cmp(&b.min.y))
            .then_with(||a.min.z.total_cmp(&b.min.z)).then_with(||a.max.x.total_cmp(&b.max.x)).then_with(||a.max.y.total_cmp(&b.max.y)).then_with(||a.max.z.total_cmp(&b.max.z)));
        let neutral_contacts=neutral.iter().map(StationNeutralPart::contact).collect();
        Ok(Self{wing,path,fnv64,solids,neutral,neutral_contacts,foundation:None})
    }
    /// Compute from the exact selected V2 terrain plus original verified
    /// reference. No active support or source modification yet.
    pub(crate) fn prepare_adaptive_foundation(&self,terrain:&crate::terrain::ForestTerrain,plan:&NormalHomebasePlan,r:&FoundationReference)->Result<StationFoundationPlan,String>{
        station_foundations::prepare(terrain,plan,self,r)
    }
    /// Called only after actual native renderer binds matching original root,
    /// generated visual solids, adjusted markers and canonical profile proof.
    pub(crate) fn with_adaptive_foundation(mut self,plan:&NormalHomebasePlan,foundation:StationFoundationPlan)->Result<Self,String>{
        if self.foundation.is_some()||!foundation.matches(plan,&self){return Err("foreign adaptive station foundation".into());}
        self.foundation=Some(foundation);Ok(self)
    }
    pub(crate) fn adaptive_foundation(&self)->Option<&StationFoundationPlan>{self.foundation.as_ref()}
    fn effective_solids(&self)->&[StationContactSolid]{self.foundation.as_ref().map_or(&self.solids,|p|&p.physical_solids)}
    fn effective_neutral(&self)->&[StationContactSolid]{self.foundation.as_ref().map_or(&self.neutral_contacts,|p|&p.neutral_contacts)}
    pub(crate) fn wing(&self)->NormalStationWing{self.wing}
    pub(crate) fn source(&self)->(&'static str,u64){(self.path,self.fnv64)}
    pub(crate) fn matches_plan(&self,plan:&NormalHomebasePlan)->bool{self.path==self.wing.original_path(plan)}
    /// Original source and actual instantiated neutral parts are measured
    /// independently. Stable sorted per-primitive envelopes must match.
    pub(crate) fn matches_loaded_original(&self,actual:&Self)->bool{
        self.wing==actual.wing&&self.source()==actual.source()&&self.solids==actual.solids&&self.neutral.len()==actual.neutral.len()
            &&self.neutral.iter().zip(&actual.neutral).all(|(a,b)|a.joint==b.joint&&a.min.distance(b.min)<=0.002&&a.max.distance(b.max)<=0.002)
    }
    pub(crate) fn floor_below(&self,frame:BuildingFrame,dir:DVec3,foot_radius:f64,max_step_m:f64)->Option<f64>{
        if !dir.is_normalized()||!foot_radius.is_finite()||foot_radius<=0.||!max_step_m.is_finite()||max_step_m<0.{return None;}
        let cap=foot_radius+max_step_m.min(MAX_STATION_STEP_M);
        self.effective_solids().iter().filter_map(|s|s.floor_below(frame,dir,cap)).max_by(f64::total_cmp)
    }
    pub(crate) fn blocks_sweep(&self,frame:BuildingFrame,from:DVec3,to:DVec3,radius:f64,height:f64,step:f64)->bool{
        if !from.is_finite()||!to.is_finite()||!radius.is_finite()||radius<0.||!height.is_finite()||height<=0.
            ||!step.is_finite()||step<0.{return true;}
        let Some(from_up)=from.try_normalize()else{return true;};let Some(to_up)=to.try_normalize()else{return true;};
        let mut a=frame.to_local(from);let mut b=frame.to_local(to);
        // Actual actor is radial, not aligned with the base chart everywhere.
        // Conservatively enclose the tilted body by extending horizontal
        // radius and its foot/base-y interval. The local walking ray itself
        // remains exact; no visual/layer change follows from this margin.
        let tilt=from_up.cross(frame.up).length().max(to_up.cross(frame.up).length()).clamp(0.,1.);
        let vertical_margin=radius*tilt;let radius=radius+(height+radius)*tilt;
        let height=height+2.*vertical_margin;a.y-=vertical_margin;b.y-=vertical_margin;
        if !a.is_finite()||!b.is_finite()||!radius.is_finite()||!height.is_finite(){return true;}
        // Broad phase in the real selected base chart eliminates antipodal
        // projections and all far terrain without scanning any scene/world.
        if (a.x.min(b.x)>MAX_MODEL_M+radius||a.x.max(b.x)< -MAX_MODEL_M-radius)
            ||(a.z.min(b.z)>MAX_MODEL_M+radius||a.z.max(b.z)< -MAX_MODEL_M-radius)
            ||a.y.min(b.y)>MAX_MODEL_M||a.y.max(b.y)+height< -MAX_MODEL_M{return false;}
        self.effective_solids().iter().chain(self.effective_neutral()).any(|s|s.blocks_sweep(a,b,radius,height,step.min(MAX_STATION_STEP_M)))
    }
    /// Exact convex OBB read against only the verified original static COLs
    /// and neutral actual per-primitive contacts. Keep all existing foot and
    /// floor queries intact; the terrain-only Fleet gets no invented support
    /// exception for a real inclined deck/ramp.
    pub(super) fn vehicle_box(&self,frame:BuildingFrame,query:VehicleContactBox,remaining:usize)->VehicleContactRead{
        use VehicleContactStatus as S;
        let Some(local)=query.model(frame)else{return VehicleContactRead::new(S::Invalid);};
        let mut out=VehicleContactRead::new(S::Clear);
        for solid in self.effective_solids().iter().chain(self.effective_neutral()){
            out.add(wedge_box(local,solid.min,solid.max,solid.bottom,solid.top,remaining.saturating_sub(out.interval_tests)));
            if out.status!=S::Clear{break;}
        }
        out
    }
    /// Installed original roof slab/actual posts only, no Zone/corridor or
    /// broad structure AABB. Both station wings are open-sided in the verified
    /// authored neutral state; a covered point can be partial protection only.
    fn original_weather_roof_band(&self,frame:BuildingFrame,eye:DVec3)->Option<(f64,f64)>{
        let p=frame.to_local(eye);if !p.is_finite(){return None;}
        let roof=self.effective_solids().iter().find(|s|s.name=="COL_Roof")?;
        // Conservative inner roof core excludes side overhangs/open edges.
        const INSET:f64=0.65;
        if p.x<=roof.min.x+INSET||p.x>=roof.max.x-INSET
            ||p.z<=roof.min.z+INSET||p.z>=roof.max.z-INSET{return None;}
        let bottom=roof.at(p.z,roof.bottom);let top=roof.at(p.z,roof.top);
        if !bottom.is_finite()||!top.is_finite()||bottom>=top||p.y>=bottom-0.25{return None;}
        match self.wing{
            NormalStationWing::Workshop=>{
                let deck=self.effective_solids().iter().find(|s|s.name=="COL_Deck")?;
                // The actual deck is the only admitted workshop floor here;
                // ramp, underneath the deck and elevated outside are excluded.
                if p.x<=deck.min.x+INSET||p.x>=deck.max.x-INSET
                    ||p.z<=deck.min.z+INSET||p.z>=deck.max.z-INSET{return None;}
                let floor=deck.at(p.z,deck.top);
                if !floor.is_finite()||p.y<=floor+0.15||p.y>=floor+2.25{return None;}
            }
            NormalStationWing::Hangar=>{
                // Hangar has no original authored COL_Deck: use only the
                // actual measured post bases as a conservative lower locality
                // bound. Native later requires real ground/driver pose; this
                // never installs a floor or claims a sealed hangar.
                let base=self.effective_solids().iter().filter(|s|s.name.starts_with("COL_Post_")).flat_map(|s|s.bottom)
                    .reduce(f64::max)?;
                if !base.is_finite()||p.y<=base+0.15{return None;}
            }
        }
        Some((bottom-0.15,top+0.65))
    }
    pub(crate) fn near_roof(&self,frame:BuildingFrame,eye:DVec3)->bool{
        let p=frame.to_local(eye);self.effective_solids().iter().filter(|s|s.name=="COL_Roof").any(|s|
            p.x>=s.min.x&&p.x<=s.max.x&&p.z>=s.min.z&&p.z<=s.max.z&&p.y>=-1.&&p.y<=s.max.y+0.1)
    }
}
/// Installed geometry retains exact immutable selected placement; unlike
/// a stage/price, this is a physical scene contact read only.
#[derive(Clone,Debug,PartialEq)]
pub(crate) struct BoundStationPhysicalSupport{plan:Vec<u8>,frame:BuildingFrame,geometry:StationPhysicalGeometry,foundation_witness:Option<Vec<u8>>}
impl BoundStationPhysicalSupport{
    pub(crate) fn new(plan:&NormalHomebasePlan,geometry:StationPhysicalGeometry)->Result<Self,String>{
        if !geometry.matches_plan(plan){return Err("foreign original station side".into());}
        let foundation_witness=geometry.adaptive_foundation().map(StationFoundationPlan::witness_bytes);
        Ok(Self{plan:plan.frozen_selection_bytes(),frame:plan.base().frame,geometry,foundation_witness})
    }
    pub(crate) fn matches_plan(&self,plan:&NormalHomebasePlan)->bool{self.plan==plan.frozen_selection_bytes()&&self.frame==plan.base().frame&&self.geometry.matches_plan(plan)}
    pub(crate) fn matches_source(&self,path:&str,fnv64:u64)->bool{self.geometry.source()==(path,fnv64)}
    pub(crate) fn matches_foundation_witness(&self,witness:Option<&[u8]>)->bool{self.foundation_witness.as_deref()==witness}
    pub(crate) fn floor_below(&self,dir:DVec3,foot:f64,step:f64)->Option<f64>{self.geometry.floor_below(self.frame,dir,foot,step)}
    pub(crate) fn blocks_sweep(&self,from:DVec3,to:DVec3,radius:f64,height:f64,step:f64)->bool{self.geometry.blocks_sweep(self.frame,from,to,radius,height,step)}
    pub(super) fn vehicle_box(&self,query:VehicleContactBox,remaining:usize)->VehicleContactRead{self.geometry.vehicle_box(self.frame,query,remaining)}
    pub(crate) fn original_shelter_candidate(&self,eye:DVec3)->Option<OriginalShelterCandidate>{
        let (roof_min_y,roof_max_y)=self.geometry.original_weather_roof_band(self.frame,eye)?;
        let (source_path,source_fnv64)=self.geometry.source();let wing=self.geometry.wing();
        Some(OriginalShelterCandidate{kind:OriginalShelterKind::StationWing(wing),frame:self.frame,
            source_path,source_fnv64,roof_min_y,roof_max_y,coverage_cap:match wing{
                NormalStationWing::Workshop=>0.35,NormalStationWing::Hangar=>0.45,
            }})
    }
    pub(crate) fn near_roof(&self,eye:DVec3)->bool{self.geometry.near_roof(self.frame,eye)}
}
