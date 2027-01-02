//! E267 read-only actual remote Host chassis. Guest remains its existing
//! genuine foot player: never instantiate a second vehicle/garage, physics,
//! tool controller, authority or standing proxy for an occupied Host seat.
//! Original GLB paths/LOD are reused, and a current confirmed v6 snapshot
//! is the only source of body-space transform and visual work readback.
use super::*;
use crate::transport::{FleetPoseFrame,FleetRigPose,FleetTier,FleetVisualHit,FleetVisualWork,HostPresence};
use bevy::world_serialization::WorldInstanceReady;
use crate::fleet::{RemoteFleetArtFrame,RemoteFleetArtRead};
use crate::native_visuals::remote_player::{DriverSeatFrame,RemoteFleetSeatRead,RemoteSeatPresent};

#[path="forest_session_remote_fleet_fade.rs"]
pub(super) mod lod_fade;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct RigKey { world:replica::WorldIdentity, session:u64, generation:u64, tier:FleetTier }
#[derive(Component)]
struct RemoteFleetRig { key:RigKey, lod:u8 }
#[derive(Component)]
struct RemoteFleetAssetReady{seat:Entity}
/// Original actual device-state read on this visible remote chassis. Only
/// confirmed source/object-current hits survive the gate. This is read-only
/// input for future reuse of the existing device/seat animation renderer,
/// not a synthetic impact, second effect authorizer or paid area receipt.
#[derive(Component,Clone,Copy)]
pub(super) struct RemoteFleetWorkRead {
    pub confirmed_frame:u64,
    pub driven:bool,
    pub work:FleetVisualWork,
    pub contacts_current:bool,
}

pub(super) fn install(app:&mut App){
    // Same view/scene update. No extra camera, controller or physics plugin.
    // Run without a session too so a closed/replaced guest never leaves art.
    app.init_resource::<RemoteFleetArtRead>()
        .add_systems(Update,present.after(sync_snow).in_set(RemoteSeatPresent).before(crate::fleet::FleetArtSet::Joints));
}

// Exact original GLB anchor names, present in all three LOD headers of
// each actual tier. No accepted substitute rig or guessed heater socket.
fn required(tier:FleetTier)->&'static [&'static str]{match tier{
    FleetTier::GClass=>&["Seat_Driver","Joint_Steer_FL","Joint_Steer_FR","Joint_Wheel_FL","Joint_Wheel_FR","Joint_Wheel_RL","Joint_Wheel_RR","Joint_Gauge_Speed","Joint_Gauge_Load","Joint_Control"],
    FleetTier::Cessna=>&["Seat_Driver","Joint_Wheel_ML","Joint_Wheel_MR","Joint_Steer_N","Joint_Wheel_N","Joint_Gauge_Speed","Joint_Gauge_Height","Joint_Control","Joint_Propeller"],
    FleetTier::Unimog=>&["Seat_Driver","Joint_Steer_FL","Joint_Steer_FR","Joint_Wheel_FL","Joint_Wheel_FR","Joint_Wheel_RL","Joint_Wheel_RR","Joint_Gauge_Speed","Joint_Gauge_Load","Joint_Control","Joint_HeatYaw","Joint_HeatPitch","Heat_Aux","Heat_Front"],
    FleetTier::Hovercraft=>&["Seat_Driver","Joint_Gauge_Speed","Joint_Gauge_Energy","Joint_Gauge_Work","Joint_Control","Joint_Propeller","Joint_HeatYaw","Joint_HeatPitch","Heat_Aux","Heat_Aux_L","Heat_Aux_R","Heat_Front"],
    FleetTier::Ufo=>&["Seat_Driver","Heat_Down","Joint_Halo"],
}}
fn loaded(ready:On<WorldInstanceReady>,roots:Query<&RemoteFleetRig>,children:Query<&Children>,nodes:Query<(Option<&Name>,Has<Mesh3d>)>,mut commands:Commands){
    let Ok(rig)=roots.get(ready.entity) else{return;};
    let required=required(rig.key.tier);let mut counts=[0usize;15];let mut drawable=0usize;let mut seat=None;
    for child in children.iter_descendants(ready.entity){
        let Ok((name,mesh))=nodes.get(child) else{continue;};
        if let Some(i)=name.and_then(|n|required.iter().position(|k|*k==n.as_str())){counts[i]+=1;if i==0{seat=Some(child);}}
        if mesh {
            drawable+=1;
            // Explicitly presentation-only on guest. Do not tag remote art
            // as an independent heat/solid gameplay authority or install a
            // second remote collision body. Real host owns physical queries.
            commands.entity(child).insert(SceneContactTag::Ignore);
        }
    }
    if drawable>0&&counts[..required.len()].iter().all(|n|*n==1){
        commands.entity(ready.entity).insert(RemoteFleetAssetReady{seat:seat.expect("unique authored seat validated")});
    }else{
        error!("E267 remote original chassis lacks unique required drawable/seat/joint/outlet anchors; hidden");
    }
}

