//! Explicit native fieldbook visual adapters: one existing camera/key, one
//! E263 mounted tool, one E253 bounded pool, current E255/E264 owner reads.
//! No invented outlet/open volume, sky clock, shelter or frost authority.
use super::*;
#[path="forest_weather_shelter.rs"]
mod weather_shelter;
#[path="forest_heat_volume.rs"]
mod heat_volume;
pub(super) use heat_volume::{LocalConfiguredPaintScope,ObjectPaintReceiver,RemotePaintVolume,
    EffectLightRequest,EffectLightScope,EffectContactRead,EffectLightReceiver,RemoteLightScope,RemoteLightActor};
use heat_volume::LocalDirectPaintScope;
#[path="forest_session_sky.rs"]
mod native_sky;
#[path="forest_session_ssao.rs"]
mod native_ssao;
#[path="forest_session_life.rs"]
mod living_planet;
#[path="forest_session_remote_player.rs"]
pub(super) mod remote_player;
#[path="forest_session_remote_breath.rs"]
mod remote_breath;
#[path="forest_session_remote_tool_fx.rs"]
mod remote_tool_fx;
#[path="forest_session_snow_material.rs"]
mod native_snow_material;
#[path="forest_session_object_wetness.rs"]
mod object_wetness;
#[path="forest_session_fade_palette.rs"]
pub(super) mod fade_palette;
#[path="forest_session_structure_fade.rs"]
pub(crate) mod structure_fade;
#[path="forest_session_decor_fade.rs"]
mod decor_fade;
#[path="forest_session_terrain_fade.rs"]
mod terrain_fade;
#[path="forest_session_water_rings.rs"]
mod water_rings;
#[path="forest_session_wet_reflection.rs"]
mod wet_reflection;
#[path="forest_session_thermal_glow.rs"]
mod thermal_glow;
#[path="forest_session_supply_fx.rs"]
mod supply_fx;
#[path="forest_session_dry_wear.rs"]
mod dry_wear;
pub(super) use dry_wear::fleet_original_material_current;
#[path="forest_session_heat_shimmer.rs"]
mod heat_shimmer;
#[path="forest_session_cabin_fill.rs"]
mod cabin_fill;
#[path="forest_session_volumetric.rs"]
mod volumetric;
#[path="forest_session_outdoor_ibl.rs"]
mod outdoor_ibl;
#[path="forest_session_grading.rs"]
mod grading;
#[path="forest_session_cloud_shade.rs"]
mod cloud_shade;
#[path="forest_session_pollen.rs"]
mod flower_pollen;
#[path="forest_session_bird.rs"]
mod native_bird;
#[path="forest_session_ground_contacts.rs"]
mod ground_contacts;
#[path="forest_session_tracks.rs"]
mod tracks;
use global_heat_lighting::{GlobalHeatLightingPostUpdatePlugin,HeatLightFrame,HeatLightingPresent,HeatObservation,HeatOwner,HeatQuality};
use global_living_nature::{GlobalLivingNature,LivingNatureInput,LivingNatureQuality};
use global_tool_presentation::{MountedToolRead,ToolSubmission};
use transport::{ActionContact,ActionOutcome,ActionRay,DirectNoContact,GuestEquipment,EquipmentActionOutcome,SessionBinding};
use global_object_frost::ObjectPresentationStamp;
use std::time::{Duration,Instant};
const GUEST_PRESENT_AGE:Duration=Duration::from_millis(220);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum GuestToolMode{V8,V9(GuestEquipment),V10Configured(GuestEquipment)}
#[derive(Clone,Copy)]
struct GuestActionCandidate {binding:SessionBinding,mode:GuestToolMode,source:u64,command:u64,ray:ActionRay,contact:ActionContact,seen:Instant}
#[derive(Clone,Copy,PartialEq)]
struct GuestActionStamp {binding:SessionBinding,mode:GuestToolMode,source:u64,marks:ObjectPresentationStamp,frame:LocalFrame,eye:DVec3,forward:DVec3}
fn local_guest_tool(play:&NativeSessionPlay)->Option<(GuestToolMode,&preview_economy::ForestTool)>{
    if play.bridge.guest_equipment_v9_status().0{
        let(equipment,tool,_)=play.controls.guest_equipped_tool(&play.bridge)?;
        let mode=if matches!(&tool.effect,preview_economy::ForestHeatEffect::Configured(_)){
            if !play.bridge.guest_equipment_v10_status().1{return None;}
            GuestToolMode::V10Configured(equipment)
        }else{GuestToolMode::V9(equipment)};
        Some((mode,tool))
    }else{play.controls.guest_idle_tool(&play.bridge).map(|t|(GuestToolMode::V8,t))}
}
#[derive(Clone,Copy)]
struct GuestPresented {stamp:GuestActionStamp,command:u64,changed:bool,object:Option<DirectObjectCandidate>}
/// Exact actual native direct receiver from the canonical current local
/// scene or the authenticated already-query-verified own Guest decision.
/// No extra activation; only permits a later current optical proof.
#[derive(Clone,Copy)]
struct DirectObjectCandidate{scope:LocalDirectPaintScope,hit:ObjectFrostContact,mesh:bevy::asset::AssetId<Mesh>,aim:BodyHeatAim,guest_stamp:Option<GuestActionStamp>}
impl DirectObjectCandidate{
    fn new(world:&World,play:&NativeSessionPlay,input:ToolFrameInput,index:usize,hit:ObjectFrostContact,guest_stamp:Option<GuestActionStamp>)->Option<Self>{
        let source=play.bridge.source_sequence()?;let marks=play.bridge.confirmed_object_read()?.presentation_stamp()?;
        let role=play.bridge.role();
        let guest=match guest_stamp{
            None if role!=SessionRole::Guest=>None,
            Some(s) if role==SessionRole::Guest&&s.source==source&&s.marks==marks&&s.frame==input.frame=>{
                let equipment=match s.mode{GuestToolMode::V8 if index==0=>None,GuestToolMode::V9(eq) if usize::from(eq.index)==index=>Some(eq),_=>return None};
                Some((s.binding,equipment))
            }
            _=>return None,
        };
        let identity=if role==SessionRole::Solo{play.bridge.extended_world_identity()}else{play.bridge.network_world()};
        Some(Self{scope:LocalDirectPaintScope{role,world:identity,source,marks,frame:input.frame,index,guest},
            hit,mesh:world.get::<Mesh3d>(hit.geometry.mesh)?.0.id(),aim:BodyHeatAim{frame:input.frame,origin:input.eye,
                forward:input.forward,eye_height_m:input.eye_height_m},guest_stamp})
    }
}
fn guest_ray_matches(ray:ActionRay,eye:DVec3,forward:DVec3)->bool{
    // Presentation only; host authority already made the exact hit. A small
    // real camera transit may play the original impulse, but a new aim cannot.
    DVec3::from_array(ray.eye_body).distance(eye)<=0.025
        &&DVec3::from_array(ray.forward_body).dot(forward)>=0.99995
}
fn guest_binding_current(play:&NativeSessionPlay,mode:GuestToolMode,binding:SessionBinding,source:u64)->bool{
    let mode_current=match mode{
        GuestToolMode::V8=>play.bridge.guest_action_v8_status().1&&play.controls.guest_idle_tool(&play.bridge).is_some(),
        GuestToolMode::V9(equipment)=>play.bridge.guest_equipment_v9_status().1&&play.bridge.guest_equipment_pending().is_none()
            &&play.controls.guest_equipped_tool(&play.bridge).is_some_and(|(current,_,_)|current==equipment),
        GuestToolMode::V10Configured(equipment)=>play.bridge.guest_equipment_v10_status().1&&play.bridge.guest_equipment_pending().is_none()
            &&play.controls.guest_equipped_tool(&play.bridge).is_some_and(|(current,tool,_)|current==equipment
                &&matches!(&tool.effect,preview_economy::ForestHeatEffect::Configured(_))),
    };
    mode_current&&play.bridge.role()==SessionRole::Guest
        &&binding.peer==preview_coop::GUEST_PEER&&play.bridge.network_world()==Some(binding.world)
        &&play.bridge.guest_session()==Some(binding.session)&&play.bridge.source_sequence()==Some(source)
}
fn guest_stamp_current(stamp:GuestActionStamp,play:&NativeSessionPlay,pilot:&Pilot,stream:&GlobalStreamRender,view:&WorldView)->bool{
    let Some(body)=play.bridge.confirmed_guest_body_pose()else{return false;};
    let eye=global_coop_adapter::body_pose_camera(body);
    guest_binding_current(play,stamp.mode,stamp.binding,stamp.source)&&stamp.frame==pilot.frame&&play.guest_camera_frame==Some(pilot.frame)
        &&play.object_scene_frame==Some(pilot.frame)&&play.object_stamp==Some(stamp.marks)
        &&play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())==Some(stamp.marks)
        &&play.object_guest_session==Some(stamp.binding.session)&&view.center==Some(pilot.dir)&&stream.observers_ready()
        &&play.snow_ready&&play.history_ready&&!play.fatal_visual&&play.bridge.fault().is_none()
        &&eye.origin_body.distance(stamp.eye)<=0.002&&eye.forward.dot(stamp.forward)>=1.-1e-6
}
use global_weather::{ConfirmedWeatherTime,ForestWeatherField,ForestWeatherFrame,ForestWeatherOptions,ForestWeatherPresenter,
    ForestWeatherVisor,LocalShelter,StudioWeatherPlugin,WeatherPresentation,WeatherQuality};

const WEATHER_ASSETS:[&str;7]=["studio/e169/sky.wesl","studio/e176/precip.wesl","studio/e177/frost_edge.png",
    "studio/skybox-probe/painted.wesl","studio/ambience/ice_storm.wav","studio/ambience/hangar_air.wav","audio/world/motion_reserve.wav"];
// One native world camera already renders layer zero; do not install a second
// camera or leave a layer visible behind the fieldbook's actual none() mask.
const NATIVE_WEATHER_LAYER:usize=0;

