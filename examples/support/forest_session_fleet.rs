//! E267 actual native extended Solo/Host fleet adapter. Only the canonical bridge
//! owns frost, marks, wallet, story and confirmed world time. The same Fleet
//! owns vehicles/garage, not another FrostSurface or foot simulation.
use super::*;
use crate::{
    fleet::{Fleet,FleetAuthority,FleetPaidRead,FleetBodyRead,Garage,GarageSpend,GarageSpendKind,GroundDisc},
    global_extended_checkpoint::LocalExternalAdmission,
    fleet_profiles::FleetProfiles,
    global_extended_owner::ExtendedSessionOwner,
    global_object_frost::{GroundWitness, ObjectMarkResult, VegetationFrostAttachment},
    global_session_bridge::{ConsumedLocalGroundOffer, ExternalGroundCause, ExternalGroundRead},
    global_world_time::ConfirmedWorldFrame,
    transport::{FleetRigPose,FleetTier},
};
use crate::{native_industry_scene::IndustryPresentation,native_robots::RobotPresentation};
#[path="forest_session_remote_fleet.rs"]
mod remote;
use bevy::ecs::system::SystemState;

impl ConsumedLocalGroundOffer for GroundDisc {
    fn into_ground_terms(self) -> (ExternalGroundCause,DVec3,f64,f64) {
        (ExternalGroundCause::LocalFleet,self.direction(),self.radius_m(),self.budget_m2())
    }
}

/// One native input edge, one confirmed owner frame, one consumed work pass.
/// No wall time or independent frame counter; no retained authority on close.
#[derive(Resource,Default)]
pub(super) struct NativeFleetFrame {
    active: Option<replica::WorldIdentity>,
    rig_generation:u64,
    rig_tier:Option<FleetTier>,
    wire_frame:Option<HostWireRead>,
    armed_frame: Option<(LocalFrame,Option<Entity>)>,
    control: Option<(ConfirmedWorldFrame,LocalFrame,Option<Entity>)>,
    work: Option<(ConfirmedWorldFrame,LocalFrame,LocalFrame)>,
}
#[derive(Clone,Copy)]
struct HostWireRead { frame:u64, driven:bool, rig:Option<FleetRigPose> }
impl NativeFleetFrame {
    fn reset_frame(&mut self) {
        self.armed_frame=None; self.control=None; self.work=None;
    }
    fn attached(&self,play:&NativeSessionPlay)->bool{
        self.active.is_some()&&self.active==play.bridge.extended_world_identity()
            && (play.bridge.role()==SessionRole::Solo||play.bridge.role()==SessionRole::Host&&play.bridge.fleet_pose_capability())
    }
    pub fn is_active(&self,play:&NativeSessionPlay) -> bool {
        self.attached(play)&&!play.fatal_visual&&play.bridge.fault().is_none()
    }
    pub(super) fn owns_seat(&self,play:&NativeSessionPlay,fleet:&Fleet)->bool{
        self.attached(play)&&fleet.seated()
    }
    fn can_work(&self,play:&NativeSessionPlay)->bool{
        self.is_active(play)&&(play.bridge.role()==SessionRole::Solo||play.bridge.host_fleet_peer_ready())
    }
    fn reset_wire(&mut self){self.rig_generation=0;self.rig_tier=None;self.wire_frame=None;}

    /// Call in native_session_input before committing any local RuntimeInput.
    /// The `modal_clear` and `ready` bits must come from the actual fieldbook,
    /// map, focus and existing native stamp/scene gates. A seated modal still
    /// owns local input, but never acquires a vehicle work offer.
    pub fn reserve_input(&mut self, play:&NativeSessionPlay, fleet:&mut Fleet,
        pilot:&Pilot, keys:&ButtonInput<KeyCode>, accepted_pad:Option<(Entity,&Gamepad)>,
        modal_clear:bool, ready:bool) -> bool {
        self.reset_frame();
        if !self.is_active(play) {
            if self.active.is_some() { fleet.suspend_unified_controls(); }
            return self.owns_seat(play,fleet);
        }
        let requested=fleet.requests_unified_input(keys,accepted_pad.map(|(_,pad)|pad));
        if requested && modal_clear && ready && self.can_work(play) {
            self.armed_frame=Some((pilot.frame,accepted_pad.map(|(entity,_)|entity)));
        } else if fleet.seated() || fleet.garage_open() {
            fleet.suspend_unified_controls();
        }
        requested
    }
    /// After *exactly one* controls.tick_scene result. Inactive/missing/zero
    /// time or failed authority is not a license to simulate an input frame.
    pub fn record_confirmed(&mut self,tick:&ControlsTick) {
        self.control=None;
        let Some((published,pad))=self.armed_frame.take() else { return; };
        if tick.session.authority_fault.is_some() { return; }
        let Some(frame)=tick.session.confirmed_world_frame else { return; };
        if frame.frame!=0 && frame.simulated_dt_s.is_finite() && frame.simulated_dt_s>0. {
            self.control=Some((frame,published,pad));
        }
    }
}

