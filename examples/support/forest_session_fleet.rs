//! E267 actual native extended Solo/Host fleet adapter. Only the canonical bridge
//! owns frost, marks, wallet, story and confirmed world time. The same Fleet
//! owns vehicles/garage, not another FrostSurface or foot simulation.
use super::*;
use crate::{
    fleet::{Fleet,FleetAuthority,FleetPaidRead,FleetBodyRead,FleetAvailability,FleetWoodMode,FleetWoodRead,Garage,GarageSpend,GarageSpendKind,GroundDisc},
    global_extended_checkpoint::{LocalExternalAdmission,station::StationAuthorityRead},
    fleet_profiles::FleetProfiles,
    global_extended_owner::{ExtendedSessionOwner,HdCombinedGuestTerms},
    global_object_frost::{GroundWitness, ObjectMarkResult, VegetationFrostAttachment},
    global_session_bridge::{ConsumedLocalGroundOffer, ExternalGroundCause, ExternalGroundRead},
    global_world_time::ConfirmedWorldFrame,
    transport::{FleetRigPose,FleetTier},
};
use crate::{native_industry_scene::IndustryPresentation,native_robots::RobotPresentation};
#[path="forest_session_remote_fleet.rs"]
mod remote;
pub(crate) use remote::lod_fade::{install_remote_fade,synchronize_remote_fade};
#[path="forest_session_fleet_weather.rs"]
mod weather;
pub(super) use weather::FleetCabinRead;
use bevy::{asset::AssetEvent,ecs::system::SystemState,world_serialization::{WorldAsset,WorldInstance,WorldInstanceSpawner}};
use crate::global_decor_bridge::DecorBridgeView;
use crate::global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank;
use crate::native_owner_trees::{NativeOwnerTreeCollision,OwnerTreeFootRead,OwnerTreeVehicleSweep,OwnerTreeVehicleBudget};
use std::cell::{Cell,RefCell};

impl ConsumedLocalGroundOffer for GroundDisc {
    fn into_ground_terms(self) -> (ExternalGroundCause,DVec3,f64,f64) {
        (ExternalGroundCause::LocalFleet,self.direction(),self.radius_m(),self.budget_m2())
    }
}

/// Strong handles to the verified original scenes only. No duplicate Rig,
/// WorldInstance, Fleet, physics or collider is spawned merely to preload.
#[derive(Resource)]
pub(super) struct NativeFleetOriginals{tag:u64,scenes:Vec<WorldAssetRoot>,ready:[bool;5]}
impl NativeFleetOriginals{
    fn tier_ready(&self,bank:&VerifiedHdFleetModelBank,tier:usize)->bool{
        bank.profile_tag()==Some(self.tag)&&self.ready.get(tier).copied()==Some(true)
    }
    fn matches_seated_lod0(&self,tier:usize,handle:&WorldAssetRoot)->bool{
        tier<5&&self.scenes.get(tier*3).is_some_and(|r|r.0.id()==handle.0.id())
    }
    fn original_source(&self,bank:&VerifiedHdFleetModelBank,server:&AssetServer,assets:&Assets<WorldAsset>,tier:usize,lod:u8,stamp:bool)->Option<WorldAssetRoot>{
        if !self.tier_ready(bank,tier){return None;}
        let rel=VerifiedHdFleetModelBank::model_path(tier,lod)?;
        let root=self.scenes.get(tier*3+usize::from(lod))?;let path=server.get_path(root.0.id())?;
        if path.source().as_str().is_some()||path.path()!=Path::new(rel)||path.label()!=Some("Scene0")
            ||!server.is_loaded_with_dependencies(root.0.id())||assets.get(&root.0).is_none()
            ||stamp&&!bank.unchanged_file(Path::new(rel)){return None;}
        Some(root.clone())
    }
}
/// Explicit upcoming normal-station Fleet selection only. Historical routes
/// do not read extra files or preload additional assets. The actual verified
/// bank is separately read by the new immutable owner profile constructor.
pub(super) fn install_hd_originals(app:&mut App,root:&Path)->Result<(),String>{
    if app.world().contains_resource::<NativeFleetOriginals>()||app.world().contains_resource::<VerifiedHdFleetModelBank>(){
        return Err("competing HD Fleet original bank".into());
    }
    let bank=VerifiedHdFleetModelBank::verify(root)?;
    install_hd_originals_verified(app,root,bank)
}
/// Move the same actual preverified original bank into the one native
/// installer. The existing candidate above still verifies once. No tag-only
/// token, alternative art loader or second expensive verification here.
pub(super) fn install_hd_originals_verified(app:&mut App,root:&Path,bank:VerifiedHdFleetModelBank)->Result<(),String>{
    if app.world().contains_resource::<NativeFleetOriginals>()||app.world().contains_resource::<VerifiedHdFleetModelBank>(){
        return Err("competing HD Fleet original bank".into());
    }
    if !bank.matches_root(root){return Err("foreign verified HD Fleet original root".into());}
    let tag=bank.profile_tag().ok_or("unverified original HD Fleet bank")?;
    let server=app.world().get_resource::<AssetServer>().ok_or("original HD Fleet asset server missing")?;
    let mut scenes=Vec::with_capacity(15);
    for tier in 0..5{for lod in 0..3u8{
        let rel=VerifiedHdFleetModelBank::model_path(tier,lod).ok_or("missing exact original Fleet pin")?;
        if !bank.unchanged_file(Path::new(rel)){return Err("actual verified original Fleet source changed before install".into());}
        let transport_tier=FleetTier::from_profile_id(["g_klasse","cessna","unimog","hovercraft","ufo"][tier]).ok_or("missing actual Fleet tier")?;
        if Fleet::wire_model_path(transport_tier,lod).as_deref()!=Some(rel){return Err("actual Fleet art path differs from measured pin".into());}
        scenes.push(scene(server,rel.to_owned()));
    }}
    app.insert_resource(bank).insert_resource(NativeFleetOriginals{tag,scenes,ready:[false;5]})
        .add_systems(PreUpdate,refresh_hd_originals);
    Ok(())
}
/// Exact selected original HD station owner on either existing local Solo
/// or distinct combined V17 Host. Pending source may match for staging, but
/// no gameplay or seat is granted by this immutable read.
fn hd_station_owner_matches(play:&NativeSessionPlay,owner:&ExtendedSessionOwner,identity:replica::WorldIdentity,normal:u64)->bool{
    if play.bridge.extended_world_identity()!=Some(identity)||owner.world_identity()!=identity
        ||play.normal_tree_tag!=Some(normal)||owner.fault().is_some()||owner.station_selection().is_none(){return false;}
    match play.bridge.role(){
        SessionRole::Solo=>owner.normal_tree_profile_tag()==Some(normal)&&play.bridge.station_solo_world()==Some(identity)
            &&owner.station_activation_pending()==play.bridge.station_solo_pending(),
        SessionRole::Host=>{
            let Some((scene,station,_))=play.bridge.hd_combined_network_terms()else{return false;};
            let Some((world,plan,tag))=play.bridge.hd_network_scene_selection()else{return false;};
            !scene.is_empty()&&world==identity&&tag==normal&&owner.hd_network_scene_selection()==Some((plan,tag))
                &&owner.combined_station_industry_enabled()&&owner.fleet_profile().is_some()
                &&owner.station_selection().is_some_and(|s|s.frozen_bytes()==station&&s.matches_plan_bytes(plan))
                &&owner.station_activation_pending()==play.bridge.hd_network_quarantined()
        },
        SessionRole::Guest=>false,
    }
}
fn local_fleet_work_ready(play:&NativeSessionPlay)->bool{
    match play.bridge.role(){
        SessionRole::Solo=>true,
        SessionRole::Host=>play.bridge.fleet_pose_capability()&&play.bridge.host_fleet_peer_ready()
            &&!play.bridge.hd_network_quarantined()
            // This is only preliminary input reservation. Connected V17
            // additionally needs its current grant AND the actual post-peer
            // collision read below before any physical Fleet operation.
            &&(play.bridge.hd_combined_network_terms().is_none()||!play.bridge.host_industry_topology_locked()
                ||play.bridge.host_industry_topology_binding().is_some_and(|b|play.bridge.host_industry_topology_control_ready(b))),
        SessionRole::Guest=>false,
    }
}
/// The already resident exact original for one actual selected HD chassis.
/// Its immutable station profile and live asset bank must both still agree.
/// Recheck the file stamp at staging/promotion, not on every displayed frame.
pub(super) fn hd_art_source(world:&World,fleet:&Fleet,tier:usize,lod:u8,stamp:bool)->Option<WorldAssetRoot>{
    let play=world.get_resource::<NativeSessionPlay>()?;
    let owner=world.get_resource::<ExtendedSessionOwner>()?;
    let gate=world.get_resource::<NativeFleetFrame>()?;
    let bank=world.get_resource::<VerifiedHdFleetModelBank>()?;
    let models=world.get_resource::<NativeFleetOriginals>()?;
    let identity=fleet.hd_wood_world()?;
    if !gate.is_active(play)||!gate.station_attachment_current(play,fleet,bank)
        ||owner.station_activation_pending()||!hd_station_owner_matches(play,owner,identity,play.normal_tree_tag?)
        ||owner.station_fleet_model_tag()!=bank.profile_tag()||owner.station_fleet_model_terms()!=bank.frozen_bytes()
        ||fleet.wood_pose_key()?.0!=tier{return None;}
    models.original_source(bank,world.get_resource::<AssetServer>()?,world.get_resource::<Assets<WorldAsset>>()?,tier,lod,stamp)
}

