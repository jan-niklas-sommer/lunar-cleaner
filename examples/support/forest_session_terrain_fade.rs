//! E256 native pristine paired terrain transition. Exactly one prior loaded
//! Earth+full-snow pair may become a short *visual-only* old draw. The
//! GlobalStreamRender still owns the sole active request and its real Frost
//! authority; no mesh construction, collider, height change or new renderer.
use super::*;
use bevy::{asset::AssetEventSystems,camera::{primitives::Aabb,visibility::{RenderLayers,VisibilityRange,VisibilitySystems}},
    light::{NotShadowCaster,SimulationLightSystems},transform::TransformSystems};
use global_streaming_render::{TerrainFadeAdmission,TerrainFadeSource,RetiredTerrainPair,RetiredTerrainVisual,TerrainFadeRangeLease};
use std::collections::{BTreeMap,BTreeSet};
use bevy::asset::AssetId;

const MAX_PRIOR:usize=4;
#[derive(Clone,Copy,Debug,PartialEq)]
struct Key{world:replica::WorldIdentity,generation:u64,source:u64,marks:global_object_frost::ObjectPresentationStamp,camera:Entity,quality:CozyQuality}
#[derive(Clone,Copy)]
struct Current{key:Key,frame:LocalFrame,eye:Vec3,observer:DVec3,safe_m:f32,now:f64}
struct Prior{row:TerrainFadeAdmission,key:Key}
struct Active{marker:RetiredTerrainVisual,key:Key,started:f64,last_pose:Transform,
    outgoing:VisibilityRange,incoming:VisibilityRange}
fn issued_range(active:&Active,e:Entity,mesh:AssetId<Mesh>,r:&VisibilityRange)->bool{
    let m=active.marker;
    [(m.old_earth,m.old_earth_mesh,&active.outgoing),(m.old_shell,m.old_shell_mesh,&active.outgoing),
     (m.new_earth,m.new_earth_mesh,&active.incoming),(m.new_shell,m.new_shell_mesh,&active.incoming)]
     .iter().any(|&(entity,id,issued)|entity==e&&mesh==id&&issued==r)
}
#[derive(Resource,Default)]
struct Presenter{prior:BTreeMap<ChunkId,Prior>,active:Option<Active>}
#[derive(SystemSet,Debug,Clone,Copy,PartialEq,Eq,Hash)]
struct TerrainFadeReady;

