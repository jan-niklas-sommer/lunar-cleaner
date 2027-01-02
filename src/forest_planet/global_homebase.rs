//! Explicit opt-in globe showcase homebase; the approved authored local geometry
//! is reused, not replaced by a fictitious cabin or terrain modification.
use super::{BuildingFrame, DoorData, circle_rect as circle_rect64, door_blocks_closed, earth_local};
use crate::{
    layout::{ForestLayout, VillageId},
    preview_world_placements::place_village,
    terrain::{ForestTerrain, WaterKind},
};
use bevy::math::{DVec2, DVec3};
use bevy::prelude::Vec2;
const BODY_RADIUS: f32 = 0.30;
fn circle_rect(p: Vec2, x0: f32, x1: f32, z0: f32, z1: f32, r: f32) -> bool {
    circle_rect64(
        p.as_dvec2(),
        x0 as f64,
        x1 as f64,
        z0 as f64,
        z1 as f64,
        r as f64,
    )
}
#[path = "preview_homebase.rs"]
mod authored;
pub const HOMEBASE_MODEL_PATH: &str = "forest/claude/infrastructure/base/models/homebase_lod0.glb";
/// Same exact original open/closed hinge data as the foot controller and GLB
/// selector. Index 0/1: front pair, index 2: bedroom. No duplicate geometry.
pub(super) fn native_base_door_sources()->&'static [DoorData]{authored::DOORS}
#[derive(Clone, Debug, PartialEq)]
pub struct GlobalHomebase {
    pub frame: BuildingFrame,
    pub village: VillageId,
    pub seed: u64,
    profile: (u64, crate::terrain::ForestTerrainSettings),
}
impl GlobalHomebase {
    pub(super) fn matches(&self, t: &ForestTerrain) -> bool {
        self.seed == t.seed() && self.profile == (t.radius_m().to_bits(), t.settings())
    }
    /// A fixed-body plot search, explicitly separate from the existing home village
    /// and station. Entire authored envelope (including toe and overhang) is checked.
    pub fn place(layout: &ForestLayout, t: &ForestTerrain, start: DVec3) -> Result<Self, String> {
        Self::place_where(layout,t,start,None,false,|_|true,|_|true)
    }
    // Existing Complete showcase uses the original exact search, score and
    // tie order. The new normal profile supplies its additional real yard
    // witness before a candidate can become the selected immutable plot.
    fn place_where(layout:&ForestLayout,t:&ForestTerrain,start:DVec3,
        max_witnesses:Option<usize>,expanded:bool,mut precheck:impl FnMut(BuildingFrame)->bool,
        mut accept:impl FnMut(&Self)->bool)->Result<Self,String>{
        if !layout.matches_terrain(t)
            || !start.is_finite()
            || (start.length_squared() - 1.).abs() > 1e-8
        {
            return Err("invalid showcase profile/spawn".into());
        }
        let home = layout
            .villages()
            .iter()
            .find(|v| v.is_homebase)
            .ok_or("missing home village")?;
        let village = place_village(layout, t, home.id)?;
// CURATED_V2_HOMEBASE_BEGIN
        let village=if expanded&&is_curated_homebase_world(t){curated_all_villages(layout,t,home.id,village)?}else{village};
// CURATED_V2_HOMEBASE_END
        let r = t.radius_m();
        let axis = home.access_heading;
        let cross = home.direction.cross(axis).normalize();
        let dir_at = |d: f64, a: f64| {
            (home.direction * r + (axis * a.cos() + cross * a.sin()) * d).normalize()
        };
        let mut best: Option<(f64, Self)> = None;
        let mut witnessed=0usize;
        // Preserve the exact historic 32 directions, restricted headings and
        // tie order for every existing successful selection. Only a previously
        // unavailable normal plot may use the wider bounded witness search.
        let azimuths=if expanded{64}else{32};
        let max_distance=if expanded{148}else{100}; // 148 + 17 + 42 < SOURCE_RADIUS_M
// CURATED_V2_HOMEBASE_BEGIN
        // The global V2 selector uses the same exact broad model witness
        // below, but ranks real roadside centres planet-wide. This is a
        // bounded candidate-index loop, not an enlarged local source cap.
        let global_guide=if expanded&&is_curated_homebase_world(t){
            Some(curated_global_road_guides(layout,t,home.direction)?)
        }else{None};
        let max_distance=if global_guide.is_some(){348}else{max_distance};
// CURATED_V2_HOMEBASE_END
        let mut angles=vec![0.,0.4,-0.4,0.8,-0.8,1.2,-1.2];
        if expanded {
            for n in 1..=15 {
                if n%2==0&&n<=6{continue;}
                angles.extend([f64::from(n)*0.2,-f64::from(n)*0.2]);
            }
            angles.push(std::f64::consts::PI);
// CURATED_V2_HOMEBASE_BEGIN
            if global_guide.is_some(){angles=vec![0.,0.10,-0.10,0.20,-0.20,0.35,-0.35];}
// CURATED_V2_HOMEBASE_END
        }
        'search: for d in (24..=max_distance).step_by(4).map(f64::from) {
            for i in 0..azimuths {
                let a = i as f64 * std::f64::consts::TAU / f64::from(azimuths);
                let up = dir_at(d, a);
// CURATED_V2_HOMEBASE_BEGIN
                let (d,up,guided_front)=if let Some(guides)=global_guide.as_ref(){
                    let index=((d as usize-24)/4)*64+i as usize;
                    let Some(guide)=guides.get(index)else{break 'search;};
                    (guide.distance_m,guide.up,Some(guide.front))
                }else{(d,up,None)};
// CURATED_V2_HOMEBASE_END
                let Some(sample) = t.sample(up) else { continue };
                if sample.water != WaterKind::Dry {
                    continue;
                }
                // Front faces the existing settlement, with alternate headings to follow slope.
                let toward = (home.direction - up * home.direction.dot(up)).normalize();
// CURATED_V2_HOMEBASE_BEGIN
                let toward=guided_front.unwrap_or(toward);
// CURATED_V2_HOMEBASE_END
                for &angle in &angles {
                    let back = -(toward * angle.cos() + up.cross(toward) * angle.sin());
                    let right = up.cross(back).normalize();
                    let mut frame = BuildingFrame {
                        origin: sample.ground_position(),
                        right,
                        up,
                        back,
                    };
                    let Some(toe) = earth_local(t, frame, 0., -17.) else {
                        continue;
                    };
                    frame.origin += up * (toe + 0.10);
                    if !precheck(frame){continue;}
// CURATED_V2_HOMEBASE_BEGIN
                    let candidate_village=is_curated_homebase_world(t).then(||curated_nearby_buildings(&village,frame,r,7.8_f64.hypot(17.6),0.));
                    let village=candidate_village.as_ref().unwrap_or(&village);
// CURATED_V2_HOMEBASE_END
                    // Broad rejects every existing cabin/entry corridor and station. Conservative circle around existing building plus body clearance.
                    let mut valid = true;
                    let mut min_y = f64::INFINITY;
                    let mut max_y = f64::NEG_INFINITY;
                    'grid: for x in [-7.8f64, -6., -4., -2., 0., 2., 4., 6., 7.8] {
                        for z in [
                            -17.6, -16., -14., -12., -10., -8., -6., -4., -2., 0., 2., 4., 6., 8.8,
                        ] {
                            if z < -8.8 && x.abs() > 2.6 {
                                continue;
                            }
                            let q = frame.to_body(DVec3::new(x, 0., z)).normalize();
                            if q.distance(start) * r < 4.
                                || layout.road_near(q, 1.25).is_some()
                                || village.buildings.iter().any(|b| {
                                    let extent =
                                        b.footprint.min.abs().max(b.footprint.max.abs()).length();
                                    q.distance(b.direction) * r < extent + 2.
                                        || b.entry_directions
                                            .iter()
                                            .any(|p| q.distance(*p) * r < 2.)
                                })
                                || t.sample(q).is_none_or(|s| s.water != WaterKind::Dry)
                            {
                                valid = false;
                                break 'grid;
                            }
                            let Some(y) = earth_local(t, frame, x, z) else {
                                valid = false;
                                break 'grid;
                            };
                            if z >= -8.8 {
                                min_y = min_y.min(y);
                                max_y = max_y.max(y);
                            }
                            if let Some(s) = authored::support(Vec2::new(x as f32, z as f32)) {
                                if y > s as f64 + 0.06 {
                                    valid = false;
                                    break 'grid;
                                }
                            }
                        }
                    }
                    if !valid || max_y - min_y > 2.2 || min_y < -1.5 || max_y > 1.5 {
                        continue;
                    }
                    // Toe and adjoining earth must meet without a hidden step.
                    if [-1.6, 0., 1.6].into_iter().any(|x| {
                        earth_local(t, frame, x, -17.).is_none_or(|y| (y + 0.10).abs() > 0.16)
                    }) {
                        continue;
                    }
                    let score = d + (max_y - min_y) * 5.;
                    let item = Self {
                        frame,
                        village: home.id,
                        seed: t.seed(),
                        profile: (r.to_bits(), t.settings()),
                    };
                    if best.as_ref().is_none_or(|(s, _)| score < *s) {
                        if max_witnesses.is_some_and(|limit|witnessed>=limit){break 'search;}
                        witnessed+=1;
                        if accept(&item){best=Some((score,item));}
                    }
                }
            }
// CURATED_V2_HOMEBASE_BEGIN
            // Deterministic bounded nearest ranked batch; actual score
            // remains the original distance + witnessed base relief.
            if global_guide.is_some()&&best.is_some(){break;}
// CURATED_V2_HOMEBASE_END
            if best.is_some() && d > best.as_ref().unwrap().0 {
                break;
            }
        }
        best.map(|(_, h)| h)
            .ok_or("no verified dry Homebase showcase plot; preserve existing village".into())
    }
    pub fn support_radius(&self, dir: DVec3) -> Option<f64> {
        let f = self.frame;
        let denom = dir.dot(f.up) - 0.29 * dir.dot(f.back);
        let ramp = (f.origin.dot(f.up) + 4.83 - 0.29 * f.origin.dot(f.back)) / denom;
        let mut result = None;
        if ramp.is_finite() && ramp > 0. && denom > 0. {
            let p = f.to_local(dir * ramp);
            if p.z >= -17. && p.z < -7. && p.x.abs() <= 1.995 {
                result = Some(ramp);
            }
        }
        if let Some((rad, p)) = f.ray_plane(dir, 2.8) {
            if p.y >= -7. && p.y <= 7.12 && p.x.abs() <= 6.12 {
                result = Some(result.map_or(rad, |old: f64| old.max(rad)));
            }
        }
        result
    }
    pub fn blocked(&self, foot: DVec3) -> bool {self.blocked_with_doors(foot,false,false)}
    /// Three explicitly authored dynamic leaves; the paired front door is
    /// one group, the bedroom another. Side doors without landing stay shut.
    pub(super) fn native_door_leaves(&self,bedroom:bool)->&'static [DoorData]{
        if bedroom{&authored::DOORS[2..]}else{&authored::DOORS[..2]}
    }
    pub(super) fn blocked_with_doors(&self,foot:DVec3,front_closed:bool,bedroom_closed:bool)->bool{
        let p = self.frame.to_local(foot);
        if p.x.abs() > 8. || p.z < -18. || p.z > 9. {
            return false;
        }
        let at = Vec2::new(p.x as f32, p.z as f32);
        let support = authored::support(at).map(f64::from);
        // Preserve actual local walking envelope at the authored ramp and deck;
        // not an infinitely tall wall. Under-deck foundation stays solid.
        let walking = support.is_some_and(|s| p.y >= s - 0.25 && p.y < s + 2.45);
        let foundation = p.y < 2.8
            && p.y + 1.74 > -0.32
            && p.z >= -7.0
            && p.z <= 7.12
            && p.x.abs() <= 6.12
            && !walking;
        foundation
            || (walking && authored::blocked(at))
            || (p.y < 2.8 && support.is_none() && authored::blocked(at))
            || authored::DOORS.iter().enumerate().any(|(i,d)|
                door_blocks_closed(d,DVec2::new(p.x,p.z),p.y,if i<2{front_closed}else{bedroom_closed}))
    }
    pub fn contains_visual_envelope(&self, body: DVec3) -> bool {
        let p = self.frame.to_local(body);
        p.x.abs() <= 8. && p.z >= -18. && p.z <= 9.
    }
    /// Spatial locality for the newly selected normal original base only.
    /// The original verified art lies between -0.36 and 13.55 m vertically;
    /// this conservative -3..16 m local interval also includes the existing
    /// standing envelope below/above it. A distant/antipodal body may share
    /// local XZ coordinates but never this actual physical volume. This is
    /// not a new collider or proof of shelter.
    pub(super) fn contains_normal_body_envelope(&self,body:DVec3)->bool{
        let p=self.frame.to_local(body);
        p.is_finite()&&p.x.abs()<=8.&&(-18. ..=9.).contains(&p.z)&&(-3. ..=16.).contains(&p.y)
    }
    /// Genuine selected authored room candidate, not the broad visual
    /// envelope, porch, ramp, cellar, gallery or an invented sealed room.
    /// Sources: preview_homebase wall plates/deck and original base/build.py:
    /// main deck H=2.8, inner side/front/back walls 5.64/-5.12/6.64,
    /// main wall top about 5.4; original roof midpoint 10.35 - .8*abs(x).
    /// Opening the authored front doors is not changed by the weather read.
    pub(super) fn original_weather_roof_band(&self,eye:DVec3)->Option<(f64,f64)>{
        if !self.contains_normal_body_envelope(eye){return None;}
        let p=self.frame.to_local(eye);const INSET:f64=0.65;
        if p.x.abs()>=5.64-INSET||p.z<=-5.12+INSET||p.z>=6.64-INSET
            ||p.y<=f64::from(authored::DECK)+0.15||p.y>=5.30{return None;}
        // Bound the *actual* roof triangle search to its authored slope,
        // tolerating the original planks/shingles, not furniture or gallery.
        let roof=10.35-0.8*p.x.abs();
        if !(roof.is_finite()&&roof-0.30>p.y+0.20){return None;}
        Some((roof-0.30,roof+0.65))
    }
}