/// Register the existing native fleet presentation once with its immutable
/// real catalog, before Startup. The empty inactive Fleet only gives the HUD
/// its original tier labels; without an attached extended Solo role it has no
/// ownership, seat, rig, selected vehicle or input authority. No old slot.
pub(super) fn install(app:&mut App, asset_root:&Path, home:DVec3,heading:DVec3)->Result<(),String> {
    if app.world().contains_resource::<Fleet>() || app.world().contains_resource::<NativeFleetFrame>() {
        return Err("unified fleet already installed".into());
    }
    let profiles=FleetProfiles::load_for_global(asset_root,FINE_FACE_RESOLUTION)?;
    app.insert_resource(Fleet::new_unified(profiles,home,heading,false)?)
        .init_resource::<NativeFleetFrame>();
    Fleet::install_unified_presentation(app);
    remote::install(app);
    app.add_systems(Update,(control_confirmed,dispatch_confirmed).chain()
        .run_if(resource_exists::<NativeSessionPlay>)
        .run_if(resource_exists::<ExtendedSessionOwner>)
        .after(native_session_dispatch).before(GlobalStreamingRenderSet));
    Ok(())
}

/// Make the one pristine Fleet from PreparedExtendedSession::fleet_profile.
/// The owner's `finish(Some(&mut fleet))` validates and installs its private
/// saved Garage proof exactly once, *before* actual resources are installed.
/// Network seats remain unavailable on the standing BodyPose wire lane.
pub(super) fn prepare_for_profile(profiles:&FleetProfiles,home:DVec3,heading:DVec3)->Result<Fleet,String> {
    Fleet::new_unified(profiles.clone(),home,heading,false)
}

/// Commit only the freshly prepared one real fleet at the same native start
/// boundary as the validated bridge + ExtendedSessionOwner. No garage replay.
/// Install only the immutable profile returned by the real, validated
/// ExtendedSessionOwner::join_guest_with_fleet_profile selection. No mutable
/// local fleet/garage is attached for Guest.
pub(super) fn attach_guest_profile(world:&mut World,profile:FleetProfiles,identity:replica::WorldIdentity)->Result<(),String>{
    let play=world.get_resource::<NativeSessionPlay>().ok_or("Guest-Fahrzeugdarstellung ohne Sitzung")?;
    if play.bridge.role()!=SessionRole::Guest||!play.bridge.fleet_pose_capability()
        ||play.bridge.extended_world_identity()!=Some(identity)||play.bridge.fault().is_some()
        ||world.contains_resource::<ExtendedSessionOwner>(){
        return Err("Guest-Fahrzeugkatalog gehoert nicht zur aktuellen V6-Sitzung".into());
    }
    let mut read=world.get_resource_mut::<crate::fleet::RemoteFleetArtRead>().ok_or("Guest-Fahrzeugdarstellung nicht installiert")?;
    read.bind(identity,profile)
}
pub(super) fn attach_prepared(world:&mut World,fleet:Fleet,identity:replica::WorldIdentity)->Result<(),String> {
    let gate=world.get_resource::<NativeFleetFrame>().ok_or("Flottendarstellung nicht installiert")?;
    if gate.active.is_some() || !world.contains_resource::<Fleet>() {
        return Err("Flottenbesitzer bereits aktiv".into());
    }
    // The supplied prepared state was derived from the exact selected owner;
    // compare again to the actually installed session before replacing state.
    let play=world.get_resource::<NativeSessionPlay>().ok_or("Keine echte Sitzung")?;
    let owner=world.get_resource::<ExtendedSessionOwner>().ok_or("Kein erweiterter Besitzer")?;
    let profile_matches=owner.fleet_profile().is_some_and(|p|
        postcard::to_stdvec(p).ok().zip(postcard::to_stdvec(fleet.profiles()).ok())
            .is_some_and(|(a,b)|a==b));
    if !(play.bridge.role()==SessionRole::Solo||play.bridge.role()==SessionRole::Host&&play.bridge.fleet_pose_capability())
        || play.bridge.extended_world_identity()!=Some(identity)
        || owner.world_identity()!=identity || !profile_matches || fleet.seated() || fleet.garage_open() {
        return Err("Fahrzeuge gehoeren nicht zur aktiven Solo-/authentischen Host-Welt".into());
    }
    world.insert_resource(fleet);
    Fleet::reset_unified_ground(world);
    let mut gate=world.resource_mut::<NativeFleetFrame>();
    gate.reset_frame();gate.reset_wire();gate.active=Some(identity);
    Ok(())
}