/// Actual complete immutable original model source for selected station
/// start/release. Neither a request nor an arbitrary catalogue is Ready.
pub(super) fn originals_ready(world:&World,root:&Path)->Result<bool,String>{
    let bank=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("actual HD Fleet bank missing")?;
    let models=world.get_resource::<NativeFleetOriginals>().ok_or("actual HD Fleet original handles missing")?;
    if bank.profile_tag()!=Some(models.tag)||!bank.matches_root(root)||models.scenes.len()!=15{return Err("actual selected HD Fleet bank changed".into());}
    if !(0..5).all(|tier|models.tier_ready(bank,tier)){return Ok(false);}
    let server=world.resource::<AssetServer>();let assets=world.resource::<Assets<WorldAsset>>();
    for tier in 0..5{for lod in 0..3u8{
        let rel=VerifiedHdFleetModelBank::model_path(tier,lod).ok_or("actual original model path missing")?;
        let h=&models.scenes[tier*3+usize::from(lod)].0;let want=GltfAssetLabel::Scene(0).from_asset(rel.to_owned());
        if !bank.unchanged_file(Path::new(rel))||!server.is_loaded_with_dependencies(h.id())||assets.get(h).is_none()
            ||!server.get_path(h.id()).is_some_and(|p|p.path()==want.path()&&p.label()==want.label()&&p.source()==want.source()){
            return Err("actual original HD Fleet source/handle changed".into());}
    }}Ok(true)
}
fn refresh_hd_originals(mut bank:ResMut<VerifiedHdFleetModelBank>,mut originals:ResMut<NativeFleetOriginals>,
    server:Res<AssetServer>,assets:Res<Assets<WorldAsset>>,mut worlds:MessageReader<AssetEvent<WorldAsset>>,
    mut meshes:MessageReader<AssetEvent<Mesh>>,mut materials:MessageReader<AssetEvent<StandardMaterial>>) {
    let mut invalid=false;
    for event in worlds.read(){match *event{
        AssetEvent::Modified{id}|AssetEvent::Removed{id}=>invalid|=originals.scenes.iter().any(|r|r.0.id()==id)
            ||server.get_path(id).is_some_and(|p|VerifiedHdFleetModelBank::known_path(p.path())),_=>{},}}
    for event in meshes.read(){match *event{
        AssetEvent::Modified{id}|AssetEvent::Removed{id}=>invalid|=server.get_path(id).is_some_and(|p|VerifiedHdFleetModelBank::known_path(p.path())),_=>{},}}
    // Original materials are immutable too; cosmetic wear uses separate handles.
    for event in materials.read(){match *event{
        AssetEvent::Modified{id}|AssetEvent::Removed{id}=>invalid|=server.get_path(id).is_some_and(|p|VerifiedHdFleetModelBank::known_path(p.path())),_=>{},}}
    if invalid||bank.profile_tag()!=Some(originals.tag){bank.invalidate();originals.ready=[false;5];return;}
    for tier in 0..5{
        let loaded=(0..3u8).all(|lod|{
            let Some(rel)=VerifiedHdFleetModelBank::model_path(tier,lod)else{return false;};
            let h=&originals.scenes[tier*3+usize::from(lod)].0;
            let expected=GltfAssetLabel::Scene(0).from_asset(rel.to_owned());
            server.is_loaded_with_dependencies(h.id())&&assets.get(h).is_some()
                &&server.get_path(h.id()).is_some_and(|p|p.path()==expected.path()&&p.label()==expected.label()&&p.source()==expected.source())
        });
        if loaded&&!originals.ready[tier]{
            if !(0..3u8).all(|lod|VerifiedHdFleetModelBank::model_path(tier,lod).is_some_and(|p|bank.unchanged_file(Path::new(p)))){
                bank.invalidate();originals.ready=[false;5];return;
            }
        }else if !loaded&&originals.ready[tier]{bank.invalidate();originals.ready=[false;5];return;}
        originals.ready[tier]=loaded;
    }
}

/// The same actual selected-world/decor publication and bank used by the
/// previous current stationary proof. A local confirmed movement frame has
/// one bounded query budget, and one exact repeated-foot read can be reused
/// by the canonical runtime replacement rather than re-running the BVH.
struct NativeFleetWoodRead<'a>{
    world:replica::WorldIdentity,view:DecorBridgeView,collision:&'a NativeOwnerTreeCollision,
    models:&'a NativeFleetOriginals,bank:&'a VerifiedHdFleetModelBank,support:&'a WorldSupport,settings:MovementSettings,
    budget:RefCell<OwnerTreeVehicleBudget>,foot:Cell<Option<(DVec3,f64,OwnerTreeFootRead)>>,
}
impl FleetWoodRead for NativeFleetWoodRead<'_>{
    fn vehicle_ready(&self,tier:usize)->bool{self.models.tier_ready(self.bank,tier)}
    fn sweep_hull(&self,hull:&OwnerTreeVehicleSweep)->OwnerTreeFootRead{
        // Same actual original swept box cells and shared bounded budget:
        // never tunnel through paid station COL or original base roof/walls.
        let mut budget=self.budget.borrow_mut();
        let trees=self.collision.sweep_vehicle(self.world,self.view,hull,&mut *budget);
        if trees!=OwnerTreeFootRead::Clear{return trees;}
        hull.sweep_support(self.support,&mut *budget)
    }
    fn cold_hull_ready(&self,hull:&OwnerTreeVehicleSweep)->bool{hull.cold_base_exterior(self.support)}
    fn foot_at(&self,foot:DVec3,height_m:f64)->OwnerTreeFootRead{
        if let Some((origin,height,result))=self.foot.get(){if origin==foot&&height.to_bits()==height_m.to_bits(){return result;}}
        let result=if let Some(margin)=native_owner_trees::curve_margin(foot,foot,height_m,&self.settings){
            self.collision.sweep_foot(self.world,self.view,foot,foot,height_m,0.30,margin)
        }else{OwnerTreeFootRead::Invalid};
        self.foot.set(Some((foot,height_m,result)));result
    }
}
impl NativeFleetWoodRead<'_>{
    fn mode(&self)->FleetWoodMode<'_>{FleetWoodMode::Verified{world:self.world,read:self}}
}
/// Borrow actual immutable resources only. Expected observer/frame are from
/// the prior published physical actor, never the parked foot of a driver.
fn hd_read<'a>(play:&NativeSessionPlay,owner:&ExtendedSessionOwner,fleet:&Fleet,tag:Option<u64>,
    frame:LocalFrame,stream_tick:u64,observer:Option<DVec3>,exact_view:Option<DecorBridgeView>,view:&'a WorldView,
    decor:Option<&GlobalDecorBridge>,tree:&'a VerifiedOwnerTreeBank,collision:&'a NativeOwnerTreeCollision,
    bank:&'a VerifiedHdFleetModelBank,models:&'a NativeFleetOriginals)->Option<NativeFleetWoodRead<'a>>{
    let identity=play.bridge.extended_world_identity()?;
    let normal=play.normal_tree_tag?;let model_tag=tag?;
    let decor=decor?;let read=decor.status().view?;
    if !hd_station_owner_matches(play,owner,identity,normal)||tree.profile_tag()!=Some(normal)||fleet.hd_wood_world()!=Some(identity)
        ||play.bridge.hd_network_quarantined()
        ||bank.profile_tag()!=Some(model_tag)||models.tag!=model_tag||owner.station_fleet_model_tag()!=Some(model_tag)
        ||owner.station_fleet_model_terms()!=bank.frozen_bytes()||owner.station_activation_pending()||play.bridge.station_solo_pending()
        ||play.fatal_visual||play.bridge.fault().is_some()||owner.fault().is_some()||!play.history_ready||!play.snow_ready
        ||play.object_scene_frame!=Some(frame)||play.object_stamp.is_none()
        ||play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())!=play.object_stamp
        ||decor.status().error.is_some()||read.frame!=frame||read.stream_tick!=stream_tick
        ||exact_view.is_some_and(|expected|expected!=read)
        ||observer.is_some_and(|d|d.distance_squared(read.observer)>1e-20)
        ||view.center.is_none_or(|d|d.distance_squared(read.observer)>1e-20)||!collision.read_ready(identity,read){return None;}
    Some(NativeFleetWoodRead{world:identity,view:read,collision,models,bank,support:&view.support,settings:*play.bridge.runtime().settings(),
        budget:RefCell::new(OwnerTreeVehicleBudget::default()),foot:Cell::new(None)})
}

#[derive(Clone,Copy,Debug,PartialEq)]
struct HdSeatStamp{world:replica::WorldIdentity,source:u64,view:DecorBridgeView,pose:(usize,DVec3,DVec3,f64),model_tag:u64,rig:Entity}
#[derive(Clone,Copy)]
struct HdGarageQuote{world:replica::WorldIdentity,source:u64,frame:u64,view:DecorBridgeView,pose:Option<(usize,DVec3,DVec3,f64)>,model_tag:u64,read:FleetAvailability}
#[derive(SystemSet,Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub(super) struct NativeFleetWoodReady;

/// One native input edge, one confirmed owner frame, one consumed work pass.
/// No wall time or independent frame counter; no retained authority on close.
#[derive(Resource,Default)]
pub(super) struct NativeFleetFrame {
    active: Option<replica::WorldIdentity>,
    hd_model_tag:Option<u64>,
    seat_ready:Option<HdSeatStamp>,
    quote:Option<HdGarageQuote>,
    rig_generation:u64,
    rig_tier:Option<FleetTier>,
    wire_frame:Option<HostWireRead>,
    armed_frame: Option<(LocalFrame,Option<Entity>)>,
    control: Option<(ConfirmedWorldFrame,LocalFrame,Option<Entity>)>,
    work: Option<(ConfirmedWorldFrame,LocalFrame,LocalFrame,Option<DecorBridgeView>)>,
}
#[derive(Clone,Copy)]
struct HostWireRead { frame:u64, driven:bool, rig:Option<FleetRigPose> }
impl NativeFleetFrame {
    fn reset_frame(&mut self) {
        self.armed_frame=None; self.control=None; self.work=None;self.quote=None;
    }
    fn attached(&self,play:&NativeSessionPlay)->bool{
        self.active.is_some()&&self.active==play.bridge.extended_world_identity()
            && (play.bridge.role()==SessionRole::Solo||play.bridge.role()==SessionRole::Host&&play.bridge.fleet_pose_capability())
    }
    pub fn is_active(&self,play:&NativeSessionPlay) -> bool {
        self.attached(play)&&!play.bridge.station_solo_pending()&&!play.bridge.hd_network_quarantined()&&!play.fatal_visual&&play.bridge.fault().is_none()
    }
    /// Real immutable attachment read for station quarantine/foot/seat, not
    /// permission to operate while the actual core guard is still pending.
    pub(super) fn station_attachment_current(&self,play:&NativeSessionPlay,fleet:&Fleet,bank:&VerifiedHdFleetModelBank)->bool{
        self.attached(play)&&(match play.bridge.role(){
            SessionRole::Solo=>play.bridge.station_solo_world()==self.active,
            SessionRole::Host=>play.bridge.hd_combined_network_terms().is_some()&&play.bridge.hd_network_scene_selection().is_some_and(|(id,_,tag)|Some(id)==self.active&&Some(tag)==play.normal_tree_tag),
            SessionRole::Guest=>false,
        })
            &&fleet.hd_wood_world()==self.active&&self.hd_model_tag.is_some()&&self.hd_model_tag==bank.profile_tag()
            // The original root/immutable bank was checked at attachment
            // and final release; the live bank invalidates on actual changes.
            &&!play.fatal_visual&&play.bridge.fault().is_none()
    }
    pub(super) fn owns_seat(&self,play:&NativeSessionPlay,fleet:&Fleet)->bool{
        self.attached(play)&&fleet.seated()
    }
    fn can_work(&self,play:&NativeSessionPlay)->bool{
        self.is_active(play)&&local_fleet_work_ready(play)
    }
    fn reset_wire(&mut self){self.rig_generation=0;self.rig_tier=None;self.wire_frame=None;self.seat_ready=None;self.quote=None;}
    /// A garage quote is the positively witnessed actual preceding scene of
    /// this exact confirmed owner frame, not an always-stale post-stream
    /// query. Actual admission revalidates the live candidate before debit.
    pub(crate) fn confirmed_hd_quote(&self,play:&NativeSessionPlay,fleet:&Fleet,pilot:&Pilot,view:&WorldView,
        stream:&GlobalStreamRender,selected:usize,bank:Option<&VerifiedHdFleetModelBank>)->Option<FleetAvailability>{
        let q=self.quote?;
        (self.is_active(play)&&fleet.garage_open()&&fleet.hd_wood_world()==Some(q.world)
            &&self.hd_model_tag==Some(q.model_tag)&&bank?.profile_tag()==Some(q.model_tag)
            &&play.bridge.source_sequence()==Some(q.source)&&play.bridge.confirmed_world_time().is_some_and(|t|t.confirmed_frame==q.frame)
            &&q.pose==fleet.wood_pose_key()&&q.read.selected==selected&&play.bridge.economy()?.balance().to_bits()==q.read.balance.to_bits()
            &&pilot.frame==q.view.frame&&pilot.dir.distance_squared(q.view.observer)<=1e-20
            &&view.center.is_some_and(|d|d.distance_squared(q.view.observer)<=1e-20)
            &&stream.observers_ready()&&stream.stats().last_error.is_none()&&play.history_ready&&play.snow_ready).then_some(q.read)
    }