// Normal selected original Homebase. This is a separate immutable recipe;
// it does NOT make the historical Complete preview a normal session owner.
use crate::layout::{ForestLayoutSettings,NodeId,RoadId,VegetationAnchor,VegetationKind,VegetationId};
use std::collections::{BTreeMap,BTreeSet};
pub const NORMAL_HOMEBASE_RECIPE_VERSION:u32=1;
// New fallback only. Every successful legacy including pre-reserved plan
// remains selected using its original ordering/bytes.
const NORMAL_HOMEBASE_STABLE_ACCESS_VERSION:u32=2;
const NORMAL_HOMEBASE_CURVED_YARD_VERSION:u32=3;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum NormalPlotRecipe{Original,StableAccess,CurvedRescue}
impl NormalPlotRecipe{
    fn version(self)->u32{match self{Self::Original=>NORMAL_HOMEBASE_RECIPE_VERSION,
        Self::StableAccess=>NORMAL_HOMEBASE_STABLE_ACCESS_VERSION,Self::CurvedRescue=>NORMAL_HOMEBASE_CURVED_YARD_VERSION}}
    fn stable_lateral(self)->bool{self!=Self::Original}
    fn curved_grade(self)->bool{self==Self::CurvedRescue}
}

pub const NORMAL_HOMEBASE_MODEL_GIT_BLOB:&str="ffe2d4ccc6abdabba40f17c950f806d8f0de552b";
pub const NORMAL_HOMEBASE_MODEL_FNV64:u64=0x2922723052f997f7;
pub const NORMAL_HOMEBASE_MODEL_BYTES:u64=13_021_196;
const SOURCE_RADIUS_M:f64=220.; // local home plot, not full planet streaming
const MAX_LOCAL_CELLS:usize=512;
const MAX_LOCAL_ANCHORS:usize=32_768;
const MAX_NORMAL_WITNESSES:usize=128;
const BASE_SOLID:PlotRect=PlotRect{x0:-6.46,x1:6.46,z0:-7.70,z1:7.46};
const BASE_RESERVE:PlotRect=PlotRect{x0:-7.8,x1:7.8,z0:-8.8,z1:8.8};
const BASE_RAMP:PlotRect=PlotRect{x0:-2.6,x1:2.6,z0:-17.6,z1:-8.8};
#[derive(Clone,Copy,Debug,PartialEq)]
struct PlotRect{x0:f64,x1:f64,z0:f64,z1:f64}
impl PlotRect{
    fn covers(self,p:DVec3,pad:f64)->bool{p.x>=self.x0-pad&&p.x<=self.x1+pad&&p.z>=self.z0-pad&&p.z<=self.z1+pad}
    fn samples(self,step:f64,mut check:impl FnMut(f64,f64)->bool)->bool{
        let nx=((self.x1-self.x0)/step).ceil() as usize;let nz=((self.z1-self.z0)/step).ceil() as usize;
        if nx==0||nz==0||nx>100||nz>100{return false;}
        for i in 0..=nx{for j in 0..=nz{
            if !check(self.x0+(self.x1-self.x0)*i as f64/nx as f64,self.z0+(self.z1-self.z0)*j as f64/nz as f64){return false;}
        }}true
    }
}
/// Exact sided reference envelopes measured from E129/E130 original
/// authoring TOML. These are dry yard reservations, NOT solid colliders,
/// nominal post certs, paid stage readiness or placement of a second root.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum NormalWorkshopSide{Left,Right}
impl NormalWorkshopSide{
    pub fn asset_path(self)->&'static str{match self{
        Self::Left=>"forest/claude/infrastructure/workshop/workshop_left_lod0.glb",
        Self::Right=>"forest/claude/infrastructure/workshop/workshop_right_lod0.glb"}}
    fn reserve(self)->PlotRect{match self{
        Self::Left=>PlotRect{x0:-26.25,x1:-5.5,z0:-7.,z1:23.301},
        Self::Right=>PlotRect{x0:5.5,x1:26.25,z0:-7.,z1:23.301}}}
    fn marker_x(self)->f64{match self{Self::Left=>-16.475,Self::Right=>16.475}}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum NormalHangarSide{Left,Right}
