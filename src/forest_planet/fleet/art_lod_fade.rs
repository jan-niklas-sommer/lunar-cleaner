//! E256 optional whole-original parked Fleet LOD visual lease. The new Rig
//! is already canonical. A retained old root can only be an Ignore/no-shadow
//! copy of its previously verified original scene, never a second chassis.
use super::*;
use bevy::{camera::{primitives::Aabb,visibility::{RenderLayers,VisibilityRange}},
    core_pipeline::prepass::DeferredPrepass,gltf::GltfMaterialName,material::OpaqueRendererMethod};
use std::collections::BTreeMap;

const MIN_FAR_M:f32=50.;
const MAX_PAIR_MESHES:usize=130;
const MAX_OLD_MESHES:usize=69;
type BodyKey=(usize,DVec3,DVec3,f64);
#[derive(Component)]
pub(in crate::fleet) struct RetiredRig(Seal);
#[derive(Component,Clone,PartialEq)]
struct RangeLease{old:Entity,new:Entity,mesh:AssetId<Mesh>,outgoing:bool,range:VisibilityRange}
#[derive(Clone,Copy,PartialEq)]
struct FrameKey{world:replica::WorldIdentity,source:u64,marks:global_object_frost::ObjectPresentationStamp,
    generation:u64,camera:Entity,quality:CozyQuality}
struct Pair{old:Entity,new:Entity,old_key:OwnedArt,new_key:OwnedArt,body:BodyKey,key:Option<FrameKey>,
    started:Option<f64>,ranges:BTreeMap<Entity,RangeLease>}
#[derive(Resource,Default)]
struct State{pair:Option<Pair>}
struct Current{key:FrameKey,read:Read,body:BodyKey,eye:Vec3,safe_m:f32,now:f64}

