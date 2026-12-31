//! Explicit V2-only village details, derived from the native versioned village
//! planner. No independent scene/physics/mark owner and no historical recipe
//! activation. The native stream/collision adapter must admit this plan before
//! creating any base/frost pair.
use crate::{
    global_decor_render::{building_paths, DecorBodyPose},
    global_decor_stream::DecorLod,
    layout::{ForestLayout, VillageId},
    preview_world_placements::{PlacementId, VillageDecorAnchor, VillageDecorKind, VillageLayoutV2},
    terrain::{ForestTerrain,WaterKind},
};
use bevy::math::{DVec2,DVec3};
use bevy::prelude::Vec3;
use std::collections::BTreeSet;

pub(crate) const VILLAGE_DETAIL_RECIPE: u32=2;
// Native V1 homes 0..6 and V2 homes/outbuildings 32..49 remain distinct.
// This range is opt-in only after save/profile and native support admission.
pub(crate) const DETAIL_SLOT_START:u8=128;
pub(crate) const END_POST_SLOT:u8=137;
const ROAD_SPACE:f64=0.65;
const PROP_SPACE:f64=0.25;
const MAX_DETAILS:usize=9;

#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct OriginalBounds { pub min:DVec3, pub max:DVec3 }
impl OriginalBounds {
    const fn new(lo:[f64;3],hi:[f64;3])->Self {
        Self{min:DVec3::new(lo[0],lo[1],lo[2]),max:DVec3::new(hi[0],hi[1],hi[2])}
    }
    fn radius(self)->f64 {
        DVec2::new(self.min.x.abs().max(self.max.x.abs()),self.min.z.abs().max(self.max.z.abs())).length()
    }
    fn translated(self,d:DVec3)->Self {Self{min:self.min+d,max:self.max+d}}
    fn union(self,b:Self)->Self {Self{min:self.min.min(b.min),max:self.max.max(b.max)}}
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct DetailModel {
    pub stem:&'static str,
    // Outward-rounded actual transformed original mesh vertices, ALL 3 LODs.
    // These are placement/clearance witnesses, not invented solid colliders.
    pub base:OriginalBounds,
    pub with_frost:OriginalBounds,
}
impl DetailModel {
    const fn new(stem:&'static str,base:OriginalBounds,with_frost:OriginalBounds)->Self{Self{stem,base,with_frost}}
    pub(crate) fn paths(self,lod:DecorLod)->(String,String){building_paths(self.stem,lod)}
}
const fn bounds(lo:[f64;3],hi:[f64;3])->OriginalBounds{OriginalBounds::new(lo,hi)}
// Actual binary GLB audit at pinned 7613b688; full transformed POSITION streams.
const WELL:DetailModel=DetailModel::new("villages/details/brunnen",bounds([-1.431,-0.501,-1.160],[1.431,3.423,1.160]),bounds([-1.431,-0.501,-1.275],[1.431,3.617,1.266]));
const BENCH:DetailModel=DetailModel::new("villages/details/bank",bounds([-0.781,-0.121,-0.244],[0.781,0.971,0.351]),bounds([-0.791,-0.121,-0.271],[0.791,1.008,0.351]));
const SIGN:DetailModel=DetailModel::new("villages/details/wegweiser",bounds([-0.828,-0.551,-0.252],[0.828,2.621,0.252]),bounds([-0.828,-0.551,-0.252],[0.828,2.671,0.252]));
const PLANTER:DetailModel=DetailModel::new("villages/details/hochbeet",bounds([-0.896,-0.301,-0.476],[0.896,0.633,0.476]),bounds([-0.896,-0.301,-0.477],[0.896,0.633,0.480]));
const LANTERN:DetailModel=DetailModel::new("villages/details/laternenmast",bounds([-0.299,-0.551,-0.305],[0.771,2.901,0.305]),bounds([-0.319,-0.551,-0.305],[0.771,2.951,0.305]));
const WOODPILE:DetailModel=DetailModel::new("villages/details/holzlager",bounds([-1.361,-0.401,-0.666],[1.361,1.906,0.595]),bounds([-1.463,-0.401,-0.771],[1.456,2.132,0.639]));
const MAILBOX:DetailModel=DetailModel::new("villages/details/briefkasten",bounds([-0.161,-0.501,-0.297],[0.188,1.441,0.261]),bounds([-0.161,-0.501,-0.297],[0.188,1.466,0.261]));
const FENCE:DetailModel=DetailModel::new("villages/details/zaun",bounds([-1.085,-0.551,-0.041],[1.001,1.206,0.127]),bounds([-1.089,-0.551,-0.076],[1.001,1.241,0.127]));
const POST:DetailModel=DetailModel::new("villages/details/zaun_pfosten",bounds([-0.085,-0.551,-0.041],[0.085,1.206,0.127]),bounds([-0.089,-0.551,-0.041],[0.085,1.241,0.127]));

#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct DetailPart {
    pub id:PlacementId,
    pub model:DetailModel,
    // Stable model-local relative location. The compound fence endpoint must
    // use exactly +X in BOTH base and frost pairs, never another ground sample.
    pub offset:DVec3,
}
#[derive(Clone,Debug,PartialEq)]
pub(crate) struct VillageDetailPlacement {
    pub id:PlacementId,
    pub kind:VillageDecorKind,
    pub direction:DVec3,
    pub ground_position:DVec3,
    // Measured vertical support correction, never changes earth or the
    // original reservation direction. All paired part poses inherit it.
    pub foundation_lift_m:f64,
    pub foundation_relief_m:f64,
    pub front_heading:DVec3,
    pub parts:Vec<DetailPart>,
    pub base_bounds:OriginalBounds,
    pub clearance_bounds:OriginalBounds,
}
impl VillageDetailPlacement {
    pub(crate) fn body_pose(&self)->DecorBodyPose {
        let up=self.direction;
        let back=-self.front_heading;
        DecorBodyPose{origin:self.ground_position+up*self.foundation_lift_m,x:up.cross(back),y:up,z:back,scale:Vec3::ONE}
    }
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum Omission { NoMeasuredSpace, TerrainSupport, AccessClearance, DetailOverlap }
#[derive(Clone,Debug,PartialEq)]
pub(crate) struct VillageDetailPlan {
    pub recipe:u32,
    pub seed:u64,
    pub village:VillageId,
    pub placements:Vec<VillageDetailPlacement>,
    pub omitted:Vec<(u8,Omission)>,
}

fn specification(slot:u8,kind:VillageDecorKind)->Option<DetailModel>{
    match (slot,kind) {
        (0,VillageDecorKind::Well)=>Some(WELL),
        (1|2,VillageDecorKind::Bench)=>Some(BENCH),
        (3,VillageDecorKind::Sign)=>Some(SIGN),
        (4,VillageDecorKind::Planter)=>Some(PLANTER),
        (5,VillageDecorKind::Lantern)=>Some(LANTERN),
        (6,VillageDecorKind::Woodpile)=>Some(WOODPILE),
        (7,VillageDecorKind::Mailbox)=>Some(MAILBOX),
        (8,VillageDecorKind::Fence)=>Some(FENCE),
        _=>None,
    }
}
fn unit(q:DVec3)->bool{q.is_finite()&&(q.length_squared()-1.).abs()<=1e-8}
fn arc(a:DVec3,b:DVec3,radius:f64)->f64 {a.cross(b).length().atan2(a.dot(b))*radius}
// The actual minor great-circle samples come from the V2 planner. Use the
// same closest-point test as the native road arc, keeping inclusive endpoints.
// This extra measured-asset gate does not generate a second path.
fn near_route(direction:DVec3,route:&[DVec3],radius:f64,clearance:f64)->bool {
    if route.is_empty(){return false;}
    if route.iter().any(|q|!unit(*q)){return true;}
    if route.len()==1{return arc(direction,route[0],radius)<=clearance;}
    route.windows(2).any(|p| {
        let [a,b]=[p[0],p[1]];
        let mut d=arc(direction,a,radius).min(arc(direction,b,radius));
        if let Some(normal)=a.cross(b).try_normalize(){
            let projected=direction-normal*direction.dot(normal);
            if let Some(q)=projected.try_normalize(){
                if a.cross(q).dot(normal)>=-1e-12&&q.cross(b).dot(normal)>=-1e-12 {
                    d=d.min(arc(direction,q,radius));
                }
            }
        }
        d<=clearance
    })
}
fn model_fits(radius:f64,max:f64)->bool{radius.is_finite()&&max.is_finite()&&radius<=max}
fn support_lift(terrain:&ForestTerrain,placement:&VillageDetailPlacement)->Option<(f64,f64)> {
    let body=placement.body_pose();
    let b=placement.base_bounds;
    // Keep roots vertically upright on actual earth, not on visual snow.
    // Sample base corners, edges and center in actual curved terrain. The
    // negative authored footing depth is the measured allowable down-step;
    // reject rather than float a base or sink its visible body into deep ground.
    let floor=(b.min.y+0.018).min(-0.02);
    let mut lo=f64::INFINITY;let mut hi=f64::NEG_INFINITY;
    for i in 0..=4 {for j in 0..=4 {
        let x=b.min.x+(b.max.x-b.min.x)*i as f64/4.;
        let z=b.min.z+(b.max.z-b.min.z)*j as f64/4.;
        let direction=(body.origin+body.x*x+body.z*z).try_normalize()?;
        let sample=terrain.sample(direction)?;
        let y=(sample.ground_position()-body.origin).dot(body.y);
        if sample.water!=WaterKind::Dry||sample.slope_radians().to_degrees()>11.||!y.is_finite(){return None;}
        lo=lo.min(y);hi=hi.max(y);
    }}
    // Same physical root for every base/frost part, constrained by measured
    // embedded footing. Lift only enough to avoid clipping upper earth; no
    // generated foundation or arbitrary terrain flattening is permitted.
    let lift=(hi-0.09).max(0.);
    (lift<=0.18_f64.min(-b.min.y*0.45)&&lo-lift>=floor&&hi-lift<=0.12).then_some((lift,hi-lo))
}
fn make_placement(seed:u64,village:VillageId,a:&VillageDecorAnchor)->Option<VillageDetailPlacement>{
    let model=specification(a.slot,a.kind)?;
    let id=PlacementId{seed,village,slot:DETAIL_SLOT_START.checked_add(a.slot)?};
    let mut parts=vec![DetailPart{id,model,offset:DVec3::ZERO}];
    let mut base=model.base;let mut clearance=model.with_frost;
    if a.slot==8 {
        let offset=DVec3::X;
        parts.push(DetailPart{id:PlacementId{slot:END_POST_SLOT,..id},model:POST,offset});
        base=base.union(POST.base.translated(offset));
        clearance=clearance.union(POST.with_frost.translated(offset));
    }
    Some(VillageDetailPlacement{id,kind:a.kind,direction:a.direction,ground_position:a.ground_position,
        foundation_lift_m:0.,foundation_relief_m:0.,front_heading:a.heading,parts,base_bounds:base,clearance_bounds:clearance})
}

/// The sole opt-in entry. An existing V1 profile has no VillageLayoutV2 to
/// pass. Caller must pin the V2 recipe in the world/profile before admission;
/// this helper does not change saves, story, collision or spawn a second scene.
pub(crate) fn plan_village_details(layout:&ForestLayout,terrain:&ForestTerrain,v2:&VillageLayoutV2)
    ->Result<VillageDetailPlan,String>{
    let village=v2.buildings.village;
    let seed=v2.buildings.seed;
    if !layout.matches_terrain(terrain)||seed!=layout.seed()||v2.decor_anchors.len()>MAX_DETAILS {
        return Err("foreign or oversized village detail profile".into());
    }
    let v=layout.villages().iter().find(|v|v.id==village).ok_or("foreign detail village")?;
    let mut result=VillageDetailPlan{recipe:VILLAGE_DETAIL_RECIPE,seed,village,placements:Vec::new(),omitted:Vec::new()};
    let Some(plaza)=v2.plaza.as_ref()else{
        return if v2.decor_anchors.is_empty(){Ok(result)}else{Err("detail anchors without a confirmed plaza".into())};
    };
    let radius=layout.radius_m();
    if !unit(plaza.center_direction)||!plaza.radius_m.is_finite()||plaza.radius_m<=0.
        ||terrain.sample(plaza.center_direction).is_none_or(|s|s.water!=WaterKind::Dry||s.ground_position().distance(plaza.ground_position)>1e-7)
        ||layout.road_by_id(plaza.road).is_none(){return Err("foreign plaza support".into());}
    let building_ids:BTreeSet<_>=v2.buildings.buildings.iter().map(|b|b.id).collect();
    if building_ids.len()!=v2.buildings.buildings.len()||v2.buildings.buildings.iter().any(|b|
        b.id.seed!=seed||b.id.village!=village||b.id.slot>=DETAIL_SLOT_START||!unit(b.direction)
        ||!unit(b.front_heading)||b.front_heading.dot(b.direction).abs()>1e-8
        ||!b.footprint.min.is_finite()||!b.footprint.max.is_finite()||b.footprint.min.cmpgt(b.footprint.max).any()){
        return Err("invalid building ownership in detail plan".into());
    }
    let mut ordered:Vec<_>=v2.decor_anchors.iter().collect();ordered.sort_by_key(|a|a.slot);
    let mut seen=BTreeSet::new();
    for a in ordered {
        if !seen.insert(a.slot)||!unit(a.direction)||!unit(a.heading)||a.direction.dot(a.heading).abs()>1e-8
            ||!a.ground_position.is_finite(){return Err("invalid or duplicate detail anchor".into());}
        if a.slot==0&&(a.direction.distance(plaza.center_direction)>1e-8||a.ground_position.distance(plaza.ground_position)>1e-7){
            return Err("well anchor displaced from its confirmed plaza".into());
        }
        let mut placement=make_placement(seed,village,a).ok_or("unknown V2 detail role/slot")?;
        let r=placement.clearance_bounds.radius();
        let support=if model_fits(r,a.max_radius_m){support_lift(terrain,&placement)}else{None};
        let omit=if !model_fits(r,a.max_radius_m)
            ||(a.slot==0&&!model_fits(r,plaza.max_well_radius_m)) {Some(Omission::NoMeasuredSpace)}
        else if terrain.sample(a.direction).is_none_or(|s|s.water!=WaterKind::Dry||s.ground_position().distance(a.ground_position)>1e-7)
            ||support.is_none(){Some(Omission::TerrainSupport)}
        else if arc(v.direction,a.direction,radius)+r+PROP_SPACE>v.clearing_radius_m
            ||layout.road_near(a.direction,r+ROAD_SPACE).is_some()
            ||(a.slot!=0&&arc(plaza.center_direction,a.direction,radius)<plaza.radius_m+r+PROP_SPACE)
            ||near_route(a.direction,&plaza.road_approach,radius,r+ROAD_SPACE)
            ||v2.buildings.buildings.iter().any(|b| {
                // Project the candidate into the exact authored building
                // tangent chart and test conservative measured radius against
                // its existing local collision footprint, plus entry route.
                let w=a.direction.dot(b.direction);
                let back=-b.front_heading;
                let right=b.direction.cross(back);
                let collision=if w>0. {let p=DVec2::new(a.direction.dot(right),a.direction.dot(back))*radius/w;
                    p.distance(p.clamp(b.footprint.min,b.footprint.max))<=r+ROAD_SPACE}else{false};
                collision||near_route(a.direction,&b.entry_directions,radius,r+ROAD_SPACE)
            }) {Some(Omission::AccessClearance)}
        else if result.placements.iter().any(|p|arc(a.direction,p.direction,radius)<r+p.clearance_bounds.radius()+PROP_SPACE)
            {Some(Omission::DetailOverlap)}else{None};
        if let Some(reason)=omit {result.omitted.push((a.slot,reason));}
        else {let (lift,relief)=support.ok_or("missing verified detail footing")?;
            placement.foundation_lift_m=lift;placement.foundation_relief_m=relief;
            result.placements.push(placement);}
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_asset_pairs_and_measured_envelopes_remain_exact() {
        for (m,r) in [(WELL,2.),(BENCH,0.95),(SIGN,0.95),(PLANTER,1.10),(LANTERN,0.90),(WOODPILE,1.75),(MAILBOX,0.40)] {
            assert!(model_fits(m.with_frost.radius(),r));
            for (lod,n) in [(DecorLod::Lod0,0),(DecorLod::Lod1,1),(DecorLod::Lod2,2)] {
                assert_eq!(m.paths(lod),(format!("forest/claude/{}_lod{n}.glb",m.stem),format!("forest/claude/{}_frost_lod{n}.glb",m.stem)));
            }
        }
        assert!(!model_fits(WELL.with_frost.radius(),1.));
    }
    #[test]
    fn fence_endpoint_share_exact_body_pose_and_nonoverlapping_ids() {
        let a=VillageDecorAnchor{slot:8,kind:VillageDecorKind::Fence,direction:DVec3::Y,
            ground_position:DVec3::Y*2000.,heading:-DVec3::Z,max_radius_m:1.2};
        let p=make_placement(1,VillageId(2),&a).unwrap();
        assert_eq!(p.parts.len(),2);assert_eq!(p.parts[0].id.slot,136);assert_eq!(p.parts[1].id.slot,137);
        assert_eq!(p.parts[1].offset,DVec3::X);assert!(model_fits(p.clearance_bounds.radius(),a.max_radius_m));
        let body=p.body_pose();assert_eq!(body.x,DVec3::X);assert_eq!(body.y,DVec3::Y);assert_eq!(body.z,DVec3::Z);
    }
    #[test]
    fn selected_v2_plan_uses_actual_seeded_anchors_and_stable_unique_ids() {
        let terrain=ForestTerrain::new(42,2000.).unwrap();
        let layout=ForestLayout::new(&terrain,crate::layout::ForestLayoutSettings::default()).unwrap();
        let mut tested=0usize;let mut accepted=0usize;
        for v in layout.villages().iter().take(8) {
            let Ok(v2)=crate::preview_world_placements::place_village_v2(&layout,&terrain,v.id)else{continue;};
            let a=plan_village_details(&layout,&terrain,&v2).unwrap();
            let b=plan_village_details(&layout,&terrain,&v2).unwrap();
            assert_eq!(a,b);
            assert_eq!(a.placements.len()+a.omitted.len(),v2.decor_anchors.len());
            let ids:BTreeSet<_>=a.placements.iter().flat_map(|p|p.parts.iter().map(|part|part.id)).collect();
            assert_eq!(ids.len(),a.placements.iter().map(|p|p.parts.len()).sum::<usize>());
            assert!(ids.iter().all(|id|id.slot>=DETAIL_SLOT_START&&id.seed==layout.seed()&&id.village==v.id));
            for p in &a.placements {
                assert!(terrain.ground_position(p.direction).unwrap().distance(p.ground_position)<=1e-7);
                assert!(p.foundation_lift_m>=0.&&p.foundation_lift_m<=0.18);
                assert!(p.foundation_relief_m.is_finite()&&p.foundation_relief_m>=0.);
                assert!(layout.road_near(p.direction,p.clearance_bounds.radius()+ROAD_SPACE).is_none());
            }
            accepted+=a.placements.len();tested+=1;
        }
        assert!(tested>0);
        println!("V2 measured detail plans={tested} admitted props={accepted}; omissions remain explicit");
    }
    #[test]
    fn route_clearance_preserves_sample_interiors_not_only_endpoints(){
        let d=|x:f64| (DVec3::Y*2000.+DVec3::X*x).normalize();
        let path=[d(-3.),d(3.)];assert!(near_route(d(0.),&path,2000.,0.7));
        assert!(!near_route(d(20.),&path,2000.,0.7));
    }
}