impl NormalHangarSide{
    pub fn asset_path(self)->&'static str{match self{
        Self::Left=>"forest/claude/infrastructure/hangar/hangar_left.glb",
        Self::Right=>"forest/claude/infrastructure/hangar/hangar_right.glb"}}
    fn reserve(self)->PlotRect{match self{
        Self::Left=>PlotRect{x0:-35.318,x1:-6.7,z0:-11.094,z1:19.336},
        Self::Right=>PlotRect{x0:6.7,x1:35.318,z0:-11.094,z1:19.336}}}
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct NormalStationYard{
    workshop:NormalWorkshopSide,hangar:NormalHangarSide,
    workshop_ground_y:[f64;2],hangar_ground_y:[f64;2],
    workshop_grade_y:[f64;2],hangar_grade_y:[f64;2],
}
impl NormalStationYard{
    pub fn workshop(&self)->NormalWorkshopSide{self.workshop}
    pub fn hangar(&self)->NormalHangarSide{self.hangar}
    pub fn sampled_ground_ranges(&self)->([f64;2],[f64;2]){(self.workshop_ground_y,self.hangar_ground_y)}
    /// Site grading removes only the nominal spherical datum in the rescue
    /// recipe, not actual height from a footing or aircraft clearance.
    pub fn sampled_grade_ranges(&self)->([f64;2],[f64;2]){(self.workshop_grade_y,self.hangar_grade_y)}
    /// Real reserved corridor must not be used by unrelated paid buildings.
    /// A later stage still validates the original mesh, exact post contacts,
    /// loaded frost/clearance and the actual current occupancy before debit.
    pub fn blocks_unrelated(&self,local:DVec3,radius_m:f64)->bool{
        if !local.is_finite()||!radius_m.is_finite()||radius_m<0.{return true;}
        local.length()<=200.+radius_m&&(self.workshop.reserve().covers(local,radius_m)||self.hangar.reserve().covers(local,radius_m))
    }
}
#[derive(Clone,Debug,PartialEq)]
pub struct NormalHomebasePlan{
    base:GlobalHomebase,layout:ForestLayoutSettings,start:DVec3,
    yard:NormalStationYard,road:RoadId,access:Vec<DVec3>,
    reserved_vegetation:BTreeSet<VegetationId>,
    construction_probe_only:bool,recipe:NormalPlotRecipe,
}
impl NormalHomebasePlan{
    /// One deterministic immutable placement. No clearing of trees, change
    /// to terrain/frost, artificial support or automatic station purchase.
    /// If neither exact side-wing reservation fits this seed, selection is
    /// unavailable rather than a floating model or a different world.
    pub fn place(layout:&ForestLayout,t:&ForestTerrain,start:DVec3)->Result<Self,String>{
// CURATED_V2_HOMEBASE_BEGIN
        if is_curated_homebase_world(t){
            let _scope=CuratedPlanningScope::enter(layout,t)?;
            let mut plan=Self::place_inner(layout,t,start,true,NormalPlotRecipe::StableAccess)?;
            verify_curated_existing_vegetation(layout,t,start,&plan)?;
            plan.construction_probe_only=false;return Ok(plan);
        }
// CURATED_V2_HOMEBASE_END
        Self::place_inner(layout,t,start,false,NormalPlotRecipe::Original)
            .or_else(|_|Self::place_inner(layout,t,start,false,NormalPlotRecipe::StableAccess))
            .or_else(|_|Self::place_inner(layout,t,start,false,NormalPlotRecipe::CurvedRescue))
    }
    /// Native construction before any shared layout/scene/authority exists.
    /// Existing valid raw plans preserve their exact previous selection. Only
    /// a failed raw plan may deterministically reserve the smallest authored
    /// build footprint and verified road access, not an entire artificial
    /// forest clearing. Real ground, water, grade, road and village checks
    /// remain identical in both passes.
    pub(crate) fn place_and_reserve(layout:&mut ForestLayout,t:&ForestTerrain,start:DVec3)->Result<Self,String>{
        if !layout.normal_homebase_exclusions().is_empty(){return Err("normal Homebase construction already published".into());}
// CURATED_V2_HOMEBASE_BEGIN
        // Fresh explicitly selected V2 uses the already verified global
        // StableAccess site recipe. Historical V1 still tries all exact
        // old raw/construction orders below. No automatic migration.
        if is_curated_homebase_world(t){
            let started=std::time::Instant::now();let _scope=CuratedPlanningScope::enter(layout,t)?;
            let result=Self::place_and_reserve_recipe(layout,t,start,NormalPlotRecipe::StableAccess);
            curated_homebase_timing("complete_construction",started,"actual plot + vegetation reservation");return result;
        }
// CURATED_V2_HOMEBASE_END
        // Preserve the order of historical successes, INCLUDING a version-1
        // raw failure followed by a valid version-1 construction reservation.
        // Do not let a new non-clearing candidate displace an old paid slot.
        match Self::place_and_reserve_recipe(layout,t,start,NormalPlotRecipe::Original){
            Ok(plan)=>Ok(plan),
            Err(original)=>{
                if !layout.normal_homebase_exclusions().is_empty(){return Err(original);}
                match Self::place_and_reserve_recipe(layout,t,start,NormalPlotRecipe::StableAccess){
                    Ok(plan)=>Ok(plan),
                    Err(stable)=>{
                        if !layout.normal_homebase_exclusions().is_empty(){return Err(stable);}
                        Self::place_and_reserve_recipe(layout,t,start,NormalPlotRecipe::CurvedRescue)
                            .map_err(|rescue|format!("original: {original}; stable access: {stable}; curved rescue: {rescue}"))
                    }
                }
            }
        }
    }
    fn place_and_reserve_recipe(layout:&mut ForestLayout,t:&ForestTerrain,start:DVec3,recipe:NormalPlotRecipe)->Result<Self,String>{
// CURATED_V2_HOMEBASE_BEGIN
        if !is_curated_homebase_world(t){
// CURATED_V2_HOMEBASE_END
        if let Ok(plan)=Self::place_inner(layout,t,start,false,recipe){return Ok(plan);}
// CURATED_V2_HOMEBASE_BEGIN
        }
// CURATED_V2_HOMEBASE_END
        let mut plan=Self::place_inner(layout,t,start,true,recipe)?;
        let home=layout.villages().iter().find(|v|v.is_homebase).ok_or("missing actual home anchor")?;
        let home_direction=home.direction;let home_id=home.id;
// CURATED_V2_HOMEBASE_BEGIN
        // Reserve only actual raw vegetation in the selected site's own
        // bounded local source cap, not around a distant generated home.
        let home_direction=if is_curated_homebase_world(t){plan.base.frame.up}else{home_direction};
// CURATED_V2_HOMEBASE_END
        let raw=local_vegetation(layout,t,home_direction)?;
        let plots=[BASE_RESERVE,BASE_RAMP,plan.yard.workshop.reserve(),plan.yard.hangar.reserve()];
        let f=plan.base.frame;
        // Match the exact authored rectangle margins and the exact three
        // terrain samples of every verified path step. No vegetation outside
        // the intended construction envelopes/corridor is suppressed.
        let existing=place_village(layout,t,home_id)?;
// CURATED_V2_HOMEBASE_BEGIN
        // V2 construction may remove only the already verified forest
        // witness. It must not gain access by intersecting the actual
        // published village square, any house, or a reserved detail pad.
        if let Some(reservations)=CuratedVillageReserve::read(layout,t,home_id,&existing)?{
            if !reservations.clear_rectangles(f,&plots)||!reservations.clear_access(f,&plan.access){
                return Err("normal Homebase V2 construction overlaps reserved village land".into());
            }
        }
        let existing=if is_curated_homebase_world(t){curated_all_villages(layout,t,home_id,existing)?}else{existing};
// CURATED_V2_HOMEBASE_END
        let from=f.to_body(DVec3::new(0.,-0.10,-17.)).try_normalize().ok_or("invalid planned entrance")?;
        let mut probes=Vec::new();
        let (road,access)=normal_access_for_road_probes(layout,t,f,&existing,&[],start,from,plan.road,recipe,Some(&mut probes))
            .ok_or("construction probe lost its verified road")?;
        if road!=plan.road||access!=plan.access{return Err("construction probe road changed".into());}
        let ids:BTreeSet<_>=raw.iter().filter(|v|!clear_of_vegetation(f,&plots,std::slice::from_ref(v))
            ||probes.iter().any(|p|p.distance(v.ground_position)<vegetation_margin(v)+0.25)).map(|v|v.id).collect();
// CURATED_V2_HOMEBASE_BEGIN
        // A genuine V2 site with no intersecting raw trees needs no
        // invented ID. Its exact full proof below still runs unchanged.
        if !is_curated_homebase_world(t)||!ids.is_empty(){
// CURATED_V2_HOMEBASE_END
        if ids.is_empty(){return Err("construction probe did not identify a real vegetation reservation".into());}
        layout.set_normal_homebase_exclusions(ids.clone())?;
// CURATED_V2_HOMEBASE_BEGIN
        }
// CURATED_V2_HOMEBASE_END
        let proof=(||->Result<(),String>{
            let final_rows=local_vegetation(layout,t,home_direction)?;
            // Every non-reserved raw source remains exactly present, no
            // extra or missing anchor, no broader hidden forest change.
            if !raw.iter().filter(|v|!ids.contains(&v.id)).eq(final_rows.iter())
                ||!clear_of_vegetation(f,&plots,&final_rows){return Err("normal Homebase reserved forest proof differs".into());}
            let existing=place_village(layout,t,home_id)?;
// CURATED_V2_HOMEBASE_BEGIN
            let existing=if is_curated_homebase_world(t){curated_all_villages(layout,t,home_id,existing)?}else{existing};
// CURATED_V2_HOMEBASE_END
            let from=f.to_body(DVec3::new(0.,-0.10,-17.)).try_normalize().ok_or("invalid planned entrance")?;
            let (road,access)=normal_access_for_road(layout,t,f,&existing,&final_rows,start,from,plan.road,recipe)
                .ok_or("normal Homebase actual reserved road proof failed")?;
            if road!=plan.road||access!=plan.access{return Err("normal Homebase actual reserved access differs".into());}
            Ok(())
        })();
        if let Err(e)=proof{layout.discard_unpublished_normal_homebase_exclusions();return Err(e);}
        plan.reserved_vegetation=ids;
        plan.construction_probe_only=false;
        Ok(plan)
    }
    /// A detached construction feasibility probe, before canonical plant
    /// generation is reserved. NOT a publishable normal Homebase plan.
    /// The caller must not install this probe in an actual authority.
    #[doc(hidden)]
    pub(crate) fn probe_unvegetated_plot(layout:&ForestLayout,t:&ForestTerrain,start:DVec3)->Result<Self,String>{
// CURATED_V2_HOMEBASE_BEGIN
        if is_curated_homebase_world(t){
            let _scope=CuratedPlanningScope::enter(layout,t)?;
            return Self::place_inner(layout,t,start,true,NormalPlotRecipe::StableAccess);
        }
// CURATED_V2_HOMEBASE_END
        Self::place_inner(layout,t,start,true,NormalPlotRecipe::Original)
            .or_else(|_|Self::place_inner(layout,t,start,true,NormalPlotRecipe::StableAccess))
            .or_else(|_|Self::place_inner(layout,t,start,true,NormalPlotRecipe::CurvedRescue))
    }
    fn place_inner(layout:&ForestLayout,t:&ForestTerrain,start:DVec3,planning_only:bool,recipe:NormalPlotRecipe)->Result<Self,String>{
        if !layout.matches_terrain(t)||!start.is_normalized(){return Err("invalid normal Homebase frozen layout/start".into());}
        let home=layout.villages().iter().find(|v|v.is_homebase).ok_or("missing actual home anchor")?;
        let existing=place_village(layout,t,home.id)?;
// CURATED_V2_HOMEBASE_BEGIN
        let curated_home=existing.clone();
        let existing=if is_curated_homebase_world(t){curated_all_villages(layout,t,home.id,existing)?}else{existing};
// CURATED_V2_HOMEBASE_END
        let vegetation=if planning_only{Vec::new()}else{local_vegetation(layout,t,home.direction)?};
// CURATED_V2_HOMEBASE_BEGIN
        let curated_village=CuratedVillageReserve::read(layout,t,home.id,&curated_home)?;
// CURATED_V2_HOMEBASE_END
        let authored_wings=recipe.curved_grade().then(StationYardReference::read).transpose()?;
// CURATED_V2_HOMEBASE_BEGIN
        // The small selected V2 sphere has materially different curvature.
        // Its fixed original wing-height proxy can reject a genuinely fit
        // adapted station. Use the same actual bounded physical Foundation
        // planner that native source admission later rechecks. Historical
        // V1 and already verified Medium/Large selection order are unchanged.
        let small_adaptive=if t.selected_planet_recipe().is_some_and(|r|r.version()==2&&r.size_id==0){
            Some(CuratedAdaptiveWings::read()?)
        }else{None};
// CURATED_V2_HOMEBASE_END

        // Bounded exact local road-cap prefilter ONCE, not a whole-planet
        // road scan for thousands of fine reservation samples per plot.
        let roads:Vec<_>=layout.roads().iter().filter(|road|{
            let center=(road.start+road.end).normalize();
            home.direction.angle_between(center)<= (SOURCE_RADIUS_M+road.half_width_m+2.)/t.radius_m()+road.length_m/(2.*t.radius_m())
        }).map(|road|road.id).collect();
        let mut selected=None;
        let mut counts=[0usize;5]; // witness / vegetation / ground / access / wings
        let expanded=std::cell::Cell::new(false);
        let mut accept=|candidate:&GlobalHomebase|{
            counts[0]+=1;
            let f=candidate.frame;
// CURATED_V2_HOMEBASE_BEGIN
            // All exact road checks downstream see the candidate's own
            // real local connected RoadIds. A far home anchor cannot hide
            // an actual nearby road from any plot/wing/access rejection.
            let candidate_roads=if is_curated_homebase_world(t){Some(curated_local_roads(layout,t,f.up))}else{None};
            let roads=candidate_roads.as_ref().unwrap_or(&roads);
            // Wings reach at most ~42.3m chart horizontal. The toe access
            // plus its exact 42m length/0.60m lateral probes are even more
            // conservative here; no local road/building/entry is omitted.
            let candidate_existing=is_curated_homebase_world(t).then(||curated_nearby_buildings(&existing,f,t.radius_m(),35.318_f64.hypot(23.301),42.60));
            let existing=candidate_existing.as_ref().unwrap_or(&existing);
// CURATED_V2_HOMEBASE_END
            if !clear_of_vegetation(f,&[BASE_RESERVE,BASE_RAMP],&vegetation){counts[1]+=1;return false;}
// CURATED_V2_HOMEBASE_BEGIN
            if curated_village.as_ref().is_some_and(|v|!v.clear_rectangles(f,&[BASE_RESERVE,BASE_RAMP])){
                counts[2]+=1;return false;
            }
// CURATED_V2_HOMEBASE_END
            let clear_point=|x:f64,z:f64,pad:f64|->Option<DVec3>{
                let q=f.to_body(DVec3::new(x,0.,z)).try_normalize()?;
                if q.distance(start)*t.radius_m()<4.+pad||roads.iter().any(|&id|layout.road_proximity(id,q)
                    .is_none_or(|road|road.centerline_distance_m<=road.half_width_m+pad))
                    ||existing.buildings.iter().any(|b|{
                        let extent=b.footprint.min.abs().max(b.footprint.max.abs()).length();
                        q.distance(b.direction)*t.radius_m()<extent+pad+1.
                        ||b.entry_directions.iter().any(|p|q.distance(*p)*t.radius_m()<pad+1.)
                    }){return None;}
                let sample=t.sample(q)?;if sample.water!=WaterKind::Dry{return None;}
                Some(sample.ground_position())
            };
            // Actual stone basement is solid (the cellar door is a relief).
            // The original bottom is -0.32m; do not allow it to float above
            // the real earth or allow earth to hide the walking deck.
            if !BASE_SOLID.samples(0.9,|x,z|clear_point(x,z,0.6).is_some_and(|p|{
                let y=f.to_local(p).y;y>=-0.38&&y<=2.48
            }))||!BASE_RESERVE.samples(1.0,|x,z|clear_point(x,z,0.6).is_some())
                ||!BASE_RAMP.samples(0.65,|x,z|clear_point(x,z,0.6).is_some_and(|p|{
                    let y=f.to_local(p).y;
                    if x.abs()<=1.72&&z>=-15.9{if y< -0.38{return false;}}
                    authored::support(Vec2::new(x as f32,z as f32)).is_none_or(|floor|y<=f64::from(floor)+0.06)
                }))||[-1.60,0.,1.60].into_iter().any(|x|earth_local(t,f,x,-17.).is_none_or(|y|(y+0.10).abs()>0.12)){
                counts[2]+=1;return false;
            }
            // Entire true dry access corridor to an existing verified road.
            // No new road, invented doorway or hidden terrain modification.
// CURATED_V2_HOMEBASE_BEGIN
            let (road,access)=if let Some(v)=curated_village.as_ref(){
                let Some(pair)=curated_normal_access(layout,t,f,&existing,&vegetation,start,
                    if expanded.get(){Some(&roads)}else{None},recipe,v)else{counts[3]+=1;return false;};
                pair
            }else{
// CURATED_V2_HOMEBASE_END
            let Some((road,access))=normal_access(layout,t,f,&existing,&vegetation,start,
                if expanded.get(){Some(&roads)}else{None},recipe)else{counts[3]+=1;return false;};
// CURATED_V2_HOMEBASE_BEGIN
                (road,access)
            };
// CURATED_V2_HOMEBASE_END
            let ground_range=|rect:PlotRect,max_grade:f64,min_y:f64,max_y:f64|->Option<([f64;2],[f64;2])>{
                let mut low=f64::INFINITY;let mut high=f64::NEG_INFINITY;
                let mut grade_low=f64::INFINITY;let mut grade_high=f64::NEG_INFINITY;
                if !rect.samples(1.5,|x,z|{
                    let Some(p)=clear_point(x,z,0.7)else{return false;};
                    let Some(sample)=t.sample(p.normalize())else{return false;};
                    let local=f.to_local(p);let y=local.y;
                    let grade=if recipe.curved_grade(){
                        let Some(value)=curvature_neutral_height(f,local)else{return false;};value
                    }else{y};
                    if sample.slope_radians().to_degrees()>max_grade||grade<min_y||grade>max_y{return false;}
                    low=low.min(y);high=high.max(y);grade_low=grade_low.min(grade);grade_high=grade_high.max(grade);true
                }){return None;}
                Some(([low,high],[grade_low,grade_high]))
            };
            // Only opposite *side* hangars are reserved in this normal
            // recipe. Old E81 rear lanes may intersect this solid log-house
            // basement; do not assume those old empty volumes are usable.
            for (workshop,hangar) in [(NormalWorkshopSide::Right,NormalHangarSide::Left),(NormalWorkshopSide::Left,NormalHangarSide::Right)]{
                let plots=[workshop.reserve(),hangar.reserve()];
                if !clear_of_vegetation(f,&plots,&vegetation)||access.iter().any(|p|plots.iter().any(|rect|rect.covers(f.to_local(*p),0.7))){continue;}
// CURATED_V2_HOMEBASE_BEGIN
                if curated_village.as_ref().is_some_and(|v|!v.clear_rectangles(f,&plots)){continue;}
// CURATED_V2_HOMEBASE_END
                // A curvature-neutral ground quality check cannot authorize
                // an actual unsupported fixed model. Rescue candidates must
                // additionally pass the current original footing/ramp/berth
                // marker terrain fit, without moving the base. Actual imported
                // deck, roof and all collider/sweep gates still apply.
                if let Some(reference)=authored_wings.as_ref(){
                    if !reference.fits(t,f,workshop,hangar){continue;}
                }
// CURATED_V2_HOMEBASE_BEGIN
                if let Some(adaptive)=small_adaptive.as_ref(){
                    // Full true dry/road/cabin/yard clearance and original
                    // 14/12-degree ground gates are still checked on every
                    // point. Fixed nominal wing-height/toe are only priors
                    // for the original unadapted model; actual adapted
                    // structural/ground/grade/lift/roof/approach geometry
                    // must prove its own bounded feasibility instead.
                    let Some((w,w_grade))=ground_range(plots[0],14.,f64::NEG_INFINITY,f64::INFINITY)else{continue;};
                    let Some((h,h_grade))=ground_range(plots[1],12.,f64::NEG_INFINITY,f64::INFINITY)else{continue;};
                    if adaptive.fits(t,f,workshop,hangar).is_err(){continue;}
                    selected=Some((NormalStationYard{workshop,hangar,workshop_ground_y:w,hangar_ground_y:h,
                        workshop_grade_y:w_grade,hangar_grade_y:h_grade},road,access));return true;
                }
// CURATED_V2_HOMEBASE_END
                let Some((w,w_grade))=ground_range(plots[0],14.,-0.90,0.90)else{continue;};
                let Some((h,h_grade))=ground_range(plots[1],12.,-0.70,0.70)else{continue;};
                if w_grade[1]-w_grade[0]>1.35||h_grade[1]-h_grade[0]>0.85{continue;}
                // Original unversioned/E81 selection retains the exact
                // previous nominal toe test; rescue tested every real marker.
                if !recipe.curved_grade()&&[-2.4,0.,2.4].into_iter().any(|x|earth_local(t,f,workshop.marker_x()+x,23.30026005981699)
                    .is_none_or(|y|(y+0.36802411515100175).abs()>0.35)){continue;}
                selected=Some((NormalStationYard{workshop,hangar,workshop_ground_y:w,hangar_ground_y:h,
                    workshop_grade_y:w_grade,hangar_grade_y:h_grade},road,access));
                return true;
            }counts[4]+=1;false
        };
        // First run exactly the original bounded order. Never move a
        // previously valid immutable Homebase/yard or change saved bytes.
// CURATED_V2_HOMEBASE_BEGIN
        let curated_first_started=is_curated_homebase_world(t).then(std::time::Instant::now);
// CURATED_V2_HOMEBASE_END
        let first=GlobalHomebase::place_where(layout,t,start,Some(MAX_NORMAL_WITNESSES),false,|_|true,&mut accept);
// CURATED_V2_HOMEBASE_BEGIN
        if let Some(started)=curated_first_started{curated_homebase_timing("local_exact_search",started,"original bounded witness pass");}
// CURATED_V2_HOMEBASE_END
        let result=match first{
            Ok(base)=>Ok(base),
            Err(_)=>{
                expanded.set(true);
                // Every skipped frame already fails a real vegetation
                // requirement, including BOTH possible opposite-wing pairs.
                // The longer search is still inside the actual 220 m cap,
                // and does not invent a clearing or cheap alternate mesh.
                let eligible=|f:BuildingFrame|clear_of_vegetation(f,&[BASE_RESERVE,BASE_RAMP],&vegetation)
                    &&[(NormalWorkshopSide::Right,NormalHangarSide::Left),(NormalWorkshopSide::Left,NormalHangarSide::Right)]
                    .into_iter().any(|(w,h)|clear_of_vegetation(f,&[w.reserve(),h.reserve()],&vegetation));
// CURATED_V2_HOMEBASE_BEGIN
                let curated_expanded_started=is_curated_homebase_world(t).then(std::time::Instant::now);
                let result=
// CURATED_V2_HOMEBASE_END
                GlobalHomebase::place_where(layout,t,start,None,true,eligible,&mut accept)
// CURATED_V2_HOMEBASE_BEGIN
                    ;if let Some(started)=curated_expanded_started{curated_homebase_timing("expanded_exact_search",started,"global rank + exact witnesses");}result
// CURATED_V2_HOMEBASE_END
            }
        };
        drop(accept);
        let base=result.map_err(|_|format!("no fully verified normal Homebase + dry coherent side-wing yard on frozen seed (witnesses={}, vegetation={}, ground={}, access={}, wings={})",counts[0],counts[1],counts[2],counts[3],counts[4]))?;
        let (yard,road,access)=selected.ok_or("actual Homebase selection lost its yard witness")?;
        Ok(Self{base,layout:layout.settings(),start,yard,road,access,reserved_vegetation:layout.normal_homebase_exclusions().clone(),construction_probe_only:planning_only,recipe})
    }
    pub fn base(&self)->&GlobalHomebase{&self.base}
    pub fn yard(&self)->&NormalStationYard{&self.yard}
    pub fn recipe_version(&self)->u32{self.recipe.version()}
    pub fn access_road(&self)->RoadId{self.road}
    pub fn access_ground(&self)->&[DVec3]{&self.access}
    pub(crate) fn reserved_vegetation(&self)->&BTreeSet<VegetationId>{&self.reserved_vegetation}
    /// Genuine selected plot + bare terrain access reservation for later
    /// unrelated paid placement. Do not treat these references as solids.
    pub fn blocks_unrelated(&self,point:DVec3,radius_m:f64)->bool{
        if !point.is_finite()||!radius_m.is_finite()||radius_m<0.{return true;}
        let local=self.base.frame.to_local(point);
        // Body-space projection alone could overlap at the antipode.
        if local.length()>200.+radius_m{return false;}
        BASE_RESERVE.covers(local,radius_m)||BASE_RAMP.covers(local,radius_m)||self.yard.blocks_unrelated(local,radius_m)
            ||self.access.iter().any(|p|point.distance(*p)<=radius_m+0.85)
    }
    pub fn matches_spawn(&self,t:&ForestTerrain,layout:&ForestLayout,start:DVec3)->bool{
        self.matches(t,layout)&&self.start==start
    }
    pub fn matches(&self,t:&ForestTerrain,layout:&ForestLayout)->bool{
        !self.construction_probe_only&&self.base.matches(t)&&layout.matches_terrain(t)&&self.layout==layout.settings()
            &&layout.villages().iter().any(|v|v.id==self.base.village&&v.is_homebase)
            &&layout.road_by_id(self.road).is_some()&&self.reserved_vegetation==*layout.normal_homebase_exclusions()
    }
    /// Exact immutable selection bytes for a future explicit extended
    /// profile. The outer world already freezes seed/layout/terrain; also
    /// bind the actual original model identity, chosen site and side/route.
    pub fn frozen_selection_bytes(&self)->Vec<u8>{
        let mut out=b"forest-normal-original-homebase".to_vec();
        out.extend_from_slice(&self.recipe.version().to_le_bytes());
        out.extend_from_slice(NORMAL_HOMEBASE_MODEL_GIT_BLOB.as_bytes());
        out.extend_from_slice(&NORMAL_HOMEBASE_MODEL_FNV64.to_le_bytes());
        out.extend_from_slice(&self.base.seed.to_le_bytes());out.extend_from_slice(&self.base.profile.0.to_le_bytes());
        out.extend_from_slice(&self.base.village.0.to_le_bytes());out.extend_from_slice(&self.road.0.to_le_bytes());
        out.push(match self.yard.workshop{NormalWorkshopSide::Left=>0,NormalWorkshopSide::Right=>1});
        out.push(match self.yard.hangar{NormalHangarSide::Left=>0,NormalHangarSide::Right=>1});
        for d in [self.base.frame.origin,self.base.frame.right,self.base.frame.up,self.base.frame.back,self.start]{
            for v in d.to_array(){out.extend_from_slice(&v.to_bits().to_le_bytes());}
        }
        for v in self.yard.workshop_ground_y.into_iter().chain(self.yard.hangar_ground_y){out.extend_from_slice(&v.to_bits().to_le_bytes());}
        if self.recipe.curved_grade(){
            for v in self.yard.workshop_grade_y.into_iter().chain(self.yard.hangar_grade_y){out.extend_from_slice(&v.to_bits().to_le_bytes());}
        }
        out.extend_from_slice(&(self.access.len() as u32).to_le_bytes());
        for d in &self.access{for v in d.to_array(){out.extend_from_slice(&v.to_bits().to_le_bytes());}}
        if !self.reserved_vegetation.is_empty(){
            out.extend_from_slice(b"normal-homebase-pre-reservation-v1\0");
            out.extend_from_slice(&(self.reserved_vegetation.len() as u32).to_le_bytes());
            for id in &self.reserved_vegetation{out.extend_from_slice(&id.0.to_le_bytes());}
        }
        out
    }
}
/// Signed local height relative to the concentric sphere through the base
/// datum. This is solely a broad grading metric: actual mesh support height
/// remains the measured base-frame y. Stable rationalized spherical sag.
fn curvature_neutral_height(frame:BuildingFrame,local:DVec3)->Option<f64>{
    let radial=frame.origin.dot(frame.up);
    let horiz2=local.x*local.x+local.z*local.z;
    let inside=radial*radial-horiz2;
    if !local.is_finite()||!radial.is_finite()||radial<=0.||inside<=0.{return None;}
    let y=local.y+horiz2/(radial+inside.sqrt());
    y.is_finite().then_some(y)
}
fn access_lateral(from:DVec3,end:DVec3)->Option<DVec3>{
    let a=from.try_normalize()?;let b=end.try_normalize()?;
    a.cross(b).try_normalize()
}