/// Session teardown: discard that Garage only with the closing authority,
/// preserve all files. Keep only the existing immutable catalog for empty
/// presentation assets. Actual rigs/audio/UI hide through PlayRead when no
/// session exists; no stale vehicle can operate on a different world.
pub(super) fn detach(world:&mut World) -> Result<(),String> {
    if let Some(mut read)=world.get_resource_mut::<crate::fleet::RemoteFleetArtRead>(){read.clear();}
    if !world.contains_resource::<NativeFleetFrame>() {return Ok(());}
    let mut gate=world.resource_mut::<NativeFleetFrame>();
    gate.reset_frame();gate.reset_wire();gate.active=None;
    drop(gate);
    let f=world.resource::<Fleet>();
    let (home,heading)=f.home_pose();
    let empty=Fleet::new_unified(f.profiles().clone(),home,heading,false)?;
    world.insert_resource(empty);
    Fleet::reset_unified_ground(world);
    Ok(())
}

/// Actual confirmed selected parked body (or explicit no selected owned
/// chassis) captured before the one Fleet is temporarily scoped for storage.
/// Private provenance binds source and exact owner frame, not a second hull.
pub(super) struct NativeFleetBodyRead{
    world:replica::WorldIdentity,source:u64,frame:Option<ConfirmedWorldFrame>,body:Option<FleetBodyRead>,
}
impl NativeFleetBodyRead{
    pub(super) fn current(world:&World,play:&NativeSessionPlay)->Result<Self,String>{
        let bridge=&play.bridge;
        if bridge.role()!=SessionRole::Solo||!world.get_resource::<NativeFleetFrame>().is_some_and(|g|g.is_active(play)){
            return Err("actual Solo fleet body authority unavailable".into());
        }
        let actual=world.get_resource::<Fleet>().ok_or("actual fleet body must be captured before mutable scope")?;
        let view=world.get_resource::<WorldView>().ok_or("actual fleet body terrain missing")?;
        let frost=bridge.surface().ok_or("actual fleet body frost missing")?;
        Ok(Self{world:bridge.extended_world_identity().ok_or("missing actual body world")?,
            source:bridge.source_sequence().ok_or("missing actual body source")?,frame:bridge.extended_active_frame(),
            body:actual.paid_body_read(view,frost)?})
    }
    pub(super) fn matches(&self,bridge:&GlobalSessionBridge)->bool{
        bridge.role()==SessionRole::Solo&&bridge.extended_world_identity()==Some(self.world)
            &&bridge.source_sequence()==Some(self.source)&&bridge.extended_active_frame()==self.frame&&bridge.fault().is_none()
    }
    pub(super) fn blocks_body(&self,point:DVec3,radius:f64,vertical_half:f64)->bool{
        self.body.is_some_and(|b|b.blocks_body(point,radius,vertical_half))
    }
}
/// Read actual current Solo Fleet ownership, selected berth feasibility and
/// wallet for fieldbook/HUD. No dormant catalogue, guest wallet or simulated
/// workshop proof is exposed as live availability. Read only on UI demand.
pub(super) fn availability(world:&World)->Option<crate::fleet::FleetAvailability> {
    let play=world.get_resource::<NativeSessionPlay>()?;
    let gate=world.get_resource::<NativeFleetFrame>()?;
    let owner=world.get_resource::<ExtendedSessionOwner>()?;
    let fleet=world.get_resource::<Fleet>()?;
    if !gate.is_active(play)||owner.fault().is_some()||play.bridge.extended_world_identity()!=Some(owner.world_identity()) {return None;}
    let view=world.get_resource::<WorldView>()?;
    let pilot=world.get_resource::<Pilot>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;
    let stamp=play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp());
    let ready=gate.can_work(play)&&play.snow_ready&&play.history_ready&&stream.observers_ready()&&view.center.is_some()
        && play.object_scene_frame==Some(pilot.frame)&&stamp.is_some()&&stamp==play.object_stamp;
    let paid=PaidObstacles::new(world.get_resource::<IndustryPresentation>(),world.get_resource::<RobotPresentation>());
    Some(fleet.availability(view,pilot,play.bridge.economy()?,play.bridge.surface()?,paid.query(),true,ready,play.bridge.runtime().movement().grounded()))
}