struct WeatherState { field:ForestWeatherField,presenter:ForestWeatherPresenter }
#[derive(Resource)]
pub(super) struct NativeVisualSession {
    generation:u64,
    active:bool,
    mount_generation:u64,
    mounted_id:Option<&'static str>,
    tool_input:Option<ToolFrameInput>,
    direct_visual_read:Option<DirectVisualRead>,
    late_direct_aim:Option<LateDirectAim>,
    host_direct_source:Option<u64>,
    host_direct_object_revision:Option<u64>,
    guest_pending:Option<GuestActionCandidate>,guest_frontier:Option<(SessionBinding,u64)>,
    guest_tail:Option<GuestActionStamp>,guest_presented:Option<GuestPresented>,
    direct_object_input:Option<DirectObjectCandidate>,direct_object_prepared:Option<DirectObjectCandidate>,guest_object_tail:Option<DirectObjectCandidate>,
    prepared:Option<ToolSubmission>,
    prepared_ground:bool,
    // Existing local mounted actor observation only; object late proof may
    // supplement its exact current contact, never add a second actor.
    direct_object_heat:Option<HeatOwner>,
    heat_volume:heat_volume::HeatVolumeProbe,
    weather_assets:bool,
    weather:Option<WeatherState>,
    sky:Option<native_sky::NativeSkyProjection>,
    weather_frame:Option<ForestWeatherFrame>,
    adjusted:Option<CozyRig>,
    // Same live world/camera/time, but never a current roof/contact/scene proof.
    display_adjusted:Option<CozyRig>,
    optical_owner:Option<OpticalOwner>,
    optical_mode:OpticalMode,
    optical_trace:bool,
    wind:Option<(DVec3,f64)>,
    guest_binding:Option<(Option<u64>,Option<u64>)>,
    reset_living:bool,
    living:GlobalLivingNature,
    pollen:flower_pollen::FlowerPollen,
    bird:native_bird::Bird,
    visor:Option<ForestWeatherVisor>,
    // Live applied local visual choice, independent of world/session lifetime.
    visor_frost_enabled:bool,
}
impl NativeVisualSession {
    pub(super) fn fleet_visual_generation(&self)->Option<u64>{(self.active&&self.generation!=0).then_some(self.generation)}
    pub(super) fn rig(&self)->Option<CozyRig>{self.adjusted}
    /// Existing sole key/ambient/sky presentation only. Optional proof readers
    /// keep using rig()/current_weather(), never this optical-only fallback.
    pub(super) fn display_rig(&self)->Option<CozyRig>{self.display_adjusted}
    pub(super) fn selected_weather_audio(&self)->bool { self.weather_assets }
    /// Both the original VFX mount and E270 PCM owner consume the same one
    /// scene-verified current decision. No second interpretation of ACKs.
    pub(super) fn guest_action_audio(&self,play:&NativeSessionPlay,pilot:&Pilot,stream:&GlobalStreamRender,view:&WorldView)->Option<(u64,bool)>{
        let p=self.guest_presented.filter(|p|self.active&&p.stamp.mode==GuestToolMode::V8&&guest_stamp_current(p.stamp,play,pilot,stream,view))?;
        Some((p.command,p.changed))
    }
    pub(super) fn guest_equipment_audio(&self,play:&NativeSessionPlay,pilot:&Pilot,stream:&GlobalStreamRender,view:&WorldView)->Option<(GuestEquipment,u64,bool)>{
        let p=self.guest_presented.filter(|p|self.active&&guest_stamp_current(p.stamp,play,pilot,stream,view))?;
        let GuestToolMode::V9(equipment)=p.stamp.mode else{return None;};Some((equipment,p.command,p.changed))
    }
    pub(super) fn current_weather(&self, phase_tick:u64)->Option<&ForestWeatherFrame> {
        self.weather_frame.as_ref().filter(|w|self.active&&w.shared.tick==phase_tick)
    }
}
/// Explicit candidate capability only; the actual current selected quality
/// remains solely NativeVisualRig. The absent marker preserves old paint.
#[derive(Resource)]
struct LivePaintProfile;
fn sync_paint_profile(world:&mut World){
    if !world.contains_resource::<LivePaintProfile>(){return;}
    let Some(quality)=world.get_resource::<NativeVisualRig>().map(|p|p.options.quality)else{return;};
    use global_tool_presentation::PaintDetail;
    let detail=match quality{
        CozyQuality::Low=>PaintDetail::Low,CozyQuality::Balanced=>PaintDetail::Medium,CozyQuality::High=>PaintDetail::High,
    };
    // The existing tool owner clamps to its immutable developer startup cap;
    // a separate explicit Off remains Off, never the ordinary Low UI level.
    let _=global_tool_presentation::set_paint_detail(world,detail);
}
/// Native settings are a readback of actually installed owners, not UI wishes.
pub(super) fn settings_read(world:&World)->Option<cozy_menu::ForestBookSettings> {
    let profile=world.get_resource::<NativeVisualRig>()?;
    let water=world.get_resource::<GlobalWaterSettings>()?;
    let (graphics,expected_water)=match profile.options.quality {
        CozyQuality::Low=>(cozy_menu::ForestGraphicsLevel::Low,GlobalWaterQuality::Low),
        CozyQuality::Balanced=>(cozy_menu::ForestGraphicsLevel::Balanced,GlobalWaterQuality::Medium),
        CozyQuality::High=>(cozy_menu::ForestGraphicsLevel::High,GlobalWaterQuality::High),
    };
    if water.quality!=expected_water {return None;}
    let gain=world.get_resource::<bevy::audio::GlobalVolume>()?.volume.to_linear();
    if !gain.is_finite()||!(0. ..=1.).contains(&gain) {return None;}
    let visor_frost=world.get_resource::<NativeVisualSession>()
        .and_then(|state|(state.weather_assets&&state.visor.is_some()).then_some(state.visor_frost_enabled));
    Some(cozy_menu::ForestBookSettings {graphics,master_volume_percent:(gain*100.).round() as u8,visor_frost})
}
pub(super) fn apply_visor_frost(world:&mut World,enabled:bool)->Result<(),String>{
    if !world.get_resource::<NativeVisualSession>().is_some_and(|s|s.weather_assets&&s.visor.is_some()){
        return Err("Kein nativer Visierfrost verfuegbar.".into());
    }
    world.resource_scope(|world,mut state:Mut<NativeVisualSession>|{
        state.visor_frost_enabled=enabled;
        if !enabled{
            // Apply to the same actual existing edges now, even while the
            // book is open or no new weather sample has arrived yet.
            if let Some(visor)=&state.visor{visor.sync(world,None,false);}
            if let Some(frame)=state.weather_frame.as_mut(){frame.hud.frost_alpha=0.;}
        }
        // Turning on never resurrects an old overlay; the next actual
        // current weather sample/foot-scene witness drives it normally.
    });
    Ok(())
}
fn quality_pair(level:cozy_menu::ForestGraphicsLevel)->(CozyQuality,GlobalWaterQuality){
    match level{
        cozy_menu::ForestGraphicsLevel::Low=>(CozyQuality::Low,GlobalWaterQuality::Low),
        cozy_menu::ForestGraphicsLevel::Balanced=>(CozyQuality::Balanced,GlobalWaterQuality::Medium),
        cozy_menu::ForestGraphicsLevel::High=>(CozyQuality::High,GlobalWaterQuality::High),
    }
}
/// Exact actual applied camera/key-light details, not a graphics wish. The
/// unapproved SSAO candidate can never make a device capability true.
pub(super) fn graphics_details_read(world:&mut World)->Option<cozy_menu::ForestGraphicsDetails>{
    let options=world.get_resource::<NativeVisualRig>()?.options;
    let camera={let mut q=world.query_filtered::<Entity,(With<GlobalCamera>,With<Camera3d>)>();q.single(world).ok()?};
    let shadows={let mut q=world.query_filtered::<&DirectionalLight,With<NativeVisualSun>>();q.single(world).ok()?.shadow_maps_enabled};
    let distance_fog=world.get::<bevy::pbr::DistanceFog>(camera).is_some();
    let bloom=world.get::<bevy::post_process::bloom::Bloom>(camera).is_some();
    if shadows!=options.shadows||distance_fog!=options.distance_fog||bloom!=(options.bloom&&options.quality!=CozyQuality::Low){return None;}
    let ssao=if options.ssao_verified&&options.quality==CozyQuality::High{
        let actual=world.get::<bevy::pbr::ScreenSpaceAmbientOcclusion>(camera).is_some();
        if actual!=options.use_ssao(){return None;}Some(actual)
    }else{None};
    Some(cozy_menu::ForestGraphicsDetails{shadows,distance_fog,bloom,ssao})
}
pub(super) fn graphics_preferences_read(world:&mut World)->Option<native_settings_store::SavedGraphicsPreferences>{
    let level=settings_read(world)?.graphics;
    let details=graphics_details_read(world)?;
    Some(native_settings_store::SavedGraphicsPreferences{level,shadows:details.shadows,distance_fog:details.distance_fog,bloom:details.bloom,ssao:details.ssao})
}
fn apply_visual_options(world:&mut World,options:CozyOptions,water_quality:GlobalWaterQuality)->Result<(),String>{
    let profile=world.get_resource::<NativeVisualRig>().ok_or("Kein aktives Grafikprofil.")?;
    if !world.contains_resource::<GlobalWaterSettings>(){return Err("Wasserprofil nicht verfuegbar.".into());}
    if options.ssao_verified!=profile.options.ssao_verified{return Err("SSAO capability cannot be changed by UI".into());}
    let effective=world.get_resource::<NativeVisualSession>().and_then(|v|v.display_rig()).unwrap_or(profile.rig);
    let frame=world.resource::<Pilot>().frame;
    let mut cameras=world.query_filtered::<Entity,(With<GlobalCamera>,With<Camera3d>)>();
    let camera=cameras.single(world).map_err(|_|"Keine eindeutige echte Spielkamera.")?;
    let mut suns=world.query_filtered::<Entity,(With<NativeVisualSun>,With<DirectionalLight>)>();
    let sun=suns.single(world).map_err(|_|"Kein eindeutiges echtes Licht-Rig.")?;
    // Preflight the existing rig/pose before changing any applied settings.
    let bundle=effective.sun_bundle(frame,options).map_err(str::to_owned)?;
    {let mut commands=world.commands();global_lighting::configure_camera(&mut commands,camera,options,&effective).map_err(str::to_owned)?;}
    world.flush();
    world.entity_mut(sun).insert(bundle);
    world.resource_mut::<GlobalWaterSettings>().quality=water_quality;
    world.resource_mut::<NativeVisualRig>().options=options;
    sync_paint_profile(world);
    if graphics_details_read(world).is_none(){return Err("Grafik-Komponenten nicht aktuell bestaetigt.".into());}
    Ok(())
}
pub(super) fn apply_graphics(world:&mut World,level:cozy_menu::ForestGraphicsLevel)->Result<(),String>{
    let mut options=world.get_resource::<NativeVisualRig>().ok_or("Kein aktives Grafikprofil.")?.options;
    let (quality,water_quality)=quality_pair(level);
    if options.quality==quality&&world.get_resource::<GlobalWaterSettings>().is_some_and(|s|s.quality==water_quality)
        &&graphics_details_read(world).is_some(){sync_paint_profile(world);return Ok(());}
    options.quality=quality; // never change verified hardware capability.
    apply_visual_options(world,options,water_quality)
}
pub(super) fn apply_graphics_detail(world:&mut World,detail:cozy_menu::ForestGraphicsDetail,enabled:bool)->Result<(),String>{
    use cozy_menu::ForestGraphicsDetail as D;
    let mut options=world.get_resource::<NativeVisualRig>().ok_or("Kein aktives Grafikprofil.")?.options;
    let water=world.get_resource::<GlobalWaterSettings>().ok_or("Wasserprofil nicht verfuegbar.")?.quality;
    match detail{
        D::Shadows=>options.shadows=enabled,
        D::DistanceFog=>options.distance_fog=enabled,
        D::Bloom=>{if enabled&&options.quality==CozyQuality::Low{return Err("Bloom braucht Normal oder Hoch.".into());}options.bloom=enabled;},
        D::Ssao=>{if !options.ssao_verified||options.quality!=CozyQuality::High{return Err("SSAO: aktuelle native Geraetefreigabe fehlt.".into());}options.ssao=enabled;},
    }
    apply_visual_options(world,options,water)
}
pub(super) fn restore_graphics(world:&mut World,saved:native_settings_store::SavedGraphicsPreferences)->Result<(),String>{
    let mut options=world.get_resource::<NativeVisualRig>().ok_or("Kein aktives Grafikprofil.")?.options;
    let (quality,water)=quality_pair(saved.level);
    options.quality=quality;options.shadows=saved.shadows;options.distance_fog=saved.distance_fog;options.bloom=saved.bloom;
    // A previous confirmed preference is not a new hardware proof.
    options.ssao=saved.ssao.unwrap_or(false)&&options.ssao_verified&&quality==CozyQuality::High;
    apply_visual_options(world,options,water)
}
pub(super) fn apply_master(world:&mut World,percent:u8)->Result<(),String> {
    if percent>100 {return Err("Ungueltige Master-Lautstaerke.".into());}
    let mut volume=world.get_resource_mut::<bevy::audio::GlobalVolume>().ok_or("Master-Audio nicht verfuegbar.")?;
    volume.volume=bevy::audio::Volume::Linear(f32::from(percent)/100.);
    Ok(())
}
/// Explicit verified --weather stage is required for native decorative assets.
/// The exact runtime paths are checked before adding any shaders or providers.
/// Do not parse a JSON manifest with an undeclared dependency.
pub(super) fn product_weather_assets(root:&Path)->Result<bool,String>{
    if WEATHER_ASSETS.iter().all(|p|root.join(p).is_file()){Ok(true)}else{Err("approved product original weather closure unavailable".into())}
}
pub(super) fn weather_requested(root:&Path)->Result<bool,String> {
    match std::env::var_os("FOREST_WEATHER") {
        None=>Ok(false),Some(v) if v=="0"=>Ok(false),Some(v) if v=="1"=>{
            if WEATHER_ASSETS.iter().all(|p|root.join(p).is_file()) {Ok(true)}
            else {Err("FOREST_WEATHER=1 requires verified --weather original asset closure".into())}
        }
        _=>Err("FOREST_WEATHER must be 0 or 1".into()),
    }
}
#[derive(SystemSet,Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub(super) struct NativeWeatherReady;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct OpticalOwner {world:replica::WorldIdentity,generation:u64,guest:Option<(Option<u64>,Option<u64> )>}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum OpticalMode {Off,Scene,DisplayOnly}

