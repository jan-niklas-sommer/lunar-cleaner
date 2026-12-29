//! E254: one bounded native optical draw owner. Uses the actual published
//! original Earth mesh handles and exact same wet atlas/one water HDR view.
//! No second camera, texture producer, collision geometry or heat authority.
use super::*;
use bevy::{asset::{AssetEventSystems,AssetId},camera::{primitives::Aabb,
    visibility::{RenderLayers,VisibilitySystems}},pbr::MaterialPlugin,transform::TransformSystems};
use global_materials::{Ground,PublishedWetAtlas,WetMirror,WetGroundSkyFallback,ground_wet_atlas,shared_ground_handle};
use global_streaming_render::{WaterReflectionReady,current_reflection_camera};
use streaming::{ChunkId,ChunkLod};
use std::collections::{BTreeMap,BTreeSet};

const MAX_DRAWS:usize=4;
const MAX_TILES:usize=64;
const RANGE_M:f64=22.;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
struct SessionKey {generation:u64,world:replica::WorldIdentity,role:SessionRole,guest:Option<u64>}
#[derive(Clone,Copy)]
struct SceneRead {key:SessionKey,frame:LocalFrame,radius:f64,resolution:u32,side:u16}
#[derive(Component,Clone,Copy,Debug,Eq,PartialEq)]
struct WetDrawTag {source:Entity,chunk:ChunkId}
#[derive(Clone)]
struct Draw {tag:WetDrawTag,entity:Entity,request:ChunkMeshRequest,mesh:AssetId<Mesh>}
struct Wanted {tag:WetDrawTag,request:ChunkMeshRequest,mesh:Handle<Mesh>,
    transform:Transform,global:GlobalTransform,bounds:Aabb,layers:RenderLayers}