fn transform(frame:LocalFrame,rig:FleetRigPose,profiles:&FleetProfiles)->Option<Transform>{
    let pos=frame.body_to_local(DVec3::from_array(rig.origin_body)).as_vec3();
    let forward=frame.vector_to_local(DVec3::from_array(rig.forward)).as_vec3();
    let up=frame.vector_to_local(DVec3::from_array(rig.up)).as_vec3();
    if !pos.is_finite()||!forward.is_finite()||!up.is_finite()||forward.cross(up).length_squared()<0.5{return None;}
    let mut pose=Transform::from_translation(pos).looking_to(forward,up);
    if rig.tier==FleetTier::Cessna&&rig.altitude_m>profiles.clearance_m{
        // Same art-only banking as local Fleet; never changes the confirmed
        // mechanical basis or the local Guest movement/camera state.
        pose.rotate_local_z(-rig.steer as f32*0.18);
    }
    Some(pose)
}
fn local_hit(hit:FleetVisualHit,pilot:&Pilot)->bool{
    let q=match hit{FleetVisualHit::Ground{direction}=>DVec3::from_array(direction),FleetVisualHit::Object{body,..}=>DVec3::from_array(body).normalize()};
    // Real native guest decor certifies at least the existing 24m local
    // near region, not the global budget. A distant Host contact is never
    // shown as a local verified object/ground hit merely from its packet.
    arc(q,pilot.dir)<=24.
}
fn visual_work(play:&NativeSessionPlay,view:&WorldView,pilot:&Pilot,snapshot:&FleetPoseFrame,rig:FleetRigPose,session:u64)->RemoteFleetWorkRead{
    let driven=matches!(snapshot.host,HostPresence::Driver{rig_generation} if rig_generation==rig.generation);
    let stamp=play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp());
    // native_decor_tick sets center to this exact observer only when the
    // real local_ready_current and home readiness witnesses pass. A stale
    // nonempty center is not proof of currently loaded receiving geometry.
    let scene_current=play.snow_ready&&play.history_ready&&!play.fatal_visual&&view.center==Some(pilot.dir)
        &&play.object_scene_frame==Some(pilot.frame)&&stamp.is_some()&&stamp==play.object_stamp&&play.object_guest_session==Some(session);
    let source=play.bridge.source_sequence();
    let object_revision=stamp.map(|s|s.revision);
    // The latest actual paired frost/object frontier must equal the snapshot
    // for confirmed endpoints. A newer mark could have changed the receiving
    // surface since this visual witness. Aim alone remains cosmetic, never a hit.
    let contacts_current=scene_current&&source==Some(snapshot.source_sequence)&&object_revision==Some(snapshot.object_revision)
        &&source.is_some_and(|n|snapshot.contacts_ready(n,object_revision))
        &&[rig.work.front,rig.work.auxiliary].into_iter().flatten().all(|hit|local_hit(hit,pilot));
    let mut work=rig.work;
    if !driven||!scene_current {work=FleetVisualWork::default();}
    else if !contacts_current {
        // A genuine confirmed emission state can exist without a local hit.
        // Never reconstruct a contact/ring/splash/area from aim alone.
        work.front=None;work.auxiliary=None;
    }
    RemoteFleetWorkRead{confirmed_frame:snapshot.confirmed_frame,driven,work,contacts_current:driven&&contacts_current}
}

