//! Optional native vehicle seat inside the spherical game. The foot controller,
//! streamer, economy and frost surface live for the whole session.
use super::*;
use crate::fleet_profiles::{FleetProfiles,VehicleProfile,FleetResearchFactors};
use crate::control_settings::{ControlAction as A,ControlSettings};
mod art;
mod audio;
mod authority;
pub(crate) use authority::{FleetAuthority, FleetPaidRead, FleetWoodMode,FleetWoodRead,GroundDisc, GarageSpend, GarageSpendKind};
use authority::PlayRead;
use std::path::Path;
mod drive;
mod aircraft;
mod houses;
mod hud;
mod joints;
mod probe;
mod ready;
mod save;
mod service;
pub(crate) use service::{AuthoredGarageAvailability,FieldService,FleetAvailability,FleetTierRead,TierAvailability,
    FleetBodyRead,FleetStorageDemand,FIELD_SERVICE_READY_RADIUS_M};
mod snow;
mod target;
#[cfg(test)]
mod tests;
mod work;
pub(super) use art::Rig;
/// Exact local original art read for reversible cosmetic materials only.
pub(super) fn actual_wear_rig(world:&World)->Option<(Entity,usize,u8)>{art::actual_wear_rig(world)}
pub(crate) fn owns_fleet_range(world:&World,e:Entity,r:&bevy::camera::visibility::VisibilityRange)->bool{
    art::lod::fade::owns_range(world,e,r)
}
pub(super) fn present_selected_hd_fade(world:&mut World){
    art::lod::fade::synchronize(world);
    crate::native_fleet::synchronize_remote_fade(world);
}
#[derive(SystemSet,Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub(super) enum FleetArtSet {Joints,DriverView}

/// The authenticated Guest's immutable selected catalogue and one visible
/// presentation row. No Fleet, Garage, control, physics or melt authority is
/// created here. Binding is cleared on every native session teardown.
#[derive(Resource,Default)]
pub(super) struct RemoteFleetArtRead {
    binding:Option<(replica::WorldIdentity,FleetProfiles)>,
    hd_model_terms:Option<(u64,Vec<u8>)>,
    frame:Option<RemoteFleetArtFrame>,
}
#[derive(Clone,Copy)]
pub(super) struct RemoteFleetArtFrame {
    pub world:replica::WorldIdentity,
    pub session:u64,
    pub confirmed_frame:u64,
    pub rig:crate::transport::FleetRigPose,
    pub root:Entity,
    /// Optional detached *draw only*. Pose computation is shared; no consumer
    /// other than mechanical joint animation may use this entity as a root.
    pub retiring_visual:Option<Entity>,
    pub pose:Transform,
    pub driven:bool,
    // Points are the current, locally certified read of actual Host wire
    // contacts/aim. Never infer paid spread, hit normal or an unknown aim.
    pub front:Option<Vec3>,
    pub auxiliary:Option<Vec3>,
    pub aim:Option<Vec3>,
}
impl RemoteFleetArtRead {
    pub(super) fn bind(&mut self,world:replica::WorldIdentity,profiles:FleetProfiles)->Result<(),String>{
        profiles.validate()?;
        if self.binding.is_some()||world.epoch==0||world.profile==0||!profiles.is_unified_field()||profiles.face_resolution!=active_world_face_resolution(){
            return Err("remote art requires a fresh exact selected fine fleet catalogue".into());
        }
        self.binding=Some((world,profiles));self.frame=None;Ok(())
    }
    pub(super) fn bind_hd(&mut self,world:replica::WorldIdentity,profiles:FleetProfiles,tag:u64,terms:&[u8])->Result<(),String>{
        if tag==0||terms.is_empty(){return Err("actual remote original HD Fleet terms missing".into());}
        self.bind(world,profiles)?;self.hd_model_terms=Some((tag,terms.to_vec()));Ok(())
    }
    pub(super) fn matches_hd_bank(&self,world:replica::WorldIdentity,tag:Option<u64>,terms:Option<&[u8]>)->bool{
        self.profiles_for(world).is_some()&&self.hd_model_terms.as_ref().is_some_and(|(t,b)|tag==Some(*t)&&terms==Some(b.as_slice()))
    }
    pub(super) fn clear(&mut self){self.binding=None;self.hd_model_terms=None;self.frame=None;}
    pub(super) fn hide(&mut self){self.frame=None;}
    pub(super) fn profiles_for(&self,world:replica::WorldIdentity)->Option<&FleetProfiles>{
        self.binding.as_ref().and_then(|(id,p)|(*id==world).then_some(p))
    }
    pub(super) fn show(&mut self,row:RemoteFleetArtFrame){
        self.frame=self.profiles_for(row.world).map(|_|row);
    }
    pub(super) fn current_visual_roots(&self)->Option<(replica::WorldIdentity,u64,u64,crate::transport::FleetTier,Entity,Option<Entity>)>{
        let (_,row)=self.read()?;
        Some((row.world,row.session,row.rig.generation,row.rig.tier,row.root,row.retiring_visual))
    }
    fn read(&self)->Option<(&FleetProfiles,&RemoteFleetArtFrame)>{
        let row=self.frame.as_ref()?;Some((self.profiles_for(row.world)?,row))
    }
}
/// Use the same physical surface as the local vehicle renderer; callers have
/// already certified the actual current Guest frost/source and direction.
pub(super) fn remote_ground(world:&WorldView,frost:&FrostSurface,dir:DVec3)->Option<DVec3>{
    if !dir.is_normalized()||world.terrain.sample(dir).is_none()||frost.frost_at(dir).is_none(){return None;}
    Some(drive::surface(world,frost,dir))
}
pub(super) use snow::{mask, remember};
use work::*;
pub(crate) use work::Garage;