pub(in crate::fleet) fn install(app:&mut App){app.init_resource::<State>();}
fn parked(world:&World)->Option<BodyKey>{
    let fleet=world.get_resource::<Fleet>()?;
    if fleet.hd_wood_world().is_none()||fleet.driven||fleet.menu||fleet.charging||fleet.recall!=0.
        ||fleet.speed!=0.||fleet.steer!=0.||fleet.altitude!=0.||fleet.work.active||fleet.work.carry!=0.
        ||!fleet.work.pending.is_empty()||!fleet.work.contacts.is_empty(){return None;}
    fleet.wood_pose_key()
}
fn stock_meshes(world:&World,root:Entity,key:OwnedArt,seal:&Seal)->Option<Vec<(Entity,AssetId<Mesh>)>>{
    let (_,expected)=expected(key)?;
    let materials=world.get_resource::<Assets<StandardMaterial>>()?;
    let meshes=world.get_resource::<Assets<Mesh>>()?;
    let mut rows=Vec::with_capacity(expected);let mut glass=0usize;
    for row in &seal.nodes{
        let Some((mesh,original))=row.mesh else{continue;};
        let e=row.entity;
        if rows.len()>=expected||mesh_material(world,e)!=Some(Some((mesh,original)))||meshes.get(mesh).is_none()
            ||!crate::native_visuals::fleet_original_material_current(world,root,key.tier,key.lod,e,mesh,original){return None;}
        let material=materials.get(original)?;
        let name=world.get::<GltfMaterialName>(e)?.0.as_str();
        if material.opaque_render_method==OpaqueRendererMethod::Deferred||material.unlit
            ||material.specular_transmission!=0.||material.diffuse_transmission!=0.{return None;}
        match material.alpha_mode{
            AlphaMode::Opaque if name!="Glass"=>{},
            AlphaMode::Blend if name=="Glass"=>{glass+=1;},
            _=>return None,
        }
        rows.push((e,mesh));
    }
    // Every original GLB header has exactly one BLEND Glass primitive. The
    // standard PBR fragment calls the same visibility_range_dither before
    // its blend/alpha path. Never fade only the opaque portion or a WearMaterial.
    (rows.len()==expected&&glass==1).then_some(rows)
}
/// Called only at the successful canonical Phase 1 publication, after both
/// originals have received the same existing local mechanical joint sample.
/// Retain the old complete scene hidden for one real late admission at most.
pub(super) fn retire_original(world:&mut World,new:Entity,new_key:OwnedArt,new_seal:&Seal){
    if !world.contains_resource::<State>()||world.get_resource::<NativeVisualRig>().is_none_or(|v|v.options.quality==CozyQuality::Low){return;}
    let Some(body)=parked(world)else{return;};
    let Some(read)=super::current(world)else{return;};
    if !same_owner(new_key,&read)||read.distance<f64::from(MIN_FAR_M){return;}
    // A previous lease must be restored before any subsequent request.
    clear(world);
    let candidate=(||{
        let mut candidates=roots(world).into_iter().filter(|(root,_)|world.get::<Rig>(*root).is_some());
        let (old,old_key)=candidates.next()?;
        if candidates.next().is_some()||old==new||!same_owner(old_key,&read)||old_key==new_key{return None;}
        let asset=source(world,old_key,true)?;
        let seal=&world.get::<ActiveRigSeal>(old)?.0;
        if !seal_current(world,old,old_key,&asset,seal,false){return None;}
        let old_mesh=stock_meshes(world,old,old_key,seal)?;
        let new_mesh=stock_meshes(world,new,new_key,new_seal)?;
        if old_mesh.len()>MAX_OLD_MESHES||old_mesh.len()+new_mesh.len()>MAX_PAIR_MESHES{return None;}
        Some((old,old_key))
    })();
    let Some((old,old_key))=candidate else{return;};
    let Some(ActiveRigSeal(seal))=world.entity_mut(old).take::<ActiveRigSeal>()else{return;};
    // Remove *all* old physics/seat/heat/shadow entry points before any old
    // visual lease can become visible. The same canonical Fleet is untouched.
    world.entity_mut(old).remove::<(Rig,SolidSceneRoot)>()
        .insert((Visibility::Hidden,InheritedVisibility::HIDDEN));
    for row in &seal.nodes{
        let mut e=world.entity_mut(row.entity);e.insert(InheritedVisibility::HIDDEN);
        if row.mesh.is_some(){e.insert((SceneContactTag::Ignore,NotShadowCaster));}
    }
    world.entity_mut(old).insert(RetiredRig(seal));
    world.resource_mut::<State>().pair=Some(Pair{old,new,old_key,new_key,body,key:None,started:None,ranges:BTreeMap::new()});
}
fn reset_pair(world:&mut World,pair:Pair){
    for (entity,lease) in pair.ranges{
        let Ok(mut e)=world.get_entity_mut(entity)else{continue;};
        if e.get::<RangeLease>()==Some(&lease){
            // Exact lease even if the same entity has since acquired a new mesh.
            // Never remove a separately replaced range from a foreign owner.
            if e.get::<VisibilityRange>()==Some(&lease.range){
                e.remove::<VisibilityRange>();
                // The native shader key changes on insert/remove, not on a phase
                // update. Mark the component, never the shared material asset.
                if let Some(mut m)=e.get_mut::<MeshMaterial3d<StandardMaterial>>(){m.set_changed();}
            }
            e.remove::<RangeLease>();
        }
    }
    drop_root(world,pair.old);
}
pub(super) fn clear(world:&mut World){
    let pair=world.get_resource_mut::<State>().and_then(|mut s|s.pair.take());
    if let Some(pair)=pair{reset_pair(world,pair);}
    let orphaned=world.try_query_filtered::<Entity,With<RetiredRig>>().map(|mut q|q.iter(world).collect::<Vec<_>>()).unwrap_or_default();
    for root in orphaned{drop_root(world,root);}
}
pub(super) fn retain_only(world:&mut World,canonical:Option<Entity>){
    if world.get_resource::<State>().and_then(|s|s.pair.as_ref()).is_some_and(|p|Some(p.new)!=canonical){clear(world);}
}
/// Existing Update pose rebase, before the next same Motion sample. A seated
/// or otherwise moving/working/foreign body cannot animate an old visual.
pub(super) fn early(world:&mut World,read:&Read){
    let old=(||{
        let pair=world.get_resource::<State>()?.pair.as_ref()?;
        if !same_owner(pair.old_key,read)||!same_owner(pair.new_key,read)||parked(world)!=Some(pair.body)
            ||read.distance<f64::from(MIN_FAR_M)||world.get::<RetiredRig>(pair.old).is_none()
            ||world.get::<Rig>(pair.new).is_none()||source(world,pair.old_key,false).is_none(){return None;}
        Some(pair.old)
    })();
    if let Some(old)=old{set_root_pose(world,old,read.pose);}
    else{clear(world);}
}