fn contact_point(play:&NativeSessionPlay,view:&WorldView,pilot:&Pilot,hit:FleetVisualHit)->Option<Vec3>{
    let point=match hit{
        FleetVisualHit::Ground{direction}=>crate::fleet::remote_ground(view,play.bridge.surface()?,DVec3::from_array(direction))?,
        FleetVisualHit::Object{body,..}=>DVec3::from_array(body),
    };
    let p=pilot.frame.body_to_local(point).as_vec3();p.is_finite().then_some(p)
}
fn art_row(play:&NativeSessionPlay,view:&WorldView,pilot:&Pilot,key:RigKey,root:Entity,mut rig:FleetRigPose,work:RemoteFleetWorkRead,pose:Transform)->RemoteFleetArtFrame{
    rig.work=work.work;
    let read=|hit:Option<FleetVisualHit>|work.contacts_current.then_some(hit).flatten().and_then(|h|contact_point(play,view,pilot,h));
    let aim=work.work.aim_body.and_then(|point|{
        let body=DVec3::from_array(point);let q=body.try_normalize()?;
        let local=pilot.frame.body_to_local(body).as_vec3();
        // A genuine Host aim is not a contact. Limit cosmetic display to
        // present local scene; never use its position as a paid footprint.
        (arc(q,pilot.dir)<=24.&&local.is_finite()).then_some(local)
    });
    RemoteFleetArtFrame{world:key.world,session:key.session,confirmed_frame:work.confirmed_frame,rig,root,retiring_visual:None,pose,driven:work.driven,
        front:read(work.work.front),auxiliary:read(work.work.auxiliary),aim}
}

fn current(play:&NativeSessionPlay,view:&WorldView,pilot:&Pilot)->Option<(RigKey,FleetRigPose,RemoteFleetWorkRead)> {
    if play.bridge.role()!=SessionRole::Guest||!play.bridge.fleet_pose_capability()||play.fatal_visual||play.bridge.fault().is_some(){return None;}
    if play.bridge.hd_combined_network_terms().is_some()&&(play.bridge.hd_network_quarantined()
        ||!play.bridge.guest_industry_topology_control_ready()||!play.history_ready||!play.snow_ready||view.center!=Some(pilot.dir)
        ||play.object_scene_frame!=Some(pilot.frame)||play.object_guest_session!=play.bridge.guest_session()
        ||play.object_stamp.is_none()||play.bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())!=play.object_stamp){return None;}
    let hud=play.controls.hud(&play.bridge).ok()?;
    let snapshot=hud.confirmed_remote_fleet?;
    let rig=snapshot.vehicle?;
    let session=play.bridge.guest_session()?;
    let key=RigKey{world:play.bridge.extended_world_identity()?,session,generation:rig.generation,tier:rig.tier};
    Some((key,rig,visual_work(play,view,pilot,&snapshot,rig,session)))
}