fn session_state(seed:u64,weather_assets:bool,sky:Option<native_sky::NativeSkyProjection>)->NativeVisualSession {
    NativeVisualSession {generation:0,active:false,mount_generation:0,mounted_id:None,
        tool_input:None,direct_visual_read:None,late_direct_aim:None,host_direct_source:None,host_direct_object_revision:None,guest_pending:None,guest_frontier:None,guest_tail:None,guest_presented:None,direct_object_input:None,direct_object_prepared:None,guest_object_tail:None,prepared:None,prepared_ground:false,direct_object_heat:None,heat_volume:heat_volume::HeatVolumeProbe::default(),weather_assets,weather:None,sky,weather_frame:None,adjusted:None,display_adjusted:None,optical_owner:None,optical_mode:OpticalMode::Off,
        optical_trace:std::env::var_os("FOREST_OPTICAL_LEASE_TRACE").is_some_and(|v|v=="1"),wind:None,
        guest_binding:None,reset_living:false,living:GlobalLivingNature::new(seed),pollen:flower_pollen::FlowerPollen::default(),bird:native_bird::Bird::default(),visor:None,visor_frost_enabled:true}
}
/// Swim proof only: this owner's remote player body in a plain session.
pub(super) fn install_remote_player_only(app:&mut App,seed:u64) {
    app.insert_resource(session_state(seed,false,None)).add_systems(PostStartup,begin_session);
    remote_player::install(app);
}
pub(super) fn install(app:&mut App,root:PathBuf,seed:u64,weather_assets:bool) {
    let live_paint=match std::env::var_os("FOREST_GRAPHICS_PROFILE_CANDIDATE"){
        None=>super::architecture_candidate_enabled()&&app.world().contains_resource::<native_book::NativeBookController>()&&app.world().contains_resource::<NativeVisualRig>(),Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
        _=>panic!("FOREST_GRAPHICS_PROFILE_CANDIDATE must be 0 or 1"),
    };
    if live_paint&&!(app.world().contains_resource::<native_book::NativeBookController>()
        &&app.world().contains_resource::<NativeVisualRig>()){
        panic!("live graphics candidate requires actual native Fieldbook graphics owner");
    }
    native_snow_material::install(app,&root);
    object_wetness::install(app,&root);
    if live_paint {structure_fade::install(app);}
    decor_fade::install_if_requested(app).expect("valid explicit native decor fade candidate setting");
    terrain_fade::install_if_requested(app).expect("valid explicit native terrain pair fade candidate setting");
    water_rings::install(app);
    tracks::install(app);
    wet_reflection::install(app);
    thermal_glow::install(app);
    supply_fx::install(app);
    living_planet::install(app,&root);
    // Actual closed industry frame is in Update. This PostUpdate material
    // feedback uses the current exact original cable/connectors only after
    // native scene, Book and transform/visibility publication; no bounds
    // dependency (CalculateBounds is later than asset material events).
    app.add_systems(PostUpdate,supply_fx::present.after(native_object_scene)
        .after(native_book::NativeBookVisibilityReady)
        .after(bevy::transform::TransformSystems::Propagate)
        .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
        .before(bevy::asset::AssetEventSystems)
        .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
    dry_wear::install(app,&root).expect("valid explicit native dry wear candidate setting");
    if live_paint {
        fleet::Fleet::install_selected_hd_fade(app);
        app.add_systems(PostUpdate,fleet::present_selected_hd_fade
            .after(decor_fade::DecorFadeReady).after(dry_wear::DryWearReady)
            .after(native_book::NativeBookVisibilityReady).after(native_object_scene)
            .after(bevy::transform::TransformSystems::Propagate)
            .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .before(bevy::asset::AssetEventSystems)
            .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility)
            .before(bevy::light::SimulationLightSystems::UpdateDirectionalLightCascades)
            .before(bevy::light::SimulationLightSystems::CheckLightVisibility));
    }
    cabin_fill::install(app);
    let sky=native_sky::install(app,&root).expect("valid existing original native sky");
    app.insert_resource(session_state(seed,weather_assets,sky))
        .init_resource::<weather_shelter::RoofWitnessState>()
        .add_plugins((global_tool_presentation::ToolPresentation(root),GlobalHeatLightingPostUpdatePlugin))
        .add_systems(PostStartup,close_global_tool_view)
        .add_systems(Update,submit_tool.after(native_book::book_sync).after(sync_snow).before(ToolPresent))
        // The existing heat proof reads current transforms and live mesh
        // bounds with its own bounded fallback. CalculateBounds is AFTER
        // AssetEventSystems in Bevy 0.20.1; putting it here makes the thermal
        // material update (after HeatLightingPresent, before AssetEventSystems)
        // form a real schedule cycle.
        .add_systems(PostUpdate,resolve_late_pending_direct.after(native_object_scene)
            .after(native_book::NativeBookVisibilityReady)
            .after(bevy::transform::TransformSystems::Propagate)
            .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .before(heat_submit).before(present_local_direct_object)
            .in_set(global_tool_presentation::LateConfiguredPaint))
        .add_systems(PostUpdate,heat_submit.after(native_object_scene)
            .after(native_book::NativeBookVisibilityReady)
            .after(bevy::transform::TransformSystems::Propagate)
            .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .before(present_local_direct_object).before(native_configured_fx::present_late).before(HeatLightingPresent))
        .add_systems(Update,weather_tick.after(native_book::book_sync).after(sync_snow).after(fleet::FleetArtSet::DriverView).before(apply_native_visual_rig).in_set(NativeWeatherReady))
        .add_systems(PostUpdate,weather_shelter::tick.after(native_object_scene).before(living_tick))
        .add_systems(PostUpdate,living_tick.in_set(global_living_nature::LivingNatureReady).after(native_object_scene)
            .after(native_book::NativeBookVisibilityReady)
            .after(bevy::transform::TransformSystems::Propagate)
            .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
    native_ssao::install_if_requested(app).expect("valid explicit native SSAO candidate setting");
    remote_player::install(app);
    remote_breath::install(app);
    remote_tool_fx::install(app);
    app.add_systems(PostUpdate,present_remote_breath.after(native_object_scene)
        .after(native_book::NativeBookVisibilityReady)
        .after(bevy::transform::TransformSystems::Propagate)
        // Current neutral proof reads live native bounds/meshes itself. The
        // same late paint must finish BEFORE AssetEventSystems, therefore
        // cannot depend on Bevy's later global CalculateBounds set.
        .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
        // If a V10 Guest also observes the Host, keep its existing genuine
        // configured lifecycle/impact's priority in the single extra pool.
        .after(native_configured_fx::present_late)
        .in_set(global_tool_presentation::LateConfiguredPaint));
    // Same exact current scene/propagation ordering as Hauch and the same
    // single late fixed paint pool. The already-existing local and V10 Guest
    // configured submissions retain priority; no second draw or reset.
    app.add_systems(PostUpdate,present_remote_tools.after(present_remote_breath)
        .in_set(global_tool_presentation::LateConfiguredPaint));
    app.add_systems(PostUpdate,present_local_direct_object.after(native_object_scene)
        .after(native_book::NativeBookVisibilityReady)
        .after(bevy::transform::TransformSystems::Propagate)
        .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
        .before(native_configured_fx::present_late).in_set(global_tool_presentation::LateConfiguredPaint));
    // Both genuine effect producers have consumed their one real read and
    // submitted to the original shared paint before a light candidate can
    // receive its independent exact art-radius proof. The one E253 present
    // follows the single begin, local direct and these bounded actor reads.
    app.add_systems(PostUpdate,submit_presented_effect_lights.after(present_remote_tools)
        .before(HeatLightingPresent).in_set(global_tool_presentation::LateConfiguredPaint));
    if weather_assets {
        let radius=active_world_radius_m() as f32;
        let half=(radius*0.29).clamp(8.,58.);
        app.insert_resource(WeatherPresentation {layer:NATIVE_WEATHER_LAYER,
            geometry:global_weather::WeatherGeometry {half_east_m:half,half_south_m:half,planet_radius_m:radius},..default()})
            .add_plugins(StudioWeatherPlugin)
            .add_systems(PostStartup,setup_visor);
    }
    volumetric::install_if_requested(app).expect("valid explicit native volumetric candidate setting");
    heat_shimmer::install_if_requested(app).expect("valid explicit native heat shimmer candidate setting");
    outdoor_ibl::install_if_requested(app).expect("valid explicit native outdoor IBL candidate setting");
    grading::install_if_requested(app).expect("valid explicit native camera grading candidate setting");
    cloud_shade::install_if_requested(app).expect("valid explicit native cloud shade candidate setting");
    if live_paint{app.insert_resource(LivePaintProfile);sync_paint_profile(app.world_mut());}
}
fn setup_visor(world:&mut World) {
    let mut query=world.query_filtered::<Entity,With<GlobalCamera>>();
    let Ok(camera)=query.single(world) else{return;};
    match ForestWeatherVisor::install(world,camera) {
        Ok(visor)=>world.resource_mut::<NativeVisualSession>().visor=Some(visor),
        Err(e)=>warn!("E264 native visor disabled: {e}"),
    }
}
fn clear_owner_views(world:&mut World,state:&mut NativeVisualSession) {
    supply_fx::clear(world);
    living_planet::clear(world);
    structure_fade::clear(world);
    decor_fade::clear(world);
    terrain_fade::clear(world);
    remote_tool_fx::clear(world);
    remote_player::clear(world);
    remote_breath::clear(world);
    state.tool_input=None;state.direct_visual_read=None;state.late_direct_aim=None;state.host_direct_source=None;state.host_direct_object_revision=None;state.guest_pending=None;state.guest_frontier=None;state.guest_tail=None;state.guest_presented=None;state.direct_object_input=None;state.direct_object_prepared=None;state.guest_object_tail=None;state.prepared=None;state.prepared_ground=false;state.direct_object_heat=None;state.heat_volume.clear();state.mounted_id=None;state.weather=None;
    state.weather_frame=None;state.adjusted=None;state.display_adjusted=None;state.optical_owner=None;
    state.optical_mode=OpticalMode::Off;state.wind=None;state.guest_binding=None;state.reset_living=false;
    clear_living(world,state);
    cloud_shade::clear(world);
    native_sky::clear(world);if let Some(sky)=&mut state.sky{sky.reset();}
    if let Some(visor)=&state.visor {visor.sync(world,None,false);}
    if let Some(mut weather)=world.get_resource_mut::<WeatherPresentation>() {if weather.enabled {weather.enabled=false;}}
    if let Some(mut frame)=world.get_resource_mut::<HeatLightFrame>() {*frame=HeatLightFrame::default();}
    if let Some(mut view)=world.get_resource_mut::<ToolView>() {*view=ToolView::default();}
    if let Some(mut tracking)=world.get_resource_mut::<GlobalToolFrame>() {*tracking=GlobalToolFrame::default();}
}
pub(super) fn begin_session(world:&mut World) {
    crate::global_session_bridge::start_trace(29,"native visuals begin_session entered");
    sync_paint_profile(world);
    water_rings::clear(world);
    tracks::clear(world);
    if !world.contains_resource::<NativeVisualSession>() {return;}
    crate::global_session_bridge::start_trace(30,"native visuals before resource_scope");
    world.resource_scope(|world,mut state:Mut<NativeVisualSession>| {
        crate::global_session_bridge::start_trace(31,"inside native visual resource_scope before clearing views");
        clear_owner_views(world,&mut state);
        crate::global_session_bridge::start_trace(32,"native visual old views cleared");
        if let Some(next)=state.generation.checked_add(1) {state.generation=next;state.active=true;}
        else{state.active=false;return;}
        // Native fieldbook calls this once, before its first actual owner poll.
        // Explicit opt-in only. A bad network selection may not silently fall
        // back to historic heat. Solo has no guest action capability.
        let product=world.contains_resource::<native_product::ApprovedProductPresentation>();
        if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>().filter(|p|p.bridge.role()!=SessionRole::Solo){
            let flag=|name:&str|match std::env::var_os(name){None=>Ok(false),Some(v) if v=="0"=>Ok(false),Some(v) if v=="1"=>Ok(true),_=>Err(format!("{name} must be 0 or 1"))};
            let result=(||->Result<(),String>{
                let (v8,v9,v10)=if product{
                    if play.bridge.hd_combined_network_terms().is_none(){return Err("approved product needs actual selected combined network profile".into());}
                    (false,false,true)
                }else{(flag("FOREST_FIELDBOOK_GUEST_ACTION_V8")?,flag("FOREST_FIELDBOOK_GUEST_EQUIPMENT_V9")?,flag("FOREST_FIELDBOOK_GUEST_CONFIGURED_V10")?)};
                if (v8 as u8)+(v9 as u8)+(v10 as u8)>1{return Err("V8, V9 and V10 are mutually exclusive".into());}
                if v10{
                    if !play.bridge.configured_heat_capability()||play.bridge.role()==SessionRole::Guest&&!play.bridge.guest_equipment_v10_status().0{
                        return Err("V10 actual configured network capability was not prepared".into());}
                    return Ok(()); // actual fieldbook enabled once, before attach
                }
                // The native fieldbook has already explicitly enabled V9 on
                // the unstarted actual bridge, before publishing any ticket.
                // Never enable it a second time here or silently use V8.
                if v9{
                    if play.bridge.role()==SessionRole::Guest&&!play.bridge.guest_equipment_v9_status().0{return Err("V9 native Guest was not explicitly prepared".into());}
                    return Ok(());
                }
                if v8{play.bridge.enable_guest_action_v8()?;}Ok(())
            })();
            if let Err(e)=result{state.active=false;play.fatal_visual=true;play.status=format!("Gast-Werkzeug: {e}");}
        }
    });
}
pub(super) fn end_session(world:&mut World) {
    water_rings::clear(world);
    tracks::clear(world);
    if !world.contains_resource::<NativeVisualSession>() {return;}
    world.resource_scope(|world,mut state:Mut<NativeVisualSession>| {clear_owner_views(world,&mut state);state.active=false;});
}
pub(super) fn begin_frame(world:&mut World) {
    remote_breath::begin_frame(world);
    remote_tool_fx::begin_frame(world);
    if let Some(mut state)=world.get_resource_mut::<NativeVisualSession>() {state.tool_input=None;state.direct_visual_read=None;state.late_direct_aim=None;state.host_direct_source=None;state.host_direct_object_revision=None;state.guest_presented=None;state.direct_object_input=None;state.direct_object_prepared=None;state.prepared=None;state.prepared_ground=false;state.direct_object_heat=None;}
}
/// Real current on-foot owner pose only. A seated actor's parked foot is
/// not a swimmer and cannot suppress another actor's accepted presentation.
pub(super) fn local_swimming(world:&World)->bool{
    if world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()){return false;}
    world.get_resource::<NativeSessionPlay>().and_then(|play|play.controls.hud(&play.bridge).ok())
        .and_then(|hud|hud.confirmed_local_pose).is_some_and(|body|native_swim::occupied_hands(world,&body))
}
/// A swimming local Guest may still receive a genuine previously accepted
/// optional decision. Observe its authenticated identity without preparing
/// a mount, ray, contact, sound or future replay. Older/foreign replies are
/// never used to advance the current binding.
fn swim_direct_frontier(play:&NativeSessionPlay,tick:&ControlsTick)->Option<(SessionBinding,u64)>{
    let (mode,_)=local_guest_tool(play)?;
    match mode{
        GuestToolMode::V8=>tick.received_guest_action_decisions().filter_map(|(binding,d)|
            (d.command_sequence>0&&matches!(d.outcome,ActionOutcome::Accepted{..})
                &&guest_binding_current(play,mode,binding,d.source_sequence)).then_some((binding,d.command_sequence)))
            .max_by_key(|(_,command)|*command),
        GuestToolMode::V9(eq)=>tick.received_guest_equipment_actions().filter_map(|(binding,d)|
            (d.command_sequence>0&&d.equipped==eq&&matches!(d.outcome,EquipmentActionOutcome::Accepted{..})
                &&guest_binding_current(play,mode,binding,d.source_sequence)).then_some((binding,d.command_sequence)))
            .max_by_key(|(_,command)|*command),
        GuestToolMode::V10Configured(_)=>None,
    }
}
fn discard_local_swim_tool(state:&mut NativeVisualSession){
    state.guest_pending=None;state.guest_tail=None;state.guest_presented=None;state.guest_object_tail=None;
    state.tool_input=None;state.direct_visual_read=None;state.late_direct_aim=None;state.host_direct_source=None;state.host_direct_object_revision=None;state.direct_object_input=None;state.direct_object_prepared=None;state.prepared=None;state.prepared_ground=false;
    // Deliberately keep guest_frontier, the separate remote breath owner,
    // and authoritative simulated actions/receipts unchanged.
}
/// The existing canonical dispatch may temporarily withhold new continuous
/// heat while exact snow meshes converge. Its already validated local held
/// intent is a separate (visual-only) fact. No impulse/configured activation,
/// authority permission, delayed pulse or network/Guest input is inferred.
fn continuous_direct_tool(tool:&preview_economy::ForestTool)->bool{
    tool.supported&&matches!(&tool.effect,preview_economy::ForestHeatEffect::Direct)
        &&!matches!(tool.id.as_str(),"atem"|"feuerstock")
}
fn continuous_direct_visual_held(play:&NativeSessionPlay,tool:&preview_economy::ForestTool)->bool{
    play.audio_pending_interval&&play.audio_pending_held
        &&selected_local_snow_motion_owner(play).is_some()&&continuous_direct_tool(tool)
}
// The actual normal admitted held view can also have no optical target in
// one frame (e.g. no runtime slice resolves it). This permits a fresh late
// read only; it never replaces the dispatch's actual receipt or cadence.
fn continuous_late_aim_allowed(play:&NativeSessionPlay,tool:&preview_economy::ForestTool)->bool{
    continuous_direct_tool(tool)&&selected_local_snow_motion_owner(play).is_some()
        &&(play.snow_ready||continuous_direct_visual_held(play,tool))
}
/// Only for current presentation, never an authority / receipt witness.
/// The existing retained drawable pair is independently checked with the
/// actual same-world admitted body; do not make a pending shell current.
fn visual_probe()->bool {
    static ENABLED:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
    *ENABLED.get_or_init(||std::env::var_os("FOREST_HEAT_VISUAL_PROOF").is_some())
}
fn visual_gate(world:&World,stage:&str,reason:&str){
    if visual_probe(){
        eprintln!("E353_DIRECT_VISUAL_GATE frame={:?} stage={stage} reason={reason}",
            world.get_resource::<bevy::diagnostic::FrameCount>().map(|f|f.0));
    }
}
pub(super) fn current_pending_direct_scene(world:&World,play:&NativeSessionPlay,frame:LocalFrame)->bool{
    let result=(||->Result<(),&'static str>{
        let p=world.get_resource::<Pilot>().ok_or("pilot")?;
        let stream=world.get_resource::<GlobalStreamRender>().ok_or("stream")?;
        let view=world.get_resource::<WorldView>().ok_or("view")?;
        let tool=play.bridge.economy().ok_or("economy")?.selected();
        if !continuous_direct_tool(tool)||selected_local_snow_motion_owner(play).is_none()
            ||(!play.snow_ready&&!play.audio_pending_held){
            return Err("held-owner");
        }
        if !p.captured||p.frame!=frame||stream.frame()!=frame{return Err("capture-frame");}
        if view.center!=Some(p.dir)||!stream.observers_ready(){return Err("observer");}
        if !play.snow_ready&&current_local_snow_motion_prior(play,p,world.get_resource::<GlobeSnow>()).is_none(){return Err("motion-prior");}
        if play.shop||!world.get_resource::<cozy_menu::FieldState>().ok_or("book")?.is_hidden()
            ||world.get_resource::<native_interface::NativeMapFrame>().ok_or("map")?.blocks_input()
            ||world.get_resource::<fleet::Fleet>().is_none_or(|f|f.seated()||f.garage_open())
            ||world.get_resource::<cozy_menu::loading::LoadingScreen>().is_none_or(|l|l.blocks_input()||l.pending()){
            return Err("modal");
        }
        if play.object_scene_frame!=Some(frame)||play.object_stamp.is_none()
            ||play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())!=play.object_stamp
            ||play.bridge.guest_session()!=play.object_guest_session{return Err("object-publication");}
        let current=if play.snow_ready{
            native_split::primary_scene_ready(&play.bridge,stream)&&stream.visible_earth_at(world,p.dir)
        }else{native_loading::pending_snow_motion_pair(world,play,p,stream)};
        if !current{return Err("retained-pair");}
        if !world.get_resource::<GlobalDecorBridge>().ok_or("decor")?.local_ready_current(world,p.dir,frame,24_f64.max(f64::from(tool.reach_m)+16.)){
            return Err("decor-current");
        }
        Ok(())
    })();
    if let Err(reason)=result{visual_gate(world,"pending-scene",reason);}
    result.is_ok()
}
/// A read-only pose for proof tooling. A real accepted receiver or fresh
/// current optical query is distinguished from unavailable/blocked/miss.
#[derive(Clone,Copy,Debug)]
pub(super) struct DirectVisualRead{
    pub(super) native_frame:u32,pub(super) source:u64,pub(super) selected:usize,
    pub(super) frame:LocalFrame,pub(super) held:bool,pub(super) contact:ToolContact,
    pub(super) trigger:bool,pub(super) fresh_pulse:bool,
    /// Only a genuine current late Object→Blocked/Miss transition may set
    /// this aim endpoint. It is not a receiving plane, hit, or receipt.
    pub(super) neutral_transition_target:Option<DVec3>,
}
pub(super) fn direct_visual_read(world:&World)->Option<DirectVisualRead>{
    let state=world.get_resource::<NativeVisualSession>()?;
    let read=state.direct_visual_read?;
    let play=world.get_resource::<NativeSessionPlay>()?;
    (state.active&&world.get_resource::<bevy::diagnostic::FrameCount>()?.0==read.native_frame
        &&play.bridge.source_sequence()==Some(read.source)
        &&play.bridge.economy().is_some_and(|e|e.selected_index()==read.selected)
        &&world.get_resource::<Pilot>()?.frame==read.frame).then_some(read)
}
#[derive(Clone,Copy)]
struct LateDirectAim{
    native_frame:u32,source:u64,selected:usize,world:replica::WorldIdentity,
    marks:ObjectPresentationStamp,input:ToolFrameInput,
}
/// Only a genuine held view lacking a current target needs this read-only receiver. Use
/// the existing genuine resolver (same canonical frost/first live receiver),
/// not a guessed endpoint or a cached old ray. No trigger or pulse returned.
fn pending_direct_contact(world:&World,scene:&SceneContactQuery,play:&NativeSessionPlay,input:ToolFrameInput)
    ->Option<(ToolContact,Option<ObjectFrostContact>)>{
    if !current_pending_direct_scene(world,play,input.frame){return None;}
    let eye=play.controls.presentation_camera(&play.bridge)?;
    if eye.origin_body!=input.eye||eye.forward!=input.forward||eye.up!=input.up{return None;}
    let view=world.get_resource::<WorldView>()?;let frost=play.bridge.surface()?;
    let tool=play.bridge.economy()?.selected();
    let aim=BodyHeatAim{frame:input.frame,origin:input.eye,forward:input.forward,eye_height_m:input.eye_height_m};
    Some(match resolve_heat_target(world,scene,&view.terrain,frost,tool,aim,SNOW_M).ok()?{
        HeatTarget::Ground(g)|HeatTarget::ExposedGround(g)=>{
            let sample=view.terrain.sample(g.direction)?;
            (ToolContact::Ground{contact:g,normal:sample.normal,snow_present:frost.frost_at(g.direction)?>0},None)
        }
        HeatTarget::Object(o)=>{
            let confirmed=play.bridge.confirmed_object_read()?.coverage_at(&o.site).is_some_and(|v|v>0.);
            (ToolContact::Object{point:o.live_body_point,normal:o.body_normal,confirmed},Some(o))
        }
        HeatTarget::Blocked{..}=>(ToolContact::Blocked{surface:None},None),
        HeatTarget::Miss=>(ToolContact::Miss,None),
    })
}
/// The real object presenter refreshes frame/mark evidence in PostUpdate,
/// AFTER the ordinary ToolView submission. A withheld continuous cadence
/// must therefore wait for this same-frame current publication, not retry an
/// old Update-stage ray. Update has already animated/mounted exactly once;
/// this system only installs a fresh optical endpoint before the one late
/// draw. Unknown/blocked/failed proof leaves the provisional slot empty.
fn resolve_late_pending_direct(world:&mut World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>){
    let request=world.get_resource_mut::<NativeVisualSession>().and_then(|mut s|s.late_direct_aim.take());
    let Some(request)=request else{return;};
    let focused={let mut windows=world.query_filtered::<&Window,With<PrimaryWindow>>();windows.single(world).ok().is_some_and(|w|w.focused)};
    let active={let mut cameras=world.query_filtered::<&Camera,With<GlobalCamera>>();cameras.single(world).ok().is_some_and(|c|c.is_active)};
    if !focused||!active||local_swimming(world)||!world.contains_resource::<NativeSessionPlay>(){
        visual_gate(world,"late-aim","focus-camera-hands");return;
    }
    world.resource_scope(|world,play:Mut<NativeSessionPlay>|{
        let Some(e)=play.bridge.economy() else{visual_gate(world,"late-aim","economy");return;};
        let mut input=request.input;
        if world.get_resource::<bevy::diagnostic::FrameCount>().map(|f|f.0)!=Some(request.native_frame)
            ||play.bridge.source_sequence()!=Some(request.source)||play.bridge.station_solo_world()!=Some(request.world)
            ||play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())!=Some(request.marks)
            ||e.selected_index()!=request.selected||!continuous_late_aim_allowed(&play,e.selected())
            ||!input.held||input.trigger||input.fresh_pulse||!matches!(input.contact,ToolContact::Unavailable){
            visual_gate(world,"late-aim","request-scope");return;
        }
        let Some((contact,object))=contacts.get(world).ok().and_then(|scene|pending_direct_contact(world,&scene,&play,input)) else{
            visual_gate(world,"late-aim","no-current-receiver");return;
        };
        input.contact=contact;
        if !global_tool_presentation::resolve_late_continuous_tool(world,e,input){
            visual_gate(world,"late-aim","renderer-rejected");return;
        }
        let candidate=object.and_then(|hit|DirectObjectCandidate::new(world,&play,input,e.selected_index(),hit,None));
        if let Some(mut state)=world.get_resource_mut::<NativeVisualSession>(){
            // The late read is optical only. Never feed an impact, heat/light
            // observation or confirmed pulse from this fallback.
            state.prepared=None;state.prepared_ground=false;
            state.direct_object_prepared=candidate;
            if let Some(read)=state.direct_visual_read.as_mut(){
                read.contact=contact;read.trigger=false;read.fresh_pulse=false;
            }
        }
        if visual_probe(){eprintln!("E353_DIRECT_VISUAL_GATE frame={} stage=late-aim reason=resolved contact={contact:?}",request.native_frame);}
    });
}
/// Actual selected catalog, confirmed post-dispatch camera and current target.
/// No second tool pulse clock, contact authority or borrowed receipt.
pub(super) fn record_tool(world:&mut World,play:&NativeSessionPlay,tick:&ControlsTick,input:ControlFrame,frame:LocalFrame,ready:bool) {
    water_rings::record(world,play,tick,input,frame,ready);
    tracks::record(world,play,tick,input,frame,ready);
    let Some(active)=world.get_resource::<NativeVisualSession>().map(|state|state.active) else{return;};
    // One actual post-dispatch remote event stream, independent of the
    // observing player's local held/tool mount. Re-prove it in PostUpdate.
    if active {
        remote_breath::record(world,play,tick);
        remote_tool_fx::record(world,play,tick,ready);
        if input.simulation_paused||!input.local.controls_enabled||input.local.shop_open {
            remote_breath::suspend_frame(world);
            remote_tool_fx::suspend_frame(world);
        }
    }
    // Check the actual confirmed local body even when the ordinary tool
    // scene/readiness gate is closed. No old direct tail survives swimming.
    if tick.hud.confirmed_local_pose.is_some_and(|body|native_swim::occupied_hands(world,&body)) {
        let observed=if active&&play.bridge.role()==SessionRole::Guest{swim_direct_frontier(play,tick)}else{None};
        let mut state=world.resource_mut::<NativeVisualSession>();
        discard_local_swim_tool(&mut state);
        if let Some((binding,command))=observed.filter(|(binding,command)|state.guest_frontier.is_none_or(|(old,n)|old!=*binding||*command>n)){
            state.guest_frontier=Some((binding,command));
        }
        return;
    }
    if !active||!ready||input.simulation_paused||!input.local.controls_enabled||input.local.shop_open
        || play.fatal_visual||tick.session.authority_fault.is_some()||play.bridge.fault().is_some() {
        if input.simulation_paused||!input.local.controls_enabled||input.local.shop_open||play.fatal_visual||play.bridge.fault().is_some(){
            let mut state=world.resource_mut::<NativeVisualSession>();state.guest_pending=None;state.guest_tail=None;state.guest_object_tail=None;
        }
        return;
    }
    let economy=play.bridge.economy();
    // Guest owns no selected economy/tool. Only its actual current frozen
    // initial policy and genuine confirmed foot camera permit an idle mount.
    let guest_mode=if economy.is_none(){local_guest_tool(play).map(|(mode,_)|mode)}else{None};
    let guest_idle=guest_mode.is_some();
    if economy.is_none()&&!guest_idle{return;}
    let Some(body)=tick.hud.confirmed_local_pose else{return;};
    let eye=global_coop_adapter::body_pose_camera(&body);
    let view=world.resource::<WorldView>();
    let foot=DVec3::from_array(body.foot_body);
    let Some(dir)=foot.try_normalize() else{return;};
    let Some(frost)=play.bridge.surface() else{return;};
    let clearance=(eye.origin_body.length()-foot.length()-SNOW_M*f64::from(frost.frost_at(dir).unwrap_or(255))/255.).max(0.) as f32;
    let industry=world.get_resource::<native_industry_scene::IndustryPresentation>();
    let robots=world.get_resource::<native_robots::RobotPresentation>();
    let eye_height=global_session_bridge::standing_scene_eye_height(&view.terrain,&view.support,&body,
        play.bridge.runtime().settings().stand_body_m,|p,_|view.woody.iter().any(|q|arc(*q,p.normalize())<0.55)
            ||industry.is_some_and(|v|v.blocks_ground(p,0.30))||robots.is_some_and(|v|v.blocks_ground(p,0.30)));
    let mut trigger=false;
    let mut fresh=false;
    let mut contact=ToolContact::Unavailable;
    let mut host_object_revision=None;let mut object_hit=None;
    // Solo's existing exact direct scene and receipt still own presentation.
    if let (SessionFrameAuthority::Solo(r),Some(scene))=(&tick.session.authority,tick.solo_scene.as_ref()) {
        let same_tick_direct=scene.completed_configured_pulses==0;
        trigger=same_tick_direct&&scene.consumed_pulses>0;
        contact=match scene.target {
            Some(global_session_bridge::SessionHeatTarget::Ground(g)|global_session_bridge::SessionHeatTarget::ExposedGround(g))=>{
                fresh=same_tick_direct&&r.heat.receipts.iter().any(|r|r.delta.newly_thawed_m2>0.&&arc(g.direction,r.contact.direction)<0.05);
                match view.terrain.sample(g.direction) {
                    Some(sample)=>ToolContact::Ground {contact:g,normal:sample.normal,
                        snow_present:fresh||frost.frost_at(g.direction).is_some_and(|v|v>0)},
                    None=>ToolContact::Unavailable,
                }
            }
            Some(global_session_bridge::SessionHeatTarget::Object(o))=>{
                object_hit=Some(o);
                fresh=same_tick_direct&&scene.consumed_pulses>0&&r.heat.rejected.is_none()&&scene.object_outcomes.iter().any(|r|r.changed&&matches!(r.outcome,
                    ObjectContactOutcome::Object(g) if g.geometry==o.geometry&&g.site.id==o.site.id&&g.site.surface==o.site.surface
                        &&g.site.object_point_m.distance(o.site.object_point_m)<0.025));
                ToolContact::Object {point:o.live_body_point,normal:o.body_normal,confirmed:fresh||play.bridge.confirmed_object_read()
                    .and_then(|m|m.coverage_at(&o.site)).is_some_and(|v|v>0.)}
            }
            Some(global_session_bridge::SessionHeatTarget::Blocked{..})=>ToolContact::Blocked {surface:None}, // no second picking query
            Some(global_session_bridge::SessionHeatTarget::Miss)=>ToolContact::Miss,
            None=>ToolContact::Unavailable,
        };
    }
    // Actual local Host optical target from the same existing trusted
    // routed scene, independently of any optional remote observer. Only the
    // matched local action and its exact canonical receipt may add a trigger
    // or positive change. Earlier Guest receipts and later due work never
    // become the local selected tool's event.
    if let (SessionFrameAuthority::Host{network,..},Some(e),Some(read))=(&tick.session.authority,economy,tick.session.host_local_direct){
        if matches!(&e.selected().effect,preview_economy::ForestHeatEffect::Direct)&&read.tool_index==e.selected_index()
            &&read.binding.peer==preview_coop::HOST_PEER&&play.bridge.network_world()==Some(read.binding.world)
            &&read.camera==eye&&input.local.heat_held{
            let accepted=network.local_action.as_ref().and_then(|r|r.as_ref().ok()).filter(|a|
                a.initiating_peer==preview_coop::HOST_PEER&&a.tool_index==Some(read.tool_index)
                    &&!a.accepted_configured&&a.denial.is_none()&&a.send_failure.is_none())
                .and_then(|a|a.delta.as_deref().filter(|d|d.world==read.binding.world&&d.accepted.peer==read.binding.peer
                    &&d.accepted.session==read.binding.session&&d.accepted.sequence>0&&d.sequence>0
                    &&play.bridge.source_sequence().is_some_and(|s|d.sequence<=s)).map(|d|(a,d)));
            contact=match read.target{
                global_session_bridge::SessionHeatTarget::Ground(g) if network.host_contact==Some(g)=>{
                    // A later actual configured due on the same receiver
                    // tile can invalidate the optical point. Unrelated due
                    // work on a different tile no longer blanks this tool.
                    let receiver_tile=frost.cell_at(g.direction).map(|c|thaw::FrostTileKey{face:c.face,x:c.x/frost.tile_edge(),y:c.y/frost.tile_edge()});
                    let receiver_still_known=receiver_tile.is_some_and(|key|network.configured_due_actions.iter().all(|due|
                        due.delta.as_deref().is_some_and(|d|d.frost.changed_tiles.binary_search_by_key(&key,|t|t.key).is_err())));
                    if receiver_still_known{
                        trigger=accepted.is_some_and(|(a,_)|!a.accepted_object);
                        fresh=accepted.is_some_and(|(a,d)|!a.accepted_object&&a.credited_m2.is_finite()&&a.credited_m2>0.&&d.frost.newly_thawed_m2>0.);
                        match view.terrain.sample(g.direction){
                            Some(sample)=>ToolContact::Ground{contact:g,normal:sample.normal,
                                snow_present:fresh||frost.frost_at(g.direction).is_some_and(|v|v>0)},
                            None=>{trigger=false;fresh=false;ToolContact::Unavailable},
                        }
                    }else{ToolContact::Unavailable}
                }
                global_session_bridge::SessionHeatTarget::Object(o)=>{
                    let revision=play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp()).map(|m|m.revision);
                    if revision.is_some()&&revision==read.object_revision{
                        trigger=accepted.is_some_and(|(a,d)|a.accepted_object&&a.credited_m2==0.&&a.credited_euros==0.
                            &&d.frost.newly_thawed_m2==0.&&d.frost.changed_cells==0&&d.frost.changed_tiles.is_empty());
                        object_hit=Some(o);
                        fresh=trigger&&accepted.is_some_and(|(a,_)|a.object_changed);
                        host_object_revision=revision;
                        ToolContact::Object{point:o.live_body_point,normal:o.body_normal,confirmed:fresh||play.bridge.confirmed_object_read()
                            .and_then(|m|m.coverage_at(&o.site)).is_some_and(|v|v>0.)}
                    }else{ToolContact::Unavailable}
                }
                global_session_bridge::SessionHeatTarget::ExposedGround(g)=>match view.terrain.sample(g.direction){
                    Some(sample) if frost.frost_at(g.direction)==Some(0)=>ToolContact::Ground{contact:g,normal:sample.normal,snow_present:false},
                    _=>ToolContact::Unavailable,
                },
                global_session_bridge::SessionHeatTarget::Miss=>ToolContact::Miss,
                global_session_bridge::SessionHeatTarget::Blocked{..}=>ToolContact::Blocked{surface:None},
                _=>ToolContact::Unavailable,
            };
        }
    }
    let configured=economy.is_some_and(|e|matches!(&e.selected().effect,preview_economy::ForestHeatEffect::Configured(_)))
        ||matches!(guest_mode,Some(GuestToolMode::V10Configured(_)));
    // Real configured launches/impacts are painted only from the accepted
    // event batch. This existing mount remains equipped, idle and visible.
    if configured {trigger=false;fresh=false;contact=ToolContact::Unavailable;}
    let frame_input=ToolFrameInput {frame,eye:eye.origin_body,forward:eye.forward,up:eye.up,
        eye_height_m:eye_height,clearance_m:clearance,controls_enabled:true,shop_open:false,driving:false,
        held:!guest_idle&&!configured&&(input.local.heat_held
            ||economy.is_some_and(|e|continuous_direct_visual_held(play,e.selected()))),
        trigger,fresh_pulse:fresh,contact};
    let guest_decision=match guest_mode{
        Some(mode@GuestToolMode::V8) if play.bridge.guest_action_v8_status().1=>tick.received_guest_action_decisions().filter_map(|(binding,d)|{
            let ActionOutcome::Accepted{ray,contact}=d.outcome else{return None;};
            (guest_binding_current(play,mode,binding,d.source_sequence)&&guest_ray_matches(ray,eye.origin_body,eye.forward)).then_some(GuestActionCandidate{
                binding,mode,source:d.source_sequence,command:d.command_sequence,ray,contact,seen:Instant::now()})
        }).max_by_key(|p|p.command),
        Some(mode@GuestToolMode::V9(equipment))=>tick.received_guest_equipment_actions().filter_map(|(binding,d)|{
            let EquipmentActionOutcome::Accepted{ray,contact}=d.outcome else{return None;};
            (d.equipped==equipment&&guest_binding_current(play,mode,binding,d.source_sequence)&&guest_ray_matches(ray,eye.origin_body,eye.forward)).then_some(GuestActionCandidate{
                binding,mode,source:d.source_sequence,command:d.command_sequence,ray,contact,seen:Instant::now()})
        }).max_by_key(|p|p.command),
        _=>None,
    };
    let direct_object=if frame_input.held&&matches!(frame_input.contact,ToolContact::Object{..}){
        economy.and_then(|e|DirectObjectCandidate::new(world,play,frame_input,e.selected_index(),object_hit?,None))
    }else{None};
    let mut state=world.resource_mut::<NativeVisualSession>();
    state.direct_object_input=direct_object;
    if let Some(decision)=guest_decision.filter(|d|state.guest_frontier.is_none_or(|(old,command)|old!=d.binding||d.command>command)){
        state.guest_frontier=Some((decision.binding,decision.command));state.guest_pending=Some(decision);
    }
    state.host_direct_source=(play.bridge.role()==SessionRole::Host&&matches!(contact,ToolContact::Ground{..}))
        .then(||play.bridge.source_sequence()).flatten();
    state.host_direct_object_revision=host_object_revision;
    state.tool_input=Some(frame_input);
}
/// Re-read the same real local contact resolver only for an accepted fresh V8/V9
/// pulse. The post-thaw receiver may have receded; compare the old authority
/// endpoint and actual current ray/normal, never draw a guessed ray through
/// debris. Positive paid/mark change is separately required for impact/hiss.
fn resolve_guest_presentation(world:&World,scene:&SceneContactQuery,play:&NativeSessionPlay,tool:&preview_economy::ForestTool,
    input:ToolFrameInput,candidate:GuestActionCandidate)->Option<(GuestPresented,ToolContact)>{
    let(ray,contact)=(candidate.ray,candidate.contact);
    let pilot=world.get_resource::<Pilot>()?;let stream=world.get_resource::<GlobalStreamRender>()?;
    let view=world.get_resource::<WorldView>()?;
    let marks=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    let stamp=GuestActionStamp{binding:candidate.binding,mode:candidate.mode,source:candidate.source,marks,frame:input.frame,
        eye:input.eye,forward:input.forward};
    if candidate.seen.elapsed()>GUEST_PRESENT_AGE||!guest_stamp_current(stamp,play,pilot,stream,view)
        ||!guest_ray_matches(ray,input.eye,input.forward)
        ||!world.get_resource::<GlobalDecorBridge>()?.local_ready_current(world,pilot.dir,pilot.frame,24_f64.max(f64::from(tool.reach_m)+16.)){return None;}
    if matches!(contact,ActionContact::Object{revision,..} if revision!=marks.revision){return None;}
    let target=resolve_heat_target(world,scene,&view.terrain,play.bridge.surface()?,tool,BodyHeatAim{
        frame:input.frame,origin:input.eye,forward:input.forward,eye_height_m:input.eye_height_m},SNOW_M).ok()?;
    let mut changed=false;let mut object=None;
    let mapped=match (contact,target){
        (ActionContact::NoContact(DirectNoContact::Miss),HeatTarget::Miss)=>ToolContact::Miss,
        // The Host actually accepted an exposed-ground activation. The SAME
        // current trusted ray now finds actual exposed earth; clip only the
        // neutral source there. No received endpoint or positive impact is
        // invented, even if a different local surface lies along the view.
        (ActionContact::NoContact(DirectNoContact::ExposedGround),HeatTarget::ExposedGround(g))=>
            ToolContact::Ground{contact:g,normal:view.terrain.sample(g.direction)?.normal,snow_present:false},
        (ActionContact::NoContact(_),_)=>ToolContact::Blocked{surface:None},
        (ActionContact::Ground{point_body,normal_body,changed:paid},HeatTarget::Ground(g)|HeatTarget::ExposedGround(g))=>{
            let prior=DVec3::from_array(point_body);
            let sample=view.terrain.sample(g.direction)?;
            if g.point.distance(prior)<=SNOW_M+0.03&&arc(g.direction,prior.normalize())<=0.10
                &&sample.normal.dot(DVec3::from_array(normal_body))>=0.95 {
                // A receded or adjacent current receiver may keep the neutral
                // primary breath stroke, never inherit the old paid impact.
                changed=paid&&g.point.distance(prior)<=0.002&&sample.normal.dot(DVec3::from_array(normal_body))>=0.9995;
                ToolContact::Ground{contact:g,normal:sample.normal,snow_present:changed||play.bridge.surface()?.frost_at(g.direction)?>0}
            }else{ToolContact::Unavailable}
        }
        (ActionContact::Object{point_body,normal_body,changed:marked,..},HeatTarget::Object(o))
            if o.live_body_point.distance(DVec3::from_array(point_body))<=0.025
                &&o.body_normal.dot(DVec3::from_array(normal_body))>=0.98=>{
            changed=marked&&o.live_body_point.distance(DVec3::from_array(point_body))<=0.002
                &&o.body_normal.dot(DVec3::from_array(normal_body))>=0.9995;
            let index=match candidate.mode{GuestToolMode::V8=>0,GuestToolMode::V9(eq)=>usize::from(eq.index),_=>return None};
            object=DirectObjectCandidate::new(world,play,input,index,o,Some(stamp));
            ToolContact::Object{point:o.live_body_point,normal:o.body_normal,confirmed:changed||play.bridge.confirmed_object_read()?.coverage_at(&o.site).is_some_and(|v|v>0.)}
        }
        _=>ToolContact::Unavailable, // genuine action sound, but no stale receiving effects
    };
    Some((GuestPresented{stamp,command:candidate.command,changed,object},mapped))
}
fn submit_tool(world:&mut World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>) {
    // Same selected owner before the one ordinary or late tool paint draw.
    sync_paint_profile(world);
    let reduced=world.resource::<cozy_menu::FieldState>().quiet;
    global_tool_presentation::set_reduced_motion(world,reduced);
    world.resource_scope(|world,mut state:Mut<NativeVisualSession>| {
        state.prepared=None;state.prepared_ground=false;state.guest_presented=None;state.direct_object_prepared=None;
        let swimmer=local_swimming(world);
        if swimmer{discard_local_swim_tool(&mut state);}
        let visible=!swimmer&&world.resource::<cozy_menu::FieldState>().is_hidden()&&!world.resource::<native_interface::NativeMapFrame>().blocks_input()
            && world.get_resource::<fleet::Fleet>().is_none_or(|f|!f.seated()&&!f.garage_open());
        let guest_focused={let mut windows=world.query_filtered::<&Window,With<PrimaryWindow>>();windows.single(world).ok().is_some_and(|w|w.focused)};
        if !visible||!guest_focused||state.guest_pending.is_some_and(|p|p.seen.elapsed()>GUEST_PRESENT_AGE){state.guest_pending=None;}
        if !visible||!guest_focused{state.guest_object_tail=None;}
        let direct_object=state.direct_object_input.take();
        let input=state.tool_input.take().filter(|_|visible&&state.active);
        let host_source=state.host_direct_source.take();let host_object_revision=state.host_direct_object_revision.take();
        if let Some(mut input)=input.filter(|_|world.contains_resource::<NativeSessionPlay>()) {
            world.resource_scope(|world,play:Mut<NativeSessionPlay>| {
                if let Some(e)=play.bridge.economy() {
                    // Another actual owner work/receipt later this frame may
                    // change the receiving ground. Do not retain our old hit.
                    if play.bridge.role()==SessionRole::Host&&matches!(input.contact,ToolContact::Ground{..})
                        &&(host_source.is_none()||host_source!=play.bridge.source_sequence()){
                        input.contact=ToolContact::Unavailable;input.fresh_pulse=false;input.trigger=false;
                    }
                    if play.bridge.role()==SessionRole::Host&&matches!(input.contact,ToolContact::Object{..})
                        &&(host_object_revision.is_none()||play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp()).map(|m|m.revision)!=host_object_revision){
                        input.contact=ToolContact::Unavailable;input.fresh_pulse=false;input.trigger=false;
                    }
                    // The true selected local held intent may survive
                    // canonical visual debt. Its missing target is resolved
                    // only after the actual current object frame publication
                    // in PostUpdate; no stale Update-stage receiver may
                    // become a free ray or impact.
                    let late_request=(guest_focused&&input.held&&continuous_late_aim_allowed(&play,e.selected())
                        &&matches!(input.contact,ToolContact::Unavailable)&&!input.trigger&&!input.fresh_pulse).then(||{
                        Some(LateDirectAim{native_frame:world.get_resource::<bevy::diagnostic::FrameCount>()?.0,
                            source:play.bridge.source_sequence()?,selected:e.selected_index(),world:play.bridge.station_solo_world()?,
                            marks:play.bridge.confirmed_object_read()?.presentation_stamp()?,input})
                    }).flatten();
                    state.prepared=global_tool_presentation::prepare_tool_view(e,input);
                    state.prepared_ground=state.prepared.is_some()&&matches!(input.contact,ToolContact::Ground{..});
                    let object=matches!(input.contact,ToolContact::Object{..});
                    if object&&state.prepared.as_ref().is_some_and(|p|p.surface.is_some()){state.direct_object_prepared=direct_object;}
                    world.resource_scope(|world,mut tracking:Mut<GlobalToolFrame>| {
                        let mut view=world.resource_mut::<ToolView>();
                        let submitted=if play.bridge.role()==SessionRole::Host{global_tool_presentation::submit_host_local_tool_view(&mut tracking,&mut view,e,input)}
                            else{global_tool_presentation::submit_tool_view(&mut tracking,&mut view,e,input)};
                        if submitted&&object{global_tool_presentation::mark_native_object_receiver(&mut view);}
                        if submitted&&late_request.is_some(){
                            global_tool_presentation::mark_native_late_continuous(&mut view);
                            state.late_direct_aim=late_request;
                        }
                        if submitted&&play.bridge.role()==SessionRole::Solo
                            &&matches!(&e.selected().effect,preview_economy::ForestHeatEffect::Direct){
                            state.direct_visual_read=world.get_resource::<bevy::diagnostic::FrameCount>()
                                .zip(play.bridge.source_sequence()).map(|(f,source)|DirectVisualRead{
                                native_frame:f.0,source,selected:e.selected_index(),frame:input.frame,held:input.held,
                                contact:input.contact,trigger:input.trigger,fresh_pulse:input.fresh_pulse,neutral_transition_target:None});
                        }
                    });
                }else if play.guest_camera_frame==Some(input.frame)&&!play.fatal_visual&&play.snow_ready&&play.history_ready
                    &&world.resource::<WorldView>().center==Some(world.resource::<Pilot>().dir) {
                    if let Some((mode,tool))=local_guest_tool(&play){
                        let tail_current=state.guest_tail.is_some_and(|stamp|stamp.mode==mode&&guest_stamp_current(stamp,&play,world.resource::<Pilot>(),world.resource::<GlobalStreamRender>(),world.resource::<WorldView>()));
                        if !tail_current{state.guest_object_tail=None;if state.guest_tail.take().is_some(){global_tool_presentation::cancel_guest_action_tail(&mut world.resource_mut::<GlobalToolFrame>());}}
                        if state.guest_pending.is_some_and(|p|p.mode!=mode||!guest_binding_current(&play,p.mode,p.binding,p.source)){state.guest_pending=None;}
                        // V10 high tools cannot consume any direct-contact tail.
                        let accepted=state.guest_pending.filter(|_|guest_focused&&!matches!(mode,GuestToolMode::V10Configured(_))).and_then(|candidate|{
                            let scene=contacts.get(world).ok()?;resolve_guest_presentation(world,&scene,&play,tool,input,candidate)
                        });
                        if let Some((accepted,contact))=accepted{
                            state.guest_pending=None;
                            state.prepared=match mode{
                                GuestToolMode::V8=>global_tool_presentation::prepare_guest_action_view(tool,input,accepted.command,contact,accepted.changed),
                                GuestToolMode::V9(eq)=>global_tool_presentation::prepare_guest_equipment_action_view(tool,usize::from(eq.index),eq.generation,input,accepted.command,contact,accepted.changed),
                                GuestToolMode::V10Configured(_)=>None,
                            };
                            // Even an accepted dry/blocked cue has no surface;
                            // actual Steam/impact is tied to the prepared pulse.
                            if state.prepared.as_ref().is_some_and(|p|p.sample.equipped){
                                let mut accepted=accepted;accepted.changed&=state.prepared.as_ref().is_some_and(|p|p.sample.pulse&&p.surface.is_some());
                                state.guest_presented=Some(accepted);state.guest_tail=Some(accepted.stamp);
                                let object=matches!(contact,ToolContact::Object{..});
                                state.guest_object_tail=if object&&state.prepared.as_ref().is_some_and(|p|p.surface.is_some()){accepted.object}else{None};
                                state.direct_object_prepared=state.guest_object_tail;
                                state.prepared_ground=matches!(contact,ToolContact::Ground{..});
                                world.resource_scope(|world,mut tracking:Mut<GlobalToolFrame>|{
                                    let mut view=world.resource_mut::<ToolView>();
                                    let submitted=match mode{
                                        GuestToolMode::V8=>global_tool_presentation::submit_guest_action_view(&mut tracking,&mut view,tool,input,accepted.command,contact,accepted.changed),
                                        GuestToolMode::V9(eq)=>global_tool_presentation::submit_guest_equipment_action_view(&mut tracking,&mut view,tool,usize::from(eq.index),eq.generation,input,accepted.command,contact,accepted.changed),
                                        GuestToolMode::V10Configured(_)=>false,
                                    };
                                    if submitted&&object{global_tool_presentation::mark_native_object_receiver(&mut view);}
                                });
                            }else{state.guest_object_tail=None;}
                        }else{
                            // Only the existing same-scope Guest release may
                            // offer its old actual candidate for a fresh late
                            // current geometry query. No pulse/trigger replay.
                            if tail_current&&guest_focused{state.direct_object_prepared=state.guest_object_tail.filter(|o|o.guest_stamp==state.guest_tail);}
                            state.prepared=match mode{
                                GuestToolMode::V8=>global_tool_presentation::prepare_guest_idle_view(tool,input),
                                GuestToolMode::V9(eq)=>global_tool_presentation::prepare_guest_equipment_idle_view(tool,usize::from(eq.index),eq.generation,input),
                                GuestToolMode::V10Configured(eq)=>global_tool_presentation::prepare_guest_configured_idle_view(tool,usize::from(eq.index),eq.generation,input),
                            };
                            world.resource_scope(|world,mut tracking:Mut<GlobalToolFrame>| {
                                let mut view=world.resource_mut::<ToolView>();
                                let _=match mode{
                                    GuestToolMode::V8=>global_tool_presentation::submit_guest_idle_view(&mut tracking,&mut view,tool,input),
                                    GuestToolMode::V9(eq)=>global_tool_presentation::submit_guest_equipment_idle_view(&mut tracking,&mut view,tool,usize::from(eq.index),eq.generation,input),
                                    GuestToolMode::V10Configured(eq)=>global_tool_presentation::submit_guest_configured_idle_view(&mut tracking,&mut view,tool,usize::from(eq.index),eq.generation,input),
                                };
                            });
                        }
                    }
                }
            });
        }
        if state.prepared.is_none() {
            state.guest_tail=None;state.guest_object_tail=None;state.direct_object_prepared=None;
            *world.resource_mut::<ToolView>()=ToolView::default();
            *world.resource_mut::<GlobalToolFrame>()=GlobalToolFrame::default();
        }
    });
}
/// Actual currently propagated native observer/scene; the local player
/// need not have an equipped tool (a genuine remote effect may be visible).
fn current_heat_frame(world:&mut World)->Option<(LocalFrame,DVec3,HeatQuality,bool)>{
    let focused={let mut windows=world.query_filtered::<&Window,With<PrimaryWindow>>();windows.single(world).ok().is_some_and(|w|w.focused)};
    if !focused{return None;}
    let eye={let mut cameras=world.query_filtered::<(&Camera,&GlobalTransform),With<GlobalCamera>>();
        cameras.single(world).ok().filter(|(cam,_)|cam.is_active).map(|(_,t)|t.translation()).filter(|p|p.is_finite())?};
    let play=world.get_resource::<NativeSessionPlay>()?;let p=world.get_resource::<Pilot>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;let view=world.get_resource::<WorldView>()?;
    let book=world.get_resource::<cozy_menu::FieldState>()?;
    let marks=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    if play.shop||play.fatal_visual||!play.history_ready||!play.snow_ready||play.bridge.fault().is_some()||play.bridge.surface().is_none()
        ||play.object_stamp!=Some(marks)||play.object_scene_frame!=Some(p.frame)||play.bridge.guest_session()!=play.object_guest_session
        ||stream.frame()!=p.frame||!stream.observers_ready()||view.center!=Some(p.dir)||!book.is_hidden()
        ||world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.blocks_input())
        ||play.bridge.role()==SessionRole::Guest&&play.guest_camera_frame!=Some(p.frame){return None;}
    let observer=p.frame.local_to_body(eye.as_dvec3());if !observer.is_finite(){return None;}
    let quality=match world.get_resource::<NativeVisualRig>()?.options.quality {CozyQuality::Low=>HeatQuality::Low,CozyQuality::Balanced=>HeatQuality::Medium,CozyQuality::High=>HeatQuality::High};
    Some((p.frame,observer,quality,book.quiet))
}
fn heat_submit(world:&mut World) {
    heat_shimmer::clear_pending(world);
    let scene=current_heat_frame(world);
    world.resource_scope(|world,mut state:Mut<NativeVisualSession>| {
        let prepared=state.prepared.take();let direct_ground=std::mem::take(&mut state.prepared_ground);
        state.direct_object_heat=None;
        let Some((frame,observer,quality,reduce_flashes))=scene.filter(|_|state.active&&state.generation>0)else{
            state.mounted_id=None;*world.resource_mut::<HeatLightFrame>()=HeatLightFrame::default();return;
        };
        let generation=state.generation;
        // Exactly one begin, including an otherwise idle/unequipped local
        // observer. The actual fieldbook reduced setting keeps its existing
        // one-lamp/no-flicker safeguard; ordinary quality may use up to 4.
        world.resource_mut::<HeatLightFrame>().begin(generation,frame,observer,quality,reduce_flashes);
        let Some(prepared)=prepared.filter(|p|p.sample.equipped)else{state.mounted_id=None;return;};
        let id=prepared.sample.id;
        if state.mounted_id!=Some(id){let Some(next)=state.mount_generation.checked_add(1)else{return;};state.mount_generation=next;state.mounted_id=Some(id);}
        // Configured selection is only an idle original mount in this
        // adapter. Its genuine existing configured producer supplies actor1
        // instead, not a duplicate inert observation or guessed heat.
        if !transport::EQUIPMENT_IDS[..transport::DIRECT_COUNT].contains(&id){return;}
        let mounted=*world.resource::<MountedToolRead>();
        let current=mounted.id==Some(id)&&mounted.frame==Some(frame)&&mounted.outlet_local.is_some()
            &&(id=="atem"||global_tool_presentation::actual_mounted_root(world,id).is_some());
        // Own Guest source/ground proof requires the actual same confirmed
        // authenticated V8/V9 action/tail, not its idle mount or held input.
        let guest_direct_current=world.get_resource::<NativeSessionPlay>().is_some_and(|play|play.bridge.role()==SessionRole::Guest
            &&state.guest_tail.is_some_and(|stamp|!matches!(stamp.mode,GuestToolMode::V10Configured(_))
                &&guest_stamp_current(stamp,play,world.resource::<Pilot>(),world.resource::<GlobalStreamRender>(),world.resource::<WorldView>())));
        let proof=if current{state.heat_volume.prove(world,generation,frame,&prepared,mounted,direct_ground,guest_direct_current)}
            else{heat_volume::OpenHeatVolumes::default()};
        let owner=HeatOwner {actor:1,mount:state.mount_generation};
        let submitted=HeatObservation::from_tool(owner,&prepared,frame,current.then_some(mounted.outlet_local).flatten(),
            if current{mounted.opacity}else{0.},proof.source_open,proof.contact_open)
            .is_some_and(|obs|world.resource_mut::<HeatLightFrame>().submit(obs));
        if submitted&&current&&state.direct_object_prepared.is_some()&&!direct_ground&&matches!(prepared.sample.aim,global_tool_presentation::Aim::Contact(_))
            &&prepared.surface.is_some(){state.direct_object_heat=Some(owner);}
        if submitted&&quality==HeatQuality::High&&current{heat_shimmer::record(world,generation,owner,frame,mounted,proof.source_region);}
    });
}
fn submit_presented_effect_lights(world:&mut World){
    // Take even if the frame/scene is unavailable: no hidden candidate can
    // be replayed. Each real producer offers only its bounded one actor.
    let requests=[native_configured_fx::take_effect_light(world),remote_tool_fx::take_effect_light(world)];
    for request in requests.into_iter().flatten(){
        if !world.get_resource::<NativeVisualSession>().is_some_and(|s|s.active&&s.generation>0){continue;}
        // Original remote mount reader needs NativeVisualSession installed.
        // Only this noncloneable actual proof enters the one cache scope.
        let Some(verified)=request.verify_original_scope(world)else{continue;};
        let observation=world.resource_scope(|w,mut state:Mut<NativeVisualSession>|{
            let generation=state.generation;state.heat_volume.prove_effect_light(w,generation,verified)
        });
        if let Some(obs)=observation{world.resource_mut::<HeatLightFrame>().submit(obs);}
    }
}
/// Only a real still-current accepted remote candidate (V11, V9/V10 or
/// V13 in its distinct actual direction) moves the existing shared paint
/// draw later. Host/local configured producers still run in Update.
pub(super) fn remote_tools_want_late(world:&World)->bool{remote_breath::wants_late(world)||remote_tool_fx::wants_late(world)}
fn present_remote_breath(world:&mut World){
    // V11 and V13 can coexist, but an actually current non-Hauch Host
    // selection must never retain an older Hauch cloud/voice. Conversely
    // absent/None V13 equipment grants no other prop or optical effect. If
    // independent optional packets arrive out of order, decline old media;
    // V11 alone (no V13 lease) keeps its exact existing behavior.
    if world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.role()==SessionRole::Guest
        &&p.bridge.remote_host_tool_stamp().is_some_and(|(_,s)|s.equipment().is_some())){
        remote_breath::suspend_frame(world);
    }
    // The original avatar reader requires NativeVisualSession to be present
    // in the World. Scope its one cache ONLY inside the neutral volume proof,
    // after the exact current visible original scarf has been witnessed.
    remote_breath::present_late(world,|w,frame,center,radius|{
        if !w.get_resource::<NativeVisualSession>().is_some_and(|s|s.active){return false;}
        w.resource_scope(|w,mut state:Mut<NativeVisualSession>|{
            let generation=state.generation;
            state.heat_volume.prove_neutral(w,generation,frame,center,radius)
        })
    });
}
/// A small genuine muzzle-origin first-contact trace for the fallback
/// neutral plume only. The actual canonical ground and live scene picker
/// arbitrate the same local ray; an unknown/error/embedded origin has no
/// optical endpoint. Never reuse the eye's ray distance from a different
/// outlet, or lend a ground/object interaction any authority.
fn current_clear_muzzle_end(world:&World,scene:&SceneContactQuery,terrain:&ForestTerrain,
    frost:&FrostSurface,frame:LocalFrame,start:Vec3,current_target:Vec3,old_len:f32)->Option<Vec3>{
    const MARGIN:f32=0.05;
    let delta=current_target-start;
    let distance=delta.length();
    if !distance.is_finite()||!old_len.is_finite(){return None;}
    // Stay strictly short of the freshly known receiver even if the limited
    // muzzle ray itself ends before it; never past the old planned length.
    let cap=(distance-MARGIN).min(old_len).min(0.60);
    if !cap.is_finite()||cap<=0.015{return None;}
    let ray=AimRay::new(start,delta,cap)?;
    let origin=frame.local_to_body(ray.origin().as_dvec3());
    let direction=frame.local_to_body(ray.direction().as_dvec3())-frame.origin_body();
    let ground=global_heat::first_ground_contact_checked(terrain,frost,SNOW_M,origin,direction,
        f64::from(ray.reach_m()),None).ok()?;
    let witness=ground.map_or(global_object_frost::GroundWitness::Miss,|g|
        global_object_frost::GroundWitness::Hit{distance_m:g.distance_m,body_point:g.point});
    let outcome=global_object_frost::resolve_object_contact(world,scene,frame,ray,witness).ok()?;
    let stop=match outcome{
        ObjectContactOutcome::GroundFirst=>ground?.distance_m as f32,
        ObjectContactOutcome::SolidBlocked{distance_m}=>distance_m,
        ObjectContactOutcome::Object(o)=>o.distance_m,
        ObjectContactOutcome::Miss=>return Some(ray.point_at(cap)),
    };
    if !stop.is_finite()||stop<=MARGIN||stop>cap+0.001{return None;}
    let end=(stop-MARGIN).min(cap);
    (end>0.015).then(||ray.point_at(end))
}
/// The same actual planned original outlets from this frame, but an
/// independently current late Blocked/Miss ray. The permit owner must
/// validate these newly traced ends and can only draw a neutral transition.
fn transition_muzzle_paths(world:&World,scene:&SceneContactQuery,terrain:&ForestTerrain,
    frost:&FrostSurface,frame:LocalFrame,
    strokes:[Option<global_tool_presentation::NativeObjectStrokeRead>;2],mount:MountedToolRead,target:Option<DVec3>)
    ->([Option<global_tool_presentation::NativeObjectStrokeRead>;2],[Option<Vec3>;2],Option<Vec3>){
    let target=target.map(|p|frame.body_to_local(p).as_vec3()).filter(|p|p.is_finite());
    let pair=std::array::from_fn(|i|{
        let s=strokes[i]?;
        if i==0&&mount.outlet_local!=Some(s.tip){return None;}
        let len=s.start.distance(s.end);
        if !len.is_finite()||len<=0.015||!s.width.is_finite()||s.width<=0.{return None;}
        Some(s)
    });
    let ends=target.map_or([None;2],|target|pair.map(|stroke|stroke.and_then(|s|
        current_clear_muzzle_end(world,scene,terrain,frost,frame,s.start,target,s.start.distance(s.end)))));
    (pair,ends,target)
}
/// Only authorize the existing actual direct slot(s), using its exact
/// animated start/end/width and original current Mount outlets. No extra
/// stroke submission, camera, receiver owner, animation or heat command.
fn present_local_direct_object(world:&mut World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>){
    global_tool_presentation::authorize_native_object_strokes(world,[false;2]);
    let expects_object=visual_probe()&&direct_visual_read(world).is_some_and(|r|
        r.held&&matches!(r.contact,ToolContact::Object{..}));
    if !global_tool_presentation::late_configured_paint_enabled(world){
        if expects_object{visual_gate(world,"object","late-mode-disabled");}return;
    }
    let strokes=global_tool_presentation::native_object_strokes(world);
    if strokes.iter().all(Option::is_none){
        if expects_object{visual_gate(world,"object","no-original-stroke");}return;
    }
    let candidate={let Some(mut s)=world.get_resource_mut::<NativeVisualSession>()else{return;};
        if !s.active{return;}s.direct_object_prepared.take()};
    let Some(c)=candidate else{if expects_object{visual_gate(world,"object","no-candidate");}return;};
    let focused={let mut windows=world.query_filtered::<&Window,With<PrimaryWindow>>();windows.single(world).ok().is_some_and(|w|w.focused)};
    let camera_active={let mut cameras=world.query_filtered::<&Camera,With<GlobalCamera>>();cameras.single(world).ok().is_some_and(|cam|cam.is_active)};
    if !focused||!camera_active||local_swimming(world){
        if expects_object{visual_gate(world,"object","focus-camera-hands");}return;
    }
    let mut transition=None;
    let prepared=(||{
        let play=world.get_resource::<NativeSessionPlay>()?;let p=world.get_resource::<Pilot>()?;
        let view=world.get_resource::<WorldView>()?;let stream=world.get_resource::<GlobalStreamRender>()?;
        let mount=*world.get_resource::<MountedToolRead>()?;
        let id=*transport::EQUIPMENT_IDS.get(c.scope.index)?;
        if c.scope.index>=transport::DIRECT_COUNT||play.bridge.role()!=c.scope.role||play.bridge.source_sequence()!=Some(c.scope.source)
            ||play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())!=Some(c.scope.marks)||play.object_stamp!=Some(c.scope.marks)
            ||play.object_scene_frame!=Some(c.scope.frame)||play.bridge.guest_session()!=play.object_guest_session
            ||p.frame!=c.scope.frame||stream.frame()!=p.frame||!stream.observers_ready()||view.center!=Some(p.dir)
            ||play.shop||play.fatal_visual||!play.history_ready
            ||(!play.snow_ready&&!current_pending_direct_scene(world,play,c.scope.frame))
            ||play.bridge.fault().is_some()
            ||world.get_resource::<cozy_menu::FieldState>().is_some_and(|v|!v.is_hidden())
            ||world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.blocks_input())
            ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open())
            ||mount.id!=Some(id)||mount.frame!=Some(c.scope.frame)||mount.outlet_local.is_none()
            ||c.scope.index!=0&&global_tool_presentation::actual_mounted_root(world,id).is_none(){
            if expects_object{visual_gate(world,"object","scope-frame-mount");}return None;
        }
        let body=play.controls.presentation_camera(&play.bridge)?;
        if body.origin_body.distance(c.aim.origin)>0.002||body.forward.dot(c.aim.forward)<0.99995{
            if expects_object{visual_gate(world,"object","current-camera-mismatch");}return None;
        }
        let tool=if let Some(stamp)=c.guest_stamp{
            if !guest_stamp_current(stamp,play,p,stream,view){return None;}
            local_guest_tool(play).filter(|(mode,_)|*mode==stamp.mode).map(|(_,tool)|tool)?
        }else{
            let economy=play.bridge.economy()?;
            let identity=if play.bridge.role()==SessionRole::Solo{play.bridge.extended_world_identity()}else{play.bridge.network_world()};
            if economy.selected_index()!=c.scope.index||identity!=c.scope.world{return None;}economy.selected()
        };
        if !tool.supported||tool.id!=id||!matches!(&tool.effect,preview_economy::ForestHeatEffect::Direct)
            ||!world.get_resource::<GlobalDecorBridge>()?.local_ready_current(world,p.dir,p.frame,24_f64.max(f64::from(tool.reach_m)+16.)){
            if expects_object{visual_gate(world,"object","selected-tool-decor");}return None;
        }
        // One current read-only first receiver for both actual nozzle strokes.
        let scene=contacts.get(world).ok()?;
        let resolved=resolve_heat_target(world,&scene,&view.terrain,play.bridge.surface()?,tool,c.aim,SNOW_M);
        // The real current first receiver can move or disappear during
        // same-frame deformation. Only the existing local continuous held
        // presentation can use a fresh neutral prefix (not old impact/plane).
        let local_neutral=c.scope.role==SessionRole::Solo&&c.guest_stamp.is_none()
            &&continuous_direct_tool(tool)&&selected_local_snow_motion_owner(play).is_some()
            &&(play.snow_ready||current_pending_direct_scene(world,play,c.scope.frame))
            &&direct_visual_read(world).is_some_and(|r|r.held&&r.selected==c.scope.index&&r.source==c.scope.source
                &&r.frame==c.scope.frame&&matches!(r.contact,ToolContact::Object{..}));
        let hit=match resolved{
            Ok(HeatTarget::Object(hit))=>hit,
            Ok(HeatTarget::Blocked{distance_m}) if local_neutral=>{
                // The old frost receiver is gone. Keep the actual known
                // blocker distance, never infer a receiving normal/plane.
                let contact=ToolContact::Blocked{surface:None};
                let target=(distance_m.is_finite()&&distance_m>0.&&distance_m<=f64::from(tool.reach_m)+0.001)
                    .then(||c.aim.forward.try_normalize().map(|dir|c.aim.origin+dir*distance_m)).flatten();
                let (pair,ends,target_local)=transition_muzzle_paths(world,&scene,&view.terrain,play.bridge.surface()?,
                    c.scope.frame,strokes,mount,target);
                transition=Some((contact,pair,ends,target_local));return None;
            }
            Ok(HeatTarget::Ground(g)|HeatTarget::ExposedGround(g)) if local_neutral=>{
                // The old object can recede far enough to reveal genuine
                // canonical ground this same frame. Keep the actual new
                // first contact, not the old object or any prior impact.
                // This is still only a neutral outlet prefix; the next
                // authoritative ground receipt is independent.
                let frost=play.bridge.surface()?;
                let sample=view.terrain.sample(g.direction)?;
                let contact=ToolContact::Ground{contact:g,normal:sample.normal,snow_present:frost.frost_at(g.direction)?>0};
                let (pair,ends,target_local)=transition_muzzle_paths(world,&scene,&view.terrain,frost,
                    c.scope.frame,strokes,mount,Some(g.point));
                transition=Some((contact,pair,ends,target_local));return None;
            }
            Ok(HeatTarget::Miss) if local_neutral=>{
                // The actual current ray now genuinely misses. It is not
                // permission to carry the old object impact/endpoint. Prove
                // a new tiny muzzle prefix toward the real free aim instead.
                let target=c.aim.forward.try_normalize().map(|dir|c.aim.origin+dir*f64::from(tool.reach_m));
                let (pair,ends,target_local)=transition_muzzle_paths(world,&scene,&view.terrain,play.bridge.surface()?,
                    c.scope.frame,strokes,mount,target);
                transition=Some((ToolContact::Miss,pair,ends,target_local));return None;
            }
            other=>{
                if expects_object{eprintln!("E353_DIRECT_VISUAL_GATE frame={:?} stage=object reason=current-first-receiver result={other:?}",world.get_resource::<bevy::diagnostic::FrameCount>().map(|f|f.0));}return None;
            }
        };
        if hit.site.id!=c.hit.site.id||hit.site.surface!=c.hit.site.surface{
            if expects_object{visual_gate(world,"object","receiver-identity-changed");}return None;
        }
        let exact_candidate=hit.geometry==c.hit.geometry&&world.get::<Mesh3d>(hit.geometry.mesh)?.0.id()==c.mesh
            &&hit.site.object_point_m.distance(c.hit.site.object_point_m)<=0.003
            &&hit.live_body_point.distance(c.hit.live_body_point)<=0.002&&hit.body_normal.dot(c.hit.body_normal)>=0.9995;
        if !exact_candidate&&!local_neutral{
            if expects_object{visual_gate(world,"object","changed-plane-no-neutral");}return None;
        }
        let Some(receiver)=ObjectPaintReceiver::from_contact(world,c.scope.frame,hit,c.scope.source,c.scope.marks.revision)else{
            if expects_object{visual_gate(world,"object","current-receiver-construction");}return None;
        };
        let pair=std::array::from_fn(|i|{
            let s=strokes[i]?;
            // Actual first published original tip and, for the double
            // burner, the same Mount owner's second tip. Hauch uses its
            // actual existing lower-visor outlet, not a fictional tool root.
            if i==0&&mount.outlet_local!=Some(s.tip)||i>0&&c.scope.index==0{return None;}
            let n=s.normal.try_normalize()?;let len=s.start.distance(s.end);
            if !len.is_finite()||len<=0.015||!s.width.is_finite()||s.width<=0.{return None;}
            // The original receiving-plane orientation is mandatory for
            // Full. Neutral is separately bounded before the current actual
            // receiver and proves its own clear volume, never this old plane.
            if !local_neutral{
                if n.dot(s.end-s.start)>=0.{return None;}
                receiver.for_stroke_plane(s.end,n)?;
            }
            // Pass the actual authorized original stroke to the one existing
            // volume owner. It may prove a shorter neutral outlet prefix,
            // but never promote that to a receiving impact/light witness.
            Some(s)
        });
        let clear_muzzle_ends=if local_neutral{
            let target=c.scope.frame.body_to_local(hit.live_body_point).as_vec3();
            let frost=play.bridge.surface()?;
            pair.map(|stroke|stroke.and_then(|s|current_clear_muzzle_end(world,&scene,&view.terrain,frost,
                c.scope.frame,s.start,target,s.start.distance(s.end))))
        }else{[None;2]};
        let confirmed=play.bridge.confirmed_object_read()?.coverage_at(&hit.site).is_some_and(|v|v>0.);
        if pair.iter().all(Option::is_none)&&expects_object{visual_gate(world,"object","original-tip-plane");}
        if expects_object&&local_neutral&&clear_muzzle_ends.iter().all(Option::is_none){visual_gate(world,"object","no-clear-muzzle-prefix");}
        Some((pair,receiver,hit.live_body_point,hit.body_normal,id,exact_candidate,local_neutral,confirmed,clear_muzzle_ends))
    })();
    if let Some((contact,pair,ends,target_local))=transition{
        // A genuine current scene classification supersedes the earlier
        // pre-deformation object for presentation/proof only. Canonical
        // receipts stay with the original actual tick, never with this ray.
        let allowed=world.resource_scope(|w,mut state:Mut<NativeVisualSession>|{
            if let Some(read)=state.direct_visual_read.as_mut(){
                read.contact=contact;read.trigger=false;read.fresh_pulse=false;
                read.neutral_transition_target=target_local.map(|p|c.scope.frame.local_to_body(p.as_dvec3()));
            }
            state.direct_object_heat=None;
            let generation=state.generation;
            target_local.map_or([None;2],|target|state.heat_volume.prove_local_direct_transition_paths(
                w,generation,c.scope,pair,ends,target))
        });
        if expects_object{eprintln!("E353_DIRECT_VISUAL_GATE frame={:?} stage=object reason=current-transition contact={contact:?} permitted={:?}",
            world.get_resource::<bevy::diagnostic::FrameCount>().map(|f|f.0),allowed.map(|p|p.is_some()));}
        global_tool_presentation::authorize_native_object_stroke_paths(world,allowed);
        return;
    }
    let Some((pair,receiver,point,normal,id,exact_candidate,local_neutral,confirmed,clear_muzzle_ends))=prepared else{
        if expects_object{visual_gate(world,"object","prepare-rejected");}return;
    };
    let (allowed,contact_light)=world.resource_scope(|w,mut state:Mut<NativeVisualSession>|{
        let generation=state.generation;
        if !exact_candidate {
            if let Some(read)=state.direct_visual_read.as_mut(){
                read.contact=ToolContact::Object{point,normal,confirmed};
                read.fresh_pulse=false; // no old receipt is moved to this fresh plane
            }
        }
        let allowed=state.heat_volume.prove_local_direct_stroke_paths(w,generation,c.scope,pair,receiver,exact_candidate,local_neutral,clear_muzzle_ends);
        // Positive contact bit remains on the existing actor1 observation.
        // Prove the actual independent larger art light radius at this exact
        // current receiver (never substitute the admitted paint radius).
        let contact_light=state.direct_object_heat.filter(|_|allowed.iter().any(|a|
            matches!(a,Some(global_tool_presentation::NativeObjectStrokePermit::Full)))&&state.mounted_id==Some(id))
            .filter(|_|state.heat_volume.prove_direct_object_contact_light(w,generation,c.scope,id,receiver,point,normal))
            .map(|owner|(owner,generation));
        (allowed,contact_light)
    });
    if expects_object{
        eprintln!("E353_DIRECT_VISUAL_GATE frame={:?} stage=object reason=path-permits exact={exact_candidate} neutral={local_neutral} permitted={:?}",
            world.get_resource::<bevy::diagnostic::FrameCount>().map(|f|f.0),
            allowed.map(|p|p.map(|p|matches!(p,global_tool_presentation::NativeObjectStrokePermit::Full))));
    }
    global_tool_presentation::authorize_native_object_stroke_paths(world,allowed);
    if let Some((owner,generation))=contact_light{
        world.resource_mut::<HeatLightFrame>().confirm_existing_object_contact(owner,generation,c.scope.frame,id,point,normal);
    }
}
/// Same one bounded geometry/cache owner; the actual current selected local
/// configured actor is not a remote observed actor (own Guest V10 needs no V13).
pub(super) fn prove_local_configured_objects(world:&mut World,scope:LocalConfiguredPaintScope,pair:[Option<RemotePaintVolume>;2])->[bool;2]{
    if !world.get_resource::<NativeVisualSession>().is_some_and(|s|s.active){return [false;2];}
    world.resource_scope(|w,mut state:Mut<NativeVisualSession>|{
        let generation=state.generation;
        state.heat_volume.prove_local_configured_objects(w,generation,scope,pair)
    })
}
fn present_remote_tools(world:&mut World,contacts:&mut bevy::ecs::system::SystemState<SceneContactQuery>){
    // Do not remove NativeVisualSession before reading the actual original
    // held prop and actor. Scope the very same existing bounded terrain cache
    // exclusively at the current optical envelope proof, after those reads.
    remote_tool_fx::present_late(world,contacts,|w,frame,pair|{
        if !w.get_resource::<NativeVisualSession>().is_some_and(|s|s.active){return [false;2];}
        w.resource_scope(|w,mut state:Mut<NativeVisualSession>|{
            let generation=state.generation;
            state.heat_volume.prove_remote_paint(w,generation,frame,pair)
        })
    });
}
/// WeatherPresentation is the existing E176 update's actual change gate.
/// Avoid dirtying it merely by dereferencing ResMut, or every disabled/idle
/// frame reruns weather mesh/visibility cleanup and potential asset updates.
/// Compare all current fields: no threshold, delayed motion or skipped tick.
fn sync_decorative_weather(w:&mut ResMut<'_,WeatherPresentation>,source:Option<&WeatherPresentation>){
    if let Some(x)=source {
        if w.enabled!=x.enabled||w.quality!=x.quality||w.precipitation!=x.precipitation
            ||w.reduced_motion!=x.reduced_motion||w.reduce_flashes!=x.reduce_flashes
            ||w.layer!=NATIVE_WEATHER_LAYER||w.geometry!=x.geometry||w.input!=x.input {
            let mut next=x.clone();next.layer=NATIVE_WEATHER_LAYER;**w=next;
        }
    }else if w.enabled{w.enabled=false;}
}
fn set_optical_mode(state:&mut NativeVisualSession,mode:OpticalMode,why:&'static str){
    if state.optical_mode!=mode {
        if state.optical_trace {
            let light=state.display_adjusted.map(|rig|(rig.key_lux,rig.fill_brightness,rig.fog_far_m));
            info!("E353_OPTICAL_MODE {:?}->{:?} why={} current_weather={} display_lux={:?}",state.optical_mode,mode,why,state.weather_frame.is_some(),light);
        }
        state.optical_mode=mode;
    }
}
fn no_weather(state:&mut NativeVisualSession,weather:Option<&mut ResMut<'_,WeatherPresentation>>,sky:&mut native_sky::SkyTargets,why:&'static str) {
    sky.clear();
    state.weather_frame=None;state.adjusted=None;state.display_adjusted=None;state.wind=None;
    if let Some(existing)=state.weather.as_mut(){existing.presenter.clear();}
    if let Some(w)=weather {sync_decorative_weather(w,None);}
    set_optical_mode(state,OpticalMode::Off,why);
}
// Prefer the genuine current confirmed scene observer exactly as before.
// A render-only fallback may use the genuine current camera and LocalFrame,
// but it never certifies a foot/seat, roof, collision, or any weather HUD.
#[derive(Clone,Copy,Debug,PartialEq)]
struct OpticalObserver {body:DVec3,grounded:bool,scene:bool}
fn optical_observer(frame:LocalFrame,camera:&Transform,scene_ready:bool,confirmed:Option<(DVec3,bool)>)->Option<OpticalObserver>{
    if !camera.translation.is_finite()||!camera.rotation.is_finite()||!camera.scale.is_finite()
        ||(camera.scale-Vec3::ONE).abs().max_element()>0.0001{return None;}
    let actual=frame.local_to_body(camera.translation.as_dvec3());
    if !actual.is_finite()||actual.length_squared()<=1.0e-12{return None;}
    if scene_ready {
        if let Some((body,grounded))=confirmed.filter(|(body,_)|body.is_finite()
            &&body.length_squared()>1.0e-12&&frame.body_to_local(*body).as_vec3().distance(camera.translation)<=0.05){
            return Some(OpticalObserver{body,grounded,scene:true});
        }
    }
    Some(OpticalObserver{body:actual,grounded:false,scene:false})
}
fn selected_optical_continuity(v2:bool,solo:bool,split:bool,hd:bool,station:bool)->bool{
    v2&&solo&&!split&&hd&&station
}
// Match the original ordinary weather stage: post-propagation object/foot
// certificates and streaming chart stamps are NOT weather admission gates.
fn ordinary_weather_scene(history_ready:bool,snow_ready:bool,center_current:bool)->bool{
    history_ready&&snow_ready&&center_current
}
fn weather_tick(
    mut state:ResMut<NativeVisualSession>,profile:Res<NativeVisualRig>,play:Option<Res<NativeSessionPlay>>,
    (view,pilot):(Res<WorldView>,Res<Pilot>),
    camera:Single<(&Transform,&Camera,&Projection,Has<bevy::light::Skybox>),With<GlobalCamera>>,time:Res<Time>,
    (book,map,loading):(Res<cozy_menu::FieldState>,Res<native_interface::NativeMapFrame>,Option<Res<cozy_menu::loading::LoadingScreen>>),
    mut decorative:Option<ResMut<WeatherPresentation>>,
    fleet:Option<Res<fleet::Fleet>>,
    roof:Res<weather_shelter::RoofWitnessState>,decor:Option<Res<GlobalDecorBridge>>,
    mut sky_targets:native_sky::SkyTargets,fleet_gate:Option<Res<native_fleet::NativeFleetFrame>>,
    original_roof:weather_shelter::OriginalRoofRead,
) {
    // E353 was reproduced on the selected LOCAL V2 HD Solo station. Do not
    // change the historical legacy, compact, Host/Guest, split or V1 weather
    // contract. The selector is the frozen recipe and actual session role/
    // station profile, never a transient proof/readiness flag.
    let selected=play.as_deref().is_some_and(|p|selected_optical_continuity(
        view.terrain.selected_planet_recipe().is_some_and(|r|r.version()==global_save_adapter::planet_size::CURATED_PLANET_SIZE_PROFILE_VERSION),
        p.bridge.role()==SessionRole::Solo,p.bridge.local_split_selected(),
        p.normal_tree_tag.is_some(),p.bridge.station_solo_world().is_some()));
    if !selected {
        // If a real owner transition occurred outside the normal teardown,
        // clear the previous selected-only display state before the old path.
        if state.optical_owner.take().is_some(){
            no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"leave_selected_optical_owner");
            state.weather=None;if let Some(sky)=&mut state.sky{sky.reset();}
        }
        // Original d8b27b19 ordinary weather_tick contract; only mirror its
        // current adjusted rig to the central display accessor. No new hard
        // loading/time/camera/normal-scene gates in nonselected sessions.
        let Some(play)=play.as_deref().filter(|p|state.active&&book.is_hidden()&&!map.blocks_input()&&p.history_ready&&p.snow_ready
            && fleet.as_ref().is_none_or(|f|!f.garage_open())
            && !p.fatal_visual&&p.bridge.fault().is_none()) else {no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"legacy_clear");return;};
        let binding=(play.bridge.role()==SessionRole::Guest).then(||(play.bridge.guest_session(),play.bridge.guest_object_generation()));
        if binding!=state.guest_binding {state.weather=None;state.guest_binding=binding;state.reset_living=true;if let Some(sky)=&mut state.sky{sky.reset();}}
        let Some(stamp)=play.bridge.confirmed_world_time() else {no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"legacy_clear");return;};
        let (render_camera,_,_,has_orbit_skybox)=*camera;
        let seated=fleet.as_ref().is_some_and(|f|f.seated());
        let (observer,grounded)=if seated {
            // No old parked foot pose in a real vehicle. Only the current actual
            // same-world Fleet owner and its rebased native camera are accepted.
            if !fleet_gate.as_ref().is_some_and(|g|g.is_active(play))||view.center!=Some(pilot.dir)
                ||!render_camera.translation.is_finite(){no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"legacy_clear");return;}
            (pilot.frame.local_to_body(render_camera.translation.as_dvec3()),false)
        }else{
            let Some(body)=play.controls.hud(&play.bridge).ok().and_then(|h|h.confirmed_local_pose) else {no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"legacy_clear");return;};
            (DVec3::from_array(body.camera_origin),body.grounded)
        };
        let Some(frost)=play.bridge.surface() else {no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"legacy_clear");return;};
        let identity=play.bridge.profile().identity();
        let hz=f64::from(global_world_time::WORLD_TICK_HZ);
        if state.weather.is_none() {
            match ForestWeatherField::new(identity,&view.terrain,&view.layout,hz) {
                Ok(field)=>{let presenter=ForestWeatherPresenter::new(&field);state.weather=Some(WeatherState {field,presenter});},
                Err(_)=>{no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"legacy_clear");return;},
            }
        }
        let sample=state.weather.as_ref().expect("actual weather field").field.sample_at(&view.terrain,&view.layout,frost,observer,
            ConfirmedWeatherTime {profile:identity,tick:stamp.phase_tick,tick_hz:hz});
        let Ok(sample)=sample else{no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"legacy_clear");return;};
        // Same confirmed E127 wind/phase for actual safe cosmetics, even if a
        // decorative weather profile cannot yet claim an interior/exterior read.
        state.wind=Some((sample.weather.wind_world_mps*(0.65+0.75*f64::from(sample.weather.wind)),stamp.phase_tick as f64/hz));
        // Real current decor readiness, not whole-valley building residency. In an
        // uncertain portal/LOD transition, keep the same confirmed weather phase
        // and smoothly remove shelter credit. No indoor flakes or invented seal.
        if (!state.weather_assets&&state.sky.is_none())||view.center!=Some(pilot.dir) {
            state.weather_frame=None;state.adjusted=None;state.display_adjusted=None;sky_targets.clear();
            if let Some(existing)=state.weather.as_mut(){existing.presenter.clear();}
            if let Some(w)=decorative.as_mut(){sync_decorative_weather(w,None);}
            return;
        }
        let coverage=if seated {fleet.as_deref().and_then(|f|original_roof.fleet_coverage(play,f,&pilot,&view,render_camera))}else{roof.coverage_with_original(state.generation,view.support.weather_support_site(observer),
            view.support.original_shelter_candidate(observer),observer,grounded,decor.as_deref(),&play.bridge,pilot.frame,&original_roof)};
        let weather_quality=if profile.options.quality==CozyQuality::High {WeatherQuality::VolumeHigh}else{WeatherQuality::GroundLow};
        let options=ForestWeatherOptions {quality:weather_quality,flakes:state.weather_assets&&coverage==Some(0.),decorative_fog:false,
            visor_frost:state.visor_frost_enabled&&state.visor.is_some(),reduced_motion:book.quiet,reduce_flashes:true};
        // Existing distance fog owns whiteout; no additional unverified volumetric
        // camera flag/sky/key or shelter guessed in an authored building region.
        let result=state.weather.as_mut().expect("weather presenter").presenter.present(&sample,pilot.frame,*render_camera,
            LocalShelter {coverage:coverage.unwrap_or(0.),sealed:false,boxes:&[]},options,time.delta_secs());
        let Ok(mut frame)=result else{no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"legacy_clear");return;};
        // The optical fallback uses zero without shelter proof; the HUD must
        // know that this is unresolved, not assert a confirmed exterior.
        frame.hud.confirmed_cover=coverage;
        // Native sky uses the same accepted weather frame; its returned rig is
        // already weather-adjusted once. Static fixture fallback remains separate.
        let dynamic=state.sky.as_mut().and_then(|owner|owner.project(&play.bridge,&view.layout,pilot.frame,observer,&frame,has_orbit_skybox).ok());
        state.adjusted=if let Some(sky_frame)=dynamic {
            if sky_targets.publish(sky_frame,book.quiet){Some(sky_frame.rig)}else{sky_targets.clear();frame.adjust_rig(profile.rig).ok()}
        }else{sky_targets.clear();frame.adjust_rig(profile.rig).ok()};
        state.display_adjusted=state.adjusted;
        if let Some(w)=decorative.as_mut() {sync_decorative_weather(w,frame.decorative.as_ref());}
        state.weather_frame=Some(frame);
        return;
    }
    // Hard UI/lifecycle/authority loss still clears both display and actual
    // weather. Local mesh/decor readiness is deliberately NOT this gate.
    let Some(play)=play.as_deref().filter(|p|state.active&&state.generation!=0&&book.is_hidden()&&!map.blocks_input()
        &&!loading.as_ref().is_some_and(|s|s.blocks_input())&&!p.shop
        &&fleet.as_ref().is_none_or(|f|!f.garage_open())&&!p.fatal_visual&&p.bridge.fault().is_none())
        else{no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"hard_owner_or_ui");return;};
    let binding=(play.bridge.role()==SessionRole::Guest).then(||(play.bridge.guest_session(),play.bridge.guest_object_generation()));
    if binding.is_some_and(|(session,generation)|session.is_none()||generation.is_none()){
        no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"guest_binding");return;
    }
    let Some(world_id)=play.bridge.extended_world_identity().filter(|id|Some(*id)==play.bridge.station_solo_world())
        else{no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"world_identity");return;};
    let owner=OpticalOwner{world:world_id,generation:state.generation,guest:binding};
    if state.optical_owner!=Some(owner)||binding!=state.guest_binding {
        no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"owner_change");
        state.optical_owner=Some(owner);state.weather=None;state.guest_binding=binding;state.reset_living=true;
        if let Some(sky)=&mut state.sky{sky.reset();}
    }
    let Some(stamp)=play.bridge.confirmed_world_time().filter(|stamp|stamp.validate(world_id.profile).is_ok())
        else{no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"canonical_clock");return;};
    let (render_camera,actual_camera,projection,has_orbit_skybox)=*camera;
    if !actual_camera.is_active||!matches!(projection,Projection::Perspective(_))
        ||actual_camera.physical_viewport_size().is_none_or(|v|v.min_element()==0){
        no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"camera");return;
    }
    let seated=fleet.as_ref().is_some_and(|f|f.seated());
    let scene_ready=ordinary_weather_scene(play.history_ready,play.snow_ready,view.center==Some(pilot.dir));
    let confirmed=if seated {
        // Never reuse a parked foot pose to certify a real vehicle.
        fleet_gate.as_ref().filter(|g|g.is_active(play)).map(|_|(pilot.frame.local_to_body(render_camera.translation.as_dvec3()),false))
    }else{
        play.controls.hud(&play.bridge).ok().and_then(|h|h.confirmed_local_pose)
            .map(|body|(DVec3::from_array(body.camera_origin),body.grounded))
    };
    let Some(observer)=optical_observer(pilot.frame,render_camera,scene_ready,confirmed)
        else{no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"observer");return;};
    let Some(frost)=play.bridge.surface() else{no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"canonical_frost");return;};
    let identity=play.bridge.profile().identity();
    let hz=f64::from(global_world_time::WORLD_TICK_HZ);
    if state.weather.is_none(){
        match ForestWeatherField::new(identity,&view.terrain,&view.layout,hz){
            Ok(field)=>{let presenter=ForestWeatherPresenter::new(&field);state.weather=Some(WeatherState{field,presenter});},
            Err(_)=>{no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"foreign_weather_field");return;},
        }
    }
    let sample=state.weather.as_ref().expect("actual weather field").field.sample_at(&view.terrain,&view.layout,frost,observer.body,
        ConfirmedWeatherTime{profile:identity,tick:stamp.phase_tick,tick_hz:hz});
    let Ok(sample)=sample else{no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"foreign_weather_sample");return;};
    // Actual wind is shared only on the ordinary current local scene path.
    state.wind=observer.scene.then_some((sample.weather.wind_world_mps*(0.65+0.75*f64::from(sample.weather.wind)),stamp.phase_tick as f64/hz));
    if !state.weather_assets&&state.sky.is_none(){
        // Preserve the original wind-only no-visual closure, if scene-current.
        state.weather_frame=None;state.adjusted=None;state.display_adjusted=None;sky_targets.clear();
        if let Some(existing)=state.weather.as_mut(){existing.presenter.clear();}
        if let Some(w)=decorative.as_mut(){sync_decorative_weather(w,None);}
        set_optical_mode(&mut state,OpticalMode::Off,"no_weather_art");return;
    }
    // Only the original complete scene path may query a real roof/fleet
    // witness. An ordinary pending scene uses unresolved optical zero cover;
    // no physical or HUD read is invented, and no flakes/visor are enabled.
    let coverage=if observer.scene{
        if seated{fleet.as_deref().and_then(|f|original_roof.fleet_coverage(play,f,&pilot,&view,render_camera))}
        else{roof.coverage_with_original(state.generation,view.support.weather_support_site(observer.body),
            view.support.original_shelter_candidate(observer.body),observer.body,observer.grounded,decor.as_deref(),&play.bridge,pilot.frame,&original_roof)}
    }else{None};
    let weather_quality=if profile.options.quality==CozyQuality::High{WeatherQuality::VolumeHigh}else{WeatherQuality::GroundLow};
    let options=ForestWeatherOptions{quality:weather_quality,flakes:observer.scene&&state.weather_assets&&coverage==Some(0.),decorative_fog:false,
        visor_frost:observer.scene&&state.visor_frost_enabled&&state.visor.is_some(),reduced_motion:book.quiet,reduce_flashes:true};
    // SAME actual weather sampler/presenter and confirmed clock, no stale
    // rebase or fake phase. Keep optical shelter/whiteout smoothing continuous
    // across ordinary near-readiness gaps, but don't publish that fallback as
    // current physical shelter, wind, weather HUD or audio/particle authority.
    let result=state.weather.as_mut().expect("weather presenter").presenter.present(&sample,pilot.frame,*render_camera,
        LocalShelter{coverage:coverage.unwrap_or(0.),sealed:false,boxes:&[]},options,time.delta_secs());
    let Ok(mut frame)=result else{no_weather(&mut state,decorative.as_mut(),&mut sky_targets,"weather_presenter");return;};
    frame.hud.confirmed_cover=coverage;
    let dynamic=state.sky.as_mut().and_then(|sky|sky.project(&play.bridge,&view.layout,pilot.frame,observer.body,&frame,has_orbit_skybox).ok());
    let adjusted=if let Some(sky_frame)=dynamic{
        if sky_targets.publish(sky_frame,book.quiet){Some(sky_frame.rig)}else{sky_targets.clear();frame.adjust_rig(profile.rig).ok()}
    }else{sky_targets.clear();frame.adjust_rig(profile.rig).ok()};
    state.display_adjusted=adjusted;
    if observer.scene {
        state.adjusted=adjusted;
        if let Some(w)=decorative.as_mut(){sync_decorative_weather(w,frame.decorative.as_ref());}
        state.weather_frame=Some(frame);
        set_optical_mode(&mut state,OpticalMode::Scene,"current_scene");
    }else{
        state.adjusted=None;state.weather_frame=None;state.wind=None;
        if let Some(w)=decorative.as_mut(){sync_decorative_weather(w,None);}
        set_optical_mode(&mut state,OpticalMode::DisplayOnly,"near_scene_pending");
    }
}

