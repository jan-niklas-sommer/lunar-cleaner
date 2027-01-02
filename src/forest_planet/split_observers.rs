//! E292 bounded two-local-view presentation of ONE actual world. Two
//! independent accepted observer disks, one stable terrain/decor owner and
//! exact per-view published charts. This grants no extra movement, heat,
//! collision, economy, camera or world owner; actual contact is separate.
use crate::{
    global_decor_bridge::GlobalDecorBridge,
    global_decor_runtime::{DecorPresentationBundle,DecorPresentationKey,SplitDecorObservers},
    global_decor_render::DecorBodyPose,
    global_decor_stream::SPLIT_NEAR_OBSERVER_M,
    global_streaming_render::GlobalStreamRender,
    preview_streaming_mesh::LocalFrame,
    streaming::ChunkId,
    preview_scene_contact::SceneContactTag,
    GlobeSnow,NativeSessionPlay,Pilot,SessionWetnessFrontier,SnowFrostOwner,WorldView,
};
use bevy::{asset::AssetId,camera::visibility::RenderLayers,math::DVec3,prelude::*};

pub(crate) const PRIMARY_ROAD_LAYER:usize=54;
pub(crate) const PARTNER_ROAD_LAYER:usize=55;


fn unit(q:DVec3)->Option<DVec3>{
    let scale=q.abs().max_element();
    if !q.is_finite()||!scale.is_finite()||scale<=0.{return None;}
    (q/scale).try_normalize().filter(|v|v.is_finite())
}
fn arc(a:DVec3,b:DVec3,radius:f64)->f64{a.cross(b).length().atan2(a.dot(b))*radius}
fn admitted_pair(primary:DVec3,peer:Option<DVec3>,radius:f64)->Result<(DVec3,Option<DVec3>),&'static str>{
    let a=unit(primary).ok_or("invalid primary split observer")?;
    if !radius.is_finite()||radius<=0.{return Err("invalid split planet radius");}
    let b=peer.and_then(unit);
    Ok((a,b))
}
/// Call once from the native canonical actual accepted bodies, before the
/// existing stage/publish. A valid far body requests its own bounded terrain
/// disk, not a second world. Returning false means invalid or no two-observer
/// capacity. Preserve P1; withhold P2 input until actual physical proof.
/// No camera guess is authority.
/// Even identical physical directions retain two logical observer slots,
/// while terrain and decor naturally deduplicate stable world IDs.
pub(crate) fn set_pair(stream:&mut GlobalStreamRender,primary:DVec3,peer:Option<DVec3>)
    ->Result<bool,&'static str>{
    let (a,b)=admitted_pair(primary,peer,stream.terrain().radius_m())?;
    if let Some(b)=b.filter(|_|stream.state().settings().max_observers>=2){
        stream.set_observers(&[a,b])?;
        Ok(true)
    }else{
        stream.set_observers(&[a])?;
        Ok(false)
    }
}
fn same_direction(a:DVec3,b:DVec3)->bool{
    unit(a).zip(unit(b)).is_some_and(|(a,b)|a.distance_squared(b)<=1e-20)
}
/// Register after the exact shared terrain publish and BEFORE the existing
/// sole `native_decor_tick`. The foreign bridge need not be edited: the same
/// GlobalDecorRuntime reads this explicit local-only source in tick_with.
/// Actual selected V19 Host body, same world/profile and both exact requested
/// combined terrain directions are independently checked; a far camera alone
/// cannot mint or maintain a second decor observer.
pub(crate) fn publish_decor_pair(world:&mut World){
    let source=(||{
        let play=world.get_resource::<NativeSessionPlay>()?;
        if !play.bridge.local_split_selected()||play.bridge.hd_network_quarantined()||play.fatal_visual||play.bridge.fault().is_some(){return None;}
        let pilot=world.get_resource::<Pilot>()?;let view=world.get_resource::<WorldView>()?;
        let peer=unit(crate::native_split::observer_direction(world,play)?)?;
        let primary=unit(pilot.dir)?;
        let stream=world.get_resource::<GlobalStreamRender>()?;
        let [a,b]=stream.published_observers()? else{return None;};
        if !view.layout.matches_terrain(stream.terrain())||stream.frame()!=pilot.frame||!same_direction(primary,*a)||!same_direction(peer,*b){return None;}
        SplitDecorObservers::from_published(&view.layout,&view.terrain,primary,peer,pilot.frame).ok()
    })();
    if let Some(source)=source{world.insert_resource(source);}else{world.remove_resource::<SplitDecorObservers>();}
}

