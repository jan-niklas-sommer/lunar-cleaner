//! E256 real bounded complementary PBR LOD dither. Phase B is deliberately
//! restricted to fully clear original rocks/deadwood and verified far HD
//! canopy LOD1/2 on a current Solo ground/foot view outside direct contact.
//! No old canonical geometry, no new renderer or simulation.
use super::*;
use bevy::{asset::{Asset,AssetEventSystems,AssetId},animation::AnimationPlayer,
    camera::{primitives::Aabb,visibility::{RenderLayers,VisibilityRange,VisibilitySystems}},
    light::{NotShadowCaster,SimulationLightSystems},math::Affine3A,mesh::PrimitiveTopology,
    transform::TransformSystems,world_serialization::{WorldAsset,WorldAssetRoot,WorldInstance,WorldInstanceSpawner}};
use global_decor_render::{DecorBaseSlot,DecorBodyPose,DecorCurrentLod,DecorIdentity,DecorScene,DecorPresence,nature_path,nature_species,
    lod_fade::{self,DecorFadeAdmission,DecorFadeQueue,RetiredDecorPair,RetiredDecorVisual,MAX_RETIRED_NODES}};
use global_decor_stream::{DecorAnchor,DecorId,DecorLod};
use global_object_frost::{active_geometry,ObjectSurface,ObjectPresentationStamp,VegetationFrostAttachment};
use preview_scene_contact::{SceneContactTag,TreeSurface};
use std::{collections::{BTreeMap,BTreeSet},path::Path};

// Real native uniform-buffer fallback has just 64 VisibilityRange entries.
// Keep the total even lower, and refuse foreign/unleased ranges in this view.
const MAX_RANGE_MESHES:usize=48;
const MAX_PRIOR:usize=12;
const MAX_ACTIVE:usize=3;
const FADE_S:f64=0.24;
#[derive(Clone,Copy,Debug,PartialEq)]
struct Key{world:replica::WorldIdentity,generation:u64,source:u64,marks:ObjectPresentationStamp,camera:Entity,quality:CozyQuality}
#[derive(Clone,Copy)]
struct Current{key:Key,frame:LocalFrame,eye:Vec3,body:DVec3,safe_m:f32,now:f64,hd_tag:Option<u64>}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Primitive{entity:Entity,mesh:AssetId<Mesh>,material:AssetId<StandardMaterial>,original:AssetId<StandardMaterial>}
#[derive(Clone,Debug,PartialEq,Eq)]
struct SceneRead{asset:AssetId<WorldAsset>,meshes:Vec<Primitive>,visible_nodes:Vec<Entity>}
struct Prior{token:DecorFadeAdmission,key:Key,pose:DecorBodyPose,read:SceneRead}
#[derive(Component,Clone,Copy,Debug,PartialEq,Eq)]
struct DitherMesh{pair:RetiredDecorPair,outgoing:bool}
struct RangeLease{entity:Entity,marker:DitherMesh,range:VisibilityRange}
struct Active{pair:RetiredDecorPair,key:Key,pose:DecorBodyPose,old:SceneRead,new:SceneRead,started:f64,ranges:Vec<RangeLease>,canopy:bool}
#[derive(Resource,Default)]
struct NativeDecorFade{prior:BTreeMap<DecorId,Prior>,active:Vec<Active>}
/// Native material owner must finish before this actual dither lease uses its current handles.
#[derive(SystemSet,Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub(super) struct DecorFadeReady;
#[derive(Clone,Copy,PartialEq,Eq)]
enum SceneMode{Current,HiddenOld,VisualOld}