fn clear_living(world:&mut World,state:&mut NativeVisualSession){
    state.living.clear(world);
    state.pollen.clear(world);
    state.bird.clear(world);
}
fn living_tick(world:&mut World) {
    // The existing one native contact snapshot was published earlier in this
    // PostUpdate. Read before either actual session resource is scoped out.
    let ground=tracks::current_living(world);
    let wheel_witness=world.get_resource::<ground_contacts::GroundContactFrame>()
        .and_then(|f|f.0.as_ref()).is_some_and(|r|!r.contacts.is_empty());
    world.resource_scope(|world,mut state:Mut<NativeVisualSession>| {
        if state.reset_living {clear_living(world,&mut state);state.reset_living=false;}
        let hidden=world.resource::<cozy_menu::FieldState>().is_hidden();
        let reduced=world.resource::<cozy_menu::FieldState>().quiet;
        let frame=world.resource::<Pilot>().frame;
        let quality=match world.resource::<NativeVisualRig>().options.quality {
            CozyQuality::Low=>LivingNatureQuality::Low,CozyQuality::Balanced=>LivingNatureQuality::Balanced,CozyQuality::High=>LivingNatureQuality::High};
        let fleet=world.get_resource::<fleet::Fleet>();
        let seated=fleet.is_some_and(|f|f.seated());
        let common=hidden&&state.active&&!world.resource::<native_interface::NativeMapFrame>().blocks_input()
            && fleet.is_none_or(|f|!f.garage_open())
            && world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.object_scene_frame==Some(frame)
                && p.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())==p.object_stamp&&p.object_stamp.is_some()
                && p.bridge.guest_session()==p.object_guest_session&&p.snow_ready&&p.history_ready&&!p.fatal_visual
                && p.bridge.fault().is_none()
                && (p.bridge.role()!=SessionRole::Guest||p.bridge.guest_session().is_some()&&p.guest_camera_frame==Some(frame)));
        let foot_current=common&&!seated&&world.get_resource::<NativeSessionPlay>().is_some_and(|p|
            p.normal_tree_tag.is_none()||world.get_resource::<GlobalStreamRender>().is_some_and(|stream|
                normal_foot_is_current(p,world.resource::<Pilot>(),stream,world.get_resource::<GlobalDecorBridge>(),
                    world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>())));
        // A physically occupied actual current normal LOD0 rig and at least
        // one positively proven tyre ground contact, even if it's all snow.
        // Airborne/hover/unknown/parked-foot states never inherit this gate.
        let seat_current=common&&seated&&wheel_witness
            &&matches!(ground.as_ref(),Some((ground_contacts::Mode::Vehicle{..},_,_)));
        // Both actual original cloth owners run here, BEFORE the ordinary
        // living-nature early exits. No current input means their original
        // neutral pose, not a held stale gust. They independently re-check
        // the pinned source, actual paid stage and same confirmed phase.
        let cloth_input:Option<(u64,LivingNatureInput<'_>)>=(||{
            let (wind,phase)=state.wind.filter(|_|foot_current||seat_current)?;
            let play=world.get_resource::<NativeSessionPlay>()?;
            let observer=if seat_current{
                let Some((ground_contacts::Mode::Vehicle{..},observer,_))=ground.as_ref()else{return None;};
                *observer
            }else{
                DVec3::from_array(play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?.camera_origin)
            };
            if !observer.is_finite()||observer.length_squared()<=0.{return None;}
            Some((play.bridge.profile().identity().seed,LivingNatureInput{frame,observer_body:observer,
                wind_body_mps:wind,visual_time_s:phase,contacts_body:&[],quality,reduced_motion:reduced}))
        })();
        let cloth=cloth_input.as_ref().map(|(seed,input)|(*seed,input));
        let base_cloth=native_homebase::drive_cloth(world,cloth);
        let station_cloth=native_station::drive_cloth(world,if base_cloth.is_ok(){cloth}else{None});
        if base_cloth.is_err()||station_cloth.is_err(){
            if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>(){
                play.fatal_visual=true;
                play.status=match (base_cloth,station_cloth){
                    (Err(base),Err(station))=>format!("Original-Homebase-Stoff: {base}; Originalstation-Stoff: {station}"),
                    (Err(base),_)=>format!("Original-Homebase-Stoff: {base}"),
                    (_,Err(station))=>format!("Originalstation-Stoff: {station}"),
                    _=>unreachable!("checked actual cloth owner errors"),
                };
            }
            if let Some(visor)=&state.visor{visor.sync(world,None,false);}
            clear_living(world,&mut state);return;
        }
        if let Some(visor)=&state.visor {visor.sync(world,state.weather_frame.as_ref().map(|f|f.hud),foot_current&&state.visor_frost_enabled);}
        let Some((wind,phase))=state.wind.filter(|_|foot_current||seat_current) else{clear_living(world,&mut state);return;};
        if !world.contains_resource::<NativeObjectVisuals>()||!world.contains_resource::<GlobalDecorBridge>() {clear_living(world,&mut state);return;}
        world.resource_scope(|world,play:Mut<NativeSessionPlay>| {
            let Some(marks)=play.bridge.confirmed_object_read() else{clear_living(world,&mut state);return;};
            let Some(frost)=play.bridge.surface() else{clear_living(world,&mut state);return;};
            let foot_contacts;
            let (observer,contacts_body):(DVec3,&[DVec3])=if seat_current {
                let Some((ground_contacts::Mode::Vehicle{..},observer,contacts))=ground.as_ref()else{
                    clear_living(world,&mut state);return;
                };
                (*observer,contacts.as_slice())
            }else{
                // Preserve the existing foot and pollen path exactly;
                // neither can be replaced by a guessed wheel/observer.
                let Some(body)=play.controls.hud(&play.bridge).ok().and_then(|h|h.confirmed_local_pose)else{clear_living(world,&mut state);return;};
                let foot=DVec3::from_array(body.foot_body);
                foot_contacts=[foot];
                (DVec3::from_array(body.camera_origin),if body.grounded&&foot.is_finite(){&foot_contacts}else{&[]})
            };
            world.resource_scope(|world,decor:Mut<GlobalDecorBridge>| {
                world.resource_scope(|world,visuals:Mut<NativeObjectVisuals>| {
                    let input=LivingNatureInput {frame,observer_body:observer,
                        wind_body_mps:wind,visual_time_s:phase,contacts_body,
                        quality,reduced_motion:reduced};
                    let living=state.living.sync(world,decor.decor(),frost,input,|id|match play.bridge.role(){
                            // guest_story_view is already authenticated against
                            // this exact current binding/frontier. No locally
                            // inferred habitability or duplicate story owner.
                            SessionRole::Guest=>play.bridge.guest_story_view().and_then(|story|story.village(id)),
                            _=>play.bridge.story().and_then(|story|story.village(id)),
                        },|world,id,scene,tree|marks.presentation_stamp().is_some_and(|stamp|
                            visuals.caps.original_foliage_clear(world,id,scene,frame,stamp)
                                &&visuals.buildings.original_ice_clear(world,id,scene,frame,stamp)
                                &&(!tree||visuals.icicles.original_foliage_clear(world,id,scene,frame,stamp))),
                        &visuals.buildings,marks);
                    // Same E255 lifetime/current scene and exactly the same
                    // weather input; a lost confirmed time hides the tiny
                    // flower layer without inventing a season or local clock.
                    let state=&mut *state;
                    let weather=play.bridge.confirmed_world_time().and_then(|time|
                        state.weather_frame.as_ref().filter(|w|w.shared.tick==time.phase_tick));
                    // The prior exterior foot-only pollen/visor contract
                    // remains unchanged; a seated observer does not claim it.
                    if let Some(weather)=weather.filter(|_|living.is_ok()&&foot_current) {
                        let _=state.pollen.sync(world,play.bridge.profile().identity().seed,
                            decor.decor(),frost,&visuals.caps,&visuals.buildings,marks,input,weather);
                    }else{state.pollen.clear(world);}
                });
            });
        });
        // All actual play/decor/object resources are restored now, inside
        // this very exclusive PostUpdate. Only an independently confirmed
        // complete neutral envelope may show the candidate once. Reuse this
        // owner's same real bounded solid/terrain cache and existing clock.
        let state=&mut *state;
        let generation=state.generation;
        let weather=state.weather_frame.as_ref();
        let probe=&mut state.heat_volume;
        // Butterfly priority spends the shared per-frame allowance when it
        // attempts a proof, even if current geometry denies the candidate.
        // Never stack two expensive neutral scans and never retain an old draw.
        let mut proof_used=false;
        let _=state.pollen.present_butterfly(world,|world,request|{
            proof_used=true;
            weather.is_some_and(|w|probe.prove_butterfly(world,generation,request,w))
        });
        if proof_used || !foot_current {
            state.bird.clear(world);
        }else{
            let _=state.bird.present(world,|world,request|
                weather.is_some_and(|w|probe.prove_crown_bird(world,generation,request,w)));
        }
        // Original smoke pairs publish the current propagated cosmetic pose
        // after the actual Frost and same-frame camera/HD readiness gates.
        // Pollen uses those same gates and additionally proves its own visible
        // original flower, fully hidden paired cap and confirmed frost point.
    });
}