/// The exact native dirty history merge used for both accepted session and
/// fleet deltas; no second frost or cloned receipt list. Caller supplies the
/// true paired ExternalGroundRead and this existing streamer.
pub(super) fn notice_delta_history(dirty:&mut Option<DirtyFrostTiles>, pending:&mut BTreeSet<ChunkId>,
    delta:&ThawDelta, stream:&GlobalStreamRender)->Result<(),String> {
    if delta.changed_cells==0 {return Ok(());}
    let changed=DirtyFrostTiles::from_delta(delta)?;
    pending.extend(changed.dirty_visible_chunks(stream.state().grid(),&NativeSessionPlay::snow_candidate_chunks(stream))?);
    if let Some(history)=dirty { history.merge_delta(delta)?; }
    else {*dirty=Some(changed);}
    Ok(())
}

/// Same original, canonical paid rows in both movement and garage UI. A
/// resource with no actual paid rows gives None, preserving cheap old paths.
#[derive(Clone,Copy)]
pub(super) struct PaidObstacles<'a>{industry:Option<&'a IndustryPresentation>,robots:Option<&'a RobotPresentation>}
impl<'a> PaidObstacles<'a>{
    pub(super) fn new(industry:Option<&'a IndustryPresentation>,robots:Option<&'a RobotPresentation>)->Self{Self{industry,robots}}
    pub(super) fn query(&self)->Option<&dyn FleetPaidRead>{
        (self.industry.is_some_and(IndustryPresentation::has_rows)||self.robots.is_some_and(RobotPresentation::has_rows)).then_some(self as &dyn FleetPaidRead)
    }
}
impl FleetPaidRead for PaidObstacles<'_>{
    fn blocks_body(&self,point:DVec3,horizontal_radius:f64,vertical_half:f64)->bool{
        self.industry.is_some_and(|p|p.blocks_body(point,horizontal_radius,vertical_half))
            ||self.robots.is_some_and(|p|p.blocks_body(point,horizontal_radius,vertical_half))
    }
}
struct Authority<'a> {
    play:&'a mut NativeSessionPlay,
    owner:&'a mut ExtendedSessionOwner,
    frame:ConfirmedWorldFrame,
    view:&'a WorldView,
    paid:PaidObstacles<'a>,
    wet:Option<&'a mut MeltWetness>,
    replaced_foot:bool,
    purchase_admission:Option<LocalExternalAdmission>,
}
impl Authority<'_> {
    fn valid(&self)->bool {
        (self.play.bridge.role()==SessionRole::Solo||self.play.bridge.role()==SessionRole::Host
            &&self.play.bridge.fleet_pose_capability()&&self.play.bridge.host_fleet_peer_ready())
            && self.play.bridge.extended_world_identity()==Some(self.owner.world_identity())
            && self.play.bridge.surface().is_some()
            && self.play.bridge.economy().is_some_and(|e|!e.sandbox())
            && self.play.bridge.object_marks().is_some()
            && self.play.bridge.fault().is_none() && self.owner.fault().is_none() && !self.play.fatal_visual
            && self.play.bridge.extended_active_frame()==Some(self.frame)
            && self.play.bridge.confirmed_world_time().is_some_and(|t|t.confirmed_frame==self.frame.frame)
            && self.frame.simulated_dt_s>0.
    }
}
impl FleetAuthority for Authority<'_> {
    fn frost(&self)->&FrostSurface {self.play.bridge.surface().expect("validated owner surface")}
    fn economy(&self)->&ForestEconomy {self.play.bridge.economy().expect("validated owner wallet")}
    fn object_marks(&self)->&dyn ConfirmedObjectFrostRead {self.play.bridge.object_marks().expect("validated owner marks")}
    fn snow_ready(&self)->bool {self.play.snow_ready && self.play.history_ready}
    fn fatal_visual(&self)->bool {!self.valid()}
    fn shop_open(&self)->bool {self.play.shop}
    fn foot_grounded(&self)->bool{self.valid()&&self.play.bridge.runtime().movement().grounded()}
    fn paid_obstacles(&self)->Option<&dyn FleetPaidRead>{self.paid.query()}
    fn replace_foot_runtime(&mut self,runtime:GlobalGameplayRuntime)->Result<(),String> {
        let view=self.view;let paid=self.paid;
        self.play.bridge.replace_extended_foot_runtime(self.owner.world_identity(),runtime,
            &view.terrain,&view.support, |foot,height|view.woody.iter().any(|q|arc(*q,foot.normalize())<0.55)
                ||paid.query().is_some_and(|p|p.blocks_foot(foot,height)))?;
        self.replaced_foot=true;
        Ok(())
    }
    fn suppress_foot_contact(&mut self) {
        // This is *after* the one accepted tick with disabled local foot input.
        // Never submit an additional equipment step or pending foot frame.
        self.play.queued=None;
    }
    fn tick_foot_held_off(&mut self,_dt:f64) {}
    fn begin_vehicle_purchase(&mut self,tier:usize)->Result<(),String> {
        if self.purchase_admission.is_some() {return Err("Fahrzeugauftrag bereits offen".into());}
        self.purchase_admission=Some(self.owner.begin_local_garage_purchase(&mut self.play.bridge,tier)?);
        Ok(())
    }
    fn finish_vehicle_purchase(&mut self)->Result<(),String> {
        if let Some(admission)=self.purchase_admission.take() {
            self.owner.finish_local_garage_purchase(admission)?;
        }
        Ok(())
    }
    fn pay_vehicle(&mut self,spend:GarageSpend,before:&Garage,profiles:&FleetProfiles)->Result<(),String> {
        let admission=if matches!(spend.kind(),GarageSpendKind::Purchase) {
            Some(self.purchase_admission.take().ok_or("Fahrzeugauftrag fehlt")?)
        }else{None};
        self.owner.debit_local_garage(&mut self.play.bridge,profiles,before,spend,Some(self.frame),admission)
    }
    fn accept_ground(&mut self,stream:&GlobalStreamRender,disc:GroundDisc)->Result<f64,String> {
        let NativeSessionPlay {bridge,dirty,pending,history_ready,..}=&mut *self.play;
        let owner=&mut *self.owner;
        let frame=self.frame;
        let id=owner.world_identity();
        let mut wet=self.wet.as_deref_mut();
        let receipt=bridge.apply_external_ground(id,disc, |read:ExternalGroundRead<'_>| {
            // Bridge has applied the actual canonical paid area/story receipt
            // and lends its exact resulting state and before/delta here.
            if !*history_ready {return Err("Flotte: keine bestätigte Schneehistorie".into());}
            notice_delta_history(dirty,pending,read.delta,stream)?;
            if let Some(wet)=wet.as_deref_mut() {notice_confirmed_wetness(wet,read.delta,read.before);}
            owner.note_external_ground(frame,&read)?;
            Ok(())
        })?;
        let actual=receipt.credited_m2();
        if let Some(e)=receipt.authority_fault {
            // Actual accepted receipt remains in the owner's ledger, not
            // replayed. Immediately stop further vehicle pulses and saving.
            self.notice_fault(&e);
            return Err(e);
        }
        Ok(actual)
    }
    fn accept_object(&mut self,world:&World,scene:&SceneContactQuery<'_,'_>,frame:LocalFrame,
        ray:AimRay,witness:GroundWitness,radius:f32,budget:f64)->Result<ObjectMarkResult,String> {
        self.play.bridge.accept_extended_object(self.owner.world_identity(),world,scene,frame,ray,witness,radius,budget)
    }
    fn notice_no_change(&mut self) {} // no area/order/stat fabricated for a miss
    fn notice_fault(&mut self,error:&str) {
        self.play.fatal_visual=true;
        self.play.status=format!("Flotte: {error}");
    }
}