    /// Call in native_session_input before committing any local RuntimeInput.
    /// The `modal_clear` and `ready` bits must come from the actual fieldbook,
    /// map, focus and existing native stamp/scene gates. A seated modal still
    /// owns local input, but never acquires a vehicle work offer.
    pub fn reserve_input(&mut self, play:&NativeSessionPlay, fleet:&mut Fleet,
        pilot:&Pilot, keys:&ButtonInput<KeyCode>,mouse:&ButtonInput<MouseButton>,accepted_pad:Option<(Entity,&Gamepad)>,
        settings:Option<&control_settings::ControlSettings>,modal_clear:bool,ready:bool)->bool {
        self.reset_frame();
        if !self.is_active(play) {
            if self.active.is_some() { fleet.suspend_unified_controls(); }
            return self.owns_seat(play,fleet);
        }
        let requested=fleet.requests_unified_input(keys,mouse,accepted_pad.map(|(_,pad)|pad),settings);
        let hd_seat_ready=fleet.hd_wood_world().is_none()||!fleet.seated()||self.seat_ready.is_some_and(|stamp|
            fleet.hd_wood_world()==Some(stamp.world)&&fleet.wood_pose_key()==Some(stamp.pose)
                &&play.bridge.source_sequence()==Some(stamp.source)&&stamp.view.frame==pilot.frame&&pilot.dir.distance_squared(stamp.view.observer)<=1e-20);
        if requested && modal_clear && ready && hd_seat_ready && self.can_work(play) {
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

/// The actual HD reader may follow a physically occupied solo vehicle only
/// after the selected station/Fleet and original bank were truly attached.
/// The old parked foot is not the observer and cannot unlock this prefix.
pub(super) fn hd_seat_observer_ready(world:&World,play:&NativeSessionPlay,fleet:&Fleet,identity:replica::WorldIdentity)->bool{
    let Some((gate,owner))=world.get_resource::<NativeFleetFrame>().zip(world.get_resource::<ExtendedSessionOwner>())else{return false;};
    let Some((bank,models))=world.get_resource::<VerifiedHdFleetModelBank>().zip(world.get_resource::<NativeFleetOriginals>())else{return false;};
    let Some((tier,dir,_,_))=fleet.wood_pose_key()else{return false;};
    gate.owns_seat(play,fleet)&&gate.is_active(play)&&gate.station_attachment_current(play,fleet,bank)
        &&fleet.hd_wood_world()==Some(identity)&&play.normal_tree_tag.is_some_and(|tag|hd_station_owner_matches(play,owner,identity,tag))
        &&!owner.station_activation_pending()&&owner.station_fleet_model_tag()==bank.profile_tag()&&owner.station_fleet_model_terms()==bank.frozen_bytes()
        &&!owner.fault().is_some()&&gate.hd_model_tag==bank.profile_tag()&&models.tier_ready(bank,tier)
        &&world.get_resource::<Pilot>().is_some_and(|p|p.dir.distance_squared(dir)<=1e-20)
}
pub(super) fn same_rig_transform(a:&Transform,b:&Transform)->bool{
    a.translation.is_finite()&&a.rotation.is_finite()&&a.scale.is_finite()&&b.translation.is_finite()&&b.rotation.is_finite()&&b.scale.is_finite()
        &&a.translation.distance_squared(b.translation)<=1e-6&&a.rotation.dot(b.rotation).abs()>=1.-1e-6
        &&(a.scale-b.scale).abs().max_element()<=1e-5
}
fn visible_rig_meshes(world:&World,root:Entity)->bool{
    let Some(meshes)=world.get_resource::<Assets<Mesh>>()else{return false;};
    let mut stack=vec![root];let mut count=0usize;let mut visible=0usize;
    while let Some(e)=stack.pop(){
        count+=1;if count>4096||world.get_entity(e).is_err(){return false;}
        if let Some(mesh)=world.get::<Mesh3d>(e){
            if meshes.get(&mesh.0).is_none()||world.get::<GlobalTransform>(e).is_none(){return false;}
            if world.get::<InheritedVisibility>(e).is_some_and(|v|v.get()){visible+=1;}
        }
        if let Some(children)=world.get::<Children>(e){stack.extend(children.iter());}
    }
    visible>0
}
fn prepare_hd_seat(world:&mut World,rigs:&mut SystemState<Query<(Entity,&WorldAssetRoot,&WorldInstance,&InheritedVisibility,&GlobalTransform,&Transform),With<fleet::Rig>>>) {
    if !world.contains_resource::<NativeFleetFrame>(){return;}
    if crate::native_station::qa::enabled(){
        if let (Some(play),Some(fleet),Some(pilot),Some(stream))=(world.get_resource::<NativeSessionPlay>(),world.get_resource::<Fleet>(),world.get_resource::<Pilot>(),world.get_resource::<GlobalStreamRender>()){
            if let Some(identity)=play.bridge.station_solo_world(){
                if !fleet.seated()&&crate::native_station::qa::awaiting_exit(identity.profile)
                    &&normal_foot_is_current(play,pilot,stream,world.get_resource::<GlobalDecorBridge>(),world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<NativeOwnerTreeCollision>()){
                    crate::native_station::qa::foot(identity.profile);
                }
            }
        }
    }
    let stamp=(||->Option<HdSeatStamp>{
        let play=world.get_resource::<NativeSessionPlay>()?;let fleet=world.get_resource::<Fleet>()?;
        let gate=world.get_resource::<NativeFleetFrame>()?;let identity=play.bridge.extended_world_identity()?;
        if !hd_seat_observer_ready(world,play,fleet,identity){return None;}
        let owner=world.get_resource::<ExtendedSessionOwner>()?;let pilot=world.get_resource::<Pilot>()?;
        let view=world.get_resource::<WorldView>()?;let stream=world.get_resource::<GlobalStreamRender>()?;
        if !stream.observers_ready()||stream.frame()!=pilot.frame||stream.stats().last_error.is_some(){return None;}
        let bank=world.get_resource::<VerifiedHdFleetModelBank>()?;let models=world.get_resource::<NativeFleetOriginals>()?;
        let reader=hd_read(play,owner,fleet,gate.hd_model_tag,pilot.frame,stream.stats().ticks,Some(pilot.dir),None,view,
            world.get_resource::<GlobalDecorBridge>(),world.get_resource::<VerifiedOwnerTreeBank>()?,
            world.get_resource::<NativeOwnerTreeCollision>()?,bank,models)?;
        let pose=fleet.wood_pose_key()?;
        // This is the actual single visible original LOD0 instance of this
        // selected local seat, not just a successful asset request or a stale
        // old rig. Verify against the same existing art pose at current time.
        let instances=rigs.get(world).ok()?;
        let (root,asset,instance,visibility,global,local)=instances.single().ok()?;
        if !visibility.get()||world.get::<ChildOf>(root).is_some()||world.get::<Visibility>(root)==Some(&Visibility::Hidden)
            ||world.get::<SolidSceneRoot>(root).is_none()||!models.matches_seated_lod0(pose.0,asset)
            ||!world.get_resource::<WorldInstanceSpawner>()?.instance_is_ready(**instance)||!visible_rig_meshes(world,root){return None;}
        let frost=play.bridge.surface()?;
        let expected=fleet.native_model_pose(view,pilot.frame,frost,world.get_resource::<Time>()?.elapsed_secs())?;
        if !same_rig_transform(local,&expected)||!same_rig_transform(&global.compute_transform(),&expected){return None;}
        if fleet.selected_wood_pose_status(view,frost,reader.mode())!=OwnerTreeFootRead::Clear{return None;}
        let stamp=HdSeatStamp{world:identity,source:play.bridge.source_sequence()?,view:reader.view,pose,model_tag:bank.profile_tag()?,rig:root};
        if crate::native_station::qa::enabled()&&play.bridge.role()==SessionRole::Solo{
            if let Some(path)=VerifiedHdFleetModelBank::model_path(pose.0,0){
                if bank.unchanged_file(Path::new(path)){
                    let position=pilot.frame.local_to_body(expected.translation.as_dvec3()).to_array();
                    crate::native_station::qa::seat(identity.profile,pose.0,position,&play.root,path);
                }
            }
        }
        Some(stamp)
    })();
    world.resource_mut::<NativeFleetFrame>().seat_ready=stamp;
}
impl NativeFleetFrame {
    /// Central selected normal seat input/camera uses this exact completed
    /// current physical vehicle stamp, never the parked foot's readiness.
    pub(super) fn current_seat_rig(&self)->Option<Entity>{self.seat_ready.map(|stamp|stamp.rig)}
    pub(super) fn stationary_seat_current(&self,play:&NativeSessionPlay,fleet:&Fleet,pilot:&Pilot,stream:&GlobalStreamRender,
        decor:Option<&GlobalDecorBridge>,tree:Option<&VerifiedOwnerTreeBank>,collision:Option<&NativeOwnerTreeCollision>,
        bank:Option<&VerifiedHdFleetModelBank>,models:Option<&NativeFleetOriginals>)->bool {
        let Some(stamp)=self.seat_ready else{return false;};
        let (Some(decor),Some(tree),Some(collision),Some(bank),Some(models))=(decor,tree,collision,bank,models)else{return false;};
        self.owns_seat(play,fleet)&&self.is_active(play)&&fleet.hd_wood_world()==Some(stamp.world)
            &&play.normal_tree_tag.is_some()&&tree.profile_tag()==play.normal_tree_tag&&bank.profile_tag()==Some(stamp.model_tag)
            &&self.hd_model_tag==Some(stamp.model_tag)&&models.tier_ready(bank,stamp.pose.0)
            &&play.bridge.source_sequence()==Some(stamp.source)&&fleet.wood_pose_key()==Some(stamp.pose)
            &&decor.status().view==Some(stamp.view)&&decor.status().error.is_none()&&collision.read_ready(stamp.world,stamp.view)
            &&stream.observers_ready()&&stream.stats().last_error.is_none()&&stream.stats().ticks==stamp.view.stream_tick
            &&pilot.frame==stamp.view.frame&&stream.frame()==pilot.frame&&pilot.dir.distance_squared(stamp.view.observer)<=1e-20
            &&play.history_ready&&play.snow_ready&&play.object_scene_frame==Some(pilot.frame)&&play.object_stamp.is_some()
            &&play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())==play.object_stamp
    }
}

/// Read-only current original local driver's pelvis anchor. This is a
/// cosmetic pose, not an additional seat, input, camera or movement owner.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) struct LocalExteriorDriverRead{
    pub world:replica::WorldIdentity,pub root:Entity,pub seat:Entity,
    scene:bevy::asset::AssetId<WorldAsset>,tier:usize,
    pub frame:LocalFrame,pub source:u64,pub confirmed_frame:u64,pub pose:Transform,
}
/// Before propagation prepare the actual local seat pose; after propagation
/// require the exact freshly published HD physical seat and matching global
/// anchor. A cached anchor is only reusable on the same immutable original
/// rig instance. No scans of its mesh vertices or an additional hull query.
pub(super) fn local_exterior_driver(world:&World,prior:Option<LocalExteriorDriverRead>,post:bool)->Option<LocalExteriorDriverRead>{
    let play=world.get_resource::<NativeSessionPlay>()?;let fleet=world.get_resource::<Fleet>()?;
    let pilot=world.get_resource::<Pilot>()?;let view=world.get_resource::<WorldView>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;let gate=world.get_resource::<NativeFleetFrame>()?;
    let identity=play.bridge.extended_world_identity()?;
    if !fleet.exterior_driver_body_selected()||!pilot.captured||!hd_seat_observer_ready(world,play,fleet,identity)
        ||!world.get_resource::<cozy_menu::FieldState>()?.is_hidden()||world.get_resource::<native_interface::NativeMapFrame>()?.blocks_input()
        ||play.fatal_visual||play.bridge.fault().is_some()||!play.history_ready||!play.snow_ready{return None;}
    let mut windows=world.try_query_filtered::<&Window,With<PrimaryWindow>>()?;
    if !windows.single(world).ok()?.focused{return None;}
    if post{
        let mut cameras=world.try_query_filtered::<&Camera,With<GlobalCamera>>()?;
        if !cameras.single(world).ok()?.is_active||!gate.stationary_seat_current(play,fleet,pilot,stream,
            world.get_resource::<GlobalDecorBridge>(),world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<NativeOwnerTreeCollision>(),
            world.get_resource::<VerifiedHdFleetModelBank>(),world.get_resource::<NativeFleetOriginals>()){return None;}
    }
    let (root,tier,lod)=fleet::actual_wear_rig(world)?;
    if lod!=0||post&&gate.current_seat_rig()!=Some(root){return None;}
    let asset=world.get::<WorldAssetRoot>(root)?;
    let models=world.get_resource::<NativeFleetOriginals>()?;
    if !models.matches_seated_lod0(tier,asset){return None;}
    let root_pose=world.get::<Transform>(root)?;
    let expected=fleet.native_model_pose(view,pilot.frame,play.bridge.surface()?,world.get_resource::<Time>()?.elapsed_secs())?;
    if !same_rig_transform(root_pose,&expected){return None;}
    let seat=if let Some(old)=prior.filter(|r|r.world==identity&&r.root==root&&r.scene==asset.0.id()&&r.tier==tier){old.seat}else{
        let mut stack=vec![root];let mut count=0usize;let mut found=None;
        while let Some(e)=stack.pop(){
            count+=1;if count>4096||world.get_entity(e).is_err(){return None;}
            if world.get::<Name>(e).is_some_and(|n|n.as_str()=="Seat_Driver")&&found.replace(e).is_some(){return None;}
            if let Some(children)=world.get::<Children>(e){if count+stack.len()+children.len()>4096{return None;}stack.extend(children.iter());}
        }found?
    };
    if world.get::<Name>(seat)?.as_str()!="Seat_Driver"||world.get::<Mesh3d>(seat).is_some(){return None;}
    let mut at=seat;let mut pose=Transform::IDENTITY;
    for _ in 0..32{
        let local=world.get::<Transform>(at)?;
        if !local.translation.is_finite()||!local.rotation.is_finite()||(local.rotation.length_squared()-1.).abs()>1e-4
            ||(local.scale-Vec3::ONE).abs().max_element()>1e-5||world.get::<Visibility>(at)==Some(&Visibility::Hidden){return None;}
        pose=local.mul_transform(pose);
        if post&&world.get::<InheritedVisibility>(at).is_some_and(|v|!v.get()){return None;}
        if at==root{
            if post&&!same_rig_transform(&world.get::<GlobalTransform>(seat)?.compute_transform(),&pose){return None;}
            let time=play.bridge.confirmed_world_time()?;
            return Some(LocalExteriorDriverRead{world:identity,root,seat,scene:asset.0.id(),tier,frame:pilot.frame,
                source:play.bridge.source_sequence()?,confirmed_frame:time.confirmed_frame,pose});
        }
        at=world.get::<ChildOf>(at)?.parent();
    }None
}

/// Immutable source for the inactive Home catalogue. This owns neither a
/// Garage nor a selected chassis and survives an explicitly read-only Guest.
#[derive(Resource)]
struct DormantFleetCatalogue{profiles:FleetProfiles,home:DVec3,heading:DVec3}
impl DormantFleetCatalogue{
    fn matches(&self,fleet:&Fleet)->bool{
        fleet.pristine_unified_catalog()&&fleet.home_pose()==(self.home,self.heading)
            &&postcard::to_stdvec(&self.profiles).ok().zip(postcard::to_stdvec(fleet.profiles()).ok())
                .is_some_and(|(a,b)|a==b)
    }
}

/// Register the existing native fleet presentation once with its immutable
/// real catalog, before Startup. The empty inactive Fleet only gives the HUD
/// its original tier labels; without an attached extended Solo role it has no
/// ownership, seat, rig, selected vehicle or input authority. No old slot.
pub(super) fn install(app:&mut App, asset_root:&Path, home:DVec3,heading:DVec3,face_resolution:u32)->Result<(),String> {
    if app.world().contains_resource::<Fleet>() || app.world().contains_resource::<NativeFleetFrame>()
        ||app.world().contains_resource::<DormantFleetCatalogue>() {
        return Err("unified fleet already installed".into());
    }
    let profiles=FleetProfiles::load_for_global(asset_root,face_resolution)?;
    app.insert_resource(Fleet::new_unified(profiles.clone(),home,heading,false)?)
        .insert_resource(DormantFleetCatalogue{profiles,home,heading})
        .init_resource::<NativeFleetFrame>();
    Fleet::install_unified_presentation(app);
    remote::install(app);
    weather::install(app);
    app.add_systems(Update,(control_confirmed,dispatch_confirmed).chain()
        .run_if(resource_exists::<NativeSessionPlay>)
        .run_if(resource_exists::<ExtendedSessionOwner>)
        .run_if(resource_exists::<Fleet>)
        .after(native_session_dispatch).before(GlobalStreamingRenderSet))
        .add_systems(PostUpdate,prepare_hd_seat.in_set(NativeFleetWoodReady)
            .after(native_owner_trees::NativeOwnerTreeReadReady).before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
    Ok(())
}

/// Make the one pristine Fleet from PreparedExtendedSession::fleet_profile.
/// The owner's `finish(Some(&mut fleet))` validates and installs its private
/// saved Garage proof exactly once, *before* actual resources are installed.
/// Network seats remain unavailable on the standing BodyPose wire lane.
pub(super) fn prepare_for_profile(profiles:&FleetProfiles,home:DVec3,heading:DVec3)->Result<Fleet,String> {
    Fleet::new_unified(profiles.clone(),home,heading,false)
}

/// Remove the catalogue-only mutable shell after the actual V17 Guest
/// bridge has joined, before any Guest scene proof or read-only art binding.
pub(super) fn take_dormant_hd_guest_catalog(world:&mut World)->Result<(),String>{
    let play=world.get_resource::<NativeSessionPlay>().ok_or("actual combined Guest missing")?;
    let gate=world.get_resource::<NativeFleetFrame>().ok_or("native Fleet gate missing")?;
    let catalogue=world.get_resource::<DormantFleetCatalogue>().ok_or("actual Home Fleet catalogue missing")?;
    let fleet=world.get_resource::<Fleet>().ok_or("inactive Fleet catalogue missing")?;
    if play.bridge.role()!=SessionRole::Guest||play.bridge.hd_combined_network_terms().is_none()
        ||!play.bridge.hd_network_quarantined()||play.bridge.fault().is_some()
        ||world.contains_resource::<ExtendedSessionOwner>()||gate.active.is_some()
        ||gate.hd_model_tag.is_some()||!catalogue.matches(fleet){
        return Err("cannot remove a live or foreign Fleet for combined Guest".into());}
    Fleet::clear_selected_hd_art(world);
    // Retire any local-only rig still awaiting the ordinary presentation
    // update. Remote read-only roots have a separate marker.
    let local=world.query_filtered::<Entity,With<fleet::Rig>>().iter(world).collect::<Vec<_>>();
    for root in local{world.despawn(root);}
    world.remove_resource::<Fleet>();
    Fleet::reset_unified_ground(world);
    Ok(())
}
/// Only after the previous session/owner is dropped, allow the same original
/// empty Home catalogue back for a future actual local owner. No Guest
/// Garage or local chassis may be created by presentation teardown.
pub(super) fn restore_dormant_catalog(world:&mut World)->Result<(),String>{
    if world.contains_resource::<NativeSessionPlay>()||world.contains_resource::<ExtendedSessionOwner>(){
        return Err("cannot restore inactive Fleet catalogue with a live session".into());}
    let gate=world.get_resource::<NativeFleetFrame>().ok_or("native Fleet gate missing")?;
    let catalogue=world.get_resource::<DormantFleetCatalogue>().ok_or("actual Home Fleet catalogue missing")?;
    if gate.active.is_some()||gate.hd_model_tag.is_some(){return Err("live Fleet attachment during Home restoration".into());}
    if let Some(fleet)=world.get_resource::<Fleet>(){
        return if catalogue.matches(fleet){Ok(())}else{Err("foreign Fleet during Home restoration".into())};}
    let empty=Fleet::new_unified(catalogue.profiles.clone(),catalogue.home,catalogue.heading,false)?;
    world.insert_resource(empty);
    Fleet::reset_unified_ground(world);
    Ok(())
}

/// Commit only the freshly prepared one real fleet at the same native start
/// boundary as the validated bridge + ExtendedSessionOwner. No garage replay.
/// Install only the immutable profile returned by the real, validated
/// ExtendedSessionOwner::join_guest_with_fleet_profile selection. No mutable
/// local fleet/garage is attached for Guest.
pub(super) fn attach_guest_profile(world:&mut World,profile:FleetProfiles,identity:replica::WorldIdentity)->Result<(),String>{
    let play=world.get_resource::<NativeSessionPlay>().ok_or("Guest-Fahrzeugdarstellung ohne Sitzung")?;
    if play.bridge.role()!=SessionRole::Guest||!play.bridge.fleet_pose_capability()
        ||play.bridge.hd_combined_network_terms().is_some()
        ||play.bridge.extended_world_identity()!=Some(identity)||play.bridge.fault().is_some()
        ||world.contains_resource::<ExtendedSessionOwner>(){
        return Err("Guest-Fahrzeugkatalog gehoert nicht zur aktuellen V6-Sitzung".into());
    }
    let mut read=world.get_resource_mut::<crate::fleet::RemoteFleetArtRead>().ok_or("Guest-Fahrzeugdarstellung nicht installiert")?;
    read.bind(identity,profile)
}
fn hd_guest_bank_matches(play:&NativeSessionPlay,terms:&HdCombinedGuestTerms,bank:&VerifiedHdFleetModelBank)->bool{
    let Some((_,station,_))=play.bridge.hd_combined_network_terms()else{return false;};
    let Some((world,plan,tag))=play.bridge.hd_network_scene_selection()else{return false;};
    play.bridge.role()==SessionRole::Guest&&play.bridge.fleet_pose_capability()&&play.bridge.fault().is_none()
        &&play.bridge.extended_world_identity()==Some(world)&&terms.world()==world&&play.normal_tree_tag==Some(tag)
        &&terms.station_selection().frozen_bytes()==station&&terms.station_selection().matches_plan_bytes(plan)
        &&terms.station_selection().matches_verified_fleet_bank(&play.root,bank)
}
/// V17 Guest receives ONLY the actual matched immutable original profile.
/// The eventual role lifecycle must have removed its inactive catalogue
/// Fleet before this call; never give a Guest a mutable Garage or chassis.
pub(super) fn attach_hd_combined_guest(world:&mut World,terms:&HdCombinedGuestTerms)->Result<(),String>{
    if world.contains_resource::<Fleet>()||world.contains_resource::<ExtendedSessionOwner>(){return Err("combined HD Guest cannot own a mutable Fleet".into());}
    let play=world.get_resource::<NativeSessionPlay>().ok_or("actual combined Guest missing")?;
    let bank=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("actual original combined Guest bank missing")?;
    if !play.bridge.hd_network_quarantined()||!hd_guest_bank_matches(play,terms,bank){return Err("foreign combined HD Guest original Fleet selection".into());}
    let (tag,bytes)=(bank.profile_tag().ok_or("combined Guest Fleet bank invalid")?,bank.frozen_bytes().ok_or("combined Guest Fleet terms invalid")?.to_vec());
    world.get_resource_mut::<crate::fleet::RemoteFleetArtRead>().ok_or("actual read-only Guest Fleet presentation missing")?
        .bind_hd(terms.world(),terms.fleet_profile().clone(),tag,&bytes)
}
pub(super) fn hd_combined_guest_ready(world:&World,play:&NativeSessionPlay,terms:&HdCombinedGuestTerms)->Result<bool,String>{
    if world.contains_resource::<Fleet>()||world.contains_resource::<ExtendedSessionOwner>(){
        return Err("combined HD Guest mutable Fleet or owner present".into());}
    let bank=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("actual combined Guest bank missing")?;
    if !hd_guest_bank_matches(play,terms,bank)||!world.get_resource::<VerifiedOwnerTreeBank>().is_some_and(|b|
        b.profile_tag()==play.normal_tree_tag&&b.matches_root(&play.root))
        ||!world.get_resource::<crate::fleet::RemoteFleetArtRead>().is_some_and(|r|
            r.matches_hd_bank(terms.world(),bank.profile_tag(),bank.frozen_bytes())&&r.profiles_for(terms.world()).is_some_and(|p|
                postcard::to_stdvec(p).ok().zip(postcard::to_stdvec(terms.fleet_profile()).ok()).is_some_and(|(a,b)|a==b))){
        return Err("actual combined Guest Fleet source/terms changed".into());}
    originals_ready(world,&play.root)
}
/// Only an authenticated current Guest snapshot with the same original
/// verified bank/source/time/marks can yield the read-only mechanical hull
/// (or an explicitly confirmed no-chassis). No local simulation or grant.
pub(super) fn current_guest_hd_body(world:&World,play:&NativeSessionPlay)->Result<Option<FleetBodyRead>,String>{
    let bridge=&play.bridge;
    if bridge.role()!=SessionRole::Guest||bridge.hd_combined_network_terms().is_none()||bridge.hd_network_quarantined()
        ||!bridge.guest_industry_topology_control_ready()||bridge.fault().is_some()||play.fatal_visual
        ||world.contains_resource::<Fleet>()||world.contains_resource::<ExtendedSessionOwner>(){
        return Err("actual combined Guest hull observation unavailable".into());}
    current_guest_hd_body_read(world,play)
}
/// Topology staging only: an authenticated read-only V6 pose can arrive
/// during the real V17 Guest quarantine, before ACK/Grant. No gameplay or
/// authority is granted here. Unknown/stale read is NOT an empty chassis.
pub(super) fn current_guest_hd_body_for_topology(world:&World,play:&NativeSessionPlay)->Result<Option<FleetBodyRead>,String>{
    let bridge=&play.bridge;
    let (binding,_,source,clock,_)=bridge.guest_hd_combined_topology_frontier().ok_or("actual V17 Guest topology challenge unavailable")?;
    if bridge.role()!=SessionRole::Guest||bridge.extended_world_identity()!=Some(binding.world)
        ||bridge.guest_session()!=Some(binding.session)||bridge.source_sequence()!=Some(source)
        ||bridge.confirmed_world_time()!=Some(clock)||bridge.fault().is_some()||play.fatal_visual
        ||world.contains_resource::<Fleet>()||world.contains_resource::<ExtendedSessionOwner>(){
        return Err("foreign current V17 Guest topology hull read".into());}
    current_guest_hd_body_read(world,play)
}
fn current_guest_hd_body_read(world:&World,play:&NativeSessionPlay)->Result<Option<FleetBodyRead>,String>{
    let bridge=&play.bridge;
    let id=bridge.extended_world_identity().ok_or("actual combined Guest world missing")?;
    let bank=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("actual combined Guest original bank missing")?;
    let art=world.get_resource::<crate::fleet::RemoteFleetArtRead>().ok_or("actual combined Guest original binding missing")?;
    let models=world.get_resource::<NativeFleetOriginals>().ok_or("actual original Guest chassis handles missing")?;
    if !bank.matches_root(&play.root)||!art.matches_hd_bank(id,bank.profile_tag(),bank.frozen_bytes())
        ||!(0..5).all(|tier|models.tier_ready(bank,tier)){
        return Err("actual combined Guest original bank/handles unavailable".into());}
    let hud=play.controls.hud(bridge)?;
    let read=hud.confirmed_remote_fleet.ok_or("actual current authenticated Fleet snapshot missing")?;
    let stamp=bridge.confirmed_object_read().and_then(|r|r.presentation_stamp()).ok_or("actual current Guest object frontier missing")?;
    if hud.guest_session!=bridge.guest_session()||hud.guest_session.is_none()||hud.confirmed_pose_sequence!=Some(read.sequence)
        ||hud.confirmed_local_pose!=Some(read.guest)||bridge.source_sequence()!=Some(read.source_sequence)
        ||stamp.revision!=read.object_revision||bridge.confirmed_world_time().is_none_or(|t|t.confirmed_frame!=read.confirmed_frame){
        return Err("actual combined Guest hull frontier differs".into());}
    match read.host{
        crate::transport::HostPresence::Foot(foot) if hud.confirmed_remote_pose==Some(foot)=>{},
        crate::transport::HostPresence::Driver{rig_generation} if hud.confirmed_remote_pose.is_none()
            &&read.vehicle.is_some_and(|r|r.generation==rig_generation)=>{},
        _=>return Err("actual combined Guest Host presence differs".into()),
    }
    let Some(rig)=read.vehicle else{return Ok(None);};
    FleetBodyRead::from_confirmed_hd_wire(rig,art.profiles_for(id).ok_or("actual combined Guest Fleet profile missing")?).map(Some)
}
pub(super) fn hd_combined_host_ready(world:&World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner)->Result<bool,String>{
    let identity=owner.world_identity();let normal=play.normal_tree_tag.ok_or("actual combined Host tree selection missing")?;
    let bank=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("actual combined Host Fleet bank missing")?;
    let fleet=world.get_resource::<Fleet>().ok_or("actual combined Host Fleet missing")?;
    let gate=world.get_resource::<NativeFleetFrame>().ok_or("actual combined Host Fleet attachment missing")?;
    if play.bridge.hd_combined_network_terms().is_none()||!play.bridge.hd_network_quarantined()||!owner.station_activation_pending()
        ||!hd_station_owner_matches(play,owner,identity,normal)||!gate.station_attachment_current(play,fleet,bank)
        ||!world.get_resource::<VerifiedOwnerTreeBank>().is_some_and(|b|b.profile_tag()==Some(normal)&&b.matches_root(&play.root))
        ||owner.station_fleet_model_tag()!=bank.profile_tag()||owner.station_fleet_model_terms()!=bank.frozen_bytes()
        ||fleet.wood_pose_key().is_some()||fleet.seated()||fleet.garage_open()||play.bridge.extended_active_frame().is_some(){
        return Err("actual combined Host Fleet quarantine/source changed".into());}
    originals_ready(world,&play.root)
}
pub(super) fn attach_prepared(world:&mut World,mut fleet:Fleet,identity:replica::WorldIdentity)->Result<(),String> {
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
    let hd_model_tag=if let Some(normal)=play.normal_tree_tag{
        let tree=world.get_resource::<VerifiedOwnerTreeBank>().ok_or("actual selected HD tree proof missing")?;
        let bank=world.get_resource::<VerifiedHdFleetModelBank>().ok_or("actual selected HD Fleet original proof missing")?;
        let models=world.get_resource::<NativeFleetOriginals>().ok_or("actual selected HD Fleet originals not staged")?;
        let tag=bank.profile_tag().ok_or("invalid HD Fleet original pin bank")?;
        if !hd_station_owner_matches(play,owner,identity,normal)
            ||owner.station_fleet_model_tag()!=Some(tag)||owner.station_fleet_model_terms()!=bank.frozen_bytes()
            ||tree.profile_tag()!=Some(normal)||!tree.matches_root(&play.root)||!bank.matches_root(&play.root)||models.tag!=tag{
            return Err("HD Fleet original/station/world selection differs".into());
        }
        // Check the same actual file stamps at each new selected attachment,
        // never merely a previous session's successfully loaded handle.
        for tier in 0..5{for lod in 0..3u8{
            let rel=VerifiedHdFleetModelBank::model_path(tier,lod).ok_or("missing original Fleet pin")?;
            if !bank.unchanged_file(Path::new(rel)){return Err("actual original HD Fleet file changed; new verified package required".into());}
        }}
        fleet.bind_hd_wood_world(identity)?;Some(tag)
    }else{
        if owner.station_selection().is_some()||fleet.hd_wood_world().is_some(){return Err("foreign normal station Fleet binding".into());}
        None
    };
    world.insert_resource(fleet);
    Fleet::reset_unified_ground(world);
    let mut gate=world.resource_mut::<NativeFleetFrame>();
    gate.reset_frame();gate.reset_wire();gate.active=Some(identity);gate.hd_model_tag=hd_model_tag;
    Ok(())
}

/// Session teardown: discard that Garage only with the closing authority,
/// preserve all files. Keep only the existing immutable catalog for empty
/// presentation assets. Actual rigs/audio/UI hide through PlayRead when no
/// session exists; no stale vehicle can operate on a different world.
pub(super) fn detach(world:&mut World) -> Result<(),String> {
    Fleet::clear_selected_hd_art(world);
    if let Some(mut read)=world.get_resource_mut::<crate::fleet::RemoteFleetArtRead>(){read.clear();}
    if !world.contains_resource::<NativeFleetFrame>() {return Ok(());}
    let mut gate=world.resource_mut::<NativeFleetFrame>();
    gate.reset_frame();gate.reset_wire();gate.active=None;gate.hd_model_tag=None;
    drop(gate);
    if let Some(f)=world.get_resource::<Fleet>(){
        if let Some(role)=world.get_resource::<NativeSessionPlay>().and_then(|p|
            p.bridge.hd_combined_network_terms().map(|_|p.bridge.role())){
            // A failed Guest start may not yet have removed the pristine
            // shell. A closing Host may have a different actual station
            // home. Neither publishes a new owner until the session is gone.
            if role==SessionRole::Guest&&!world.get_resource::<DormantFleetCatalogue>().is_some_and(|c|c.matches(f)){
                return Err("unexpected mutable Fleet during combined Guest teardown".into());}
            world.remove_resource::<Fleet>();
        }else{
            let (home,heading)=f.dormant_home_pose();
            let empty=Fleet::new_unified(f.profiles().clone(),home,heading,false)?;
            world.insert_resource(empty);
        }
    }
    Fleet::reset_unified_ground(world);
    Ok(())
}

/// Actual confirmed selected parked body (or explicit no selected owned
/// chassis) captured before the one Fleet is temporarily scoped for storage.
/// Private provenance binds source and exact owner frame, not a second hull.
pub(super) struct NativeFleetBodyRead{
    role:SessionRole,world:replica::WorldIdentity,source:u64,frame:Option<ConfirmedWorldFrame>,body:Option<FleetBodyRead>,
    clock:Option<global_world_time::WorldTimeSnapshot>,driver_direction:Option<DVec3>,
    // Captured only from the actual attached paid Fleet in this same
    // canonical active owner frame. A seat flag alone is not a hull proof.
    seat_observed:bool,occupied_paid:bool,
}
impl NativeFleetBodyRead{
    pub(super) fn current(world:&World,play:&NativeSessionPlay)->Result<Self,String>{
        if let Some((pilot,stream))=world.get_resource::<Pilot>().zip(world.get_resource::<GlobalStreamRender>()){
            return Self::current_for_dispatch(world,play,pilot,stream);}
        let gate=world.get_resource::<NativeFleetFrame>().ok_or("actual local fleet body authority unavailable")?;
        let actual=world.get_resource::<Fleet>().ok_or("actual fleet body must be captured before mutable scope")?;
        let view=world.get_resource::<WorldView>().ok_or("actual fleet body terrain missing")?;
        Self::from_parts(play,gate,actual,view,world.get_resource::<VerifiedHdFleetModelBank>())
    }
    /// The actual central dispatcher scopes Pilot/stream out of World. Only
    /// this exact current previous physical original seat stamp may also
    /// furnish the seated V17 Host's body-space observer for its one tick.
    pub(super) fn current_for_dispatch(world:&World,play:&NativeSessionPlay,pilot:&Pilot,stream:&GlobalStreamRender)->Result<Self,String>{
        let gate=world.get_resource::<NativeFleetFrame>().ok_or("actual local fleet body authority unavailable")?;
        let actual=world.get_resource::<Fleet>().ok_or("actual fleet body must be captured before mutable scope")?;
        let view=world.get_resource::<WorldView>().ok_or("actual fleet body terrain missing")?;
        let bank=world.get_resource::<VerifiedHdFleetModelBank>();
        let mut read=Self::from_parts(play,gate,actual,view,bank)?;
        if read.role==SessionRole::Host&&play.bridge.hd_combined_network_terms().is_some()&&gate.owns_seat(play,actual)
            &&read.body.is_some()&&read.clock.is_some()&&read.frame.is_none()
            &&gate.stationary_seat_current(play,actual,pilot,stream,world.get_resource::<GlobalDecorBridge>(),
                world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<NativeOwnerTreeCollision>(),bank,world.get_resource::<NativeFleetOriginals>()){
            read.driver_direction=actual.wood_pose_key().map(|(_,dir,_,_)|dir);
        }
        Ok(read)
    }
    pub(super) fn from_parts(play:&NativeSessionPlay,gate:&NativeFleetFrame,actual:&Fleet,view:&WorldView,bank:Option<&VerifiedHdFleetModelBank>)->Result<Self,String>{
        let bridge=&play.bridge;
        let combined=bridge.role()==SessionRole::Host&&bridge.hd_combined_network_terms().is_some();
        let selected=bridge.station_solo_world().is_some()||combined;
        let pending=bridge.station_solo_pending()||bridge.hd_network_quarantined();
        let attached=if selected{bank.is_some_and(|bank|gate.station_attachment_current(play,actual,bank))
            &&(!pending||actual.wood_pose_key().is_none()&&!actual.seated()&&!actual.garage_open())}
            else{gate.is_active(play)};
        if !(bridge.role()==SessionRole::Solo||combined)||!attached{return Err("actual selected local fleet body authority unavailable".into());}
        let frost=bridge.surface().ok_or("actual fleet body frost missing")?;
        let world=bridge.extended_world_identity().ok_or("missing actual body world")?;
        let frame=bridge.extended_active_frame();let clock=bridge.confirmed_world_time();
        let body=actual.paid_body_read(view,frost)?;
        let seat_observed=actual.seated();
        // E288 already authorizes ongoing paid autonomous robot work while
        // driving. Prove the same selected actual paid mechanical hull from
        // the canonical active frame; no stale parked-foot fallback.
        let occupied_paid=seat_observed&&!actual.garage_open()&&selected&&!pending
            &&gate.is_active(play)&&gate.owns_seat(play,actual)&&actual.profiles().energy_free_players()
            &&actual.hd_wood_world()==Some(world)&&actual.wood_pose_key().is_some()
            &&body.is_some()&&bank.is_some_and(|bank|gate.station_attachment_current(play,actual,bank))
            &&bridge.profile().matches_frost_geometry(frost)
            &&frame.zip(clock).is_some_and(|(frame,clock)|clock.confirmed_frame==frame.frame);
        Ok(Self{role:bridge.role(),world,
            source:bridge.source_sequence().ok_or("missing actual body source")?,frame,
            body,clock,driver_direction:None,seat_observed,occupied_paid})
    }
    pub(super) fn matches(&self,bridge:&GlobalSessionBridge)->bool{
        bridge.role()==self.role&&(self.role==SessionRole::Solo||self.role==SessionRole::Host&&bridge.hd_combined_network_terms().is_some())
            &&bridge.extended_world_identity()==Some(self.world)&&bridge.source_sequence()==Some(self.source)&&bridge.extended_active_frame()==self.frame
            &&bridge.confirmed_world_time()==self.clock&&bridge.fault().is_none()
    }
    /// A valid grounded/parked state is distinct from an observed seat
    /// without its current exact paid hull. Only ongoing E288 work consumes
    /// the occupied read; other physical readers keep their existing guard.
    pub(super) fn robot_occupied_body_current(&self,bridge:&GlobalSessionBridge)->Option<bool>{
        if !self.matches(bridge){return None;}
        if !self.seat_observed{return Some(false);}
        (self.occupied_paid&&self.body.is_some()&&self.frame.is_some()&&!bridge.hd_network_quarantined()
            &&!bridge.station_solo_pending()).then_some(true)
    }
    pub(super) fn blocks_body(&self,point:DVec3,radius:f64,vertical_half:f64)->bool{
        self.body.is_some_and(|b|b.blocks_body(point,radius,vertical_half))
    }
    /// Same actual bound parked body for the later selected native foot sweep.
    /// A valid explicit no-chassis read differs from a missing/foreign read.
    pub(super) fn blocks_hd_foot_sweep(&self,from:DVec3,to:DVec3,height_m:f64,radius:f64,curve_margin:f64)->bool{
        self.body.is_some_and(|b|b.blocks_hd_foot_sweep(from,to,height_m,radius,curve_margin))
    }
}
impl crate::global_session_controls::HdCombinedDriverWitness for NativeFleetBodyRead{
    fn driver_direction(&self,bridge:&GlobalSessionBridge)->Option<DVec3>{
        (self.role==SessionRole::Host&&self.body.is_some()&&self.frame.is_none()
            &&!bridge.hd_network_quarantined()&&self.matches(bridge))
            .then_some(self.driver_direction).flatten().filter(|v|v.is_normalized())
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
    let paid=PaidObstacles::new(world.get_resource::<IndustryPresentation>(),world.get_resource::<RobotPresentation>())
        .with_current_peer(play).ok()?;
    let selected=play.normal_tree_tag.is_some()||fleet.hd_wood_world().is_some();
    let wood=if selected{(||hd_read(play,owner,fleet,gate.hd_model_tag,pilot.frame,stream.stats().ticks,Some(pilot.dir),None,view,
        world.get_resource::<GlobalDecorBridge>(),world.get_resource::<VerifiedOwnerTreeBank>()?,world.get_resource::<NativeOwnerTreeCollision>()?,
        world.get_resource::<VerifiedHdFleetModelBank>()?,world.get_resource::<NativeFleetOriginals>()?))()}else{None};
    let mode=wood.as_ref().map_or(if selected{FleetWoodMode::Unavailable}else{FleetWoodMode::Legacy},NativeFleetWoodRead::mode);
    let grounded=play.bridge.runtime().movement().grounded()&&!play.bridge.runtime().movement().swimming();
    Some(fleet.availability_with_wood(view,pilot,play.bridge.economy()?,play.bridge.surface()?,paid.query(),mode,true,ready,grounded))
}

/// One operation-local parked Fleet demand for the same actual confirmed
/// Industry/Storage frame. The Fleet is explicitly borrowed out of World
/// by that owner; re-use the actual original HD collision read instead of
/// pretending the missing Resource is an old unbound Legacy vehicle. No
/// hull/pose authority or mutable battery leaves this call, just the real
/// Fleet-created opaque non-copy storage demand.
pub(super) fn prepare_industry_storage_demand(world:&World,play:&NativeSessionPlay,owner:&ExtendedSessionOwner,
    fleet:&Fleet,frame:ConfirmedWorldFrame)->Result<Option<crate::fleet::FleetStorageDemand>,String>{
    let bridge=&play.bridge;let identity=owner.world_identity();
    let combined=bridge.role()==SessionRole::Host&&bridge.hd_combined_network_terms().is_some();
    if !(bridge.role()==SessionRole::Solo||combined)||bridge.extended_world_identity()!=Some(identity)
        ||bridge.extended_active_frame()!=Some(frame)||bridge.fault().is_some()||owner.fault().is_some(){
        return Err("foreign current industry Fleet storage authority".into());
    }
    if combined{
        // The existing selected storage grant is local-only until the full
        // dynamic peer and paid state has its actual reciprocal proof.
        if bridge.hd_network_quarantined()||bridge.host_industry_topology_locked()||owner.station_activation_pending()
            ||!owner.combined_station_industry_enabled()||!owner.storage_power_enabled()||fleet.hd_wood_world()!=Some(identity)
            ||play.normal_tree_tag.is_none(){return Ok(None);}
        let Ok(peer)=play.controls.host_peer_body_read(bridge)else{return Ok(None);};
        if !peer.matches(bridge,&play.controls)||peer.body().is_some(){return Ok(None);}
    }
    let view=world.get_resource::<WorldView>().ok_or("actual storage vehicle terrain missing")?;
    let frost=bridge.surface().ok_or("actual storage vehicle frost missing")?;
    let paid=PaidObstacles::new(world.get_resource::<IndustryPresentation>(),world.get_resource::<RobotPresentation>());
    let selected=play.normal_tree_tag.is_some()||fleet.hd_wood_world().is_some();
    if !selected{
        // Historical non-HD local storage contract, exactly as before.
        return fleet.prepare_storage_power(view,frost,paid.query(),identity,frame);
    }
    let wood=(||{
        let gate=world.get_resource::<NativeFleetFrame>()?;
        let pilot=world.get_resource::<Pilot>()?;let stream=world.get_resource::<GlobalStreamRender>()?;
        if !owner_current(play,owner,frame)||!gate.can_work(play)||!stream.observers_ready()||stream.stats().last_error.is_some(){return None;}
        // A newly paid stage must really have its original support/physical
        // geometry installed. An unresolved stage is not empty space.
        let plan=native_homebase::ready_plan_with_owner(world,bridge,owner)?;
        let paid_stage=owner.station_read(bridge).ok()?.paid_stage();
        if !view.support.normal_vehicle_support_ready(plan,paid_stage.paid_wings().len()){return None;}
        hd_read(play,owner,fleet,gate.hd_model_tag,pilot.frame,stream.stats().ticks,Some(pilot.dir),None,view,
            world.get_resource::<GlobalDecorBridge>(),world.get_resource::<VerifiedOwnerTreeBank>()?,world.get_resource::<NativeOwnerTreeCollision>()?,
            world.get_resource::<VerifiedHdFleetModelBank>()?,world.get_resource::<NativeFleetOriginals>()?)
    })();
    // Same exact bounded original woody + paid station/base swept-hull
    // proof. An unknown current scene never falls back to legacy circles.
    let Some(wood)=wood else{return Ok(None);};
    fleet.prepare_storage_power_with_wood(view,frost,paid.query(),wood.mode(),identity,frame)
}

/// Exact operation-local routing for all actual session/vehicle/robot
/// receipts. Only current active + staged chunks; no retained global key
/// history or copied receipt payload to exhaust as the planet melts.
pub(super) fn notice_delta_visible(pending:&mut SnowDirtyQueue,delta:&ThawDelta,stream:&GlobalStreamRender)->Result<(),String> {
    super::notice_snow_delta(pending,delta,stream)
}

/// Real current authenticated post-peer radial foot capsule. This is only
/// a conservative obstacle to the same original chassis sweep, never a
/// persistent collider or a client-supplied position.
#[derive(Clone,Copy)]
struct PeerFootObstacle{dir:DVec3,bottom:f64,height:f64}
impl PeerFootObstacle{
    fn from_actual(body:crate::transport::BodyPose,settings:MovementSettings)->Result<Self,String>{
        let foot=DVec3::from_array(body.foot_body);
        let dir=foot.try_normalize().ok_or("actual V17 peer foot cannot normalize")?;
        let bottom=foot.length();let height=settings.body(body.crouched);
        if !dir.is_normalized()||!bottom.is_finite()||bottom<=0.30||!height.is_finite()||height<0.60{
            return Err("invalid actual V17 peer capsule".into());}
        Ok(Self{dir,bottom,height})
    }
    fn blocks_body(self,point:DVec3,r:f64,y:f64)->bool{
        let Some(dir)=point.try_normalize()else{return true;};
        let radius=point.length();
        if !r.is_finite()||r<0.||!y.is_finite()||y<0.||!radius.is_finite()||radius<=y{return true;}
        let bottom=radius-y;
        // Exact conservative radial intervals; the original body-cell
        // geometry already includes curvature, articulation and sweep pad.
        if bottom>self.bottom+self.height||radius+y<self.bottom{return false;}
        // Enclose both radial cylinders by their angular caps at the
        // smallest possible radius. This stays conservative at flight
        // altitude and avoids a fixed Euclidean/planet-radius approximation.
        let aperture=(r/bottom).min(1.).asin()+(0.30/self.bottom).asin();
        dir.angle_between(self.dir)<=aperture+1e-8
    }
}
/// Same original, canonical paid rows in both movement and garage UI. A
/// resource with no actual paid rows gives None, preserving cheap old paths.
/// Combined Host work adds the actual post-peer body to every existing
/// bounded physical vehicle candidate/exit/charge/recall query.
#[derive(Clone,Copy)]
pub(super) struct PaidObstacles<'a>{industry:Option<&'a IndustryPresentation>,robots:Option<&'a RobotPresentation>,peer:Option<PeerFootObstacle>}
impl<'a> PaidObstacles<'a>{
    pub(super) fn new(industry:Option<&'a IndustryPresentation>,robots:Option<&'a RobotPresentation>)->Self{Self{industry,robots,peer:None}}
    fn with_current_peer(mut self,play:&NativeSessionPlay)->Result<Self,String>{
        if play.bridge.role()==SessionRole::Host&&play.bridge.hd_combined_network_terms().is_some(){
            let read=play.controls.host_peer_body_read(&play.bridge)?;
            if !read.matches(&play.bridge,&play.controls){return Err("actual post-peer Fleet collision frontier changed".into());}
            // A confirmed no-peer read is distinct from an absent/failed
            // authenticated current read. Only the former permits no blocker.
            self.peer=read.body().map(|b|PeerFootObstacle::from_actual(b,*play.bridge.runtime().settings())).transpose()?;
        }
        Ok(self)
    }
    pub(super) fn query(&self)->Option<&dyn FleetPaidRead>{
        (self.industry.is_some_and(IndustryPresentation::has_rows)||self.robots.is_some_and(RobotPresentation::has_rows)||self.peer.is_some()).then_some(self as &dyn FleetPaidRead)
    }
}
impl FleetPaidRead for PaidObstacles<'_>{
    fn blocks_body(&self,point:DVec3,horizontal_radius:f64,vertical_half:f64)->bool{
        self.industry.is_some_and(|p|p.blocks_body(point,horizontal_radius,vertical_half))
            ||self.robots.is_some_and(|p|p.blocks_body(point,horizontal_radius,vertical_half))
            ||self.peer.is_some_and(|p|p.blocks_body(point,horizontal_radius,vertical_half))
    }
}
struct Authority<'a> {
    play:&'a mut NativeSessionPlay,
    owner:&'a mut ExtendedSessionOwner,
    frame:ConfirmedWorldFrame,
    view:&'a WorldView,
    paid:PaidObstacles<'a>,
    hd_expected:bool,
    wood:Option<NativeFleetWoodRead<'a>>,
    wet:Option<&'a mut MeltWetness>,
    replaced_foot:bool,
    purchase_admission:Option<LocalExternalAdmission>,
}
impl Authority<'_> {
    fn valid(&self)->bool {
        local_fleet_work_ready(self.play)
            && self.play.bridge.extended_world_identity()==Some(self.owner.world_identity())
            && self.play.bridge.surface().is_some()
            && self.play.bridge.economy().is_some_and(|e|!e.sandbox())
            && self.play.bridge.object_marks().is_some()
            && self.play.bridge.fault().is_none() && self.owner.fault().is_none() && !self.play.fatal_visual
            && (!self.hd_expected||self.wood.is_some())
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
    fn foot_grounded(&self)->bool{let actual=self.play.bridge.runtime().movement();self.valid()&&actual.grounded()&&!actual.swimming()}
    fn paid_obstacles(&self)->Option<&dyn FleetPaidRead>{self.paid.query()}
    fn wood_mode(&self)->FleetWoodMode<'_>{self.wood.as_ref().map_or(if self.hd_expected{FleetWoodMode::Unavailable}else{FleetWoodMode::Legacy},NativeFleetWoodRead::mode)}
    fn replace_foot_runtime(&mut self,runtime:GlobalGameplayRuntime)->Result<(),String> {
        let view=self.view;let paid=self.paid;let wood=self.wood.as_ref();let hd_expected=self.hd_expected;
        if hd_expected&&(!runtime.movement().grounded()||runtime.movement().swimming()||wood.is_none()){
            return Err("selected HD seat exit requires actual dry confirmed foot".into());
        }
        self.play.bridge.replace_extended_foot_runtime(self.owner.world_identity(),runtime,
            &view.terrain,&view.support, |foot,height|{
                let blocked=if hd_expected{wood.is_none_or(|read|read.foot_at(foot,height).blocked())}
                    else{view.woody.iter().any(|q|arc(*q,foot.normalize())<0.55)};
                blocked||paid.query().is_some_and(|p|p.blocks_foot(foot,height))
            })?;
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
        let qa_info=if crate::native_station::qa::enabled()&&self.play.bridge.role()==SessionRole::Solo{
            admission.as_ref().zip(self.play.bridge.economy()).map(|(a,e)|(a.order().seq,spend.tier(),spend.cost(),e.balance()))
        }else{None};
        let result=self.owner.debit_local_garage(&mut self.play.bridge,profiles,before,spend,Some(self.frame),admission);
        if result.is_ok(){if let Some(((seq,tier,price,balance),economy))=qa_info.zip(self.play.bridge.economy()){
            crate::native_station::qa::paid(self.owner.world_identity().profile,false,tier,seq,price,balance,economy.balance());
        }}
        result
    }
    fn accept_ground(&mut self,stream:&GlobalStreamRender,disc:GroundDisc)->Result<f64,String> {
        let NativeSessionPlay {bridge,pending,history_ready,scanner_external,..}=&mut *self.play;
        let owner=&mut *self.owner;
        let frame=self.frame;
        let id=owner.world_identity();
        let mut wet=self.wet.as_deref_mut();
        let receipt=bridge.apply_external_ground(id,disc, |read:ExternalGroundRead<'_>| {
            // Bridge has applied the actual canonical paid area/story receipt
            // and lends its exact resulting state and before/delta here.
            if !*history_ready {return Err("Flotte: keine bestätigte Schneehistorie".into());}
            notice_delta_visible(pending,read.delta,stream)?;
            if let Some(wet)=wet.as_deref_mut() {notice_confirmed_wetness(wet,read.delta,read.before);}
            owner.note_external_ground(frame,&read)?;
            scanner_external.record(&read);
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
    local_fleet_work_ready(play) && play.bridge.fault().is_none() && owner.fault().is_none() && !play.fatal_visual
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
    hd_rows:(Option<Res<GlobalDecorBridge>>,Option<Res<VerifiedOwnerTreeBank>>,Option<Res<NativeOwnerTreeCollision>>,
        Option<Res<VerifiedHdFleetModelBank>>,Option<Res<NativeFleetOriginals>>),
    mut camera:Single<(&mut Transform,&mut Camera),With<GlobalCamera>>,
    (keys,mouse,motion,settings,input_gate):(Res<ButtonInput<KeyCode>>,Res<ButtonInput<MouseButton>>,Res<AccumulatedMouseMotion>,
        Option<Res<control_settings::ControlSettings>>,Option<Res<NativeControlGate>>),pads:Query<&Gamepad>,
    mut cursor:Single<&mut CursorOptions,With<PrimaryWindow>>,window:Single<&Window,With<PrimaryWindow>>) {
    gate.work=None;
    if propagate_owner_fault(&mut play,&owner) {
        gate.control=None;
        fleet.suspend_unified_controls();
        camera.1.is_active=false;
        return;
    }
    let Some((frame,published,pad))=gate.control.take() else {return;};
    if !gate.can_work(&play) || !owner_current(&play,&owner,frame)||play.bridge.local_split_selected()
        ||settings.as_ref().is_some_and(|s|s.blocked())||input_gate.as_ref().is_some_and(|g|g.blocked())
        || play.object_scene_frame!=Some(published) || pilot.frame!=published
        || !stream.observers_ready() || view.center.is_none() || !window.focused {
        fleet.suspend_unified_controls();return;
    }
    let selected=play.normal_tree_tag.is_some()||fleet.hd_wood_world().is_some();
    let wood=if selected{(||hd_read(&play,&owner,&fleet,gate.hd_model_tag,published,stream.stats().ticks,Some(pilot.dir),None,&view,
        hd_rows.0.as_deref(),hd_rows.1.as_deref()?,hd_rows.2.as_deref()?,hd_rows.3.as_deref()?,hd_rows.4.as_deref()?))()}else{None};
    if selected&&wood.is_none(){fleet.suspend_unified_controls();play.status="HD-Flotte: bisheriger Szenen-/Originalmodellzeuge fehlt".into();return;}
    let accepted_hd_view=wood.as_ref().map(|r|r.view);
    let paid=match PaidObstacles::new(paid_rows.0.as_deref(),paid_rows.1.as_deref()).with_current_peer(&play){
        Ok(read)=>read,Err(e)=>{fleet.suspend_unified_controls();play.status=format!("V17-Flotte: {e}");return;}
    };
    let mut authority=Authority {play:&mut play,owner:&mut owner,frame,view:&view,paid,
        hd_expected:selected,wood,wet:None,replaced_foot:false,purchase_admission:None};
    if !authority.valid() {fleet.suspend_unified_controls();return;}
    let empty_keys=ButtonInput::<KeyCode>::default();let empty_mouse=ButtonInput::<MouseButton>::default();
    let keyboard=settings.as_ref().is_none_or(|s|s.allows_keyboard());
    let accepted_pad=pad.filter(|_|settings.as_ref().is_none_or(|s|s.allows_pad())).and_then(|id|pads.get(id).ok());
    let was_seated=crate::native_station::qa::enabled()&&fleet.seated();
    let consumed=fleet.control_authority(&mut authority,&mut pilot,&view,&mut stream,&mut camera.0,
        if keyboard{&keys}else{&empty_keys},if keyboard{&mouse}else{&empty_mouse},if keyboard{motion.delta}else{Vec2::ZERO},
        accepted_pad,&mut cursor,frame.simulated_dt_s,window.focused,settings.as_deref());
    // One actual selected-menu quote from the same before-stream bound read.
    // Do not repeatedly query a stale PostUpdate prefix in the old HUD paint.
    if let Some(read)=authority.wood.as_ref().filter(|r|fleet.garage_open()&&pilot.frame==r.view.frame&&pilot.dir.distance_squared(r.view.observer)<=1e-20){
        if let (Some(source),Some(model_tag))=(authority.play.bridge.source_sequence(),gate.hd_model_tag){
            let quote=fleet.availability_with_wood(&view,&pilot,authority.economy(),authority.frost(),authority.paid_obstacles(),
                read.mode(),true,authority.snow_ready(),authority.foot_grounded());
            gate.quote=Some(HdGarageQuote{world:read.world,source,frame:frame.frame,view:read.view,pose:fleet.wood_pose_key(),model_tag,read:quote});
        }
    }
    let replaced=authority.replaced_foot;
    drop(authority);
    if propagate_owner_fault(&mut play,&owner) {
        fleet.suspend_unified_controls();
        camera.1.is_active=false;
        return;
    }
    if replaced && !fleet.seated() {
        if was_seated&&play.bridge.role()==SessionRole::Solo{
            crate::native_station::qa::exit_pending(owner.world_identity().profile);
        }
        if let Err(e)=foot_camera(&play,&mut pilot,&mut stream,&view,&mut camera.0) {
            play.fatal_visual=true;play.status=e;
        }
    }
    if fleet.seated() {camera.1.is_active=!play.fatal_visual;}
    if consumed && fleet.seated() && !play.fatal_visual && play.bridge.fault().is_none() {
        gate.work=Some((frame,published,pilot.frame,accepted_hd_view));
    }
}

fn dispatch_work(world:&World,play:&mut NativeSessionPlay,owner:&mut ExtendedSessionOwner,
    fleet:&mut Fleet,frame:ConfirmedWorldFrame,published:LocalFrame,local:LocalFrame,expected_hd:Option<DecorBridgeView>,
    contacts:&mut SystemState<(SceneContactQuery,Query<(Entity,&'static VegetationFrostAttachment)>)>,
    wet:Option<&mut MeltWetness>) -> Option<Transform> {
    let view=world.resource::<WorldView>();
    if propagate_owner_fault(play,owner) || !owner_current(play,owner,frame) || play.object_scene_frame!=Some(published) || !fleet.seated() {
        fleet.stop_work();return None;
    }
    let (scene,caps)=match contacts.get(world) {
        Ok(v)=>v,Err(e)=>{fleet.stop_work();play.status=format!("Flottenkontakt: {e:?}");return None;}
    };
    let paid=match PaidObstacles::new(world.get_resource::<IndustryPresentation>(),world.get_resource::<RobotPresentation>()).with_current_peer(play){
        Ok(read)=>read,Err(e)=>{fleet.stop_work();play.status=format!("V17-Flotte: {e}");return None;}
    };
    let selected=play.normal_tree_tag.is_some()||fleet.hd_wood_world().is_some();
    let wood=if selected{(||{
        let exact=expected_hd?;let stream=world.get_resource::<GlobalStreamRender>()?;
        hd_read(play,owner,fleet,world.get_resource::<NativeFleetFrame>()?.hd_model_tag,published,stream.stats().ticks,None,Some(exact),view,
            world.get_resource::<GlobalDecorBridge>(),world.get_resource::<VerifiedOwnerTreeBank>()?,world.get_resource::<NativeOwnerTreeCollision>()?,
            world.get_resource::<VerifiedHdFleetModelBank>()?,world.get_resource::<NativeFleetOriginals>()?)})()}else{None};
    if selected&&wood.is_none(){fleet.stop_work();play.status="HD-Flotte: bestaetigter Szenenzeuge fuer Arbeit fehlt".into();return None;}
    let mut authority=Authority {play,owner,frame,view,paid,hd_expected:selected,wood,wet,replaced_foot:false,purchase_admission:None};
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
    let Some((frame,published,local,expected_hd))=world.resource_mut::<NativeFleetFrame>().work.take() else {return;};
    world.resource_scope(|world, mut fleet:Mut<Fleet>| {
        world.resource_scope(|world, mut play:Mut<NativeSessionPlay>| {
            world.resource_scope(|world, mut owner:Mut<ExtendedSessionOwner>| {
                let manual=if world.contains_resource::<MeltWetness>() {
                    world.resource_scope(|world,mut wet:Mut<MeltWetness>| {
                        dispatch_work(world,&mut play,&mut owner,&mut fleet,frame,published,local,expected_hd,contacts,Some(&mut *wet))
                    })
                } else {
                    dispatch_work(world,&mut play,&mut owner,&mut fleet,frame,published,local,expected_hd,contacts,None)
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
    if play.bridge.hd_network_quarantined(){return Ok(false);}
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