/// The same explicit sealed E256 graphics candidate; no new option/env owner.
/// The already installed native menu/view owns the actual selected profile.
pub(super) fn install_if_requested(app:&mut App)->Result<(),String>{
    match std::env::var_os("FOREST_GRAPHICS_PROFILE_CANDIDATE"){
        None=>return Ok(()),Some(v) if v=="0"=>return Ok(()),Some(v) if v=="1"=>{},
        _=>return Err("FOREST_GRAPHICS_PROFILE_CANDIDATE must be 0 or 1".into()),
    }
    if !(app.world().contains_resource::<native_book::NativeBookController>()
        &&app.world().contains_resource::<NativeVisualRig>()){
        return Err("decor fade requires actual native Fieldbook graphics owner".into());
    }
    app.init_resource::<DecorFadeQueue>().init_resource::<NativeDecorFade>()
        .add_systems(PostUpdate,synchronize.in_set(DecorFadeReady).after(native_object_scene)
            .after(native_book::NativeBookVisibilityReady)
            .after(global_living_nature::LivingNatureReady)
            .after(TransformSystems::Propagate).after(VisibilitySystems::VisibilityPropagate)
            .before(AssetEventSystems).before(VisibilitySystems::CheckVisibility)
            .before(SimulationLightSystems::UpdateDirectionalLightCascades)
            .before(SimulationLightSystems::CheckLightVisibility));
    Ok(())
}
fn visible(world:&World,e:Entity)->bool{
    world.get::<Visibility>(e).is_some_and(|v|*v!=Visibility::Hidden)
        &&world.get::<InheritedVisibility>(e).is_some_and(|v|v.get())
}
/// The actual combined Normal Station career is an Industry capability from
/// its first Hauch, even before a single machine exists. Do not equate that
/// selection with an active automation/contact author. Admit only its exact
/// settled, still empty paid industry/garage and original HD foot scene;
/// later jobs, chassis, pending/fault or unknown owners stay atomically off.
fn combined_empty_foot(world:&World,play:&NativeSessionPlay,pilot:&Pilot,stream:&GlobalStreamRender,decor:&GlobalDecorBridge)->bool{
    (||{
        let identity=play.bridge.extended_world_identity()?;
        let owner=world.get_resource::<global_extended_owner::ExtendedSessionOwner>()?;
        let industry=owner.industry()?;
        let time=play.bridge.confirmed_world_time()?;
        if play.normal_tree_tag.is_none()||play.bridge.role()!=SessionRole::Solo
            ||play.bridge.station_solo_world()!=Some(identity)||play.bridge.station_solo_pending()
            ||play.bridge.station_solo_seated()||play.bridge.extended_active_frame().is_some()
            ||owner.world_identity()!=identity||owner.fault().is_some()||owner.station_activation_pending()
            ||!owner.combined_station_industry_enabled()||owner.station_selection().is_none()
            ||industry.faulted()||industry.last_tick()!=Some(time.confirmed_frame)
            ||!industry.robots().robots().is_empty()
            // First supported combined route is empty Utility topology too;
            // do not infer safety from an unmaterialized paid static object.
            ||!industry.supply().buildings().is_empty()||!industry.supply().revealed_fields().is_empty()
            ||world.get_resource::<native_robots::RobotPresentation>()?.has_rows()
            ||world.get_resource::<native_industry_scene::IndustryPresentation>()?.has_rows()
            ||owner.jetpack_thrust().is_some_and(|v|!v.is_finite()||v!=0.){return None;}
        let fleet=world.get_resource::<fleet::Fleet>()?;
        let gate=world.get_resource::<native_fleet::NativeFleetFrame>()?;
        let bank=world.get_resource::<global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>()?;
        let profile=owner.fleet_profile()?;
        let machine=global_extended_checkpoint::paid_research_machine_factors(owner.research()).ok()?;
        let garage=fleet.garage_ledger().ok()?;
        if !gate.is_active(play)||!gate.station_attachment_current(play,fleet,bank)
            ||fleet.hd_wood_world()!=Some(identity)||fleet.seated()||fleet.garage_open()||fleet.selected_profile().is_some()
            ||fleet.research_machine_factors()!=machine||!garage.matches_researched_profile(profile,machine)
            ||garage.owned().iter().any(|&v|v)||garage.battery_kwh().iter().any(|&v|v!=0.)
            ||garage.purchase_spent()!=0.||garage.charge_spent()!=0.{return None;}
        // Same actual current selected original base/foot/parked-pose proof
        // used by ordinary native input. Not just a camera or profile label.
        if !normal_body_current(play,pilot,stream,Some(decor),world.get_resource::<VerifiedOwnerTreeBank>(),
            world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>(),Some(gate),Some(fleet),Some(bank),
            world.get_resource::<native_fleet::NativeFleetOriginals>()){return None;}
        Some(())
    })().is_some()
}
fn current(world:&mut World)->Option<Current>{
    {let mut q=world.query_filtered::<&Window,With<PrimaryWindow>>();if !q.single(world).ok()?.focused{return None;}}
    let (camera,eye)={let mut q=world.query_filtered::<(Entity,&Camera,&Projection,&GlobalTransform,Has<GlobalCamera>,Option<&RenderLayers>),With<Camera3d>>();
        let mut active=q.iter(world).filter(|(_,c,..)|c.is_active);let (e,c,p,t,native,layers)=active.next()?;
        if active.next().is_some()||!native||!matches!(p,Projection::Perspective(_))
            ||layers.is_some_and(|l|!l.intersects(&RenderLayers::layer(0)))||c.physical_viewport_size().is_none_or(|v|v.min_element()==0){return None;}
        (e,t.translation())};
    let state=world.get_resource::<NativeVisualSession>()?;let play=world.get_resource::<NativeSessionPlay>()?;
    let pilot=world.get_resource::<Pilot>()?;let view=world.get_resource::<WorldView>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;let decor=world.get_resource::<GlobalDecorBridge>()?;
    let book=world.get_resource::<cozy_menu::FieldState>()?;let controller=world.get_resource::<native_book::NativeBookController>()?;
    let frame=pilot.frame;let marks=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    if !state.active||state.generation==0||play.bridge.role()!=SessionRole::Solo||!book.is_hidden()||book.quiet
        ||play.shop||play.fatal_visual||play.bridge.fault().is_some()
        ||(controller.industry_enabled()&&!combined_empty_foot(world,play,pilot,stream,decor))
        ||play.bridge.surface().is_none()||!play.bridge.runtime().movement().grounded()
        ||!play.history_ready||!play.snow_ready||!stream.observers_ready()||stream.frame()!=frame
        ||view.center!=Some(pilot.dir)||play.object_scene_frame!=Some(frame)||play.object_stamp!=Some(marks)
        ||play.object_guest_session.is_some()||world.get_resource::<native_interface::NativeMapFrame>()?.blocks_input()
        ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open())
        ||(play.normal_tree_tag.is_some()&&!normal_foot_is_current(play,pilot,stream,Some(decor),
            world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>())){return None;}
    let body=DVec3::from_array(play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?.camera_origin);
    if !body.is_finite()||!eye.is_finite()||frame.local_to_body(eye.as_dvec3()).distance(body)>0.05{return None;}
    // Any owned configured tool could still have a real queued event after the
    // selected tool changes. This first proof intentionally disallows them all.
    let economy=play.bridge.economy()?;let mut max_reach=0f32;
    for (i,t) in economy.tools().iter().enumerate(){if !economy.is_owned(i){continue;}
        if !matches!(&t.effect,preview_economy::ForestHeatEffect::Direct)||!t.supported{return None;}
        let (terms,_)=economy.server_pulse_profile(i)?;
        // Actual current research-adjusted canonical offer, never a guessed
        // width or nominal area radius from a different catalog profile.
        if !terms.reach_m.is_finite()||terms.reach_m<0.||!terms.radius_m.is_finite()||terms.radius_m<=0.{return None;}
        max_reach=max_reach.max(terms.reach_m+2.*terms.radius_m);
    }
    let safe_m=(max_reach+6.).max(12.);
    if !safe_m.is_finite()||!decor.local_ready_current(world,pilot.dir,frame,24_f64.max(f64::from(max_reach)+16.)){return None;}
    let quality=world.get_resource::<NativeVisualRig>()?.options.quality;
    let hd_tag=play.normal_tree_tag.filter(|tag|world.get_resource::<VerifiedOwnerTreeBank>()
        .and_then(VerifiedOwnerTreeBank::profile_tag)==Some(*tag));
    let key=Key{world:play.bridge.extended_world_identity()?,generation:state.generation,
        source:play.bridge.source_sequence()?,marks,camera,quality};
    let now=world.get_resource::<Time>()?.elapsed_secs_f64();if !now.is_finite(){return None;}
    Some(Current{key,frame,eye,body,safe_m,now,hd_tag})
}
fn exact_asset<A:Asset>(world:&World,handle:&Handle<A>,path:&str,label:impl FnOnce(&str)->bool)->bool{
    world.get_resource::<AssetServer>().and_then(|a|a.get_path(handle.id()))
        .is_some_and(|p|p.source().as_str().is_none()&&p.path()==Path::new(path)&&p.label().is_some_and(label))
}
fn number(s:&str)->bool{!s.is_empty()&&s.bytes().all(|b|b.is_ascii_digit())}
fn mesh_label(s:&str)->bool{s.strip_prefix("Mesh").and_then(|r|r.split_once("/Primitive")).is_some_and(|(m,p)|number(m)&&number(p))}
fn material_label(s:&str)->bool{s.strip_prefix("Material").and_then(|r|r.strip_suffix("/std")).is_some_and(number)}
fn same_global(a:GlobalTransform,b:GlobalTransform)->bool{
    let a=a.affine();let b=b.affine();let d=a.matrix3-b.matrix3;
    a.is_finite()&&b.is_finite()&&a.translation.distance_squared(b.translation)<=1e-6
        &&d.x_axis.abs().max_element()<=1e-5&&d.y_axis.abs().max_element()<=1e-5&&d.z_axis.abs().max_element()<=1e-5
}
fn current_node(world:&World,e:Entity)->bool{
    let Some(local)=world.get::<Transform>(e)else{return false;};let Some(global)=world.get::<GlobalTransform>(e)else{return false;};
    let Some(parent)=world.get::<ChildOf>(e).and_then(|p|world.get::<GlobalTransform>(p.parent()))else{return false;};
    same_global(*global,parent.mul_transform(*local))
}
fn root_pose(world:&World,root:Entity,c:Current)->Option<DecorBodyPose>{
    // Native Pilot.frame changes with walking. Do not equate render-local
    // origin rebases with identity changes; require the unchanged immutable
    // body pose and freshly propagated actual root/mesh transforms instead.
    let pose=*world.get::<DecorBodyPose>(root)?;
    if world.get::<ChildOf>(root).is_some()||!pose.origin.is_finite()||!pose.scale.is_finite()||pose.scale.min_element()<=0.{return None;}
    let expected=GlobalTransform::from(pose.transform(c.frame));
    (same_global(*world.get::<GlobalTransform>(root)?,expected)
        &&same_global(GlobalTransform::from(*world.get::<Transform>(root)?),expected)).then_some(pose)
}
fn same_pose(a:DecorBodyPose,b:DecorBodyPose)->bool{
    a.origin==b.origin&&a.x==b.x&&a.y==b.y&&a.z==b.z&&a.scale==b.scale
}
fn outside(world:&World,e:Entity,c:Current)->bool{
    // Current actual loaded mesh bounds, not a second geometry scan. Refuse
    // missing/unknown bounds: an oversized original may reach inside the gate.
    let Some(a)=world.get::<Aabb>(e)else{return false;};let Some(t)=world.get::<GlobalTransform>(e)else{return false;};
    let h=a.half_extents;let m=t.affine();
    if !m.is_finite()||!a.center.is_finite()||!h.is_finite()||h.min_element()<0.{return false;}
    let center=m.transform_point3(a.center.into());
    let radius=m.matrix3.x_axis.length()*h.x+m.matrix3.y_axis.length()*h.y+m.matrix3.z_axis.length()*h.z;
    radius.is_finite()&&center.distance(c.eye)-radius>c.safe_m
}
/// Exact original unanimated metre poses from the already loaded Scene0.
/// Only far HD canopy uses this additional bounded neutral-source proof.
/// The existing old/new meshes remain unchanged; never read vertex arrays.
fn relative_pose(world:&World,mut e:Entity,stop:Option<Entity>)->Option<Affine3A>{
    let mut m=Affine3A::IDENTITY;
    for _ in 0..64{
        if stop==Some(e){return m.is_finite().then_some(m);}
        if let Some(t)=world.get::<Transform>(e){m=t.compute_affine()*m;}
        match world.get::<ChildOf>(e){Some(p)=>e=p.parent(),None=>return (stop.is_none()&&m.is_finite()).then_some(m)}
    }None
}
fn neutral_source(world:&World,asset:&Handle<WorldAsset>)->Option<BTreeMap<(AssetId<Mesh>,AssetId<StandardMaterial>),Affine3A>>{
    let source=&world.get_resource::<Assets<WorldAsset>>()?.get(asset)?.world;
    let mut q=source.try_query::<(Entity,&Mesh3d,&MeshMaterial3d<StandardMaterial>)>()?;
    let mut rows=BTreeMap::new();
    for(e,m,mat)in q.iter(source){
        if rows.len()>=MAX_RANGE_MESHES||rows.insert((m.0.id(),mat.0.id()),relative_pose(source,e,None)?).is_some(){return None;}
    }
    (!rows.is_empty()).then_some(rows)
}
fn scene_read(world:&World,scene:Entity,path:&str,id:DecorId,root:Entity,lod:DecorLod,mode:SceneMode,c:Current,canopy:bool)->Option<SceneRead>{
    let marker=world.get::<DecorScene>(scene);
    if mode==SceneMode::VisualOld{
        if marker.is_some()||!visible(world,scene){return None;}
    }else if marker.is_none_or(|m|m.id!=id||m.lod!=lod||m.frost){return None;}
    if mode==SceneMode::HiddenOld{
        if world.get::<Visibility>(scene)!=Some(&Visibility::Hidden)||world.get::<InheritedVisibility>(scene).is_none_or(|v|v.get()){return None;}
    }else if !visible(world,scene){return None;}
    let asset=&world.get::<WorldAssetRoot>(scene)?.0;
    if !exact_asset(world,asset,path,|l|l=="Scene0")||!world.get_resource::<AssetServer>()?.is_loaded_with_dependencies(asset.id())
        ||!world.get_resource::<WorldInstanceSpawner>()?.instance_is_ready(**world.get::<WorldInstance>(scene)?){return None;}
    let neutral=if canopy{Some(neutral_source(world,asset)?)}else{None};
    let mut stack=vec![scene];let mut visited=BTreeSet::new();let mut visible_nodes=Vec::new();let mut meshes=Vec::new();
    while let Some(e)=stack.pop(){
        if !visited.insert(e)||visited.len()>MAX_RETIRED_NODES||!current_node(world,e)||world.get::<AnimationPlayer>(e).is_some()
            ||e!=scene&&(world.get::<DecorScene>(e).is_some()||world.get::<DecorIdentity>(e).is_some()
                ||world.get::<Visibility>(e).is_some_and(|v|*v!=Visibility::Inherited)){return None;}
        if let Some(children)=world.get::<Children>(e){
            if children.len()+stack.len()+visited.len()>MAX_RETIRED_NODES{return None;}
            for child in children.iter(){if world.get::<ChildOf>(child)?.parent()!=e{return None;}stack.push(child);}
        }
        if let Some(v)=world.get::<InheritedVisibility>(e){
            if v.get()!=(mode!=SceneMode::HiddenOld){return None;}visible_nodes.push(e);
        }
        let Some(mesh)=world.get::<Mesh3d>(e)else{continue;};
        if meshes.len()>=MAX_RANGE_MESHES||world.get::<InheritedVisibility>(e).is_none()
            ||world.get::<Visibility>(e)!=Some(&Visibility::Inherited)
            ||world.get::<TreeSurface>(e).is_some_and(|t|!canopy||mode==SceneMode::VisualOld
                ||!matches!(t,TreeSurface::Branch(token) if *token==e.to_bits()))
            ||world.get::<VegetationFrostAttachment>(e).is_some()
            ||world.get::<RenderLayers>(e).is_some_and(|l|*l!=RenderLayers::layer(0))||!outside(world,e,c){return None;}
        let tag=if mode==SceneMode::VisualOld{SceneContactTag::Ignore}else{SceneContactTag::SolidBlocker};
        if world.get::<SceneContactTag>(e)!=Some(&tag){return None;}
        if mode==SceneMode::Current{
            let g=active_geometry(world,e).ok()?;
            if g.id!=id||g.root!=root||g.scene!=scene||g.lod!=lod||g.surface!=ObjectSurface::VegetationSource{return None;}
        }
        let material=&world.get::<MeshMaterial3d<StandardMaterial>>(e)?.0;
        if !exact_asset(world,&mesh.0,path,mesh_label){return None;}
        let original=if exact_asset(world,material,path,material_label){material.id()}
            else if canopy{native_leaf_palette::fade_original_material(world,e,mesh.0.id(),material,Path::new(path))?}
            else{return None;};
        if let Some(rows)=neutral.as_ref(){
            let expected=*rows.get(&(mesh.0.id(),original))?;
            if !native_homebase::propagated_affine_matches(relative_pose(world,e,Some(scene))?,expected){return None;}
        }
        let geometry=world.get_resource::<Assets<Mesh>>()?.get(&mesh.0)?;
        if geometry.primitive_topology()!=PrimitiveTopology::TriangleList||geometry.count_vertices()==0{return None;}
        let mat=world.get_resource::<Assets<StandardMaterial>>()?.get(material)?;
        if !matches!(mat.alpha_mode,AlphaMode::Opaque|AlphaMode::Mask(_))||mat.specular_transmission!=0.{return None;}
        meshes.push(Primitive{entity:e,mesh:mesh.0.id(),material:material.id(),original});
    }
    visible_nodes.sort_unstable();meshes.sort_unstable_by_key(|m|m.entity);
    if neutral.as_ref().is_some_and(|rows|rows.len()!=meshes.len()
        ||meshes.iter().map(|p|(p.mesh,p.original)).collect::<BTreeSet<_>>().len()!=rows.len()){return None;}
    (!meshes.is_empty()).then_some(SceneRead{asset:asset.id(),meshes,visible_nodes})
}

