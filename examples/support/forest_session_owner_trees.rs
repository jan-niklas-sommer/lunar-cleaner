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
const MAX_NEAR_TREES:usize=96;
const MAX_QUERIED_TREES:usize=32;
const PAD_M:f64=0.003; // conservative f32/model-query uncertainty; not a collider radius
const MAX_CURVE_MARGIN_M:f64=0.002; // V3 measured sweep tolerance in world metres

struct NearTree {stem:&'static str,direction:DVec3,extent_m:f64,pose:Option<OwnerTreePose>}
struct NearRead {world:WorldIdentity,view:DecorBridgeView,radius_m:f64,cover_m:f64,max_tree_extent_m:f64,trees:Vec<NearTree>}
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
    if bank.profile_tag()!=Some(frozen_bank_tag)||!bank.matches_root(&play.root)||play.bridge.role()!=SessionRole::Solo
        ||play.bridge.extended_world_identity()!=Some(identity){return Err("owner tree candidate not bound to actual extended Solo world".into());}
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
    if play.bridge.extended_world_identity()!=Some(identity)||play.bridge.role()!=SessionRole::Solo||!play.history_ready||!play.snow_ready||play.fatal_visual{return None;}
    if world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()){return None;}
    let bridge=world.get_resource::<GlobalDecorBridge>()?;let view=bridge.status().view?;
    let pilot=world.get_resource::<Pilot>()?;let direction=pilot.dir.try_normalize().filter(|v|v.is_finite())?;
    if pilot.frame!=view.frame||direction.distance_squared(view.observer)>1e-20{return None;}
    let world_view=world.get_resource::<WorldView>()?;if world_view.center.is_none(){return None;}
    let cover=bridge.decor().owner_tree_lod0_cover_m(view.observer)?;
    if !bridge.local_ready_current(world,view.observer,view.frame,cover){return None;}
    let radius=world_view.terrain.radius_m();let lowest_ground=radius+world_view.terrain.settings().elevation_bounds_m().0;
    let max_tree_extent=bank.families()?.iter().try_fold(0_f64,|acc,f|{
        let cap=approved_species().find(|s|s.stem==f.stem)?.scale_cap;
        Some(acc.max(extent(f,f64::from(cap),lowest_ground,radius)?))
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
        let scale=(anchor.scale_hint as f32).min(species.scale_cap);let row_extent=extent(f,f64::from(scale),anchor.ground_position.length(),radius)?;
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
        entries.push(NearTree{stem:f.stem,direction:anchor.direction,extent_m:row_extent,pose:confirmed});
    }
    state.instances.retain(|id,_|keep.contains(id));
    Some(NearRead{world:identity,view,radius_m:radius,cover_m:cover,max_tree_extent_m:max_tree_extent,trees:entries})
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