#[cfg(test)]
mod lighting_performance_tests {
    use super::*;
    #[derive(Resource,Default)]
    struct WeatherIntent(Option<WeatherPresentation>);
    fn dispatch(mut weather:ResMut<WeatherPresentation>,intent:Res<WeatherIntent>){
        sync_decorative_weather(&mut weather,intent.0.as_ref());
    }
    #[test]
    fn display_only_is_exclusive_to_selected_local_v2_hd_solo_station(){
        for bits in 0..32_u8 {
            let flag=|i:u8|bits&(1<<i)!=0;
            assert_eq!(selected_optical_continuity(flag(0),flag(1),flag(2),flag(3),flag(4)),bits==0b11011);
        }
    }
    #[test]
    fn ordinary_weather_scene_matches_historical_update_gate(){
        for bits in 0..8_u8 {
            let flag=|i:u8|bits&(1<<i)!=0;
            assert_eq!(ordinary_weather_scene(flag(0),flag(1),flag(2)),bits==7);
        }
        // The accepted scene still requires the actual confirmed eye; a lost
        // historical gate must not admit weather/roof/wind via the render eye.
        let origin=DVec3::new(0.,2000.,0.);
        let f=LocalFrame::from_axes(origin,DVec3::X,DVec3::Y,DVec3::Z).unwrap();
        let cam=Transform::from_xyz(0.,1.7,0.);
        let eye=f.local_to_body(cam.translation.as_dvec3());
        for bits in 0..8_u8 {
            let flag=|i:u8|bits&(1<<i)!=0;
            let ready=ordinary_weather_scene(flag(0),flag(1),flag(2));
            assert_eq!(optical_observer(f,&cam,ready,Some((eye,true))).unwrap().scene,bits==7);
        }
        assert!(!optical_observer(f,&cam,true,None).unwrap().scene);
    }