/// Reuse the repository's exact measured original wing authoring coordinates
/// for the V3 site feasibility fallback. These references are not colliders; actual GLB
/// import and strict native Station terrain-fit still own publication.
#[derive(serde::Deserialize)]
struct YardReferenceFile{schema_version:u32,model_assets:Vec<YardWingReference>}
#[derive(serde::Deserialize)]
struct YardWingReference{
    asset_path:String,marker_translations_xyz_m:BTreeMap<String,[f64;3]>,
    details:BTreeMap<String,f64>,
}
struct StationYardReference{rows:Vec<YardWingReference>}
impl StationYardReference{
    fn read()->Result<Self,String>{
        let file:YardReferenceFile=toml::from_str(include_str!("../../docs/abnahme/E129-E130-station-authoring.toml"))
            .map_err(|e|format!("original wing terrain reference: {e}"))?;
        if file.schema_version!=1||file.model_assets.len()!=6{return Err("foreign original wing reference".into());}
        Ok(Self{rows:file.model_assets})
    }
    fn original(&self,path:&str)->Option<&YardWingReference>{
        let name=path.rsplit('/').next()?.replace("_lod0.glb",".glb");
        let exact=format!("models/home_base/{name}");
        let mut rows=self.rows.iter().filter(|r|r.asset_path==exact);
        let row=rows.next()?;rows.next().is_none().then_some(row)
    }
    fn fits(&self,t:&ForestTerrain,f:BuildingFrame,workshop:NormalWorkshopSide,hangar:NormalHangarSide)->bool{
        self.original(workshop.asset_path()).is_some_and(|r|r.fits(t,f,true))
            &&self.original(hangar.asset_path()).is_some_and(|r|r.fits(t,f,false))
    }
}
impl YardWingReference{
    fn fits(&self,t:&ForestTerrain,f:BuildingFrame,workshop:bool)->bool{
        let ground=|x:f64,z:f64,expected:f64,tolerance:f64,max_slope:f64|{
            let Some(d)=f.to_body(DVec3::new(x,0.,z)).try_normalize()else{return false;};
            let Some(sample)=t.sample(d)else{return false;};
            // Same actual original marker test as native terrain_fit and an
            // additional true vertical-line witness, not a sag approximation.
            sample.water==WaterKind::Dry&&sample.slope_radians().to_degrees()<=max_slope
                &&(f.to_local(sample.ground_position()).y-expected).abs()<=tolerance
                &&earth_local(t,f,x,z).is_some_and(|y|(y-expected).abs()<=tolerance)
        };
        let mut posts=0usize;
        for (name,&[x,y,z]) in &self.marker_translations_xyz_m{
            if ![x,y,z].into_iter().all(f64::is_finite){return false;}
            if name.starts_with("Post_Foot_"){
                posts+=1;if !ground(x,z,y,0.06,14.){return false;}
            }else if !workshop&&(name.starts_with("Berth_")||name.starts_with("Exit_")){
                if !ground(x,z,y,0.12,12.){return false;}
            }
        }
        if posts!=(if workshop{4}else{8}){return false;}
        if workshop{
            let Some(&[x,y,z])=self.marker_translations_xyz_m.get("Ramp_Toe")else{return false;};
            let Some(&width)=self.details.get("lane_width_m")else{return false;};
            if !width.is_finite()||!(1. ..=12.).contains(&width){return false;}
            if [-width*0.42,0.,width*0.42].into_iter().any(|off|!ground(x+off,z,y,0.12,14.)){return false;}
        }
        true
    }
}
fn vegetation_margin(v:&VegetationAnchor)->f64{
    let margin=match v.kind{VegetationKind::Conifer|VegetationKind::Broadleaf|VegetationKind::Birch=>7.5,
        VegetationKind::Deadwood|VegetationKind::AridRock=>2.8,_=>1.5};margin*v.scale_hint
}
fn clear_of_vegetation(f:BuildingFrame,plots:&[PlotRect],vegetation:&[VegetationAnchor])->bool{
    vegetation.iter().all(|v|{let p=f.to_local(v.ground_position);
        p.length_squared()>200.*200.||!plots.iter().any(|rect|rect.covers(p,vegetation_margin(v)+0.15))})
}
/// Enumerate only actual coarse cells intersecting the bounded local search
/// cap. Exact published cube-face convention is checked against cell_for;
/// conservative angular padding covers face seams/corners, no guess from
/// camera-resident trees. Generate each candidate cell once, never per plot.
fn local_vegetation(layout:&ForestLayout,t:&ForestTerrain,home:DVec3)->Result<Vec<VegetationAnchor>,String>{
    let n=usize::from(layout.settings().graph_face_side);let r=t.radius_m();
    if n==0||!r.is_finite()||r<=0.{return Err("invalid local forest recipe".into());}
    let padded_angle=(SOURCE_RADIUS_M/r+2.0*std::f64::consts::SQRT_2/n as f64).min(std::f64::consts::PI);
    let min_dot=padded_angle.cos();
    let mut keys=BTreeSet::new();
    for face in 0..6{for j in 0..n{for i in 0..n{
        let u=2.*(i as f64+0.5)/n as f64-1.;let v=2.*(j as f64+0.5)/n as f64-1.;
        let dir=match face{0=>DVec3::new(1.,u,v),1=>DVec3::new(-1.,u,v),2=>DVec3::new(u,1.,v),
            3=>DVec3::new(u,-1.,v),4=>DVec3::new(u,v,1.),_=>DVec3::new(u,v,-1.)}.normalize();
        if dir.dot(home)<min_dot{continue;}
        let id=NodeId((face*n*n+j*n+i) as u32);
        if layout.cell_for(dir)!=Some(id){return Err("local Homebase forest cell convention changed".into());}
        keys.insert(id);if keys.len()>MAX_LOCAL_CELLS{return Err("bounded local Homebase forest witness exceeded".into());}
    }}}
    let mut rows=Vec::new();
    for id in keys{for v in layout.vegetation_for_cell(t,id){
        if !v.ground_position.is_finite()||!v.scale_hint.is_finite()||v.scale_hint<=0.{return Err("invalid authored forest anchor".into());}
        if v.direction.distance(home)*r<=SOURCE_RADIUS_M+vegetation_margin(&v){
            if rows.len()>=MAX_LOCAL_ANCHORS{return Err("bounded local Homebase forest anchors exceeded".into());}rows.push(v);
        }
    }}Ok(rows)
}
// CURATED_V2_HOMEBASE_BEGIN
fn is_curated_homebase_world(t:&ForestTerrain)->bool{
    t.selected_planet_recipe().is_some_and(|r|r.version()==2)
}
fn curated_homebase_workers()->usize{
    let cap=std::thread::available_parallelism().map_or(1,|n|n.get()).min(4);
    std::env::var("FOREST_HOMEBASE_WORKERS").ok().and_then(|v|v.parse::<usize>().ok()).unwrap_or(cap).clamp(1,cap)
}
fn curated_homebase_timing(stage:&str,started:std::time::Instant,detail:&str){
    if std::env::var_os("FOREST_HOMEBASE_TIMING").is_some_and(|v|v=="1"){
        eprintln!("CURATED_HOMEBASE_TIMING stage={stage} elapsed_ms={:.3} detail={detail}",started.elapsed().as_secs_f64()*1000.);
    }
}
/// One operation-local immutable snapshot. V2 placement never reads the
/// construction vegetation exclusion set: the only mutation before final
/// proof is to that exact set, not any road/village/terrain/placement input.
/// Both actual dispatch and actual V2 plan are measured and compared once
/// for each village, then reused verbatim until the synchronous operation
/// returns. The address match + scoped guard prevents cross-world reuse.
struct CuratedPlanningCache{
    layout_address:usize,terrain_address:usize,home:VillageId,
    home_buildings:crate::preview_world_placements::VillageBuildings,
    all_buildings:crate::preview_world_placements::VillageBuildings,
    reservations:CuratedVillageReserve,
    road_caps:Vec<(RoadId,DVec3,f64,f64)>,
}
thread_local!{static CURATED_PLANNING_CACHE:std::cell::RefCell<Option<CuratedPlanningCache>>=const{std::cell::RefCell::new(None)};}
struct CuratedPlanningScope{previous:Option<CuratedPlanningCache>}
impl Drop for CuratedPlanningScope{fn drop(&mut self){
    CURATED_PLANNING_CACHE.with(|slot|{slot.replace(self.previous.take());});
}}
impl CuratedPlanningScope{
    fn enter(layout:&ForestLayout,t:&ForestTerrain)->Result<Self,String>{
        let started=std::time::Instant::now();
        if !is_curated_homebase_world(t)||!layout.matches_terrain(t){return Err("invalid V2 Homebase planning snapshot".into());}
        let home=layout.villages().iter().find(|v|v.is_homebase).ok_or("missing V2 Homebase village")?.id;
        let mut home_buildings=None;let mut nonhome=Vec::new();let mut reservations=CuratedVillageReserve{disks:Vec::new(),paths:Vec::new()};
        let villages=layout.villages();let workers=curated_homebase_workers().min(villages.len().max(1));
        let read=|rows:&[crate::layout::VillageAnchor]|->Result<Vec<_>,String>{
            rows.iter().map(|anchor|{
                let plan=crate::preview_world_placements::place_village_v2(layout,t,anchor.id)?;
                let dispatch=place_village(layout,t,anchor.id)?;
                if plan.buildings!=dispatch{return Err("V2 Homebase village dispatch disagrees with actual curated recipe".into());}
                Ok((anchor.id,plan,dispatch))
            }).collect()
        };
        let plans=if workers==1{read(villages)?}else{
            // Village placement is an immutable deterministic source read.
            // Join contiguous chunks in original order, never completion
            // order; the exact original path/disk/house iteration remains.
            let step=villages.len().div_ceil(workers);
            let chunks=std::thread::scope(|scope|{
                let handles=villages.chunks(step).map(|rows|{let read=&read;scope.spawn(move||read(rows))}).collect::<Vec<_>>();
                handles.into_iter().map(|h|h.join().map_err(|_|"curated village snapshot worker panicked".to_owned())?).collect::<Result<Vec<_>,String>>()
            })?;
            chunks.into_iter().flatten().collect()
        };
        for (id,plan,dispatch) in plans{
            reservations.append_actual_plan(t,&plan)?;
            if id==home{home_buildings=Some(dispatch);}else{nonhome.extend(dispatch.buildings);}
        }
        let home_buildings=home_buildings.ok_or("actual V2 home placement missing")?;
        // Same as the original aggregate: home first, then all other
        // actual villages in layout order; no sort or new placement IDs.
        let mut all_buildings=home_buildings.clone();all_buildings.buildings.extend(nonhome);
        let road_caps=layout.roads().iter().map(|road|{
            let mid=(road.start+road.end).normalize();let limit=100.+road.length_m*0.5+road.half_width_m;
            (road.id,mid,limit,(limit/t.radius_m()).min(std::f64::consts::PI).cos())
        }).collect();
        let cache=CuratedPlanningCache{layout_address:layout as *const _ as usize,terrain_address:t as *const _ as usize,home,home_buildings,all_buildings,reservations,road_caps};
        let previous=CURATED_PLANNING_CACHE.with(|slot|slot.replace(Some(cache)));
        curated_homebase_timing("village_snapshot",started,"actual village/dispatch/reservation and road caps once");Ok(Self{previous})
    }
}
impl CuratedPlanningCache{
    fn matches(&self,layout:&ForestLayout,t:&ForestTerrain)->bool{
        self.layout_address==layout as *const _ as usize&&self.terrain_address==t as *const _ as usize
    }
}
fn curated_all_villages(layout:&ForestLayout,t:&ForestTerrain,home:VillageId,
    mut existing:crate::preview_world_placements::VillageBuildings)->Result<crate::preview_world_placements::VillageBuildings,String>{
    // Only the aggregate collision/clearance read is extended, never the
    // published per-village PlacementIds or the generated source records.
    let cached=CURATED_PLANNING_CACHE.with(|slot|slot.borrow().as_ref().filter(|s|s.matches(layout,t)).map(|s|{
        if s.home==home&&s.home_buildings==existing{Ok(s.all_buildings.clone())}
        else{Err("V2 cached village dispatch changed".into())}
    }));if let Some(result)=cached{return result;}
    for anchor in layout.villages().iter().filter(|v|v.id!=home){
        existing.buildings.extend(place_village(layout,t,anchor.id)?.buildings);
    }Ok(existing)
}
/// The original exact collision checks below still run on every retained
/// local building/entry. A conservative chord bound rejects only distant
/// records that cannot reach the actual sample directions (triangle
/// inequality; angle of radial projection <= horizontal/radial).
fn curated_nearby_buildings(source:&crate::preview_world_placements::VillageBuildings,f:BuildingFrame,
    r:f64,max_horizontal:f64,extra_route:f64)->crate::preview_world_placements::VillageBuildings{
    let radial=f.origin.dot(f.up);
    if !radial.is_finite()||radial<=0.||!f.up.is_normalized(){return source.clone();}
    let cap=r*max_horizontal/radial+extra_route+3.01;
    let buildings=source.buildings.iter().filter(|b|{
        let extent=b.footprint.min.abs().max(b.footprint.max.abs()).length();
        f.up.distance(b.direction)*r<=cap+extent||b.entry_directions.iter().any(|p|f.up.distance(*p)*r<=cap)
    }).cloned().collect();
    crate::preview_world_placements::VillageBuildings{seed:source.seed,village:source.village,buildings,homes:source.homes,outbuilding:source.outbuilding}
}
fn curated_local_roads(layout:&ForestLayout,t:&ForestTerrain,center:DVec3)->Vec<RoadId>{
    // Cheap dot prefilter with conservative roundoff margin; every surviving
    // entry still passes the original exact angular distance expression.
    // Same real RoadId order, no new broad false-positive authority.
    let cached=CURATED_PLANNING_CACHE.with(|slot|slot.borrow().as_ref().filter(|s|s.matches(layout,t)).map(|s|{
        s.road_caps.iter().filter(|(_,mid,limit,cut)|center.dot(*mid)>=*cut-1e-10
            &&center.angle_between(*mid)*t.radius_m()<=*limit).map(|(id,_,_,_)|*id).collect()
    }));if let Some(roads)=cached{return roads;}
    layout.roads().iter().filter(|road|{
        let mid=(road.start+road.end).normalize();
        center.angle_between(mid)*t.radius_m()<=100.+road.length_m*0.5+road.half_width_m
    }).map(|road|road.id).collect()
}
/// Real global roadside candidate rank, not a second placement authority.
/// The exact existing fixed base, ground, road, support and side-wing checks
/// still decide each candidate. Keep a bounded best-first heap rather than
/// retaining all ~118k Medium source centres or allocating any scene assets.
const CURATED_GLOBAL_GUIDE_CAP:usize=5_248;
#[derive(Clone,Copy,Debug)]
struct CuratedRoadGuide{distance_m:f64,up:DVec3,front:DVec3,cost:f64,ordinal:u64}
impl PartialEq for CuratedRoadGuide{fn eq(&self,other:&Self)->bool{self.cmp(other).is_eq()}}
impl Eq for CuratedRoadGuide{}
impl PartialOrd for CuratedRoadGuide{fn partial_cmp(&self,other:&Self)->Option<std::cmp::Ordering>{Some(self.cmp(other))}}
impl Ord for CuratedRoadGuide{fn cmp(&self,other:&Self)->std::cmp::Ordering{
    self.cost.total_cmp(&other.cost).then(self.distance_m.total_cmp(&other.distance_m))
        .then(self.up.x.total_cmp(&other.up.x)).then(self.up.y.total_cmp(&other.up.y)).then(self.up.z.total_cmp(&other.up.z))
        .then(self.ordinal.cmp(&other.ordinal))
}}
fn curated_global_road_guides(layout:&ForestLayout,t:&ForestTerrain,home:DVec3)->Result<Vec<CuratedRoadGuide>,String>{
    let started=std::time::Instant::now();let threads=curated_homebase_workers();
    let result=curated_global_rank(layout,t,home,threads,true);
    curated_homebase_timing("global_rank",started,&format!("roads={} workers={threads} exact best-first pruning",layout.roads().len()));result
}
fn curated_rank_insert(heap:&mut std::collections::BinaryHeap<CuratedRoadGuide>,guide:CuratedRoadGuide){
    if heap.len()<CURATED_GLOBAL_GUIDE_CAP{heap.push(guide);}
    else if heap.peek().is_some_and(|worst|guide<*worst){heap.pop();heap.push(guide);}
}
fn curated_global_rank(layout:&ForestLayout,t:&ForestTerrain,home:DVec3,threads:usize,prune:bool)->Result<Vec<CuratedRoadGuide>,String>{
    let roads=layout.roads();if roads.is_empty(){return Err("no actual curated global road candidates".into());}
    let workers=threads.clamp(1,4).min(roads.len());
    let step=roads.len().div_ceil(workers);
    let mut heap=std::collections::BinaryHeap::with_capacity(CURATED_GLOBAL_GUIDE_CAP);
    if workers==1{
        heap=curated_rank_roads(roads,0,t,home,prune);
    }else{
        // Each contiguous road partition retains exactly its own best K.
        // The global best K is contained in the union: any item omitted
        // within one partition already has K strictly preceding items.
        // Global deterministic ordinal is road index then original nested
        // sample index, so worker scheduling can never change tie order.
        let results=std::thread::scope(|scope|{
            let mut handles=Vec::new();for (i,chunk) in roads.chunks(step).enumerate(){
                handles.push(scope.spawn(move||curated_rank_roads(chunk,i*step,t,home,prune)));
            }
            handles.into_iter().map(|h|h.join().map_err(|_|"curated global ranking worker panicked".to_owned())).collect::<Result<Vec<_>,_>>()
        })?;
        for local in results{for guide in local{curated_rank_insert(&mut heap,guide);}}
    }
    if heap.is_empty(){return Err("no actual curated global road candidates".into());}
    Ok(heap.into_sorted_vec())
}
fn curated_rank_roads(roads:&[crate::layout::RoadSegment],first:usize,t:&ForestTerrain,home:DVec3,prune:bool)->std::collections::BinaryHeap<CuratedRoadGuide>{
    let r=t.radius_m();let mut heap=std::collections::BinaryHeap::<CuratedRoadGuide>::with_capacity(CURATED_GLOBAL_GUIDE_CAP);
    for (road_offset,road) in roads.iter().enumerate(){
        let Some(n)=road.start.cross(road.end).try_normalize()else{continue;};
        let count=(road.length_m/8.).ceil() as usize;if count==0||count>4096{continue;}
        // Every offset is evaluated in the historical d/sign order.
        for i in 0..=count{
            let q=road.start.lerp(road.end,i as f64/count as f64).normalize();
            for (j,d) in (22..=46).step_by(4).map(f64::from).enumerate(){for (k,sign) in [-1.,1.].into_iter().enumerate(){
                let a=d/r;let up=q*a.cos()+n*(a.sin()*sign);
                let distance_m=up.distance(home)*r;
                if !distance_m.is_finite(){continue;}
                let ordinal=(((first+road_offset) as u64)<<32)|((i*14+j*2+k) as u64);
                let ceiling=if prune&&heap.len()==CURATED_GLOBAL_GUIDE_CAP{heap.peek().unwrap().cost}else{f64::INFINITY};
                // Every cost component is nonnegative. At a full exact
                // zero-cost heap, a strictly farther center cannot enter even
                // if all of its unevaluated actual samples are perfect.
                if ceiling==0.&&heap.peek().is_some_and(|worst|distance_m>worst.distance_m){continue;}
                let Some(front)=(q-up*q.dot(up)).try_normalize()else{continue;};
                let Some(cost)=curated_rank_cost(t,up,front,ceiling)else{continue;};
                if !cost.is_finite(){continue;}
                curated_rank_insert(&mut heap,CuratedRoadGuide{distance_m,up,front,cost,ordinal});
            }}
        }
    }heap
}
fn curated_rank_cost(t:&ForestTerrain,up:DVec3,front:DVec3,ceiling:f64)->Option<f64>{
    let origin=t.ground_position(up)?;let right=up.cross(-front).normalize();let mut f=BuildingFrame{origin,right,up,back:-front};
    let toe=earth_local(t,f,0.,-17.)?;f.origin+=up*(toe+0.10);
    let height=|x,z|t.ground_position(f.to_body(DVec3::new(x,0.,z)).normalize()).map(|g|f.to_local(g).y).unwrap_or(100.);
    let mut base_cost=0.;for x in [-6.46,0.,6.46]{for z in [-7.70,0.,7.46]{
        let y=height(x,z);base_cost+=(-0.38-y).max(0.)+(y-2.48).max(0.);
        if base_cost>ceiling{return None;}
    }}
    // Same addition grouping and sample order as original complete rank.
    // All partial violations/later relief penalty are >=0: a strict >
    // rejection cannot discard a candidate whose exact final cost is
    // <= the current finite ceiling (equal costs always evaluated).
    let wing_cost=|rect:PlotRect,min:f64,max:f64,relief:f64,prior:f64,limit:f64|->Option<f64>{
        let mut lo=f64::INFINITY;let mut hi=f64::NEG_INFINITY;let mut cost=0.;
        for x in [rect.x0,(rect.x0+rect.x1)*0.5,rect.x1]{for z in [rect.z0,(rect.z0+rect.z1)*0.5,rect.z1]{
            let y=height(x,z);lo=lo.min(y);hi=hi.max(y);cost+=(min-y).max(0.)+(y-max).max(0.);
            if base_cost+(prior+cost)>limit{return None;}
        }}let cost=cost+(hi-lo-relief).max(0.);(base_cost+(prior+cost)<=limit).then_some(cost)
    };
    let mut best=f64::INFINITY;
    for (w,h) in [(NormalWorkshopSide::Right,NormalHangarSide::Left),(NormalWorkshopSide::Left,NormalHangarSide::Right)]{
        // Prune only against a complete existing pair or global ceiling.
        // Both candidate side arrangements remain eligible at equality.
        let limit=ceiling.min(base_cost+best);
        let Some(w)=wing_cost(w.reserve(),-0.90,0.90,1.35,0.,limit)else{continue;};
        let Some(h)=wing_cost(h.reserve(),-0.70,0.70,0.85,w,limit)else{continue;};
        best=best.min(w+h);
    }
    let cost=base_cost+best;(cost.is_finite()&&cost<=ceiling).then_some(cost)
}
/// V2-only planning eligibility from pinned original authoring geometry.
/// The exact native original GLB/neutral proof still owns publication.
#[derive(serde::Deserialize)]
struct CuratedAdaptiveFile{schema_version:u32,model_assets:Vec<CuratedAdaptiveModel>}
#[derive(serde::Deserialize)]
struct CuratedAdaptiveBounds{min_xyz_m:[f64;3],max_xyz_m:[f64;3]}
#[derive(serde::Deserialize)]
struct CuratedAdaptiveCollider{name:String,corners_xyz_m:[[f64;3];8],bounds:CuratedAdaptiveBounds,enclosed_volume_m3:f64,allowed_volume_error_m3:f64}
#[derive(serde::Deserialize)]
struct CuratedAdaptiveModel{asset_path:String,marker_translations_xyz_m:BTreeMap<String,[f64;3]>,measured_zones:BTreeMap<String,CuratedAdaptiveBounds>,colliders:Vec<CuratedAdaptiveCollider>,details:BTreeMap<String,f64>}
struct CuratedAdaptiveWing{solids:Vec<super::StationContactSolid>,reference:super::FoundationReference}
struct CuratedAdaptiveWings{rows:BTreeMap<String,CuratedAdaptiveWing>}
impl CuratedAdaptiveWings{
 fn read()->Result<Self,String>{
    let source:CuratedAdaptiveFile=toml::from_str(include_str!("../../docs/abnahme/E129-E130-station-authoring.toml")).map_err(|e|e.to_string())?;
    if source.schema_version!=1||source.model_assets.len()!=6{return Err("invalid original adaptive authoring source".into());}
    let mut rows=BTreeMap::new();for row in source.model_assets{
        let markers=row.marker_translations_xyz_m.into_iter().map(|(k,p)|(k,DVec3::from_array(p))).collect::<BTreeMap<_,_>>();
        let mut zones=BTreeMap::new();let mut lo=DVec3::splat(f64::INFINITY);let mut hi=DVec3::splat(f64::NEG_INFINITY);
        for (k,b) in row.measured_zones{let a=DVec3::from_array(b.min_xyz_m);let z=DVec3::from_array(b.max_xyz_m);if !a.is_finite()||!z.is_finite()||!a.cmplt(z).all(){return Err("invalid original adaptive zone".into());}if k!="Zone_Join"{lo=lo.min(a);hi=hi.max(z);}zones.insert(k,(a,z));}
        let mut solids=Vec::new();for c in row.colliders{
            let min=DVec3::from_array(c.bounds.min_xyz_m);let max=DVec3::from_array(c.bounds.max_xyz_m);let corners=c.corners_xyz_m.map(DVec3::from_array);
            if !min.is_finite()||!max.is_finite()||!min.cmplt(max).all()||corners.iter().any(|p|!p.is_finite()||p.cmplt(min-DVec3::splat(1e-8)).any()||p.cmpgt(max+DVec3::splat(1e-8)).any()){return Err("invalid original adaptive COL bounds".into());}
            let mut bottom=[f64::INFINITY;2];let mut top=[f64::NEG_INFINITY;2];for (i,z) in [min.z,max.z].into_iter().enumerate(){for x in [min.x,max.x]{let mut y=corners.iter().filter(|p|(p.x-x).abs()<1e-7&&(p.z-z).abs()<1e-7).map(|p|p.y).collect::<Vec<_>>();if y.len()!=2{return Err("original adaptive COL corners not exact".into());}y.sort_by(f64::total_cmp);if bottom[i].is_finite()&&((bottom[i]-y[0]).abs()>1e-7||(top[i]-y[1]).abs()>1e-7){return Err("non-planar original adaptive COL".into());}bottom[i]=y[0];top[i]=y[1];}}
            let volume=(max.x-min.x)*(max.z-min.z)*((top[0]-bottom[0]+top[1]-bottom[1])*0.5);
            if !c.enclosed_volume_m3.is_finite()||c.enclosed_volume_m3<=0.||!c.allowed_volume_error_m3.is_finite()||(c.allowed_volume_error_m3-(c.enclosed_volume_m3*0.03+0.001)).abs()>1e-8||(volume-c.enclosed_volume_m3).abs()>1e-7*volume.max(1.){return Err("original adaptive COL volume differs".into());}
            let solid=super::StationContactSolid::from_verified_reference(&c.name,min,max,bottom,top)?;solids.push(solid);lo=lo.min(min);hi=hi.max(max);
        }
        if (lo.x+hi.x)*0.5<0.{hi.x=hi.x.min(-6.7);}else{lo.x=lo.x.max(6.7);}
        let reference=super::FoundationReference{markers,zones,ground_bounds:(lo,hi),lane_width_m:row.details.get("lane_width_m").copied(),aircraft_height_m:row.details.get("cessna_height_m").copied()};
        if rows.insert(row.asset_path,CuratedAdaptiveWing{solids,reference}).is_some(){return Err("duplicate original adaptive source".into());}
    }Ok(Self{rows})
 }
 fn wing(&self,asset:&str)->Result<&CuratedAdaptiveWing,String>{let name=asset.rsplit('/').next().ok_or("invalid source path")?.replace("_lod0.glb",".glb");self.rows.get(&format!("models/home_base/{name}")).ok_or("missing original adaptive wing".into())}
 fn fits(&self,t:&ForestTerrain,f:BuildingFrame,workshop:NormalWorkshopSide,hangar:NormalHangarSide)->Result<(),String>{
    let w=self.wing(workshop.asset_path())?;let h=self.wing(hangar.asset_path())?;
    super::probe_foundation_site(t,f,super::NormalStationWing::Workshop,&w.solids,&w.reference)?;
    super::probe_foundation_site(t,f,super::NormalStationWing::Hangar,&h.solids,&h.reference)
 }
}
fn verify_curated_existing_vegetation(layout:&ForestLayout,t:&ForestTerrain,start:DVec3,plan:&NormalHomebasePlan)->Result<(),String>{
    let f=plan.base.frame;let vegetation=local_vegetation(layout,t,f.up)?;
    let plots=[BASE_RESERVE,BASE_RAMP,plan.yard.workshop.reserve(),plan.yard.hangar.reserve()];
    if !clear_of_vegetation(f,&plots,&vegetation){return Err("actual curated global site needs its construction reservation".into());}
    let existing=curated_all_villages(layout,t,plan.base.village,place_village(layout,t,plan.base.village)?)?;
    let from=f.to_body(DVec3::new(0.,-0.10,-17.)).try_normalize().ok_or("invalid planned entrance")?;
    let (road,access)=normal_access_for_road(layout,t,f,&existing,&vegetation,start,from,plan.road,plan.recipe)
        .ok_or("curated global reserved road differs")?;
    if road!=plan.road||access!=plan.access{return Err("curated global actual reserved access differs".into());}Ok(())
}
/// Actual V2 settlement reservation witness. A plan's offered detail pads
/// are a conservative superset of measured prop admission: accepted
/// base/frost unions fit their pads. Reserving every offered pad avoids
/// a native renderer dependency in this immutable terrain/placement owner.
#[derive(Clone,Debug,PartialEq)]
struct CuratedVillageReserve{
    disks:Vec<(DVec3,f64)>,
    paths:Vec<(DVec3,DVec3)>,
}
impl CuratedVillageReserve{
    fn read(layout:&ForestLayout,t:&ForestTerrain,home:VillageId,existing:&crate::preview_world_placements::VillageBuildings)
        ->Result<Option<Self>,String>{
        if !t.selected_planet_recipe().is_some_and(|r|r.version()==2){return Ok(None);}
        let cached=CURATED_PLANNING_CACHE.with(|slot|slot.borrow().as_ref().filter(|s|s.matches(layout,t)).map(|s|{
            if s.home==home&&s.home_buildings==*existing{Ok(Some(s.reservations.clone()))}
            else{Err("V2 cached reservation dispatch changed".into())}
        }));if let Some(result)=cached{return result;}
        layout.villages().iter().find(|v|v.id==home&&v.is_homebase)
            .ok_or("missing V2 Homebase village")?;
        let mut out=Self{disks:Vec::new(),paths:Vec::new()};
        // A globally selected fresh V2 site must respect actual settlement
        // land anywhere on the same planet. This is bounded village metadata
        // (maximum profile 120), not streamed GLBs or whole-planet frost.
        for anchor in layout.villages(){
            let plan=crate::preview_world_placements::place_village_v2(layout,t,anchor.id)?;
            let dispatch=if anchor.id==home{existing.clone()}else{place_village(layout,t,anchor.id)?};
            if plan.buildings!=dispatch{
                return Err("V2 Homebase village dispatch disagrees with actual curated recipe".into());
            }
            out.append_actual_plan(t,&plan)?;
        }
        Ok(Some(out))
    }
    fn append_actual_plan(&mut self,t:&ForestTerrain,plan:&crate::preview_world_placements::VillageLayoutV2)->Result<(),String>{
        for b in &plan.buildings.buildings{
            let extent=b.footprint.min.abs().max(b.footprint.max.abs()).length();
            self.push_disk(b.ground_position,extent)?;
            self.push_path(t,&b.entry_directions)?;
        }
        if let Some(p)=plan.plaza.as_ref(){self.push_disk(p.ground_position,p.radius_m)?;self.push_path(t,&p.road_approach)?;}
        for a in &plan.decor_anchors{self.push_disk(a.ground_position,a.max_radius_m)?;}
        Ok(())
    }
    fn push_disk(&mut self,center:DVec3,radius:f64)->Result<(),String>{
        if !center.is_finite()||!radius.is_finite()||radius<=0.{
            return Err("invalid V2 village reservation disk".into());
        }
        self.disks.push((center,radius));Ok(())
    }
    fn push_path(&mut self,t:&ForestTerrain,directions:&[DVec3])->Result<(),String>{
        if directions.len()<2||directions.iter().any(|q|!q.is_normalized()){
            return Err("invalid V2 village reservation route".into());
        }
        let ground=directions.iter().map(|&q|t.sample(q).filter(|s|s.water==WaterKind::Dry)
            .map(|s|s.ground_position()).ok_or("missing/drowned V2 village access support"))
            .collect::<Result<Vec<_>,_>>()?;
        for p in ground.windows(2){self.paths.push((p[0],p[1]));}
        Ok(())
    }
    // Real authored horizontal circles and sampled route segments in the
    // candidate's actual local frame. Continuous padded rectangles and
    // corridors prevent a narrow prop between legacy grid samples from
    // slipping through; extra margin covers chart curvature/sampling.
    fn clear_rectangles(&self,f:BuildingFrame,plots:&[PlotRect])->bool{
        for &(center,radius) in &self.disks{
            let p=f.to_local(center);
            if !p.is_finite(){return false;}
            if p.length()>300.+radius{continue;}
            if plots.iter().any(|rect|rect.covers(p,radius+0.65)){return false;}
        }
        for &(a,b) in &self.paths{
            let a=f.to_local(a);let b=f.to_local(b);
            if !a.is_finite()||!b.is_finite(){return false;}
            if a.length()>300.&&b.length()>300.{continue;}
            if plots.iter().any(|rect|curated_segment_rect(a,b,*rect,0.95)){return false;}
        }
        true
    }
    fn clear_access(&self,f:BuildingFrame,access:&[DVec3])->bool{
        if access.len()<2||access.iter().any(|p|!p.is_finite()){return false;}
        for &(center,radius) in &self.disks{
            let q=f.to_local(center);
            if !q.is_finite(){return false;}
            if q.length()>300.+radius{continue;}
            let q=DVec2::new(q.x,q.z);
            for p in access.windows(2){
                let a=f.to_local(p[0]);let b=f.to_local(p[1]);
                if curated_point_segment(q,DVec2::new(a.x,a.z),DVec2::new(b.x,b.z))<=radius+0.95{return false;}
            }
        }
        // Separate walkable entrances may meet/cross on the actual road,
        // but building/yards never obstruct these reserved route corridors.
        true
    }
}
fn curated_point_segment(p:DVec2,a:DVec2,b:DVec2)->f64{
    let d=b-a;
    if d.length_squared()<=1e-16{return p.distance(a);}
    p.distance(a+d*((p-a).dot(d)/d.length_squared()).clamp(0.,1.))
}
fn curated_segment_rect(a:DVec3,b:DVec3,rect:PlotRect,pad:f64)->bool{
    let mut lo:f64=0.;let mut hi:f64=1.;
    for (start,end,min,max) in [(a.x,b.x,rect.x0-pad,rect.x1+pad),(a.z,b.z,rect.z0-pad,rect.z1+pad)]{
        let d=end-start;
        if d.abs()<=1e-12{
            if start<min||start>max{return false;}
        }else{
            let q=(min-start)/d;let r=(max-start)/d;
            lo=lo.max(q.min(r));hi=hi.min(q.max(r));
            if lo>hi{return false;}
        }
    }
    true
}
/// Try exactly the existing road candidates and genuine original physical
/// access builder. Only V2 adds the continuous curated reservation gate.
/// No invented path or movement geometry; no source mutation.
fn curated_normal_access(layout:&ForestLayout,t:&ForestTerrain,f:BuildingFrame,
    existing:&crate::preview_world_placements::VillageBuildings,vegetation:&[VegetationAnchor],
    start:DVec3,alternative_roads:Option<&[RoadId]>,recipe:NormalPlotRecipe,curated:&CuratedVillageReserve)
    ->Option<(RoadId,Vec<DVec3>)>{
    let from=f.to_body(DVec3::new(0.,-0.10,-17.)).try_normalize()?;
    let first=layout.road_near(from,38.)?;
    let check=|id|normal_access_for_road(layout,t,f,existing,vegetation,start,from,id,recipe)
        .filter(|(_,path)|curated.clear_access(f,path));
    if let Some(result)=check(first.road){return Some(result);}
    let mut ranked=alternative_roads?.iter().filter_map(|&id|layout.road_proximity(id,from))
        .filter(|r|r.road!=first.road&&r.centerline_distance_m<=r.half_width_m+38.).collect::<Vec<_>>();
    ranked.sort_by(|a,b|(a.centerline_distance_m-a.half_width_m).total_cmp(&(b.centerline_distance_m-b.half_width_m)).then(a.road.cmp(&b.road)));
    ranked.into_iter().find_map(|r|check(r.road))
}
// CURATED_V2_HOMEBASE_END
fn normal_access(layout:&ForestLayout,t:&ForestTerrain,f:BuildingFrame,existing:&crate::preview_world_placements::VillageBuildings,
    vegetation:&[VegetationAnchor],start:DVec3,alternative_roads:Option<&[RoadId]>,recipe:NormalPlotRecipe)->Option<(RoadId,Vec<DVec3>)>{
    let from=f.to_body(DVec3::new(0.,-0.10,-17.)).try_normalize()?;
    // Legacy selection uses the same nearest road. A previously unavailable
    // plot may try other actual nearby roads in stable measured order; each
    // route still passes the identical physical corridor checks below.
    let first=layout.road_near(from,38.)?;
    if let Some(result)=normal_access_for_road(layout,t,f,existing,vegetation,start,from,first.road,recipe){return Some(result);}
    let mut ranked=alternative_roads?.iter().filter_map(|&id|layout.road_proximity(id,from))
        .filter(|r|r.road!=first.road&&r.centerline_distance_m<=r.half_width_m+38.).collect::<Vec<_>>();
    ranked.sort_by(|a,b|(a.centerline_distance_m-a.half_width_m).total_cmp(&(b.centerline_distance_m-b.half_width_m)).then(a.road.cmp(&b.road)));
    ranked.into_iter().find_map(|r|normal_access_for_road(layout,t,f,existing,vegetation,start,from,r.road,recipe))
}
fn normal_access_for_road(layout:&ForestLayout,t:&ForestTerrain,f:BuildingFrame,existing:&crate::preview_world_placements::VillageBuildings,
    vegetation:&[VegetationAnchor],start:DVec3,from:DVec3,road:RoadId,recipe:NormalPlotRecipe)->Option<(RoadId,Vec<DVec3>)>{
    normal_access_for_road_probes(layout,t,f,existing,vegetation,start,from,road,recipe,None)
}
fn normal_access_for_road_probes(layout:&ForestLayout,t:&ForestTerrain,f:BuildingFrame,existing:&crate::preview_world_placements::VillageBuildings,
    vegetation:&[VegetationAnchor],start:DVec3,from:DVec3,road:RoadId,recipe:NormalPlotRecipe,mut probes:Option<&mut Vec<DVec3>>)->Option<(RoadId,Vec<DVec3>)>{
    let segment=layout.road_by_id(road)?;
    let n=segment.start.cross(segment.end).try_normalize()?;
    let p=(from-n*from.dot(n)).try_normalize()?;
    let end=if segment.start.cross(p).dot(n)>=-1e-12&&p.cross(segment.end).dot(n)>=-1e-12&&p.dot(from)>0.{p}
        else if from.dot(segment.start)>=from.dot(segment.end){segment.start}else{segment.end};
    let end_ground=t.ground_position(end)?;
    if f.to_local(end_ground).z>=-17.{return None;}
    let length=from.angle_between(end)*t.radius_m();if !length.is_finite()||!(0.9..=42.).contains(&length){return None;}
    let count=(length/0.4).ceil() as usize;if count>108{return None;}
    // The true fixed great-circle lateral exists at both endpoints. In
    // particular, normalizing the tiny cancellation remainder at q=end
    // can otherwise give a radial vector instead of an approach tangent.
    let stable_side=if recipe.stable_lateral(){Some(access_lateral(from,end)?)}else{None};
    let mut result=Vec::with_capacity(count+1);let mut last:Option<DVec3>=None;
    for i in 0..=count{
        let q=from.lerp(end,i as f64/count as f64).try_normalize()?;
        let side=if let Some(side)=stable_side{side}else{
            let along=(end-q*end.dot(q)).try_normalize().or_else(|| (q*from.dot(q)-from).try_normalize())?;
            q.cross(along).try_normalize()?
        };
        let center=t.ground_position(q)?;
        for off in [-0.60,0.,0.60]{
            let d=(q*t.radius_m()+side*off).try_normalize()?;let sample=t.sample(d)?;
            let ground=sample.ground_position();
            if sample.water!=WaterKind::Dry||sample.slope_radians().to_degrees()>17.||d.distance(start)*t.radius_m()<2.
                ||existing.buildings.iter().any(|b|d.distance(b.direction)*t.radius_m()<b.footprint.min.abs().max(b.footprint.max.abs()).length()+1.)
                ||vegetation.iter().any(|v|v.ground_position.distance(ground)<vegetation_margin(v)+0.25){return None;}
            if let Some(points)=probes.as_deref_mut(){points.push(ground);}
        }
        if last.is_some_and(|old| (center.length()-old.length()).abs()>0.17){return None;}
        last=Some(center);result.push(center);
    }
    let joined=layout.road_proximity(road,end)?;
    (joined.centerline_distance_m<=joined.half_width_m).then_some((road,result))
}