#[derive(Default,Resource)]
struct WetScene {
    key:Option<SessionKey>,serial:Option<u64>,atlas:Option<AssetId<Image>>,side:u16,
    bytes:Vec<u8>,points:Vec<(ChunkId,DVec3)>,
    material:Option<Handle<WetMirror>>,draws:BTreeMap<ChunkId,Draw>,
}
pub(super) fn install(app:&mut App) {
    if std::env::var_os("FOREST_WATER_REFLECTION_CANDIDATE").as_deref()!=Some(std::ffi::OsStr::new("1"))
        ||!app.world().contains_resource::<native_book::NativeBookController>(){return;}
    app.add_plugins(MaterialPlugin::<WetMirror>::default())
        .insert_resource(WetGroundSkyFallback).init_resource::<WetScene>()
        .add_systems(PostUpdate,synchronize.after(native_object_scene)
            .after(native_book::NativeBookVisibilityReady)
            .after(TransformSystems::Propagate).after(VisibilitySystems::VisibilityPropagate)
            .after(WaterReflectionReady).before(VisibilitySystems::CheckVisibility).before(AssetEventSystems));
}
fn current_scene(world:&World)->Option<SceneRead>{
    let state=world.get_resource::<NativeVisualSession>()?;
    let play=world.get_resource::<NativeSessionPlay>()?;
    let pilot=world.get_resource::<Pilot>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;
    let view=world.get_resource::<WorldView>()?;
    let decor=world.get_resource::<GlobalDecorBridge>()?;
    let published=decor.status().view?;
    let center=view.center?;
    let stamp=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    let role=play.bridge.role();let guest=play.bridge.guest_session();
    let frost=play.bridge.surface()?;
    if !state.active||play.fatal_visual||play.bridge.fault().is_some()
        ||!play.history_ready||!play.snow_ready||play.object_scene_frame!=Some(pilot.frame)
        ||play.object_stamp!=Some(stamp)||play.object_guest_session!=guest
        ||(role==SessionRole::Guest&&(guest.is_none()||play.guest_camera_frame!=Some(pilot.frame)))
        ||!world.get_resource::<cozy_menu::FieldState>()?.is_hidden()
        ||world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.blocks_input())
        ||!stream.observers_ready()||stream.frame()!=pilot.frame||stream.stats().last_error.is_some()
        ||decor.status().error.is_some()||published.frame!=pilot.frame||published.stream_tick!=stream.stats().ticks
        ||center.distance_squared(published.observer)>1e-20||decor.applied_presentation().is_none()
        ||decor.applied_presentation()!=decor.decor().presentation_key()
        ||(play.normal_tree_tag.is_some()&&!normal_foot_is_current(play,pilot,stream,Some(decor),
            world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>()))
    {return None;}
    let radius=frost.radius_m();
    if radius.to_bits()!=stream.terrain().radius_m().to_bits(){return None;}
    Some(SceneRead{key:SessionKey{generation:state.generation,world:play.bridge.extended_world_identity()?,role,guest},
        frame:pilot.frame,radius,resolution:frost.face_resolution(),side:stream.state().grid().side()})
}
/// Exact FrostFace rectangle -> ChunkGrid chart (coordinate signs differ).
/// Half-open rational bins, including true nonzero cell areas crossing a
/// chunk seam. No inferred adjacent face, float rounding or root radius.
fn chunk_bins(face:u8,x0:u32,x1:u32,y0:u32,y1:u32,res:u32,n:u32)
    ->Option<(u32,u32,u32,u32)>{
    if x0>=x1||y0>=y1||x1>res||y1>res||n==0||res==0{return None;}
    let(u0,u1,v0,v1)=match face{
        0=>(y0,y1,res-x1,res-x0),1=>(y0,y1,x0,x1),
        2=>(x0,x1,res-y1,res-y0),3|4=>(x0,x1,y0,y1),
        5=>(res-x1,res-x0,y0,y1),_=>return None,
    };
    let bins=|lo:u32,hi:u32|->Option<(u32,u32)>{
        let first=(u64::from(lo)*u64::from(n)/u64::from(res))as u32;
        let last=((u64::from(hi)*u64::from(n)-1)/u64::from(res))as u32;
        (first<=last&&last<n&&last-first<=1).then_some((first,last))
    };
    let (u0,u1)=bins(u0,u1)?;let(v0,v1)=bins(v0,v1)?;
    Some((u0,u1,v0,v1))
}
fn coverage(atlas:&PublishedWetAtlas<'_>,side:u16,radius:f64)->Option<Vec<(ChunkId,DVec3)>>{
    let res=atlas.resolution;let edge=atlas.edge;let n=u32::from(side);
    // The true selected fine raster is much smaller than one render chunk.
    // Reject unsupported coarse profiles instead of expanding a whole planet.
    if atlas.tiles.len()>MAX_TILES||edge.checked_mul(n)? > res
        ||4.*radius*f64::from(edge)/f64::from(res)>4.0{return None;}
    let mut result=Vec::new();
    for tile in &atlas.tiles{
        let face=thaw::FrostFace::ALL.get(usize::from(tile.face))?;
        let x=tile.x.checked_mul(edge)?;let y=tile.y.checked_mul(edge)?;
        let tile_bins=chunk_bins(tile.face,x,x+edge,y,y+edge,res,n)?;
        let mut per_tile=BTreeMap::new();
        // Fast path: one real wet byte already proves the one containing
        // chunk. Only boundary-straddling tiles need per-positive-cell bins.
        let positive=tile.cells.iter().enumerate().filter(|(_,v)|**v>0);
        let single=tile_bins.0==tile_bins.1&&tile_bins.2==tile_bins.3;
        for (index,_) in positive{
            let cx=x+index as u32%edge;let cy=y+index as u32/edge;
            let dir=face.direction(2.*(f64::from(cx)+0.5)/f64::from(res)-1.,
                2.*(f64::from(cy)+0.5)/f64::from(res)-1.);
            let(u0,u1,v0,v1)=if single{tile_bins}else{
                chunk_bins(tile.face,cx,cx+1,cy,cy+1,res,n)?
            };
            for v in v0..=v1{for u in u0..=u1{
                let id=ChunkId(u32::from(tile.face)*n*n+v*n+u);
                per_tile.entry(id).or_insert(dir);
            }}
            if single{break;}
        }
        if per_tile.len()>4{return None;}
        result.extend(per_tile);
        if result.len()>MAX_TILES*4{return None;}
    }
    Some(result)
}
fn wanted(world:&World,stream:&GlobalStreamRender,ground:&Handle<Ground>,id:ChunkId)->Option<Wanted>{
    let request=stream.active_request(id)?;
    if request.spec.lod!=ChunkLod::Near{return None;}
    let(source,_)=stream.active_entities(id)?;
    let mark=world.get::<GlobalStreamChunkPart>(source)?;
    let mesh=world.get::<Mesh3d>(source)?.0.clone();
    if mark.staged||mark.layer!=StreamSurfaceLayer::Earth||mark.request!=request
        ||world.get::<Visibility>(source)!=Some(&Visibility::Visible)
        ||!world.get::<InheritedVisibility>(source)?.get()
        ||world.get::<MeshMaterial3d<Ground>>(source)?.0.id()!=ground.id()
        ||world.get::<MeshMaterial3d<StandardMaterial>>(source).is_some()
        ||world.get::<ChildOf>(source).is_some()
        ||world.get_resource::<Assets<Mesh>>()?.get(&mesh).is_none(){return None;}
    let transform=*world.get::<Transform>(source)?;
    let global=*world.get::<GlobalTransform>(source)?;
    let bounds=*world.get::<Aabb>(source)?;
    let layers=world.get::<RenderLayers>(source).cloned().unwrap_or_default();
    if !transform.translation.is_finite()||!transform.rotation.is_finite()||!transform.scale.is_finite()
        ||!global.affine().is_finite()||GlobalTransform::from(transform)!=global
        ||!bounds.center.is_finite()||!bounds.half_extents.is_finite()
        ||!layers.intersects(&RenderLayers::default()){return None;}
    Some(Wanted{tag:WetDrawTag{source,chunk:id},request,mesh,transform,global,bounds,layers})
}
fn release_draw(world:&mut World,draw:Draw){
    if world.get::<WetDrawTag>(draw.entity)==Some(&draw.tag){let _=world.despawn(draw.entity);}
}
fn release_draws(world:&mut World,state:&mut WetScene){
    for (_,draw) in std::mem::take(&mut state.draws){release_draw(world,draw);}
    if let Some(material)=state.material.take(){
        if let Some(mut assets)=world.get_resource_mut::<Assets<WetMirror>>(){let _=assets.remove(material.id());}
    }
}
fn clear(world:&mut World,state:&mut WetScene){
    release_draws(world,state);*state=WetScene::default();
}
fn reconcile(world:&mut World,state:&mut WetScene,read:SceneRead,camera:Entity)->Option<()>{
    if world.get::<GlobalCamera>(camera).is_none(){return None;}
    let pose=world.get::<GlobalTransform>(camera)?;
    let local=world.get::<Transform>(camera)?;
    if world.get::<ChildOf>(camera).is_some()||GlobalTransform::from(*local)!=*pose
        ||!pose.affine().is_finite(){return None;}
    let eye=pose.translation().as_dvec3();
    let observer=read.frame.local_to_body(eye).try_normalize()?;
    let ground_handle=shared_ground_handle(world)?;
    let (derived,reuse,desired)={
        let ground=world.get_resource::<Assets<Ground>>()?.get(&ground_handle)?;
        let image_handle=ground_wet_atlas(ground);
        let image=world.get_resource::<Assets<Image>>()?.get(image_handle)?;
        let atlas=world.get_resource::<MeltWetness>()?.published_atlas(image_handle.id(),image,read.radius,read.resolution)?;
        if state.atlas==Some(image_handle.id())&&state.serial==Some(atlas.serial)
            &&state.bytes.as_slice()!=atlas.bytes{return None;} // unexpected external mutation
        if state.atlas!=Some(image_handle.id())||state.serial!=Some(atlas.serial)||state.side!=read.side{
            let next=coverage(&atlas,read.side,read.radius)?;
            state.atlas=Some(image_handle.id());state.serial=Some(atlas.serial);state.side=read.side;
            state.bytes.clear();state.bytes.extend_from_slice(atlas.bytes);state.points=next;
        }
        let stream=world.get_resource::<GlobalStreamRender>()?;
        let mut ranked:BTreeMap<ChunkId,f64>=BTreeMap::new();
        for &(id,dir) in &state.points{
            let distance=dir.distance(observer)*read.radius;
            if distance.is_finite()&&distance<RANGE_M{
                ranked.entry(id).and_modify(|d|*d=(*d).min(distance)).or_insert(distance);
            }
        }
        let mut ranked:Vec<_>=ranked.into_iter().collect();
        // A small tie bias retains already-present draws without changing
        // shader coverage or admitting a fifth source.
        let score=|(id,d):(ChunkId,f64)|d - if state.draws.contains_key(&id){1.0}else{0.0};
        ranked.sort_by(|a,b|score(*a).total_cmp(&score(*b)).then(a.0.cmp(&b.0)));
        let desired:Vec<_>=ranked.into_iter().filter_map(|(id,_)|wanted(world,stream,&ground_handle,id))
            .take(MAX_DRAWS).collect();
        let derived=WetMirror::from_ground(ground)?;
        let reuse=state.material.as_ref().and_then(|h|world.get_resource::<Assets<WetMirror>>()?.get(h))
            .is_some_and(|m|m.matches_ground(ground));
        (derived,reuse,desired)
    };
    if desired.is_empty(){release_draws(world,state);return Some(());}
    if !reuse{
        release_draws(world,state);
        state.material=Some(world.get_resource_mut::<Assets<WetMirror>>()?.add(derived));
    }
    let material=state.material.as_ref()?.clone();
    let keep:BTreeSet<_>=desired.iter().map(|w|w.tag.chunk).collect();
    let gone:Vec<_>=state.draws.keys().filter(|id|!keep.contains(*id)).copied().collect();
    for id in gone{if let Some(old)=state.draws.remove(&id){release_draw(world,old);}}
    for w in desired{
        let existing=state.draws.get(&w.tag.chunk).filter(|old|
            old.tag==w.tag&&old.request==w.request&&old.mesh==w.mesh.id()
            &&world.get::<WetDrawTag>(old.entity)==Some(&w.tag)
            &&world.get::<SceneContactTag>(old.entity)==Some(&SceneContactTag::Ignore)
            &&world.get::<Mesh3d>(old.entity).is_some_and(|m|m.id()==w.mesh.id())
            &&world.get::<MeshMaterial3d<WetMirror>>(old.entity).is_some_and(|m|m.0.id()==material.id())
            &&world.get::<ChildOf>(old.entity).is_none()).map(|old|old.entity);
        if let Some(entity)=existing{
            // Exact source rebasing and bounds are copied before visibility
            // and asset extraction, not inferred from previous transforms.
            world.entity_mut(entity).insert((w.transform,w.global,w.bounds,w.layers,Visibility::Visible,InheritedVisibility::VISIBLE));
        }else{
            if let Some(old)=state.draws.remove(&w.tag.chunk){release_draw(world,old);}
            let mesh=w.mesh.id();
            let entity=world.spawn((Name::new("E254 wet optical same-mesh draw"),w.tag,
                Mesh3d(w.mesh),MeshMaterial3d(material.clone()),w.transform,w.global,w.bounds,w.layers,
                Visibility::Visible,InheritedVisibility::VISIBLE,SceneContactTag::Ignore,
                bevy::light::NotShadowCaster,bevy::light::NotShadowReceiver)).id();
            state.draws.insert(w.tag.chunk,Draw{tag:w.tag,entity,request:w.request,mesh});
        }
    }
    debug_assert!(state.draws.len()<=MAX_DRAWS);
    Some(())
}
fn synchronize(world:&mut World){
    world.resource_scope(|world,mut state:Mut<WetScene>|{
        let Some(read)=current_scene(world)else{clear(world,&mut state);return;};
        let Some(camera)=current_reflection_camera(world)else{clear(world,&mut state);return;};
        if state.key!=Some(read.key){clear(world,&mut state);state.key=Some(read.key);}
        if reconcile(world,&mut state,read,camera).is_none(){clear(world,&mut state);}
    });
}