fn static_anchor(a:&layout::VegetationAnchor)->bool{
    // Exact approved static original bank only, not living trees, animated
    // foliage, frost shells or an arbitrary model that happens to be nearby.
    a.kind==layout::VegetationKind::Deadwood&&nature_species(a).stem.starts_with("rocks-deadwood/")
        ||a.kind==layout::VegetationKind::AridRock&&nature_species(a).stem=="desert/sandstone_arch"
}
fn canopy_kind(a:&layout::VegetationAnchor)->bool{
    matches!(a.kind,layout::VegetationKind::Conifer|layout::VegetationKind::Broadleaf|layout::VegetationKind::Birch)
}
fn canopy_admitted(world:&World,a:&layout::VegetationAnchor,lod:DecorLod,c:Current)->bool{
    canopy_kind(a)&&lod!=DecorLod::Lod0&&c.key.quality!=CozyQuality::Low
        // Native living wind stops at 38m from the real anchor. Both prior
        // and incoming neutral pose are independently checked as well.
        &&a.ground_position.distance(c.body)>40.
        &&world.get_resource::<VerifiedOwnerTreeBank>().is_some_and(|bank|
            c.hd_tag.is_some()&&bank.profile_tag()==c.hd_tag
                &&bank.family(nature_species(a).stem).is_some()
                &&VerifiedOwnerTreeBank::known_path(Path::new(&nature_path(a,lod))))
}
fn cleared(world:&World,id:DecorId,scene:Entity,a:&layout::VegetationAnchor,c:Current)->bool{
    world.get_resource::<NativeSessionPlay>().and_then(|p|p.bridge.surface()).and_then(|f|f.frost_at(a.direction))==Some(0)
        &&world.get_resource::<NativeObjectVisuals>().is_some_and(|v|
            v.caps.original_foliage_clear(world,id,scene,c.frame,c.key.marks)
            &&v.buildings.original_ice_clear(world,id,scene,c.frame,c.key.marks)
            &&(!canopy_kind(a)||v.icicles.original_foliage_clear(world,id,scene,c.frame,c.key.marks)))
}
fn resident(world:&World,id:DecorId)->Option<(layout::VegetationAnchor,DecorPresence)>{
    let decor=world.get_resource::<GlobalDecorBridge>()?.decor();let p=decor.presence(id)?;
    let row=decor.residents().find(|r|r.id()==id)?;
    let DecorAnchor::Vegetation(a)=&row.anchor else{return None;};
    (static_anchor(a)||canopy_kind(a)).then_some((*a,p))
}
fn exact_pair(world:&World,pair:RetiredDecorPair,p:DecorPresence)->bool{
    p.root==pair.root&&p.active_main==Some(pair.new_scene)&&p.visible==Some(pair.new_lod)&&p.requested==pair.new_lod
        &&p.active_frost.is_none()&&p.pending_main.is_none()&&p.pending_frost.is_none()
        &&world.get::<RetiredDecorVisual>(pair.old_scene)==Some(&RetiredDecorVisual(pair))
        &&world.get::<DecorIdentity>(pair.root).is_some_and(|r|r.0==pair.id)
        &&world.get::<DecorCurrentLod>(pair.root).is_some_and(|r|r.0==pair.new_lod)
        &&world.get::<DecorBaseSlot>(pair.slot).is_some_and(|s|s.0==pair.id)
        &&world.get::<ChildOf>(pair.slot).is_some_and(|x|x.parent()==pair.root)
        &&world.get::<ChildOf>(pair.old_scene).is_some_and(|x|x.parent()==pair.slot)
        &&world.get::<ChildOf>(pair.new_scene).is_some_and(|x|x.parent()==pair.slot)
        &&visible(world,pair.root)&&visible(world,pair.slot)
}
fn range(world:&World,entity:Entity,pair:RetiredDecorPair,outgoing:bool,c:Current,progress:f32)->Option<RangeLease>{
    let pos=world.get::<GlobalTransform>(entity)?.translation();let d=pos.distance(c.eye);
    // The pinned render range table caches unique values for the ENTIRE
    // lifetime of the app. Actual current mesh origins must all fit the
    // shared fixed 32-value palette; no per-frame camera-derived margins.
    // The pinned CPU directional/point-light visibility check uses the same
    // range table. At phase 0 the incoming sole caster is culled below 512m
    // while old is NotShadowCaster. Start at the fixed 1/16 phase, exactly
    // like the Fleet, so the real incoming shadow stays admitted.
    if !progress.is_finite()||!(0. ..=1.).contains(&progress){return None;}
    let (out,inc)=fade_palette::pair(d,progress.max(1./16.))?;
    if !out.is_visible_at_all(d)||!inc.is_visible_at_all(d){return None;}
    Some(RangeLease{entity,marker:DitherMesh{pair,outgoing},range:if outgoing{out}else{inc}})
}
fn make_ranges(world:&World,pair:RetiredDecorPair,old:&SceneRead,new:&SceneRead,c:Current,progress:f32)->Option<Vec<RangeLease>>{
    if old.meshes.len()+new.meshes.len()>MAX_RANGE_MESHES{return None;}
    let mut rows=Vec::with_capacity(old.meshes.len()+new.meshes.len());
    for (outgoing,read) in [(true,old),(false,new)]{
        for p in &read.meshes{rows.push(range(world,p.entity,pair,outgoing,c,progress)?);}
    }
    Some(rows)
}
fn exact_lease(world:&World,l:&RangeLease)->bool{
    world.get::<DitherMesh>(l.entity)==Some(&l.marker)&&world.get::<VisibilityRange>(l.entity)==Some(&l.range)
}
fn no_foreign_ranges(world:&mut World,owned:&[Active])->bool{
    let mut q=world.query::<(Entity,&VisibilityRange)>();let mut count=0usize;
    for(e,r)in q.iter(world){
        if world.get::<DitherMesh>(e).is_none()&&(crate::global_decor_render::ice_material::owns_ice_range(world,e,r)
            ||crate::native_robots::owns_robot_range(world,e,r)){continue;}
        count+=1;
        if count>MAX_RANGE_MESHES||!owned.iter().any(|a|a.ranges.iter().any(|l|l.entity==e && &l.range==r && exact_lease(world,l))){return false;}
    }
    true
}
fn install_ranges(world:&mut World,rows:&[RangeLease]){
    for l in rows{if !exact_lease(world,l){world.entity_mut(l.entity).insert((l.marker,l.range.clone()));}}
}
fn restore(world:&mut World,active:Active){
    for l in active.ranges{
        // Never remove a subsequently foreign range, or touch a different
        // entity/scene. Outgoing exact-owned primitives are hidden immediately.
        if world.get::<DitherMesh>(l.entity)==Some(&l.marker){
            let ours=world.get::<VisibilityRange>(l.entity)==Some(&l.range);
            if let Ok(mut e)=world.get_entity_mut(l.entity){
                if ours{e.remove::<VisibilityRange>();}e.remove::<DitherMesh>();
                if l.marker.outgoing{e.insert((Visibility::Hidden,InheritedVisibility::HIDDEN));}
            }
        }
    }
    lod_fade::discard(world,active.pair);
}
fn start(world:&mut World,prior:&Prior,pair:RetiredDecorPair,c:Current,budget:usize)->Option<Active>{
    if prior.key!=c.key||prior.token.id!=pair.id||prior.token.root!=pair.root
        ||prior.token.old_scene!=pair.old_scene||prior.token.old_lod!=pair.old_lod{return None;}
    let(a,p)=resident(world,pair.id)?;
    if a.kind==layout::VegetationKind::AridRock&&!world.get_resource::<global_decor_runtime::VerifiedAridRockBank>()
        .is_some_and(global_decor_runtime::VerifiedAridRockBank::current){return None;}
    let canopy=canopy_kind(&a);
    if canopy&&(!canopy_admitted(world,&a,pair.old_lod,c)||!canopy_admitted(world,&a,pair.new_lod,c)
        ||!world.get_resource::<VerifiedOwnerTreeBank>().is_some_and(|b|
            b.unchanged_file(Path::new(&nature_path(&a,pair.old_lod)))&&b.unchanged_file(Path::new(&nature_path(&a,pair.new_lod))))){return None;}
    let pose=root_pose(world,pair.root,c)?;
    if !same_pose(pose,prior.pose)||!current_node(world,pair.slot)||!exact_pair(world,pair,p)
        ||!cleared(world,pair.id,pair.new_scene,&a,c){return None;}
    let old=scene_read(world,pair.old_scene,&nature_path(&a,pair.old_lod),pair.id,pair.root,pair.old_lod,SceneMode::HiddenOld,c,canopy)?;
    let new=scene_read(world,pair.new_scene,&nature_path(&a,pair.new_lod),pair.id,pair.root,pair.new_lod,SceneMode::Current,c,canopy)?;
    if old!=prior.read||old.meshes.len()+new.meshes.len()>budget{return None;}
    let ranges=make_ranges(world,pair,&old,&new,c,0.)?;
    if ranges.iter().any(|l|world.get::<VisibilityRange>(l.entity).is_some()||world.get::<DitherMesh>(l.entity).is_some()){
        return None;
    }
    // All checks complete before making ANY retired original drawable visible.
    // The old instance has no canonical geometry association, cannot be found
    // by object frost, and every physical query sees only Ignore. Stock pinned
    // Bevy shadow specialization does not opt into per-mesh LOD dithering;
    // keep the incoming canonical caster only, not a duplicate old shadow.
    for p in &old.meshes{
        let mut e=world.entity_mut(p.entity);
        e.insert((SceneContactTag::Ignore,NotShadowCaster));
        // No old branch can participate in object picking/coverage again.
        if canopy{e.remove::<TreeSurface>();}
    }
    world.entity_mut(pair.old_scene).remove::<DecorScene>();
    install_ranges(world,&ranges);
    world.entity_mut(pair.old_scene).insert(Visibility::Inherited);
    for &e in &old.visible_nodes{world.entity_mut(e).insert(InheritedVisibility::VISIBLE);}
    Some(Active{pair,key:c.key,pose,old,new,started:c.now,ranges,canopy})
}
fn continue_fade(world:&mut World,active:&mut Active,c:Current)->bool{
    let pair=active.pair;
    if active.key!=c.key||c.now<active.started||c.now-active.started>=FADE_S
        ||active.ranges.iter().any(|l|!exact_lease(world,l)){return false;}
    let Some((a,p))=resident(world,pair.id)else{return false;};
    let canopy=canopy_kind(&a);
    if canopy&&(!canopy_admitted(world,&a,pair.old_lod,c)||!canopy_admitted(world,&a,pair.new_lod,c)){return false;}
    if root_pose(world,pair.root,c).is_none_or(|pose|!same_pose(pose,active.pose))||!current_node(world,pair.slot)
        ||!exact_pair(world,pair,p)||!cleared(world,pair.id,pair.new_scene,&a,c)
        ||active.old.meshes.iter().any(|p|world.get::<NotShadowCaster>(p.entity).is_none()){return false;}
    let old=scene_read(world,pair.old_scene,&nature_path(&a,pair.old_lod),pair.id,pair.root,pair.old_lod,SceneMode::VisualOld,c,canopy);
    let new=scene_read(world,pair.new_scene,&nature_path(&a,pair.new_lod),pair.id,pair.root,pair.new_lod,SceneMode::Current,c,canopy);
    if old.as_ref()!=Some(&active.old)||new.as_ref()!=Some(&active.new){return false;}
    let t=((c.now-active.started)/FADE_S).clamp(0.,1.)as f32;let eased=t*t*(3.-2.*t);
    let Some(ranges)=make_ranges(world,pair,&active.old,&active.new,c,eased)else{return false;};
    install_ranges(world,&ranges);active.ranges=ranges;true
}
fn prior_admissions(world:&World,c:Current)->BTreeMap<DecorId,Prior>{
    let Some(decor)=world.get_resource::<GlobalDecorBridge>().map(GlobalDecorBridge::decor)else{return BTreeMap::new();};
    // Read only already-published local decor, prioritize around the two actual
    // historical globe-preview selector thresholds. No second layout/terrain
    // scan or modified LOD distance. Final actual mesh bounds still decide.
    let mut ranked=decor.residents().filter_map(|r|{
        let DecorAnchor::Vegetation(a)=&r.anchor else{return None;};
        let canopy=canopy_kind(a);
        if !static_anchor(a)&&!canopy{return None;}
        let d=a.ground_position.distance(c.body);
        let edge=if canopy{(d-45.).abs()}else{(d-16.).abs().min((d-45.).abs())};
        if !d.is_finite()||d<=f64::from(c.safe_m)||edge>=8.||canopy&&!canopy_admitted(world,a,r.lod,c){return None;}
        Some((edge,r.id(),*a))
    }).collect::<Vec<_>>();
    ranked.sort_unstable_by(|a,b|a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));ranked.truncate(MAX_PRIOR);
    let mut result=BTreeMap::new();
    for(_,id,a)in ranked{
        let Some(p)=decor.presence(id)else{continue;};let(Some(scene),Some(lod))=(p.active_main,p.visible)else{continue;};
        let canopy=canopy_kind(&a);
        if canopy&&!canopy_admitted(world,&a,lod,c){continue;}
        let Some(pose)=root_pose(world,p.root,c)else{continue;};
        let Some(slot)=world.get::<ChildOf>(scene).map(ChildOf::parent)else{continue;};
        if p.active_frost.is_some()||!visible(world,p.root)||!current_node(world,slot)
            ||world.get::<DecorBaseSlot>(slot).is_none_or(|s|s.0!=id)
            ||world.get::<ChildOf>(slot).is_none_or(|s|s.parent()!=p.root)||!cleared(world,id,scene,&a,c){continue;}
        let Some(read)=scene_read(world,scene,&nature_path(&a,lod),id,p.root,lod,SceneMode::Current,c,canopy)else{continue;};
        if read.meshes.iter().any(|p|world.get::<VisibilityRange>(p.entity).is_some()||world.get::<DitherMesh>(p.entity).is_some()){continue;}
        let token=DecorFadeAdmission{id,root:p.root,old_scene:scene,old_lod:lod};
        result.insert(id,Prior{token,key:c.key,pose,read});
    }
    result
}
fn reset(world:&mut World,state:&mut NativeDecorFade){
    for active in std::mem::take(&mut state.active){restore(world,active);}
    state.prior.clear();
    if let Some(mut q)=world.get_resource_mut::<DecorFadeQueue>(){q.clear_admissions();}
    lod_fade::discard_unclaimed(world);
}
/// Existing native owner lifecycle must invoke this at begin/end/reset, so no
/// stale range or outgoing instance is ever carried across a world change.
pub(super) fn clear(world:&mut World){
    if world.contains_resource::<NativeDecorFade>(){
        world.resource_scope(|world,mut state:Mut<NativeDecorFade>|reset(world,&mut state));
    }
}
fn synchronize(world:&mut World){
    world.resource_scope(|world,mut state:Mut<NativeDecorFade>|{
        let Some(c)=current(world)else{reset(world,&mut state);return;};
        if !no_foreign_ranges(world,&state.active){reset(world,&mut state);return;}
        let rows=world.resource_mut::<DecorFadeQueue>().take_retired();
        let mut next=Vec::new();let mut used=0usize;
        for mut active in std::mem::take(&mut state.active){
            if continue_fade(world,&mut active,c){used+=active.ranges.len();next.push(active);}
            else{restore(world,active);}
        }
        for pair in rows{
            let prior=state.prior.remove(&pair.id);
            // Balanced keeps just one additional canopy silhouette overlap;
            // High shares the same total three-pair/48-range budget as rocks.
            let extra_canopy=resident(world,pair.id).is_some_and(|(a,_)|canopy_kind(&a));
            let allow_quality=!extra_canopy||c.key.quality==CozyQuality::High||!next.iter().any(|a|a.canopy);
            if allow_quality&&next.len()<MAX_ACTIVE&&!next.iter().any(|a|a.pair.id==pair.id){
                if let Some(active)=prior.as_ref().and_then(|p|start(world,p,pair,c,MAX_RANGE_MESHES.saturating_sub(used))){
                    used+=active.ranges.len();next.push(active);continue;
                }
            }
            lod_fade::discard(world,pair);
        }
        state.active=next;
        state.prior=prior_admissions(world,c);
        let mut q=world.resource_mut::<DecorFadeQueue>();
        if !q.replace_admissions(state.prior.values().map(|p|p.token)){state.prior.clear();}
    });
}