    #[test]
    fn optical_observer_keeps_actual_render_pose_without_certifying_pending_scene(){
        let origin=DVec3::new(0.,2000.,0.);
        let f=LocalFrame::from_axes(origin,DVec3::X,DVec3::Y,DVec3::Z).unwrap();
        let cam=Transform::from_xyz(2.,1.7,-3.);
        let body=f.local_to_body(cam.translation.as_dvec3());
        let accepted=optical_observer(f,&cam,true,Some((body,true))).unwrap();
        assert_eq!(accepted,OpticalObserver{body,grounded:true,scene:true});
        for (ready,pose) in [(false,Some((body,true))),(true,None),(true,Some((body+DVec3::X,true)))]{
            let display=optical_observer(f,&cam,ready,pose).unwrap();
            assert_eq!(display,OpticalObserver{body,grounded:false,scene:false});
        }
        let rotated=LocalFrame::from_axes(origin,DVec3::Z,DVec3::Y,-DVec3::X).unwrap();
        let newcam=Transform::from_translation(rotated.body_to_local(body).as_vec3());
        assert_eq!(optical_observer(rotated,&newcam,false,None).unwrap().body,body);
        let mut bad=cam;bad.translation.x=f32::NAN;
        assert!(optical_observer(f,&bad,false,None).is_none());
    }