#[cfg(test)]
mod normal_locality_regressions {
    use super::*;
    use super::super::{WeatherSupportSite,WorldSupport};
    #[test]
    fn stable_lateral_at_both_spherical_endpoints_and_curvature_only_grading(){
        let a=DVec3::new(1.,1.,1.).normalize();
        let tangent=a.cross(DVec3::X).normalize();
        let b=(a*0.02_f64.cos()+tangent*0.02_f64.sin()).normalize();
        let side=access_lateral(a,b).unwrap();
        assert!(side.dot(a).abs()<1e-12&&side.dot(b).abs()<1e-12);
        assert!(side.dot(tangent).abs()<1e-12);
        for radius in [1000.,2000.,6250.]{
            let f=BuildingFrame{origin:DVec3::Y*radius,right:DVec3::X,up:DVec3::Y,back:DVec3::Z};
            let x=35.318_f64;let z=19.336_f64;
            let h2=x*x+z*z;
            let local=DVec3::new(x,-h2/(radius+(radius*radius-h2).sqrt()),z);
            assert!(curvature_neutral_height(f,local).unwrap().abs()<1e-10);
            assert!((curvature_neutral_height(f,local+DVec3::Y*0.3).unwrap()-0.3).abs()<1e-10);
        }
        let reference=StationYardReference::read().unwrap();
        for path in [NormalWorkshopSide::Left.asset_path(),NormalWorkshopSide::Right.asset_path(),
            NormalHangarSide::Left.asset_path(),NormalHangarSide::Right.asset_path()]{
            let row=reference.original(path).unwrap();
            assert!(row.marker_translations_xyz_m.keys().any(|n|n.starts_with("Post_Foot_")));
        }
    }
    #[test]
    fn selected_normal_base_does_not_block_antipode_or_hide_unrelated_weather() {
        // This tests spatial locality of the original authored collision
        // contract, not candidate placement or native asset readiness.
        let base=GlobalHomebase{frame:BuildingFrame{origin:DVec3::Y*2000.,right:DVec3::X,up:DVec3::Y,back:DVec3::Z},
            village:VillageId(0),seed:42,profile:(2000_f64.to_bits(),crate::terrain::ForestTerrainSettings::default())};
        let rail=base.frame.to_body(DVec3::new(2.10,1.3,-12.));
        let antipode=base.frame.to_body(DVec3::new(2.10,-4000.,-12.));
        let above=base.frame.to_body(DVec3::new(0.,80.,0.));
        let outside=base.frame.to_body(DVec3::new(80.,1.7,0.));
        // Existing XZ-only legacy blocking sees the original handrail at
        // either projected point. The normal-specific radial locality gate
        // must not change the actual rail or the old Complete behavior.
        assert!(base.blocked(rail)&&base.blocked(antipode));
        let mut support=WorldSupport::default();support.homebase=Some(base);
        assert!(support.blocked(antipode));
        assert_eq!(support.weather_support_site(outside),WeatherSupportSite::Uncertain);
        support.normal_homebase=true;
        assert!(support.blocked(rail));assert!(!support.blocked(antipode));
        assert_eq!(support.weather_support_site(rail),WeatherSupportSite::Uncertain);
        for point in [above,antipode,outside]{
            assert_eq!(support.weather_support_site(point),WeatherSupportSite::Exterior);
            assert!(!support.blocked(point));
        }
    }
}
// CURATED_V2_HOMEBASE_BEGIN
#[cfg(test)]
mod curated_homebase_regressions{
    use super::*;
    use crate::terrain::{ForestTerrainSettings,SelectedPlanetRecipe};