#[cfg(test)]
#[test]
fn ice_ranges_do_not_displace_current_decor_leases() {
    use crate::global_decor_render::ice_material::{IceMaterial, IcePalette, IceSettings};
    use std::collections::HashSet;
    let mut world = World::new();
    let materials = Assets::<IceMaterial>::default();
    let mut palette = IcePalette {
        settings: IceSettings::load(Path::new("assets")).unwrap(),
        near: materials.reserve_handle(),
        distant: materials.reserve_handle(),
        level: 0,
        shader: default(),
    };
    let mut slots = HashSet::new();
    let draws: Vec<_> = (0..100).map(|i| (world.spawn_empty().id(), i % 2 == 0)).collect();
    for level in 0..3 {
        palette.level = level;
        world.insert_resource(palette.clone());
        for &(e, far) in &draws {
            palette.bind_pass(&mut world, e, far);
            slots.insert(palette.range(far));
        }
        assert!(no_foreign_ranges(&mut world, &[]));
    }
    assert!(slots.len() <= 6);
    // A material clone without the issued pass, a replaced handle and a
    // mismatched visibility interval must all remain foreign.
    let foreign = world.spawn((
        MeshMaterial3d(palette.near.clone()),
        palette.range(false),
    )).id();
    assert!(!no_foreign_ranges(&mut world, &[]));
    world.despawn(foreign);
    let far = draws[0].0;
    world.entity_mut(far).insert(MeshMaterial3d(palette.near.clone()));
    assert!(!no_foreign_ranges(&mut world, &[]));
    palette.bind_pass(&mut world, far, true);
    world.entity_mut(far).insert(palette.range(false));
    assert!(!no_foreign_ranges(&mut world, &[]));
    palette.bind_pass(&mut world, far, true);
    assert!(no_foreign_ranges(&mut world, &[]));
    world.remove_resource::<IcePalette>();
    assert!(!no_foreign_ranges(&mut world, &[]));
}