/// Real current single native camera, confirmed owner and exact current HD
/// foot/parked body. Never use a guessed camera or the old frame's proof.
fn current(world:&mut World)->Option<Current>{
    let read=super::current(world)?;let body=parked(world)?;
    if read.distance<f64::from(MIN_FAR_M){return None;}
    {let mut q=world.query_filtered::<&Window,With<PrimaryWindow>>();if !q.single(world).ok()?.focused{return None;}}
    let (camera,eye)={
        let mut q=world.query_filtered::<(Entity,&Camera,&Projection,&GlobalTransform,Has<GlobalCamera>,Option<&RenderLayers>,Has<DeferredPrepass>),With<Camera3d>>();
        let mut active=q.iter(world).filter(|(_,c,..)|c.is_active);let (e,c,p,t,native,layers,deferred)=active.next()?;
        if active.next().is_some()||!native||deferred||!matches!(p,Projection::Perspective(_))
            ||layers.is_some_and(|l|!l.intersects(&RenderLayers::layer(0)))||c.physical_viewport_size().is_none_or(|v|v.min_element()==0){return None;}
        (e,t.translation())
    };
    let play=world.get_resource::<NativeSessionPlay>()?;let pilot=world.get_resource::<Pilot>()?;
    let view=world.get_resource::<WorldView>()?;let stream=world.get_resource::<GlobalStreamRender>()?;
    let decor=world.get_resource::<GlobalDecorBridge>()?;let fleet=world.get_resource::<Fleet>()?;
    let owner=world.get_resource::<global_extended_owner::ExtendedSessionOwner>()?;
    let gate=world.get_resource::<native_fleet::NativeFleetFrame>()?;
    let bank=world.get_resource::<global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>()?;
    let book=world.get_resource::<cozy_menu::FieldState>()?;
    let generation=world.get_resource::<native_visuals::NativeVisualSession>()?.fleet_visual_generation()?;
    let quality=world.get_resource::<NativeVisualRig>()?.options.quality;
    let marks=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    let source=play.bridge.source_sequence()?;let confirmed_time=play.bridge.confirmed_world_time()?;
    if quality==CozyQuality::Low||!book.is_hidden()||book.quiet||play.shop||play.fatal_visual
        ||play.bridge.role()!=SessionRole::Solo||play.bridge.station_solo_world()!=Some(read.world)||play.bridge.station_solo_pending()
        ||play.bridge.extended_active_frame().is_some()||play.bridge.fault().is_some()||owner.fault().is_some()
        ||owner.station_activation_pending()||owner.world_identity()!=read.world||play.normal_tree_tag.is_none()
        ||!play.history_ready||!play.snow_ready||!stream.observers_ready()||stream.stats().last_error.is_some()
        ||stream.frame()!=pilot.frame||view.center!=Some(pilot.dir)||play.object_scene_frame!=Some(pilot.frame)
        ||play.object_stamp!=Some(marks)||play.object_guest_session.is_some()||!play.bridge.runtime().movement().grounded()
        ||world.get_resource::<native_interface::NativeMapFrame>()?.blocks_input()
        ||owner.jetpack_thrust().is_some_and(|v|!v.is_finite()||v!=0.)
        ||!crate::normal_body_current(play,pilot,stream,Some(decor),world.get_resource::<VerifiedOwnerTreeBank>(),
            world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>(),Some(gate),Some(fleet),Some(bank),
            world.get_resource::<native_fleet::NativeFleetOriginals>()){return None;}
    // Autonomous heat could otherwise be within the parked body's actual
    // source geometry even though the observer's own tool is far away.
    if let Some(industry)=owner.industry(){
        if industry.faulted()||industry.last_tick()!=Some(confirmed_time.confirmed_frame)||!industry.robots().robots().is_empty(){return None;}
    }else if owner.combined_station_industry_enabled(){return None;}
    if world.get_resource::<native_robots::RobotPresentation>().is_some_and(|r|r.has_rows()){return None;}
    let body_eye=DVec3::from_array(play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?.camera_origin);
    if !eye.is_finite()||!body_eye.is_finite()||pilot.frame.local_to_body(eye.as_dvec3()).distance(body_eye)>0.05{return None;}
    let economy=play.bridge.economy()?;let mut max_reach=0f32;
    for (i,t) in economy.tools().iter().enumerate(){
        if !economy.is_owned(i){continue;}
        if !t.supported||!matches!(&t.effect,preview_economy::ForestHeatEffect::Direct){return None;}
        let (terms,_)=economy.server_pulse_profile(i)?;
        if !terms.reach_m.is_finite()||terms.reach_m<0.||!terms.radius_m.is_finite()||terms.radius_m<=0.{return None;}
        max_reach=max_reach.max(terms.reach_m+2.*terms.radius_m);
    }
    let safe_m=(max_reach+6.).max(MIN_FAR_M);let now=world.get_resource::<Time>()?.elapsed_secs_f64();
    if !safe_m.is_finite()||!now.is_finite(){return None;}
    Some(Current{key:FrameKey{world:read.world,source,marks,generation,camera,quality},read,body,eye,safe_m,now})
}
fn visible(world:&World,e:Entity,expected:bool)->bool{
    world.get::<InheritedVisibility>(e).is_some_and(|v|v.get()==expected)
}
fn current_transform(world:&World,e:Entity,parent:Entity)->bool{
    let (Some(t),Some(gt),Some(p))=(world.get::<Transform>(e),world.get::<GlobalTransform>(e),world.get::<GlobalTransform>(parent))else{return false;};
    crate::native_homebase::propagated_affine_matches(gt.affine(),p.mul_transform(*t).affine())
}
fn outside(world:&World,e:Entity,c:&Current)->bool{
    let (Some(a),Some(t))=(world.get::<Aabb>(e),world.get::<GlobalTransform>(e))else{return false;};
    let m=t.affine();let h=a.half_extents;
    if !m.is_finite()||!a.center.is_finite()||!h.is_finite()||h.min_element()<0.{return false;}
    let center=m.transform_point3(a.center.into());
    let radius=m.matrix3.x_axis.length()*h.x+m.matrix3.y_axis.length()*h.y+m.matrix3.z_axis.length()*h.z;
    radius.is_finite()&&center.distance(c.eye)-radius>c.safe_m
}
fn exact_layer(world:&World,e:Entity)->bool{world.get::<RenderLayers>(e).is_none_or(|v|v==&RenderLayers::layer(0))}
fn actual_scene(world:&World,root:Entity,key:OwnedArt,seal:&Seal,c:&Current,old:bool,shown:bool)->Option<Vec<(Entity,AssetId<Mesh>)>>{
    let (count,_)=expected(key)?;let asset=source(world,key,false)?;
    let spawner=world.get_resource::<WorldInstanceSpawner>()?;
    if !same_owner(key,&c.read)||seal.scene!=asset.0.id()||seal.nodes.len()!=count||!root_source_current(world,root,&asset)
        ||world.get::<WorldInstance>(root).is_none_or(|id|**id!=seal.instance)||!spawner.instance_is_ready(seal.instance)
        ||world.get::<Visibility>(root)!=Some(&if shown{Visibility::Inherited}else{Visibility::Hidden})||!visible(world,root,shown)
        ||!exact_layer(world,root)||!crate::native_fleet::same_rig_transform(world.get::<Transform>(root)?,&c.read.pose)
        ||!crate::native_homebase::propagated_affine_matches(world.get::<GlobalTransform>(root)?.affine(),c.read.pose.compute_affine()){return None;}
    if old{
        if world.get::<Rig>(root).is_some()||world.get::<SolidSceneRoot>(root).is_some()||world.get::<RetiredRig>(root).is_none(){return None;}
    }else if world.get::<Rig>(root).is_none_or(|r|r.0!=key.tier||r.1!=key.lod)||world.get::<SolidSceneRoot>(root).is_none(){return None;}
    // The full previously sealed concrete instance, no foreign new child.
    let actual:BTreeSet<_>=spawner.iter_instance_entities(seal.instance).take(MAX_NODES+1).collect();
    let wanted:BTreeSet<_>=seal.nodes.iter().map(|r|r.entity).collect();
    if actual!=wanted||actual.len()!=count{return None;}
    let mut counts=BTreeMap::<Entity,usize>::new();
    for row in &seal.nodes{*counts.entry(row.parent).or_default()+=1;}
    for e in std::iter::once(root).chain(seal.nodes.iter().map(|r|r.entity)){
        if world.get::<Children>(e).map_or(0,|v|v.len())!=counts.get(&e).copied().unwrap_or(0){return None;}
    }
    for row in &seal.nodes{
        let e=row.entity;
        if world.get::<ChildOf>(e).map(ChildOf::parent)!=Some(row.parent)||!neutral_node(world,e)
            ||world.get::<Visibility>(e)!=Some(&Visibility::Inherited)||!visible(world,e,shown)||!exact_layer(world,e)
            ||!current_transform(world,e,row.parent){return None;}
        if row.mesh.is_some(){
            if old{
                if world.get::<SceneContactTag>(e)!=Some(&SceneContactTag::Ignore)||world.get::<NotShadowCaster>(e).is_none(){return None;}
            }else if world.get::<SceneContactTag>(e)!=Some(&SceneContactTag::SolidBlocker){return None;}
            if !outside(world,e,c){return None;}
        }else if mesh_material(world,e)!=Some(None){return None;}
    }
    stock_meshes(world,root,key,seal)
}
fn joints_match(world:&World,old:&Seal,new:&Seal)->bool{
    fn rotations<'a>(world:&'a World,seal:&Seal)->Option<BTreeMap<&'a str,Quat>>{
        let mut joints=BTreeMap::new();
        for row in &seal.nodes{
            let name=world.get::<Name>(row.entity)?.as_str();
            if name.starts_with("Joint_"){
                let q=world.get::<Transform>(row.entity)?.rotation;
                if !q.is_finite()||joints.insert(name,q).is_some(){return None;}
            }
        }Some(joints)
    }
    let (Some(a),Some(b))=(rotations(world,old),rotations(world,new))else{return false;};
    !a.is_empty()&&a.len()==b.len()&&a.iter().all(|(n,q)|b.get(n).is_some_and(|p|q.dot(*p).abs()>=1.-1e-6))
}
/// Only an exact live entity/mesh/range in our current complete pair, never
/// a foreign mesh that happens to use an identical palette value.
pub(in crate::fleet) fn owns_range(world:&World,e:Entity,range:&VisibilityRange)->bool{
    let Some(pair)=world.get_resource::<State>().and_then(|s|s.pair.as_ref())else{return false;};
    let Some(lease)=pair.ranges.get(&e)else{return false;};
    lease.old==pair.old&&lease.new==pair.new&&&lease.range==range
        &&world.get::<VisibilityRange>(e)==Some(range)&&world.get::<RangeLease>(e)==Some(lease)
        &&world.get::<Mesh3d>(e).is_some_and(|mesh|mesh.0.id()==lease.mesh)
}
fn own_ranges_only(world:&mut World,pair:&Pair)->bool{
    let mut q=world.query::<(Entity,&VisibilityRange,Option<&RangeLease>)>();
    let mut count=0;
    for (e,range,lease) in q.iter(world){
        if lease.is_none()&&!pair.ranges.contains_key(&e)&&crate::native_visuals::fade_palette::other_known_range(world,e,range){continue;}
        count+=1;if count>pair.ranges.len(){return false;}
        if pair.ranges.get(&e).is_none_or(|l|lease!=Some(l)||range!=&l.range){return false;}
    }
    count==pair.ranges.len()
}
fn lease_ranges(world:&World,pair:&Pair,c:&Current,old:Vec<(Entity,AssetId<Mesh>)>,new:Vec<(Entity,AssetId<Mesh>)>,eased:f32)->Option<BTreeMap<Entity,RangeLease>>{
    if old.len()>MAX_OLD_MESHES||old.len()+new.len()>MAX_PAIR_MESHES{return None;}
    let mut leases=BTreeMap::new();
    for (outgoing,rows) in [(true,old),(false,new)]{
        for (e,mesh) in rows{
            let d=world.get::<GlobalTransform>(e)?.translation().distance(c.eye);
            let (out,inc)=crate::native_visuals::fade_palette::pair(d,eased)?;
            if !out.is_visible_at_all(d)||!inc.is_visible_at_all(d){return None;}
            let lease=RangeLease{old:pair.old,new:pair.new,mesh,outgoing,range:if outgoing{out}else{inc}};
            if leases.insert(e,lease).is_some(){return None;}
        }
    }
    Some(leases)
}
/// The already existing native post-propagation graphics schedule, after the
/// real terrain/decor and material owners. Only this one Fleet pair may use
/// ranges, and only while every primitive, both current root/joint poses and
/// the same actual owner/camera/foot proof still agree.
pub(in crate::fleet) fn synchronize(world:&mut World){
    let pair=world.get_resource_mut::<State>().and_then(|mut s|s.pair.take());
    let Some(mut pair)=pair else{return;};
    let Some(c)=current(world)else{reset_pair(world,pair);return;};
    if c.body!=pair.body||!same_owner(pair.old_key,&c.read)||!same_owner(pair.new_key,&c.read)
        ||pair.key.is_some_and(|k|k!=c.key)||!own_ranges_only(world,&pair){reset_pair(world,pair);return;}
    let started=*pair.started.get_or_insert(c.now);
    let Some(eased)=crate::native_visuals::fade_palette::clock::sample(started,c.now)else{reset_pair(world,pair);return;};
    let shown=pair.key.is_some();
    let proposed=(||{
        let old=&world.get::<RetiredRig>(pair.old)?.0;let new=&world.get::<ActiveRigSeal>(pair.new)?.0;
        if !joints_match(world,old,new){return None;}
        let old_meshes=actual_scene(world,pair.old,pair.old_key,old,&c,true,shown)?;
        let new_meshes=actual_scene(world,pair.new,pair.new_key,new,&c,false,true)?;
        let leases=lease_ranges(world,&pair,&c,old_meshes,new_meshes,eased)?;
        let old_nodes=if shown { Vec::new() } else { old.nodes.iter().map(|r|r.entity).collect::<Vec<_>>() };
        Some((leases,old_nodes))
    })();
    let Some((leases,old_nodes))=proposed else{reset_pair(world,pair);return;};
    if !pair.ranges.is_empty()&&(pair.ranges.len()!=leases.len()||pair.ranges.keys().ne(leases.keys())){reset_pair(world,pair);return;}
    // All reads preflighted. One exclusive commit; old remains Ignore and
    // NotShadowCaster. A stock Bayer complementary pair (including Glass),
    // no second current collider, shadow or audio anchor.
    for (&e,lease) in &leases{
        if world.get::<RangeLease>(e)!=Some(lease)||world.get::<VisibilityRange>(e)!=Some(&lease.range){
            let mut node=world.entity_mut(e);
            if !node.contains::<VisibilityRange>(){
                if let Some(mut m)=node.get_mut::<MeshMaterial3d<StandardMaterial>>(){m.set_changed();}
            }
            node.insert((lease.clone(),lease.range.clone()));
        }
    }
    if !shown{
        world.entity_mut(pair.old).insert((Visibility::Inherited,InheritedVisibility::VISIBLE));
        for e in old_nodes{world.entity_mut(e).insert(InheritedVisibility::VISIBLE);}
    }
    pair.ranges=leases;pair.key=Some(c.key);world.resource_mut::<State>().pair=Some(pair);
}

#[cfg(test)]
mod source_tests{
    use super::*;
    #[test]
    fn first_fleet_phase_keeps_incoming_cpu_shadow_range_admitted(){
        for d in [50.,56.,140.,330.,511.99,512.,1024.]{
            let (out,inc)=crate::native_visuals::fade_palette::pair(d,crate::native_visuals::fade_palette::clock::sample(0.,0.).unwrap()).unwrap();
            assert!(out.is_visible_at_all(d)&&inc.is_visible_at_all(d));
            assert_eq!(out.end_margin,inc.start_margin);
        }
        assert_eq!(MAX_OLD_MESHES+PRIMITIVES[2][1],MAX_PAIR_MESHES);
    }
}