    #[test]
    fn continuous_v2_reservation_blocks_between_samples_and_crossing_path(){
        let f=BuildingFrame{origin:DVec3::Y*2000.,right:DVec3::X,up:DVec3::Y,back:DVec3::Z};
        let at=|x,z|f.to_body(DVec3::new(x,0.,z));
        // A narrow detail pad near the wing edge must not slip between
        // sampled vertices; an entry segment crossing a rectangle is a
        // blocker even when both sampled ends are outside the rectangle.
        let mut r=CuratedVillageReserve{disks:vec![(at(35.6,0.75),0.4)],paths:Vec::new()};
        assert!(!r.clear_rectangles(f,&[NormalHangarSide::Right.reserve()]));
        assert!(r.clear_rectangles(f,&[NormalHangarSide::Left.reserve()]));
        let access=[at(34.,-2.),at(37.,3.)];
        assert!(!r.clear_access(f,&access));
        assert!(r.clear_access(f,&[at(-40.,-2.),at(-40.,3.)]));
        r.disks.clear();
        r.paths.push((at(-50.,0.),at(50.,0.)));
        assert!(!r.clear_rectangles(f,&[BASE_RESERVE]));
        assert!(r.clear_rectangles(f,&[PlotRect{x0:-5.,x1:5.,z0:3.,z1:8.}]));
        // Real shared pedestrian routes may meet; only structures block
        // them, not an invented path collider.
        assert!(r.clear_access(f,&access));
    }