#[allow(clippy::too_many_arguments)]
fn present(mut commands:Commands,assets:Res<AssetServer>,play:Option<Res<NativeSessionPlay>>,view:Res<WorldView>,pilot:Res<Pilot>,
    mut roots:Query<(Entity,&RemoteFleetRig,&mut Transform,&mut Visibility,Option<&RemoteFleetAssetReady>,&mut RemoteFleetWorkRead,&WorldAssetRoot,Option<&WorldInstance>)>,
    mut pending:Local<Option<(RigKey,u8,WorldAssetRoot)>>,mut art:ResMut<RemoteFleetArtRead>,mut seat_read:Option<ResMut<RemoteFleetSeatRead>>,
    mut fade:Option<ResMut<lod_fade::RemoteFade>>,
    originals:(Option<Res<VerifiedHdFleetModelBank>>,Option<Res<NativeFleetOriginals>>,Res<Assets<WorldAsset>>,Res<WorldInstanceSpawner>)) {
    art.hide();
    if let Some(s)=seat_read.as_deref_mut(){s.current=None;}
    let hd=play.as_deref().is_some_and(|p|p.bridge.hd_combined_network_terms().is_some());
    let original=|tier:FleetTier,lod:u8,stamp:bool|->Option<WorldAssetRoot>{
        originals.1.as_deref()?.original_source(originals.0.as_deref()?,&assets,&originals.2,tier.index(),lod,stamp)
    };
    let read=play.as_deref().and_then(|p|current(p,&view,&pilot)).and_then(|(key,rig,work)|{
        let profiles=art.profiles_for(key.world)?;
        let frost=play.as_deref()?.bridge.surface()?;
        if profiles.face_resolution!=frost.face_resolution()||frost.radius_m().to_bits()!=view.terrain.radius_m().to_bits(){return None;}
        if hd{
            let bank=originals.0.as_deref()?;
            if !art.matches_hd_bank(key.world,bank.profile_tag(),bank.frozen_bytes())||!originals.1.as_deref()?.tier_ready(bank,key.tier.index()){
                return None;
            }
        }
        transform(pilot.frame,rig,profiles).map(|pose|(key,rig,work,pose))
    });
    let Some((key,rig,work,pose))=read else{
        *pending=None;
        for (entity,_,_,_,_,_,_,_) in &mut roots {commands.entity(entity).try_despawn();}
        return;
    };
    let d=arc(DVec3::from_array(rig.origin_body).normalize(),pilot.dir);
    let lod=if d<DECOR_RECENTER{0}else if d<DECOR_RADIUS{1}else{2};
    // Keep exactly one proven older LOD visible during asynchronous instance
    // loading of the same original chassis. A different generation/tier or
    // connection never retains old art. No double-render/z-fighting swap.
    let mut wanted_ready=None;let mut fallback=None;let mut wanted_exists=false;let mut prior=None;let mut prior_count=0;
    for (entity,r,_,vis,ready,_,asset,instance) in roots.iter(){
        if r.key!=key||hd&&original(key.tier,r.lod,false).is_none_or(|want|want.0.id()!=asset.0.id()){continue;}
        let visible_ready=ready.is_some()&&(!hd||instance.is_some_and(|i|originals.3.instance_is_ready(**i)));
        if r.lod==lod {wanted_exists=true;if visible_ready{wanted_ready=Some(entity);}}
        else if visible_ready{
            fallback=Some(entity);
            if *vis==Visibility::Inherited {prior=Some((entity,r.lod));prior_count+=1;}
        }
    }
    let shown=wanted_ready.or(fallback);
    // Only the exact previously visible original of this same confirmed Guest
    // chassis may retire cosmetically. The new entity immediately owns the
    // *only* work, seat, controls, audio and hit readback. The renderer can
    // reject the candidate and keep the normal atomic handover this frame.
    if hd&&prior_count==1 {
        if let (Some((old,old_lod)),Some(new),Some(slot))=(prior,wanted_ready,fade.as_deref_mut()) {
            slot.offer(old,new,old_lod,lod,key);
        }
    }
    let twin=shown.and_then(|new|fade.as_deref().and_then(|s|s.twin_for(key,new)));
    // A previous retiring original is no longer in roots. Keep its actual
    // visual pose in lockstep across movement/origin rebase, until cleanup.
    if let Some(old)=twin{commands.entity(old).try_insert(pose);}
    for (entity,r,mut t,mut visibility,_,mut state,asset,_) in &mut roots {
        if twin==Some(entity){
            commands.entity(entity).remove::<(RemoteFleetRig,RemoteFleetWorkRead)>();
            continue;
        }
        if r.key!=key||hd&&original(key.tier,r.lod,false).is_none_or(|want|want.0.id()!=asset.0.id())
            ||Some(entity)!=shown && !(wanted_ready.is_none()&&r.lod==lod) {
            commands.entity(entity).try_despawn();continue;
        }
        *t=pose;*state=work;
        visibility.set_if_neq(if Some(entity)==shown{Visibility::Inherited}else{Visibility::Hidden});
    }
    if let Some((entity,play))=shown.zip(play.as_deref()){
        let mut row=art_row(play,&view,&pilot,key,entity,rig,work,pose);
        row.retiring_visual=twin;
        art.show(row);
        if work.driven{
            if let (Some(s),Ok((_,_,_,_,Some(ready),_,_,_)))=(seat_read.as_deref_mut(),roots.get(entity)){
                // Only this actual ready visible chassis generation and its
                // unique imported Seat_Driver can present the Host pelvis.
                s.current=Some(DriverSeatFrame{world:key.world,session:key.session,generation:key.generation,
                    confirmed_frame:work.confirmed_frame,frame:pilot.frame,root:entity,seat:ready.seat});
            }
        }
    }
    if wanted_exists {*pending=None;return;}
    if !matches!(pending.as_ref(),Some((k,l,_)) if *k==key&&*l==lod){
        // Same immutable owner asset path as actual local Fleet art, never a
        // generated substitute or a different rig catalogue.
        let model=if hd{let Some(model)=original(key.tier,lod,true)else{return;};model}
            else{let Some(path)=Fleet::wire_model_path(key.tier,lod)else{return;};scene(&assets,path)};
        *pending=Some((key,lod,model));
    }
    let Some((_,_,model))=pending.as_ref() else{return;};
    if !assets.is_loaded_with_dependencies(model.0.id())||hd&&original(key.tier,lod,true).is_none_or(|want|want.0.id()!=model.0.id()){return;}
    commands.spawn((Name::new(format!("E267 Host vehicle {:?} lod{lod}",key.tier)),RemoteFleetRig{key,lod},
        work,model.clone(),pose,Visibility::Hidden,SceneContactTag::Ignore)).observe(loaded);
    *pending=None;
}