#[derive(Clone,Copy)]
struct ChartRoad{
    key:DecorPresentationKey,frame:LocalFrame,
    mesh:Option<(Entity,AssetId<Mesh>)>,requires_mesh:bool,
}
#[derive(Resource)]
struct SplitChartPublication{charts:[ChartRoad;2]}
fn chart_road_current(world:&World,row:ChartRoad,frame:LocalFrame,layer:usize)->bool{
    let Some((entity,mesh))=row.mesh else{return !row.requires_mesh;};
    let expected=DecorBodyPose::from_frame(row.frame).transform(frame);
    let Some(material)=crate::global_materials::shared_ground_handle(world)else{return false;};
    row.requires_mesh
        &&world.get::<Mesh3d>(entity).is_some_and(|m|m.0.id()==mesh)
        &&world.get_resource::<Assets<Mesh>>().is_some_and(|a|a.get(mesh).is_some_and(|m|m.count_vertices()>0))
        &&world.get::<MeshMaterial3d<crate::global_materials::Ground>>(entity).is_some_and(|m|m.0==material)
        &&world.get::<RenderLayers>(entity).is_some_and(|l|*l==RenderLayers::layer(layer))
        &&matches!(world.get::<SceneContactTag>(entity),Some(SceneContactTag::Ignore))
        &&world.get::<Visibility>(entity).is_some_and(|v|*v!=Visibility::Hidden)
        &&world.get::<Transform>(entity).is_some_and(|t|t.translation.distance_squared(expected.translation)<1e-8
            &&t.rotation.dot(expected.rotation).abs()>1.-1e-6&&t.scale.distance_squared(expected.scale)<1e-8)
}
/// Reuse one chart's existing DRAWABLE, not its approval for a new pair.
/// Final dual-pigment, observer and combined chart checks remain mandatory.
pub(crate) fn retained_chart_road_current(world:&World,index:usize,key:DecorPresentationKey,
    patch_frame:LocalFrame,road:Option<(Entity,AssetId<Mesh>)>,requires_mesh:bool,frame:LocalFrame)->bool{
    let Some(row)=world.get_resource::<SplitChartPublication>().and_then(|p|p.charts.get(index)).copied()else{return false;};
    let layer=match index{0=>PRIMARY_ROAD_LAYER,1=>PARTNER_ROAD_LAYER,_=>return false};
    row.key==key&&row.frame==patch_frame&&row.mesh==road&&row.requires_mesh==requires_mesh&&chart_road_current(world,row,frame,layer)
}
fn chart_pair_current(world:&World,frame:LocalFrame)->bool{
    let Some(proof)=world.get_resource::<SplitChartPublication>()else{return false;};
    let [a,b]=proof.charts;
    let Some(bridge)=world.get_resource::<GlobalDecorBridge>()else{return false;};
    bridge.decor().presentation_key()==Some(a.key)&&bridge.decor().peer_presentation_key()==Some(b.key)
        &&bridge.applied_presentation()==Some(a.key)
        &&a.mesh.zip(b.mesh).is_none_or(|(a,b)|a.0!=b.0&&a.1!=b.1)
        &&crate::global_materials::split_habitat_is_current(world,a.key,b.key)
        &&chart_road_current(world,a,frame,PRIMARY_ROAD_LAYER)&&chart_road_current(world,b,frame,PARTNER_ROAD_LAYER)
}
/// Native existing road/habitat owner calls ONLY after both real chart
/// patches have been installed and bridge accepted the exact primary key.
/// Mesh witnesses must be actual nonempty joined road ECS entities, with
/// exactly view-exclusive layers and shared material. Empty charts require
/// no dummy mesh. Every subsequent peer read revalidates the live roots,
/// rebase transforms, exact keys and actual dual body-space material stamp.
pub(crate) fn acknowledge_chart_pair(world:&mut World,bundle:&DecorPresentationBundle,roads:[Option<(Entity,AssetId<Mesh>)>;2],frame:LocalFrame)->Result<(),String>{
    let Some(peer)=bundle.peer.as_ref()else{return Err("actual second decor chart absent".into());};
    let terrain=world.get_resource::<GlobalStreamRender>().ok_or("actual split terrain owner missing")?.terrain();
    for patch in [&bundle.primary,peer]{
        let ground=terrain.ground_position(patch.key.anchor).ok_or("actual split chart anchor missing")?;
        if LocalFrame::from_radial(ground,patch.key.anchor).map_err(str::to_owned)?!=patch.frame{return Err("foreign split chart local frame".into());}
    }
    let charts=[ChartRoad{key:bundle.primary.key,frame:bundle.primary.frame,mesh:roads[0],requires_mesh:!bundle.primary.layout.roads.is_empty()},
        ChartRoad{key:peer.key,frame:peer.frame,mesh:roads[1],requires_mesh:!peer.layout.roads.is_empty()}];
    world.insert_resource(SplitChartPublication{charts});
    if !chart_pair_current(world,frame){world.remove_resource::<SplitChartPublication>();return Err("actual split road/habitat pair not completely published".into());}
    Ok(())
}
/// Current unchanged chart pair after actual root rebase. No geometry
/// generation or new token: only the previously installed exact chart rows
/// can continue to certify; a lost source must be really rebuilt.
pub(crate) fn refresh_chart_pair(world:&mut World,frame:LocalFrame)->Result<(),String>{
    if chart_pair_current(world,frame){Ok(())}else{
        world.remove_resource::<SplitChartPublication>();Err("actual retained split chart pair unavailable".into())
    }
}
pub(crate) fn revoke_chart_pair(world:&mut World){world.remove_resource::<SplitChartPublication>();}
/// Real currently published canonical Frost rows over all possibly
/// intersecting NEAR Earth cells, not the host-center `snow_ready` cache.
/// Exact owner/frontier, request, parent, actual mesh and nonpending state.
fn frost_region_current(world:&World,play:&NativeSessionPlay,stream:&GlobalStreamRender,ids:&[ChunkId])->bool{
    if !stream.snow_pairing_enabled()||!play.history_ready||!play.snow_ready||play.fatal_visual||play.bridge.fault().is_some(){return false;}
    let Some(snow)=world.get_resource::<GlobeSnow>()else{return false;};
    let Some(SnowFrostOwner::Native{frontier,extended})=snow.frost_owner else{return false;};
    let actual=SessionWetnessFrontier::from_session(&play.bridge);
    if extended!=play.bridge.scene_world_identity()||frontier.role!=actual.role||frontier.world!=actual.world
        ||frontier.binding!=actual.binding||frontier.sequence!=actual.sequence||frontier.area!=actual.area{return false;}
    let Some(meshes)=world.get_resource::<Assets<Mesh>>()else{return false;};
    ids.iter().all(|id|{
        if play.pending.contains(id){return false;}
        let (Some(row),Some((parent,_)),Some(request))=(snow.resident.get(id),stream.active_entities(*id),stream.active_request(*id))else{return false;};
        row.parent==parent&&row.request==request&&row.built_tick<=stream.stats().ticks&&row.part.as_ref().is_none_or(|(e,mesh)|
            world.get::<ChildOf>(*e).is_some_and(|p|p.parent()==parent)&&world.get::<Mesh3d>(*e).is_some_and(|m|m.0==*mesh)
                &&world.get::<Visibility>(*e)==Some(&Visibility::Inherited)&&meshes.get(mesh).is_some())
    })
}
/// Actual accepted two bodies, current terrain and independent complete
/// current Frost+decor prefix around P2. Near fallback may still use the
/// acknowledged shared chart. Far P2 must have the complete actual independent
/// chart pair and source stamps; no readiness based on a far center alone.
/// Actual authoritative body/paid/wood/optical contact checks remain required.
pub(crate) fn peer_ready(world:&World,play:&NativeSessionPlay,primary:DVec3,peer:DVec3,frame:LocalFrame,reach_m:f64)->bool{
    peer_ready_padded(world,play,primary,peer,frame,reach_m,0.)
}
/// Pad the actual complete P2 source by the exact maximum accepted next
/// frame travel. This covers the *post*-movement body/optics, not merely
/// the prior center, and must be satisfied before any independent motion.
pub(crate) fn peer_ready_padded(world:&World,play:&NativeSessionPlay,primary:DVec3,peer:DVec3,frame:LocalFrame,
        reach_m:f64,padding_m:f64)->bool{
    if !play.bridge.local_split_selected()||!reach_m.is_finite()||reach_m<0.||!padding_m.is_finite()||padding_m<0.{return false;}
    let source_radius=24_f64.max(reach_m+16.)+padding_m;
    if !source_radius.is_finite(){return false;}
    let Some(stream)=world.get_resource::<GlobalStreamRender>()else{return false;};
    let Ok((a,Some(b)))=admitted_pair(primary,Some(peer),stream.terrain().radius_m())else{return false;};
    let Some([selected_a,selected_b])=stream.published_observers()else{return false;};
    if stream.frame()!=frame||!same_direction(a,*selected_a)||!same_direction(b,*selected_b)||!stream.visible_earth_at(world,a){return false;}
    let Some(ids)=stream.visible_near_region(world,b,source_radius)else{return false;};
    if !frost_region_current(world,play,stream,&ids)||play.object_stamp.is_none()
        ||play.bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())!=play.object_stamp
        ||play.object_scene_frame!=Some(frame)||play.object_guest_session!=play.bridge.guest_session(){return false;}
    let Some(bridge)=world.get_resource::<GlobalDecorBridge>()else{return false;};
    let status=bridge.status();let paired=bridge.decor().peer_presentation_key().is_some();
    if (paired||arc(a,b,stream.terrain().radius_m())>SPLIT_NEAR_OBSERVER_M)&&!chart_pair_current(world,frame){return false;}
    status.error.is_none()&&status.terrain_ready
        &&status.view.is_some_and(|view|view.frame==frame&&view.stream_tick==stream.stats().ticks&&same_direction(view.observer,a))
        &&bridge.applied_presentation().is_some()&&bridge.applied_presentation()==bridge.decor().presentation_key()
        &&bridge.decor().ready_within_split(world,a,b,source_radius)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn independent_far_and_duplicate_accepted_observer_requests_remain_real(){
        for r in [1000.,2000.,6250.]{
            let a=DVec3::Y;
            let around=|m:f64|DVec3::new((m/r).sin(),(m/r).cos(),0.);
            let (primary,near)=admitted_pair(a,Some(around(9.9)),r).unwrap();
            assert_eq!(primary,a);assert!(near.is_some());
            assert!(admitted_pair(a,Some(around(1000_f64.min(r))),r).unwrap().1.is_some());
            assert_eq!(admitted_pair(a,Some(-a),r).unwrap(),(a,Some(-a)));
            assert_eq!(admitted_pair(a,Some(DVec3::ZERO),r).unwrap(),(a,None));
            assert_eq!(admitted_pair(a,Some(a),r).unwrap(),(a,Some(a)));
            assert!(admitted_pair(DVec3::ZERO,Some(a),r).is_err());
        }
    }
}
