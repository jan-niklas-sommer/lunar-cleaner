//! E281 native read-only HD collision candidate. The existing movement owner
//! must explicitly consume the result; no automatic bank/profile/world switch.
use super::*;
use crate::{global_decor_bridge::DecorBridgeView,
    global_decor_render::{approved_species,nature_species,DecorBaseSlot,DecorBodyPose,DecorCurrentLod,DecorIdentity},
    global_decor_stream::{DecorAnchor,DecorId,DecorLod},
    global_vegetation_icicles::owner_tree_bank::{MeasuredFamily,VerifiedOwnerTreeBank},
    layout::VegetationAnchor,replica::WorldIdentity};
use bevy::{asset::AssetEvent,world_serialization::WorldAsset};
use std::collections::{BTreeMap,BTreeSet};
#[path="../../src/forest_planet/owner_tree_surface_collision.rs"]
mod surface;
use surface::{OwnerTreePose,OwnerTreeSurface,OwnerTreeSurfaceCache,PublishedWoodWitness,SurfaceSweepStatus};
pub(super) use surface::BodyTreeBox;
use crate::preview_world_support::{VehicleContactBox,VehicleContactStatus,WorldSupport};
const MAX_NEAR_TREES:usize=96;
const MAX_QUERIED_TREES:usize=32;
const PAD_M:f64=0.003; // conservative f32/model-query uncertainty; not a collider radius
const MAX_CURVE_MARGIN_M:f64=0.002; // V3 measured sweep tolerance in world metres