    #[test]
    fn unchanged_decorative_weather_does_not_dirty_e176_mesh_gate(){
        let mut world=World::new();
        world.init_resource::<WeatherPresentation>();world.init_resource::<WeatherIntent>();
        let mut schedule=Schedule::default();schedule.add_systems(dispatch);
        schedule.run(&mut world);world.clear_trackers();
        for _ in 0..60{schedule.run(&mut world);}
        assert!(!world.is_resource_changed::<WeatherPresentation>());
        let mut desired=WeatherPresentation{enabled:true,..default()};
        world.resource_mut::<WeatherIntent>().0=Some(desired.clone());schedule.run(&mut world);
        assert!(world.is_resource_changed::<WeatherPresentation>());
        assert_eq!(world.resource::<WeatherPresentation>().layer,NATIVE_WEATHER_LAYER);
        world.clear_trackers();schedule.run(&mut world);
        assert!(!world.is_resource_changed::<WeatherPresentation>());
        desired.input.visual_time_s=0.1;world.resource_mut::<WeatherIntent>().0=Some(desired.clone());
        schedule.run(&mut world);assert!(world.is_resource_changed::<WeatherPresentation>());
        assert_eq!(world.resource::<WeatherPresentation>().input.visual_time_s,0.1);
        world.clear_trackers();world.resource_mut::<WeatherIntent>().0=None;schedule.run(&mut world);
        assert!(world.is_resource_changed::<WeatherPresentation>()&&!world.resource::<WeatherPresentation>().enabled);
        world.clear_trackers();schedule.run(&mut world);assert!(!world.is_resource_changed::<WeatherPresentation>());
    }
}