    fn real_curated_small_fixture()->(ForestTerrain,ForestLayout){
        let mut settings=ForestLayoutSettings::default();settings.graph_face_side=28;settings.village_count=6;
        settings.additional_links=2;settings.vegetation_subdivisions=8;
        let recipe=SelectedPlanetRecipe{size_id:0,version:2,face_resolution:131_072,
            graph_face_side:28,village_count:6,additional_links:2,vegetation_subdivisions:8,
            biome_version:crate::terrain::biome::BIOME_RECIPE_VERSION};
        let t=ForestTerrain::with_selected_recipe(42,1000.,ForestTerrainSettings::default(),recipe).unwrap();
        let layout=ForestLayout::new(&t,settings).unwrap();(t,layout)
    }
    /// Original exact complete rank cost from the verified pre-optimization
    /// V2 selector. Independent reference for the nonnegative pruning proof.
    fn full_reference_rank_cost(t:&ForestTerrain,up:DVec3,front:DVec3)->Option<f64>{
        let origin=t.ground_position(up)?;let right=up.cross(-front).normalize();let mut f=BuildingFrame{origin,right,up,back:-front};
        let toe=earth_local(t,f,0.,-17.)?;f.origin+=up*(toe+0.10);
        let height=|x,z|t.ground_position(f.to_body(DVec3::new(x,0.,z)).normalize()).map(|g|f.to_local(g).y).unwrap_or(100.);
        let wing_cost=|rect:PlotRect,min:f64,max:f64,relief:f64|{
            let mut lo=f64::INFINITY;let mut hi=f64::NEG_INFINITY;let mut cost=0.;
            for x in [rect.x0,(rect.x0+rect.x1)*0.5,rect.x1]{for z in [rect.z0,(rect.z0+rect.z1)*0.5,rect.z1]{
                let y=height(x,z);lo=lo.min(y);hi=hi.max(y);cost+=(min-y).max(0.)+(y-max).max(0.);
            }}cost+(hi-lo-relief).max(0.)
        };
        let mut base_cost=0.;for x in [-6.46,0.,6.46]{for z in [-7.70,0.,7.46]{let y=height(x,z);base_cost+=(-0.38-y).max(0.)+(y-2.48).max(0.);}}
        let cost=base_cost+[(NormalWorkshopSide::Right,NormalHangarSide::Left),(NormalWorkshopSide::Left,NormalHangarSide::Right)]
            .into_iter().map(|(w,h)|wing_cost(w.reserve(),-0.90,0.90,1.35)+wing_cost(h.reserve(),-0.70,0.70,0.85)).fold(f64::INFINITY,f64::min);
        cost.is_finite().then_some(cost)
    }
    #[test]
    fn v2_rank_parallel_and_pruned_exact_top_k_matches_original_complete_rank(){
        let (t,layout)=real_curated_small_fixture();let home=layout.villages().iter().find(|v|v.is_homebase).unwrap().direction;
        let mut reference=std::collections::BinaryHeap::new();let mut ordinal=0u64;let r=t.radius_m();
        for road in layout.roads(){let Some(n)=road.start.cross(road.end).try_normalize()else{continue;};let count=(road.length_m/8.).ceil() as usize;if count==0||count>4096{continue;}
            for i in 0..=count{let q=road.start.lerp(road.end,i as f64/count as f64).normalize();
                for d in (22..=46).step_by(4).map(f64::from){for sign in [-1.,1.]{let angle=d/r;let up=q*angle.cos()+n*(angle.sin()*sign);
                    let distance_m=up.distance(home)*r;let Some(front)=(q-up*q.dot(up)).try_normalize()else{continue;};
                    let Some(cost)=full_reference_rank_cost(&t,up,front)else{continue;};if !distance_m.is_finite(){continue;}
                    curated_rank_insert(&mut reference,CuratedRoadGuide{distance_m,up,front,cost,ordinal});ordinal+=1;
                }}
            }
        }
        let reference=reference.into_sorted_vec();let one=curated_global_rank(&layout,&t,home,1,true).unwrap();
        let many=curated_global_rank(&layout,&t,home,4,true).unwrap();assert_eq!(reference.len(),CURATED_GLOBAL_GUIDE_CAP);
        assert_eq!(one.len(),reference.len());assert_eq!(many.len(),reference.len());
        let bits=|g:&CuratedRoadGuide|(g.distance_m.to_bits(),g.up.to_array().map(f64::to_bits),g.front.to_array().map(f64::to_bits),g.cost.to_bits());
        for ((a,b),c) in reference.iter().zip(&one).zip(&many){assert_eq!(bits(a),bits(b));assert_eq!(bits(a),bits(c));assert_eq!(b.ordinal,c.ordinal);}
        println!("CURATED_V2_EXACT_RANK_OK original_full_candidates={ordinal} top_k={} workers=1,4",reference.len());
    }
    #[test]
    fn v2_snapshot_reuses_exact_immutable_villages_and_road_caps(){
        let (t,layout)=real_curated_small_fixture();let home=layout.villages().iter().find(|v|v.is_homebase).unwrap();
        let existing=place_village(&layout,&t,home.id).unwrap();
        let full=curated_all_villages(&layout,&t,home.id,existing.clone()).unwrap();
        let reserved=CuratedVillageReserve::read(&layout,&t,home.id,&existing).unwrap().unwrap();
        let centers=layout.villages().iter().map(|v|v.direction).chain(layout.roads().iter().map(|r|(r.start+r.end).normalize())).collect::<Vec<_>>();
        let road_lists=centers.iter().map(|c|curated_local_roads(&layout,&t,*c)).collect::<Vec<_>>();
        {let _scope=CuratedPlanningScope::enter(&layout,&t).unwrap();
         assert_eq!(curated_all_villages(&layout,&t,home.id,existing.clone()).unwrap(),full);
         assert_eq!(CuratedVillageReserve::read(&layout,&t,home.id,&existing).unwrap().unwrap(),reserved);
         for (q,roads) in centers.iter().zip(road_lists){assert_eq!(curated_local_roads(&layout,&t,*q),roads);}
         let mut other=existing.clone();other.homes+=1;assert!(CuratedVillageReserve::read(&layout,&t,home.id,&other).is_err());
        }
        assert!(CURATED_PLANNING_CACHE.with(|slot|slot.borrow().is_none()));
    }
    #[test]
    #[ignore="actual full Large selected-site startup witness; run explicitly in bundled CPU acceptance"]
    fn actual_curated_large_homebase_keeps_previous_site(){
        let mut settings=ForestLayoutSettings::default();settings.graph_face_side=128;settings.village_count=120;
        settings.additional_links=16;settings.vegetation_subdivisions=11;
        let recipe=SelectedPlanetRecipe{size_id:2,version:2,face_resolution:1_048_576,
            graph_face_side:128,village_count:120,additional_links:16,vegetation_subdivisions:11,
            biome_version:crate::terrain::biome::BIOME_RECIPE_VERSION};
        let time=std::time::Instant::now();let t=ForestTerrain::with_selected_recipe(42,6250.,ForestTerrainSettings::default(),recipe).unwrap();
        let mut layout=ForestLayout::new(&t,settings).unwrap();let layout_seconds=time.elapsed().as_secs_f64();
        let home=*layout.villages().iter().find(|v|v.is_homebase).unwrap();
        let endpoint=layout.roads().iter().find_map(|r|if r.from==home.node{Some(r.end)}else if r.to==home.node{Some(r.start)}else{None}).unwrap();
        let heading=(endpoint-home.direction*endpoint.dot(home.direction)).normalize();let angle=10./t.radius_m();
        let start=(home.direction*angle.cos()+heading*angle.sin()).normalize();
        let plan=NormalHomebasePlan::place_and_reserve(&mut layout,&t,start).unwrap();
        assert!(plan.matches_spawn(&t,&layout,start));assert_eq!(plan.access_road(),RoadId(16140487102254));
        assert_eq!(plan.access_ground().len(),15);assert_eq!(plan.reserved_vegetation().len(),9);
        assert_eq!(plan.yard().workshop(),NormalWorkshopSide::Left);assert_eq!(plan.yard().hangar(),NormalHangarSide::Right);
        assert_eq!(plan.base().frame.origin,DVec3::new(5362.3616456308855,-1511.4843768277944,-2866.3058025520795));
        let ranges=plan.yard().sampled_ground_ranges();assert_eq!(ranges,([-0.4687633819765953,0.6202013563856772],[-0.1124957645013005,0.6109645804799637]));
        println!("CURATED_V2_LARGE_EXACT_SITE_OK layout_seconds={layout_seconds:.3} total_seconds={:.3} road={:?} access={} reservation={} ranges={ranges:?}",time.elapsed().as_secs_f64(),plan.access_road(),plan.access_ground().len(),plan.reserved_vegetation().len());
    }