struct NearTree {stem:&'static str,direction:DVec3,extent_m:f64,radial_m:[f64;2],pose:Option<OwnerTreePose>}
struct NearRead {world:WorldIdentity,view:DecorBridgeView,radius_m:f64,cover_m:f64,max_tree_extent_m:f64,max_tree_radius_m:f64,trees:Vec<NearTree>}
struct InstanceWitness {anchor:VegetationAnchor,pose:DecorBodyPose,root:Entity,scene:Entity,wood:PublishedWoodWitness}
#[derive(Resource)]
pub(super) struct NativeOwnerTreeCollision {
    cache:OwnerTreeSurfaceCache,
    bank_tag:u64,
    bound_world:Option<WorldIdentity>,
    instances:BTreeMap<DecorId,InstanceWitness>,
    read:Option<NearRead>,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) enum OwnerTreeFootRead {Clear,Contact,ConservativeBlocked,Unavailable,Invalid,BudgetExceeded}
impl OwnerTreeFootRead {pub(super) fn blocked(self)->bool{self!=Self::Clear}}

/// One candidate of the existing mechanical Fleet owner: one broad original
/// hull, its tighter conservative subdivided enclosures, and the original
/// articulated roof metal and steered wheel envelopes. No live body,
/// transform or collision cache.
pub(super) struct OwnerTreeVehicleSweep {
    broad:BodyTreeBox,body_cells:Vec<BodyTreeBox>,appendages:Vec<BodyTreeBox>,
}
impl OwnerTreeVehicleSweep {
    pub(super) fn new(broad:BodyTreeBox,body_cells:Vec<BodyTreeBox>,appendages:Vec<BodyTreeBox>)->Result<Self,String>{
        if !broad.valid()||body_cells.is_empty()||body_cells.len()>18||appendages.len()>4
            ||!body_cells.iter().chain(&appendages).all(|b|b.valid()) {
            return Err("invalid bounded measured vehicle candidate".into());
        }
        // A broad clear is only a valid short-circuit when it encloses every
        // proposed body cell. The independent appendages need their own read.
        for cell in &body_cells{
            for x in [-cell.half.x,cell.half.x]{for y in [-cell.half.y,cell.half.y]{for z in [-cell.half.z,cell.half.z]{
                let d=cell.center-broad.center+cell.axes[0]*x+cell.axes[1]*y+cell.axes[2]*z;
                let local=DVec3::new(d.dot(broad.axes[0]),d.dot(broad.axes[1]),d.dot(broad.axes[2]));
                if !local.abs().cmple(broad.half+DVec3::splat(1e-8)).all(){return Err("vehicle sub-enclosure outside broad hull".into());}
            }}}
        }
        Ok(Self{broad,body_cells,appendages})
    }
    fn support_query(body:BodyTreeBox)->VehicleContactBox{
        VehicleContactBox{center:body.center,axes:body.axes,half:body.half}
    }
    fn support_box(support:&WorldSupport,body:BodyTreeBox,budget:&mut OwnerTreeVehicleBudget)->OwnerTreeFootRead{
        use OwnerTreeFootRead as R;
        if !body.valid(){return R::Invalid;}
        if budget.full(){return R::BudgetExceeded;}
        budget.queries+=1;
        let remaining=[8192-budget.nodes,8192-budget.triangles,65536-budget.intervals];
        let result=support.normal_vehicle_box(Self::support_query(body),remaining);
        budget.nodes=budget.nodes.saturating_add(result.visited_nodes);
        budget.triangles=budget.triangles.saturating_add(result.tested_triangles);
        budget.intervals=budget.intervals.saturating_add(result.interval_tests);
        if budget.nodes>8192||budget.triangles>8192||budget.intervals>65536{return R::BudgetExceeded;}
        match result.status{
            VehicleContactStatus::Clear=>R::Clear,VehicleContactStatus::Blocked=>R::ConservativeBlocked,
            VehicleContactStatus::Unavailable=>R::Unavailable,VehicleContactStatus::Invalid=>R::Invalid,
            VehicleContactStatus::BudgetExceeded=>R::BudgetExceeded,
        }
    }
    /// Real current normal Base/paid support: reuse exactly the same broad,
    /// conservative subdivided cells and actual appendage enclosures as the
    /// sole mechanical tree sweep. Only genuine broad overlap can be refined;
    /// missing original/invalid/over-budget read must never become clear.
    /// Caller must prove current live original source and exact paid support
    /// prefix before this read, and share the SAME owner-frame sweep budget.
    pub(super) fn sweep_support(&self,support:&WorldSupport,budget:&mut OwnerTreeVehicleBudget)->OwnerTreeFootRead{
        use OwnerTreeFootRead as R;
        match Self::support_box(support,self.broad,budget){
            R::Clear=>{},R::ConservativeBlocked=>{
                for &cell in &self.body_cells{
                    let result=Self::support_box(support,cell,budget);if result.blocked(){return result;}
                }
            }
            result=>return result,
        }
        for &part in &self.appendages{
            let result=Self::support_box(support,part,budget);if result.blocked(){return result;}
        }
        R::Clear
    }
    /// Fresh/restore/recall placement ONLY: actual measured structural Base
    /// surface envelope can prove definite exterior, not inferred watertight
    /// interior. Broad overlap is not a movement collision, but without an
    /// already collision-clear continuous predecessor no cold inside claim
    /// is permitted. Every enclosing smaller cell/appendage must be outside.
    /// Call in addition to the actual station/wood/terrain pose query.
    pub(super) fn cold_base_exterior(&self,support:&WorldSupport)->bool{
        let outside=|body:BodyTreeBox|support.normal_base_vehicle_exterior(Self::support_query(body));
        let body=match outside(self.broad){Some(true)=>true,
            Some(false)=>self.body_cells.iter().all(|&cell|outside(cell)==Some(true)),None=>false};
        body&&self.appendages.iter().all(|&part|outside(part)==Some(true))
    }
}
/// The eventual sole Fleet input adapter keeps this one local budget across
/// its actual motion/placement candidate queries in a confirmed owner frame.
/// No separately clocked collision owner or persistent per-vehicle state.
#[derive(Default)]
pub(super) struct OwnerTreeVehicleBudget {queries:usize,nodes:usize,triangles:usize,intervals:usize}
impl OwnerTreeVehicleBudget {
    fn full(&self)->bool{self.queries>=128||self.nodes>=8192||self.triangles>=8192||self.intervals>=65536}
}

/// Actual current read preparation (including failure/clear) has completed.
/// The same existing camera/loading presenter can gate on this set without
/// retaining a stale previous-frame scene when the prepared read disappears.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct NativeOwnerTreeReadReady;

/// The caller still owns the actual verified candidate selection, exact saved
/// world profile binding, disabled hot reload, and all collision consumers.
/// Do not register this on the default/historical game or before those gates.
pub(super) fn install_candidate(app:&mut App,bank:VerifiedOwnerTreeBank)->Result<(),String>{
    let tag=bank.profile_tag().ok_or("invalid owner tree bank")?;
    if app.world().contains_resource::<VerifiedOwnerTreeBank>()||app.world().contains_resource::<NativeOwnerTreeCollision>(){
        return Err("competing HD tree bank/read".into());
    }
    app.insert_resource(bank).insert_resource(NativeOwnerTreeCollision{cache:OwnerTreeSurfaceCache::new(tag)?,bank_tag:tag,
        bound_world:None,instances:BTreeMap::new(),read:None})
        .add_systems(PreUpdate,invalidate_changed_assets)
        .add_systems(PostUpdate,prepare_read.in_set(NativeOwnerTreeReadReady).after(native_object_scene)
            .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
    Ok(())
}
/// Future caller invokes only after its frozen extended profile has admitted
/// the verified bank tag (not a fabricated local profile). Initially solo,
/// on-foot only; the native owner must deny vehicle/robot/peer/old-save
/// routes until they use the same verified geometry. This method checks the
/// actual bridge/world/read association, not the save/profile encoding.
pub(super) fn bind_verified_solo(world:&mut World,identity:WorldIdentity,frozen_bank_tag:u64)->Result<(),String>{
    let bank=world.get_resource::<VerifiedOwnerTreeBank>().ok_or("missing verified HD bank")?;
    let play=world.get_resource::<NativeSessionPlay>().ok_or("missing native session")?;
    let sandbox_current=if play.bridge.hd_sandbox_world().is_some(){play.bridge.hd_sandbox_tree_profile_tag()==Some(frozen_bank_tag)
        &&play.bridge.economy().is_some_and(|e|e.sandbox())&&!world.contains_resource::<global_extended_owner::ExtendedSessionOwner>()}else{true};
    if bank.profile_tag()!=Some(frozen_bank_tag)||!bank.matches_root(&play.root)||play.bridge.role()!=SessionRole::Solo
        ||play.normal_tree_tag!=Some(frozen_bank_tag)||play.bridge.scene_world_identity()!=Some(identity)||!sandbox_current{
        return Err("owner tree candidate not bound to actual selected Solo scene".into());}
    let mut state=world.get_resource_mut::<NativeOwnerTreeCollision>().ok_or("missing HD tree read owner")?;
    if state.bank_tag!=frozen_bank_tag{return Err("owner tree profile changed".into());}
    state.bound_world=Some(identity);state.instances.clear();state.read=None;Ok(())
}
pub(super) fn clear_binding(world:&mut World){if let Some(mut s)=world.get_resource_mut::<NativeOwnerTreeCollision>(){s.bound_world=None;s.instances.clear();s.read=None;}}

fn invalidate_changed_assets(mut bank:ResMut<VerifiedOwnerTreeBank>,mut state:ResMut<NativeOwnerTreeCollision>,server:Res<AssetServer>,
    mut worlds:MessageReader<AssetEvent<WorldAsset>>,mut meshes:MessageReader<AssetEvent<Mesh>>,mut images:MessageReader<AssetEvent<Image>>) {
    let mut changed=false;
    for ev in worlds.read(){match *ev{
        AssetEvent::Modified{id}=>changed|=state.cache.owns_scene(id)||server.get_path(id).is_some_and(|p|VerifiedOwnerTreeBank::known_path(p.path())),
        AssetEvent::Removed{id}=>changed|=state.cache.owns_scene(id),_=>{},}}
    for ev in meshes.read(){match *ev{
        AssetEvent::Modified{id}=>changed|=state.cache.owns_mesh(id)||server.get_path(id).is_some_and(|p|VerifiedOwnerTreeBank::known_path(p.path())),
        AssetEvent::Removed{id}=>changed|=state.cache.owns_mesh(id),_=>{},}}
    for ev in images.read(){if let AssetEvent::Modified{id}=*ev{changed|=server.get_path(id).is_some_and(|p|VerifiedOwnerTreeBank::known_path(p.path()));}}
    if changed {bank.invalidate();state.bound_world=None;state.instances.clear();state.read=None;warn!("HD owner tree asset changed: explicit fresh verified session required");}
}
fn arc(a:DVec3,b:DVec3,r:f64)->f64{a.cross(b).length().atan2(a.dot(b))*r}
fn same_pose(a:DecorBodyPose,b:DecorBodyPose)->bool{a.origin==b.origin&&a.x==b.x&&a.y==b.y&&a.z==b.z&&a.scale==b.scale}
fn same_transform(a:&Transform,b:&Transform)->bool{
    a.translation.is_finite()&&a.rotation.is_finite()&&a.scale.is_finite()&&b.translation.is_finite()&&b.rotation.is_finite()&&b.scale.is_finite()
        &&a.translation.distance_squared(b.translation)<=1e-6&&(a.scale-b.scale).abs().max_element()<=1e-5&&a.rotation.dot(b.rotation).abs()>=1.-1e-6
}
fn visible(world:&World,e:Entity)->bool{world.get::<Visibility>(e)!=Some(&Visibility::Hidden)&&world.get::<InheritedVisibility>(e).is_some_and(|v|v.get())}
// Actual measured unscaled woody horizontal extent; true body-space radial
// denominator includes the lowest measured Y. No tall-tree full sphere or
// guessed circle becomes a blocker. Actual narrow collision is always BVH.
fn extent(f:&MeasuredFamily,scale:f64,ground_radius:f64,radius:f64)->Option<f64>{
    let x=f64::from(f.min[0].abs().max(f.max[0].abs()));let z=f64::from(f.min[2].abs().max(f.max[2].abs()));
    let radial=ground_radius+f64::from(f.min[1]).min(0.)*scale-PAD_M;
    let h=x.hypot(z)*scale+PAD_M;
    if !radial.is_finite()||radial<=0.||!h.is_finite()||!scale.is_finite()||scale<=0.||!radius.is_finite()||radius<=0.{return None;}
    Some(radius*h.atan2(radial))
}
// Exact frozen model bounds and radial upright original tree anchor. The
// horizontal component contributes to the outer radial bound; the inner
// bound is conservative even for root wood below the model origin.
fn radial_bounds(f:&MeasuredFamily,scale:f64,ground_radius:f64)->Option<[f64;2]>{
    let x=f64::from(f.min[0].abs().max(f.max[0].abs()))*scale;
    let z=f64::from(f.min[2].abs().max(f.max[2].abs()))*scale;
    let low=ground_radius+f64::from(f.min[1]).min(0.)*scale-PAD_M;
    let high=(ground_radius+f64::from(f.max[1]).max(0.)*scale).hypot(x.hypot(z))+PAD_M;
    (scale.is_finite()&&scale>0.&&low.is_finite()&&high.is_finite()&&low>0.&&high>=low).then_some([low,high])
}
fn shape_matches(shape:&OwnerTreeSurface,f:&MeasuredFamily)->bool{
    let b=shape.actual_bounds();let i=shape.inventory;
    shape.stem==f.stem&&b.min.to_array()==f.min&&b.max.to_array()==f.max
        &&i.vertices==f.vertices&&i.source_triangles==f.triangles&&shape.triangles().len()==f.triangles&&i.meshes==f.meshes&&i.zero_area_triangles==0
}
fn published_pose(world:&World,bridge:&GlobalDecorBridge,id:DecorId,anchor:VegetationAnchor,frame:LocalFrame,
    previous:Option<&InstanceWitness>)->Option<(Entity,Entity,DecorBodyPose,OwnerTreePose)> {
    let p=bridge.decor().presence(id)?;
    if p.visible!=Some(DecorLod::Lod0){return None;}
    let root=p.root;let scene=p.active_main?;let slot=world.get::<ChildOf>(scene)?.parent();
    if world.get::<DecorIdentity>(root)?.0!=id||world.get::<DecorCurrentLod>(root)?.0!=DecorLod::Lod0
        ||world.get::<DecorBaseSlot>(slot)?.0!=id||world.get::<ChildOf>(slot)?.parent()!=root||world.get::<ChildOf>(root).is_some()
        ||world.get::<Transform>(slot)!=Some(&Transform::IDENTITY)||world.get::<Transform>(scene)!=Some(&Transform::IDENTITY)
        ||![root,slot,scene].iter().all(|&e|visible(world,e)){return None;}
    let d=world.get::<DecorScene>(scene)?;
    if d.id!=id||d.frost||d.lod!=DecorLod::Lod0{return None;}
    let pose=*world.get::<DecorBodyPose>(root)?;
    let expected=if let Some(w)=previous.filter(|w|w.anchor==anchor&&w.root==root){w.pose}
        else{let terrain=&world.get_resource::<WorldView>()?.terrain;DecorBodyPose::plant(&anchor,terrain).ok()?};
    if !same_pose(pose,expected)||pose.scale.min_element()!=pose.scale.max_element(){return None;}
    let actual=pose.transform(frame);
    if !same_transform(world.get::<Transform>(root)?,&actual)||![root,slot,scene].iter().all(|&e|
        world.get::<GlobalTransform>(e).is_some_and(|t|same_transform(&t.compute_transform(),&actual))){return None;}
    let owner_pose=OwnerTreePose::new(pose.origin,pose.x,pose.y,pose.z,f64::from(pose.scale.x)).ok()?;
    Some((root,scene,pose,owner_pose))
}
fn prepare_inner(world:&World,state:&mut NativeOwnerTreeCollision)->Option<NearRead>{
    let bank=world.get_resource::<VerifiedOwnerTreeBank>()?;if bank.profile_tag()!=Some(state.bank_tag){return None;}
    let identity=state.bound_world?;let play=world.get_resource::<NativeSessionPlay>()?;
    if play.bridge.scene_world_identity()!=Some(identity)||play.bridge.role()!=SessionRole::Solo||play.normal_tree_tag!=Some(state.bank_tag)
        ||play.bridge.hd_sandbox_world().is_some()&&(play.bridge.hd_sandbox_tree_profile_tag()!=Some(state.bank_tag)||world.contains_resource::<global_extended_owner::ExtendedSessionOwner>())
        ||!play.history_ready||!play.snow_ready||play.fatal_visual{return None;}
    if let Some(fleet)=world.get_resource::<fleet::Fleet>().filter(|f|f.seated()){
        // Only a genuinely attached explicit selected Solo HD Fleet may
        // replace the on-foot observer. A foreign/old/guest seat cannot
        // obtain this existing verified tree prefix.
        if !native_fleet::hd_seat_observer_ready(world,play,fleet,identity){return None;}
    }
    let bridge=world.get_resource::<GlobalDecorBridge>()?;let view=bridge.status().view?;
    let pilot=world.get_resource::<Pilot>()?;let direction=pilot.dir.try_normalize().filter(|v|v.is_finite())?;
    if pilot.frame!=view.frame||direction.distance_squared(view.observer)>1e-20{return None;}
    let world_view=world.get_resource::<WorldView>()?;if world_view.center.is_none(){return None;}
    let cover=bridge.decor().owner_tree_lod0_cover_m(view.observer)?;
    if !bridge.local_ready_current(world,view.observer,view.frame,cover){return None;}
    let radius=world_view.terrain.radius_m();let lowest_ground=radius+world_view.terrain.settings().elevation_bounds_m().0;
    let highest_ground=radius+world_view.terrain.settings().elevation_bounds_m().1;
    let (max_tree_extent,max_tree_radius)=bank.families()?.iter().try_fold((0_f64,0_f64),|(extent_max,radius_max),f|{
        let cap=f64::from(approved_species().find(|s|s.stem==f.stem)?.scale_cap);
        Some((extent_max.max(extent(f,cap,lowest_ground,radius)?),radius_max.max(radial_bounds(f,cap,highest_ground)?[1])))
    })?;
    if cover<=max_tree_extent+0.30{return None;}
    let mut entries=Vec::new();let mut keep=BTreeSet::new();
    for resident in bridge.decor().residents(){
        let DecorAnchor::Vegetation(anchor)=&resident.anchor else{continue;};let anchor=*anchor;
        let species=nature_species(&anchor);let Some(f)=bank.family(species.stem)else{
            if species.stem.starts_with("trees/")||species.stem.starts_with("conifers/"){return None;}continue;
        };
        if !anchor.direction.is_finite()||(anchor.direction.length_squared()-1.).abs()>1e-8||!anchor.ground_position.is_finite()||!anchor.scale_hint.is_finite(){return None;}
        if arc(view.observer,anchor.direction,radius)>=cover{continue;}
        let scale=f64::from((anchor.scale_hint as f32).min(species.scale_cap));
        let row_extent=extent(f,scale,anchor.ground_position.length(),radius)?;
        let row_radial=radial_bounds(f,scale,anchor.ground_position.length())?;
        if entries.len()>=MAX_NEAR_TREES{return None;}
        let id=resident.id();let mut confirmed=None;
        if let Some((root,scene,pose,owner_pose))=published_pose(world,bridge,id,anchor,view.frame,state.instances.get(&id)){
            let existing=state.instances.get(&id).is_some_and(|w|w.root==root&&w.scene==scene&&w.anchor==anchor&&same_pose(w.pose,pose)&&w.wood.still_current(world,f.stem));
            if !existing {
                state.instances.remove(&id);
                let file=surface::runtime_lod0(f.stem).ok()?;
                if bank.unchanged_file(Path::new(&file)){
                    if let Ok(wood)=state.cache.verify_published(world,scene,f.stem,state.bank_tag){
                        state.instances.insert(id,InstanceWitness{anchor,pose,root,scene,wood});
                    }
                }
            }
            if state.instances.get(&id).is_some_and(|w|w.root==root&&w.scene==scene)
                &&state.cache.get(f.stem).is_some_and(|s|shape_matches(s,f)){
                keep.insert(id);confirmed=Some(owner_pose);
            }
        }
        // Missing/pending/foreign actual published LOD0 never turns into a
        // clear hit. The future query denies physically possible overlap only.
        entries.push(NearTree{stem:f.stem,direction:anchor.direction,extent_m:row_extent,radial_m:row_radial,pose:confirmed});
    }
    state.instances.retain(|id,_|keep.contains(id));
    Some(NearRead{world:identity,view,radius_m:radius,cover_m:cover,max_tree_extent_m:max_tree_extent,max_tree_radius_m:max_tree_radius,trees:entries})
}
fn prepare_read(world:&mut World){
    world.resource_scope(|world,mut state:Mut<NativeOwnerTreeCollision>|{
        state.read=None;state.read=prepare_inner(world,&mut state);
        if state.read.is_none(){state.instances.clear();}
    });
}
/// Conservative bound on the actual candidate body-axis interpolation.
/// `r(t)u(t)` (radial linear interpolation + minor great-circle direction)
/// differs from its chord by at most R_max*theta^2/8 plus the radial-direction
/// cross term. The existing actual jump integrator can reverse its vertical
/// velocity within one substep; g*h^2/8 covers that parabolic deviation even
/// when its endpoints coincide. No new physics or motion: this is only an
/// upper bound on the existing candidate query. Coincident stationary stance
/// reads intentionally get the same submillimetre conservative allowance.
pub(super) fn curve_margin(from:DVec3,to:DVec3,height_m:f64,settings:&MovementSettings)->Option<f64>{
    if !from.is_finite()||!to.is_finite()||!height_m.is_finite()||height_m<=0.
        ||!settings.gravity_m_s2.is_finite()||settings.gravity_m_s2<=0.
        ||!settings.max_substep_s.is_finite()||settings.max_substep_s<=0.{return None;}
    let (a,b)=(from.try_normalize()?,to.try_normalize()?);
    let (r0,r1)=(from.length(),to.length());
    if !r0.is_finite()||!r1.is_finite()||r0<=0.||r1<=0.{return None;}
    let theta=a.cross(b).length().atan2(a.dot(b));
    let arc=(r0.max(r1)+height_m)*theta*theta/8.;
    let radial=(r1-r0).abs()*(theta*0.5).sin()*0.5;
    let vertical=settings.gravity_m_s2*settings.max_substep_s*settings.max_substep_s/8.;
    let margin=arc+radial+vertical+0.00001;
    (margin.is_finite()&&(0. ..=MAX_CURVE_MARGIN_M).contains(&margin)).then_some(margin)
}
impl NativeOwnerTreeCollision {
    /// Cheap exact previous-publication readiness. A current complete prefix
    /// read may contain an unavailable *specific* near tree; sweep_foot must
    /// still test each candidate and deny possible overlap with that row.
    /// Asset change invalidation clears both binding/read before dispatch.
    pub(super) fn read_ready(&self,world:WorldIdentity,view:DecorBridgeView)->bool{
        self.bound_world==Some(world)&&self.read.as_ref().is_some_and(|r|r.world==world&&r.view==view)
    }
    /// One conservative, already swept original vehicle enclosure, against
    /// exactly the same current real tree surface inventory. A broad possible
    /// overlap is only a query/budget gate; actual triangle SAT decides the
    /// physical enclosure block. True high flight clears the measured radial
    /// maximum without using an arbitrary old height or tree circle.
    fn vehicle_box(&self,read:&NearRead,body:BodyTreeBox,budget:&mut OwnerTreeVehicleBudget)->OwnerTreeFootRead{
        use OwnerTreeFootRead as R;
        if !body.valid(){return R::Invalid;}
        let Some(direction)=body.center.try_normalize()else{return R::Invalid;};
        // Bound each corner's radial projection and tangential extent in the
        // actual body frame. The lower radial projection permits high flight
        // even for wide wings without extending their height by the wingspan.
        let (mut vertical,mut horizontal)=(0_f64,0_f64);
        for x in [-body.half.x,body.half.x]{for y in [-body.half.y,body.half.y]{for z in [-body.half.z,body.half.z]{
            let d=body.axes[0]*x+body.axes[1]*y+body.axes[2]*z;
            let radial=d.dot(direction);vertical=vertical.max(radial.abs());horizontal=horizontal.max((d-direction*radial).length());
        }}}
        let low=body.center.length()-vertical-PAD_M;
        let high=(body.center.length()+vertical).hypot(horizontal)+PAD_M;
        if !low.is_finite()||low<=0.||!high.is_finite()||!horizontal.is_finite(){return R::Invalid;}
        if low>read.max_tree_radius_m{return R::Clear;}
        let body_extent=read.radius_m*(horizontal+PAD_M).atan2(low);
        let reach=arc(read.view.observer,direction,read.radius_m)+body_extent+read.max_tree_extent_m;
        if !reach.is_finite()||reach>=read.cover_m{return R::Unavailable;}
        for tree in &read.trees{
            if low>tree.radial_m[1]||high<tree.radial_m[0]
                ||arc(tree.direction,direction,read.radius_m)>tree.extent_m+body_extent{continue;}
            if budget.full(){return R::BudgetExceeded;}
            let Some(pose)=tree.pose else{return R::Unavailable;};
            let Some(shape)=self.cache.get(tree.stem)else{return R::Unavailable;};
            budget.queries+=1;
            let remaining=[8192-budget.nodes,8192-budget.triangles,65536-budget.intervals];
            let Ok(result)=shape.envelope_body(pose,body,remaining)else{return R::Invalid;};
            budget.nodes=budget.nodes.saturating_add(result.visited_nodes);
            budget.triangles=budget.triangles.saturating_add(result.tested_triangles);
            budget.intervals=budget.intervals.saturating_add(result.interval_tests);
            if budget.nodes>8192||budget.triangles>8192||budget.intervals>65536{return R::BudgetExceeded;}
            match result.status {
                SurfaceSweepStatus::Clear=>{},SurfaceSweepStatus::Contact|SurfaceSweepStatus::ConservativeBlocked=>return R::ConservativeBlocked,
                SurfaceSweepStatus::BudgetExceeded=>return R::BudgetExceeded,SurfaceSweepStatus::Invalid=>return R::Invalid,
            }
        }
        R::Clear
    }
    pub(super) fn sweep_vehicle(&self,world:WorldIdentity,view:DecorBridgeView,hull:&OwnerTreeVehicleSweep,
        budget:&mut OwnerTreeVehicleBudget)->OwnerTreeFootRead {
        use OwnerTreeFootRead as R;
        if !self.read_ready(world,view){return R::Unavailable;}
        let Some(read)=self.read.as_ref()else{return R::Unavailable;};
        // The entire original resting body is covered by the cells. Refine
        // broad overlap/unknown only by positively proving every smaller
        // swept box; never skip an unavailable possible actual wood surface.
        match self.vehicle_box(read,hull.broad,budget){
            R::Clear=>{},R::ConservativeBlocked|R::Unavailable=>{
                for &cell in &hull.body_cells{
                    let result=self.vehicle_box(read,cell,budget);if result.blocked(){return result;}
                }
            }
            R::Contact=>return R::ConservativeBlocked,
            result=>return result,
        }
        // Articulated real roof metal and steerable wheels may extend
        // beyond the resting box. Each has its own actual measured witness.
        for &part in &hull.appendages{
            let result=self.vehicle_box(read,part,budget);if result.blocked(){return result;}
        }
        R::Clear
    }
    /// Real next movement owner provides the exact accepted candidate's from/to
    /// feet and current body height, radius and proved curvature bound. Read
    /// must match the current preceding published bridge view and actual world.
    /// The caller must distinguish Unavailable from physical Contact, and
    /// never combine HD with the historical woody circle fallback.
    pub(super) fn sweep_foot(&self,world:WorldIdentity,view:DecorBridgeView,from:DVec3,to:DVec3,height_m:f64,radius_m:f64,curve_margin_m:f64)->OwnerTreeFootRead{
        use OwnerTreeFootRead as R;
        if !self.read_ready(world,view){return R::Unavailable;}
        let Some(read)=self.read.as_ref()else{return R::Unavailable;};
        if !from.is_finite()||!to.is_finite()||!height_m.is_finite()||!radius_m.is_finite()||radius_m<=0.||height_m<2.*radius_m
            ||!curve_margin_m.is_finite()||!(0. ..=MAX_CURVE_MARGIN_M).contains(&curve_margin_m){return R::Invalid;}
        let (Some(a),Some(b))=(from.try_normalize(),to.try_normalize())else{return R::Invalid;};
        let radial=from.length().min(to.length())-radius_m-curve_margin_m-PAD_M;
        if !radial.is_finite()||radial<=0.{return R::Invalid;}
        let body_extent=read.radius_m*(radius_m+curve_margin_m+PAD_M).atan2(radial);
        let motion=arc(a,b,read.radius_m);
        // Strict coverage over entire possible swept path, not endpoints
        // alone. Any omitted/non-LOD0 tree outside the cover cannot touch it.
        let reach=arc(read.view.observer,a,read.radius_m).max(arc(read.view.observer,b,read.radius_m))+motion+body_extent+read.max_tree_extent_m;
        if !reach.is_finite()||reach>=read.cover_m{return R::Unavailable;}
        let (mut queried,mut nodes,mut triangles,mut intervals)=(0usize,0usize,0usize,0usize);
        let mut uncertain=false;
        for tree in &read.trees{
            let lower=arc(tree.direction,a,read.radius_m).min(arc(tree.direction,b,read.radius_m))-motion;
            if lower>tree.extent_m+body_extent{continue;}
            queried+=1;if queried>MAX_QUERIED_TREES{return R::BudgetExceeded;}
            let Some(pose)=tree.pose else{return R::Unavailable;};
            let Some(shape)=self.cache.get(tree.stem)else{return R::Unavailable;};
            let Ok(result)=shape.sweep_body(pose,from,to,height_m,radius_m,curve_margin_m)else{return R::Invalid;};
            nodes=nodes.saturating_add(result.visited_nodes);triangles=triangles.saturating_add(result.tested_triangles);intervals=intervals.saturating_add(result.interval_tests);
            if nodes>8192||triangles>8192||intervals>65536{return R::BudgetExceeded;}
            match result.status{SurfaceSweepStatus::Clear=>{},SurfaceSweepStatus::Contact=>return R::Contact,
                SurfaceSweepStatus::ConservativeBlocked=>uncertain=true,SurfaceSweepStatus::BudgetExceeded=>return R::BudgetExceeded,SurfaceSweepStatus::Invalid=>return R::Invalid}
        }
        if uncertain{R::ConservativeBlocked}else{R::Clear}
    }
}