pub(super) fn install_if_requested(app:&mut App)->Result<(),String>{
    match std::env::var_os("FOREST_GRAPHICS_PROFILE_CANDIDATE"){
        None if super::architecture_switch("FOREST_GRAPHICS_PROFILE_CANDIDATE")=>{},
        None=>return Ok(()),Some(v) if v=="0"=>return Ok(()),Some(v) if v=="1"=>{},
        _=>return Err("FOREST_GRAPHICS_PROFILE_CANDIDATE must be 0 or 1".into()),
    }
    if !app.world().contains_resource::<native_book::NativeBookController>()||!app.world().contains_resource::<NativeVisualRig>(){
        return Err("terrain pair fade requires actual native Fieldbook graphics owner".into());
    }
    app.init_resource::<Presenter>().add_systems(PostUpdate,synchronize.in_set(TerrainFadeReady)
        .after(native_snow_material::TerrainSnowPaintReady).after(native_object_scene)
        .after(native_book::NativeBookVisibilityReady).after(TransformSystems::Propagate)
        .after(VisibilitySystems::VisibilityPropagate)
        .before(decor_fade::DecorFadeReady).before(AssetEventSystems)
        .before(VisibilitySystems::CheckVisibility).before(SimulationLightSystems::UpdateDirectionalLightCascades)
        .before(SimulationLightSystems::CheckLightVisibility));
    Ok(())
}
fn current(world:&mut World)->Option<Current>{
    {let mut q=world.query_filtered::<&Window,With<PrimaryWindow>>();if !q.single(world).ok()?.focused{return None;}}
    let (camera,eye)={
        let mut q=world.query_filtered::<(Entity,&Camera,&Projection,&GlobalTransform,Has<GlobalCamera>,Option<&RenderLayers>),With<Camera3d>>();
        let mut active=q.iter(world).filter(|(_,c,..)|c.is_active);let (e,c,p,t,native,layers)=active.next()?;
        if active.next().is_some()||!native||!matches!(p,Projection::Perspective(_))
            ||layers.is_some_and(|l|!l.intersects(&RenderLayers::layer(0)))||c.physical_viewport_size().is_none_or(|v|v.min_element()==0){return None;}
        (e,t.translation())
    };
    let visual=world.get_resource::<NativeVisualSession>()?;let play=world.get_resource::<NativeSessionPlay>()?;
    let pilot=world.get_resource::<Pilot>()?;let stream=world.get_resource::<GlobalStreamRender>()?;
    let view=world.get_resource::<WorldView>()?;let decor=world.get_resource::<GlobalDecorBridge>()?;
    let book=world.get_resource::<cozy_menu::FieldState>()?;let controller=world.get_resource::<native_book::NativeBookController>()?;
    let quality=world.get_resource::<NativeVisualRig>()?.options.quality;
    let owner=world.get_resource::<global_extended_owner::ExtendedSessionOwner>()?;
    let identity=play.bridge.extended_world_identity()?;
    let frame=pilot.frame;let marks=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    if quality==CozyQuality::Low||!visual.active||visual.generation==0||play.bridge.role()!=SessionRole::Solo
        ||play.normal_tree_tag.is_none()||owner.world_identity()!=identity||owner.fault().is_some()
        ||!stream.snow_pairing_enabled()||!book.is_hidden()||book.quiet||play.shop||play.fatal_visual
        ||play.bridge.fault().is_some()||play.bridge.station_solo_pending()||play.jetpack_held
        ||!play.bridge.runtime().movement().grounded()||play.bridge.runtime().movement().swimming()
        ||!play.history_ready||!play.snow_ready||!stream.observers_ready()||stream.frame()!=frame
        ||view.center!=Some(pilot.dir)||play.object_scene_frame!=Some(frame)||play.object_stamp!=Some(marks)
        ||play.object_guest_session.is_some()||play.bridge.surface().is_none()
        ||world.get_resource::<native_interface::NativeMapFrame>()?.blocks_input()
        ||!normal_foot_is_current(play,pilot,stream,Some(decor),world.get_resource::<VerifiedOwnerTreeBank>(),
            world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>()){return None;}
    // Only the actual empty early paid capacity can admit the station
    // profile: no deployed chassis/seated/garage and no purchased robot
    // that could independently thaw a distant chunk. Unknown is denied.
    if world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open()||f.wood_pose_key().is_some()){return None;}
    if play.bridge.station_solo_world().is_some()&&(!world.contains_resource::<fleet::Fleet>()
        ||play.normal_station_parked.is_none_or(|p|p.pose.is_some())){return None;}
    if let Some(industry)=owner.industry(){
        if industry.faulted()||!industry.robots().robots().is_empty(){return None;}
    }else if controller.industry_enabled(){return None;}
    let body=DVec3::from_array(play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?.camera_origin);
    if !body.is_finite()||!eye.is_finite()||frame.local_to_body(eye.as_dvec3()).distance(body)>0.05{return None;}
    let economy=play.bridge.economy()?;let mut max_reach=0f32;
    for (i,t) in economy.tools().iter().enumerate(){
        if !economy.is_owned(i){continue;}
        if !matches!(&t.effect,preview_economy::ForestHeatEffect::Direct)||!t.supported{return None;}
        let (terms,_)=economy.server_pulse_profile(i)?;
        if !terms.reach_m.is_finite()||terms.reach_m<0.||!terms.radius_m.is_finite()||terms.radius_m<=0.{return None;}
        max_reach=max_reach.max(terms.reach_m+2.*terms.radius_m);
    }
    let safe_m=(max_reach+6.).max(64.);
    let now=world.get_resource::<Time>()?.elapsed_secs_f64();
    if !safe_m.is_finite()||!now.is_finite(){return None;}
    Some(Current{key:Key{world:identity,generation:visual.generation,source:play.bridge.source_sequence()?,marks,camera,quality},
        frame,eye,observer:pilot.dir,safe_m,now})
}
fn pristine_with_lookup(world:&World,id:ChunkId,c:Current,lookup:&mut ResidentFrostLookup<'_>)->bool{
    let Some(play)=world.get_resource::<NativeSessionPlay>()else{return false;};
    let Some(stream)=world.get_resource::<GlobalStreamRender>()else{return false;};
    let Some(snow)=world.get_resource::<GlobeSnow>()else{return false;};
    let grid=stream.state().grid();
    grid.bounds(id).is_some_and(|b|b.lower_distance_m(c.observer,stream.terrain().radius_m())>f64::from(c.safe_m))
        &&!play.pending.contains(&id)&&!snow.staged_dirty.contains(&id)
        &&lookup.intersects_chunk(grid,id)==Ok(Some(false))
}
fn pristine(world:&World,id:ChunkId,c:Current)->bool{
    let Some(frost)=world.get_resource::<NativeSessionPlay>().and_then(|p|p.bridge.surface())else{return false;};
    pristine_with_lookup(world,id,c,&mut ResidentFrostLookup::new(frost))
}
fn same_pose(a:&Transform,b:&Transform)->bool{
    native_homebase::propagated_affine_matches(a.compute_affine(),b.compute_affine())
}
fn propagated(world:&World,e:Entity,expected:&Transform)->bool{
    world.get::<GlobalTransform>(e).is_some_and(|g|native_homebase::propagated_affine_matches(g.affine(),expected.compute_affine()))
}
fn root_pose(stream:&GlobalStreamRender,id:ChunkId,c:Current)->Option<Transform>{
    let origin=stream.terrain().ground_position(stream.state().grid().center(id)?)?;
    let translation=c.frame.body_to_local(origin).as_vec3();
    let rotation=Quat::from_mat3(&Mat3::from_cols(c.frame.vector_to_local(DVec3::X).as_vec3(),
        c.frame.vector_to_local(DVec3::Y).as_vec3(),c.frame.vector_to_local(DVec3::Z).as_vec3())).normalize();
    (translation.is_finite()&&rotation.is_finite()).then_some(Transform::from_translation(translation).with_rotation(rotation))
}
fn outside(world:&World,e:Entity,pose:&Transform,c:Current)->bool{
    let Some(a)=world.get::<Aabb>(e)else{return false;};let m=pose.compute_affine();let h=a.half_extents;
    if !m.is_finite()||!a.center.is_finite()||!h.is_finite()||h.min_element()<0.{return false;}
    let center=m.transform_point3(a.center.into());
    let radius=m.matrix3.x_axis.length()*h.x+m.matrix3.y_axis.length()*h.y+m.matrix3.z_axis.length()*h.z;
    radius.is_finite()&&center.distance(c.eye)-radius>c.safe_m
}
fn materials_current(world:&World,s:&TerrainFadeSource)->bool{
    let Some(handle)=global_materials::shared_ground_handle(world)else{return false;};
    world.get::<MeshMaterial3d<global_materials::Ground>>(s.earth).is_some_and(|m|m.0==handle)
        &&world.get::<MeshMaterial3d<StandardMaterial>>(s.earth).is_none()
        &&world.get_resource::<Assets<global_materials::Ground>>().is_some_and(|m|m.get(&handle)
            .is_some_and(|m|m.base.alpha_mode==AlphaMode::Opaque&&m.base.specular_transmission==0.))
        &&native_snow_material::terrain_paint_current(world,s)
}
fn source_components(world:&World,s:&TerrainFadeSource,pose:&Transform,c:Current)->bool{
    world.get::<ChildOf>(s.earth).is_none()
        &&world.get::<Children>(s.earth).is_some_and(|x|x.len()==1&&x.iter().next()==Some(s.shell))
        &&world.get::<ChildOf>(s.shell).is_some_and(|p|p.parent()==s.earth)
        &&world.get::<Transform>(s.shell)==Some(&Transform::IDENTITY)
        &&world.get::<Mesh3d>(s.earth).is_some_and(|m|m.0==s.earth_mesh)
        &&world.get::<Mesh3d>(s.shell).is_some_and(|m|m.0==s.shell_mesh)
        &&world.get_resource::<Assets<Mesh>>().is_some_and(|m|m.get(&s.earth_mesh).is_some()&&m.get(&s.shell_mesh).is_some())
        &&world.get::<SceneContactTag>(s.shell)==Some(&SceneContactTag::Ignore)
        &&[s.earth,s.shell].into_iter().all(|e|world.get::<RenderLayers>(e).is_none_or(|l|*l==RenderLayers::layer(0))
            &&outside(world,e,pose,c))&&materials_current(world,s)
}
fn exact_canonical(world:&World,s:&TerrainFadeSource,staged:bool,pose:&Transform,c:Current)->bool{
    world.get::<GlobalStreamChunkPart>(s.earth).is_some_and(|m|m.layer==StreamSurfaceLayer::Earth&&m.request==s.request&&m.staged==staged)
        &&world.get::<RetiredTerrainVisual>(s.earth).is_none()
        &&world.get::<Visibility>(s.earth)==Some(&if staged{Visibility::Hidden}else{Visibility::Visible})
        &&world.get::<Visibility>(s.shell)==Some(&Visibility::Inherited)
        &&[s.earth,s.shell].into_iter().all(|e|world.get::<InheritedVisibility>(e).is_some_and(|v|v.get()!=staged)&&propagated(world,e,pose))
        &&world.get::<Transform>(s.earth).is_some_and(|a|same_pose(a,pose))
        &&source_components(world,s,pose,c)
}
fn build_source(world:&World,row:&SnowResident)->Option<TerrainFadeSource>{
    let (shell,shell_mesh)=row.part.as_ref()?;
    let s=TerrainFadeSource{request:row.request,earth:row.parent,earth_mesh:world.get::<Mesh3d>(row.parent)?.0.clone(),
        shell:*shell,shell_mesh:shell_mesh.clone()};
    terrain_fade_snow_row_matches(row,&s).then_some(s)
}
/// Only the exact four meshes of the actually published active retirement
/// carry our leases. A matching value or a copied marker is not authority.
pub(super) fn owns_range(world:&World,e:Entity,r:&VisibilityRange)->bool{
    let Some(lease)=world.get::<TerrainFadeRangeLease>(e)else{return false;};
    let Some(active)=world.get_resource::<Presenter>().and_then(|s|s.active.as_ref())else{return false;};
    let m=active.marker;
    if lease.owner!=m||&lease.range!=r||!m.shell_claimed
        ||world.get_resource::<GlobalStreamRender>().and_then(|s|s.terrain_fade_pair()).map(|p|p.marker())!=Some(m){
        return false;
    }
    world.get::<Mesh3d>(e).is_some_and(|mesh|issued_range(active,e,mesh.id(),r))
}
fn no_ranges(world:&mut World)->bool{
    let mut q=world.query::<(Entity,&VisibilityRange,Option<&TerrainFadeRangeLease>)>();
    q.iter(world).all(|(e,r,lease)|lease.is_none()&&fade_palette::other_known_range(world,e,r))
}
fn exact_ranges(world:&mut World,marker:RetiredTerrainVisual,previous:Option<&Active>)->bool{
    let entities=[marker.old_earth,marker.old_shell,marker.new_earth,marker.new_shell];
    let mut q=world.query::<(Entity,&VisibilityRange,Option<&TerrainFadeRangeLease>)>();
    let mut count=0usize;
    for (e,r,lease) in q.iter(world){
        if lease.is_none()&&!entities.contains(&e)&&fade_palette::other_known_range(world,e,r){continue;}
        if !entities.contains(&e)||lease.is_none_or(|l|l.owner!=marker||&l.range!=r)
            ||previous.is_none_or(|a|world.get::<Mesh3d>(e).is_none_or(|mesh|!issued_range(a,e,mesh.id(),r))){return false;}
        count+=1;
    }
    if previous.is_some(){count==4}else{count==0&&entities.into_iter().all(|e|world.get::<TerrainFadeRangeLease>(e).is_none())}
}
fn prior_admissions(world:&World,c:Current)->BTreeMap<ChunkId,Prior>{
    let Some(stream)=world.get_resource::<GlobalStreamRender>()else{return BTreeMap::new();};
    let Some(snow)=world.get_resource::<GlobeSnow>()else{return BTreeMap::new();};
    let Some(frost)=world.get_resource::<NativeSessionPlay>().and_then(|p|p.bridge.surface())else{return BTreeMap::new();};
    // One bounded local canonical lookup/cache across all prior candidates,
    // not eight independent scans of the world's changed Frost history.
    let mut lookup=ResidentFrostLookup::new(frost);
    let grid=stream.state().grid();let radius=stream.terrain().radius_m();
    let mut ranked=snow.staged.iter().filter_map(|(&id,next)|{
        let old=snow.resident.get(&id)?;
        let a=old.request.spec;let b=next.request.spec;
        if !matches!((a.lod,b.lod),(streaming::ChunkLod::Mid,streaming::ChunkLod::Far)|(streaming::ChunkLod::Far,streaming::ChunkLod::Mid))
            ||a.edge_segments!=b.edge_segments||a.grid_side!=b.grid_side||old.refined!=0||next.refined!=0
            ||stream.active_entities(id)!=Some((old.parent,None))||stream.staged_entities(id)!=Some((next.parent,None)){return None;}
        let d=grid.bounds(id)?.lower_distance_m(c.observer,radius);
        (d.is_finite()&&d>f64::from(c.safe_m)).then_some(((d-stream.state().settings().mid_m).abs(),id))
    }).collect::<Vec<_>>();
    ranked.sort_unstable_by(|a,b|a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut result=BTreeMap::new();
    for (_,id) in ranked.into_iter().take(2*MAX_PRIOR){
        if result.len()==MAX_PRIOR{break;}
        let (Some(old),Some(new),Some(pose))=(snow.resident.get(&id).and_then(|r|build_source(world,r)),
            snow.staged.get(&id).and_then(|r|build_source(world,r)),root_pose(stream,id,c))else{continue;};
        if !pristine_with_lookup(world,id,c,&mut lookup)||!exact_canonical(world,&old,false,&pose,c)||!exact_canonical(world,&new,true,&pose,c){continue;}
        let row=TerrainFadeAdmission{prior_tick:stream.stats().ticks,old,new};
        result.insert(id,Prior{row,key:c.key});
    }
    result
}
fn old_current(world:&World,p:&RetiredTerrainPair,expected_old:&Transform,expected_new:&Transform,c:Current,active:bool)->bool{
    let old=&p.old;
    world.get::<RetiredTerrainVisual>(old.earth)==Some(&p.marker())
        &&world.get::<GlobalStreamChunkPart>(old.earth).is_none()
        &&world.get::<Visibility>(old.earth)==Some(&if active{Visibility::Visible}else{Visibility::Hidden})
        &&world.get::<Visibility>(old.shell)==Some(&Visibility::Inherited)
        &&[old.earth,old.shell].into_iter().all(|e|world.get::<InheritedVisibility>(e).is_some_and(|v|v.get()==active)&&propagated(world,e,expected_old))
        &&world.get::<Transform>(old.earth).is_some_and(|t|same_pose(t,expected_old))
        &&(!active||[old.earth,old.shell].into_iter().all(|e|world.get::<SceneContactTag>(e)==Some(&SceneContactTag::Ignore)
            &&world.get::<NotShadowCaster>(e).is_some()))
        &&source_components(world,old,expected_new,c)
}
fn range_pair(pose:&Transform,c:Current,progress:f32)->Option<(VisibilityRange,VisibilityRange)>{
    // Both actual Earth/snow pairs were proven to use precisely this
    // propagated mesh origin. Same fixed cache-safe palette as decor.
    // A phase-zero incoming mesh can be CPU-culled from the shadow view.
    // Old is explicitly NotShadowCaster, so use the same fixed phase 1/16
    // start as the other native presenters; admit both actual CPU ranges.
    if !progress.is_finite()||!(0. ..=1.).contains(&progress){return None;}
    let d=pose.translation.distance(c.eye);
    let (out,inc)=fade_palette::pair(d,progress.max(1./16.))?;
    (out.is_visible_at_all(d)&&inc.is_visible_at_all(d)).then_some((out,inc))
}
fn publish(world:&mut World,p:&RetiredTerrainPair,c:Current,previous:Option<&Active>)->Option<Active>{
    let marker=p.marker();let id=p.new.request.spec.id;
    let stream=world.get_resource::<GlobalStreamRender>()?;
    let snow=world.get_resource::<GlobeSnow>()?;
    let pose=stream.terrain_fade_transform(marker)?;
    let started=previous.map_or(c.now,|p|p.started);
    let eased=fade_palette::clock::sample(started,c.now)?;
    if previous.is_some_and(|a|a.marker!=marker||a.key!=c.key)
        ||stream.active_entities(id)!=Some((p.new.earth,None))||stream.active_request(id)!=Some(p.new.request)
        ||!snow.resident.get(&id).is_some_and(|r|terrain_fade_snow_row_matches(r,&p.new))
        ||!pristine(world,id,c)||!exact_canonical(world,&p.new,false,&pose,c)
        ||!old_current(world,p,&previous.map_or(pose,|a|a.last_pose),&pose,c,previous.is_some()){
        return None;
    }
    if !exact_ranges(world,marker,previous){return None;}
    let(outgoing,incoming)=range_pair(&pose,c,eased)?;
    // Every actual root/child and current pair had exclusive preflight.
    // Renew before touching art; failure leaves the canonical new pair
    // fully opaque after the core's exact incoming-range restoration.
    if !world.resource_mut::<GlobalStreamRender>().terrain_fade_presented(marker){return None;}
    for e in [p.old.earth,p.old.shell]{
        let lease=TerrainFadeRangeLease{owner:marker,range:outgoing.clone()};
        let changed=world.get::<VisibilityRange>(e)!=Some(&outgoing)||world.get::<TerrainFadeRangeLease>(e)!=Some(&lease);
        let mut x=world.entity_mut(e);
        if previous.is_none(){
            // Range membership changes pipeline specialization in both PBR
            // passes. Dirt the component only on admission, never per phase.
            if let Some(mut mesh)=x.get_mut::<Mesh3d>(){mesh.set_changed();}
            x.insert((SceneContactTag::Ignore,NotShadowCaster,InheritedVisibility::VISIBLE));
        }
        x.get_mut::<GlobalTransform>().expect("preflighted old paired global pose").set_if_neq(GlobalTransform::from(pose));
        if changed{x.insert((outgoing.clone(),lease));}
    }
    {
        let mut old=world.entity_mut(p.old.earth);
        old.get_mut::<Transform>().expect("preflighted old paired local pose").set_if_neq(pose);
        if previous.is_none(){old.insert(Visibility::Visible);}
    }
    for e in [p.new.earth,p.new.shell]{
        let lease=TerrainFadeRangeLease{owner:marker,range:incoming.clone()};
        if world.get::<VisibilityRange>(e)!=Some(&incoming)||world.get::<TerrainFadeRangeLease>(e)!=Some(&lease){
            let mut x=world.entity_mut(e);
            if previous.is_none(){if let Some(mut mesh)=x.get_mut::<Mesh3d>(){mesh.set_changed();}}
            x.insert((incoming.clone(),lease));
        }
    }
    Some(Active{marker,key:c.key,started,last_pose:pose,outgoing,incoming})
}
fn clear_stream(world:&mut World){
    if world.contains_resource::<GlobalStreamRender>(){
        world.resource_scope(|world,mut stream:Mut<GlobalStreamRender>|stream.clear_terrain_fade(world));
    }
}
pub(super) fn clear(world:&mut World){
    if world.contains_resource::<Presenter>(){
        world.resource_scope(|world,mut state:Mut<Presenter>|{
            clear_stream(world);state.prior.clear();state.active=None;
        });
    }
}
fn synchronize(world:&mut World){
    world.resource_scope(|world,mut state:Mut<Presenter>|{
        let Some(c)=current(world)else{clear_stream(world);state.prior.clear();state.active=None;return;};
        if !world.resource_mut::<GlobalStreamRender>().enable_terrain_fade(){return;}
        let pair=world.resource::<GlobalStreamRender>().terrain_fade_pair().cloned();
        if let Some(pair)=pair{
            let accepted=state.active.is_some()||state.prior.get(&pair.old.request.spec.id).is_some_and(|prior|
                prior.key==c.key&&prior.row.prior_tick.checked_add(1)==Some(pair.created_tick)
                &&prior.row.old==pair.old&&prior.row.new==pair.new);
            let active=accepted.then(||publish(world,&pair,c,state.active.as_ref())).flatten();
            state.prior.clear();state.active=active;
            if state.active.is_some(){return;}
            clear_stream(world);
        }else{state.active=None;}
        // Up to one terrain pair; independent proven asset leases may coexist.
        // Unknown/modified ranges still leave the canonical atomic terrain path.
        state.prior=if no_ranges(world){prior_admissions(world,c)}else{BTreeMap::new()};
        let rows=state.prior.values().map(|p|p.row.clone()).collect();
        if !world.resource_mut::<GlobalStreamRender>().replace_terrain_fade_admissions(rows){state.prior.clear();}
    });
}