#[derive(Resource)]
pub(super) struct Fleet {
    profiles: FleetProfiles,
    ready: bool,
    restore_pending: bool,
    unified_garage_restored: bool,
    unified: bool,
    // Set only on a pristine unified Fleet admitted by the actual selected
    // normal HD owner. Never persisted as a separate world or inferred from
    // user settings. Old Fleet remains None; missing HD reads fail closed.
    hd_wood_world:Option<replica::WorldIdentity>,
    field_pad: Option<service::FieldPad>,
    station_v2_access:Option<service::SelectedStationAccess>,
    garage:Garage,
    research_machine:FleetResearchFactors,
    work:Work,
    home: DVec3,
    home_heading: DVec3,
    dir: DVec3,
    heading: DVec3,
    index: Option<usize>,
    driven: bool,
    speed: f64,
    steer: f64,
    spin: f64,
    altitude: f64,
    road:Option<drive::RoadMotion>,
    aircraft:Option<aircraft::Motion>,
    menu: bool,
    choice: usize,
    recall: f64,
    orbit: f64,
    tilt: f64,
    charging: bool,
    cockpit: bool,
    msg: String,
    gamepad: bool,
    travel: f64,
    demo: Option<PathBuf>,
    demo_time: f64,
    demo_shot: usize,
    saved_at: f64,
    dirty: bool,
    elapsed: f64,
    measured: f64,
    rate: f64,
}
impl Fleet {
    pub fn new(profiles: FleetProfiles, home: DVec3, heading: DVec3, sandbox: bool) -> Self {
        Self {
            ready: false,
            restore_pending: false,
            unified_garage_restored: false,
            unified: false,
            hd_wood_world:None,
            field_pad: None,
            station_v2_access:None,
            garage:Garage::new(&profiles,sandbox),
            research_machine:FleetResearchFactors::default(),
            profiles,
            work: Work::default(),
            demo: if sandbox {
                std::env::var_os("FOREST_FLEET_PROOF").map(PathBuf::from)
            } else {
                None
            },
            demo_time: 0.,
            demo_shot: 0,
            home,
            home_heading: heading,
            dir: home,
            heading,
            index: sandbox.then_some(0),
            driven: sandbox,
            speed: 0.,
            steer: 0.,
            spin: 0.,
            altitude: 0.,
            road:None,
            aircraft:None,
            menu: false,
            choice: 0,
            recall: 0.,
            orbit: 0.,
            tilt: 0.,
            charging: false,
            cockpit: false,
            msg: String::new(),
            gamepad: false,
            travel: 0.,
            saved_at: 0.,
            dirty: false,
            elapsed: 0.,
            measured: 0.,
            rate: 0.,
        }
    }
    /// Opt-in combined sandbox. Leave the existing foot runtime, its camera
    /// and the unlocked garage intact. Park alongside the spawn within F range
    /// so the pilot does not start inside the chassis.
    pub fn showcase_on_foot(&mut self) {
        if self.index != Some(0) || !self.garage.owned[0] {
            return;
        }
        self.driven = false;
        self.menu = false;
        self.reset();
        self.dir = step_dir(
            self.home,
            self.home_heading.cross(self.home),
            self.profiles.entry_radius_m,
        );
        self.heading = tangent(self.home_heading, self.dir);
    }
    pub fn restore(&mut self, play: &mut GlobePlay) -> Result<(), String> {
        // The global entry creates WorldView after this compatibility call.
        // Defer reading until the seeded layout can validate every object ID.
        self.restore_pending = !play.economy.sandbox();
        Ok(())
    }
    pub fn restore_world(
        &mut self,
        play: &mut GlobePlay,
        layout: &ForestLayout,
        terrain: &ForestTerrain,
    ) -> Result<(), String> {
        save::restore(self, play, layout, terrain)?;
        self.restore_pending = false;
        Ok(())
    }
    pub fn install(app: &mut App) {
        if app.world().resource::<Fleet>().restore_pending {
            app.world_mut().resource_scope(|world,mut fleet:Mut<Fleet>|{
                world.resource_scope(|world,mut play:Mut<GlobePlay>|{
                    let view=world.resource::<WorldView>();
                    fleet.restore_world(&mut play,&view.layout,&view.terrain)
                         .expect("Fahrstand konnte nicht geladen werden – Original bleibt unverändert");
                });
            });
        }
        ready::install(app);
        houses::install(app);
        art::install(app);
        audio::install(app);
        app.add_plugins(bevy_lunex::prelude::UiLunexPlugins)
            .add_systems(Startup, (hud::setup, art::setup))
            .add_systems(
                Update,
                (
                    art::present,
                    joints::animate.in_set(FleetArtSet::Joints),
                    drive::driver_view.in_set(FleetArtSet::DriverView),
                    art::effects,
                    audio::sound,
                    hud::paint,
                    save::checkpoint,
                    probe::record,
                )
                    .chain()
                    .after(globe_hud),
            );
    }
    /// Unified mode deliberately skips legacy restore/checkpoint/proof and
    /// owns no second camera or Lunex instance. Call only once from the native
    /// owner after its typed receipt, garage and seat transport is connected.
    pub fn install_unified_presentation(app: &mut App) {
        ready::install(app);
        houses::install_own_vehicle(app);
        art::install(app);
        audio::install(app);
        // The native fieldbook owns the single Lunex plugin group.
        app.add_systems(Startup, (hud::setup, art::setup))
            .add_systems(Update, (art::lod::prepare, art::present, joints::animate.in_set(FleetArtSet::Joints),
                art::lod::publish, drive::driver_view.in_set(FleetArtSet::DriverView),
                art::effects, hud::paint).chain().after(sync_snow))
            // Native dispatch deliberately leaves the Guest camera inactive
            // until its current object and visibility proof in PostUpdate.
            // Keep the SAME one sound system after that actual publication;
            // registering it in both schedules would create two SeatMixes.
            .add_systems(PostUpdate,audio::sound.after(native_object_scene)
                .after(native_book::NativeBookVisibilityReady)
                .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate));
    }

    /// Install only from the actual explicit native graphics candidate.
    pub(super) fn install_selected_hd_fade(app:&mut App) {
        art::lod::fade::install(app);
        crate::native_fleet::install_remote_fade(app);
    }
    /// Drop only selected native art on the actual owner lifetime boundary.
    pub(super) fn clear_selected_hd_art(world: &mut World) { art::lod::clear(world); }

    pub fn reset_unified_ground(world: &mut World) {
        ready::reset(world);
    }

    pub fn new_unified(profiles: FleetProfiles, home: DVec3, heading: DVec3,
        sandbox: bool) -> Result<Self, String> {
        profiles.validate()?;
        if !profiles.is_unified_field() || !home.is_normalized()
            || !heading.is_normalized() || home.dot(heading).abs() > 1e-6 {
            return Err("unified fleet requires the fine session profile and valid home pose".into());
        }
        let mut fleet = Self::new(profiles, home, heading, sandbox);
        fleet.demo = None;
        fleet.unified = true;
        fleet.index = None;
        fleet.driven = false;
        Ok(fleet)
    }

    /// Only the actual verified curated V2 Originalstation can move Fleet's
    /// service origin away from the historical frozen Home road. The old
    /// spawn remains the owner identity and dormant catalogue anchor.
    pub(super) fn new_unified_station_v2(profiles:FleetProfiles,home:DVec3,heading:DVec3,
        terrain:&crate::terrain::ForestTerrain,layout:&crate::layout::ForestLayout,
        plan:&crate::preview_world_support::NormalHomebasePlan)->Result<Self,String>{
        let mut fleet=Self::new_unified(profiles,home,heading,false)?;
        let access=service::SelectedStationAccess::verified(terrain,layout,plan,home,heading)?;
        fleet.home=access.home;fleet.dir=access.home;
        fleet.home_heading=access.heading;fleet.heading=access.heading;
        fleet.station_v2_access=Some(access);
        Ok(fleet)
    }

    /// Bind exactly once during actual selected normal owner installation,
    /// before any rig/seat exists. Restored Garage ownership is still allowed:
    /// the detached prepared Fleet intentionally has no selected body.
    pub(crate) fn bind_hd_wood_world(&mut self,world:replica::WorldIdentity)->Result<(),String>{
        if !self.unified||world.epoch==0||world.profile==0||self.index.is_some()||self.driven||self.menu
            ||self.hd_wood_world.is_some_and(|old|old!=world){return Err("cannot bind HD wood to foreign or active Fleet".into());}
        self.hd_wood_world=Some(world);Ok(())
    }
    pub(crate) fn hd_wood_world(&self)->Option<replica::WorldIdentity>{self.hd_wood_world}
    pub(crate) fn resolve_wood_mode<'a>(&self,offered:FleetWoodMode<'a>)->FleetWoodMode<'a>{
        authority::resolve_wood_binding(self.hd_wood_world,offered)
    }
    /// Actual selected mechanical candidate key for the later same-camera
    /// stationary HD scene gate. No simulated body for an empty Garage.
    pub(crate) fn wood_pose_key(&self)->Option<(usize,DVec3,DVec3,f64)>{
        self.index.map(|tier|(tier,self.dir,self.heading,self.altitude))
    }
    /// Same existing mechanical + cosmetic original root pose consumed by
    /// art::present; allows the native current visible instance proof, not a
    /// second vehicle pose or controller. No model when no selected body.
    pub(crate) fn native_model_pose(&self,world:&WorldView,frame:LocalFrame,frost:&FrostSurface,now:f32)->Option<Transform>{
        let i=self.index?;
        if self.garage.owned.get(i).copied()!=Some(true)||!now.is_finite()||!self.dir.is_normalized()
            ||!self.heading.is_normalized()||!self.altitude.is_finite(){return None;}
        Some(self.pose(world,frame,frost,now))
    }
    /// Actual selected owned first-person driver view only, not the parked
    /// actor, chase camera or the separate manually aimed roof device view.
    pub(super) fn cabined_cockpit_selected(&self)->bool{
        self.unified&&self.driven&&self.cockpit&&!self.menu&&!self.manual_roof()
            &&self.index.is_some_and(|i|self.garage.owned.get(i).copied()==Some(true))
    }
    /// The actual original occupied third-person view, never first-person,
    /// the device's roof camera, a menu, or an unowned/parked chassis.
    pub(super) fn exterior_driver_body_selected(&self)->bool{
        self.unified&&self.driven&&!self.cockpit&&!self.menu&&!self.manual_roof()
            &&self.index.is_some_and(|i|self.garage.owned.get(i).copied()==Some(true))
    }
    /// Existing actual orbit/tilt camera equation, no second camera or pose.
    pub(super) fn cabin_camera_pose(&self,anchor:Transform)->Option<Transform>{
        self.cabined_cockpit_selected().then(||self.seat_view(anchor))
    }
    pub fn seated(&self) -> bool { self.driven }
    pub fn garage_open(&self) -> bool { self.menu }
    pub fn profiles(&self) -> &FleetProfiles { &self.profiles }
    pub fn selected_profile(&self)->Option<&VehicleProfile>{self.index.and_then(|i|self.profiles.tiers.get(i))}
    pub fn home_pose(&self) -> (DVec3,DVec3) { (self.home,self.home_heading) }
    /// A closed actual V2 station must not leak its relocated service pose
    /// into the separately installed dormant historical catalogue.
    pub(super) fn dormant_home_pose(&self)->(DVec3,DVec3){
        self.station_v2_access.as_ref().map_or_else(||self.home_pose(),|a|a.historical)
    }
    /// Inactive catalogue-only native shell, never a paid or restored owner.
    /// The Guest transition may remove only this exact empty state.
    pub(super) fn pristine_unified_catalog(&self)->bool{
        self.unified&&!self.restore_pending&&!self.unified_garage_restored&&self.hd_wood_world.is_none()
            &&self.field_pad.is_none()&&self.station_v2_access.is_none()&&self.index.is_none()&&!self.driven&&!self.menu&&!self.charging
            &&self.demo.is_none()&&!self.dirty&&self.research_machine==FleetResearchFactors::default()
            &&!self.garage.owned.iter().any(|&v|v)&&self.garage.battery.iter().all(|&v|v==0.)
            &&self.garage.paid==0.&&self.garage.charge_cost==0.
            &&self.dir==self.home&&self.heading==self.home_heading
            &&self.speed==0.&&self.altitude==0.&&self.recall==0.
            &&!self.work.active&&self.work.contacts.is_empty()&&self.work.pending.is_empty()
    }
    /// Both local and authenticated read-only guest chassis use exactly the
    /// original fleet-art registry path. No new rig catalogue.
    pub(super) fn wire_model_path(tier:crate::transport::FleetTier,lod:u8)->Option<String>{
        (lod<=2).then(||art::model_path(tier.index(),lod))
    }
    /// Actual single Host fleet physical/presentation state. This is only
    /// called by the native confirmed owner after its existing dispatch.
    /// The same chassis pose math as local Fleet art, at fixed cosmetic
    /// phase (no wall-time UFO bob advancing a confirmed mechanical frame).
    pub(super) fn host_wire_rig(&self,world:&WorldView,frame:LocalFrame,frost:&FrostSurface,generation:u64)
        ->Result<Option<crate::transport::FleetRigPose>,String>{
        use crate::transport::{FleetRigPose,FleetTier,FleetVisualHit,FleetVisualMode,FleetVisualWork};
        let Some(i)=self.index else {
            if self.driven{return Err("actual Host driver has no fleet tier".into());}
            return Ok(None);
        };
        let p=self.profiles.tiers.get(i).ok_or("invalid actual Host fleet tier")?;
        if !self.unified||generation==0||!self.garage.owned[i]||self.research_machine!=FleetResearchFactors::default(){
            // V6 frozen caps are the current base profile. Engineering
            // remains Solo-only until actual rank/limit replication exists.
            return Err("unowned/foreign/researched Host fleet wire state".into());
        }
        let tier=FleetTier::from_profile_id(&p.id).ok_or("unknown actual fleet wire tier")?;
        let (origin,forward,up)=if self.hd_wood_world.is_some()||self.arcade_aircraft(i){
            // V17 original chassis uses the exact same mechanical body as its
            // local paid hull and peer-foot collision, not cosmetic UFO lift
            // or f32 roundtrip of a rebased displayed transform.
            let body=self.body_at(world,frost,i,self.dir,self.heading,self.altitude);
            (body.origin,body.forward,body.up)
        }else{
            // Existing V6 path retains its previous exact representation.
            let mut pose=self.pose(world,frame,frost,0.);
            if i==PLANE&&self.altitude>self.profiles.clearance_m{pose.rotate_local_z(self.steer as f32*0.18);}
            let to_body_vec=|v:Vec3|(frame.local_to_body(v.as_dvec3())-frame.origin_body()).try_normalize();
            (frame.local_to_body(pose.translation.as_dvec3()),
             to_body_vec(pose.rotation*(-Vec3::Z)).ok_or("invalid actual chassis forward")?,
             to_body_vec(pose.rotation*Vec3::Y).ok_or("invalid actual chassis up")?)
        };
        if !origin.is_finite()||!forward.is_normalized()||!up.is_normalized(){return Err("invalid actual chassis origin/basis".into());}
        let work=if p.can_heat(){
            if !self.driven&&self.work.active{return Err("parked Host vehicle has active device".into());}
            let mode=match self.work.mode{Mode::Off=>FleetVisualMode::Off,Mode::Auto=>FleetVisualMode::Auto,Mode::Manual=>FleetVisualMode::Manual};
            // At most the strongest actual accepted contact in each physical
            // heater lane. No guessed target, fabricated paint or paid area
            // on this representation. Object requires its real body+normal.
            let hit=|front:bool|self.work.contacts.iter().filter(|h|h.front==front&&h.area>0.
                &&(h.body.is_none()||h.normal.is_some()))
                .max_by(|a,b|a.area.total_cmp(&b.area)).map(|h|match (h.body,h.normal){
                    (Some(body),Some(normal))=>FleetVisualHit::Object{body:body.to_array(),normal:normal.to_array()},
                    _=>FleetVisualHit::Ground{direction:h.dir.to_array()},
                });
            FleetVisualWork{mode,active:self.work.active,aim_body:self.work.aim_body.map(|q|q.to_array()),
                front:if self.work.active{hit(true)}else{None},auxiliary:if self.work.active{hit(false)}else{None}}
        }else{FleetVisualWork::default()};
        Ok(Some(FleetRigPose{generation,tier,origin_body:origin.to_array(),forward:forward.to_array(),up:up.to_array(),
            altitude_m:self.altitude,speed_m_s:self.speed,steer:self.steer,battery_kwh:self.garage.battery[i],work}))
    }
    pub(super) fn arcade_aircraft(&self,i:usize)->bool{self.unified&&i==PLANE&&self.profiles.cessna_flight().is_some()}
    pub(super) fn airborne_aircraft(&self)->bool{self.index==Some(PLANE)&&self.arcade_aircraft(PLANE)&&self.aircraft.is_some_and(|s|!s.grounded)}
    /// A modal/loading/focus barrier freezes an actual accepted aircraft pose
    /// and preserves its airspeed; it does not invent a stationary flying
    /// body or simulate motion without the existing authoritative frame.
    pub(super) fn stop_for_barrier(&mut self){
        // A paused road jump follows the same rule as actual airborne
        // Cessna physics: keep the last accepted inertial speed and pose.
        if !self.airborne_aircraft()&&!self.road.is_some_and(|s|s.contact==0){
            self.speed=0.;
            if let Some(plane)=self.aircraft.as_mut(){plane.throttle=0.;}
        }
    }
    /// A modal/focus/session barrier cancels only local input/work; preserve
    /// the actual parked/occupied seat and already confirmed Garage ledger.
    pub fn suspend_unified_controls(&mut self) {
        self.menu = false;
        self.charging = false;
        self.stop_for_barrier();
        self.steer = 0.;
        self.recall = 0.;
        self.work.stop();
    }
    /// The one ordinary Fleet controller's input edge, checked before the
    /// native owner chooses between foot control and its external seat frame.
    pub fn requests_unified_input(&self, keys:&ButtonInput<KeyCode>, mouse:&ButtonInput<MouseButton>, pad:Option<&Gamepad>,settings:Option<&ControlSettings>) -> bool {
        if let Some(s)=settings{
            if s.blocked(){return self.driven||self.menu;}
            let edge=|a|s.just_pressed(a,keys,mouse)||pad.is_some_and(|p|s.pad_just_pressed(a,p));
            return self.driven||self.menu||s.pressed(A::FleetRecall,keys,mouse)||pad.is_some_and(|p|s.pad_pressed(A::FleetRecall,p))
                ||[A::FleetGarage,A::FleetBoard,A::FleetSlot1,A::FleetSlot2,A::FleetSlot3,A::FleetSlot4,A::FleetSlot5].into_iter().any(edge);
        }
        use GamepadButton as B;
        self.driven || self.menu || keys.pressed(KeyCode::KeyR)
            || [KeyCode::KeyG,KeyCode::KeyF,KeyCode::Digit1,KeyCode::Digit2,KeyCode::Digit3,
                KeyCode::Digit4,KeyCode::Digit5].into_iter().any(|k| keys.just_pressed(k))
            || pad.is_some_and(|p| p.just_pressed(B::Start) || p.just_pressed(B::West) || p.pressed(B::Select))
    }

    /// Capture only the current normal garage's already booked subtotal; no
    /// detached FrostSurface or legacy career slot is created here.
    pub fn garage_ledger(&self) -> Result<crate::fleet_profiles::ValidatedGarageLedger, String> {
        self.garage.validated_researched_ledger(&self.profiles,self.research_machine)
    }
    pub(crate) fn research_machine_factors(&self)->FleetResearchFactors{self.research_machine}
    pub(crate) fn validate_research_machine(&self,factors:FleetResearchFactors)->Result<(),String>{
        if !self.unified && factors!=FleetResearchFactors::default(){
            return Err("Engineering requires actual unified normal fleet".into());
        }
        self.garage.validated_researched_ledger(&self.profiles,factors).map(|_|())
    }
    /// No battery/charge/cost changes: new researched capacity starts empty
    /// and all delivered energy still follows the actual checkout path.
    pub(crate) fn install_research_machine(&mut self,factors:FleetResearchFactors)->Result<(),String>{
        self.validate_research_machine(factors)?;
        self.research_machine=factors;
        Ok(())
    }
    /// A matched combined-session checkpoint has already restored its wallet.
    /// Restore the garage only on a fresh fleet; never replay buys or charges.
    pub fn restore_unified_garage(&mut self, ledger: &crate::fleet_profiles::ValidatedGarageLedger)
        -> Result<(), String> {
        if self.index.is_some() || self.driven || self.unified_garage_restored
            || self.garage.owned.iter().any(|&v| v)
            || self.garage.battery.iter().any(|&v| v != 0.)
            || self.garage.paid != 0. || self.garage.charge_cost != 0.
            || !self.profiles.is_unified_field()
            || !ledger.matches_researched_profile(&self.profiles,self.research_machine) {
            return Err("unified garage restore needs a fresh matching fine fleet".into());
        }
        self.garage = Garage { owned: *ledger.owned(), battery: *ledger.battery_kwh(),
            paid: ledger.purchase_spent(), charge_cost: ledger.charge_spent() };
        self.unified_garage_restored = true;
        self.dirty = false;
        Ok(())
    }
    pub fn stop_work(&mut self) {
        self.stop_for_barrier();
        self.work.stop();
    }
    /// Recompute the same manual view after the accepted ray pass; do not
    /// invent a second camera or restore a stale foot transform.
    pub fn manual_view(&self, world: &WorldView, frame: LocalFrame, frost: &FrostSurface)
        -> Option<Transform> {
        self.manual_roof().then(|| self.gun_view(world, frame, frost))
    }

    /// The caller must borrow the actual unified owner and freshly propagated
    /// geometry exclusively, with foot heat suppressed. Consumes the single
    /// existing fleet pulse queue, not an additional scheduler.
    pub(super) fn dispatch_work(
        &mut self, authority: &mut dyn FleetAuthority, world: &World,
        scene: &SceneContactQuery<'_, '_>, published: LocalFrame,
        frame: LocalFrame,
        caps: &Query<(Entity, &'static crate::global_object_frost::VegetationFrostAttachment)>,
    ) -> Result<(), String> {
        houses::dispatch_authority(self, authority, world, scene, published, frame, caps)
    }

    fn near(&self, pos: DVec3) -> bool {
        arc(self.home, pos) <= self.profiles.service_radius_m
    }
    fn station(&self, pos: DVec3, play: &dyn FleetAuthority) -> bool {
        play.economy().sandbox() || self.near(pos)
    }
    fn seat_switch_blocked(&self)->bool{
        self.unified&&self.driven&&(
            self.airborne_aircraft()||self.road.is_some_and(|s|s.contact==0)
            ||!self.altitude.is_finite()||self.altitude>0.01
            ||!self.speed.is_finite()||self.speed.abs()>0.05)
    }
    /// Re-enter the actual already checked parked suspension transform.
    /// The caller proved its present hull, not a freshly rebuilt ride pose.
    fn reset_for_reboard(&mut self){
        let parked_road=self.road;
        self.reset();
        self.road=parked_road;
    }
    fn board(
        &mut self,
        i: usize,
        pilot: &Pilot,
        play: &mut dyn FleetAuthority,
        world: &WorldView,
    ) -> Result<(), String> {
        if self.profiles.tiers.get(i).is_none(){return Err("Fahrzeug unbekannt".into());}
        // Actual admission guard, not just the menu's visibility. A garage
        // action must never discard airborne inertia, altitude or contact.
        if self.seat_switch_blocked(){return Err("Erst landen und anhalten".into());}
        if self.unified&&self.driven&&self.index==Some(i)&&self.garage.owned[i]{
            self.menu=false;self.choice=i;
            return Ok(());
        }
        let pad=if self.unified {
            if !self.driven&&!play.foot_grounded(){return Err(FieldService::Airborne.label().into());}
            Some(self.board_pad(world,play.frost(),play.paid_obstacles(),self.resolve_wood_mode(play.wood_mode()),pilot.dir,i).map_err(|why|why.label().to_owned())?)
        } else {
            if !self.station(pilot.dir, play) {return Err("Zum Fahrzeugwechsel an die Basis - R halten".into());}
            None
        };
        // A genuine local order is admitted only after the station and tier
        // identity checks, and closed even when its prerequisites/balance
        // reject it. Existing owned-seat boarding is not another purchase.
        let admitted = !self.garage.owned[i] && !play.economy().sandbox();
        if admitted { play.begin_vehicle_purchase(i)?; }
        let purchase = self.garage.buy_via(&self.profiles, play, i);
        let finished = if admitted { play.finish_vehicle_purchase() } else { Ok(()) };
        if let Err(e) = finished { play.notice_fault(&e); return Err(e); }
        purchase?;
        if self.index != Some(i) {
            self.travel = 0.;
        }
        if self.index != Some(i) || !self.driven {
            if let Some(pad)=pad {
                self.dir=pad.direction;self.heading=pad.heading;self.altitude=0.;
                self.field_pad=Some(pad);
            } else {
                self.dir = pilot.dir;
                self.heading = pilot.heading;
                // A sandbox swap from a plane above a forest must never put
                // the next chassis inside a tree. Fall back to the home pad.
                let p = &self.profiles.tiers[i];
                let blocked = p.climb_m_s == 0.
                    && [0., -p.front_z_m, -p.wheel_base_m / 2.]
                        .into_iter()
                        .any(|z| {
                            !drive::allowed(
                                world,
                                step_dir(self.dir, self.heading, z),
                                0.,
                                i,
                                p,
                                &self.profiles,
                                true, // historical standalone swap only
                            )
                        });
                if self.near(pilot.dir) || blocked {
                    self.dir = self.home;
                    self.heading = self.home_heading
                }
                self.altitude = if i == UFO || i == PLANE && play.economy().sandbox() {
                    self.profiles.tiers[i].work_altitude_m
                } else {
                    0.
                };
            }
        }
        self.menu = false;
        self.choice = i;
        self.driven = true;
        self.index = Some(i);
        self.reset();
        self.dirty = true;
        Ok(())
    }
    fn reset(&mut self) {
        self.road=None;
        self.aircraft=None;
        self.speed = 0.;
        self.steer = 0.;
        self.work = Work::default();
        self.charging = false;
        self.cockpit = false;
        self.orbit = 0.;
        self.tilt = 0.;
        self.recall = 0.;
        self.msg.clear();
        self.rate = 0.;
        self.measured = 0.;
        self.elapsed = 0.;
    }
    fn dismount(&mut self, world: &WorldView, play: &mut dyn FleetAuthority) -> Result<(), String> {
        let i=self.index.filter(|&i|self.garage.owned.get(i).copied()==Some(true)).ok_or("Kein bestaetigtes Fahrzeug im Sitz")?;
        if self.airborne_aircraft()||self.road.is_some_and(|s|s.contact==0)||self.altitude > (if self.unified {0.01} else {self.profiles.clearance_m}) {
            return Err("Erst mit Strg landen • R zur Basis".into());
        }
        if self.speed.abs() > (if self.arcade_aircraft(i){0.05}else{movement_settings().walk_speed_m_s}) {
            return Err("Erst abbremsen".into());
        }
        let wood=self.resolve_wood_mode(play.wood_mode());
        if !wood.is_available(){return Err(FieldService::Loading.label().into());}
        // Selected HD exits must also be outside the actual parked chassis,
        // not only outside a tree. The historical exit behaviour is unchanged.
        let own=if wood.is_legacy(){None}else{self.paid_body_read(world,play.frost())?};
        let mut unknown=false;
        let right = self.heading.cross(self.dir);
        for (side_index,side) in [-right, right, -self.heading, self.heading].into_iter().enumerate() {
            let at = step_dir(self.dir, side, self.exit_extent(i,side_index));
            let Some(foot)=world.support.walkable_ground(&world.terrain,at)else{continue;};
            let height=movement_settings().stand_body_m;
            if wood.is_legacy()&&(world.woody.iter().any(|q|arc(*q,at)<0.55)
                ||self.unified&&play.paid_obstacles().is_some_and(|p|p.blocks_foot(foot,height))){continue;}
            let runtime = GlobalGameplayRuntime::new(
                &world.terrain,
                &world.support,
                at,
                tangent(self.dir, at),
                -0.07,
                movement_settings(),
                SNOW_M,
            )?;
            if !wood.is_legacy(){
                let foot=runtime.movement().foot_body();let height=runtime.settings().stand_body_m;
                if play.paid_obstacles().is_some_and(|p|p.blocks_foot(foot,height))
                    ||own.is_some_and(|body|body.blocks_hd_foot_sweep(foot,foot,height,0.30,0.002)){continue;}
                match service::wood_service(wood.foot_at(foot,height)){
                    Ok(())=>{},Err(FieldService::Loading)=>{unknown=true;continue;},Err(_)=>continue,
                }
            }
            play.replace_foot_runtime(runtime)?;
            self.driven = false;
            // Keep the accepted parked chassis/tyre geometry, rather than
            // swapping it back to the old rigid four-point pose on exit.
            let parked_road=self.road;
            self.reset();self.road=parked_road;
            self.choice = i;
            self.dirty = true;
            return Ok(());
        }
        if unknown{return Err(FieldService::Loading.label().into());}
        Err("Ausgang versperrt • R für Rückholung halten".into())
    }

    /// Return true while the seat owns the input. Foot tools cannot heat in
    /// that frame, including a garage change or station recall.
    #[allow(clippy::too_many_arguments)]
    pub fn control(
        &mut self, play: &mut GlobePlay, pilot: &mut Pilot, world: &WorldView,
        stream: &mut GlobalStreamRender, camera: &mut Transform,
        keys: &ButtonInput<KeyCode>, mouse: &ButtonInput<MouseButton>, motion: Vec2,
        pad: Option<&Gamepad>, cursor: &mut CursorOptions, dt: f64, focused: bool,
    ) -> bool {
        self.control_authority(play, pilot, world, stream, camera, keys, mouse, motion,
            pad, cursor, dt, focused,None)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn control_authority(
        &mut self,
        play: &mut dyn FleetAuthority,
        pilot: &mut Pilot,
        world: &WorldView,
        stream: &mut GlobalStreamRender,
        camera: &mut Transform,
        keys: &ButtonInput<KeyCode>,
        mouse: &ButtonInput<MouseButton>,
        motion: Vec2,
        pad: Option<&Gamepad>,
        cursor: &mut CursorOptions,
        dt: f64,
        focused: bool,
        settings:Option<&ControlSettings>,
    ) -> bool {
        use GamepadButton as B;
        use KeyCode::*;
        if play.frost().face_resolution() != self.profiles.face_resolution
            || play.frost().radius_m().to_bits() != world.terrain.radius_m().to_bits() {
            self.stop_work();
            self.msg = "Fahrzeugprofil passt nicht zur aktiven Schneedecke".into();
            return self.driven || self.menu;
        }
        if !self.resolve_wood_mode(play.wood_mode()).is_available(){
            let consumed=self.requests_unified_input(keys,mouse,pad,settings);
            self.stop_for_barrier();self.steer=0.;self.charging=false;self.recall=0.;self.work.stop();
            self.msg="HD-Baumkontakt wird geladen".into();
            return consumed;
        }
        let dt = dt.min(movement_settings().max_dt_s);
        let key_edge=|a,k|settings.map_or_else(||keys.just_pressed(k),|s|s.just_pressed(a,keys,mouse));
        let held=|a,k|settings.map_or_else(||keys.pressed(k),|s|s.pressed(a,keys,mouse));
        let pad_edge=|a,b|pad.is_some_and(|p|settings.map_or_else(||p.just_pressed(b),|s|s.pad_just_pressed(a,p)));
        let hit=|a,k,b|key_edge(a,k)||pad_edge(a,b);
        let button=|a,b|pad.is_some_and(|p|settings.map_or_else(||p.pressed(b),|s|s.pad_pressed(a,p)));
        let (l,mut r)=pad.map(|p|settings.map_or_else(||(p.left_stick(),p.right_stick()),|s|s.sticks(p))).unwrap_or_default();
        let invert=settings.is_some_and(|s|s.invert_y());
        if let Some(s)=settings{r*=s.pad_look_sensitivity();if invert{r.y=-r.y;}}
        let manual_edge=settings.map_or_else(||mouse.just_pressed(MouseButton::Left),|s|s.just_pressed(A::FleetHeat,keys,mouse));
        let manual_held=settings.map_or_else(||mouse.pressed(MouseButton::Left),|s|s.pressed(A::FleetHeat,keys,mouse));
        if self.demo.is_some() {
            pilot.captured = true;
            if self.ready && stream.observers_ready() && world.center.is_some() && play.snow_ready() {
                if let Some(legacy) = play.legacy_demo() { self.probe_step(legacy, world, stream, dt); }
            }
            self.camera(world, pilot, stream, camera, play);
            return true;
        }
        if !focused||settings.is_some_and(|s|s.blocked()) {
            pilot.captured = false;
            cursor.visible = true;
            cursor.grab_mode = CursorGrabMode::None;
            self.menu = false;
            self.work.stop();
            self.stop_for_barrier();
            return self.driven;
        }
        if keys.get_just_pressed().next().is_some() || manual_edge {
            self.gamepad = false
        }
        let pad_input = l != Vec2::ZERO
            || r != Vec2::ZERO
            || pad.is_some_and(|p| p.get_just_pressed().next().is_some());
        if pad_input {
            self.gamepad = true
        }
        let digit=[(A::FleetSlot1,Digit1),(A::FleetSlot2,Digit2),(A::FleetSlot3,Digit3),(A::FleetSlot4,Digit4),(A::FleetSlot5,Digit5)]
            .into_iter().position(|(a,k)|key_edge(a,k)||settings.is_some_and(|s|pad.is_some_and(|p|s.pad_just_pressed(a,p))));
        if !play.shop_open()
            && (key_edge(A::FleetForward,KeyW)
                || self.driven
                    && self
                        .index
                        .is_some_and(|i| self.profiles.tiers[i].can_heat())
                    && key_edge(A::FleetHeatMode,KeyM)
                || pad_input
                || manual_edge
                || digit.is_some()
                || key_edge(A::FleetGarage,KeyG)
                || key_edge(A::FleetBoard,KeyF))
        {
            pilot.captured = true;
            cursor.visible = false;
            cursor.grab_mode = CursorGrabMode::Locked;
        }
        if hit(if self.menu{A::MenuBack}else{A::FleetBack},Escape,B::East) {
            if self.menu {
                self.menu = false;
                self.msg.clear()
            } else {
                pilot.captured = false;
                cursor.visible = true;
                cursor.grab_mode = CursorGrabMode::None
            }
            self.work.stop();
            self.stop_for_barrier();
            return self.driven;
        }
        if !self.ready {
            if self.driven {
                self.camera(world, pilot, stream, camera, play)
            }
            return true;
        }
        if play.shop_open() {
            return false;
        }
        let ready = world.center.is_some()
            && stream.observers_ready()
            && play.snow_ready()
            && !play.fatal_visual();
        let seat_switch_blocked=self.seat_switch_blocked();
        if hit(A::FleetGarage,KeyG,B::Start) {
            if seat_switch_blocked&&!self.menu{self.msg="Erst landen und anhalten".into();}
            else{
                self.menu = !self.menu;
                self.msg.clear();self.work.stop();self.stop_for_barrier();
                self.choice = self.index.unwrap_or(0);
            }
        }
        if let Some(i) = digit.filter(|_|!seat_switch_blocked) {
            self.choice = i;
            if play.economy().sandbox() && !self.menu {
                if let Err(e) = self.board(i, pilot, play, world) {
                    self.msg = e
                }
            } else {
                self.menu = true
            }
        }
        if self.menu {
            self.work.stop();
            self.stop_for_barrier();
            if hit(A::MenuUp,ArrowUp,B::DPadUp) {
                self.choice = (self.choice + 4) % 5;
                self.msg.clear()
            }
            if hit(A::MenuDown,ArrowDown,B::DPadDown) {
                self.choice = (self.choice + 1) % 5;
                self.msg.clear()
            }
            if hit(A::MenuActivate,Enter,B::South) {
                if let Err(e) = self.board(self.choice, pilot, play, world) {
                    self.msg = e
                }
            }
            if self.menu {
                return true;
            }
        } else if hit(A::FleetBoard,KeyF,B::West) {
            if self.driven {
                match self.dismount(world, play) {
                    Err(e) => self.msg = e,
                    // Consume this frame so held manual heat cannot cross
                    // the seat boundary and become a simultaneous foot tool.
                    Ok(()) => return true,
                }
            } else if self.hd_wood_world.is_some()&&play.foot_grounded()&&self.near_parked(world,pilot.dir){
                let Some(i)=self.index else{self.msg=FieldService::Unavailable.label().into();return true;};
                let wood=self.resolve_wood_mode(play.wood_mode());
                let proof=if !self.paid_clear(world,play.frost(),play.paid_obstacles(),i,self.dir,self.heading,self.altitude,0.03){Err(FieldService::Blocked)}
                    else{service::wood_service(self.wood_pose_status(world,play.frost(),wood,i,(self.dir,self.heading,self.altitude)))};
                match proof{
                    Ok(())=>{self.reset_for_reboard();self.driven=true;},
                    Err(why)=>{self.msg=why.label().into();return true;},
                }
            } else if self.hd_wood_world.is_none()&&self.index.is_some_and(|i|self.paid_clear(world,play.frost(),play.paid_obstacles(),i,self.dir,self.heading,self.altitude,0.03))
                && (!self.unified||play.foot_grounded())&&self.near_parked(world,pilot.dir) {
                self.reset_for_reboard();
                self.driven = true;
            } else {
                self.menu = true;
                return true;
            }
        }
        if pilot.captured && (held(A::FleetRecall,KeyR)||button(A::FleetRecall,B::Select)) {
            if self.unified&&self.index.is_some()&&!self.driven&&!play.foot_grounded(){
                // Recall of an owned parked vehicle also enters its driver
                // seat in this existing route. No bypass of real foot support.
                self.recall=0.;self.msg=FieldService::Airborne.label().into();
                return true;
            }
            self.work.stop();
            self.stop_for_barrier();
            self.recall += dt;
            if self.recall >= self.profiles.station_recall_s {
                let destination=if self.unified {
                    if let Some(i)=self.index {
                        match self.recall_pad(world,play.frost(),play.paid_obstacles(),self.resolve_wood_mode(play.wood_mode()),i) {
                            Ok(pad)=>(pad.direction,pad.heading),
                            Err(why)=>{self.recall=0.;self.msg=why.label().into();return true;}
                        }
                    } else {
                        // No-car HD recall still replaces the real foot body,
                        // so its actual current destination needs the same
                        // local published support and wood witness. Distant
                        // recall stays unavailable until a destination read.
                        let wood=self.resolve_wood_mode(play.wood_mode());
                        if !wood.is_legacy(){
                            let foot=world.support.walkable_ground(&world.terrain,self.home);
                            let proof=if world.center.is_none_or(|center|arc(center,self.home)+8.>service::FIELD_SERVICE_READY_RADIUS_M){Err(FieldService::Loading)}
                                else{foot.ok_or(FieldService::Blocked).and_then(|foot|{
                                    let height=movement_settings().stand_body_m;
                                    if play.paid_obstacles().is_some_and(|p|p.blocks_foot(foot,height)){Err(FieldService::Blocked)}
                                    else{service::wood_service(wood.foot_at(foot,height))}
                                })};
                            if let Err(why)=proof{
                                self.recall=0.;self.msg=why.label().into();return true;
                            }
                        }
                        (self.home,self.home_heading)
                    }
                } else {(self.home,self.home_heading)};
                self.dir = destination.0;
                self.heading = destination.1;
                self.altitude = 0.;
                self.reset();
                if self.index.is_some() {
                    self.driven = true
                } else if let Ok(rt) = GlobalGameplayRuntime::new(
                    &world.terrain,
                    &world.support,
                    self.home,
                    self.heading,
                    -0.07,
                    movement_settings(),
                    SNOW_M,
                ) {
                    if let Err(e) = play.replace_foot_runtime(rt) { self.msg = e; }
                }
            }
            if self.recall > 0. {
                return true;
            }
        } else {
            self.recall = 0.
        }
        if !self.driven {
            return false;
        }
        play.suppress_foot_contact();
        let Some(i)=self.index.filter(|&i|self.garage.owned.get(i).copied()==Some(true))else{
            self.speed=0.;self.steer=0.;self.charging=false;self.work.stop();self.msg="Kein bestaetigtes Fahrzeug im Sitz".into();return true;
        };
        let can_heat = self.profiles.tiers[i].can_heat();
        if !can_heat {
            self.work.switch(Mode::Off);
        }
        if can_heat && hit(A::FleetHeatMode,KeyM,B::North) {
            let mode = self.work.mode.next();
            self.work.switch(mode);
            if i != UFO && mode == Mode::Manual {
                // Pick up the driver's viewing azimuth. No stale auto target or
                // independent, clamped second orbit when the operator takes over.
                self.work.lateral = wrap_yaw(self.orbit);
                self.work.pitch = target::rest_pitch(&self.profiles.tiers[i]) - self.tilt;
                self.cockpit = false;
            }
            self.msg.clear()
        }
        if can_heat && hit(A::FleetHeatOff,KeyX,B::DPadDown) {
            self.work.switch(Mode::Off);
            self.msg.clear()
        }
        if !self.profiles.energy_free_players() && hit(A::FleetCharge,KeyL,B::DPadUp) {
            if self.unified {
                if self.charging {self.charging=false;self.msg.clear();}
                else {match self.field_charge(world,play.frost(),play.paid_obstacles(),self.resolve_wood_mode(play.wood_mode())) {
                    Ok(())=>{self.charging=true;self.msg.clear();}
                    Err(why)=>{self.charging=false;self.msg=why.label().into();}
                }}
                self.work.switch(Mode::Off);
            } else {
                self.charging = !self.charging && self.station(self.dir, play);
                self.msg = if self.station(self.dir, play) {
                    String::new()
                } else {
                    "Laden an der Basis • R halten".into()
                };
                self.work.switch(Mode::Off);
            }
        }
        let axis=|a,k,b,l|f64::from(held(a,k) as i32-held(b,l) as i32);
        let linked = can_heat && i != UFO && self.work.mode == Mode::Manual;
        let mut mouse_delta=motion.as_dvec2()*self.profiles.manual_mouse_rad_px*f64::from(settings.map_or(1.,|s|s.mouse_sensitivity()));
        if invert{mouse_delta.y=-mouse_delta.y;}
        let slew = self.profiles.manual_slew_rad_s * dt;
        if pilot.captured && !linked {
            self.orbit = wrap_yaw(self.orbit + mouse_delta.x + r.x as f64 * slew);
            self.tilt = (self.tilt + mouse_delta.y - r.y as f64 * slew).clamp(-0.25, 0.82);
        }
        let swap_view = hit(A::FleetView,KeyV,B::DPadRight);
        if swap_view {
            self.cockpit = !self.cockpit;
        }
        if self.cockpit && !linked {
            self.orbit = self.orbit.clamp(-1.35, 1.35);
        }
        if swap_view && !linked || hit(A::FleetRecenter,KeyC,B::LeftThumb) {
            self.orbit = 0.;
            self.tilt = 0.;
            if linked {
                self.work.lateral = 0.;
                self.work.pitch = target::rest_pitch(&self.profiles.tiers[i]);
            }
        }
        let pitch_keys=self.profiles.cessna_flight().filter(|_|self.arcade_aircraft(i)).map(|c|(c.pitch_up.key_code(),c.pitch_down.key_code()))
            .or_else(||self.profiles.road_suspension(i).filter(|_|self.unified).map(|c|(c.pitch_up.key_code(),c.pitch_down.key_code())))
            .unwrap_or((Space,ControlLeft));
        let flight_pitch=self.arcade_aircraft(i)||self.unified&&self.profiles.road_suspension(i).is_some();
        let (up,down)=if flight_pitch{(A::FlightClimb,A::FlightDescend)}else{(A::FleetClimb,A::FleetDescend)};
        let mut input = Controls {
            drive: (axis(A::FleetForward,KeyW,A::FleetBackward,KeyS)+l.y as f64).clamp(-1.,1.),
            steer: (axis(A::FleetRight,KeyD,A::FleetLeft,KeyA)+l.x as f64).clamp(-1.,1.),
            climb: (axis(up,pitch_keys.0,down,pitch_keys.1)
                + f64::from(button(up,B::RightTrigger) as i32-button(down,B::LeftTrigger) as i32)).clamp(-1.,1.),
            manual: can_heat&&(manual_held&&!manual_edge||button(A::FleetHeat,B::RightTrigger2)),
            lateral: axis(A::FleetAimRight,ArrowRight,A::FleetAimLeft,ArrowLeft),
            reach: axis(A::FleetAimUp,ArrowUp,A::FleetAimDown,ArrowDown),
        };
        if linked && slew > 0. {
            input.lateral += mouse_delta.x / slew + r.x as f64;
            input.reach += -mouse_delta.y / slew + r.y as f64;
        }
        let enabled = pilot.captured && ready;
        if !enabled {
            self.work.stop();
            self.stop_for_barrier();
            self.steer = 0.;
            self.rate = 0.;
        } else if let Err(e) = self.step(play, world, stream, input, dt) {
            self.work.switch(Mode::Off);
            self.msg = e;
            self.stop_for_barrier();
        }
        if linked {
            self.orbit = self.work.lateral;
            self.tilt = 0.;
        }
        play.tick_foot_held_off(dt);
        self.camera(world, pilot, stream, camera, play);
        true
    }
}