    #[test]
    fn actual_curated_small_homebase_proves_adaptive_model_before_selection(){
        let mut settings=ForestLayoutSettings::default();settings.graph_face_side=28;settings.village_count=6;
        settings.additional_links=2;settings.vegetation_subdivisions=8;
        let recipe=SelectedPlanetRecipe{size_id:0,version:2,face_resolution:131_072,
            graph_face_side:28,village_count:6,additional_links:2,vegetation_subdivisions:8,
            biome_version:crate::terrain::biome::BIOME_RECIPE_VERSION};
        let t=ForestTerrain::with_selected_recipe(42,1000.,ForestTerrainSettings::default(),recipe).unwrap();
        let mut layout=ForestLayout::new(&t,settings).unwrap();
        let home=*layout.villages().iter().find(|v|v.is_homebase).unwrap();
        let endpoint=layout.roads().iter().find_map(|r|if r.from==home.node{Some(r.end)}else if r.to==home.node{Some(r.start)}else{None}).unwrap();
        let heading=(endpoint-home.direction*endpoint.dot(home.direction)).normalize();let angle=10./t.radius_m();
        let start=(home.direction*angle.cos()+heading*angle.sin()).normalize();
        let existing=place_village(&layout,&t,home.id).unwrap();
        let reserve=CuratedVillageReserve::read(&layout,&t,home.id,&existing).unwrap().unwrap();
        let plan=NormalHomebasePlan::place_and_reserve(&mut layout,&t,start).unwrap();
        assert!(plan.matches_spawn(&t,&layout,start));
        assert_eq!(plan.access_road(),RoadId(34359742539));assert_eq!(plan.access_ground().len(),75);
        assert_eq!(plan.reserved_vegetation().len(),26);assert_eq!(plan.yard().workshop(),NormalWorkshopSide::Left);
        assert_eq!(plan.yard().hangar(),NormalHangarSide::Right);
        let f=plan.base().frame;
        assert!(reserve.clear_rectangles(f,&[BASE_RESERVE,BASE_RAMP,plan.yard().workshop().reserve(),plan.yard().hangar().reserve()]));
        assert!(reserve.clear_access(f,plan.access_ground()));
        assert!(layout.road_proximity(plan.access_road(),plan.access_ground().last().unwrap().normalize())
            .is_some_and(|p|p.centerline_distance_m<=p.half_width_m));
        CuratedAdaptiveWings::read().unwrap().fits(&t,f,plan.yard().workshop(),plan.yard().hangar()).unwrap();
        // Before adapted physical planning this same real nominal wing
        // height envelope would have failed. No bare tolerance waiver can
        // certify the physical support: exact shared planning above must.
        assert!(plan.yard().sampled_ground_ranges().1[1]>0.70);
        let raw_layout=ForestLayout::new(&t,settings).unwrap();
        let cells:BTreeSet<_>=plan.reserved_vegetation().iter().map(|id|NodeId((id.0>>16) as u32)).collect();
        for cell in cells{
            let raw=raw_layout.vegetation_for_cell(&t,cell);let actual=layout.vegetation_for_cell(&t,cell);
            assert!(plan.reserved_vegetation().iter().filter(|id|id.0>>16==u64::from(cell.0)).all(|id|raw.iter().any(|v|v.id==*id)));
            assert!(raw.iter().filter(|v|!plan.reserved_vegetation().contains(&v.id)).eq(actual.iter()));
        }
        assert!(!plan.matches(&t,&raw_layout));
        let replay=NormalHomebasePlan::place(&layout,&t,start).unwrap();
        assert_eq!(plan.frozen_selection_bytes(),replay.frozen_selection_bytes());assert!(replay.matches_spawn(&t,&layout,start));
        println!("CURATED_V2_SMALL_HOMEBASE_OK origin={:?} access={} reserved={} road={:?} ranges={:?}",f.origin,
            plan.access_ground().len(),plan.reserved_vegetation().len(),plan.access_road(),plan.yard().sampled_ground_ranges());
    }

    #[test]
    fn actual_curated_medium_homebase_respects_published_village_plan(){
        let settings=ForestLayoutSettings::default();
        let recipe=SelectedPlanetRecipe{size_id:1,version:2,face_resolution:262_144,
            graph_face_side:settings.graph_face_side,village_count:settings.village_count,
            additional_links:settings.additional_links,vegetation_subdivisions:settings.vegetation_subdivisions,
            biome_version:crate::terrain::biome::BIOME_RECIPE_VERSION};
        let t=ForestTerrain::with_selected_recipe(42,2000.,ForestTerrainSettings::default(),recipe).unwrap();
        let mut layout=ForestLayout::new(&t,settings).unwrap();
        let home=*layout.villages().iter().find(|v|v.is_homebase).unwrap();
        let endpoint=layout.roads().iter().find_map(|r|if r.from==home.node{Some(r.end)}
            else if r.to==home.node{Some(r.start)}else{None}).unwrap();
        let heading=(endpoint-home.direction*endpoint.dot(home.direction)).normalize();
        let angle=10./t.radius_m();
        let start=(home.direction*angle.cos()+heading*angle.sin()).normalize();
        let existing=place_village(&layout,&t,home.id).unwrap();
        let v2=crate::preview_world_placements::place_village_v2(&layout,&t,home.id).unwrap();
        assert_eq!(v2.buildings,existing);
        let reservation=CuratedVillageReserve::read(&layout,&t,home.id,&existing).unwrap().unwrap();
        assert!(v2.plaza.is_some()&&!v2.decor_anchors.is_empty());
        let plan=NormalHomebasePlan::place_and_reserve(&mut layout,&t,start).unwrap();
        assert!(plan.matches_spawn(&t,&layout,start));
        assert_eq!(existing,place_village(&layout,&t,home.id).unwrap());
        let f=plan.base().frame;
        assert!(reservation.clear_rectangles(f,&[BASE_RESERVE,BASE_RAMP,plan.yard().workshop().reserve(),plan.yard().hangar().reserve()]));
        assert!(reservation.clear_access(f,plan.access_ground()));
        // Concrete globally valid current Medium witness. The genuine site
        // is far from the generated historical home, which remains identity.
        assert_eq!(plan.access_road(),RoadId(78108275263297));
        assert_eq!(plan.reserved_vegetation().len(),39);
        assert_eq!(plan.access_ground().len(),15);
        assert!(f.up.distance(home.direction)*t.radius_m()>SOURCE_RADIUS_M);
        assert!(layout.road_proximity(plan.access_road(),plan.access_ground().last().unwrap().normalize())
            .is_some_and(|p|p.centerline_distance_m<=p.half_width_m));
        let raw_layout=ForestLayout::new(&t,settings).unwrap();
        let cells:BTreeSet<_>=plan.reserved_vegetation().iter().map(|id|NodeId((id.0>>16) as u32)).collect();
        for cell in cells{
            let raw=raw_layout.vegetation_for_cell(&t,cell);let actual=layout.vegetation_for_cell(&t,cell);
            assert!(plan.reserved_vegetation().iter().filter(|id|id.0>>16==u64::from(cell.0)).all(|id|raw.iter().any(|v|v.id==*id)));
            assert!(raw.iter().filter(|v|!plan.reserved_vegetation().contains(&v.id)).eq(actual.iter()));
        }
        assert!(!plan.matches(&t,&raw_layout));
        let replay=NormalHomebasePlan::place(&layout,&t,start).unwrap();
        assert_eq!(plan.frozen_selection_bytes(),replay.frozen_selection_bytes());
        assert!(replay.matches_spawn(&t,&layout,start));
        // Base construction is not a paid-station fit assertion. The true
        // original station native fit remains fail-closed for this witness.
        let strict=StationYardReference::read().unwrap().fits(&t,f,plan.yard().workshop(),plan.yard().hangar());
        println!("CURATED_V2_HOMEBASE_OK origin={:?} home={} access={} disks={} paths={} reserved_vegetation={} road={:?} ranges={:?} strict_original_markers={strict}",
            f.origin,home.id.0,plan.access_ground().len(),reservation.disks.len(),reservation.paths.len(),plan.reserved_vegetation().len(),plan.access_road(),plan.yard().sampled_ground_ranges());
    }
}
// CURATED_V2_HOMEBASE_END
#[path = "world_design/imported_station.rs"] mod imported_station;