/// A real extended-owner fault is terminal for native fleet/economy work,
/// not simply an absent input frame. Use the existing native fatal/visual
/// gate so no later save/pulse can continue that compromised session.
fn propagate_owner_fault(play:&mut NativeSessionPlay,owner:&ExtendedSessionOwner)->bool {
    if let Some(error)=owner.fault() {
        play.fatal_visual=true;
        play.status=format!("Flotte: {error}");
        true
    } else {false}
}

fn owner_current(play:&NativeSessionPlay,owner:&ExtendedSessionOwner,frame:ConfirmedWorldFrame)->bool {
    (play.bridge.role()==SessionRole::Solo||play.bridge.role()==SessionRole::Host&&play.bridge.fleet_pose_capability()&&play.bridge.host_fleet_peer_ready()) && play.bridge.fault().is_none() && owner.fault().is_none() && !play.fatal_visual
        && play.bridge.extended_world_identity()==Some(owner.world_identity())
        && play.bridge.extended_active_frame()==Some(frame)
        && play.bridge.confirmed_world_time().is_some_and(|t|t.confirmed_frame==frame.frame)
        && play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())==play.object_stamp
        && play.object_stamp.is_some() && play.snow_ready && play.history_ready
}

fn foot_camera(play:&NativeSessionPlay,pilot:&mut Pilot,stream:&mut GlobalStreamRender,
    view:&WorldView,camera:&mut Transform)->Result<(),String> {
    let movement=play.bridge.runtime().movement();
    let pose=play.bridge.runtime().camera();
    let dir=movement.direction();
    let ground=view.support.support_radius(&view.terrain,dir).map(|r|dir*r).unwrap_or(movement.foot_body());
    let frame=LocalFrame::from_radial(ground,dir)?;
    pilot.dir=dir;pilot.heading=movement.heading();pilot.pitch=movement.pitch();pilot.frame=frame;
    stream.set_frame(frame);stream.set_observers(&[dir])?;
    *camera=Transform::from_translation(frame.body_to_local(pose.origin_body).as_vec3())
        .looking_to(frame.vector_to_local(pose.forward).as_vec3(),frame.vector_to_local(pose.up).as_vec3());
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn control_confirmed(mut gate:ResMut<NativeFleetFrame>,mut fleet:ResMut<Fleet>,
    mut play:ResMut<NativeSessionPlay>,mut owner:ResMut<ExtendedSessionOwner>,
    mut pilot:ResMut<Pilot>,view:Res<WorldView>,paid_rows:(Option<Res<IndustryPresentation>>,Option<Res<RobotPresentation>>),mut stream:ResMut<GlobalStreamRender>,
    mut camera:Single<(&mut Transform,&mut Camera),With<GlobalCamera>>,
    keys:Res<ButtonInput<KeyCode>>,mouse:Res<ButtonInput<MouseButton>>,
    motion:Res<AccumulatedMouseMotion>,pads:Query<&Gamepad>,
    mut cursor:Single<&mut CursorOptions,With<PrimaryWindow>>,window:Single<&Window,With<PrimaryWindow>>) {
    gate.work=None;
    if propagate_owner_fault(&mut play,&owner) {
        gate.control=None;
        fleet.suspend_unified_controls();
        camera.1.is_active=false;
        return;
    }
    let Some((frame,published,pad))=gate.control.take() else {return;};
    if !gate.can_work(&play) || !owner_current(&play,&owner,frame)
        || play.object_scene_frame!=Some(published) || pilot.frame!=published
        || !stream.observers_ready() || view.center.is_none() || !window.focused {
        fleet.suspend_unified_controls();return;
    }
    let mut authority=Authority {play:&mut play,owner:&mut owner,frame,view:&view,paid:PaidObstacles::new(paid_rows.0.as_deref(),paid_rows.1.as_deref()),wet:None,replaced_foot:false,purchase_admission:None};
    if !authority.valid() {fleet.suspend_unified_controls();return;}
    let consumed=fleet.control_authority(&mut authority,&mut pilot,&view,&mut stream,&mut camera.0,
        &keys,&mouse,motion.delta,pad.and_then(|id|pads.get(id).ok()),&mut cursor,frame.simulated_dt_s,window.focused);
    let replaced=authority.replaced_foot;
    drop(authority);
    if propagate_owner_fault(&mut play,&owner) {
        fleet.suspend_unified_controls();
        camera.1.is_active=false;
        return;
    }
    if replaced && !fleet.seated() {
        if let Err(e)=foot_camera(&play,&mut pilot,&mut stream,&view,&mut camera.0) {
            play.fatal_visual=true;play.status=e;
        }
    }
    if fleet.seated() {camera.1.is_active=!play.fatal_visual;}
    if consumed && fleet.seated() && !play.fatal_visual && play.bridge.fault().is_none() {
        gate.work=Some((frame,published,pilot.frame));
    }
}

fn dispatch_work(world:&World,play:&mut NativeSessionPlay,owner:&mut ExtendedSessionOwner,
    fleet:&mut Fleet,frame:ConfirmedWorldFrame,published:LocalFrame,local:LocalFrame,
    contacts:&mut SystemState<(SceneContactQuery,Query<(Entity,&'static VegetationFrostAttachment)>)>,
    wet:Option<&mut MeltWetness>) -> Option<Transform> {
    let view=world.resource::<WorldView>();
    if propagate_owner_fault(play,owner) || !owner_current(play,owner,frame) || play.object_scene_frame!=Some(published) || !fleet.seated() {
        fleet.stop_work();return None;
    }
    let (scene,caps)=match contacts.get(world) {
        Ok(v)=>v,Err(e)=>{fleet.stop_work();play.status=format!("Flottenkontakt: {e:?}");return None;}
    };
    let paid=PaidObstacles::new(world.get_resource::<IndustryPresentation>(),world.get_resource::<RobotPresentation>());
    let mut authority=Authority {play,owner,frame,view,paid,wet,replaced_foot:false,purchase_admission:None};
    if !authority.valid() {fleet.stop_work();return None;}
    if let Err(e)=fleet.dispatch_work(&mut authority,world,&scene,published,local,&caps) {
        // The bridge faults on an observer failure after accepting a receipt.
        // Other rejected/missing contacts consume this pulse, no re-offer.
        fleet.stop_work();
        authority.play.status=e;
        if authority.play.bridge.fault().is_some() {authority.play.fatal_visual=true;}
    }
    if propagate_owner_fault(authority.play,authority.owner) || authority.play.fatal_visual {return None;}
    fleet.manual_view(view,local,authority.frost())
}

pub(super) fn dispatch_confirmed(world:&mut World,
    contacts:&mut SystemState<(SceneContactQuery,Query<(Entity,&'static VegetationFrostAttachment)>)>) {
    let Some((frame,published,local))=world.resource_mut::<NativeFleetFrame>().work.take() else {return;};
    world.resource_scope(|world, mut fleet:Mut<Fleet>| {
        world.resource_scope(|world, mut play:Mut<NativeSessionPlay>| {
            world.resource_scope(|world, mut owner:Mut<ExtendedSessionOwner>| {
                let manual=if world.contains_resource::<MeltWetness>() {
                    world.resource_scope(|world,mut wet:Mut<MeltWetness>| {
                        dispatch_work(world,&mut play,&mut owner,&mut fleet,frame,published,local,contacts,Some(&mut *wet))
                    })
                } else {
                    dispatch_work(world,&mut play,&mut owner,&mut fleet,frame,published,local,contacts,None)
                };
                let mut cameras=world.query_filtered::<(&mut Transform,&mut Camera),With<GlobalCamera>>();
                if let Ok((mut camera,mut visibility))=cameras.single_mut(world) {
                    if play.fatal_visual || play.bridge.fault().is_some() {visibility.is_active=false;}
                    else if let Some(pose)=manual {*camera=pose;}
                }
            });
        });
    });
}

/// Native calls before the one actual tick. A physically occupied Host seat
/// owns this gate even while handshake, scene or modal stops vehicle work.
pub(super) fn sync_host_seat(play:&mut NativeSessionPlay,gate:&NativeFleetFrame,fleet:&Fleet)->Result<(),String>{
    if play.bridge.role()!=SessionRole::Host||!play.bridge.fleet_pose_capability(){return Ok(());}
    if !gate.attached(play){return Err("selected Host fleet has no actual attached owner".into());}
    let seated=gate.owns_seat(play,fleet);
    let NativeSessionPlay{controls,bridge,..}=play;
    controls.set_host_fleet_seated(bridge,seated)
}

/// The exact earlier confirmed mechanical pose survives a stationary/modal
/// keepalive. Local-frame f32 roundtrip can differ by sub-mm after a rebase;
/// keep the earlier actual immutable wire transform, never advance it or
/// override actual changed altitude/energy/tier without a new owner serial.
fn stationary_wire(old:FleetRigPose,mut actual:FleetRigPose)->Result<FleetRigPose,String>{
    if actual.generation!=old.generation||actual.tier!=old.tier
        ||actual.altitude_m.to_bits()!=old.altitude_m.to_bits()||actual.battery_kwh.to_bits()!=old.battery_kwh.to_bits()
        ||DVec3::from_array(actual.origin_body).distance(DVec3::from_array(old.origin_body))>0.004
        ||DVec3::from_array(actual.forward).distance(DVec3::from_array(old.forward))>0.00002
        ||DVec3::from_array(actual.up).distance(DVec3::from_array(old.up))>0.00002 {
        return Err("fleet mechanical pose changed without actual owner frame".into());
    }
    actual.origin_body=old.origin_body;actual.forward=old.forward;actual.up=old.up;
    Ok(actual)
}

/// Native finalizer calls AFTER actual Fleet/industry/other receipts and
/// BEFORE exact owner-frame close. Also call each idle Host update for the
/// existing pose freshness window. No tick, debit or second physics here.
/// Host standing presence is derived by the bridge from its own actual foot;
/// a real driver never publishes a fictitious old foot position.
pub(super) fn publish_host_frame(world:&mut World)->Result<bool,String>{
    let Some(play)=world.get_resource::<NativeSessionPlay>() else{return Ok(false);};
    if play.bridge.role()!=SessionRole::Host||!play.bridge.fleet_pose_capability(){return Ok(false);}
    if !world.contains_resource::<NativeFleetFrame>()||!world.contains_resource::<Fleet>()||!world.contains_resource::<ExtendedSessionOwner>(){
        return Err("selected Host fleet missing actual native owner".into());
    }
    world.resource_scope(|world,mut gate:Mut<NativeFleetFrame>|{
        world.resource_scope(|world,mut play:Mut<NativeSessionPlay>|{
            let owner=world.resource::<ExtendedSessionOwner>();
            if !gate.is_active(&play)||owner.fault().is_some()||play.bridge.extended_world_identity()!=Some(owner.world_identity()){
                return Err("faulted or foreign real Host Fleet".into());
            }
            let fleet=world.resource::<Fleet>();let view=world.resource::<WorldView>();let pilot=world.resource::<Pilot>();
            let clock=play.bridge.confirmed_world_time().ok_or("Host Fleet missing owner time")?;
            let tier=fleet.selected_profile().map(|p|FleetTier::from_profile_id(&p.id).ok_or("unknown actual Fleet tier")).transpose()?;
            if tier!=gate.rig_tier{
                if gate.wire_frame.is_some_and(|r|r.frame==clock.confirmed_frame){return Err("new fleet chassis without actual owner frame".into());}
                if tier.is_some(){gate.rig_generation=gate.rig_generation.checked_add(1).ok_or("Host Fleet rig generation exhausted")?;}
                gate.rig_tier=tier;
            }
            let mut rig=fleet.host_wire_rig(view,pilot.frame,play.bridge.surface().ok_or("Host Fleet missing canonical frost")?,gate.rig_generation)?;
            let driven=fleet.seated();
            if rig.map(|r|r.tier)!=tier||driven&&rig.is_none(){return Err("real host fleet/seat chassis read mismatch".into());}
            if let Some(old)=gate.wire_frame.filter(|r|r.frame==clock.confirmed_frame) {
                if driven!=old.driven{return Err("seat changed without actual owner frame".into());}
                rig=match (old.rig,rig){(Some(a),Some(b))=>Some(stationary_wire(a,b)?),(None,None)=>None,
                    _=>return Err("fleet chassis presence changed without actual owner frame".into())};
            }
            gate.wire_frame=Some(HostWireRead{frame:clock.confirmed_frame,driven,rig});
            let NativeSessionPlay{controls,bridge,..}=&mut *play;
            controls.publish_host_fleet_frame(bridge,driven,rig)
        })
    })
}
