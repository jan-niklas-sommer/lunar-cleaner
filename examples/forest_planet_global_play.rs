//! Native spherical E244/E247 playable preview with one canonical frost and economy.
//! Legacy E244 material/proof routes remain explicit, non-gameplay modes.
//! FOREST_SESSION_ROLE is an explicit development-only E249 integration
//! switch, not a released menu or fleet replacement. The canonical session
//! owner replaces GlobePlay on that route; historical saves stay separate.
#![allow(dead_code)]
#![cfg_attr(all(windows, feature = "shipping"), windows_subsystem = "windows")]
#[path = "../tools/forest_perf/frame_probe.rs"]
mod forest_perf_probe;

/// A single startup-selected development candidate. Absence preserves all
/// existing production/proof profiles; never mutate the process environment.
pub(crate) fn architecture_candidate_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    !cfg!(feature="shipping") && *ENABLED.get_or_init(||std::env::var("ALW_ARCHITECTURE_V2").as_deref()==Ok("1"))
}
pub(crate) fn architecture_switch(name:&str)->bool {
    if cfg!(feature="shipping"){return false;}
    match std::env::var_os(name) {
        Some(value) => value==std::ffi::OsStr::new("1"),
        None => architecture_candidate_enabled(),
    }
}
#[path = "support/forest_snow_schedule.rs"]
mod forest_snow_schedule;
use forest_snow_schedule::{SnowScheduler, SnowCutContext};

// E353: narrow, game-owned CPU spans. These are compiled out of ordinary
// and shipping builds; the existing explicit trace marker switch gates
// diagnostic runs. Static names allow exclusion of generic ECS trace noise.
macro_rules! game_cpu_span {
    ($name:literal) => {
        #[cfg(all(feature="perf-chrome-trace", not(feature="shipping")))]
        let _game_cpu_span = forest_perf_probe::trace_markers_enabled().then(||
            bevy::log::info_span!(target: "forest_planet_global_play", $name).entered());
    };
}

#[path = "../src/forest_planet/fleet/mod.rs"]
mod fleet;
#[path = "../src/forest_planet/fleet_profiles.rs"]
mod fleet_profiles;
#[path = "../src/forest_planet/homebase_life.rs"]
mod homebase_life;
#[path = "../src/forest_planet/global_player_avatar.rs"]
mod global_player_avatar;
#[path = "../src/studio/cozy_hud/mod.rs"]
mod cozy_hud;
#[path = "../src/studio/cozy_menu/mod.rs"]
mod cozy_menu;
#[path = "../src/studio/locale.rs"]
mod locale;
#[path = "../src/forest_planet/product_startup.rs"]
mod product_startup;
#[path = "../src/forest_product_entry.rs"]
mod forest_product_entry;
#[path = "support/forest_session_product.rs"]
mod native_product;
#[path = "support/forest_session_product_roles.rs"]
mod native_product_roles;
#[path = "support/forest_session_language.rs"]
mod native_language;
#[path = "support/forest_session_loading.rs"]
mod native_loading;
#[path = "support/forest_snow_work_plan.rs"]
mod forest_snow_work_plan;
#[path = "support/forest_snow_async.rs"]
mod forest_snow_async;
#[path = "support/forest_road_async.rs"]
mod forest_road_async;
#[path = "support/forest_session_road_walk_proof.rs"]
mod forest_road_walk_proof;
#[path = "support/forest_snow_pages.rs"]
mod forest_snow_pages;
use forest_snow_async::{SnowAsync, SnowJobKey, SnowGroupKey, SnowGroupLink, SnowGroupReady, MAX_ACTIVE_SNOW_GROUP, TraceSnowPending};
use forest_snow_work_plan::{SnowWorkPlan, SnowFrameBudget, SnowDirtyQueue, SnowStageProfiler, SnowPhase, dirty_snow_chunks, route_confirmed_receipts};
#[path = "support/forest_snow_heightfield_pilot.rs"]
mod forest_snow_heightfield_pilot;
#[path = "support/forest_snow_transition.rs"]
mod forest_snow_transition;
#[path = "../src/forest_planet/global_object_area_economy.rs"]
mod global_object_area_economy;
#[path = "support/forest_fieldbook_session.rs"]
mod native_book;
#[path = "support/forest_session_size_invite.rs"]
mod native_size_invite;
#[path="support/forest_session_split.rs"]
mod native_split;
#[path="support/forest_session_split_input.rs"]
mod native_split_input;
#[path="support/forest_session_split_camera.rs"]
mod native_split_camera;
#[path="../src/forest_planet/control_settings.rs"]
mod control_settings;
#[path="support/forest_session_display.rs"]
mod native_display;
#[path="support/forest_session_settings_store.rs"]
mod native_settings_store;
use control_settings::{ControlAction,ControlSettings};

#[path="../src/forest_planet/split_observers.rs"]
mod split_observers;
#[path = "support/forest_session_homebase.rs"]
mod native_homebase;
#[path = "support/forest_session_doors.rs"]
mod native_doors;
#[path = "support/forest_session_station.rs"]
mod native_station;
#[path = "support/forest_session_station_activation.rs"]
mod native_station_activation;
#[path = "support/forest_session_owner_trees.rs"]
mod native_owner_trees;
#[path = "support/forest_session_hd_network_activation.rs"]
mod native_hd_network_activation;
#[path = "support/forest_session_hd_combined_start.rs"]
mod native_hd_combined_start;
#[path = "support/forest_session_hd_combined_activation.rs"]
mod native_hd_combined_activation;
#[path = "support/forest_session_interface.rs"]
mod native_interface;
#[path = "support/forest_session_audio.rs"]
mod native_audio;
#[path = "support/forest_session_visuals.rs"]
mod native_visuals;
#[path = "support/forest_session_jetpack.rs"]
mod native_jetpack;
#[path = "support/forest_session_leaf_palette.rs"]
mod native_leaf_palette;
#[path = "support/forest_session_configured_fx.rs"]
mod native_configured_fx;
#[path = "../src/forest_planet/global_village_presentation.rs"]
mod global_village_presentation;
#[path = "support/forest_session_story.rs"]
mod native_story;
#[path = "../src/forest_planet/global_gas_sites.rs"]
mod global_gas_sites;
#[path = "support/forest_session_gas_sites.rs"]
mod native_gas;
#[path = "support/forest_session_industry.rs"]
mod native_industry;
#[path = "support/forest_session_industry_scene.rs"]
mod native_industry_scene;
#[path = "support/forest_session_industry_runtime.rs"]
mod native_industry_runtime;
#[path = "support/forest_session_robots.rs"]
mod native_robots;
#[path = "../src/forest_planet/global_heat_lighting.rs"]
mod global_heat_lighting;
#[path = "../src/forest_planet/global_living_nature.rs"]
mod global_living_nature;
#[path = "../src/forest_planet/global_weather.rs"]
mod global_weather;
#[path = "../src/forest_planet/global_session_audio.rs"]
mod global_session_audio;
#[path = "../src/forest_planet/global_map_adapter.rs"]
mod global_map_adapter;
#[path = "../src/forest_planet/global_map_controller.rs"]
mod global_map_controller;
#[path = "../src/forest_planet/global_map_ui.rs"]
mod global_map_ui;
#[path = "../src/forest_planet/global_pad_input.rs"]
mod global_pad_input;
#[path = "support/forest_session_fleet.rs"]
mod native_fleet;
#[path = "../src/forest_planet/global_extended_owner.rs"]
mod global_extended_owner;
#[path = "../src/forest_planet/global_extended_checkpoint.rs"]
mod global_extended_checkpoint;
#[path = "../src/forest_planet/global_supply.rs"]
mod global_supply;
#[path = "../src/forest_planet/global_automation.rs"]
mod global_automation;
#[path = "../src/forest_planet/global_industry_state.rs"]
mod global_industry_state;
#[path = "../src/forest_planet/global_research.rs"]
mod global_research;
#[path = "../src/forest_planet/global_progress_stats.rs"]
mod global_progress_stats;
#[path = "../src/forest_planet/global_cozy_hud.rs"]
mod global_cozy_hud;
#[path = "../src/forest_planet/restscanner/mod.rs"]
mod restscanner;
#[path = "../src/forest_planet/restscanner/native.rs"]
mod native_scanner;
#[cfg(test)]
#[path = "../src/forest_planet/restscanner/paged_tests.rs"]
mod paged_restscanner;
// Shared with the ordinary non-HD scene sweep below; scanner never grants reach.
const TREE_CLEARANCE_M: f64 = 0.55;
const BODY_CLEARANCE_M: f64 = 0.30;
#[path = "../src/forest_planet/global_building_frost_deform.rs"]
mod global_building_frost_deform;
#[path = "../src/forest_planet/global_checkpoint.rs"]
mod global_checkpoint;
#[path = "../src/forest_planet/global_coop_adapter.rs"]
mod global_coop_adapter;
#[path = "../src/forest_planet/global_peer_movement.rs"]
mod global_peer_movement;
#[path = "../src/forest_planet/global_peer_support.rs"]
mod global_peer_support;
#[path = "../src/forest_planet/global_save_adapter.rs"]
mod global_save_adapter;
use global_save_adapter::planet_size;
#[path = "../src/forest_planet/worldpack.rs"]
mod worldpack;
#[path = "../src/forest_planet/global_session_bridge.rs"]
mod global_session_bridge;
#[path = "../src/forest_planet/global_session_controls.rs"]
mod global_session_controls;
#[path = "../src/forest_planet/global_world_time.rs"]
mod global_world_time;
#[path = "../src/forest_planet/global_story_adapter.rs"]
mod global_story_adapter;
#[path = "../src/forest_planet/global_story_settings.rs"]
mod global_story_settings;
#[path = "../src/forest_planet/global_swim_settings.rs"]
mod global_swim_settings;
#[path = "../src/forest_planet/global_swim_pose.rs"]
mod global_swim_pose;
#[path = "../src/forest_planet/global_swim_view.rs"]
mod global_swim_view;
#[path = "support/forest_swim_view.rs"]
mod native_swim;
#[path = "support/forest_swim_proof.rs"]
mod native_swim_proof;
#[path = "../src/forest_planet/preview_coop.rs"]
mod preview_coop;
#[path = "../src/forest_planet/preview_persistence.rs"]
mod preview_persistence;
#[path = "../src/forest_planet/replica.rs"]
mod replica;
#[path = "../src/forest_planet/save.rs"]
mod save;
#[path = "../src/forest_planet/transport.rs"]
mod transport;
#[path = "../src/forest_planet/global_decor_bridge.rs"]
mod global_decor_bridge;
#[path = "../src/forest_planet/global_decor_render.rs"]
mod global_decor_render;
#[path = "../src/forest_planet/global_decor_runtime.rs"]
mod global_decor_runtime;
#[path = "../src/forest_planet/global_decor_stream.rs"]
mod global_decor_stream;
#[path = "../src/forest_planet/global_frost_render.rs"]
mod global_frost_render;
#[path = "../src/forest_planet/global_snow_heightfield.rs"]
mod global_snow_heightfield;
#[path = "../src/forest_planet/global_snow_heightfield_material.rs"]
mod global_snow_heightfield_material;
#[path = "../src/forest_planet/global_frost_scene.rs"]
mod global_frost_scene;
#[path = "../src/forest_planet/global_gameplay_runtime.rs"]
mod global_gameplay_runtime;
#[path = "../src/forest_planet/global_heat.rs"]
mod global_heat;
#[path = "../src/forest_planet/global_lighting.rs"]
mod global_lighting;
#[path = "../src/forest_planet/global_masonry.rs"]
mod global_masonry;
#[path = "../src/forest_planet/global_material_review.rs"]
mod global_material_review;
#[path = "../src/forest_planet/global_materials.rs"]
mod global_materials;
#[path = "../src/forest_planet/global_movement.rs"]
mod global_movement;
#[path = "../src/forest_planet/global_object_frost.rs"]
mod global_object_frost;
#[path = "../src/forest_planet/global_object_heat.rs"]
mod global_object_heat;
#[path = "../src/forest_planet/global_preview_audio.rs"]
mod global_preview_audio;
#[path = "../src/forest_planet/global_streaming_render.rs"]
mod global_streaming_render;
#[path = "../src/forest_planet/global_tool_presentation.rs"]
mod global_tool_presentation;
#[path = "../src/forest_planet/global_vegetation_caps.rs"]
mod global_vegetation_caps;
#[path = "../src/forest_planet/global_vegetation_icicles.rs"]
mod global_vegetation_icicles;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/audio/pcm.rs"]
mod pcm;
#[path = "../src/forest_planet/preview_aim.rs"]
mod preview_aim;
#[path = "../src/forest_planet/preview_audio.rs"]
mod preview_audio;
#[path = "../src/forest_planet/preview_economy.rs"]
mod preview_economy;
#[path = "../src/forest_planet/preview_global_layout.rs"]
mod preview_global_layout;
#[path = "../src/forest_planet/preview_global_roads.rs"]
mod preview_global_roads;
#[path = "../src/forest_planet/preview_mips.rs"]
mod preview_mips;
#[path = "../src/forest_planet/preview_scene_contact.rs"]
mod preview_scene_contact;
#[path = "../src/forest_planet/preview_snow_coverage.rs"]
mod preview_snow_coverage;
#[path = "../src/forest_planet/preview_streaming_mesh.rs"]
mod preview_streaming_mesh;
#[path = "../src/forest_planet/preview_world_placements.rs"]
mod preview_world_placements;
#[path = "../src/forest_planet/preview_world_support.rs"]
mod preview_world_support;
#[path = "../src/forest_planet/preview_story.rs"]
mod preview_story;
#[path = "../src/forest_planet/progression.rs"]
mod progression;
#[path = "../src/forest_planet/receipt_regions.rs"]
mod receipt_regions;
#[path = "../src/forest_planet/streaming.rs"]
mod streaming;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
use bevy::{
    app::AppExit,
    asset::AssetPlugin,
    audio::AddAudioSource,
    input::mouse::AccumulatedMouseMotion,
    math::{DQuat, DVec3, Mat3},
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::{CursorGrabMode, CursorOptions, PresentMode, PrimaryWindow},
};
use global_decor_bridge::GlobalDecorBridge;
use global_decor_render::{DecorApproachStep, DecorMaterials, DecorScene};
use global_decor_runtime::DecorPresentationKey;
use global_decor_stream::DecorSettings;
use global_frost_render::{DirtyFrostTiles, ExactRefinementCache, GlobalFrostShell, ResidentFrostLookup};
use global_gameplay_runtime::{
    GlobalGameplayRuntime, RuntimeHeatAim, RuntimeInput, RuntimeResolvedTarget, RuntimeRoutedPulse,
    ShopAction,
};
use global_lighting::{CozyMood, CozyOptions, CozyQuality, CozyRig};
use global_materials::MeltWetness;
use global_movement::{CameraPose, MovementInput, MovementSettings};
use global_object_frost::{ConfirmedObjectFrostRead, GlobalObjectMarks, ObjectContactOutcome, ObjectFrostContact};
use global_session_bridge::{GlobalSessionBridge, SessionFrameAuthority, SessionRole, SessionSpawn, SessionStart};
use global_session_controls::{ControlFrame, ControlObstacleActor, ControlsTick, GlobalSessionControls};
use global_vegetation_icicles::owner_tree_bank::VerifiedOwnerTreeBank;
use global_object_heat::{
    BodyHeatAim, HeatTarget, PulseOutcome, dispatch_consumed_pulse, resolve_heat_target,
};
use global_preview_audio::{
    GlobalAudioConfig, GlobalAudioCues, GlobalAudioFrame, GlobalPreviewAudio, GlobalToolAudioInput,
};
use global_streaming_render::{
    GlobalStreamBudget, GlobalStreamChunkPart, GlobalStreamMaterials, GlobalStreamRender,
    GlobalStreamingRenderPlugin, GlobalStreamingRenderSet, GlobalStreamingStageSet, GlobalStreamingPublishSet, SnowPairPermit, GlobalWaterPlugin, GlobalWaterQuality,
    GlobalWaterSettings, StreamSurfaceLayer,
};
use global_tool_presentation::{
    GlobalToolFrame, Present as ToolPresent, ToolContact, ToolFrameInput, ToolView,
};
use global_vegetation_caps::GlobalVegetationCaps;
use layout::{ForestLayout, ForestLayoutSettings, VegetationKind, VillageId};
use preview_aim::AimRay;
use preview_economy::{ForestEconomy, ToolUse};
use preview_global_layout::{PatchBasis, PatchBounds, project_patch};
use preview_scene_contact::{SceneContactQuery, SceneContactTag};
use preview_streaming_mesh::LocalFrame;
use preview_streaming_mesh::{ChunkMeshRequest, build_chunk_mesh};
use preview_world_support::{DoorOpening, WorldSupport};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    net::SocketAddrV4,
    io::{Read, Write},
    sync::Arc,
};
use streaming::ChunkId;
use terrain::ForestTerrain;
use thaw::{FINE_FACE_RESOLUTION, FrostSurface, ThawDelta};
const RADIUS: f64 = 2000.; // exact legacy/proof geometry
// A single process has one immutable selected world. The UI requests a
// supervised relaunch before any owner exists, never a terrain hot-swap.
static ACTIVE_WORLD_GEOMETRY:std::sync::OnceLock<(f64,u32)>=std::sync::OnceLock::new();
fn active_world_radius_m()->f64{ACTIVE_WORLD_GEOMETRY.get().map_or(RADIUS,|g|g.0)}
fn active_world_face_resolution()->u32{ACTIVE_WORLD_GEOMETRY.get().map_or(FINE_FACE_RESOLUTION,|g|g.1)}
use global_save_adapter::planet_size::{PlanetSize,PlanetSizeProfile,PlanetSizeProfiles};
#[derive(Resource)]
struct NativePlanetSelection{
    profiles:PlanetSizeProfiles,
    selected:PlanetSizeProfile,
    seed:u64,
    can_restart:bool,
    guest_bootstrap_only:bool,
    bootstrap_join:Option<native_size_invite::SelectedJoinTicket>,
}
impl NativePlanetSelection{
    fn requested(root:&Path,product:bool)->Result<Option<Self>,String>{
        let key=std::env::var_os("FOREST_PLANET_SIZE");
        let generation_v2=match std::env::var_os("FOREST_PLANET_GENERATION_V2"){
            None=>false,Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
            _=>return Err("FOREST_PLANET_GENERATION_V2 must be 0 or 1".into()),
        };
        let restart=match std::env::var_os("FOREST_PLANET_SIZE_RESTART"){
            None=>false,Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
            _=>return Err("FOREST_PLANET_SIZE_RESTART must be 0 or 1".into()),
        };
        let join=std::env::var_os("FOREST_PLANET_JOIN_FILE");
        let handoff=std::env::var_os("FOREST_PLANET_JOIN_HANDOFF");
        if key.is_none(){
            if generation_v2||restart||join.is_some()||handoff.is_some(){return Err("selected size bootstrap requires explicit FOREST_PLANET_SIZE".into());}
            return Ok(None);
        }
        let key=key.unwrap();
        if product||std::env::var("FOREST_FIELDBOOK").as_deref()!=Ok("1")
            ||std::env::var("FOREST_FIELDBOOK_EXTENDED").as_deref()!=Ok("1")
            ||std::env::var("FOREST_FIELDBOOK_NORMAL_WORLD").as_deref()!=Ok("1")
            ||!(std::env::var("FOREST_FIELDBOOK_NORMAL_STATION_COMPACT").as_deref()==Ok("1")
                ||std::env::var("FOREST_FIELDBOOK_HD_COMBINED_V17").as_deref()==Ok("1")){
            return Err("selected size requires explicit original compact fieldbook Station Solo or V17 network candidate".into());
        }
        if handoff.is_some()&&!restart||join.is_some()&&!restart{
            return Err("automatic size handoff requires supervised selected launcher".into());
        }
        // Never reinterpret a V1 slot or an invitation as a curated V2 world.
        if generation_v2 && (restart || join.is_some() || handoff.is_some()
            || ["FOREST_FIELDBOOK_NORMAL_STATION","FOREST_FIELDBOOK_NORMAL_STATION_COMPACT",
                "FOREST_FIELDBOOK_NORMAL_STATION_INDUSTRY","FOREST_FIELDBOOK_GAS_GENERATOR",
                "FOREST_FIELDBOOK_ROBOT_POWER","FOREST_FIELDBOOK_PAGED_GROUND"]
                .iter().any(|key|std::env::var(key).as_deref()!=Ok("1"))
            || ["FOREST_FIELDBOOK_HD_SANDBOX","FOREST_FIELDBOOK_HD_NETWORK_V16",
                "FOREST_FIELDBOOK_HD_COMBINED_V17","FOREST_FIELDBOOK_HD_COMBINED_GENERATOR",
                "FOREST_FIELDBOOK_COMPACT_SOLO","FOREST_FIELDBOOK_COMPACT_NETWORK",
                "FOREST_FIELDBOOK_COMPACT_EXTENDED_NETWORK","FOREST_FIELDBOOK_LOCAL_SPLIT"]
                .iter().any(|key|std::env::var_os(key).is_some_and(|v|v!="0"))
            || ["FOREST_BOOK_PAGED_SOLO_SLOT","FOREST_BOOK_PAGED_HOST_SLOT",
                "FOREST_BOOK_PAGED_LOCAL_SPLIT_SLOT","FOREST_SESSION_ROLE","FOREST_SESSION_RESUME",
                "FOREST_BOOK_TICKET_OUT","FOREST_BOOK_HOST_IP","FOREST_BOOK_HOST_PORT",
                "FOREST_SESSION_TICKET_IN","FOREST_SESSION_TICKET_OUT"]
                .iter().any(|key|std::env::var_os(key).is_some())
            || std::env::var_os("FOREST_BOOK_PAGED_V2_SOLO_SLOT").is_none()
            || std::env::var_os("FOREST_SESSION_NETWORK_SCOPE").is_some_and(|v|v!="local")){
            return Err("Curated V2 requires explicit isolated local Paged Originalstation/Generator Solo and its private V2 slot".into());
        }
        let profiles=PlanetSizeProfiles::load(root)?;
        let key=PlanetSize::from_key(key.to_str().ok_or("invalid planet size key")?).ok_or("unknown planet size key")?;
        let mut selected=profiles.get(key);
        if generation_v2{selected=selected.with_curated_layout();}
        let scope=preview_coop::TransportScope::from_label(&std::env::var("FOREST_SESSION_NETWORK_SCOPE").unwrap_or_else(|_|"local".into()))?;
        let bootstrap_join=if let Some(path)=join {
            if std::env::var("FOREST_FIELDBOOK_HD_COMBINED_V17").as_deref()!=Ok("1"){return Err("selected size invite requires V17 Guest route".into());}
            let hint=native_size_invite::read_selected_join_ticket(Path::new(&path),scope,&profiles)?
                .ok_or("selected size requires V2 private invitation, no legacy guessing")?;
            if hint.size()!=selected{return Err("supervised Guest relaunch size differs from Host invitation".into());}
            selected=hint.size();Some(hint)
        }else{None};
        let seed=bootstrap_join.as_ref().map_or(42,|t|t.seed());
        Ok(Some(Self{profiles,selected,seed,can_restart:restart,guest_bootstrap_only:bootstrap_join.is_some(),bootstrap_join}))
    }
    fn ui_read(&self,allowed:bool)->cozy_menu::ForestSizeRead{
        let selected=match self.selected.size(){PlanetSize::Small=>cozy_menu::ForestPlanetSize::Small,PlanetSize::Medium=>cozy_menu::ForestPlanetSize::Medium,PlanetSize::Large=>cozy_menu::ForestPlanetSize::Large};
        let dimensions=PlanetSize::ALL.map(|size|{
            let p=self.profiles.get(size);
            cozy_menu::ForestSizeDimensions{diameter_m:p.diameter_m().round() as u32,area_m2:p.area_m2().round() as u64}
        });
        cozy_menu::ForestSizeRead{selected,can_choose:allowed&&self.can_restart&&!self.guest_bootstrap_only,dimensions}
    }
}
fn selected_size_restart_exit(size:cozy_menu::ForestPlanetSize)->u8{
    match size{cozy_menu::ForestPlanetSize::Small=>41,cozy_menu::ForestPlanetSize::Medium=>42,cozy_menu::ForestPlanetSize::Large=>43}
}
#[test]
fn selected_planet_size_read_is_actual_profile_and_guest_has_no_local_choice(){
    let profiles=PlanetSizeProfiles::from_toml(include_str!("../assets/balancing.toml")).unwrap();
    let mut selected=NativePlanetSelection{selected:profiles.get(PlanetSize::Medium),profiles,seed:42,can_restart:true,
        guest_bootstrap_only:false,bootstrap_join:None};
    let read=selected.ui_read(true);
    assert_eq!(read.selected,cozy_menu::ForestPlanetSize::Medium);
    assert!(read.valid()&&read.can_choose);
    for (i,p) in selected.profiles.iter().enumerate(){
        assert_eq!(read.dimensions[i].diameter_m,p.diameter_m().round() as u32);
        assert_eq!(read.dimensions[i].area_m2,p.area_m2().round() as u64);
    }
    assert_eq!(cozy_menu::ForestPlanetSize::ALL.map(selected_size_restart_exit),[41,42,43]);
    assert!(!selected.ui_read(false).can_choose); // active owner/transition
    selected.guest_bootstrap_only=true;
    assert!(!selected.ui_read(true).can_choose);
}
/// Handoff contains only the explicitly selected private invitation path,
/// never its token. The supervising launcher consumes exactly this one file.
fn request_selected_guest_restart(path:&Path,hint:&native_size_invite::SelectedJoinTicket)->Result<(),String>{
    let source=private_join_path(path)?;
    let target=std::env::var_os("FOREST_PLANET_JOIN_HANDOFF").ok_or("selected launcher did not supply private Guest handoff")?;
    let target=private_join_path(Path::new(&target))?;
    let source=source.to_str().ok_or("invalid selected invitation path text")?;
    if source.contains(['\n','\r'])||source.len()>3500{return Err("invalid selected invitation path framing".into());}
    let mut options=std::fs::OpenOptions::new();options.write(true).create_new(true);
    #[cfg(unix)] {use std::os::unix::fs::OpenOptionsExt;options.mode(0o600);}
    let mut file=options.open(target).map_err(|_|"private selected Guest handoff already occupied or unavailable")?;
    file.write_all(format!("FOREST_PLANET_JOIN_RESTART_V1\n{}\n{}\n",hint.size().size().key(),source).as_bytes())
        .and_then(|_|file.sync_all()).map_err(|_|"private selected Guest handoff write failed".into())
}
const DECOR_RADIUS: f64 = 140.; // local presentation budget, not game balance
const DECOR_RECENTER: f64 = 60.;
const SNOW_M: f64 = 0.15;
// One additional, bounded CPU mesh stage per active streamer group, never
// a full planet mesh. Existing earth meshes are not modified or replaced.
const SNOW_BUILDS_PER_FRAME: usize = 6;

#[derive(Resource)]
struct GlobePlay {
    runtime: GlobalGameplayRuntime,
    frost: FrostSurface,
    economy: ForestEconomy,
    // Sole current active object mark authority. Future session owners must move
    // this field, not register a second mutable marks resource.
    object_marks: GlobalObjectMarks,
    // Last fresh exact host-local witness; never a persisted or replayable ledger.
    last_vehicle_witness: Option<(ThawDelta, thaw::BeforeTiles)>,
    queued_foot: Option<QueuedFoot>,
    object_scene_frame: Option<LocalFrame>,
    visual_change_sequence: u64,
    exposed_ground_frames: u64,
    // Large vehicle tracks retain only touched render chunks, never the whole tile history.
    coverage: Option<BTreeSet<ChunkId>>,
    pending: SnowDirtyQueue,
    snow_ready: bool,
    revision: u64,
    total_receipts: u64,
    zero_receipts: u64,
    grounded_distance: f64,
    valid_contact: bool,
    foot_tool: Option<ToolFrameInput>,
    foot_use: ToolUse,
    foot_controls: bool,
    foot_held: bool,
    foot_receipt: Option<u64>,
    shop: bool,
    shop_cursor: usize,
    status: String,
    fatal_visual: bool,
    root: PathBuf,
}
impl GlobePlay {
    /// Call synchronously after each actual vehicle frost operation, before any
    /// later operation can mutate the touched tiles. No new heat or payment.
    /// A later story owner must consume each witness here, not replay the last one.
    fn notice_vehicle_delta(
        &mut self,
        delta: &ThawDelta,
        before: &thaw::BeforeTiles,
        stream: &GlobalStreamRender,
    ) -> Result<(), String> {
        let surface = &self.frost;
        let version = if surface.face_resolution() > 8192 {
            thaw::FINE_FROST_VERSION
        } else {
            thaw::FROST_VERSION
        };
        if delta.version != version
            || delta.radius_m.to_bits() != surface.radius_m().to_bits()
            || delta.face_resolution != surface.face_resolution()
            || !delta.newly_thawed_m2.is_finite()
            || delta.newly_thawed_m2 < 0.
            || before.len() != delta.changed_tiles.len()
            || (delta.changed_cells == 0) != (delta.newly_thawed_m2 == 0.)
        {
            return Err("foreign or malformed vehicle frost witness".into());
        }
        let edge = surface.tile_edge();
        let limit = surface.face_resolution() / edge;
        let mut keys = BTreeSet::new();
        let mut changed = 0u64;
        let mut area = 0f64;
        let mut correction = 0f64;
        for tile in &delta.changed_tiles {
            if tile.key.x >= limit || tile.key.y >= limit || !keys.insert(tile.key) {
                return Err("foreign or repeated vehicle frost tile".into());
            }
            if let thaw::FrostTileState::Mixed(v) = &tile.state {
                if v.len() != (edge * edge) as usize {
                    return Err("vehicle frost tile shape".into());
                }
            }
            let start = changed;
            for y in 0..edge {
                for x in 0..edge {
                    let c = thaw::FrostCell {
                        face: tile.key.face,
                        x: tile.key.x * edge + x,
                        y: tile.key.y * edge + y,
                    };
                    let next = match &tile.state {
                        thaw::FrostTileState::Clear => 0,
                        thaw::FrostTileState::Mixed(v) => v[(y * edge + x) as usize],
                    };
                    let old = before
                        .frost_cell(c)
                        .ok_or("vehicle frost witness missing cell")?;
                    if surface.frost_cell(c) != Some(next) || old < next {
                        return Err("vehicle frost witness stale or not monotone".into());
                    }
                    if old > next {
                        changed += 1;
                        let amount = surface.cell_area_m2(c).ok_or("vehicle frost cell area")?
                            * f64::from(old - next)
                            / f64::from(thaw::FULL_FROST);
                        let compensated = amount - correction;
                        let updated = area + compensated;
                        correction = (updated - area) - compensated;
                        area = updated;
                    }
                }
            }
            if changed == start {
                return Err("vehicle frost witness unchanged tile".into());
            }
        }
        let tolerance = (2e-8 + area.abs().max(delta.newly_thawed_m2.abs()) * 1e-10)
            .max(changed as f64 * surface.radius_m().powi(2) * f64::EPSILON * 8.);
        if changed != delta.changed_cells || (area - delta.newly_thawed_m2).abs() > tolerance {
            return Err("vehicle frost witness count or area mismatch".into());
        }
        self.notice_delta(delta, stream)?;
        self.last_vehicle_witness = Some((delta.clone(), before.clone()));
        Ok(())
    }

    fn notice_delta(
        &mut self,
        delta: &ThawDelta,
        stream: &GlobalStreamRender,
    ) -> Result<(), String> {
        if delta.changed_cells == 0 {
            return Ok(());
        }
        notice_snow_delta(&mut self.pending,delta,stream)?;
        if let Some(chunks) = &mut self.coverage {
            fleet::remember(chunks, &self.frost, stream.state().grid(), &delta.changed_tiles)?;
        }
        self.revision = self
            .revision
            .checked_add(1)
            .ok_or("frost revision overflow")?;
        Ok(())
    }
}
/// Exact live, operation-local receipt route. Deferred scheduler work must
/// never call this: only the already accepted canonical authority does.
fn notice_snow_delta(pending:&mut SnowDirtyQueue,delta:&ThawDelta,stream:&GlobalStreamRender)->Result<(),String>{
    if delta.changed_cells==0{return Ok(());}
    let dirty=DirtyFrostTiles::from_delta(delta)?;
    pending.receipt(dirty_snow_chunks(&dirty,stream.state().grid(),&stream.snow_candidate_chunks())?)
}
fn notice_snow_receipts<'a>(pending:&mut SnowDirtyQueue,stream:&GlobalStreamRender,
    deltas:impl IntoIterator<Item=&'a ThawDelta>,
    trace:Option<(forest_perf_probe::TracePulseId,&mut Option<TraceSnowPending>)>)->Result<(),String>{
    let mut ids=BTreeSet::new();
    let result=route_confirmed_receipts(&mut ids,stream.state().grid(),&stream.snow_candidate_chunks(),deltas);
    // Keep already routed, real earlier receipts even if a later malformed
    // delta forces the caller's existing fail-closed visual path. A trace
    // association requires the full actual routing to succeed, unlike dirtiness.
    if let Some((pulse,slot))=trace.filter(|_|result.is_ok()&&!ids.is_empty()){
        pending.receipt(ids.iter().copied())?;
        let rows=slot.get_or_insert_with(TraceSnowPending::default);
        rows.retain(|id,parent,request,frontier|pending.contains(&id)&&pending.frontier(id)==frontier
            &&stream.active_entities(id).is_some_and(|(active,_)|active==parent)&&stream.active_request(id)==Some(request));
        for id in ids{
            // Live active Earth only, not hidden staged requests or future
            // residency; the exact published row may retire before submit.
            if let Some(((parent,_),request))=stream.active_entities(id).zip(stream.active_request(id)){
                rows.record(id,parent,request,pending.frontier(id),pulse);
            }
        }
        result
    }else{pending.receipt(ids)?;result}
}
#[derive(Component)]
struct SolidSceneRoot;
#[derive(Resource)]
struct PairedSnowEnabled;
#[derive(Resource)]
struct GlobeSnow {
    material: Handle<StandardMaterial>,
    resident: BTreeMap<ChunkId, SnowResident>,
    // Hidden exact next-request shell, not a second renderer. All meshes
    // are children of the existing stream's hidden Earth entities.
    staged: BTreeMap<ChunkId,SnowResident>,
    staged_dirty:BTreeSet<ChunkId>,
    // Retry scratch is separate from published meshes. An old shell stays
    // resident until its exact replacement is complete.
    active_refinement: BTreeMap<ChunkId, PendingSnowRefinement>,
    staged_refinement: BTreeMap<ChunkId, PendingSnowRefinement>,
    // Successful exact geometry can be reused on the next local heat
    // frontier. Separate from pending/readiness so cached residents remain
    // current. All witnesses are still revalidated in the exact builder.
    completed_refinement: BTreeMap<(bool, ChunkId), PendingSnowRefinement>,
    frost_owner:Option<SnowFrostOwner>,
    async_snow: SnowAsync,
    schedule: SnowScheduler,
    // One cooperative cancellation token for the exact in-flight group.
    // It can stop private obsolete work, never grant publication/readiness.
    active_group_cancel:Option<(SnowGroupKey,Arc<std::sync::atomic::AtomicBool>)>,
    cpu_heightfield_leases:[Option<CpuHeightfieldLeaseProof>;2],
}
/// Scheduling-only per-row lease. Old CPU row and pending bit remain exact
/// fallback debt until CPU publication; this is never a gameplay/receipt or
/// mesh-current stamp. Counters are scoped to this one actual owner/row.
#[derive(Clone,Copy,Debug)]
struct CpuHeightfieldLeaseProof {
    pub chunk:ChunkId,pub world:replica::WorldIdentity,pub epoch:u64,
    pub parent:Entity,pub request:ChunkMeshRequest,pub source:u64,pub frontier:u64,
    pub baseline_built_tick:u64,pub suppressed:u64,pub submitted:u64,pub discarded:u64,
    pub recovered:u64,pub owed:bool,pub active:bool,
}
impl CpuHeightfieldLeaseProof {
    fn same_row(self,world:replica::WorldIdentity,epoch:u64,chunk:ChunkId,parent:Entity,request:ChunkMeshRequest)->bool {
        self.world==world&&self.epoch==epoch&&self.chunk==chunk&&self.parent==parent&&self.request==request
    }
    fn blocks(self,id:ChunkId)->bool{self.active&&self.owed&&self.chunk==id}
    fn note_dirty(&mut self,source:u64,frontier:u64,eligible:bool){
        self.source=source;self.frontier=frontier;self.active=true;
        if eligible{self.owed=true;self.suppressed=self.suppressed.saturating_add(1);}
    }
    fn note_cpu_submission(&mut self,id:ChunkId,parent:Entity,request:ChunkMeshRequest,frontier:u64){
        if self.chunk==id&&self.parent==parent&&self.request==request{
            self.frontier=frontier;self.submitted=self.submitted.saturating_add(1);
        }
    }
    fn note_cpu_publication(&mut self,id:ChunkId,parent:Entity,request:ChunkMeshRequest,frontier:u64){
        if self.chunk==id&&self.parent==parent&&self.request==request&&self.frontier==frontier&&self.owed&&!self.active{
            self.frontier=frontier;self.owed=false;self.recovered=self.recovered.saturating_add(1);
            info!("SNOW_GPU_CPU_LEASE RECOVERED chunk={id:?} source={} frontier={frontier}",self.source);
        }
    }
}
fn gpu_cpu_lease_enabled()->bool {
    static ON:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
    *ON.get_or_init(||architecture_switch("FOREST_SNOW_HEIGHTFIELD_LEASE"))
}
fn gpu_multi_region_enabled()->bool {
    static ON:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
    *ON.get_or_init(||gpu_cpu_lease_enabled()&&architecture_switch("FOREST_SNOW_VIRTUAL_PAGES")&&architecture_switch("FOREST_SNOW_MULTI_REGION"))
}
struct PendingSnowRefinement {
    parent: Entity,
    request: ChunkMeshRequest,
    cache: ExactRefinementCache,
    attempts: usize,
    progress: SnowRetryProgress,
    // Opt-in capacity diagnosis runs at most once for this exact row/frontier.
    page_diagnostic_done: bool,
    simple_visual:bool,
    local_frontier: u64,
    last_used_tick: u64,
    seam: SnowSeamBuild,
}
/// A finite progress allowance for this exact row/frontier. A retry earns
/// credit only when the actual complete original-triangle witness set grows
/// beyond its former high-water mark with at least one never-seen ID. Reorder,
/// eviction/recomputation, same-size replacement and log counters earn no credit.
#[derive(Default)]
struct SnowRetryProgress {
    original_count: usize,
    seen: Vec<u64>,
    high_water: usize,
    no_progress: usize,
}
impl SnowRetryProgress {
    const MAX_NO_PROGRESS_RETRIES:usize=64;
    fn can_retry(&self,attempts:usize)->bool {
        self.no_progress<Self::MAX_NO_PROGRESS_RETRIES
            && attempts<self.original_count.saturating_add(Self::MAX_NO_PROGRESS_RETRIES)
    }
    fn record(&mut self,original_count:usize,exact:&[usize])->bool {
        // Largest supported chunk is 128x128 cells, two original triangles
        // each. The actual generated count may be smaller at stitched edges.
        let progress=(|| {
            if original_count==0||original_count>2*128*128||exact.len()>original_count
                ||(self.original_count!=0&&self.original_count!=original_count){return None;}
            let mut observed=vec![0u64;original_count.div_ceil(64)];
            for &id in exact {
                if id>=original_count{return None;}
                let word=&mut observed[id/64];let bit=1u64<<(id%64);
                if *word&bit!=0{return None;}
                *word|=bit;
            }
            if self.original_count==0 {self.original_count=original_count;self.seen=vec![0;observed.len()];}
            let novel=observed.iter().zip(&self.seen).any(|(new,old)|new&!old!=0);
            let grew=novel&&exact.len()>self.high_water;
            for (known,now) in self.seen.iter_mut().zip(observed){*known|=now;}
            self.high_water=self.high_water.max(exact.len());
            Some(grew)
        })().unwrap_or(false);
        if !progress{self.no_progress=self.no_progress.saturating_add(1);}
        progress
    }
}
// Actual outer Neighbor deferrals only, derived from the generated original
// triangle edge membership. Witnesses remain private until every active
// reciprocal edge in the bounded group validates. Ordinary jobs preserve
// every outer chord.
#[derive(Default)]
struct SnowSeamBuild {
    open:BTreeSet<streaming::ChunkEdge>,
    needed:BTreeSet<streaming::ChunkEdge>,
    witnesses:BTreeMap<streaming::ChunkEdge,global_frost_render::GlobalFrostOuterSeam>,
}
struct SnowDeferred {
    detail:String,
    original_count:usize,
    // Actual accepted exact original IDs from the complete candidate scan,
    // not requested rows, cache count, diagnostic sample or publication.
    exact:Vec<usize>,
}
impl PendingSnowRefinement {
    fn take(row: Option<Self>, parent: Entity, request: ChunkMeshRequest, local_frontier: u64) -> Self {
        let mut row = row.filter(|r| r.parent == parent && r.request == request)
            .unwrap_or_else(|| Self { parent, request, cache: ExactRefinementCache::default(), attempts: 0, progress:SnowRetryProgress::default(), page_diagnostic_done:false,simple_visual:false, local_frontier, last_used_tick: 0, seam:SnowSeamBuild::default() });
        if row.local_frontier != local_frontier { row.attempts = 0; row.progress=SnowRetryProgress::default(); row.page_diagnostic_done=false; row.local_frontier = local_frontier;row.seam=SnowSeamBuild::default(); }
        row.simple_visual=false;
        row
    }
    fn eligible(&self, local_frontier: u64) -> bool {
        self.progress.can_retry(self.attempts) || self.local_frontier != local_frontier
    }
    fn retain_live(rows: &mut BTreeMap<ChunkId, Self>, wanted: &BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>) {
        rows.retain(|id, r| wanted.get(id) == Some(&(r.parent, r.request)));
    }
    fn defer(mut self, rows: &mut BTreeMap<ChunkId, Self>, id: ChunkId, deferred: &SnowDeferred) -> bool {
        self.attempts = self.attempts.saturating_add(1);
        let detail=&deferred.detail;
        let _grew=self.progress.record(deferred.original_count,&deferred.exact);
        if self.attempts == 1 || self.attempts % 60 == 0 {
            info!("E247_CONTOUR_RETRY id={id:?} attempt={} no_progress={} exact_high_water={} {detail}", self.attempts,self.progress.no_progress,self.progress.high_water);
        }
        // The first near jobs get persistent work; bounds survive arbitrarily
        // many newly dirty chunks. Remaining jobs take a freed slot later.
        let blocked = !self.progress.can_retry(self.attempts);
        if blocked {
            warn!("E247_CONTOUR_BLOCKED id={id:?} attempts={} no_progress={} exact_high_water={} exact contour still pending; {detail}",self.attempts,self.progress.no_progress,self.progress.high_water);
        }
        if blocked || rows.values().filter(|row| row.cache.allocated_payload_bytes() > 0).count() >= SNOW_BUILDS_PER_FRAME {
            // Keep the tiny retry/blocked marker for every live request, but
            // never retain more than the per-frame number of owned caches.
            self.cache.clear();
        }
        rows.insert(id, self);
        blocked
    }
    fn completed(&self, id: ChunkId) {
        if self.attempts > 0 {
            info!("E247_CONTOUR_RECOVERED id={id:?} attempts={}", self.attempts);
        }
    }
}
impl GlobeSnow {
    fn cpu_heightfield_lease_proof(&self)->Option<CpuHeightfieldLeaseProof>{self.cpu_heightfield_leases[0]}
    fn gpu_cpu_blocks(&self,id:ChunkId)->bool{self.cpu_heightfield_leases.iter().flatten().any(|p|p.blocks(id))}
    fn gpu_cpu_submit(&mut self,id:ChunkId,parent:Entity,request:ChunkMeshRequest,frontier:u64){
        for p in self.cpu_heightfield_leases.iter_mut().flatten(){p.note_cpu_submission(id,parent,request,frontier);}
    }
    fn gpu_cpu_publish(&mut self,id:ChunkId,parent:Entity,request:ChunkMeshRequest,frontier:u64){
        for p in self.cpu_heightfield_leases.iter_mut().flatten(){p.note_cpu_publication(id,parent,request,frontier);}
    }
    fn gpu_cpu_discard(&mut self,id:ChunkId){
        for p in self.cpu_heightfield_leases.iter_mut().flatten().filter(|p|p.blocks(id)){
            p.discarded=p.discarded.saturating_add(1);
            info!("SNOW_GPU_CPU_LEASE DISCARD chunk={id:?} frontier={}",p.frontier);
        }
    }
    fn cancel_active_group(&mut self){
        if let Some((_,flag))=self.active_group_cancel.take(){flag.store(true,std::sync::atomic::Ordering::Relaxed);}
    }
    // At most a few recent complete active/staged caches; payload is
    // measured, not estimated by triangle count. No unbounded world ledger.
    const MAX_COMPLETED_CACHE_BYTES: usize = 64 * 1024 * 1024;
    fn take_refinement(&mut self, staged: bool, id: ChunkId, parent: Entity, request: ChunkMeshRequest, local_frontier: u64) -> PendingSnowRefinement {
        let pending = if staged { self.staged_refinement.remove(&id) } else { self.active_refinement.remove(&id) };
        let completed = self.completed_refinement.remove(&(staged, id));
        PendingSnowRefinement::take(pending.or(completed),parent,request,local_frontier)
    }
    fn remember_refinement(&mut self, staged: bool, id: ChunkId, mut row: PendingSnowRefinement, tick: u64) {
        row.completed(id);
        if row.cache.allocated_payload_bytes() == 0 { return; }
        row.attempts = 0;
        row.progress=SnowRetryProgress::default();
        row.seam=SnowSeamBuild::default();
        row.last_used_tick = tick;
        self.completed_refinement.insert((staged,id),row);
        while self.completed_refinement.len() > SNOW_BUILDS_PER_FRAME
            || self.completed_refinement.values().map(|r|r.cache.allocated_payload_bytes()).sum::<usize>() > Self::MAX_COMPLETED_CACHE_BYTES {
            let Some(key) = self.completed_refinement.iter().min_by_key(|(_,r)|r.last_used_tick).map(|(k,_)|*k) else { break; };
            self.completed_refinement.remove(&key);
        }
    }
    fn retain_completed(&mut self, active: &BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>, staged: &BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>) {
        self.completed_refinement.retain(|(is_staged,id),r|
            (if *is_staged { staged } else { active }).get(id)==Some(&(r.parent,r.request)));
    }
}
#[cfg(test)]
mod snow_frontier_regressions{
    use super::*;
    fn request(id:ChunkId,segments:u16,lod:streaming::ChunkLod)->ChunkMeshRequest{
        ChunkMeshRequest{
            ticket:streaming::ChunkTicket{chunk:id,stream_epoch:1,generation:u64::from(segments)},
            spec:preview_streaming_mesh::ChunkMeshSpec{id,grid_side:8,lod,segments,edge_segments:[8;4]},
        }
    }
    #[test]fn stale_pair_scratch_keeps_only_live_same_epoch_active_rows(){
        let id=ChunkId(0);let parent=Entity::PLACEHOLDER;
        let old=request(id,16,streaming::ChunkLod::Near);
        let key=SnowJobKey{epoch:3,staged:false,id,parent,request:old,frontier:5};
        let mut active=BTreeMap::from([(id,(parent,old))]);let staged=BTreeMap::new();
        assert!(stale_active_pair_scratch_current(key,3,&active,&staged,5,true));
        assert!(stale_active_pair_scratch_current(key,3,&active,&staged,6,true));
        assert!(!stale_active_pair_scratch_current(key,3,&active,&staged,4,true));
        assert!(!stale_active_pair_scratch_current(key,4,&active,&staged,6,true));
        assert!(!stale_active_pair_scratch_current(key,3,&active,&staged,6,false));
        assert!(!stale_active_pair_scratch_current(SnowJobKey{staged:true,..key},3,&active,&staged,6,true));
        active.insert(id,(parent,request(id,8,streaming::ChunkLod::Mid)));
        assert!(!stale_active_pair_scratch_current(key,3,&active,&staged,6,true));
        active.clear();assert!(!stale_active_pair_scratch_current(key,3,&active,&staged,6,true));
    }
    #[test]fn exact_active_seam_graph_closes_actual_plasma_three_row_chain_and_rejects_foreign_or_unbounded(){
        use streaming::ChunkEdge::{VMin,VMax,UMax};
        // Actual native second Plasma contact at a same-face Near/Near chain.
        let grid=streaming::ChunkGrid::new(56).unwrap();
        let (a,b,c)=(ChunkId(18130),ChunkId(18186),ChunkId(18242));
        assert_eq!(grid.neighbor(b,VMin),Some(a));assert_eq!(grid.neighbor(b,VMax),Some(c));
        let row=|id,demands:BTreeMap<streaming::ChunkEdge,Option<ChunkId>>|{
            let mut r=request(id,32,streaming::ChunkLod::Near);r.spec.grid_side=grid.side();
            ActiveSnowGroupRow{key:SnowJobKey{epoch:3,staged:false,id,parent:Entity::PLACEHOLDER,request:r,frontier:5},pending:true,demands}
        };
        let mut rows=BTreeMap::from([(a,row(a,BTreeMap::from([(VMax,Some(b))]))),
            (b,row(b,BTreeMap::from([(VMin,Some(a)),(VMax,None)]))),
            (c,row(c,BTreeMap::new()))]);
        let plan=|rows:&BTreeMap<_,_>|collect_active_snow_group(grid,b,|id|rows.get(&id).cloned());
        let group=plan(&rows).expect("closed actual three-member seam group");
        assert_eq!(group.rows.iter().map(|r|r.id).collect::<Vec<_>>(),vec![a,b,c]);
        assert_eq!(group.links.len(),2);assert_eq!(group_member_edges(&group,b),BTreeSet::from([VMin,VMax]));
        let wanted=rows.iter().map(|(&id,r)|(id,(r.key.parent,r.key.request))).collect();
        assert!(group.current(3,&wanted,&BTreeMap::new(),|_|(5,true)));
        assert!(!group.current(3,&wanted,&BTreeMap::new(),|id|if id==c{(6,true)}else{(5,true)}));
        rows.get_mut(&a).unwrap().pending=false;assert!(plan(&rows).is_some()); // only prior published dependency
        rows.get_mut(&c).unwrap().pending=false;assert!(plan(&rows).is_none()); // new edge needs real pending neighbor
        rows.get_mut(&c).unwrap().pending=true;
        rows.get_mut(&c).unwrap().key.request.spec.segments=16;assert!(plan(&rows).is_none());
        rows.get_mut(&c).unwrap().key.request.spec.segments=32;
        rows.get_mut(&a).unwrap().demands.clear();assert!(plan(&rows).is_none()); // no reciprocal actual published edge
        rows.get_mut(&a).unwrap().demands.insert(VMax,Some(b));
        rows.get_mut(&c).unwrap().key.epoch=4;assert!(plan(&rows).is_none());
        let mut long=BTreeMap::new();let seed=ChunkId(56*5+2);let mut id=seed;
        for i in 0..=MAX_ACTIVE_SNOW_GROUP{
            let edges=if i<MAX_ACTIVE_SNOW_GROUP{BTreeMap::from([(UMax,None)])}else{BTreeMap::new()};
            long.insert(id,row(id,edges));id=grid.neighbor(id,UMax).unwrap();
        }
        assert!(collect_active_snow_group(grid,seed,|id|long.get(&id).cloned()).is_none());
    }
    #[test]fn blocked_active_and_staged_retry_only_for_local_receipt_or_replaced_request(){
        let a=ChunkId(0);let b=ChunkId(100);let parent=Entity::PLACEHOLDER;
        let old=request(a,16,streaming::ChunkLod::Near);let next=request(a,8,streaming::ChunkLod::Mid);
        let mut dirty=SnowDirtyQueue::default();dirty.receipt([a]).unwrap();let f=dirty.frontier(a);
        let mut active=PendingSnowRefinement::take(None,parent,old,f);
        let mut staged=PendingSnowRefinement::take(None,parent,next,f);
        active.progress.no_progress=SnowRetryProgress::MAX_NO_PROGRESS_RETRIES;
        staged.progress.no_progress=SnowRetryProgress::MAX_NO_PROGRESS_RETRIES;
        dirty.receipt([b]).unwrap();
        assert!(!active.eligible(dirty.frontier(a)));assert!(!staged.eligible(dirty.frontier(a)));
        dirty.insert(a);assert_eq!(dirty.frontier(a),f);
        let replacement=PendingSnowRefinement::take(Some(active),parent,next,f);
        assert_eq!(replacement.attempts,0);
        dirty.receipt([a]).unwrap();
        assert!(staged.eligible(dirty.frontier(a)));
        let staged=PendingSnowRefinement::take(Some(staged),parent,next,dirty.frontier(a));
        assert_eq!(staged.attempts,0);
    }
    #[test]fn gpu_cpu_lease_never_relabels_cpu_fallback_or_retires_debt_on_stale_publication(){
        let chunk=ChunkId(0);let q=request(chunk,32,streaming::ChunkLod::Near);
        let parent=Entity::PLACEHOLDER;let world=replica::WorldIdentity{epoch:3,profile:7};
        let mut p=CpuHeightfieldLeaseProof{chunk,world,epoch:5,parent,request:q,source:8,frontier:2,
            baseline_built_tick:19,suppressed:0,submitted:0,discarded:0,recovered:0,owed:false,active:true};
        assert!(!p.blocks(chunk));p.note_dirty(9,3,true);assert!(p.blocks(chunk));assert!(!p.blocks(ChunkId(1)));
        assert_eq!((p.source,p.frontier,p.baseline_built_tick,p.suppressed),(9,3,19,1));
        p.note_cpu_publication(chunk,parent,q,3);assert!(p.owed);assert_eq!(p.recovered,0);
        p.active=false;p.note_cpu_publication(chunk,parent,q,2);assert!(p.owed);
        p.note_cpu_submission(chunk,parent,q,4);assert_eq!(p.submitted,1);
        p.note_cpu_publication(chunk,parent,q,3);assert!(p.owed);
        p.note_cpu_publication(chunk,parent,q,4);assert!(!p.owed);assert_eq!(p.recovered,1);
        assert!(!p.same_row(replica::WorldIdentity{epoch:4,..world},5,chunk,parent,q));
        assert!(!p.same_row(world,6,chunk,parent,q));
    }
    #[test]fn distinct_gpu_owner_debts_cannot_recover_one_another(){
        let owner=replica::WorldIdentity{epoch:3,profile:7};let parent=Entity::PLACEHOLDER;
        let lease=|chunk|CpuHeightfieldLeaseProof{chunk,world:owner,epoch:5,parent,request:request(chunk,32,streaming::ChunkLod::Near),
            source:8,frontier:2,baseline_built_tick:19,suppressed:0,submitted:0,discarded:0,recovered:0,owed:false,active:true};
        let mut rows=[lease(ChunkId(0)),lease(ChunkId(1))];
        for p in &mut rows{p.note_dirty(9,3,true);}
        rows[0].active=false;
        let q=rows[0].request;
        for p in &mut rows{p.note_cpu_submission(ChunkId(0),parent,q,4);p.note_cpu_publication(ChunkId(0),parent,q,3);}
        assert!(rows[0].owed&&!rows[0].active&&rows[1].blocks(ChunkId(1)));
        for p in &mut rows{p.note_cpu_publication(ChunkId(0),parent,q,4);}
        assert!(!rows[0].owed&&rows[1].blocks(ChunkId(1))&&rows[1].submitted==0&&rows[1].recovered==0);
    }
    #[test]fn advancing_dense_frontier_is_not_discarded_at_64_but_cycles_stop(){
        let id=ChunkId(0);let r=request(id,32,streaming::ChunkLod::Near);
        let parent=Entity::PLACEHOLDER;let mut rows=BTreeMap::new();
        let mut row=PendingSnowRefinement::take(None,parent,r,2);
        // Real candidate witness progression, four leaves per bounded pass,
        // matching the observed dense shape (without claiming mesh success).
        for attempt in 1..=256 {
            let progress=SnowDeferred{detail:"fixture".into(),original_count:2048,exact:(0..attempt*4).collect()};
            assert!(!row.defer(&mut rows,id,&progress));
            row=rows.remove(&id).unwrap();
        }
        assert_eq!(row.attempts,256);assert_eq!(row.progress.high_water,1024);
        assert_eq!(row.progress.no_progress,0);
        // Same/reordered witnesses, even if exact count remains high, do not
        // reset allowance; once exhausted the real row remains pending.
        for idle in 1..=SnowRetryProgress::MAX_NO_PROGRESS_RETRIES {
            let repeated=SnowDeferred{detail:"fixture".into(),original_count:2048,exact:(0..1024).rev().collect()};
            assert_eq!(row.defer(&mut rows,id,&repeated),idle==SnowRetryProgress::MAX_NO_PROGRESS_RETRIES);
            row=rows.remove(&id).unwrap();
        }
        assert!(!row.eligible(2));assert!(row.eligible(3));
        let reset=PendingSnowRefinement::take(Some(row),parent,r,3);
        assert_eq!(reset.attempts,0);assert_eq!(reset.progress.no_progress,0);assert!(reset.progress.seen.is_empty());
    }
    #[test]fn replacement_and_malformed_witnesses_cannot_earn_retry_credit(){
        let mut p=SnowRetryProgress::default();
        assert!(p.record(32,&[0,1]));
        assert!(!p.record(32,&[2,3])); // same count, never-seen IDs alone insufficient
        assert!(!p.record(32,&[0,0,1])); // duplicate IDs invalid
        assert!(!p.record(16,&[0,1,2])); // changed generated geometry invalid
        assert!(!p.record(32,&[32]));
        assert!(!p.record(32,&[0,1,2])); // larger, but entirely already seen
        assert!(p.record(32,&[0,1,2,4]));
        assert_eq!(p.no_progress,5);
    }
    #[test]fn page_overflow_probe_is_once_per_actual_frontier(){
        let id=ChunkId(0);let parent=Entity::PLACEHOLDER;let r=request(id,16,streaming::ChunkLod::Near);
        let mut a=PendingSnowRefinement::take(None,parent,r,1);assert!(!a.page_diagnostic_done);a.page_diagnostic_done=true;
        let a=PendingSnowRefinement::take(Some(a),parent,r,1);assert!(a.page_diagnostic_done);
        let a=PendingSnowRefinement::take(Some(a),parent,r,2);assert!(!a.page_diagnostic_done);
        let mut a=a;a.page_diagnostic_done=true;
        let b=PendingSnowRefinement::take(Some(a),parent,request(id,8,streaming::ChunkLod::Mid),2);assert!(!b.page_diagnostic_done);
    }
    #[test]fn successful_contour_diagnostic_is_lazy_but_deferred_and_regression_are_preserved(){
        let mut calls=0;
        assert!(contour_detail_if(true,false,false,||{calls+=1;"not needed".into()}).is_none());
        assert_eq!(calls,0);
        assert_eq!(contour_detail_if(false,false,false,||{calls+=1;"incomplete".into()}).as_deref(),Some("incomplete"));
        assert_eq!(contour_detail_if(true,true,false,||{calls+=1;"regression".into()}).as_deref(),Some("regression"));
        assert_eq!(contour_detail_if(true,false,true,||{calls+=1;"explicit".into()}).as_deref(),Some("explicit"));assert_eq!(calls,3);
    }
}
/// Allocate candidate diagnostics ONLY for actual incomplete/regressed
/// geometry or explicit developer logging, never a successful idle hot path.
fn contour_detail_if(complete:bool,missing_prior:bool,logging:bool,make:impl FnOnce()->String)->Option<String>{
    if !complete||missing_prior||logging{Some(make())}else{None}
}
enum SnowCandidate {
    Ready(Option<Mesh>, Vec<usize>),
    Deferred(SnowDeferred),
    // Diagnostic-only result remains a genuine Deferred candidate. Never
    // grants a readiness flag, pair permit or visible asset publication.
    DeferredPaged(SnowDeferred, forest_snow_pages::PageOverflowReport),
}
struct SnowResident {
    request: ChunkMeshRequest,
    parent: Entity,
    part: Option<(Entity, Handle<Mesh>)>,
    refined: usize,
    simple_visual:bool,
    // Last actually installed optical cut; not a receipt or a physics permit.
    optical_frontier:u64,
    built_tick:u64,
    // Original triangle indices of the actual static request. Keeping these
    // first in the bounded exact build prevents later overlapping receipts
    // from evicting an already installed clear contour.
    refined_original: Vec<usize>,
}
#[derive(Resource)]
struct GameplayProof {
    out: PathBuf,
    phase: u8,
    start: Option<f64>,
    at_phase: f64,
    first_area: f64,
    zero_at_first: u64,
    exposed_at_first: u64,
    first_direction: DVec3,
    first_ground: DVec3,
    route_previous: DVec3,
    route_target: DVec3,
}
fn movement_settings() -> MovementSettings {
    MovementSettings {
        walk_speed_m_s: 3.5,
        sprint_speed_m_s: 6.,
        crouch_speed_m_s: 1.5,
        stand_eye_m: 1.68,
        crouch_eye_m: 0.43,
        stand_body_m: 1.74,
        crouch_body_m: 0.65,
        gravity_m_s2: 9.81,
        jump_speed_m_s: 4.5,
        step_height_m: 0.25,
        max_dt_s: 0.20,
        max_substep_s: 0.025,
        max_substep_distance_m: 0.10,
        max_pitch_rad: 1.35,
        swim: Some({
            let s = swim_profile();
            global_movement::SwimMovement {
                float_depth_m: s.schwimmtiefe_m,
                speed_m_s: s.schwimmtempo_m_pro_s,
                sprint_speed_m_s: s.sprint_schwimmtempo_m_pro_s,
                buoyancy_s2: s.auftrieb_pro_s2,
                damping_s: s.daempfung_pro_s,
            }
        }),
    }
}
/// The resolved actual native asset root is bound once before the same
/// runtime, scene loader, movement terms or presentation may consume it.
/// The future approved entry supplies its own typed exact installed root;
/// the current development wrapper still chooses its existing runtime root.
static NATIVE_ASSET_ROOT:std::sync::OnceLock<PathBuf>=std::sync::OnceLock::new();
fn bind_native_asset_root(root:&Path)->Result<&'static Path,String>{
    let canonical=root.canonicalize().map_err(|e|format!("actual native asset root: {e}"))?;
    if !canonical.is_dir(){return Err("actual native asset root must be a directory".into());}
    let selected=NATIVE_ASSET_ROOT.get_or_init(||canonical.clone());
    if selected!=&canonical{return Err("cannot replace the already bound native asset root".into());}
    Ok(selected.as_path())
}
// Unit-test crate only: preserve the historical real fixture source. Native
// executable (including legacy review/proof) never takes this repo fallback.
#[cfg(test)]
fn fixture_asset_root()->PathBuf{
    std::env::var_os("FOREST_ASSET_ROOT").map(PathBuf::from)
        .unwrap_or_else(||PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"))
}
/// One lazy read of the actual bound asset root per process, shared by host,
/// guest and figure. A faulty profile stops the actual caller with its key,
/// never another env/repo root. Silent visual-only proofs need not load it.
fn swim_profile() -> global_swim_settings::SwimProfile {
    static PROFILE: std::sync::OnceLock<global_swim_settings::SwimProfile> =
        std::sync::OnceLock::new();
    #[cfg(test)]
    if NATIVE_ASSET_ROOT.get().is_none(){
        bind_native_asset_root(&fixture_asset_root()).expect("actual movement fixture asset root");
    }
    let root=NATIVE_ASSET_ROOT.get().expect("actual native asset root must be bound before movement/profile reads");
    *PROFILE.get_or_init(||global_swim_settings::SwimProfile::load(root).unwrap_or_else(|e|panic!("Schwimmen: {e}")))
}
#[derive(Resource)]
struct WorldView {
    terrain: Arc<ForestTerrain>,
    layout: Arc<ForestLayout>,
    support: WorldSupport,
    center: Option<DVec3>,
    entities: Vec<Entity>,
    villages: Vec<VillageId>,
    woody: Vec<DVec3>,
}
#[derive(Resource)]
struct Pilot {
    dir: DVec3,
    heading: DVec3,
    pitch: f64,
    captured: bool,
    frame: LocalFrame,
    distance: f64,
}
#[derive(Resource)]
struct ViewMaterials {
    step: Handle<StandardMaterial>,
}
// Caller-owned joined road mesh. Stable world chart follows rebase only;
// GlobalDecorBridge owns GLB roots and authored steps, never this geometry.
#[derive(Clone, Copy)]
struct QueuedFoot {
    input: RuntimeInput,
    dt_s: f64,
    proof: bool,
}
#[derive(Resource)]
struct NativeObjectVisuals {
    caps: global_vegetation_caps::GlobalVegetationCaps,
    buildings: global_building_frost_deform::GlobalBuildingFrostDeform,
    icicles: global_vegetation_icicles::GlobalVegetationIcicles,
    snow_material: Handle<StandardMaterial>,
    last_error: Option<String>,
    last_counts: (usize, usize, usize, usize),
}
#[derive(Resource, Default)]
struct NativeDecorRoad {
    async_mesh:forest_road_async::RoadAsync,
    applied_source:Option<forest_road_async::RoadSource>,
    applied: Option<DecorPresentationKey>,
    joined: Option<(Entity, Handle<Mesh>, LocalFrame)>,
    peer_joined:Option<(Entity,Handle<Mesh>,LocalFrame)>,
    peer_applied:Option<DecorPresentationKey>,
    split_sources:Option<[forest_road_async::RoadSource;2]>,
    last_frame: Option<LocalFrame>,
    last_error: Option<String>,
    source_cells: usize,
}
#[derive(Component)]
struct GlobalCamera;
#[derive(Component)]
struct GlobalHud;
#[derive(Component)]
struct GlobalHudPanel;
#[derive(Component)]
struct GlobeCrosshair;
#[derive(Resource, Default)]
struct CompletePreview {
    third_person: bool,
    fleet_owns_input: bool,
}
#[derive(Resource)]
struct CompleteHomebase(preview_world_support::GlobalHomebase);
#[derive(Component)]
struct CompleteHomebaseRoot;
#[derive(Component)]
struct BodyPose {
    origin: DVec3,
    x: DVec3,
    y: DVec3,
    z: DVec3,
    scale: Vec3,
}
impl BodyPose {
    fn from_frame(frame: LocalFrame) -> Self {
        let o = frame.origin_body();
        Self {
            origin: o,
            x: frame.local_to_body(DVec3::X) - o,
            y: frame.local_to_body(DVec3::Y) - o,
            z: frame.local_to_body(DVec3::Z) - o,
            scale: Vec3::ONE,
        }
    }
    fn transform(&self, f: LocalFrame) -> Transform {
        let m = Mat3::from_cols(
            f.vector_to_local(self.x).as_vec3(),
            f.vector_to_local(self.y).as_vec3(),
            f.vector_to_local(self.z).as_vec3(),
        );
        Transform::from_translation(f.body_to_local(self.origin).as_vec3())
            .with_rotation(Quat::from_mat3(&m))
            .with_scale(self.scale)
    }
}
#[derive(Component)]
struct DoorArt(Vec<DoorOpening>);
#[derive(Component)]
struct Opened;
#[derive(Resource)]
struct GlobalProof {
    out: Option<PathBuf>,
    home: DVec3,
    route_end: DVec3,
    phase: u8,
    time0: f64,
    started: bool,
}
fn arc(a: DVec3, b: DVec3) -> f64 {
    a.dot(b).clamp(-1., 1.).acos() * active_world_radius_m()
}
fn tangent(v: DVec3, up: DVec3) -> DVec3 {
    (v - up * v.dot(up))
        .try_normalize()
        .unwrap_or_else(|| up.cross(DVec3::X).try_normalize().unwrap_or(DVec3::Z))
}
fn step_dir(dir: DVec3, heading: DVec3, metres: f64) -> DVec3 {
    let a = metres / active_world_radius_m();
    (dir * a.cos() + tangent(heading, dir) * a.sin()).normalize()
}
// Explicit local capability exchange for the development entry. Never write
// tokens to stdout, HUD, repo, or a guessed/public location. On Windows use
// a private directory under the current user's home (inherited ACL); on Unix
// the created file also has owner-only mode. Creation cannot overwrite.
fn private_join_path(path: &Path) -> Result<PathBuf,String> {
    if !path.is_absolute() { return Err("private join file requires an absolute user-home path".into()); }
    let home=std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .ok_or("cannot locate current user home for private join file")?;
    let home=std::fs::canonicalize(home).map_err(|_|"private join home unavailable")?;
    let parent=std::fs::canonicalize(path.parent().ok_or("invalid private join file parent")?)
        .map_err(|_|"private join file parent must already exist")?;
    if !parent.starts_with(&home) { return Err("private join file must remain inside current user home".into()); }
    let name=path.file_name().and_then(|n|n.to_str()).filter(|n|!n.contains(':'))
        .ok_or("invalid private join file name")?;
    Ok(parent.join(name))
}
/// The current candidate still resolves its explicit env/user-home path
/// exactly as before. Future approved product files never use that resolver.
enum NativePreferencePath {
    Candidate(PathBuf),Product(product_startup::ProductPreferenceFile),
}
impl NativePreferencePath {
    fn path(&self)->&Path{match self{Self::Candidate(path)=>path,Self::Product(file)=>file.path()}}
    fn revalidate(&self,kind:product_startup::ProductPreferenceKind,candidate:fn(&std::ffi::OsStr)->Result<PathBuf,String>)->Result<PathBuf,String>{
        match self{Self::Candidate(path)=>candidate(path.as_os_str()),Self::Product(file)=>Ok(file.revalidate(kind)?.to_path_buf())}
    }
}
fn write_private_join_ticket(path:&Path,ticket:preview_coop::JoinTicket) -> Result<(),String> {
    write_join_ticket_at(&private_join_path(path)?,ticket)
}
/// Only the approved product's typed target can use this future route. No
/// raw path, env fallback, different product profile or overwrite authority.
fn write_product_join_ticket(target:product_startup::ProductInviteTarget,ticket:preview_coop::JoinTicket)->Result<PathBuf,String>{
    if ticket.world.profile!=target.profile(){return Err("private invitation belongs to another product profile".into());}
    let path=target.revalidate()?.to_path_buf();
    write_join_ticket_at(&path,ticket)?;
    Ok(path) // Only the successfully created filename, never its secret contents.
}
fn write_join_ticket_at(path:&Path,ticket:preview_coop::JoinTicket)->Result<(),String>{
    let mut options=std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; options.mode(0o600); }
    let mut file=options.open(path).map_err(|_|"private join file could not be created without overwrite")?;
    let body=format!("FOREST_SESSION_JOIN_V1\n{}\n{}\n{}\n{}\n{}\n",ticket.scope().label(),ticket.address,
        ticket.world.epoch,ticket.world.profile,ticket.token_hex());
    file.write_all(body.as_bytes()).and_then(|_|file.sync_all()).map_err(|_|"private join file write failed".into())
}
fn read_private_join_ticket(path:&Path, scope:preview_coop::TransportScope) -> Result<preview_coop::JoinTicket,String> {
    let path=private_join_path(path)?;
    // Reject a substituted symlink/reparse target (including one in another
    // home). No automatic file discovery, and never echo any file contents.
    let resolved=std::fs::canonicalize(&path).map_err(|_|"private join file unavailable")?;
    if resolved!=path { return Err("private join file must not be a redirected path".into()); }
    let file=std::fs::File::open(&resolved).map_err(|_|"private join file unavailable")?;
    if !file.metadata().map_err(|_|"private join file metadata unavailable")?.is_file() {
        return Err("private join path must be a regular file".into());
    }
    read_join_ticket_from(&file,scope)
}
/// Explicit already selected product invitation, never scan/download/guess a
/// file. The same real scope/token parser is used; expected Host profile is
/// checked before a future role owner can connect.
fn read_product_join_ticket(source:&product_startup::ProductJoinSource,scope:preview_coop::TransportScope)->Result<preview_coop::JoinTicket,String>{
    let path=source.revalidate()?;
    let before=std::fs::symlink_metadata(path).map_err(|_|"private join file unavailable")?;
    source.check_metadata(&before)?;
    let mut options=std::fs::OpenOptions::new();options.read(true);
    #[cfg(windows)] {use std::os::windows::fs::OpenOptionsExt; options.custom_flags(0x0020_0000);}
    let file=options.open(path).map_err(|_|"private join file unavailable")?;
    let opened=file.metadata().map_err(|_|"private join file metadata unavailable")?;
    source.check_metadata(&opened)?;
    let stamp=before.modified().map_err(|_|"private join file timestamp unavailable")?;
    if opened.len()!=before.len()||opened.modified().ok()!=Some(stamp){return Err("private join file changed before read".into());}
    let ticket=read_join_ticket_from(&file,scope)?;
    let after=std::fs::symlink_metadata(source.revalidate()?).map_err(|_|"private join file unavailable")?;
    source.check_metadata(&after)?;
    if after.len()!=before.len()||after.modified().ok()!=Some(stamp){return Err("private join file changed during read".into());}
    if ticket.world.profile!=source.profile(){return Err("private invitation belongs to another product profile".into());}
    Ok(ticket)
}
fn read_join_ticket_from(file:&std::fs::File,scope:preview_coop::TransportScope)->Result<preview_coop::JoinTicket,String>{
    let mut contents=String::new();
    file.take(513).read_to_string(&mut contents).map_err(|_|"invalid private join file")?;
    if contents.len()>512 { return Err("private join file exceeds size limit".into()); }
    let lines=contents.lines().collect::<Vec<_>>();
    if lines.len()!=6 || lines[0]!="FOREST_SESSION_JOIN_V1" || lines[1]!=scope.label() {
        return Err("private join file version or explicitly selected scope mismatch".into());
    }
    let address=lines[2].parse().map_err(|_|"invalid private join address")?;
    let epoch=lines[3].parse().map_err(|_|"invalid private join epoch")?;
    let profile=lines[4].parse().map_err(|_|"invalid private join profile")?;
    preview_coop::JoinTicket::from_hex_scoped(address,replica::WorldIdentity{epoch,profile},lines[5],scope)
}

/// One explicit development visual profile. All old proof/normal entry paths
/// retain their previous light and water defaults when this is not selected.
#[derive(Resource)]
struct NativeVisualRig {
    rig: CozyRig,
    options: CozyOptions,
    applied_frame: LocalFrame,
    applied_weather:bool,
}
#[derive(Component)]
struct NativeVisualSun;
impl NativeVisualRig {
    fn requested(frame: LocalFrame,fieldbook:bool) -> Result<Option<(Self,GlobalWaterSettings)>,String> {
        let profile=match std::env::var_os("FOREST_VISUAL_PROFILE") {
            Some(profile)=>profile,
            None if fieldbook=>"balanced".into(),
            None=>{
                if std::env::var_os("FOREST_VISUAL_MOOD").is_some() || std::env::var_os("FOREST_VISUAL_REDUCED_MOTION").is_some() {
                    return Err("visual mood/motion requires an explicit FOREST_VISUAL_PROFILE".into());
                }
                return Ok(None);
            }
        };
        let quality=match profile.to_str() {
            Some("low")=>CozyQuality::Low, Some("balanced")=>CozyQuality::Balanced,
            Some("high")=>CozyQuality::High,
            _=>return Err("FOREST_VISUAL_PROFILE must be low, balanced or high".into()),
        };
        let mood=match std::env::var_os("FOREST_VISUAL_MOOD") {
            None=>CozyMood::ClearIceDay,
            Some(value)=>match value.to_str() {
                Some("clear-ice-day")=>CozyMood::ClearIceDay,
                Some("apricot-evening")=>CozyMood::ApricotEvening,
                Some("snow-front")=>CozyMood::SnowFront,
                Some("polar-night")=>CozyMood::PolarNight,
                _=>return Err("unknown FOREST_VISUAL_MOOD".into()),
            },
        };
        let reduced_motion=match std::env::var_os("FOREST_VISUAL_REDUCED_MOTION") {
            None=>false,
            Some(value)=>match value.to_str() { Some("1")=>true, Some("0")=>false,
                _=>return Err("FOREST_VISUAL_REDUCED_MOTION must be 0 or 1".into()) },
        };
        // SSAO/TAA remain unverified even at High. There is no second clock,
        // no simulated sky and no fabricated device capability witness.
        let options=CozyOptions { quality, ..CozyOptions::default() };
        let rig=CozyRig::development(mood,frame);
        rig.validate().map_err(str::to_owned)?;
        let horizon=rig.horizon_color.to_linear();
        let horizon=Vec3::new(horizon.red,horizon.green,horizon.blue);
        let water=GlobalWaterSettings {
            quality: match quality { CozyQuality::Low=>GlobalWaterQuality::Low,
                CozyQuality::Balanced=>GlobalWaterQuality::Medium, CozyQuality::High=>GlobalWaterQuality::High },
            reduced_motion,
            sky_horizon:horizon,
            // No actual environment probe yet: deliberately a coherent static
            // darker sky-gradient fallback, never advertised as true SSR.
            sky_zenith:horizon*Vec3::new(0.45,0.65,0.85),
        };
        Ok(Some((Self { rig,options,applied_frame:frame,applied_weather:false },water)))
    }
}
fn apply_native_visual_rig(
    pilot:Res<Pilot>, mut profile:ResMut<NativeVisualRig>,
    mut sun:Single<(&mut DirectionalLight,&mut Transform),With<NativeVisualSun>>,
    mut ambient:ResMut<GlobalAmbientLight>, mut clear:ResMut<ClearColor>,
    weather:Option<Res<native_visuals::NativeVisualSession>>,
    mut fog:Query<&mut bevy::pbr::DistanceFog,With<GlobalCamera>>,
    mut water:Option<ResMut<GlobalWaterSettings>>,
) {
    let adjusted=weather.as_ref().and_then(|owner|owner.display_rig());
    if profile.applied_frame==pilot.frame && adjusted.is_none()&&!profile.applied_weather { return; }
    let effective=adjusted.unwrap_or(profile.rig); // never cumulatively weather the last applied rig
    let (key,transform)=&mut *sun;
    if let Err(e)=effective.apply_tracked(pilot.frame,key,transform,&mut ambient,&mut clear) {
        warn!("E252 native light rebase: {e}");
    } else {
        if profile.options.distance_fog&&(adjusted.is_some()||profile.applied_weather) {
            if let Ok(mut fog)=fog.single_mut() {effective.sync_fog(&mut fog);}
        }
        if adjusted.is_some()||profile.applied_weather {
            if let Some(water)=water.as_mut() {
                let horizon=effective.horizon_color.to_linear();
                let h=Vec3::new(horizon.red,horizon.green,horizon.blue);
                let z=h*Vec3::new(0.45,0.65,0.85);
                if water.sky_horizon!=h {water.sky_horizon=h;}
                if water.sky_zenith!=z {water.sky_zenith=z;}
            }
        }
        profile.applied_frame=pilot.frame;profile.applied_weather=adjusted.is_some();
    }
}
fn reset_native_wetness(mut wetness:ResMut<MeltWetness>) { wetness.clear(); }

/// Feed a bounded subset of actual confirmed newly-clear ground cells with
/// their exact paired before witness. No guessed hit, stale fleet receipt,
/// remote snapshot, money or frost mutation enters this presentation cache.
fn notice_confirmed_wetness(wet:&mut MeltWetness, delta:&ThawDelta, before:&thaw::BeforeTiles) {
    if delta.changed_cells==0 || !delta.newly_thawed_m2.is_finite() || delta.newly_thawed_m2<=0. { return; }
    for t in delta.changed_tiles.iter().take(MeltWetness::MAX_RECEIPT_TILES) {
        let face=match t.key.face {
            thaw::FrostFace::PosX=>0, thaw::FrostFace::NegX=>1, thaw::FrostFace::PosY=>2,
            thaw::FrostFace::NegY=>3, thaw::FrostFace::PosZ=>4, thaw::FrostFace::NegZ=>5,
        };
        let after=match &t.state { thaw::FrostTileState::Clear=>None, thaw::FrostTileState::Mixed(v)=>Some(v.as_slice()) };
        wet.notice_tile(delta.radius_m,delta.face_resolution,face,t.key.x,t.key.y,after,
            |x,y|before.frost_cell(thaw::FrostCell { face:t.key.face,x,y }));
    }
}
#[derive(Clone,Copy)]
struct SessionWetnessFrontier {
    role:SessionRole,
    world:Option<replica::WorldIdentity>,
    binding:Option<u64>,
    sequence:Option<u64>,
    area:Option<f64>,
}
impl SessionWetnessFrontier {
    fn from_session(bridge:&GlobalSessionBridge)->Self {
        Self { role:bridge.role(),world:bridge.network_world(),binding:bridge.guest_session(),
            sequence:bridge.source_sequence(),area:bridge.area_m2() }
    }
    fn replaces(self,old:Self)->bool {
        self.role!=old.role || self.world!=old.world || self.binding!=old.binding
            || self.sequence<old.sequence || self.area<old.area
    }
}

/// Typed caller request shared by explicit environment and fieldbook paths.
/// Never mutate environment variables to manufacture a UI session.
enum NativeSessionRequest {
    Solo { resume:Option<(PathBuf,u64)> },
    Host { address:SocketAddrV4, scope:preview_coop::TransportScope,
        resume:Option<(PathBuf,u64)>, ticket_out:Option<PathBuf> },
    Guest { ticket:preview_coop::JoinTicket },
    /// A distinct local-only Host constructor, with no socket or invitation.
    LocalSplit { resume:Option<(PathBuf,u64)> },
}
/// Adapt only local OS mouse events to the existing authoritative motion
/// contract. Input collected while a cursor is free, blocked, or transitioning
/// to a lock is not a camera gesture: some window backends generate a large
/// recenter delta on the update after acquiring the lock.
#[derive(Default)]
struct NativeMouseLook {
    stable_frames: u8,
    reports: [u8; 5],
}
impl NativeMouseLook {
    const SETTLE_FRAMES: u8 = 2;
    const REPORTS_PER_KIND: u8 = 4;
    fn disarm(&mut self) {
        self.stable_frames = 0;
    }
    fn report(&mut self, kind: usize, reason: &str) {
        if self.reports[kind] < Self::REPORTS_PER_KIND {
            self.reports[kind] += 1;
            // Bounded per session and category; no raw device coordinates,
            // player identifiers, or join capabilities in diagnostic output.
            eprintln!("E250_NATIVE_MOUSE_LOOK reason={reason} sample={}", self.reports[kind]);
        }
    }
    fn sample(&mut self, delta: Vec2, capture_eligible: bool, scene_ready: bool) -> (f64, f64) {
        if !capture_eligible {
            self.disarm();
            if delta != Vec2::ZERO { self.report(0, "inactive_drop"); }
            return (0., 0.);
        }
        if self.stable_frames < Self::SETTLE_FRAMES {
            self.stable_frames += 1;
            if delta != Vec2::ZERO { self.report(1, "capture_settle_drop"); }
            return (0., 0.);
        }
        // A still-captured focused device does not recenter when a transient
        // scene/road/snow guard refuses authority. Discard its actual event,
        // never queue/replay it, but keep the completed OS capture settling.
        if !scene_ready {
            if delta != Vec2::ZERO { self.report(4, "scene_wait_drop"); }
            return (0., 0.);
        }
        let raw = (f64::from(delta.x) * 0.0025, -f64::from(delta.y) * 0.0025);
        if !delta.is_finite() {
            // Do not turn malformed active input into valid gameplay.
            // GlobalSessionControls must retain its nonfinite rejection.
            self.report(2, "nonfinite_reject");
            return raw;
        }
        // Accumulation over a long rendered frame may be larger than one
        // authoritative look step. Clip each local mouse axis only; no
        // generic sanitising of MovementInput, pad, network or frame time.
        let limit = std::f64::consts::PI;
        let bounded = (raw.0.clamp(-limit, limit), raw.1.clamp(-limit, limit));
        if raw != bounded { self.report(3, "finite_clamp"); }
        bounded
    }
}

/// Same actual native input capture owner; no synthetic keyboard/pad events.
#[derive(Resource,Default)]
struct NativeControlGate{revision:u64,wait_neutral:bool,neutral_frames:u8,block_frame:bool,capture_pad:Option<Entity>}
impl NativeControlGate{
    fn blocked(&self)->bool{self.block_frame||self.wait_neutral}
    fn invalidate(&mut self){self.wait_neutral=true;self.block_frame=true;self.neutral_frames=0;}
}
#[derive(Resource)]
struct NativePreferenceState{
    controls:native_settings_store::SettingsStore<ControlSettings>,
    controls_body:String,controls_checked_revision:u64,
    display:native_settings_store::SettingsStore<native_settings_store::SavedDisplayPreferences>,
    accepted:native_settings_store::SavedDisplayPreferences,
    graphics_restore:Option<native_settings_store::SavedGraphicsPreferences>,graphics_dirty:bool,
    warning:Option<String>,
}
fn install_native_preferences(app:&mut App,prefs:&native_product::FieldbookPreferences)->Result<(),String>{
    use native_settings_store::{SettingsStore,SavedDisplayPreferences};
    let (control,controls,control_warning)=match prefs{
        native_product::FieldbookPreferences::Candidate=>SettingsStore::<ControlSettings>::load_candidate()?,
        native_product::FieldbookPreferences::Product{files,..}=>SettingsStore::<ControlSettings>::load_product(files.controls.clone())?,
    };
    let (saved,display,display_warning)=match prefs{
        native_product::FieldbookPreferences::Candidate=>SettingsStore::<SavedDisplayPreferences>::load_candidate()?,
        native_product::FieldbookPreferences::Product{files,..}=>SettingsStore::<SavedDisplayPreferences>::load_product(files.display.clone())?,
    };
    let control=control.unwrap_or_default();let accepted=saved.unwrap_or_default();
    let state=NativePreferenceState{controls_body:control.to_toml()?,controls_checked_revision:control.revision(),controls,
        display,graphics_restore:accepted.graphics,graphics_dirty:false,accepted:accepted.clone(),warning:{let notices=[control_warning,display_warning].into_iter().flatten().collect::<Vec<_>>();(!notices.is_empty()).then(||notices.join(" / "))}};
    let revision=control.revision();
    native_display::install(app);
    if let Some(value)=accepted.display{native_display::restore_preferred(app.world_mut(),value)?;}
    app.insert_resource(control).insert_resource(NativeControlGate{revision,wait_neutral:true,block_frame:true,..default()}).insert_resource(state)
        .add_systems(PreUpdate,native_control_capture.after(bevy::input::InputSystems).after(bevy::picking::PickingSystems::Hover).after(native_book::book_intents))
        .add_systems(Update,native_preference_sync.after(native_book::book_sync));
    Ok(())
}
fn native_control_capture(world:&mut World){
    if !world.contains_resource::<ControlSettings>()||!world.contains_resource::<NativeControlGate>(){return;}
    let focused={let mut q=world.query_filtered::<&Window,With<PrimaryWindow>>();q.single(world).ok().is_some_and(|w|w.focused)};
    let relevant=world.resource::<ControlSettings>().blocked()||world.resource::<NativeControlGate>().blocked()
        ||world.resource::<ControlSettings>().revision()!=world.resource::<NativeControlGate>().revision;
    let capture=world.resource::<ControlSettings>().capture();
    // The exact actual visible capture-cancel pointer never becomes a new
    // MouseLeft assignment. Its press is consumed by the capture owner first.
    if capture.is_some()&&world.resource::<ButtonInput<MouseButton>>().just_pressed(MouseButton::Left)
        &&cozy_menu::capture_cancel_pointer(world){
        let _=world.resource_mut::<ControlSettings>().apply(control_settings::ControlCommand::CancelCapture);
    }
    let pinned=world.resource::<NativeControlGate>().capture_pad;
    if capture.is_some_and(|(_,d)|d==control_settings::BindingDevice::Gamepad)&&pinned.is_none_or(|id|world.get::<Gamepad>(id).is_none()){
        let _=world.resource_mut::<ControlSettings>().apply(control_settings::ControlCommand::CancelCapture);
    }
    let pad_id=if world.resource::<ControlSettings>().blocked(){pinned}else if relevant{native_interface::neutral_gate_pad(world)}else{None};
    let (revision,was_blocked,blocked,neutral)=world.resource_scope(|w,mut settings:Mut<ControlSettings>|{
        let was=settings.blocked();
        let keys=w.resource::<ButtonInput<KeyCode>>();let mouse=w.resource::<ButtonInput<MouseButton>>();
        let pad=pad_id.and_then(|id|w.get::<Gamepad>(id));
        let neutral=keys.get_pressed().next().is_none()&&keys.get_just_pressed().next().is_none()
            &&mouse.get_pressed().next().is_none()&&mouse.get_just_pressed().next().is_none()
            &&pad.is_none_or(|p|{let (m,l)=settings.sticks(p);p.left_stick().is_finite()&&p.right_stick().is_finite()
                &&p.get_pressed().next().is_none()&&p.get_just_pressed().next().is_none()&&m==Vec2::ZERO&&l==Vec2::ZERO
                &&[bevy::input::gamepad::GamepadButton::LeftTrigger2,bevy::input::gamepad::GamepadButton::RightTrigger2]
                    .into_iter().all(|b|p.get(b).is_none_or(|v|v.is_finite()&&v<=0.12))});
        if was{let _=settings.observe_capture(keys,mouse,pad,focused);}
        (settings.revision(),was,settings.blocked(),neutral)
    });
    let blocked_frame={let mut gate=world.resource_mut::<NativeControlGate>();
        if gate.revision!=revision||was_blocked||blocked||!focused{gate.invalidate();gate.revision=revision;}
        gate.block_frame=gate.wait_neutral||blocked;
        if gate.wait_neutral&&!blocked&&focused&&neutral{
            gate.neutral_frames=gate.neutral_frames.saturating_add(1);
            if gate.neutral_frames>=2{gate.wait_neutral=false;gate.capture_pad=None;}
        }else if gate.wait_neutral{gate.neutral_frames=0;}
        gate.block_frame
    };
    if blocked_frame{
        // Clear only the real collected physical edges after capture observed
        // them, not held state, and never inject a synthetic remapped key.
        // A neutral-only block must never strand a local player in a hidden
        // book or hide the loading cancellation edge. No gameplay is granted.
        if !was_blocked&&!blocked&&native_loading::back_pressed(world){
            if let Some(mut loading)=world.get_resource_mut::<cozy_menu::loading::LoadingScreen>(){loading.request_back();}
        }
        let rescue_pause=focused&&!was_blocked&&!blocked&&!native_loading::input_blocked(world)
            &&world.get_resource::<cozy_menu::FieldState>().is_some_and(|s|s.is_hidden())
            &&!world.get_resource::<native_split_input::NativeSplitInput>().is_some_and(|s|s.assigned())
            &&{let s=world.resource::<ControlSettings>();s.just_pressed(control_settings::ControlAction::Pause,
                world.resource::<ButtonInput<KeyCode>>(),world.resource::<ButtonInput<MouseButton>>())};
        if rescue_pause{
            let _=native_book::pad_modal(world,true,false);
            world.resource_mut::<ButtonInput<KeyCode>>().clear();
            world.resource_mut::<ButtonInput<MouseButton>>().clear();
        }
        let recovery_menu=focused&&!was_blocked&&!blocked
            &&world.get_resource::<cozy_menu::FieldState>().is_some_and(|s|!s.is_hidden())
            &&!world.get_resource::<native_split_input::NativeSplitInput>().is_some_and(|s|s.assigned())
            &&!native_loading::input_blocked(world);
        if !recovery_menu{world.resource_mut::<ButtonInput<KeyCode>>().clear();world.resource_mut::<ButtonInput<MouseButton>>().clear();}
        if let Some(mut p)=world.get_resource_mut::<NativeSessionPlay>(){p.queued=None;p.queued_pending_visual_authority=None;p.audio_pending_held=false;p.audio_pending_interval=false;p.door_offer=false;p.revoke_jetpack_input();p.mouse_look.disarm();p.shop=false;}
        if let Some(mut pilot)=world.get_resource_mut::<Pilot>(){pilot.captured=false;}
        let mut q=world.query_filtered::<&mut CursorOptions,With<PrimaryWindow>>();
        if let Ok(mut cursor)=q.single_mut(world){cursor.visible=true;cursor.grab_mode=CursorGrabMode::None;}
    }
}
fn native_preference_sync(world:&mut World){
    if !world.contains_resource::<NativePreferenceState>(){return;}
    world.resource_scope(|w,mut state:Mut<NativePreferenceState>|{
        if let Some(saved)=state.graphics_restore.filter(|_|native_visuals::graphics_preferences_read(w).is_some()){
            state.graphics_restore=None;
            if let Err(e)=native_visuals::restore_graphics(w,saved){state.warning=Some(format!("Grafik: {e}"));}
        }
        if let Some(s)=w.get_resource::<ControlSettings>().filter(|s|!s.blocked()&&s.revision()!=state.controls_checked_revision){
            state.controls_checked_revision=s.revision();
            match s.to_toml(){
                Ok(actual) if actual!=state.controls_body=>{
                    // Revision also counts cancelled capture and release; only
                    // changed durable actual settings are ever persisted.
                    state.controls_body=actual;
                    if let Err(e)=state.controls.persist(s){state.warning=Some(e);}
                },Ok(_)=>{},Err(e)=>state.warning=Some(e),
            }
        }
        let mut accepted=state.accepted.clone();
        if let Some(display)=native_display::preferred(w){accepted.display=Some(display);}
        if state.graphics_dirty{
            if let Some(graphics)=native_visuals::graphics_preferences_read(w){accepted.graphics=Some(graphics);state.graphics_dirty=false;}
        }
        if accepted!=state.accepted{
            if let Err(e)=state.display.persist(&accepted){state.warning=Some(e);}
            state.accepted=accepted;
        }
        let retry_results=[state.controls.retry_pending(),state.display.retry_pending()];
        let mut saved_retry=false;let mut retry_warnings=Vec::new();
        for result in retry_results.into_iter().flatten(){match result{Err(e)=>retry_warnings.push(e),Ok(())=>saved_retry=true}}
        if !retry_warnings.is_empty(){if let Some(previous)=state.warning.take(){retry_warnings.insert(0,previous);}state.warning=Some(retry_warnings.join(" / "));}
        else if saved_retry&&state.warning.is_none()&&!state.controls.retry_is_pending()&&!state.display.retry_is_pending(){state.warning=Some("A pending settings write succeeded.".into());}
        if let Some(warning)=state.warning.take(){
            if let Some(mut field)=w.get_resource_mut::<cozy_menu::FieldState>(){field.present_settings_notice(warning);}else{state.warning=Some(warning);}
        }
    });
}
fn native_apply_control_command(world:&mut World,command:control_settings::ControlCommand)->Result<(),String>{
    use control_settings::{ControlCommand as C,BindingDevice};
    let begin=matches!(&command,C::BeginCapture{..});
    let pad=if matches!(&command,C::BeginCapture{device:BindingDevice::Gamepad,..}){native_interface::control_capture_pad(world)}else{None};
    if matches!(&command,C::BeginCapture{device:BindingDevice::Gamepad,..})&&pad.is_none(){
        return Err("Kein eindeutiger aktueller Controller fuer diese Belegung.".into());
    }
    world.get_resource_mut::<ControlSettings>().ok_or("Native Steuerung nicht verfuegbar")?.apply(command)?;
    let mut gate=world.get_resource_mut::<NativeControlGate>().ok_or("Native Eingabesperre nicht verfuegbar")?;
    gate.invalidate();if begin{gate.capture_pad=pad;}
    Ok(())
}
fn native_graphics_preference_changed(world:&mut World){
    if let Some(mut prefs)=world.get_resource_mut::<NativePreferenceState>(){prefs.graphics_dirty=true;prefs.graphics_restore=None;}
}

// Exact stationary capsule proof from the current real published HD scene.
// This is read-only presentation/readiness, not a second movement owner.
#[derive(Clone,Copy,Debug,PartialEq)]
struct NativeNormalFootStamp {
    world:replica::WorldIdentity,source:u64,view:global_decor_bridge::DecorBridgeView,foot:DVec3,height_m:f64,
}
/// Exact same post-propagation stationary parked mechanical read (including
/// genuine empty selection). No missing/foreign Fleet becomes empty space.
#[derive(Clone,Copy,Debug,PartialEq)]
struct NativeStationParkedStamp{
    world:replica::WorldIdentity,source:u64,pose:Option<(usize,DVec3,DVec3,f64)>,
}
/// One bounded visual catch-up episode. This is presentation backpressure,
/// not a clock/receipt: once the budget is used, only new held heat is
/// withheld; ordinary local movement/time and previously accepted effects
/// still use the existing authority. Only actual exact snow resets the debt.
#[derive(Default)]
struct PendingVisualHeatDebt { start_source:Option<u64>, frames:u8, seconds:f64 }
impl PendingVisualHeatDebt {
    fn admit_frame(&mut self,source:u64,dt:f64)->bool {
        let first=*self.start_source.get_or_insert(source);
        self.frames=self.frames.saturating_add(1);
        if !dt.is_finite()||dt<0. {self.seconds=f64::INFINITY;return false;}
        self.seconds+=dt.min(0.20);
        source.checked_sub(first).is_some_and(|delta|delta<2)
            &&self.frames<=4&&self.seconds<=0.100000001
    }
}
#[test]
fn pending_visual_heat_debt_is_bounded_and_never_uses_rollback() {
    let mut debt=PendingVisualHeatDebt::default();
    assert!(debt.admit_frame(5,0.02));assert!(debt.admit_frame(6,0.02));
    assert!(!debt.admit_frame(7,0.02));assert!(!debt.admit_frame(7,0.02));assert!(!debt.admit_frame(7,0.001));
    let mut debt=PendingVisualHeatDebt::default();assert!(debt.admit_frame(10,0.05));
    assert!(!debt.admit_frame(10,0.06));assert!(!debt.admit_frame(9,0.0));
    let mut debt=PendingVisualHeatDebt::default();for _ in 0..4{assert!(debt.admit_frame(1,0.001));}
    assert!(!debt.admit_frame(1,0.001));
    let mut debt=PendingVisualHeatDebt::default();assert!(debt.admit_frame(2,0.001));assert!(!debt.admit_frame(1,0.001));
    let mut debt=PendingVisualHeatDebt::default();assert!(!debt.admit_frame(0,f64::NAN));
}
// Own one scene-aware session plus presentation-only state. No writable
// frost/economy/object marks are copied out of the bridge.
#[derive(Resource)]
struct NativeSessionPlay {
    map_adapter: Option<global_map_adapter::GlobalMapAdapter>,
    scanner_external: restscanner::session::ExternalChanges,
    controls: GlobalSessionControls,
    bridge: GlobalSessionBridge,
    root: PathBuf,
    // Actual immutable selected owner readback; never infer HD mode from a
    // filename, or fall back to legacy woody circles if the read is lost.
    normal_tree_tag: Option<u64>,
    // One immutable selected original Homebase anchor, independent of the
    // optional map raster. Never use the historical home village as fallback.
    normal_homebase_direction:Option<DVec3>,
    fresh_homebase_view:bool,
    normal_foot_ready:Option<NativeNormalFootStamp>,
    normal_station_parked:Option<NativeStationParkedStamp>,
    // Separate actual physical prefix while snow rendering catches up. The
    // narrow local authority dispatch may consume it only after fully
    // revalidating the exact current pair; no save/fleet/remote readiness.
    snow_motion_prior:Option<native_loading::SnowMotionPrior>,
    snow_motion_stamp:Option<(NativeNormalFootStamp,NativeStationParkedStamp)>,
    queued_pending_visual_authority:Option<(NativeNormalFootStamp,NativeStationParkedStamp)>,
    pending_visual_heat_debt:PendingVisualHeatDebt,
    // Actual local held intent for existing continuous audio only, never
    // an action/receipt grant or synthetic input during blocked frames.
    audio_pending_held:bool,
    audio_pending_interval:bool,
    queued: Option<(ControlFrame, f64)> ,
    // One physical E edge from the same existing local control lease.
    door_offer:bool,
    // Current physical held lease only, never inventory, reserve or authority.
    jetpack_held:bool,jetpack_hold_armed:bool,
    mouse_look: NativeMouseLook,
    object_scene_frame: Option<LocalFrame>,
    object_stamp: Option<global_object_frost::ObjectPresentationStamp>,
    object_guest_session: Option<u64>,
    guest_camera_frame: Option<LocalFrame>,
    wetness_frontier: Option<SessionWetnessFrontier>,
    history_ready: bool,
    pending: SnowDirtyQueue,
    // Not saved/networked, allocated only from actual positive direct Solo receipt.
    trace_snow: Option<TraceSnowPending>,
    // Optional bounded, actual receipt journal for experimental GPU presentation only.
    heightfield_journal: Option<forest_snow_heightfield_pilot::PilotJournal>,
    // Current accepted visual shell. Explicit simple mode also tracks exact contour proof separately.
    snow_ready: bool,
    snow_exact_ready:bool,
    // Only the already-admitted same-owner active shell under the direct
    // Compact Solo body. Pending refinement is presentation, not authority.
    local_snow_resident_ready: bool,
    fatal_visual: bool,
    status: String,
    shop: bool,
    shop_cursor: usize,
}
struct NativeExtendedPrepared {
    play:NativeSessionPlay,
    owner:Option<global_extended_owner::ExtendedSessionOwner>,
    fleet:Option<fleet::Fleet>,
    guest_fleet:Option<fleet_profiles::FleetProfiles>,
    guest_industry:Option<global_extended_owner::GuestIndustryRead>,
    guest_industry_topology:Option<global_extended_owner::GuestIndustryTopologyRead>,
    ticket_out:Option<PathBuf>,
}
fn local_snow_scene_gate(exact:bool,resident:bool,direct_compact_solo:bool)->bool {
    exact || (resident && direct_compact_solo)
}
#[test]
fn direct_compact_snow_refinement_never_admits_missing_or_foreign_shell() {
    assert!(local_snow_scene_gate(true,false,false));
    assert!(local_snow_scene_gate(false,true,true));
    assert!(!local_snow_scene_gate(false,false,true));
    assert!(!local_snow_scene_gate(false,true,false));
    assert!(!local_snow_scene_gate(false,false,false));
}
impl NativeSessionPlay {
    fn scene_snow_usable(&self)->bool {
        let local=self.bridge.role()==SessionRole::Solo
            && self.bridge.compact_tool_only_profile().is_some()
            && self.normal_tree_tag.is_none()
            && !self.bridge.local_split_selected()
            && self.bridge.surface().is_some_and(FrostSurface::is_compact);
        self.history_ready && !self.fatal_visual && self.bridge.fault().is_none()
            && local_snow_scene_gate(self.snow_ready,self.local_snow_resident_ready,local)
    }
    fn revoke_jetpack_input(&mut self){self.jetpack_held=false;self.jetpack_hold_armed=false;}
    fn open(
        role: SessionRole, root: &Path, terrain: &Arc<ForestTerrain>,
        layout: &Arc<ForestLayout>, support: &WorldSupport, direction: DVec3,
        heading: DVec3, sandbox: bool,
    ) -> Result<Self, String> {
        // Explicit E249 checkpoint read; never select a fleet or legacy slot,
        // auto-save, migrate or overwrite a supplied path.
        let resume = std::env::var_os("FOREST_SESSION_RESUME").map(PathBuf::from);
        let min_seq: u64 = std::env::var("FOREST_SESSION_MIN_SEQUENCE").unwrap_or_else(|_| "0".into())
            .parse().map_err(|_| "invalid FOREST_SESSION_MIN_SEQUENCE")?;
        if resume.is_none() && min_seq != 0 {
            return Err("minimum sequence requires explicit session resume".into());
        }
        let scope = match std::env::var_os("FOREST_SESSION_NETWORK_SCOPE") {
            Some(value) => preview_coop::TransportScope::from_label(value.to_str().ok_or("invalid network scope text")?)?,
            None => preview_coop::TransportScope::LocalOnly,
        };
        let ticket_out=std::env::var_os("FOREST_SESSION_TICKET_OUT").map(PathBuf::from);
        let ticket_in=std::env::var_os("FOREST_SESSION_TICKET_IN").map(PathBuf::from);
        if (role!=SessionRole::Host && ticket_out.is_some()) || (role!=SessionRole::Guest && ticket_in.is_some()) {
            return Err("ticket output requires host; ticket input requires guest".into());
        }
        if role==SessionRole::Solo && scope!=preview_coop::TransportScope::LocalOnly {
            return Err("trusted-lan scope requires an explicit network session".into());
        }
        let request = match role {
            SessionRole::Solo => NativeSessionRequest::Solo { resume:resume.map(|path|(path,min_seq)) },
            SessionRole::Host => {
                let address = match std::env::var_os("FOREST_SESSION_ADDR") {
                    Some(value)=>value.to_str().ok_or("invalid session bind address")?.to_owned(),
                    None if scope==preview_coop::TransportScope::LocalOnly=>"127.0.0.1:0".into(),
                    None=>return Err("trusted-lan host needs explicit FOREST_SESSION_ADDR IPv4 interface".into()),
                };
                let address:SocketAddrV4=address.parse().map_err(|_|"invalid session bind address")?;
                scope.validate_bind(address)?;
                NativeSessionRequest::Host { address,scope,resume:resume.map(|path|(path,min_seq)),ticket_out }
            }
            SessionRole::Guest => {
                if resume.is_some() { return Err("guest cannot restore a local checkpoint".into()); }
                let ticket = if let Some(path)=ticket_in {
                    if ["FOREST_SESSION_JOIN_ADDR","FOREST_SESSION_JOIN_EPOCH","FOREST_SESSION_JOIN_PROFILE","FOREST_SESSION_JOIN_TOKEN"]
                        .iter().any(|key|std::env::var_os(key).is_some()) {
                        return Err("choose private ticket file OR explicit join fields".into());
                    }
                    read_private_join_ticket(&path,scope)?
                } else {
                    let value = |key| std::env::var(key).map_err(|_| format!("missing private guest setup {key}"));
                    let address = value("FOREST_SESSION_JOIN_ADDR")?.parse().map_err(|_| "invalid private join address")?;
                    let epoch = value("FOREST_SESSION_JOIN_EPOCH")?.parse().map_err(|_| "invalid private join epoch")?;
                    let profile = value("FOREST_SESSION_JOIN_PROFILE")?.parse().map_err(|_| "invalid private join profile")?;
                    // The private token is never printed or displayed in a HUD.
                    let token = value("FOREST_SESSION_JOIN_TOKEN")?;
                    preview_coop::JoinTicket::from_hex_scoped(address, replica::WorldIdentity { epoch, profile }, &token,scope)?
                };
                NativeSessionRequest::Guest { ticket }
            }
        };
        Self::open_typed(request,root,terrain,layout,support,direction,heading,sandbox,false,false,false)
    }
    fn open_typed(
        request:NativeSessionRequest, root:&Path, terrain:&Arc<ForestTerrain>,layout:&Arc<ForestLayout>,
        support:&WorldSupport,direction:DVec3,heading:DVec3,sandbox:bool,fieldbook:bool,compact_solo:bool,compact_network:bool,
    ) -> Result<Self,String> {
        crate::global_session_bridge::start_trace(17,"open_typed entered");
        // Explicit selected candidate only. No selection from suffix or
        // network bytes. The old Solo-only choice still forbids other roles.
        if compact_solo&&compact_network||(compact_solo||compact_network)&&(!fieldbook||sandbox)
            ||compact_solo&&!matches!(&request,NativeSessionRequest::Solo{..}){
            return Err("compact Frost requires explicit direct-tool fieldbook and matching selected role".into());
        }
        let profile=global_save_adapter::global_save_profile(terrain,layout,SNOW_M)?;
        let story_settings:preview_story::StorySettings=global_story_settings::load(root)?;
        let context=SessionStart { profile:&profile,terrain,layout,support,
            spawn:SessionSpawn { direction,heading,pitch:-0.07,movement_settings:movement_settings() },
            story_settings:&story_settings,asset_root:root,sandbox };
        crate::global_session_bridge::start_trace(18,"open_typed context ready; preparing bridge/control pair");
        let (controls,mut bridge)=match request {
            NativeSessionRequest::Solo { resume }=>match (compact_solo||compact_network,resume) {
                (true,Some((path,minimum)))=>GlobalSessionControls::resume_compact_solo(&context,&path,minimum)?,
                (true,None)=>GlobalSessionControls::fresh_compact_solo(&context)?,
                (false,Some((path,minimum)))=>GlobalSessionControls::resume_solo(&context,&path,minimum)?,
                (false,None)=>GlobalSessionControls::fresh_solo(&context)?,
            },
            NativeSessionRequest::Host { address,scope,resume,ticket_out }=>{
                scope.validate_bind(address)?;
                if let Some(path)=&ticket_out {
                    if private_join_path(path)?.exists() { return Err("private join output already exists; choose a fresh path".into()); }
                }
                let (controls,bridge)=match (compact_network,resume) {
                    (true,Some((path,minimum)))=>GlobalSessionControls::resume_compact_host_scoped(&context,&path,address,None,minimum,scope)?,
                    (true,None)=>GlobalSessionControls::fresh_compact_host_scoped(&context,address,scope)?,
                    (false,Some((path,minimum)))=>GlobalSessionControls::resume_host_scoped(&context,&path,address,None,minimum,scope)?,
                    (false,None)=>GlobalSessionControls::fresh_host_scoped(&context,address,scope)?,
                };
                if let Some(path)=ticket_out { write_private_join_ticket(&path,controls.private_join_ticket(&bridge)?)?; }
                (controls,bridge)
            },
            NativeSessionRequest::LocalSplit{..}=>return Err("local split requires its selected combined original-HD constructor".into()),
            NativeSessionRequest::Guest { ticket }=>if compact_network{
                GlobalSessionControls::join_compact_guest(&context,ticket)?
            }else{GlobalSessionControls::join_guest(&context,ticket)?},
        };
        crate::global_session_bridge::start_trace(19,"open_typed bridge and controls ready; calling from_pair");
        Self::from_pair(controls,bridge,root,terrain,layout,&story_settings,fieldbook,None)
    }
    /// Real explicit schema-3 fieldbook route or separately selected
    /// schema-4 Solo storage power. No older-slot migration/fallback world.
    /// The actual original HD foot scene in a fresh-only isolated Sandbox.
    /// No extended owner, Fleet, transport, resume or other career slot.
    fn open_hd_sandbox(root:&Path,terrain:&Arc<ForestTerrain>,layout:&Arc<ForestLayout>,support:&WorldSupport,
        direction:DVec3,heading:DVec3,plan:&preview_world_support::NormalHomebasePlan,bank:&VerifiedOwnerTreeBank)->Result<Self,String>{
        let terms=global_extended_checkpoint::FrozenNormalSceneTerms::verified(terrain,layout,direction,root,plan,bank)?;
        let profile=global_save_adapter::global_save_profile(terrain,layout,SNOW_M)?;
        let story_settings:preview_story::StorySettings=global_story_settings::load(root)?;
        let context=SessionStart{profile:&profile,terrain,layout,support,
            spawn:SessionSpawn{direction,heading,pitch:-0.07,movement_settings:movement_settings()},story_settings:&story_settings,asset_root:root,sandbox:true};
        let bridge=GlobalSessionBridge::fresh_hd_sandbox(&context,plan,terms.tree_profile_tag(),bank.source_commit(),bank.original_other_commit())?;
        let identity=bridge.hd_sandbox_world().ok_or("actual HD Sandbox lifetime missing")?;
        if bridge.role()!=SessionRole::Solo||bridge.extended_world_identity().is_some()||bridge.scene_world_identity()!=Some(identity)
            ||bridge.hd_sandbox_homebase_selection()!=Some(terms.homebase_selection())||bridge.hd_sandbox_tree_profile_tag()!=Some(terms.tree_profile_tag()){
            return Err("actual selected HD Sandbox profile differs".into());}
        let controls=GlobalSessionControls::attach(&context,&bridge)?;
        let mut play=Self::from_pair(controls,bridge,root,terrain,layout,&story_settings,true,Some(plan))?;
        play.normal_tree_tag=Some(terms.tree_profile_tag());Ok(play)
    }
    fn open_extended(request:NativeSessionRequest,root:&Path,terrain:&Arc<ForestTerrain>,layout:&Arc<ForestLayout>,
        support:&WorldSupport,direction:DVec3,heading:DVec3,industry:bool,configured_heat:bool,host_fleet:bool,storage_power:bool,
        normal:Option<(&preview_world_support::NormalHomebasePlan,&VerifiedOwnerTreeBank)>,equipment_v9:bool,equipment_v10:bool,remote_breath_v11:bool,remote_tools_v13:bool,compact_extended_network:bool,industry_view_v14:bool,industry_topology_v15:bool,jetpack:bool,
        witness:&impl global_extended_checkpoint::ExtendedSceneWitness)->Result<NativeExtendedPrepared,String>{
        use global_extended_owner::{ExtendedSelection,ExtendedSessionOwner,ResearchProfileSource};
        let expected_role=match &request{NativeSessionRequest::Solo{..}=>SessionRole::Solo,
            NativeSessionRequest::Host{..}=>SessionRole::Host,NativeSessionRequest::Guest{..}=>SessionRole::Guest,
            NativeSessionRequest::LocalSplit{..}=>return Err("local split requires its selected combined original-HD constructor".into())};
        let solo=expected_role==SessionRole::Solo;
        if industry_topology_v15&&(solo||!compact_extended_network||!industry||storage_power||normal.is_some()||!configured_heat||jetpack){
            return Err("V15 mandatory industry topology requires matching non-HD Compact Extended Host/Guest only".into());
        }
        if jetpack&&(!solo||host_fleet||equipment_v9||equipment_v10||remote_breath_v11||remote_tools_v13||compact_extended_network||industry_view_v14||industry_topology_v15){
            return Err("V7 Jetpack has only its explicit actual local Solo route".into());}
        if (remote_breath_v11||remote_tools_v13)&&(storage_power||normal.is_some()){
            return Err("Optional Host tool observation requires an explicit network-compatible extended profile".into());}
        if compact_extended_network&&(storage_power||normal.is_some()||!configured_heat){
            return Err("Compact Extended requires its own configured network-compatible profile, not a local-only world".into());}
        if industry_view_v14&&(!compact_extended_network||!industry||storage_power||normal.is_some()||!configured_heat){
            return Err("V14 read-only industry requires matching Compact Extended industry builds".into());}
        if equipment_v10&&(equipment_v9||!configured_heat||storage_power||normal.is_some()){
            return Err("V10 requires the explicit configured extended network capability without V9 or a Solo-only profile".into());
        }
        if normal.is_some()&&(!solo||industry||host_fleet||storage_power){
            return Err("selected normal Homebase/HD world requires explicit local on-foot Solo without industry/fleet/storage".into());
        }
        let selection=ExtendedSelection {industry,research:Some(ResearchProfileSource::Balancing),fleet:normal.is_none()&&(solo||host_fleet),
            progress_stats:true,world_time:true,configured_heat};
        if storage_power&&(!solo||!industry||!selection.fleet){return Err("storage power requires explicit Solo industry and matching real Fleet capability".into());}
        let profile=global_save_adapter::global_save_profile(terrain,layout,SNOW_M)?;
        let story_settings:preview_story::StorySettings=global_story_settings::load(root)?;
        let context=SessionStart {profile:&profile,terrain,layout,support,
            spawn:SessionSpawn {direction,heading,pitch:-0.07,movement_settings:movement_settings()},
            story_settings:&story_settings,asset_root:root,sandbox:false};
        let (mut bridge,owner,fleet,guest_fleet,guest_industry,guest_industry_topology,ticket_out)=match request {
            NativeSessionRequest::Solo {resume}=>{
                let prepared=if jetpack{
                    match resume{
                        Some((path,minimum))=>ExtendedSessionOwner::resume_selected_solo_with_jetpack(&context,&path,selection,storage_power,false,normal,minimum,witness)?,
                        None=>ExtendedSessionOwner::fresh_solo_with_jetpack(&context,selection,storage_power,false,normal)?,
                    }
                }else if let Some((plan,bank))=normal {
                    match resume {
                        Some((path,minimum))=>ExtendedSessionOwner::resume_selected_normal_solo(&context,&path,selection,plan,bank,minimum,witness)?,
                        None=>ExtendedSessionOwner::fresh_normal_solo(&context,selection,plan,bank)?,
                    }
                }else if compact_extended_network{match resume {
                    Some((path,minimum))=>ExtendedSessionOwner::resume_selected_compact_solo(&context,&path,selection,false,minimum,witness)?,
                    None=>ExtendedSessionOwner::fresh_compact_solo(&context,selection,false)?,
                }}else{match (storage_power,resume) {
                    (true,Some((path,minimum)))=>ExtendedSessionOwner::resume_selected_solo_with_storage_power(&context,&path,selection,minimum,witness)?,
                    (true,None)=>ExtendedSessionOwner::fresh_solo_with_storage_power(&context,selection)?,
                    (false,Some((path,minimum)))=>ExtendedSessionOwner::resume_selected_solo(&context,&path,selection,minimum,witness)?,
                    (false,None)=>ExtendedSessionOwner::fresh_solo(&context,selection)?,
                }};
                let mut fleet=if normal.is_some(){
                    if prepared.fleet_profile().is_some(){return Err("selected on-foot world must not admit unverified vehicle collision".into());}None
                }else{Some(native_fleet::prepare_for_profile(prepared.fleet_profile().ok_or("missing selected real fleet profile")?,direction,heading)?)};
                let (bridge,owner)=prepared.finish(fleet.as_mut())?;
                if owner.storage_power_enabled()!=storage_power||owner.jetpack_selected()!=jetpack{return Err("selected Solo storage/Jetpack capability differs from actual owner".into());}
                (bridge,Some(owner),fleet,None,None,None,None)
            }
            NativeSessionRequest::Host {address,scope,resume,ticket_out}=>{
                scope.validate_bind(address)?;
                if let Some(path)=&ticket_out {if private_join_path(path)?.exists(){return Err("private join output already exists; choose a fresh path".into());}}
                let prepared=if industry_topology_v15{match resume{
                    Some((path,minimum))=>ExtendedSessionOwner::resume_selected_compact_host_v15_scoped(&context,&path,address,scope,selection,None,minimum,witness)?,
                    None=>ExtendedSessionOwner::fresh_compact_host_v15_scoped(&context,address,scope,selection)?,
                }}else if compact_extended_network{match resume {
                    Some((path,minimum))=>ExtendedSessionOwner::resume_selected_compact_host_scoped(&context,&path,address,scope,selection,None,minimum,witness)?,
                    None=>ExtendedSessionOwner::fresh_compact_host_scoped(&context,address,scope,selection)?,
                }}else{match resume {
                    Some((path,minimum))=>ExtendedSessionOwner::resume_selected_host_scoped(&context,&path,address,scope,selection,minimum,witness)?,
                    None=>ExtendedSessionOwner::fresh_host_scoped(&context,address,scope,selection)?,
                }};
                let mut fleet=if host_fleet {Some(native_fleet::prepare_for_profile(prepared.fleet_profile().ok_or("missing selected real Host fleet profile")?,direction,heading)?)}else{None};
                let (bridge,owner)=prepared.finish(fleet.as_mut())?;
                (bridge,Some(owner),fleet,None,None,None,ticket_out)
            }
            NativeSessionRequest::LocalSplit{..}=>return Err("local split requires its selected combined original-HD constructor".into()),
            NativeSessionRequest::Guest {ticket}=>{
                let (mut bridge,profile,industry_read,topology_read)=if industry_topology_v15{
                    let(bridge,profile,panel,topology)=ExtendedSessionOwner::join_compact_guest_with_industry_topology(&context,ticket,selection,industry_view_v14)?;
                    (bridge,profile,panel,Some(topology))
                }else if industry_view_v14{
                    let(bridge,profile,read)=ExtendedSessionOwner::join_compact_guest_with_industry_read(&context,ticket,selection)?;
                    (bridge,profile,Some(read),None)
                }else if compact_extended_network{
                    let(bridge,profile)=ExtendedSessionOwner::join_compact_guest_with_fleet_profile(&context,ticket,selection)?;
                    (bridge,profile,None,None)
                }else{
                    let(bridge,profile)=ExtendedSessionOwner::join_guest_with_fleet_profile(&context,ticket,selection)?;
                    (bridge,profile,None,None)
                };
                if profile.is_some()!=host_fleet{return Err("selected Guest fleet profile mismatch".into());}
                bridge.enable_guest_world_time_replication()?;
                (bridge,None,None,profile,industry_read,topology_read,None)
            }
        };
        // The real installed typed identity, not a filename/flag, distinguishes
        // compact Extended Solo storage from compact Extended Host/Guest wire.
        if bridge.role()!=expected_role||bridge.compact_extended_selected()!=compact_extended_network
            ||bridge.compact_extended_network_selected()!=(compact_extended_network&&!solo)
            ||owner.as_ref().is_some_and(|actual|actual.compact_storage_enabled()!=compact_extended_network)
            ||bridge.industry_topology_selected()!=industry_topology_v15
            ||guest_industry_topology.is_some()!=(industry_topology_v15&&expected_role==SessionRole::Guest)
            ||guest_industry.is_some()!=(industry_view_v14&&expected_role==SessionRole::Guest){
            return Err("Actual Compact Extended role/profile differs from explicit selection".into());}
        if bridge.role()!=SessionRole::Solo{
            // Exactly one explicit compatible mode, before controls, the first
            // owner poll and private ticket publication. Negotiation still must
            // complete with the authenticated peer; no V10-to-V9 fallback.
            if equipment_v10{bridge.enable_guest_equipment_v10()?;}
            else if equipment_v9{bridge.enable_guest_equipment_v9()?;}
            // V11 is an independently negotiated read-only accepted Host
            // Hauch presentation lane. Never replace V8/V9/V10 or authorize
            // a new action; opt in before controls/first poll/invitation.
            if remote_breath_v11{bridge.enable_remote_host_breath_v11()?;}
            // V13 is independent accepted Host tools 1..13; V11 exclusively
            // owns Hauch (index zero). Both may be explicitly selected without
            // replacing V8/V9/V10 commands or creating a second authority.
            if remote_tools_v13{bridge.enable_remote_host_tools_v13()?;}
            // The typed Guest factory already installed its actual read
            // lane. Host only opts in through its actual installed owner.
            // No new permission for building/robot/Guest actions.
            if industry_view_v14&&bridge.role()==SessionRole::Host{
                owner.as_ref().ok_or("V14 requires actual local Host industry owner")?.enable_industry_view_v14(&mut bridge)?;
            }
        }
        // The selected standalone marker must come from the SAME immutable
        // actual normal owner as its original geometry and HD tree bank. Do
        // not create a historical-village map before validating that proof.
        let actual_tag=owner.as_ref().and_then(ExtendedSessionOwner::normal_tree_profile_tag);
        if actual_tag!=normal.and_then(|(_,bank)|bank.profile_tag())||actual_tag.is_some()!=normal.is_some(){
            return Err("actual selected normal scene profile readback differs".into());
        }
        let selected_plan=match (normal,owner.as_ref()) {
            (Some((plan,_)),Some(actual))=>{
                let frozen=plan.frozen_selection_bytes();
                if bridge.role()!=SessionRole::Solo||bridge.extended_world_identity()!=Some(actual.world_identity())
                    ||actual.normal_homebase_selection()!=Some(frozen.as_slice()) {
                    return Err("actual selected normal Homebase marker profile differs".into());
                }
                Some(plan)
            }
            (None,actual) if actual.and_then(ExtendedSessionOwner::normal_homebase_selection).is_none()=>None,
            _=>return Err("selected normal Homebase marker has no matching actual owner".into()),
        };
        let controls=GlobalSessionControls::attach(&context,&bridge)?;
        let mut play=Self::from_pair(controls,bridge,root,terrain,layout,&story_settings,true,selected_plan)?;
        play.normal_tree_tag=actual_tag;
        // The fieldbook publishes the private capability only AFTER actual
        // native owner, fleet and industry presentation have attached.
        Ok(NativeExtendedPrepared {play,owner,fleet,guest_fleet,guest_industry,guest_industry_topology,ticket_out})
    }
    /// Distinct original HD on-foot compact network selection. Do not
    /// broaden any ordinary NormalSolo, compact Extended or V15 route.
    fn open_hd_network(request:NativeSessionRequest,root:&Path,terrain:&Arc<ForestTerrain>,layout:&Arc<ForestLayout>,
        support:&WorldSupport,direction:DVec3,heading:DVec3,plan:&preview_world_support::NormalHomebasePlan,
        bank:&VerifiedOwnerTreeBank,remote_breath_v11:bool,remote_tools_v13:bool)
        ->Result<(Self,Option<global_extended_owner::ExtendedSessionOwner>,Option<PathBuf>),String>{
        use global_extended_owner::{ExtendedSelection,ExtendedSessionOwner,ResearchProfileSource};
        let profile=global_save_adapter::global_save_profile(terrain,layout,SNOW_M)?;
        let story_settings=global_story_settings::load(root)?;
        let context=SessionStart{profile:&profile,terrain,layout,support,
            spawn:SessionSpawn{direction,heading,pitch:-0.07,movement_settings:movement_settings()},
            story_settings:&story_settings,asset_root:root,sandbox:false};
        let selection=ExtendedSelection{industry:false,research:Some(ResearchProfileSource::Balancing),fleet:false,
            progress_stats:true,world_time:true,configured_heat:true};
        let (mut bridge,owner,ticket_out)=match request{
            NativeSessionRequest::Host{address,scope,resume,ticket_out}=>{
                scope.validate_bind(address)?;
                let path=ticket_out.ok_or("selected HD Host requires a new private invitation output")?;
                if private_join_path(&path)?.exists(){return Err("private HD invitation already exists".into());}
                let witness=native_hd_network_activation::HdNetworkCheckpointWitness;
                let prepared=match resume{
                    Some((path,minimum))=>ExtendedSessionOwner::resume_selected_compact_hd_network_host_scoped(
                        &context,&path,address,scope,selection,plan,bank,None,minimum,&witness)?,
                    None=>ExtendedSessionOwner::fresh_compact_hd_network_host_scoped(&context,address,scope,selection,plan,bank)?,
                };
                let (bridge,owner)=prepared.finish_hd_network_quarantined()?;
                (bridge,Some(owner),Some(path))
            },
            NativeSessionRequest::Guest{ticket}=>{
                let mut bridge=ExtendedSessionOwner::join_compact_hd_network_guest(&context,ticket,selection,plan,bank)?;
                bridge.enable_guest_world_time_replication()?;
                (bridge,None,None)
            },
            NativeSessionRequest::Solo{..}|NativeSessionRequest::LocalSplit{..}=>return Err("selected original HD network is Host/Guest only".into()),
        };
        let expected=plan.frozen_selection_bytes();
        let tag=bank.profile_tag().ok_or("actual original HD network bank unavailable")?;
        let (actual_world,actual_plan,actual_tag)=bridge.hd_network_scene_selection().ok_or("actual selected HD network profile unavailable")?;
        if actual_plan!=expected.as_slice()||actual_tag!=tag||!bridge.hd_network_quarantined()||bridge.industry_topology_selected()
            ||bridge.network_world()!=Some(actual_world)
            ||owner.as_ref().is_some_and(|o|o.world_identity()!=actual_world||o.hd_network_scene_selection()!=Some((actual_plan,tag))
                ||o.fleet_profile().is_some()||o.industry().is_some())
            ||(bridge.role()==SessionRole::Host)!=owner.is_some(){return Err("actual selected original HD network identity mismatch".into());}
        // Both independently selected matching builds use actual configured
        // V10; no legacy/V8/V9 fallback while the HD scene is pending.
        bridge.enable_guest_equipment_v10()?;
        if remote_breath_v11{bridge.enable_remote_host_breath_v11()?;}
        if remote_tools_v13{bridge.enable_remote_host_tools_v13()?;}
        let controls=GlobalSessionControls::attach(&context,&bridge)?;
        let mut play=Self::from_pair(controls,bridge,root,terrain,layout,&story_settings,true,Some(plan))?;
        play.normal_tree_tag=Some(tag);
        Ok((play,owner,ticket_out))
    }
    fn from_pair(controls:GlobalSessionControls,mut bridge:GlobalSessionBridge,root:&Path,
        terrain:&Arc<ForestTerrain>,layout:&Arc<ForestLayout>,story_settings:&preview_story::StorySettings,
        fieldbook:bool,normal_plan:Option<&preview_world_support::NormalHomebasePlan>)->Result<Self,String> {
        crate::global_session_bridge::start_trace(20,"from_pair entered; preparing initial map");
        if bridge.role()==SessionRole::Guest {
            bridge.enable_guest_object_replication(Arc::clone(terrain),Arc::clone(layout))?;
        }
        // A fresh original Main Base session starts beside its actual ramp.
        // Resume and Guest constructors cannot arm this authority lease.
        let fresh_homebase_view=normal_plan.map(|p|bridge.place_fresh_homebase_entrance(terrain,layout,p)).transpose()?.unwrap_or(false);
        // The read-only radio anchor survives optional map generation failure,
        // but only the exact frozen standalone plan may supply its direction.
        let normal_homebase_direction=normal_plan.map(|plan|
            global_map_adapter::normal_homebase_direction(layout,terrain,plan)).transpose()?;
        // The real story and frost profile are already fixed by SessionStart.
        // Construct a single read-only map for explicit fieldbook authority.
        let (map_adapter,map_status)=if fieldbook && bridge.role()!=SessionRole::Guest {
            match bridge.surface().ok_or_else(||"confirmed map surface unavailable".to_owned())
                .and_then(|surface|match normal_plan {
                    Some(plan)=>global_map_adapter::GlobalMapAdapter::new_with_normal_homebase(layout,terrain,surface,story_settings,17,plan),
                    None=>global_map_adapter::GlobalMapAdapter::new(layout,surface,story_settings,17),
                }) {
                Ok(adapter)=>(Some(adapter),String::new()),Err(e)=>(None,format!("Karte: {e}")),
            }
        }else{(None,String::new())};
        crate::global_session_bridge::start_trace(21,"from_pair map built; returning NativeSessionPlay");
        Ok(Self {
            map_adapter,scanner_external: default(),controls, bridge, root: root.to_owned(), normal_tree_tag:None, normal_homebase_direction, fresh_homebase_view, normal_foot_ready:None, normal_station_parked:None,snow_motion_prior:None,snow_motion_stamp:None,queued_pending_visual_authority:None,pending_visual_heat_debt:PendingVisualHeatDebt::default(),audio_pending_held:false,audio_pending_interval:false, queued: None, door_offer:false, jetpack_held:false,jetpack_hold_armed:false,object_scene_frame: None,
            mouse_look: NativeMouseLook::default(),
            object_stamp: None, object_guest_session: None, guest_camera_frame: None,
            wetness_frontier: None,
            history_ready: false, pending: SnowDirtyQueue::default(), trace_snow:None, heightfield_journal:None, snow_ready: false,snow_exact_ready:false, local_snow_resident_ready:false,
            fatal_visual: false, status: map_status, shop: false, shop_cursor: 0,
        })
    }
    fn notice_session_wetness(&mut self, wet:&mut MeltWetness,tick:&ControlsTick) {
        let frontier=SessionWetnessFrontier::from_session(&self.bridge);
        if self.wetness_frontier.is_none_or(|old|frontier.replaces(old)) { wet.clear(); }
        if self.fatal_visual || tick.session.authority_fault.is_some() {
            wet.clear();
            self.wetness_frontier=None;
            return;
        }
        // Solo keeps its exact paired receipt path, including actual accepted
        // positive changed surface. Host direct receipts now expose only the
        // bounded genuine BeforeTiles prefix, never guessed remote/due prestate.
        match &tick.session.authority {
            SessionFrameAuthority::Solo(runtime)=>{
                for receipt in &runtime.heat.receipts {notice_confirmed_wetness(wet,&receipt.delta,&receipt.before);}
            }
            SessionFrameAuthority::Host {..}=>match tick.session.confirmed_direct_receipts() {
                Ok(rows)=>for row in rows {if let Some(before)=row.before {notice_confirmed_wetness(wet,row.delta,before);}},
                Err(_)=>{wet.clear();self.wetness_frontier=None;return;}
            },
            // Guest snapshot/after-state alone is never a before witness.
            _=>{},
        }
        self.wetness_frontier=Some(frontier);
    }
    fn snow_candidate_chunks(stream: &GlobalStreamRender) -> Vec<ChunkId> {
        stream.snow_candidate_chunks()
    }
    fn refresh_resident_frost(&mut self, stream: &GlobalStreamRender) -> Result<(), String> {
        if let Some(journal)=&mut self.heightfield_journal{journal.reset(self.bridge.source_sequence());}
        self.pending.clear();self.trace_snow=None;self.snow_ready=false;self.snow_exact_ready=false;self.local_snow_resident_ready=false;
        let Some(frost)=self.bridge.surface() else{self.history_ready=false;return Ok(());};
        if frost.radius_m().to_bits()!=stream.terrain().radius_m().to_bits(){return Err("foreign current frost render profile".into());}
        // Ready means that the actual authority/replica is present and valid,
        // not that the entire world was copied into a lifetime dirty history.
        // On initial/restore/real recovery, only current visible and hidden
        // staged Earth need work. Future residency queries the live scalar.
        self.pending.receipt(Self::snow_candidate_chunks(stream))?;
        self.history_ready=true;
        Ok(())
    }
    fn notice_delta(&mut self, delta: &ThawDelta, stream: &GlobalStreamRender) -> Result<(), String> {
        notice_snow_delta(&mut self.pending,delta,stream)
    }
    fn update_history(&mut self, tick: &ControlsTick, stream: &GlobalStreamRender, trace_pulse:Option<forest_perf_probe::TracePulseId>) -> Result<(), String> {
        if self.bridge.surface().is_none()||!self.history_ready{return self.refresh_resident_frost(stream);}
        match &tick.session.authority {
            SessionFrameAuthority::Solo(runtime)=>{
                if runtime.heat.receipts.iter().any(|r|r.delta.changed_cells!=0){
                    // The single direct authority tick owns this batch. If
                    // any changing receipt lacks positive finite ground
                    // thaw, do not claim a unique trace causality for it.
                    let trace=trace_pulse.filter(|_|!self.fatal_visual&&tick.session.authority_fault.is_none()
                        &&runtime.heat.receipts.iter().filter(|r|r.delta.changed_cells!=0)
                            .all(|r|r.delta.newly_thawed_m2.is_finite()&&r.delta.newly_thawed_m2>0.))
                        .map(|pulse|(pulse,&mut self.trace_snow));
                    notice_snow_receipts(&mut self.pending,stream,runtime.heat.receipts.iter().map(|r|&r.delta),trace)?;
                }
            }
            SessionFrameAuthority::Host{network,..}=>{
                if network.accepted_deltas().any(|d|d.frost.changed_cells!=0){
                    notice_snow_receipts(&mut self.pending,stream,network.accepted_deltas().map(|d|&d.frost),None)?;
                }
            }
            SessionFrameAuthority::Guest{network,..}=>{
                use global_coop_adapter::GuestFrostUpdate;
                match &network.frost_update{
                    GuestFrostUpdate::Unchanged=>{},
                    GuestFrostUpdate::Full=>return self.refresh_resident_frost(stream),
                    GuestFrostUpdate::ChangedKeys(keys)=>{
                        if !keys.is_empty(){
                            let frost=self.bridge.surface().ok_or("current authenticated Guest Frost is absent")?;
                            let changed=DirtyFrostTiles::from_applied_keys(frost,keys)?;
                            self.pending.receipt(dirty_snow_chunks(&changed,stream.state().grid(),&Self::snow_candidate_chunks(stream))?)?;
                        }
                    }
                }
            }
        }
        if let Some(journal)=&mut self.heightfield_journal {
            journal.observe(&tick.session,self.bridge.source_sequence());
        }
        Ok(())
    }
}
fn main() -> AppExit {run_native(None)}
/// Dormant future normal entry: approval is currently absent, and no Cargo
/// target or candidate launch switches reach this function. Same native App,
/// renderer, fieldbook and authority, not a second runtime registration.
/// The product route must never accidentally read a candidate proof, slot or
/// development mode supplied by a launcher's environment. No values are logged.
fn check_product_launch_isolation()->Result<(),String>{
    if std::env::vars_os().any(|(key,_)|{let key=key.to_string_lossy().to_ascii_uppercase();key.starts_with("FOREST_")||key.starts_with("ALW_")}){
        return Err("Normaler Produktstart akzeptiert keine Architektur-/FOREST_-Entwicklungsvariablen.".into());
    }
    if std::env::args_os().skip(1).next().is_some(){
        return Err("Normaler Produktstart akzeptiert keine Entwicklerargumente.".into());
    }
    Ok(())
}
/// The pre-world Cozy presentation hands one typed selector result here.
/// The approved native entry uses the same run_native function, so the real
/// renderer/session owner is constructed exactly once for the chosen world.
fn run_approved_product_selected(menu:&mut native_book::ProductPreWorldMenu,
    selection:forest_product_entry::ProductLaunchSelection)->Result<AppExit,String>{
    check_product_launch_isolation()?;
    forest_product_entry::run_selected(menu.take_bootstrap()?,selection)
}
fn run_approved_product()->Result<AppExit,String>{
    check_product_launch_isolation()?;
    let sources=native_product::NativeProductSources::prepare()?;
    Ok(run_native(Some(sources)))
}
fn run_native(mut product:Option<native_product::NativeProductSources>)->AppExit{
    // Opt-in wall times include expensive generation before any Bevy schedule
    // or the in-App native proof timeout. Do not initialize a clock normally.
    let startup_clock=(std::env::var_os("FOREST_STARTUP_PROFILE").as_deref()==Some(std::ffi::OsStr::new("1"))).then(std::time::Instant::now);
    let startup_stage=|stage:&str|if let Some(clock)=startup_clock.as_ref(){
        println!("WORLD_STARTUP_STAGE stage={stage} elapsed_ms={}",clock.elapsed().as_millis());
    };
    startup_stage("entry");
    let product_selected=product.is_some();
    if product_selected { check_product_launch_isolation().expect("isolated normal product entry"); }
    let requested_root=if let Some(source)=&product{source.startup.asset_root().to_owned()}else{
        std::env::var_os("FOREST_ASSET_ROOT").map(PathBuf::from)
            .unwrap_or_else(||std::env::current_dir().expect("actual native working directory").join("runtime-assets"))};
    // Exactly the same resolved root goes to the existing AssetServer,
    // original banks, owner factories and the single lazy swim profile.
    let root=bind_native_asset_root(&requested_root).expect("actual native asset root")
        .to_str().expect("actual AssetServer root must be valid UTF-8").to_owned();
    let proof = std::env::var_os("FOREST_GLOBAL_PROOF").map(PathBuf::from);
    if let Some(p) = &proof {
        std::fs::create_dir_all(p).expect("proof folder");
    }
    let hd_combined_generator=product_selected||match std::env::var_os("FOREST_FIELDBOOK_HD_COMBINED_GENERATOR"){
        None=>false,Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
        _=>panic!("FOREST_FIELDBOOK_HD_COMBINED_GENERATOR must be 0 or 1"),
    };
    let selected_planet=NativePlanetSelection::requested(Path::new(&root),product_selected).expect("invalid selected native planet size");
    let generation_v2=selected_planet.as_ref().is_some_and(|s|s.selected.version()==global_save_adapter::planet_size::CURATED_PLANET_SIZE_PROFILE_VERSION);
    // Deliberate new development-only domain; never reinterpret an old
    // save/slot, old invitation, or activate from a rendered planet size.
    let paged_ground=match std::env::var_os("FOREST_FIELDBOOK_PAGED_GROUND"){
        None=>false,Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
        _=>panic!("FOREST_FIELDBOOK_PAGED_GROUND must be 0 or 1"),
    };
    assert!(!paged_ground||!product_selected&&selected_planet.is_some()&&std::env::var("FOREST_FIELDBOOK").as_deref()==Ok("1"),
        "Paged candidate requires explicit typed selected Fieldbook world");
    assert!(paged_ground||["FOREST_BOOK_PAGED_SOLO_SLOT","FOREST_BOOK_PAGED_V2_SOLO_SLOT","FOREST_BOOK_PAGED_HOST_SLOT","FOREST_BOOK_PAGED_LOCAL_SPLIT_SLOT"].iter().all(|k|std::env::var_os(k).is_none()),
        "Paged slots require explicit new paged profile");
    assert!(generation_v2||std::env::var_os("FOREST_BOOK_PAGED_V2_SOLO_SLOT").is_none(),"V2 private slot requires explicit curated generation");
    assert!(!hd_combined_generator||product_selected||selected_planet.is_some(),
        "V19 generator-inclusive HD network requires explicit typed selected planet size");
    startup_stage("before_world_source");
    let native_product::NativeWorldSource{terrain,mut layout,home,endpoint,mut start}=if let Some(source)=&product{source.world.clone()}
        else if let Some(selected)=selected_planet.as_ref(){native_product::world_source_for_size(selected.selected,selected.seed).expect("actual selected native world source")}
        else{native_product::world_source().expect("actual native world source")};
    startup_stage("world_source_ready");
    if let Some(source)=product.as_ref(){
        let actual=global_save_adapter::global_save_profile(&terrain,&layout,SNOW_M).expect("actual approved product size profile");
        source.roles.check_world_selection(actual.selected_size().expect("actual approved product typed size"),actual.identity().seed)
            .expect("actual approved product geometry/seed differs");
        ACTIVE_WORLD_GEOMETRY.set((terrain.radius_m(),actual.face_resolution())).expect("one immutable native product size");
    }else if let Some(selected)=selected_planet.as_ref(){
        let actual=global_save_adapter::global_save_profile(&terrain,&layout,SNOW_M).expect("actual selected size profile");
        assert_eq!(actual.selected_size(),Some(selected.selected),"selected native geometry/profile differs");
        ACTIVE_WORLD_GEOMETRY.set((terrain.radius_m(),actual.face_resolution())).expect("one immutable native size");
    }
    let swim_proof = native_swim_proof::requested();
    let mut swim_lake = None;
    let swim_shore = swim_proof.as_ref().map(|_| if std::env::var_os("FOREST_SESSION_ROLE").is_some() {
        let (start, lake, metres) = native_swim_proof::home_lake(&terrain, home.direction, home.clearing_radius_m);
        swim_lake = Some((lake, metres));
        (start, tangent(lake, start))
    } else { native_swim_proof::shore(&terrain, &layout) });
    if let Some((shore, _)) = swim_shore { start = shore; }
    let first = terrain.ground_position(start).unwrap();
    let frame = LocalFrame::from_radial(first, start).unwrap();
    let game_proof = std::env::var_os("FOREST_GLOBAL_GAMEPLAY_PROOF").map(PathBuf::from);
    assert!(
        proof.is_none() || game_proof.is_none(),
        "choose one proof mode"
    );
    let native_decor = proof.is_none();
    // Existing historical proof routes retain exact old timing. Real native
    // gameplay (including fieldbook and the fleet preview) pairs each earth
    // replacement with its actual canonical Frost shell before publication.
    let paired_snow=native_decor&&game_proof.is_none();
    let mut app = App::new();
    // The verified sandstone bank belongs to every actual selected terrain,
    // including the dormant typed product cohort with no candidate env DTO.
    if terrain.selected_planet_recipe().is_some()&&layout::ARID_ROCK_ACTIVE{
        let bank=global_decor_runtime::VerifiedAridRockBank::verify(Path::new(&root))
            .expect("actual selected original sandstone collision bank");
        app.insert_resource(bank);
    }
    if let Some(selected)=selected_planet{app.insert_resource(selected);}
    if paired_snow{
        app.insert_resource(PairedSnowEnabled).add_systems(Update,prepare_paired_snow
            .in_set(GlobalStreamingRenderSet).after(GlobalStreamingStageSet).before(GlobalStreamingPublishSet));
    }
    let complete = std::env::args().any(|a| a == "--gesamtprobe")
        && proof.is_none() && game_proof.is_none();
    let vehicles = (complete || std::env::args().any(|a| a == "--fahrzeuge"))
        && proof.is_none() && game_proof.is_none();
    let fieldbook=product_selected||std::env::var("FOREST_FIELDBOOK").as_deref()==Ok("1");
    assert!(fieldbook||std::env::var_os("FOREST_BOOK_LANGUAGE_FILE").is_none(),"private Forest language preference requires explicit fieldbook profile");
    assert!(fieldbook||std::env::var_os("FOREST_FIELDBOOK_GUEST_EQUIPMENT_V9").is_none_or(|v|v=="0"),
        "V9 equipment requires explicit compatible extended fieldbook builds");
    assert!(fieldbook||std::env::var_os("FOREST_FIELDBOOK_GUEST_CONFIGURED_V10").is_none_or(|v|v=="0"),
        "V10 equipment requires explicit compatible configured extended fieldbook builds");
    assert!(fieldbook||std::env::var_os("FOREST_FIELDBOOK_HOST_BREATH_V11").is_none_or(|v|v=="0"),
        "V11 Host breath requires explicit compatible extended fieldbook builds");
    assert!(fieldbook||std::env::var_os("FOREST_FIELDBOOK_HOST_TOOLS_V13").is_none_or(|v|v=="0"),
        "V13 Host tool observation requires explicit compatible extended fieldbook builds");
    assert!(fieldbook||std::env::var_os("FOREST_FIELDBOOK_INDUSTRY_VIEW_V14").is_none_or(|v|v=="0"),
        "V14 read-only industry requires explicit matching Compact Extended fieldbook builds");
    assert!(fieldbook||std::env::var_os("FOREST_FIELDBOOK_INDUSTRY_TOPOLOGY_V15").is_none_or(|v|v=="0"),
        "Mandatory V15 industry topology requires explicit matching Compact Extended fieldbook builds");
    assert!(fieldbook||std::env::var_os("FOREST_BOOK_COMPACT_INDUSTRY_V15_HOST_SLOT").is_none(),
        "Private V15 Host slot requires explicit matching fieldbook profile");
    assert!(fieldbook||std::env::var_os("FOREST_FIELDBOOK_JETPACK").is_none_or(|v|v=="0"),
        "V7 Jetpack requires explicit local extended fieldbook profile");
    assert!(fieldbook||["FOREST_BOOK_JETPACK_SOLO_SLOT","FOREST_BOOK_COMPACT_JETPACK_SOLO_SLOT"].iter().all(|key|std::env::var_os(key).is_none()),
        "V7 Jetpack private slots require explicit fieldbook profile");
    assert!(fieldbook||std::env::var_os("FOREST_FIELDBOOK_ROBOT_TRACKS").is_none_or(|v|v=="0"),
        "original robot tracks require explicit Compact Combined V7 Solo fieldbook profile");
    assert!(fieldbook||std::env::var_os("FOREST_BOOK_COMPACT_JETPACK_TRACKS_SOLO_SLOT").is_none(),
        "private original tracks slot requires explicit Compact Combined V7 Solo fieldbook profile");
    assert!(fieldbook||std::env::var_os("FOREST_FIELDBOOK_GAS_GENERATOR").is_none_or(|v|v=="0"),
        "original gas generator requires explicit Compact Combined original Tracks V7 Solo fieldbook profile");
    assert!(fieldbook||std::env::var_os("FOREST_BOOK_COMPACT_JETPACK_TRACKS_GENERATOR_SOLO_SLOT").is_none(),
        "private original gas generator slot requires explicit Compact Combined original Tracks V7 Solo fieldbook profile");
    assert!(fieldbook||std::env::var_os("FOREST_FIELDBOOK_NORMAL_STATION").is_none_or(|v|v=="0"),
        "selected normal station requires its explicit fieldbook profile");
    assert!(fieldbook||std::env::var_os("FOREST_FIELDBOOK_NORMAL_STATION_COMPACT").is_none_or(|v|v=="0"),
        "Compact V5 station requires its explicit fieldbook profile");
    assert!(fieldbook||std::env::var_os("FOREST_BOOK_COMPACT_STATION_SOLO_SLOT").is_none(),
        "Compact V5 station slot requires explicit fieldbook profile");
    assert!(fieldbook||std::env::var_os("FOREST_FIELDBOOK_NORMAL_STATION_INDUSTRY").is_none_or(|v|v=="0"),
        "Combined V6 Station requires explicit fieldbook profile");
    assert!(fieldbook||["FOREST_BOOK_COMBINED_STATION_SOLO_SLOT","FOREST_BOOK_COMPACT_COMBINED_STATION_SOLO_SLOT"].iter().all(|key|std::env::var_os(key).is_none()),
        "Combined V6 Station slot requires explicit fieldbook profile");
    assert!(fieldbook||std::env::var_os("FOREST_FIELDBOOK_ROBOT_POWER").is_none_or(|v|v=="0"),
        "E288 robot-only power requires its explicit fieldbook and selected source root");
    assert!(fieldbook||["FOREST_BOOK_COMPACT_ROBOT_POWER_SOLO_SLOT","FOREST_BOOK_COMPACT_ROBOT_POWER_V17_HOST_SLOT",
        "FOREST_BOOK_COMPACT_ROBOT_POWER_V19_HOST_SLOT"].iter().all(|key|std::env::var_os(key).is_none()),
        "E288 private role slots require their explicit fieldbook");
    let normal_world=product_selected||match std::env::var_os("FOREST_FIELDBOOK_NORMAL_WORLD"){
        None=>false,Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
        _=>panic!("FOREST_FIELDBOOK_NORMAL_WORLD must be 0 or 1"),
    };
    let hd_sandbox=match std::env::var_os("FOREST_FIELDBOOK_HD_SANDBOX"){
        None=>false,Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
        _=>panic!("FOREST_FIELDBOOK_HD_SANDBOX must be 0 or 1"),
    };
    assert!(!hd_sandbox||(fieldbook&&normal_world&&std::env::var_os("FOREST_FIELDBOOK_EXTENDED").is_none_or(|v|v=="0")),
        "isolated fresh HD Sandbox requires the explicit nonextended original-bank fieldbook");
    assert!(!normal_world||(fieldbook&&(product_selected||hd_sandbox||std::env::var("FOREST_FIELDBOOK_EXTENDED").as_deref()==Ok("1"))),
        "normal original Homebase/HD requires explicit extended fieldbook or separate fresh HD Sandbox");
    let compact_solo=match std::env::var_os("FOREST_FIELDBOOK_COMPACT_SOLO"){
        None=>false,Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
        _=>panic!("FOREST_FIELDBOOK_COMPACT_SOLO must be 0 or 1"),
    };
    let compact_network=match std::env::var_os("FOREST_FIELDBOOK_COMPACT_NETWORK"){
        None=>false,Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
        _=>panic!("FOREST_FIELDBOOK_COMPACT_NETWORK must be 0 or 1"),
    };
    let compact_extended_network=product_selected||match std::env::var_os("FOREST_FIELDBOOK_COMPACT_EXTENDED_NETWORK"){
        None=>false,Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
        _=>panic!("FOREST_FIELDBOOK_COMPACT_EXTENDED_NETWORK must be 0 or 1"),
    };
    let hd_v16=match std::env::var_os("FOREST_FIELDBOOK_HD_NETWORK_V16"){
        None=>false,Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
        _=>panic!("FOREST_FIELDBOOK_HD_NETWORK_V16 must be 0 or 1"),
    };
    let hd_combined_v17=product_selected||match std::env::var_os("FOREST_FIELDBOOK_HD_COMBINED_V17"){
        None=>false,Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
        _=>panic!("FOREST_FIELDBOOK_HD_COMBINED_V17 must be 0 or 1"),
    };
    let local_split=match std::env::var_os("FOREST_FIELDBOOK_LOCAL_SPLIT"){
        None=>false,Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
        _=>panic!("FOREST_FIELDBOOK_LOCAL_SPLIT must be 0 or 1"),
    };
    assert!(!local_split||!product_selected&&hd_combined_generator&&fieldbook&&app.world().get_resource::<NativePlanetSelection>().is_some_and(|s|!s.guest_bootstrap_only),
        "local split requires explicit original E289 generator-inclusive selected candidate; product remains unapproved");
    assert!(local_split||std::env::var_os("FOREST_BOOK_COMPACT_LOCAL_SPLIT_SLOT").is_none(),
        "private local split slot is exclusive to explicit local split");
    assert!(!local_split||["FOREST_BOOK_COMPACT_ROBOT_POWER_V19_HOST_SLOT","FOREST_BOOK_TICKET_OUT","FOREST_BOOK_HOST_IP",
        "FOREST_BOOK_HOST_PORT","FOREST_SESSION_TICKET_IN","FOREST_SESSION_TICKET_OUT","FOREST_SESSION_ROLE",
        "FOREST_SESSION_RESUME","FOREST_PLANET_JOIN_FILE","FOREST_PLANET_JOIN_HANDOFF"].iter().all(|key|std::env::var_os(key).is_none())
        &&std::env::var_os("FOREST_SESSION_NETWORK_SCOPE").is_none_or(|v|v=="local"),
        "local split cannot select any LAN listener, invitation, or historical slot");
    assert!(!(hd_v16&&hd_combined_v17),"select exactly one original HD network profile");
    assert!(!hd_combined_generator||hd_combined_v17&&fieldbook&&normal_world&&compact_extended_network&&!hd_sandbox,
        "V19 generator requires the explicit common combined network lane and typed original fieldbook sources");
    assert!(hd_combined_generator||std::env::var_os("FOREST_BOOK_COMPACT_ROBOT_POWER_V19_HOST_SLOT").is_none(),
        "private V19 Host slot requires explicit generator-inclusive combined selection");
    let hd_network=hd_v16||hd_combined_v17;
    assert!(!hd_network||(fieldbook&&normal_world&&!hd_sandbox&&compact_extended_network
        &&(product_selected||std::env::var("FOREST_FIELDBOOK_EXTENDED").as_deref()==Ok("1"))),
        "HD network candidate requires explicit original verified matching compact Extended Fieldbook");
    let hd_remote_movement=match std::env::var_os("FOREST_FIELDBOOK_HD_REMOTE_MOVEMENT"){
        None=>false,Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
        _=>panic!("FOREST_FIELDBOOK_HD_REMOTE_MOVEMENT must be 0 or 1"),
    };
    assert!(!hd_remote_movement||hd_v16,
        "independent original remote movement requires the actual selected HD V16 network candidate");
    assert!(hd_v16||std::env::var_os("FOREST_BOOK_COMPACT_HD_V16_HOST_SLOT").is_none(),
        "private HD network Host slot requires explicit HD V16 selection");
    assert!(hd_combined_v17&&!hd_combined_generator||std::env::var_os("FOREST_BOOK_COMPACT_HD_COMBINED_V17_HOST_SLOT").is_none(),
        "private V17 Host slot requires explicit HD combined selection");
    assert!(u8::from(compact_solo)+u8::from(compact_network)+u8::from(compact_extended_network)<=1,
        "select one explicit compact authority candidate");
    assert!(!compact_extended_network||(fieldbook&&(!normal_world||hd_network)&&!hd_sandbox
        &&(product_selected||std::env::var("FOREST_FIELDBOOK_EXTENDED").as_deref()==Ok("1"))),
        "Compact Extended requires its explicit extended network-compatible fieldbook, not HD/Station/Sandbox");
    assert!(compact_extended_network||["FOREST_BOOK_COMPACT_EXTENDED_SOLO_SLOT","FOREST_BOOK_COMPACT_EXTENDED_HOST_SLOT"].iter().all(|key|std::env::var_os(key).is_none()),
        "Compact Extended private slots require explicit FOREST_FIELDBOOK_COMPACT_EXTENDED_NETWORK=1");
    assert!(!(compact_solo||compact_network)||(fieldbook&&!normal_world&&!hd_sandbox
        &&std::env::var_os("FOREST_FIELDBOOK_EXTENDED").is_none_or(|v|v=="0")),
        "compact candidate requires explicit nonextended fieldbook; no normal HD/Sandbox profile");
    assert!(compact_solo||compact_network||std::env::var_os("FOREST_BOOK_COMPACT_SOLO_SLOT").is_none(),
        "compact private Solo slot requires explicit compact candidate");
    assert!(compact_network||std::env::var_os("FOREST_BOOK_COMPACT_HOST_SLOT").is_none(),
        "compact private Host slot requires explicit FOREST_FIELDBOOK_COMPACT_NETWORK=1");
    // Exact 147 pinned files verified once before AssetServer can consume any
    // replacement tree at the historical canonical paths. A staged HD bank
    // without the new explicit selected collision/profile is rejected outright.
    let (owner_bank,product_parts)=if let Some(s)=product.take(){
        assert_eq!(s.frame,frame,"actual approved product spawn frame differs");
        (Some(s.tree_bank),Some((s.startup,s.plan,s.heading,s.tracks,s.fleet_bank,s.generator,s.launch)))
    }else{(VerifiedOwnerTreeBank::requested(Path::new(&root),fieldbook).expect("invalid explicit owner tree bank"),None)};
    assert_eq!(owner_bank.is_some(),normal_world,"normal Homebase and verified HD tree bank must be selected together");
    startup_stage("before_normal_homebase");
    let normal_plan=if let Some((_,plan,_,_,_,_,_))=&product_parts{Some(plan.clone())}else{normal_world.then(||native_product::place_world_station(std::sync::Arc::get_mut(&mut layout).expect("new selected normal layout must not yet be shared"),&terrain,start)
        .expect("no actual deterministic dry normal Homebase/yard on this frozen world"))};
    startup_stage("normal_homebase_ready");
    let session_role = std::env::var("FOREST_SESSION_ROLE").ok().map(|value| match value.as_str() {
        "solo" => SessionRole::Solo, "host" => SessionRole::Host, "guest" => SessionRole::Guest,
        _ => panic!("FOREST_SESSION_ROLE must be solo, host or guest"),
    });
    assert!(session_role.is_none() || (!complete && !vehicles && proof.is_none() && game_proof.is_none() && !fieldbook),
        "explicit development session cannot be combined with fieldbook, fleet or proof routes");
    assert!(!fieldbook || (!complete && !vehicles && proof.is_none() && game_proof.is_none()
        && std::env::var("FOREST_SANDBOX").as_deref()!=Ok("1")),
        "fieldbook is an explicit non-sandbox Forest development session; no fleet or proof combination");
    let visuals=NativeVisualRig::requested(frame,fieldbook).expect("invalid native visual profile");
    assert!(visuals.is_none() || (proof.is_none() && game_proof.is_none()),
        "development visual profile must not alter historical proof routes");
    let mut initial_support = WorldSupport::default();
    let mut initial_heading = normal_plan.as_ref().map_or_else(||tangent(home.direction,start),|p|tangent(p.base().frame.origin.normalize(),start));
    if let Some((_, heading)) = swim_shore { initial_heading = heading; }
    if complete {
        let base = preview_world_support::GlobalHomebase::place(&layout, &terrain, start)
            .expect("authored complete sandbox homebase placement");
        initial_heading = tangent(base.frame.origin.normalize(), start);
        initial_support.install_homebase(&terrain, &base)
            .expect("authored complete sandbox homebase support");
        app.insert_resource(CompleteHomebase(base)).init_resource::<CompletePreview>();
    }
    let mut fieldbook_preferences=native_product::FieldbookPreferences::Candidate;
    if fieldbook {
        let owner=if let Some((startup,plan,heading,tracks,fleet_bank,generator,launch))=product_parts{
            assert_eq!(heading,initial_heading,"actual approved product heading differs");
            let files=startup.preferences().expect("actual approved product preference paths");
            fieldbook_preferences=native_product::FieldbookPreferences::Product{files,fleet_bank};
            native_book::NativeBookController::configured_product(startup,start,heading,frame,plan,tracks,generator,launch)
                .expect("actual approved product role controller")
        }else{native_book::NativeBookController::configured(Path::new(&root),start,initial_heading,frame,normal_plan,compact_solo,compact_network,compact_extended_network,hd_sandbox,hd_network,hd_combined_v17,hd_combined_generator,local_split,hd_remote_movement,paged_ground,generation_v2)
            .expect("invalid explicit fieldbook development setup")};
        app.insert_resource(owner)
            .add_systems(Startup,setup_globe_gameplay)
            .add_systems(Update,mark_solid_meshes.before(native_session_input))
            .add_systems(Update,sync_snow.after(GlobalStreamingRenderSet));
    } else if let Some(role) = session_role {
        let session = NativeSessionPlay::open(role, Path::new(&root), &terrain, &layout,
            &initial_support, start, initial_heading,
            std::env::var("FOREST_SANDBOX").as_deref() == Ok("1"))
            .expect("explicit development session could not be opened; no existing save was changed");
        app.insert_resource(session)
            .add_systems(Startup, setup_globe_gameplay)
            .add_systems(Update, mark_solid_meshes.before(native_session_input))
            .add_systems(Update, (sync_snow, native_session_hud).chain().after(GlobalStreamingRenderSet));
    } else if proof.is_none() {
        let runtime = GlobalGameplayRuntime::new(
            &terrain,
            &initial_support,
            start,
            initial_heading,
            -0.07,
            movement_settings(),
            SNOW_M,
        )
        .expect("actual dry globe spawn");
        let sandbox = complete || std::env::var("FOREST_SANDBOX").as_deref() == Ok("1")
            || vehicles && std::env::args().any(|a| a == "--probefahrt");
        let asset_root = PathBuf::from(&root);
        let economy = ForestEconomy::load(&asset_root, sandbox).expect("forest balancing");
        let resolution = if vehicles {
            let profiles = fleet_profiles::FleetProfiles::load(&asset_root).expect("Waldflotte");
            let resolution = profiles.face_resolution;
            let mut fleet = fleet::Fleet::new(
                profiles, start, tangent(endpoint, start), sandbox,
            );
            if complete { fleet.showcase_on_foot(); }
            app.insert_resource(fleet);
            resolution
        } else {
            FINE_FACE_RESOLUTION
        };
        let mut play = GlobePlay {
            runtime,
            frost: FrostSurface::new(RADIUS, resolution).expect("canonical globe frost"),
            economy,
            object_marks: GlobalObjectMarks::default(),
            last_vehicle_witness: None,
            queued_foot: None,
            object_scene_frame: None,
            visual_change_sequence: 0,
            exposed_ground_frames: 0,
            coverage: None,
            pending: SnowDirtyQueue::default(),
            snow_ready: false,
            revision: 0,
            total_receipts: 0,
            zero_receipts: 0,
            grounded_distance: 0.,
            valid_contact: false,
            foot_tool: None,
            foot_use: ToolUse::default(),
            foot_controls: false,
            foot_held: false,
            foot_receipt: None,
            shop: false,
            shop_cursor: 0,
            status: String::new(),
            fatal_visual: false,
            root: asset_root,
        };
        if vehicles {
            play.coverage = Some(BTreeSet::new());
            app.world_mut()
                .resource_mut::<fleet::Fleet>()
                .restore(&mut play)
                .expect("Fahrstand konnte nicht geladen werden – Original bleibt unverändert");
        }
        app.insert_resource(play);
        if let Some(out) = game_proof {
            std::fs::create_dir_all(&out).expect("globe gameplay proof folder");
            app.insert_resource(GameplayProof {
                out,
                phase: 0,
                start: None,
                at_phase: 0.,
                first_area: 0.,
                zero_at_first: 0,
                exposed_at_first: 0,
                first_direction: start,
                first_ground: first,
                route_previous: home.direction,
                route_target: endpoint,
            });
        }
        app.add_systems(Startup, setup_globe_gameplay)
            .add_systems(Update, mark_solid_meshes.before(pilot_control))
            .add_systems(
                Update,
                (
                    sync_snow,
                    globe_audio,
                    globe_hud,
                    globe_gameplay_proof.run_if(resource_exists::<GameplayProof>),
                )
                    .chain()
                    .after(GlobalStreamingRenderSet),
            );
    }
    let visual_seed=terrain.seed();
    let weather_assets=if product_selected{native_visuals::product_weather_assets(Path::new(&root)).expect("actual approved product weather assets")}else if fieldbook {native_visuals::weather_requested(Path::new(&root)).expect("invalid explicit weather asset profile")}else{false};
    app.insert_resource(WorldView {
        terrain,
        layout,
        support: initial_support,
        center: None,
        entities: Vec::new(),
        villages: Vec::new(),
        woody: Vec::new(),
    })
    .insert_resource(Pilot {
        dir: start,
        heading: initial_heading,
        pitch: -0.07,
        captured: false,
        frame,
        distance: 0.,
    })
    .insert_resource(GlobalProof {
        out: proof,
        home: home.direction,
        route_end: endpoint,
        phase: 0,
        time0: 0.,
        started: false,
    })
    .insert_resource(visuals.as_ref().map_or_else(||ClearColor(Color::srgb(0.65,0.79,0.87)),|(p,_)|p.rig.clear_color()))
    .insert_resource(visuals.as_ref().map_or_else(||GlobalAmbientLight {
        color: Color::srgb(0.9, 0.95, 1.), brightness:650., ..default()
    }, |(p,_)|p.rig.ambient()))
    .add_plugins(
        DefaultPlugins
            .set(AssetPlugin {
                file_path: root.clone(),
                watch_for_changes_override:normal_world.then_some(false),
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: if product_selected{"Eisplanet".into()}else if session_role.is_some() || fieldbook {
                        "Eisplanet - Waldplanet / E249 Entwicklungs-Session".into()
                    } else if complete {
                        "Eisplanet – Waldplanet / Gesamtprobe".into()
                    } else if vehicles {
                        "Eisplanet   ·   Waldflotte".into()
                    } else {
                        "Eisplanet – Waldplanet / Kugel-Streamingprobe (E244)".into()
                    },
                    resolution: (1280, 800).into(),
                    present_mode: PresentMode::AutoVsync,
                    ..default()
                }),
                ..default()
            }),
    )
    .add_audio_source::<pcm::PcmClip>()
    .add_plugins(GlobalStreamingRenderPlugin)
    .add_plugins((
        global_materials::GlobeMaterials,
        preview_mips::CozyTextureMipsPlugin,
    ))
    .add_plugins(global_material_review::MaterialReview)
    .add_systems(Startup, setup);
    if paired_snow && architecture_switch("FOREST_SNOW_HEIGHTFIELD_PILOT") {
        forest_snow_heightfield_pilot::install(&mut app);
    }
    if let Some(bank)=owner_bank {native_owner_trees::install_candidate(&mut app,bank).expect("verified HD tree contact presenter");}
    if hd_combined_v17{
        // Stage only the exact authenticated Guest dynamic originals before
        // propagation; the existing closed-frame coordinator still owns
        // every actual native proof, ACK/Grant and authority release.
        app.add_systems(PostUpdate,native_hd_combined_activation::stage_guest_dynamic
            .before(bevy::transform::TransformSystems::Propagate));
        app.add_systems(PostUpdate,native_hd_combined_activation::maintain.after(native_object_scene)
            .after(native_owner_trees::NativeOwnerTreeReadReady).after(native_fleet::NativeFleetWoodReady)
            .before(native_book::NativeBookVisibilityReady));
    }
    if hd_remote_movement{
        // After actual local/root publication, prepare only the current
        // authenticated Host peer. No second renderer, stream or simulation.
        app.add_systems(PostUpdate,native_hd_network_activation::prepare_remote_motion
            .after(native_owner_trees::NativeOwnerTreeReadReady).after(native_book::NativeBookVisibilityReady)
            .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
    }
    if let Some((profile,water))=visuals {
        app.insert_resource(profile).insert_resource(water).add_plugins(GlobalWaterPlugin)
            .add_systems(Startup,reset_native_wetness);
        if fieldbook {
            // The one actual weather read runs after current snow/decor sync
            // and before this existing key/fog owner; no second directional light.
            app.add_systems(Update,apply_native_visual_rig.after(sync_snow));
        } else if session_role.is_some() {
            app.add_systems(Update,apply_native_visual_rig.after(native_session_dispatch).before(GlobalStreamingRenderSet));
        } else {
            app.add_systems(Update,apply_native_visual_rig.after(native_foot_dispatch).before(GlobalStreamingRenderSet));
        }
    }
    if native_decor {
        // Real gameplay, including fleet beta and explicit gameplay proof:
        // the existing single stream still runs once after accepted movement.
        app.add_systems(PostStartup, install_native_decor);
        if session_role.is_some() || fieldbook {
            app.add_systems(Update, (native_fresh_homebase_view,native_session_input, native_session_dispatch)
                .chain().run_if(resource_exists::<NativeSessionPlay>).before(GlobalStreamingRenderSet));
        } else {
            app.add_systems(Update, (pilot_control, native_foot_dispatch)
                .chain().before(GlobalStreamingRenderSet));
        }
        app.add_systems(
                PostUpdate,
                native_object_scene
                    .after(bevy::transform::TransformSystems::Propagate)
                    .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
                    // Activates the guest camera: its shadow cascades must be
                    // built in the same frame or the renderer panics.
                    .before(bevy::light::SimulationLightSystems::UpdateDirectionalLightCascades)
                    .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
            )
            .add_systems(
                Update,
                native_decor_tick
                    .after(GlobalStreamingRenderSet)
                    .before(sync_snow),
            );
    } else {
        // Explicit historical E244/material-review proof only, never parallel
        // with the stable gameplay decor bridge.
        app.add_systems(
            Update,
            (
                pilot_control,
                refresh_decor,
                rebase_decor,
                open_doors,
                proof_tick.run_if(not(resource_exists::<global_material_review::Route>)),
            )
                .chain()
                .before(GlobalStreamingRenderSet),
        );
    }
    if fieldbook {
        install_native_preferences(&mut app,&fieldbook_preferences).expect("actual native local settings registration");
        native_product::install_fieldbook_session(&mut app,PathBuf::from(&root),start,initial_heading,visual_seed,weather_assets,
            fieldbook_preferences).expect("actual native fieldbook presentation/authority registration");
        // Same existing fieldbook/industry installation, only its explicit
        // selected original generator capability adds the pinned source.
        let generator=app.world().resource::<native_book::NativeBookController>().generator_terms();
        if let Some(expected)=generator{native_industry_scene::install_generator_source(&mut app,Path::new(&root),expected)
            .expect("actual selected generator source registration");}
        if local_split{
            native_split_camera::install(&mut app);
            app.add_systems(Update,native_split::observe_pair.after(finish_native_extended_frame).before(GlobalStreamingRenderSet))
                .add_systems(PostUpdate,native_split::sync_camera.after(native_object_scene).after(native_hd_combined_activation::maintain).after(native_book::NativeBookVisibilityReady).after(native_owner_trees::NativeOwnerTreeReadReady)
                    .before(bevy::camera::CameraUpdateSystems)
                    .before(bevy::light::SimulationLightSystems::UpdateDirectionalLightCascades)
                    .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
        }
    } else if session_role.is_some() {
        // Bare explicit development session: same audio/story, no book or
        // selected Fleet/industry/Jetpack presentation consumers.
        native_audio::install(&mut app,PathBuf::from(&root),false);
        native_story::install(&mut app);
    }
    if vehicles {
        fleet::Fleet::install(&mut app);
    }
    if native_decor {
        // After every accepted own and partner pose of this frame.
        app.init_resource::<native_swim::SwimScene>().add_systems(Update,native_swim::present
            .after(native_session_dispatch).after(native_foot_dispatch).after(complete_avatar)
            .before(GlobalStreamingRenderSet))
            .add_systems(Update,native_swim::present_partner
                .after(native_swim::present).after(native_visuals::remote_player::present));
    }
    if let Some(out) = swim_proof {
        assert!(native_decor && !complete && !vehicles && !fieldbook, "swim proof runs alone or with one session role");
        native_swim_proof::install(&mut app, out, start, swim_lake);
    }
    if complete {
        // Fleet installs Lunex already. The actual field HUD uses that same UI
        // tree plugin; no second UI engine or independent gameplay values.
        app.add_plugins((homebase_life::HomebaseLifePlugin, cozy_hud::FieldHudPlugin))
            .init_resource::<global_player_avatar::GlobalPlayerAvatar>()
            .add_systems(Startup, setup_complete_homebase)
            .add_systems(Update, complete_hud.after(globe_hud))
            .add_systems(Update, (rebase_complete_homebase, complete_avatar).chain()
                .after(native_foot_dispatch).before(GlobalStreamingRenderSet));
    }
    if let Some(play) = app.world().get_resource::<GlobePlay>() {
        let asset_root = play.root.clone();
        app.add_plugins(global_tool_presentation::ToolPresentation(asset_root))
            .add_systems(PostStartup, close_global_tool_view)
            .add_systems(
                Update,
                globe_tool_view
                    .after(native_foot_dispatch)
                    .before(ToolPresent),
            );
    }
    if fieldbook {
        native_scanner::install(&mut app, Path::new(&root), !product_selected && !cfg!(feature="shipping"))
            .expect("Waldplanet: Restscanner konnte nicht geladen werden");
    }
    forest_road_walk_proof::install(&mut app,Path::new(&root),product_selected).expect("isolated native road walk proof");
    forest_perf_probe::install(&mut app);
    startup_stage("native_app_run");
    app.run()
}
fn setup_complete_homebase(
    mut commands: Commands,
    assets: Res<AssetServer>,
    pilot: Res<Pilot>,
    home: Res<CompleteHomebase>,
) {
    let f = home.0.frame;
    let pose = BodyPose { origin:f.origin, x:f.right, y:f.up, z:f.back, scale:Vec3::ONE };
    commands.spawn((Name::new("Tatsächliche Homebase"), CompleteHomebaseRoot,
        SolidSceneRoot, pose.transform(pilot.frame), pose,
        scene(&assets, preview_world_support::HOMEBASE_MODEL_PATH.to_string())));
}
fn rebase_complete_homebase(pilot: Res<Pilot>, mut root: Query<(&BodyPose, &mut Transform), With<CompleteHomebaseRoot>>) {
    for (pose, mut transform) in &mut root {
        *transform = pose.transform(pilot.frame);
    }
}
fn complete_avatar(world: &mut World) {
    let (third, fleet) = {let p=world.resource::<CompletePreview>();(p.third_person,p.fleet_owns_input)};
    let (foot, heading, frame, up) = {
        let p=world.resource::<GlobePlay>(); let pilot=world.resource::<Pilot>();
        let m=p.runtime.movement(); (m.foot_body(), m.heading(), pilot.frame, m.direction())
    };
    world.resource_scope(|world, mut avatar: Mut<global_player_avatar::GlobalPlayerAvatar>| {
        if let Err(e)=avatar.sync(world,frame,foot,heading,third,fleet) {eprintln!("E247_COMPLETE_AVATAR {e}");}
    });
    if third && !fleet {
        let target=foot+up*1.35;
        let eye=target-heading*3.0+up*0.9;
        let tr=Transform::from_translation(frame.body_to_local(eye).as_vec3())
            .looking_at(frame.body_to_local(target).as_vec3(),frame.vector_to_local(up).as_vec3());
        let mut cameras=world.query_filtered::<&mut Transform, With<GlobalCamera>>();
        if let Ok(mut camera)=cameras.single_mut(world){*camera=tr;}
    }
}
/// The native terrain/decor owner shares the actual frozen layout graph.
/// Do not infer the graph from radius or from the current mutable size menu.
fn native_stream_settings(layout:&ForestLayout,terrain:&ForestTerrain)->Result<streaming::StreamingSettings,&'static str>{
    if !layout.matches_terrain(terrain){return Err("native stream layout/terrain profile mismatch");}
    let settings=streaming::StreamingSettings{
        graph_face_side:layout.settings().graph_face_side,
        ..streaming::StreamingSettings::default()
    };
    settings.validate(terrain.radius_m())?;
    Ok(settings)
}

#[test]
fn native_selected_stream_and_decor_share_actual_frozen_layout_graph(){
    use bevy::asset::{AssetApp,AssetPlugin};
    let profiles=PlanetSizeProfiles::from_toml(include_str!("../assets/balancing.toml")).unwrap();
    for profile in profiles.iter(){
        let profile=profile.with_curated_layout();
        let terrain=Arc::new(profile.terrain(42).unwrap());
        let layout=ForestLayout::new(&terrain,profile.layout_settings()).unwrap();
        let actual=native_stream_settings(&layout,&terrain).unwrap();
        assert_eq!(actual,streaming::StreamingSettings{graph_face_side:profile.layout_settings().graph_face_side,..default()});
        let home=layout.villages().iter().find(|v|v.is_homebase).unwrap().direction;
        let frame=LocalFrame::from_radial(terrain.ground_position(home).unwrap(),home).unwrap();
        let make_stream=|settings|GlobalStreamRender::new(1,Arc::clone(&terrain),settings,frame,
            GlobalStreamMaterials{earth:Handle::default(),water:Handle::default()},GlobalStreamBudget::default()).unwrap();
        let mut app=App::new();
        app.add_plugins((MinimalPlugins,AssetPlugin::default())).init_asset::<Mesh>();
        let world=app.world_mut();
        let mats=DecorMaterials{cube:Handle::default(),step:Handle::default()};
        // Reproduce the actual former mismatch on both non-medium profiles.
        if actual!=streaming::StreamingSettings::default(){
            world.insert_resource(make_stream(streaming::StreamingSettings::default()));
            assert_eq!(GlobalDecorBridge::install(world,&layout,&terrain,DecorSettings::globe_preview(),mats.clone()).err().as_deref(),
                Some("decor bridge existing stream/terrain/layout profile mismatch"));
            assert!(!world.contains_resource::<GlobalDecorBridge>());
        }
        let mut stream=make_stream(actual);
        stream.set_observers(&[home]).unwrap();
        assert_eq!(stream.state().grid().side(),profile.layout_settings().graph_face_side);
        assert_eq!(stream.state().grid().cell_for(home).unwrap().0,layout.cell_for(home).unwrap().0);
        world.insert_resource(stream);
        GlobalDecorBridge::install(world,&layout,&terrain,DecorSettings::globe_preview(),mats).unwrap();
        assert!(world.contains_resource::<GlobalDecorBridge>());
        println!("actual selected {:?}: stream graph side {}, decor bridge installed",profile.size(),actual.graph_face_side);
    }
}

fn setup(
    mut commands: Commands,
    world: Res<WorldView>,
    pilot: Res<Pilot>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
    complete: Option<Res<CompletePreview>>,
    session: Option<Res<NativeSessionPlay>>,
    visual: Option<Res<NativeVisualRig>>,
    book: Option<Res<native_book::NativeBookController>>,
    paired_snow:Option<Res<PairedSnowEnabled>>,
) {
    // The streamer accepts a standard handle. GlobeMaterials installs the
    // shared extended material before extraction of every new earth mesh.
    let earth = Handle::default();
    let water = materials.add(StandardMaterial {
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.30,
        reflectance: 0.26,
        ..default()
    });
    let step = materials.add(global_masonry::stone(&assets));
    let mut stream = GlobalStreamRender::new(
        1,
        Arc::clone(&world.terrain),
        native_stream_settings(&world.layout,&world.terrain).expect("selected native stream profile"),
        pilot.frame,
        GlobalStreamMaterials { earth, water },
        GlobalStreamBudget::default(),
    )
    .expect("stream setup");
    if paired_snow.is_some(){stream.enable_snow_pairing();}
    if architecture_candidate_enabled(){stream.use_cooked_geometry(worldpack::release::cached_geometry);}
    stream.set_observers(&[pilot.dir]).unwrap();
    commands.insert_resource(stream);
    commands.insert_resource(ViewMaterials { step });
    let camera=commands.spawn((
        Camera3d::default(),
        Camera { is_active: session.as_ref().is_none_or(|s| s.bridge.role()!=SessionRole::Guest), ..default() },
        GlobalCamera,
        Transform::from_xyz(0., 1.68, 0.).looking_to(
            pilot.frame.vector_to_local(pilot.heading).as_vec3(),
            Vec3::Y,
        ),
    )).id();
    if book.is_some() {
        commands.entity(camera).insert((cozy_menu::FieldbookCamera,IsDefaultUiCamera,
            bevy::camera::visibility::RenderLayers::none()));
    }
    if let Some(visual)=visual {
        global_lighting::configure_camera(&mut commands,camera,visual.options,&visual.rig)
            .expect("explicit native camera visual profile");
        commands.spawn((visual.rig.sun_bundle(pilot.frame,visual.options)
            .expect("explicit native sun rig"),NativeVisualSun));
    } else {
        commands.spawn((
            DirectionalLight { illuminance:12500.,shadow_maps_enabled:true,..default() },
            Transform::from_rotation(Quat::from_euler(EulerRot::XYZ,-0.75,-0.55,0.)),
        ));
    }
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(14.),
                left: px(14.),
                padding: UiRect::all(px(14.)),
                border_radius: BorderRadius::all(px(12.)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.99, 0.93, 0.76)),
            GlobalHudPanel,
            if complete.is_some() || book.is_some() { Visibility::Hidden } else { Visibility::Inherited },
        ))
        .with_children(|p| {
            p.spawn((
                GlobalHud,
                Text::new("WALDPLANET – Kugelprobe\nLädt tatsächliches Weltlayout …"),
                TextFont::from_font_size(20.).with_font(assets.load("fonts/FiraSans-Bold.ttf")),
                TextColor(Color::srgb(0.12, 0.28, 0.27)),
            ));
        });
}
/// Native sole stable decor owner, installed against setup's already-created
/// terrain renderer. Old explicit review routes retain their historical path.
fn install_native_decor(world: &mut World) {
    let step = world.resource::<ViewMaterials>().step.clone();
    world.resource_scope(|world, view: Mut<WorldView>| {
        GlobalDecorBridge::install(
            world,
            &view.layout,
            &view.terrain,
            DecorSettings::globe_preview(),
            DecorMaterials {
                cube: Handle::default(),
                step,
            },
        )
        .expect("install stable decor on existing native terrain");
    });
    world.init_resource::<NativeDecorRoad>();
}

/// Prepare actual loaded (possibly hidden pending) GLB mesh descendants and
/// authored steps before visibility activation. Never tag unrelated vehicle,
/// terrain, road or effects meshes, and preserve specific later frost tags.
#[derive(Component)]
struct NativeDecorPrepared;
fn prepare_native_decor(world: &mut World, terrain: &ForestTerrain) {
    game_cpu_span!("game_decor_prepare_scan");
    let scenes: Vec<Entity> = world
        .query_filtered::<Entity, (With<DecorScene>, Without<NativeDecorPrepared>)>()
        .iter(world)
        .collect();
    for scene in scenes {
        if !world
            .get::<bevy::world_serialization::WorldAssetRoot>(scene)
            .is_some_and(|h| {
                world
                    .resource::<AssetServer>()
                    .is_loaded_with_dependencies(h.0.id())
            })
            || !world
                .get::<bevy::world_serialization::WorldInstance>(scene)
                .is_some_and(|i| {
                    world
                        .resource::<bevy::world_serialization::WorldInstanceSpawner>()
                        .instance_is_ready(**i)
                })
        {
            continue;
        }
        if world.contains_resource::<native_visuals::NativeVisualSession>()
            && global_frost_scene::cosmetics::prepare_authored_smoke(world,scene).is_err() {
            continue; // authored base cabin missing its exact pure-cosmetic witness
        }
        let mut stack = vec![scene];
        let mut count = 0usize;
        while let Some(e) = stack.pop() {
            count += 1;
            if count > 8192 {
                break;
            }
            if world.get::<Mesh3d>(e).is_some() && world.get::<SceneContactTag>(e).is_none() {
                world.entity_mut(e).insert(SceneContactTag::SolidBlocker);
            }
            if let Some(children) = world.get::<Children>(e) {
                stack.extend(children.iter());
            }
        }
        if count <= 8192
            && world
                .get::<DecorScene>(scene)
                .is_some_and(|desc| native_decor_gate(world, scene, desc))
        {
            // Optional original leaf pigments are prepared exactly once on
            // this already validated hidden pending import before activation.
            // No per-frame or second material/scene-registration system.
            native_leaf_palette::prepare_pending(world,scene,terrain);
            world.entity_mut(scene).insert(NativeDecorPrepared);
        }
    }
    let steps: Vec<Entity> = world
        .query_filtered::<Entity, (With<DecorApproachStep>, Without<SceneContactTag>)>()
        .iter(world)
        .collect();
    for e in steps {
        world.entity_mut(e).insert(SceneContactTag::SolidBlocker);
    }
}

/// Loaded state alone is not visibility permission: require real nonempty
/// mesh and ordinary glTF material/image assets plus actual contact tags.
fn native_decor_gate(world: &World, scene: Entity, _: &DecorScene) -> bool {
    if world.contains_resource::<native_visuals::NativeVisualSession>()
        && !global_frost_scene::cosmetics::smoke_scene_ready(world,scene) {return false;}
    let Some(meshes) = world.get_resource::<Assets<Mesh>>() else {
        return false;
    };
    let Some(materials) = world.get_resource::<Assets<StandardMaterial>>() else {
        return false;
    };
    let Some(images) = world.get_resource::<Assets<Image>>() else {
        return false;
    };
    let mut stack = vec![scene];
    let mut nodes = 0usize;
    let mut count = 0usize;
    while let Some(e) = stack.pop() {
        nodes += 1;
        if nodes > 8192 {
            return false;
        }
        if let Some(h) = world.get::<Mesh3d>(e) {
            count += 1;
            if !meshes.get(&h.0).is_some_and(|m| {
                m.count_vertices() > 0 && m.attribute(Mesh::ATTRIBUTE_POSITION).is_some()
            }) || world.get::<SceneContactTag>(e).is_none()
                || !world
                    .get::<MeshMaterial3d<StandardMaterial>>(e)
                    .is_some_and(|m| {
                        materials.get(&m.0).is_some_and(|m| {
                            let mut ok = true;
                            bevy::asset::VisitAssetDependencies::visit_dependencies(m, &mut |id| {
                                ok &= id
                                    .try_typed::<Image>()
                                    .ok()
                                    .is_some_and(|id| images.get(id).is_some());
                            });
                            ok
                        })
                    })
            {
                return false;
            }
        }
        if let Some(children) = world.get::<Children>(e) {
            stack.extend(children.iter());
        }
    }
    count > 0
}

/// Fleet and foot control retain their established WorldView API. This is a
/// compatibility read cache, NOT another selection: reproduce only the
/// runtime's successfully published IDs using the exact same resolver, and
/// fail closed if any resulting geometric support datum differs.
fn mirror_native_support(view: &mut WorldView, bridge: &GlobalDecorBridge) -> Result<(), String> {
    let ids: Vec<_> = bridge.decor().villages().collect();
    if ids != view.villages {
        let mut next = WorldSupport::default();
        for id in &ids {
            let village =
                preview_world_placements::place_village(&view.layout, &view.terrain, *id)?;
            next.load_for_layout(&view.terrain, &view.layout, &village)?;
        }
        if !next
            .buildings()
            .zip(bridge.support().buildings())
            .all(|(a, b)| {
                a.id == b.id
                    && a.model == b.model
                    && a.frame == b.frame
                    && a.route == b.route
                    && a.approach == b.approach
            })
            || next.buildings().count() != bridge.support().buildings().count()
        {
            return Err("published village support differs from fleet compatibility cache".into());
        }
        if let Some(owner)=view.support.native_doors().map(|s|s.world()){
            next.transfer_native_doors_from(&mut view.support,owner)?;
        }
        view.support = next;
        view.villages = ids;
    }
    // Same exact published immutable selected rock records, even if the
    // resident village set stayed unchanged through an arch LOD transition.
    view.support.mirror_arid_rock_support(bridge.support());
    view.woody = bridge.decor().woody_directions().collect();
    Ok(())
}

fn rebase_native_road(world: &mut World, pilot_frame: LocalFrame) {
    world.resource_scope(|world, mut caller: Mut<NativeDecorRoad>| {
        // Rebase the single previously installed road even when no revision
        // changed. Its immutable mesh is in its original chart frame.
        if caller.last_frame != Some(pilot_frame) {
            for (entity,_,frame) in caller.joined.iter().chain(caller.peer_joined.iter()) {
                let pose=BodyPose::from_frame(*frame);
                world.entity_mut(*entity).insert(pose.transform(pilot_frame));
            }
            caller.last_frame = Some(pilot_frame);
        }
    });
}
fn drop_native_road(world:&mut World,road:Option<(Entity,Handle<Mesh>,LocalFrame)>){
    if let Some((entity,mesh,_))=road{
        world.despawn(entity);world.resource_mut::<Assets<Mesh>>().remove(mesh.id());
    }
}
fn install_split_road_patch(
    world:&mut World,view:&WorldView,pilot_frame:LocalFrame,
    primary_key:DecorPresentationKey,peer_key:DecorPresentationKey,
)->Result<(),String>{
    // Fast stable-frame path: no reprojection, CPU mesh rebuild or extra
    // image upload just because either camera reorients or the origin rebases.
    if world.get_resource::<NativeDecorRoad>().is_some_and(|r|r.applied==Some(primary_key)&&r.peer_applied==Some(peer_key)){
        if split_observers::refresh_chart_pair(world,pilot_frame).is_ok(){return Ok(());}
    }
    let bundle=world.resource::<GlobalDecorBridge>().decor()
        .project_presentation_bundle(&view.layout,&view.terrain)?
        .ok_or("actual split decor charts absent")?;
    let peer=bundle.peer.as_ref().ok_or("actual split peer chart absent")?;
    if bundle.primary.key!=primary_key||peer.key!=peer_key{return Err("actual split decor revisions changed".into());}
    // Preflight both joined road meshes before changing old visible geometry,
    // pigment or acknowledging either view.
    let patches=[&bundle.primary,peer];
    let sources=[primary_key,peer_key].map(|k|forest_road_async::RoadSource::new(k,&view.terrain,&view.layout));
    let caller=world.resource::<NativeDecorRoad>();
    let installed=[caller.joined.as_ref(),caller.peer_joined.as_ref()];
    let keep:[bool;2]=std::array::from_fn(|i|forest_snow_schedule::budgeted_enabled()
        &&caller.split_sources.as_ref().is_some_and(|prev|prev[i]==sources[i])
        &&split_observers::retained_chart_road_current(world,i,patches[i].key,patches[i].frame,
            installed[i].map(|(e,h,_)|(*e,h.id())),!patches[i].layout.roads.is_empty(),pilot_frame));
    let mut meshes:[Option<Mesh>;2]=std::array::from_fn(|i|if keep[i]{None}else{
        let p=patches[i];preview_global_roads::road_mesh(&view.terrain,&view.layout,&p.layout,p.frame)
    });
    for i in 0..2{
        if !keep[i]&&meshes[i].is_none()&&!patches[i].layout.roads.is_empty(){return Err("actual split joined roads missing".into());}
    }
    let mut state=bevy::ecs::system::SystemState::<global_materials::Painter>::new(world);
    let materials={
        let mut painter=state.get_mut(world).map_err(|e|format!("split shared pigment unavailable: {e:?}"))?;
        painter.habitat(&bundle.primary.layout,&view.terrain);
        painter.partner_habitat(Some(&peer.layout))?;
        [meshes[0].as_mut().map(|m|painter.road(m,bundle.primary.frame)),
         meshes[1].as_mut().map(|m|painter.road(m,peer.frame))]
    };
    state.apply(world);
    global_materials::acknowledge_split_habitat(world,&bundle.primary,peer)?;
    let mut next=meshes.into_iter().zip(materials).zip([
        (&bundle.primary,split_observers::PRIMARY_ROAD_LAYER),
        (peer,split_observers::PARTNER_ROAD_LAYER),
    ]).map(|((mesh,material),(patch,layer))|mesh.zip(material).map(|(mesh,material)|{
        let h=world.resource_mut::<Assets<Mesh>>().add(mesh);
        let pose=BodyPose::from_frame(patch.frame);
        let transform=pose.transform(pilot_frame);
        let entity=world.spawn((
            Name::new("Actual per-view spherical fieldway corridors"),
            SceneContactTag::Ignore,bevy::light::NotShadowCaster,
            Mesh3d(h.clone()),material,pose,transform,
            bevy::camera::visibility::RenderLayers::layer(layer),Visibility::Inherited,
        )).id();
        (entity,h,patch.frame)
    }));
    let [a,b]=[next.next().flatten(),next.next().flatten()];
    drop(next);
    let witnesses=world.resource_scope(|world,mut caller:Mut<NativeDecorRoad>|{
        if !keep[0]{drop_native_road(world,caller.joined.take());caller.joined=a;}
        if !keep[1]{drop_native_road(world,caller.peer_joined.take());caller.peer_joined=b;}
        caller.split_sources=Some(sources);
        caller.source_cells=bundle.primary.layout.source_cells.len()+peer.layout.source_cells.len();
        caller.applied=Some(primary_key);caller.applied_source=None;caller.peer_applied=Some(peer_key);caller.last_frame=Some(pilot_frame);
        [caller.joined.as_ref().map(|(e,h,_)|(*e,h.id())),caller.peer_joined.as_ref().map(|(e,h,_)|(*e,h.id()))]
    });
    if !world.resource_mut::<GlobalDecorBridge>().acknowledge_presentation(primary_key,pilot_frame){
        split_observers::revoke_chart_pair(world);return Err("stale split primary road/habitat acknowledgement".into());
    }
    split_observers::acknowledge_chart_pair(world,&bundle,witnesses,pilot_frame)
}
fn install_native_road_patch(
    world: &mut World,
    view: &WorldView,
    pilot_frame: LocalFrame,
) -> Result<(), String> {
    game_cpu_span!("game_road_patch");
    let keys={let d=world.resource::<GlobalDecorBridge>().decor();(d.presentation_key(),d.peer_presentation_key())};
    if let (Some(a),Some(b))=keys{
        world.resource_mut::<NativeDecorRoad>().async_mesh.invalidate();
        return install_split_road_patch(world,view,pilot_frame,a,b);
    }
    if world.resource::<NativeDecorRoad>().peer_applied.is_some(){
        // Return to the ordinary one-chart renderer when peer leaves or its
        // actual second source is revoked. Do not retain a private road layer.
        split_observers::revoke_chart_pair(world);
        global_materials::revoke_split_habitat(world);
        world.resource_scope(|world,mut caller:Mut<NativeDecorRoad>|{
            drop_native_road(world,caller.peer_joined.take());
            if let Some((entity,_,_))=&caller.joined{
                world.entity_mut(*entity).remove::<bevy::camera::visibility::RenderLayers>();
            }
            caller.peer_applied=None;caller.applied=None;caller.applied_source=None;caller.split_sources=None;
        });
        let mut state=bevy::ecs::system::SystemState::<global_materials::Painter>::new(world);
        state.get_mut(world).map_err(|e|format!("shared pigment unavailable: {e:?}"))?.partner_habitat(None)?;
        state.apply(world);
    }
    let current_key={
        let bridge=world.resource::<GlobalDecorBridge>();
        if keys.1.is_some()||bridge.status().error.is_some()
            ||!bridge.status().view.is_some_and(|v|v.frame==pilot_frame){None}else{keys.0}
    };
    let Some(key)=current_key else{
        world.resource_mut::<NativeDecorRoad>().async_mesh.invalidate();return Ok(());
    };
    // A selected local split route may not have published its peer chart yet.
    // Do not admit or complete a single-chart worker in that transition.
    let split_selected=world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.local_split_selected());
    let source=forest_road_async::RoadSource::new(key,&view.terrain,&view.layout);
    let (applied,finished,busy)=world.resource_scope(|world,mut caller:Mut<NativeDecorRoad>|{
        if caller.applied_source.as_ref().is_some_and(|old|!old.same_world(&source)){
            // Old geometry from a foreign source is not a valid retained patch.
            drop_native_road(world,caller.joined.take());
            caller.applied=None;caller.applied_source=None;caller.source_cells=0;
        }
        if split_selected {
            caller.async_mesh.invalidate();
            return (caller.applied,None,false);
        }
        caller.async_mesh.select(Some(source.clone()));
        let finished=caller.async_mesh.poll();
        (caller.applied,finished,caller.async_mesh.busy())
    });
    // Existing bridge acknowledgment is the only permission for gameplay.
    // On a changed exact key the old road/habitat stays visible and the old
    // acknowledgement is not advanced while the worker is in flight.
    if applied==Some(key)&&world.resource::<GlobalDecorBridge>().applied_presentation()==Some(key){return Ok(());}
    let road_changed=applied.is_none_or(|old|old.road_revision!=key.road_revision);
    let habitat_changed=applied.is_none_or(|old|old.habitat_revision!=key.habitat_revision);
    let (patch,mut new_road)=if let Some(result)=finished {
        // poll already checked exact epoch/source/key including A->B->A,
        // separately recheck the published key before touching any material.
        if !road_changed||result.patch.key!=key{return Err("stale joined-road candidate".into());}
        (result.patch,result.mesh?)
    }else{
        // Do not repeatedly project or allocate while a physical task runs,
        // even if its old logical source has been retired.
        if busy{return Ok(());}
        let patch={
            game_cpu_span!("game_road_projection");
            if applied.is_none(){
                world.resource::<GlobalDecorBridge>().project_current_single(&view.layout,&view.terrain)?
            }else{
                world.resource::<GlobalDecorBridge>().pending_presentation(&view.layout,&view.terrain)?
            }
        };
        let Some(patch)=patch else{return Ok(());};
        if patch.key!=key{return Err("projected road key changed".into());}
        // A live curated HD Solo would otherwise invalidate the exact current
        // road acknowledgement and pause its body/scene until the worker
        // returns. Keep that existing authority gate: perform the exact same
        // transaction synchronously here. Startup/loading and other roles
        // retain their original async default. Explicit diagnostic 0/1 wins.
        // Any physical task admitted earlier was already polled/drained above.
        let live_v2_solo=world.get_resource::<NativeSessionPlay>().is_some_and(|play|
            play.bridge.role()==SessionRole::Solo && play.normal_tree_tag.is_some()
            && play.bridge.station_solo_world().is_some() && play.bridge.paged_ground_selected()
            && !play.bridge.local_split_selected() && play.bridge.hd_sandbox_world().is_none()
            && !play.bridge.station_solo_pending() && !play.bridge.hd_network_quarantined()
            && play.bridge.profile().selected_size().is_some_and(|p|p.version()==2)
            && view.layout.selected_planet_recipe().is_some_and(|p|p.version()==2))
            && world.get_resource::<cozy_menu::FieldState>().is_some_and(|s|s.is_hidden())
            && !native_loading::input_blocked(world);
        if road_changed&&!split_selected&&forest_road_async::RoadAsync::enabled(live_v2_solo){
            world.resource_mut::<NativeDecorRoad>().async_mesh.submit(patch)?;
            return Ok(());
        }
        let mesh=if road_changed {
            game_cpu_span!("game_road_mesh_cpu");
            forest_road_async::build_exact(&source,&patch)?
        }else{None};
        (patch,mesh)
    };
    // Exclusive main-world owner, no system can change the bridge key between
    // this preflight and the existing publication/acknowledgment transaction.
    let bridge=world.resource::<GlobalDecorBridge>();
    if bridge.status().error.is_some()||!bridge.status().view.is_some_and(|v|v.frame==pilot_frame)
        ||bridge.decor().presentation_key()!=Some(key)||bridge.decor().peer_presentation_key().is_some(){
        return Err("current road candidate no longer matches primary presentation".into());
    }
    world.resource_scope(|world, mut caller: Mut<NativeDecorRoad>| {
        let mut painter_state =
            bevy::ecs::system::SystemState::<global_materials::Painter>::new(world);
        let material = {
            let mut painter = painter_state
                .get_mut(world)
                .map_err(|e| format!("native road/habitat painter unavailable: {e:?}"))?;
            if habitat_changed {
                game_cpu_span!("game_habitat_stamp");
                painter.habitat(&patch.layout, &view.terrain);
            }
            new_road
                .as_mut()
                .map(|mesh| painter.road(mesh, patch.frame))
        };
        painter_state.apply(world);
        if road_changed {
            let next = if let Some((mesh, material)) = new_road.zip(material) {
                let h = world.resource_mut::<Assets<Mesh>>().add(mesh);
                let pose = BodyPose::from_frame(patch.frame);
                let transform = pose.transform(pilot_frame);
                let e = world
                    .spawn((
                        Name::new("Actual spherical fieldway corridors"),
                        SceneContactTag::Ignore,
                        bevy::light::NotShadowCaster,
                        Mesh3d(h.clone()),
                        material,
                        pose,
                        transform,
                    ))
                    .id();
                Some((e, h, patch.frame))
            } else {
                None
            };
            if let Some((old, h, _)) = caller.joined.take() {
                world.despawn(old);
                world.resource_mut::<Assets<Mesh>>().remove(h.id());
            }
            caller.joined = next;
        }
        // Both actual material and road installation completed (or that
        // revision was already installed); only now acknowledge this key.
        if !world
            .resource_mut::<GlobalDecorBridge>()
            .acknowledge_presentation(patch.key, pilot_frame)
        {
            return Err("stale native joined-road/habitat acknowledgement".into());
        }
        caller.source_cells = patch.layout.source_cells.len();
        caller.applied = Some(patch.key);
        caller.applied_source=Some(source);
        Ok(())
    })
}

/// After actual transform/visibility propagation, sample canonical marks on
/// the same active stable decor scene. The tree cap, tree icicle and building
/// deformation presenters own only their real render geometry and derived cache.
fn sync_native_object_scene(
    world: &mut World, bridge: &GlobalDecorBridge, marks: Option<&dyn ConfirmedObjectFrostRead>,
    frame: LocalFrame, dt_s: f32, reset: bool,
) -> bool {
    game_cpu_span!("game_object_frost_sync");
    world.resource_scope(|world, mut visuals: Mut<NativeObjectVisuals>| {
        let material = visuals.snow_material.clone();
        let NativeObjectVisuals { caps, buildings, icicles, last_error, last_counts, .. } = &mut *visuals;
        // Clear all presenters before any source-read gate on a replacement
        // binding/generation, and whenever no confirmed read is available.
        if reset || marks.is_none() {
            world.remove_resource::<global_object_frost::presentation_cache::NativeMarkFrontier>();
            caps.clear(world);
            buildings.clear(world);
            icicles.clear(world);
            global_object_frost::revoke_building_frost_contacts(world);
            *last_counts = (0,0,0,0);
        }
        let Some(marks) = marks else { return false; };
        let frame_marks = global_object_frost::presentation_cache::FrameMarks::new(marks);
        let marks: &dyn ConfirmedObjectFrostRead = &frame_marks;
        if architecture_candidate_enabled() && !global_object_frost::presentation_cache::prepare_native(world,marks,bridge.decor().residents().map(|r| r.id()),reset) {
            // The cache is derived only: invalidate all consumers before using their exact FrameMarks fallback.
            caps.clear(world); buildings.clear(world); icicles.clear(world);
            global_object_frost::revoke_building_frost_contacts(world); *last_counts=(0,0,0,0);
        }
        let result=global_frost_scene::sync_frost_scene(world,bridge.decor(),caps,marks,
            global_frost_scene::FrostSceneInput{frame,observer_body:frame.origin_body(),dt_s,building_vertex_budget:global_object_frost::MAX_OBJECT_VERTEX_SAMPLES},
            &material,
            |id,mesh,rev|buildings.wants_source_read(id,mesh,rev),
            global_frost_scene::opaque_building_coverage);
        match result {
            Ok(tick) => {
                let b=buildings.sync(world,bridge.decor(),marks,frame,&tick.building_reads,dt_s);
                // A primitive can receive heat only once the actual deformation
                // owner has an immutable source witness, including guest reads.
                // A generated plant-only attachment can resolve only
                // VegetationSnow or an error, never BuildingShell. Keep all
                // no-plant candidates and the actual higher-priority ice
                // attachment (including an entity carrying both components).
                // Filter entire archetypes before expensive hierarchy reads.
                let unregistered:Vec<Entity>=world.query_filtered::<(Entity,&SceneContactTag),
                    Or<(Without<global_object_frost::VegetationFrostAttachment>,
                        With<global_object_frost::IceFrostAttachment>)>>().iter(world)
                    .filter(|(e,tag)|matches!(tag,SceneContactTag::SnowSurface(_)|SceneContactTag::ShaderVertexAlpha(_))
                        && global_object_frost::active_geometry(world,*e).is_ok_and(|g|g.surface==global_object_frost::ObjectSurface::BuildingShell)
                        && buildings.vertex_witness(*e,0).is_none())
                    .map(|(e,_)|e).collect();
                for e in unregistered { world.entity_mut(e).insert(SceneContactTag::SolidBlocker); }
                let i=icicles.sync(world,frame,marks,frame.origin_body(),dt_s);
                let counts=(tick.caps.resident,b.roofs,b.icicles,i.resident);
                if *last_counts!=counts{
                    println!("E245_NATIVE_OBJECT_SCENE caps={} cap_vertices={} marks_revision={} building_reads={} roofs={} roof_icicles={} tree_icicles={} deform_deferred={} unsupported={}",tick.caps.resident,tick.caps.vertices,tick.marks_revision,tick.building_reads.len(),b.roofs,b.icicles,i.resident,b.deferred,b.unsupported);
                    *last_counts=counts;
                }
                *last_error=None;
                true
            }
            Err(e) => {
                world.remove_resource::<global_object_frost::presentation_cache::NativeMarkFrontier>();
                caps.clear(world);
                buildings.clear(world);
                icicles.clear(world);
                global_object_frost::revoke_building_frost_contacts(world);
                *last_counts = (0,0,0,0);
                let text=format!("{e:?}");
                if last_error.as_ref()!=Some(&text){eprintln!("E245_NATIVE_OBJECT_WAIT {text}");*last_error=Some(text);}
                false
            }
        }
    })
}
fn native_object_scene(world: &mut World) {
    if !world.contains_resource::<NativeObjectVisuals>() || !world.contains_resource::<GlobalDecorBridge>() {
        return;
    }
    let frame = world.resource::<Pilot>().frame;
    let dt_s = world.resource::<Time>().delta_secs();
    world.resource_scope(|world,bridge:Mut<GlobalDecorBridge>|{
        if world.contains_resource::<GlobePlay>() {
            world.resource_scope(|world,mut play:Mut<GlobePlay>|{
                play.object_scene_frame=None;
                if sync_native_object_scene(world,&bridge,Some(&play.object_marks),frame,dt_s,false) {
                    play.object_scene_frame=Some(frame);
                }
            });
        } else if world.contains_resource::<NativeSessionPlay>() {
            world.resource_scope(|world,mut play:Mut<NativeSessionPlay>|{
                let NativeSessionPlay { bridge: session, controls, object_scene_frame, object_stamp,
                    object_guest_session, guest_camera_frame, history_ready, snow_ready, fatal_visual, .. } = &mut *play;
                *object_scene_frame=None;
                let marks = session.confirmed_object_read();
                let stamp = marks.and_then(|m|m.presentation_stamp());
                let binding = session.guest_session();
                let guest = session.role()==SessionRole::Guest;
                let marks = marks.filter(|_| stamp.is_some() && (!guest || binding.is_some()));
                let reset = binding != *object_guest_session || match (stamp,*object_stamp) {
                    (Some(next),Some(previous)) => next.replaces(previous) || next.revision < previous.revision,
                    _ => true,
                };
                let ready = sync_native_object_scene(world,&bridge,marks,frame,dt_s,reset);
                *object_stamp = if ready { stamp } else { None };
                *object_guest_session = if ready { binding } else { None };
                if ready { *object_scene_frame=Some(frame); }
                if guest {
                    // The dispatch installs the confirmed camera transform, but
                    // only this up-to-date presentation read may show it.
                    let show = !session.hd_network_quarantined() && ready && *guest_camera_frame==Some(frame) && *history_ready && *snow_ready
                        && !*fatal_visual && controls.presentation_camera(session).is_some();
                    let mut cameras=world.query_filtered::<&mut Camera,With<GlobalCamera>>();
                    if let Ok(mut camera)=cameras.single_mut(world) { camera.is_active=show; }
                }
            });
        }
    });
}

fn native_decor_tick(world: &mut World) {
    game_cpu_span!("game_decor_tick");
    // Runs after the authoritative terrain stage/publish. Only the exact
    // current admitted local pair may change the existing decor owner.
    split_observers::publish_decor_pair(world);
    let (observer, frame) = {
        let p = world.resource::<Pilot>();
        (p.dir, p.frame)
    };
    rebase_native_road(world, frame);
    let mut reach = world.get_resource::<GlobePlay>().map_or_else(|| {
        world.get_resource::<NativeSessionPlay>().and_then(|p| p.bridge.economy())
            .map_or(24., |e| 24_f64.max(f64::from(e.selected().reach_m) + 16.))
    }, |p| 24_f64.max(f64::from(p.economy.selected().reach_m) + 16.));
    let mut remote_reach_valid=true;
    let independent_peer_movement=world.get_resource::<native_book::NativeBookController>()
        .is_some_and(|b|b.hd_remote_movement_enabled());
    if let Some(play)=world.get_resource::<NativeSessionPlay>(){
        if let Some((_,_,offer))=play.controls.guest_equipped_tool(&play.bridge){reach=reach.max(f64::from(offer.reach_m)+16.);}
        // Local split independently validates the actual partner's loaded
        // current observer and equipped reach in native_split::partner_scene_ready.
        // Unknown/over-budget P2 terms must neutralize only P2, never P1's chart.
        if play.bridge.role()==SessionRole::Host&&!play.bridge.local_split_selected(){
            if let Some((peer,economy))=play.controls.hud(&play.bridge).ok().and_then(|h|h.authoritative_remote_pose).zip(play.bridge.economy()){
                let offset=arc(peer.direction,observer);
                if offset.is_finite()&&offset<=10.{
                    if let Some(eq)=play.bridge.host_guest_equipment(peer.binding){
                        // Actual authenticated current equipment only. V9 and
                        // V10 direct tools share the old lookup; a configured
                        // high tool needs the exact V10 equipment generation.
                        let index=usize::from(eq.index);
                        let terms=if index<transport::DIRECT_COUNT{economy.server_pulse_profile(index)}
                            else if play.bridge.host_guest_configured_equipment(peer.binding)==Some(eq){economy.server_configured_profile(index)}
                            else{None};
                        match terms {
                            // Old near-only route requires shared coverage.
                            // Independent movement checks the full required
                            // remote optical radius separately at dispatch:
                            // even pending loaded coverage must not stall
                            // the Host's genuine own smaller current scene.
                            Some((offer,_)) if !independent_peer_movement=>reach=reach.max(offset+f64::from(offer.reach_m)+16.),
                            Some(_)=>{},
                            // Unknown selected terms cannot grant optics.
                            None=>remote_reach_valid=independent_peer_movement&&play.bridge.hd_network_scene_selection().is_some(),
                        }
                    }
                }
            }
        }
    }
    if let Some(((play,gate),fleet))=world.get_resource::<NativeSessionPlay>().zip(world.get_resource::<native_fleet::NativeFleetFrame>()).zip(world.get_resource::<fleet::Fleet>()) {
        if gate.is_active(play) {
            // Real field-service candidates can lie ~33m away. Certify the
            // loaded region, not just the old foot tool radius. Seated coverage
            // bounds all actual validated heating tiers, not a heat grant.
            reach=reach.max(fleet::FIELD_SERVICE_READY_RADIUS_M);
            if let Some(v)=fleet.selected_profile().filter(|v|fleet.seated()&&v.can_heat()) {
                reach=reach.max(v.aim_m+v.width_m*0.5+v.front_lead_m+16.);
            }
        }
    }
    if world.get_resource::<native_book::NativeBookController>().is_some_and(|b|b.industry_enabled()) {reach=reach.max(native_industry_scene::INDUSTRY_READY_M);}
    let result=world.resource_scope(|world,mut view:Mut<WorldView>|{
        // Gate pending descendants already instantiated from the real loader;
        // new roots this tick wait hidden until a subsequent preparation.
        prepare_native_decor(world, &view.terrain);
        let tick=GlobalDecorBridge::tick_existing(world,&view.layout,&view.terrain,observer,frame,native_decor_gate);
        // Register newly spawned authored steps before next movement frame.
        prepare_native_decor(world, &view.terrain);
        let tick=tick?;
        mirror_native_support(&mut view,world.resource::<GlobalDecorBridge>())?;
        let door_owner=world.get_resource::<NativeSessionPlay>().and_then(native_doors::selected_world);
        native_doors::sync_owner(world,&mut view,door_owner,frame)?;
        let doors_ready=native_doors::sync_closed_cabins(world,&view,frame);
        if let Some(base) = world.get_resource::<CompleteHomebase>() {
            let terrain = view.terrain.clone();
            view.support.install_homebase(&terrain, &base.0)?;
        }
        install_native_road_patch(world,&view,frame)?;
        let ready=world.resource::<GlobalDecorBridge>().local_ready_current(world,observer,frame,reach);
        let home_ready = if world.contains_resource::<CompleteHomebase>() {
            let mut query = world.query_filtered::<&bevy::world_serialization::WorldInstance, With<CompleteHomebaseRoot>>();
            query.iter(world).any(|i| world.resource::<bevy::world_serialization::WorldInstanceSpawner>().instance_is_ready(**i))
        } else if world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.normal_tree_tag.is_some()) {
            match native_homebase::sync(world,&mut view,frame) {
                Ok(native_homebase::NormalHomebaseStatus::Ready)=>true,
                Ok(native_homebase::NormalHomebaseStatus::Loading)=>false,
                result=>{
                    let error=result.err().unwrap_or_else(||"selected normal Homebase has no actual scene owner".into());
                    if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>(){
                        play.fatal_visual=true;play.status=format!("Original-Homebase: {error}");
                    }
                    return Err(error);
                }
            }
        } else { true };
        let station_ready=if home_ready{match native_station_activation::sync_support(world,&mut view,frame){
            Ok(ready)=>ready,Err(e)=>{if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>(){play.fatal_visual=true;play.status=format!("Originalstation: {e}");}return Err(e);}
        }}else{false};
        view.center=(ready && home_ready && station_ready && remote_reach_valid && doors_ready).then_some(observer);
        if !tick.delta.is_empty(){
            println!("E244_NATIVE_DECOR villages={} homes_and_outbuildings={} vegetation={} roads={} source_cells={} stable_roots={}",view.villages.len(),view.support.buildings().count(),world.resource::<GlobalDecorBridge>().decor().residents().filter(|r|matches!(r.id(),global_decor_stream::DecorId::Vegetation(_))).count(),world.resource::<GlobalDecorBridge>().decor().roads().count(),world.resource::<NativeDecorRoad>().source_cells, tick.resident_roots);
        }
        Ok::<(),String>(())
    });
    match result {
        Ok(()) => {
            world.resource_mut::<NativeDecorRoad>().last_error = None;
            if let Some(mut play) = world.get_resource_mut::<GlobePlay>() {
                if play.status.starts_with("Waldaufbau:") {
                    play.status.clear();
                }
            }
        }
        Err(e) => {
            world.resource_mut::<WorldView>().center = None;
            let mut caller = world.resource_mut::<NativeDecorRoad>();
            caller.async_mesh.invalidate();
            if caller.last_error.as_ref() != Some(&e) {
                eprintln!("E244_NATIVE_DECOR_WAIT {e}");
                caller.last_error = Some(e.clone());
            }
            drop(caller);
            if let Some(mut play) = world.get_resource_mut::<GlobePlay>() {
                play.status = format!("Waldaufbau: {e}");
            }
        }
    }
}

fn pilot_control(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mut pilot: ResMut<Pilot>,
    world: Res<WorldView>,
    proof: Res<GlobalProof>,
    mut stream: ResMut<GlobalStreamRender>,
    mut camera: Single<&mut Transform, With<GlobalCamera>>,
    gameplay: Option<ResMut<GlobePlay>>,
    game_proof: Option<Res<GameplayProof>>,
    mut fleet: Option<ResMut<fleet::Fleet>>,
    pads: Query<&Gamepad>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut complete: Option<ResMut<CompletePreview>>,
) {
    if let Some(mut play) = gameplay {
        play.foot_tool = None;
        play.foot_controls = false;
        play.foot_held = false;
        play.foot_receipt = None;
        play.queued_foot = None;
        if let Some(preview) = complete.as_deref_mut() {
            preview.fleet_owns_input = false;
        }
        if let Some(f) = fleet.as_deref_mut()
            && f.control(
                &mut play,
                &mut pilot,
                &world,
                &mut stream,
                &mut camera,
                &keys,
                &mouse,
                motion.delta,
                pads.iter().next(),
                &mut cursor,
                time.delta_secs_f64(),
                window.focused,
            )
        {
            if let Some(preview) = complete.as_deref_mut() {
                preview.fleet_owns_input = true;
            }
            play.valid_contact = false;
            let index = play.economy.selected_index();
            let interval = play.economy.selected().pulse_s;
            play.foot_use
                .advance(index, false, time.delta_secs_f64(), interval, false);
            return;
        }
        if game_proof.is_none() {
            if let Some(preview) = complete.as_deref_mut() {
                if keys.just_pressed(KeyCode::F6) && !play.shop && window.focused {
                    preview.third_person = !preview.third_person;
                }
            }
            if mouse.just_pressed(MouseButton::Left) && !play.shop {
                pilot.captured = true;
                cursor.visible = false;
                cursor.grab_mode = CursorGrabMode::Locked;
            }
            if keys.just_pressed(KeyCode::Escape) {
                if play.shop {
                    play.shop = false;
                }
                pilot.captured = false;
                cursor.visible = true;
                cursor.grab_mode = CursorGrabMode::None;
            }
            if keys.just_pressed(KeyCode::KeyB) {
                play.shop = !play.shop;
                play.shop_cursor = play.economy.selected_index();
                play.status.clear();
            }
        }
        let mut action = None;
        if play.shop && game_proof.is_none() {
            let count = play.economy.tools().len();
            if keys.just_pressed(KeyCode::ArrowDown) {
                play.shop_cursor = (play.shop_cursor + 1) % count;
            }
            if keys.just_pressed(KeyCode::ArrowUp) {
                play.shop_cursor = (play.shop_cursor + count - 1) % count;
            }
            if keys.just_pressed(KeyCode::Enter) {
                action = Some(ShopAction::PurchaseAndSelect(play.shop_cursor));
            }
        }
        let ready = stream.observers_ready() && world.center.is_some();
        let mut input = RuntimeInput {
            movement: MovementInput {
                forward: (keys.pressed(KeyCode::KeyW) as i32 - keys.pressed(KeyCode::KeyS) as i32)
                    as f64,
                right: (keys.pressed(KeyCode::KeyD) as i32 - keys.pressed(KeyCode::KeyA) as i32)
                    as f64,
                sprint: keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight),
                crouch: keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight),
                jump_pressed: keys.just_pressed(KeyCode::Space),
                yaw_rad: motion.delta.x as f64 * 0.0025,
                pitch_rad: -(motion.delta.y as f64) * 0.0025,
            },
            heat_held: mouse.pressed(MouseButton::Left) && !mouse.just_pressed(MouseButton::Left),
            controls_enabled: pilot.captured && ready,
            shop_open: play.shop,
            shop_allowed: pilot.captured && ready,
            shop: action,
        };
        if let Some(p) = game_proof.as_ref() {
            // Same actual gameplay inputs/state machine, not direct frost edits.
            let pitch = play.runtime.movement().pitch();
            input = RuntimeInput {
                controls_enabled: ready,
                ..default()
            };
            input.movement.crouch = p.phase > 0;
            if (1..=5).contains(&p.phase) {
                // Near-vertical gameplay look input makes the actual
                // 11cm opening readable through its 15cm snow depth.
                input.movement.pitch_rad = -movement_settings().max_pitch_rad - pitch;
                input.heat_held = (2..=4).contains(&p.phase);
                if p.phase == 4 {
                    // Walk out of the village along an actual connected road
                    // arc, rather than into the home cabin facing the spawn.
                    let m = play.runtime.movement();
                    let target = tangent(p.route_target, m.direction());
                    let right = m.heading().cross(m.direction()).normalize();
                    input.movement.yaw_rad = target.dot(right).atan2(target.dot(m.heading()));
                    input.movement.forward = 1.;
                }
            }
            if p.phase == 5
                && !play.economy.is_owned(1)
                && play.economy.balance() >= play.economy.tools()[1].price
            {
                input.shop_open = true;
                input.shop_allowed = true;
                input.shop = Some(ShopAction::PurchaseAndSelect(1));
            }
        }
        let object_scene_current = play.object_scene_frame == Some(pilot.frame);
        // The chase camera has a different ray: don't pretend it is the real
        // first-person tool aim. F6 returns to genuine contact/heat controls.
        if complete.as_deref().is_some_and(|p| p.third_person) {
            input.heat_held = false;
        }
        input.heat_held &=
            play.snow_ready && object_scene_current && !play.fatal_visual && window.focused;
        play.foot_controls = input.controls_enabled
            && !input.shop_open
            && window.focused
            && play.snow_ready
            && object_scene_current
            && !play.fatal_visual;
        play.foot_held = play.foot_controls && input.heat_held;
        play.queued_foot = Some(QueuedFoot {
            input,
            dt_s: time.delta_secs_f64(),
            proof: game_proof.is_some(),
        });
        return;
    }
    if proof.out.is_none() {
        if mouse.just_pressed(MouseButton::Left) {
            pilot.captured = true;
            cursor.visible = false;
            cursor.grab_mode = CursorGrabMode::Locked;
        }
        if keys.just_pressed(KeyCode::Escape) {
            pilot.captured = false;
            cursor.visible = true;
            cursor.grab_mode = CursorGrabMode::None;
        }
        if pilot.captured && stream.observers_ready() {
            let angle = -(motion.delta.x as f64) * 0.0025;
            let right = pilot.heading.cross(pilot.dir).normalize();
            pilot.heading = tangent(pilot.heading * angle.cos() + right * angle.sin(), pilot.dir);
            pilot.pitch = (pilot.pitch - motion.delta.y as f64 * 0.0025).clamp(-1.35, 1.35);
            let f =
                (keys.pressed(KeyCode::KeyW) as i32 - keys.pressed(KeyCode::KeyS) as i32) as f64;
            let r =
                (keys.pressed(KeyCode::KeyD) as i32 - keys.pressed(KeyCode::KeyA) as i32) as f64;
            let move_dir = pilot.heading * f + pilot.heading.cross(pilot.dir).normalize() * r;
            if move_dir.length_squared() > 0. {
                let speed = if keys.pressed(KeyCode::ShiftLeft) {
                    6.
                } else {
                    3.5
                };
                let metres = (speed * time.delta_secs_f64()).min(0.20);
                try_move(&world, &mut pilot, move_dir, metres);
            }
        }
    }
    let foot = world
        .support
        .walkable_ground(&world.terrain, pilot.dir)
        .or_else(|| world.terrain.ground_position(pilot.dir))
        .unwrap();
    pilot.frame = LocalFrame::from_radial(foot, pilot.dir).unwrap();
    stream.set_frame(pilot.frame);
    stream.set_observers(&[pilot.dir]).unwrap();
    let forward = pilot
        .frame
        .vector_to_local(pilot.heading * pilot.pitch.cos() + pilot.dir * pilot.pitch.sin())
        .as_vec3();
    **camera = Transform::from_xyz(0., 1.68, 0.).looking_to(forward, Vec3::Y);
}
// Exact previous successful native decor/publication stamp for the selected
// HD foot collision. Do not equate bank existence with actual local geometry.
fn selected_hd_view(play:&NativeSessionPlay,pilot:&Pilot,stream:&GlobalStreamRender,decor:Option<&GlobalDecorBridge>,
    bank:Option<&VerifiedOwnerTreeBank>,collision:Option<&native_owner_trees::NativeOwnerTreeCollision>)
    ->Option<(replica::WorldIdentity,global_decor_bridge::DecorBridgeView)> {
    let tag=play.normal_tree_tag?;
    let hd_network=play.bridge.hd_network_scene_selection().is_some_and(|(id,_,actual_tag)|
        play.bridge.scene_world_identity()==Some(id)&&play.bridge.network_world()==Some(id)&&actual_tag==tag);
    if (play.bridge.role()!=SessionRole::Solo&&!hd_network)||bank?.profile_tag()!=Some(tag)
        ||play.bridge.hd_sandbox_world().is_some()&&play.bridge.hd_sandbox_tree_profile_tag()!=Some(tag){return None;}
    let identity=play.bridge.scene_world_identity()?;
    let read=decor?.status().view?;
    if read.stream_tick!=stream.stats().ticks||read.frame!=pilot.frame
        ||pilot.dir.try_normalize()?.distance_squared(read.observer)>1e-20
        ||!collision?.read_ready(identity,read){return None;}
    Some((identity,read))
}
fn normal_foot_stamp(play:&NativeSessionPlay,pilot:&Pilot,stream:&GlobalStreamRender,decor:Option<&GlobalDecorBridge>,
    bank:Option<&VerifiedOwnerTreeBank>,collision:Option<&native_owner_trees::NativeOwnerTreeCollision>)->Option<NativeNormalFootStamp>{
    let (world,view)=selected_hd_view(play,pilot,stream,decor,bank,collision)?;
    let runtime=play.bridge.runtime();
    let (foot,height_m)=if play.bridge.role()==SessionRole::Guest&&play.bridge.hd_network_scene_selection().is_some(){
        // Only actual current authenticated local body, never prediction.
        let body=play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?;
        if play.bridge.confirmed_guest_body_pose()!=Some(&body)||play.guest_camera_frame!=Some(pilot.frame){return None;}
        (DVec3::from_array(body.foot_body),runtime.settings().body(body.crouched))
    }else{
        let movement=runtime.movement();(movement.foot_body(),runtime.settings().body(movement.crouched()))
    };
    if !foot.is_finite()||!height_m.is_finite()||height_m<0.60
        ||foot.try_normalize()?.distance_squared(view.observer)>1e-20{return None;}
    Some(NativeNormalFootStamp{world,source:play.bridge.source_sequence()?,view,foot,height_m})
}
fn selected_station_body_world(bridge:&GlobalSessionBridge)->Option<replica::WorldIdentity>{
    bridge.station_solo_world().or_else(||{
        (bridge.role()==SessionRole::Host&&bridge.hd_combined_network_terms().is_some()).then(||bridge.extended_world_identity()).flatten()
    })
}
fn normal_foot_is_current(play:&NativeSessionPlay,pilot:&Pilot,stream:&GlobalStreamRender,decor:Option<&GlobalDecorBridge>,
    bank:Option<&VerifiedOwnerTreeBank>,collision:Option<&native_owner_trees::NativeOwnerTreeCollision>)->bool {
    play.normal_foot_ready.is_some()&&play.normal_foot_ready==normal_foot_stamp(play,pilot,stream,decor,bank,collision)
        &&(selected_station_body_world(&play.bridge).is_none()||play.normal_station_parked.is_some_and(|p|
            Some(p.world)==selected_station_body_world(&play.bridge)&&Some(p.source)==play.bridge.source_sequence()))
}
fn pending_snow_motion_stamp_current(play:&NativeSessionPlay,pilot:&Pilot,stream:&GlobalStreamRender,
    decor:Option<&GlobalDecorBridge>,tree:Option<&VerifiedOwnerTreeBank>,hd:Option<&native_owner_trees::NativeOwnerTreeCollision>,
    fleet:Option<&fleet::Fleet>)->bool {
    !play.snow_ready&&play.snow_motion_prior.is_some()&&play.bridge.role()==SessionRole::Solo
        &&play.snow_motion_stamp.is_some_and(|(foot,parked)|
            Some(foot)==normal_foot_stamp(play,pilot,stream,decor,tree,hd)
            &&Some(parked.world)==selected_station_body_world(&play.bridge)
            &&Some(parked.source)==play.bridge.source_sequence()
            &&fleet.is_some_and(|f|!f.seated()&&!f.garage_open()&&f.wood_pose_key()==parked.pose))
}
/// The already-admitted local V2 snow presentation may follow a real normal
/// authority tick, not only a later physical-only tick. Never manufacture a
/// prior from the current input or let a foreign/replaced Frost owner reuse it.
fn selected_local_snow_motion_owner(play:&NativeSessionPlay)->Option<SnowFrostOwner>{
    let bridge=&play.bridge;
    if bridge.role()!=SessionRole::Solo||bridge.local_split_selected()||bridge.station_solo_pending()
        ||bridge.station_solo_seated()||play.normal_tree_tag.is_none()||bridge.hd_sandbox_world().is_some()
        ||play.fatal_visual||bridge.fault().is_some()||!play.history_ready{return None;}
    let identity=bridge.scene_world_identity()?;
    if bridge.station_solo_world()!=Some(identity){return None;}
    Some(SnowFrostOwner::Native{frontier:SessionWetnessFrontier::from_session(bridge),extended:Some(identity)})
}
fn current_local_snow_motion_prior(play:&NativeSessionPlay,pilot:&Pilot,snow:Option<&GlobeSnow>)
    ->Option<native_loading::SnowMotionPrior>{
    let prior=play.snow_motion_prior?;
    let owner=selected_local_snow_motion_owner(play)?;
    let snow=snow?;
    let old=snow.frost_owner?;
    let foot=play.bridge.runtime().movement().foot_body();
    (!owner.replaces(old)&&!old.replaces(owner)&&prior.matches(owner,snow.async_snow.epoch(),pilot.frame,foot)).then_some(prior)
}
/// Update-stage camera activation is not a scene/physics permit. Keep an
/// already active local camera until the final actual PostUpdate visibility
/// owner decides whether its world layer is drawable. A pending frame never
/// activates a fresh camera or weakens the Guest/combined scene gates.
fn native_dispatch_camera_active(was_active:bool,guest:bool,selected_hd:bool,scene_before:bool,
    pending_local_prior:bool,faulted:bool)->bool{
    !guest&&!faulted&&(!selected_hd||scene_before||(pending_local_prior&&was_active))
}
/// Exact current physical observer, no selected seated body is represented by
/// an old parked foot. Previous optical consumers keep the foot-only read.
fn normal_body_current(play:&NativeSessionPlay,pilot:&Pilot,stream:&GlobalStreamRender,decor:Option<&GlobalDecorBridge>,
    tree:Option<&VerifiedOwnerTreeBank>,hd:Option<&native_owner_trees::NativeOwnerTreeCollision>,gate:Option<&native_fleet::NativeFleetFrame>,
    fleet:Option<&fleet::Fleet>,bank:Option<&global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>,
    models:Option<&native_fleet::NativeFleetOriginals>)->bool {
    if play.normal_tree_tag.is_none(){return true;}
    if selected_station_body_world(&play.bridge).is_none(){return normal_foot_is_current(play,pilot,stream,decor,tree,hd);}
    let (Some(gate),Some(fleet),Some(bank))=(gate,fleet,bank)else{return false;};
    if !gate.station_attachment_current(play,fleet,bank){return false;}
    if gate.owns_seat(play,fleet){return gate.stationary_seat_current(play,fleet,pilot,stream,decor,tree,hd,Some(bank),models);}
    !fleet.seated()&&normal_foot_is_current(play,pilot,stream,decor,tree,hd)
        &&play.normal_station_parked.is_some_and(|p|p.pose==fleet.wood_pose_key())
}
// Initial presentation follows the actual fresh authoritative foot body before
// any input, terrain, or decor sampling. The combined product start may
// already have rebased it; this one-shot does not touch resumed/guest cameras.
fn native_fresh_homebase_view(world:&mut World){
    if !world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.fresh_homebase_view){return;}
    let result=world.resource_scope(|world,mut play:Mut<NativeSessionPlay>|->Result<(),String>{
        let body=*play.bridge.runtime().movement();
        let direction=body.direction();let heading=body.heading();let pose=play.bridge.runtime().camera();
        let frame=LocalFrame::from_radial(body.foot_body(),direction)?;
        let same=world.resource::<Pilot>().dir.distance(direction)<1e-9;
        if !same{
            {let mut stream=world.resource_mut::<GlobalStreamRender>();stream.request_snow_pair_reset();stream.set_frame(frame);
                stream.set_observers(&[direction])?;play.refresh_resident_frost(&stream)?;}
            world.resource_mut::<WorldView>().center=None;
            {let mut pilot=world.resource_mut::<Pilot>();pilot.dir=direction;pilot.heading=heading;pilot.pitch=body.pitch();
                pilot.frame=frame;pilot.distance=0.;pilot.captured=false;}
            let camera=Transform::from_translation(frame.body_to_local(pose.origin_body).as_vec3())
                .looking_to(frame.vector_to_local(pose.forward).as_vec3(),frame.vector_to_local(pose.up).as_vec3());
            let mut q=world.query_filtered::<&mut Transform,With<GlobalCamera>>();
            *q.single_mut(world).map_err(|_|"actual single fresh Homebase camera missing")?=camera;
        }
        play.fresh_homebase_view=false;
        println!("E247_FRESH_HOMEBASE_ENTRANCE original=true role={:?} direction={direction:?} frost_mutation=false",play.bridge.role());
        Ok(())
    });
    if let Err(e)=result{let mut p=world.resource_mut::<NativeSessionPlay>();p.fatal_visual=true;p.status=format!("Homebase-Start: {e}");}
}
fn native_session_input(
    time: Res<Time>, keys: Res<ButtonInput<KeyCode>>, mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>, mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mut pilot: ResMut<Pilot>, world: Res<WorldView>, stream: Res<GlobalStreamRender>,
    mut play: ResMut<NativeSessionPlay>, window: Single<&Window, With<PrimaryWindow>>,
    book_state: Option<Res<cozy_menu::FieldState>>,
    mut book: Option<ResMut<native_book::NativeBookController>>,
    map_frame: Option<Res<native_interface::NativeMapFrame>>,
    mut fleet_gate:Option<ResMut<native_fleet::NativeFleetFrame>>,
    mut fleet:Option<ResMut<fleet::Fleet>>,
    (pads,decor,bank,hd,model_bank,models,combined_static,split,settings,input_gate,loading):(Query<(Entity,&Gamepad)>,Option<Res<GlobalDecorBridge>>,Option<Res<VerifiedOwnerTreeBank>>,
        Option<Res<native_owner_trees::NativeOwnerTreeCollision>>,Option<Res<global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>>,
        Option<Res<native_fleet::NativeFleetOriginals>>,Option<Res<native_hd_combined_activation::CombinedStaticRead>>,Option<Res<native_split_input::NativeSplitInput>>,Option<Res<ControlSettings>>,Option<Res<NativeControlGate>>,Option<Res<cozy_menu::loading::LoadingScreen>>),
) {
    game_cpu_span!("game_session_input");
    // Never replay a physical E edge after a loading/modal/focus gap.
    play.door_offer=false;
    play.queued_pending_visual_authority=None;play.audio_pending_held=false;play.audio_pending_interval=false;
    if play.snow_ready {play.pending_visual_heat_debt=PendingVisualHeatDebt::default();}
    // Real selected quarantine never feeds even a zero-dt foot tick.
    if play.bridge.hd_network_quarantined(){
        // Actual Host cannot poll or open any authority frame; Guest
        // queues only a read bootstrap, not even a neutral outgoing intent.
        play.queued=(play.bridge.role()==SessionRole::Guest).then_some((ControlFrame{local:RuntimeInput{controls_enabled:false,..default()},simulation_paused:true},time.delta_secs_f64()));
        play.revoke_jetpack_input();play.mouse_look.disarm();pilot.captured=false;cursor.visible=true;cursor.grab_mode=CursorGrabMode::None;return;
    }
    if play.bridge.station_solo_pending(){play.queued=None;play.revoke_jetpack_input();play.mouse_look.disarm();pilot.captured=false;cursor.visible=true;cursor.grab_mode=CursorGrabMode::None;return;}
    let current_stamp=play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp());
    let read_current=current_stamp.is_some()&&current_stamp==play.object_stamp&&play.bridge.guest_session()==play.object_guest_session;
    let scene_ready=native_split::primary_scene_ready(&play.bridge,&stream)&&world.center.is_some()&&play.scene_snow_usable()
        && play.object_scene_frame==Some(pilot.frame)&&read_current&&!play.fatal_visual&&play.bridge.fault().is_none()
        &&(play.bridge.hd_combined_network_terms().is_none()||combined_static.as_ref().is_some_and(|s|s.matches(&play,pilot.frame)))
        &&normal_body_current(&play,&pilot,&stream,decor.as_deref(),bank.as_deref(),hd.as_deref(),fleet_gate.as_deref(),fleet.as_deref(),model_bank.as_deref(),models.as_deref());
    let pending_candidate=!scene_ready&&read_current&&world.center.is_some()
        &&pending_snow_motion_stamp_current(&play,&pilot,&stream,decor.as_deref(),bank.as_deref(),hd.as_deref(),fleet.as_deref());
    if !scene_ready&&!pending_candidate&&play.bridge.configured_heat_capability() {
        let NativeSessionPlay{controls,bridge,..}=&mut *play;
        let _=controls.invalidate_configured_scene(bridge);
    }
    let book_block=if let (Some(state),Some(book))=(book_state.as_deref(),book.as_deref_mut()) {
        !state.is_hidden()||book.consume_input_barrier()
    }else{false};
    use ControlAction as A;
    let local_split=play.bridge.local_split_selected();
    let capture_block=settings.as_ref().is_some_and(|s|s.blocked())||input_gate.as_ref().is_some_and(|g|g.blocked())
        ||loading.as_ref().is_some_and(|s|s.blocks_input());
    let use_keyboard=!capture_block&&if local_split{split.as_ref().is_some_and(|s|s.primary_keyboard_mouse_enabled())}else{settings.as_ref().is_none_or(|s|s.allows_keyboard())};
    let use_pad=!capture_block&&if local_split{split.as_ref().is_some_and(|s|!s.primary_keyboard_mouse_enabled())}else{settings.as_ref().is_none_or(|s|s.allows_pad())};
    let split_paused=local_split&&split.as_ref().is_none_or(|s|s.primary_paused());
    let empty_keys=ButtonInput::<KeyCode>::default();let empty_mouse=ButtonInput::<MouseButton>::default();
    let keys=if use_keyboard{&*keys}else{&empty_keys};let mouse=if use_keyboard{&*mouse}else{&empty_mouse};
    let held=|a,old:&[KeyCode]|settings.as_ref().map_or_else(||old.iter().any(|k|keys.pressed(*k)),|s|s.pressed(a,keys,mouse));
    let edge=|a,old:&[KeyCode]|settings.as_ref().map_or_else(||old.iter().any(|k|keys.just_pressed(*k)),|s|s.just_pressed(a,keys,mouse));
    let heat_edge=settings.as_ref().map_or_else(||mouse.just_pressed(MouseButton::Left),|s|s.just_pressed(A::Heat,keys,mouse));
    let heat_held=settings.as_ref().map_or_else(||mouse.pressed(MouseButton::Left),|s|s.pressed(A::Heat,keys,mouse));
    let map_blocks=map_frame.as_ref().is_some_and(|map|map.blocks_input())||split_paused||capture_block;
    let accepted_pad=map_frame.as_ref().and_then(|map|map.accepted_pad()).filter(|_|use_pad).and_then(|entity|pads.get(entity).ok());
    let fleet_owns=if let (Some(gate),Some(fleet))=(fleet_gate.as_deref_mut(),fleet.as_deref_mut()) {
        // Initial split only has the proven paired foot envelope. No
        // private vehicle path may outrun the actual partner or take P2 input.
        gate.reserve_input(&play,fleet,&pilot,if local_split{&empty_keys}else{keys},if local_split{&empty_mouse}else{mouse},
            if local_split{None}else{accepted_pad},settings.as_deref(),!local_split&&!book_block&&!map_blocks&&window.focused,scene_ready)
    }else{false};
    if capture_block{
        play.revoke_jetpack_input();play.mouse_look.disarm();pilot.captured=false;cursor.visible=true;cursor.grab_mode=CursorGrabMode::None;
        play.queued=Some((ControlFrame{local:RuntimeInput{controls_enabled:false,..default()},simulation_paused:!scene_ready},time.delta_secs_f64()));
        return;
    }
    if let (Some(state),Some(book))=(book_state.as_deref(),book.as_deref_mut()) {
        if book_block {
            play.revoke_jetpack_input();
            play.mouse_look.sample(motion.delta, false, false);
            pilot.captured=false;
            cursor.visible=true;
            cursor.grab_mode=CursorGrabMode::None;
            play.shop=false;
            let guest=play.bridge.role()==SessionRole::Guest;
            let shop=if guest&&scene_ready&&!fleet_owns&&!state.is_hidden()&&state.page==cozy_menu::Page::Shop&&window.focused{book.take_purchase(&play)}else{
                if state.is_hidden()||state.page!=cozy_menu::Page::Shop||guest&&!window.focused{book.cancel_unsent_guest_purchase();}None
            };
            // A local menu click only advertises eligibility here. The exact
            // pending offer stays owned by the book until canonical dispatch.
            let local_offer_ready=!guest&&scene_ready&&!fleet_owns&&!state.is_hidden()
                &&state.page==cozy_menu::Page::Shop&&window.focused&&book.any_local_purchase_pending();
            let local=RuntimeInput {controls_enabled:false,shop_open:true,shop_allowed:shop.is_some()||local_offer_ready,shop,..default()};
            play.queued=Some((ControlFrame {local,simulation_paused:!scene_ready},time.delta_secs_f64()));
            return;
        }
    }
    if fleet_owns {
        play.revoke_jetpack_input();
        play.mouse_look.sample(motion.delta, false, false);
        // Same sole canonical tick supplies confirmed authority time to the
        // subsequent real vehicle work path; no simultaneous local foot offer.
        play.shop=false;
        play.queued=Some((ControlFrame {local:RuntimeInput {controls_enabled:false,..default()},simulation_paused:!scene_ready},time.delta_secs_f64()));
        return;
    }
    let pad=map_frame.as_ref().and_then(|map|map.gameplay_pad()).filter(|_|use_pad);
    if !map_blocks && (heat_edge||pad.is_some_and(|p|p.wants_capture)) && !play.shop && window.focused {
        // Repeated clicks (or active pad samples) must not ask the window
        // backend to reacquire the existing lock and recenter again.
        if !pilot.captured || !matches!(cursor.grab_mode, CursorGrabMode::Locked) {
            play.mouse_look.disarm();
            pilot.captured = true;
            cursor.visible = false;
            cursor.grab_mode = CursorGrabMode::Locked;
        }
    }
    if edge(A::Pause,&[KeyCode::Escape]) || !window.focused || split_paused {
        play.shop = false;
        pilot.captured = false;
        cursor.visible = true;
        cursor.grab_mode = CursorGrabMode::None;
    }
    if book_state.is_none() && edge(A::OpenShop,&[KeyCode::KeyB]) && play.bridge.economy().is_some() {
        play.shop = !play.shop;
        play.shop_cursor = play.bridge.economy().map_or(0, ForestEconomy::selected_index);
    }
    let mut shop = None;
    if play.shop {
        let count = play.bridge.economy().map_or(0, |e| e.tools().len());
        if count > 0 {
            if edge(A::MenuDown,&[KeyCode::ArrowDown]) { play.shop_cursor = (play.shop_cursor + 1) % count; }
            if edge(A::MenuUp,&[KeyCode::ArrowUp]) { play.shop_cursor = (play.shop_cursor + count - 1) % count; }
            if edge(A::MenuActivate,&[KeyCode::Enter]) { shop = Some(ShopAction::PurchaseAndSelect(play.shop_cursor)); }
        }
    }
    let enabled = (scene_ready||pending_candidate) && pilot.captured && window.focused && !split_paused;
    let look_capture_eligible = pilot.captured && window.focused && !split_paused
        && use_keyboard && !play.shop && !map_blocks
        && matches!(cursor.grab_mode, CursorGrabMode::Locked);
    let mut look_delta=if use_keyboard{motion.delta}else{Vec2::ZERO};
    if let Some(s)=settings.as_ref(){look_delta*=s.mouse_sensitivity();if s.invert_y(){look_delta.y=-look_delta.y;}}
    let (yaw_rad,pitch_rad)=play.mouse_look.sample(look_delta,look_capture_eligible,scene_ready||pending_candidate);
    let input = RuntimeInput {
        movement: MovementInput {
            forward:f64::from(held(A::Forward,&[KeyCode::KeyW]) as i32-held(A::Backward,&[KeyCode::KeyS]) as i32),
            right:f64::from(held(A::MoveRight,&[KeyCode::KeyD]) as i32-held(A::MoveLeft,&[KeyCode::KeyA]) as i32),
            sprint:held(A::Sprint,&[KeyCode::ShiftLeft,KeyCode::ShiftRight]),
            crouch:held(A::Crouch,&[KeyCode::ControlLeft,KeyCode::ControlRight]),
            jump_pressed:edge(A::Jump,&[KeyCode::Space]),
            yaw_rad,
            pitch_rad,
        },
        heat_held: (scene_ready||pending_candidate)&&enabled&&heat_held&&!heat_edge,
        controls_enabled: enabled, shop_open: play.shop, shop_allowed: enabled, shop,
    };
    // The map's central modal decision filters only local control. Keep the
    // same host/guest poll and never turn a local map into global pause.
    let input=pad.map_or(input,|p|p.merge_movement(input));
    let previous=edge(A::PreviousTool,&[])||pad.is_some_and(|p|p.previous_tool);
    let next_tool=edge(A::NextTool,&[])||pad.is_some_and(|p|p.next_tool);
    let input=if scene_ready&&input.controls_enabled&&!input.shop_open&&previous!=next_tool {
        // Either actual bound device selects already-owned supported equipment
        // via one existing authority. No implicit purchase or concurrent heat.
        if let Some(e)=play.bridge.economy() {
            let count=e.tools().len();let selected=e.selected_index();
            let next=(1..count).map(|offset|if previous{(selected+count-offset)%count}else{(selected+offset)%count})
                .find(|&index|e.is_owned(index)&&e.tools()[index].supported);
            next.map_or(input,|index|RuntimeInput {controls_enabled:false,shop_open:true,shop_allowed:true,
                shop:Some(ShopAction::Select(index)),..default()})
        }else if play.bridge.role()==SessionRole::Guest
            &&native_book::guest_shop_available(&play){
            // Real shared ownership/confirmed selected generation only. V9
            // stays direct-only; negotiated V10 exposes the whole approved
            // catalogue. Bumpers equip an owned offer, never debit.
            let next=play.controls.guest_equipment_read(&play.bridge).and_then(|read|{
                let count=if play.bridge.guest_equipment_v10_status().1{transport::EQUIPMENT_COUNT}else{transport::DIRECT_COUNT};
                let current=usize::from(read.snapshot.equipped.index);
                (current<count).then(||(1..count).map(|offset|if previous{(current+count-offset)%count}else{(current+offset)%count})
                    .find(|&index|read.snapshot.owned(index)&&read.snapshot.offer(index).is_some())).flatten()
            });
            next.map_or(input,|index|RuntimeInput{controls_enabled:false,shop_open:true,shop_allowed:true,shop:Some(ShopAction::Select(index)),..default()})
        }else{input}
    }else{input};
    let input=map_frame.as_ref().map_or(input,|map|map.filter(input));
    let had_pending_candidate=pending_candidate;
    let pending_candidate=pending_candidate&&input.controls_enabled&&!input.shop_open
        &&input.shop.is_none()&&!map_blocks&&!split_paused;
    let input=if split_paused||had_pending_candidate&&!pending_candidate{RuntimeInput{controls_enabled:false,..default()}}
        else if pending_candidate{RuntimeInput{movement:input.movement,controls_enabled:true,heat_held:input.heat_held,..default()}}
        else{input};
    if pending_candidate {play.queued_pending_visual_authority=play.snow_motion_stamp;}
    play.audio_pending_held=(scene_ready||pending_candidate)&&play.bridge.role()==SessionRole::Solo
        &&!local_split&&input.controls_enabled&&!input.shop_open&&!map_blocks&&!heat_edge&&input.heat_held;
    // A held physical key belongs only to the same accepted foot controls
    // lease. The accepted gamepad already passed central neutral/modal gates;
    // don't reinterpret an arbitrary connected pad or a menu edge. Require
    // release after scene, map, focus, seat or crouch/swim revocation.
    if (play.bridge.jetpack_solo_selected()||play.bridge.hd_combined_host_jetpack_selected())&&scene_ready&&input.controls_enabled&&!input.shop_open&&!map_blocks
        &&!input.movement.crouch&&!play.bridge.runtime().movement().crouched()&&!play.bridge.runtime().movement().swimming(){
        let pad_held=pad.is_some_and(|p|p.jump_held);
        let held=held(A::Jump,&[KeyCode::Space])||pad_held;
        if !held{play.jetpack_hold_armed=true;}
        play.jetpack_held=play.jetpack_hold_armed&&held;
    }else{play.revoke_jetpack_input();}
    // One local native door action, never Fleet F or a menu edge.
    play.door_offer=(edge(A::Interact,&[KeyCode::KeyE])&&look_capture_eligible||pad.is_some_and(|p|p.interact)&&pilot.captured)
        &&scene_ready&&!map_blocks&&input.controls_enabled&&!input.shop_open&&input.shop.is_none()&&native_doors::selected_world(&play).is_some();
    // A provisional local pending lease is validated again at dispatch.
    // Other roles, menus and unavailable independent collision still pause.
    play.queued = Some((ControlFrame { local: input, simulation_paused: !(scene_ready||pending_candidate) }, time.delta_secs_f64()));
}
fn native_session_dispatch(
    world: &mut World,
    contacts: &mut bevy::ecs::system::SystemState<SceneContactQuery>,
) {
    native_audio::begin_frame(world);
    native_visuals::begin_frame(world);
    native_configured_fx::begin_frame(world);
    if !world.contains_resource::<NativeSessionPlay>() { return; }
    game_cpu_span!("game_session_dispatch");
    // Real original Homebase proof while Pilot and the current original
    // scene resources are still in World; no fake plan in later scopes.
    let hd_network_plan=world.get_resource::<NativeSessionPlay>()
        .filter(|p|p.bridge.role()==SessionRole::Host&&p.bridge.hd_network_scene_selection().is_some()&&!p.bridge.hd_network_quarantined())
        .and_then(|p|native_homebase::ready_plan_network(world,p)).cloned();
    let combined_current=world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.hd_combined_network_terms().is_none()
        ||native_hd_combined_activation::current_static_ready(world,p));
    let combined_dynamic_current=world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.hd_combined_network_terms().is_none()
        ||p.bridge.role()!=SessionRole::Host||native_hd_combined_activation::current_host_dynamic_motion_ready(world,p));
    let hd_remote_movement=world.get_resource::<native_book::NativeBookController>()
        .is_some_and(|b|b.hd_remote_movement_enabled());
    // Match the exact previously prepared authenticated tree read to the
    // actual current core frontier before any World resource is scoped out.
    let hd_remote_read=hd_remote_movement.then(||native_hd_network_activation::remote_motion_read(world)).flatten();
    world.resource_scope(|world, mut play: Mut<NativeSessionPlay>| {
        let door_offer=std::mem::take(&mut play.door_offer);
        let queued_pending=play.queued_pending_visual_authority.take();
        if play.bridge.station_solo_pending()||play.bridge.hd_network_quarantined()&&play.bridge.role()==SessionRole::Host{
            play.queued=None;play.audio_pending_held=false;play.revoke_jetpack_input();
            if let Some(mut owner)=world.get_resource_mut::<global_extended_owner::ExtendedSessionOwner>(){owner.stop_jetpack();}
            return;
        }
        let split_peer_witness=native_split::partner_scene_witness(world,&play);
        let split_spawn_witness=native_split::partner_spawn_witness(world,&play);
        let split_peer_ready=split_peer_witness.is_some();
        let Some((mut input, dt)) = play.queued.take() else {
            play.audio_pending_held=false;play.revoke_jetpack_input();
            if let Some(mut owner)=world.get_resource_mut::<global_extended_owner::ExtendedSessionOwner>(){owner.stop_jetpack();}
            return;
        };
        world.resource_scope(|world, mut pilot: Mut<Pilot>| {
            world.resource_scope(|world, mut stream: Mut<GlobalStreamRender>| {
                let fleet_pair=world.get_resource::<native_fleet::NativeFleetFrame>().zip(world.get_resource::<fleet::Fleet>());
                let seated=fleet_pair.is_some_and(|(gate,fleet)|gate.owns_seat(&play,fleet));
                // Actual Host physical seat owns the input even while waiting
                // on the V6 peer or while a fault prevents vehicle movement.
                if let Some((gate,fleet))=fleet_pair {
                    if let Err(e)=native_fleet::sync_host_seat(&mut play,gate,fleet){play.fatal_visual=true;play.status=format!("Host-Fahrersitz: {e}");input.simulation_paused=true;}
                }
                let station_solo=play.bridge.station_solo_world().is_some();
                let selected_combined=play.bridge.hd_combined_network_terms().is_some();
                let station=selected_station_body_world(&play.bridge).is_some();
                if station_solo{
                    let NativeSessionPlay{controls,bridge,..}=&mut *play;
                    if let Err(e)=controls.set_station_solo_seated(bridge,seated){play.fatal_visual=true;play.status=format!("Station-Sitz: {e}");return;}
                }
                if seated{input.local=RuntimeInput{controls_enabled:false,..default()};play.audio_pending_held=false;}
                // Development host shares its ONE local decor/support query.
                // Never route a remote ray outside the proven near scene. The
                // final multiplayer streamer must certify both observers.
                let selected_hd_network=play.bridge.hd_network_scene_selection().is_some();
                let independent_peer_movement=hd_remote_movement&&selected_hd_network;
                if !selected_combined&&!independent_peer_movement&&play.controls.hud(&play.bridge).ok().and_then(|h|h.authoritative_remote_pose)
                    .is_some_and(|p| arc(p.direction,pilot.dir) > 10.) {
                    input.simulation_paused = true;
                    play.status = "Entwicklungs-Session: Gast ausserhalb der bestaetigten Nahregion; erneut verbinden.".into();
                }
                let selected_hd=play.normal_tree_tag.is_some();
                let hd_view=selected_hd_view(&play,&pilot,&stream,world.get_resource::<GlobalDecorBridge>(),
                    world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>());
                // Recheck the exact input-stage witness under the same current
                // world/frame, active Earth row, object/decor prefix and parked
                // body. This lease permits only this selected Solo foot tick;
                // it does not mark the published snow current or unlock menus.
                let parked=if station&&(!seated||selected_combined){native_fleet::NativeFleetBodyRead::current_for_dispatch(world,&play,&pilot,&stream).ok().filter(|r|r.matches(&play.bridge))}else{None};
                let pending_visual_authority=queued_pending.is_some()&&queued_pending==play.snow_motion_stamp
                    &&queued_pending.is_some_and(|(foot,_)|play.bridge.extended_world_identity()==Some(foot.world))
                    &&play.bridge.extended_active_frame().is_none()&&play.bridge.confirmed_world_time().is_some()
                    &&!input.simulation_paused&&input.local.controls_enabled&&!input.local.shop_open&&input.local.shop.is_none()&&!seated
                    &&pending_snow_motion_stamp_current(&play,&pilot,&stream,world.get_resource::<GlobalDecorBridge>(),
                        world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>(),world.get_resource::<fleet::Fleet>())
                    &&native_loading::pending_snow_motion_pair(world,&play,&pilot,&stream)&&parked.is_some();
                play.audio_pending_interval=pending_visual_authority;
                if queued_pending.is_some()&&!pending_visual_authority {
                    input.simulation_paused=true;input.local=RuntimeInput{controls_enabled:false,..default()};
                    play.audio_pending_held=false;
                }
                if pending_visual_authority {
                    // Full normal rate movement/time is independent of the
                    // pending visual shell. After bounded coalescing, withhold
                    // only new held heat so exact asynchronous rows can
                    // converge; already accepted configured effects are not
                    // cancelled or replayed. Never fabricate a ready row.
                    let source=play.bridge.source_sequence().expect("validated pending source");
                    // A real independently acknowledged GPU page may reset
                    // only the existing pending visual debt. Its old CPU
                    // row remains dirty; the same exact physical pending
                    // pair, stationary scene and canonical dispatch gates
                    // above still must pass. Never make snow_ready true.
                    let gpu_current=if gpu_cpu_lease_enabled(){
                        forest_snow_heightfield_pilot::work_leases(world).into_iter().flatten().any(|lease|{
                            let id=lease.chunk;
                            lease.source==source&&lease.frontier==play.pending.frontier(id)
                                &&play.bridge.scene_world_identity()==Some(lease.world)
                                &&stream.state().grid().cell_for(pilot.dir)==Some(id)
                                &&stream.active_request(id)==Some(lease.request)
                                &&stream.active_entities(id).is_some_and(|x|x.0==lease.parent)
                                &&world.get::<Mesh3d>(lease.parent).is_some_and(|m|m.0.id()==lease.earth_mesh)
                                &&world.get_resource::<GlobeSnow>().is_some_and(|snow|
                                    snow.async_snow.epoch()==lease.epoch&&snow.cpu_heightfield_leases.iter().flatten().any(|p|
                                        p.active&&p.same_row(lease.world,lease.epoch,id,lease.parent,lease.request))
                                    &&!snow.async_snow.has_open_edge(id))
                                &&stream.staged_request(id).is_none()
                                &&streaming::ChunkEdge::ALL.into_iter().all(|edge|{
                                    stream.state().grid().neighbor(id,edge).is_some_and(|peer|
                                        !play.pending.contains(&peer)&&stream.active_request(peer).is_some_and(|r|
                                            lease.request.compatible_edge(r,stream.state().grid(),edge))
                                        &&world.get_resource::<GlobeSnow>().is_some_and(|snow|!snow.async_snow.has_open_edge(peer)))
                                })
                                &&play.heightfield_journal.as_ref().is_some_and(|j|
                                    j.covers_region(lease.lane,lease.journal_generation,lease.oldest_source,source))
                                &&play.bridge.surface().is_some_and(|f|global_snow_heightfield::SnowHeightfieldRect::canonical_chunk(lease.request.spec,f.face_resolution()).ok()==Some(lease.rect)
                                    &&global_snow_heightfield::certify_live_pilot_boundary(lease.rect,f).is_ok())
                        })
                    }else{false};
                    if gpu_current{play.pending_visual_heat_debt=PendingVisualHeatDebt::default();}
                    // On the architecture candidate, precisely the same proven
                    // physical tick can proceed while a *genuinely installed*
                    // monotone local cut keeps advancing. A missed window
                    // returns to the bounded old gate, never to fake readiness.
                    let making_progress=forest_snow_schedule::progressive_enabled()
                        &&SnowScheduler::live_optical_progress(world,&play,&stream,&pilot);
                    let allow_heat=play.pending_visual_heat_debt.admit_frame(source,dt)||making_progress;
                    if !allow_heat {input.local.heat_held=false;}
                }
                let stationary_clear=normal_body_current(&play,&pilot,&stream,world.get_resource::<GlobalDecorBridge>(),
                    world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>(),
                    world.get_resource::<native_fleet::NativeFleetFrame>(),world.get_resource::<fleet::Fleet>(),
                    world.get_resource::<global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>(),world.get_resource::<native_fleet::NativeFleetOriginals>());
                let stationary_clear=(stationary_clear||pending_visual_authority)&&(!station||seated&&!selected_combined||parked.is_some());
                if selected_hd&&!stationary_clear{
                    play.audio_pending_held=false;play.audio_pending_interval=false;
                    // The preceding actual scene proof is mandatory for the
                    // starting body too, not only for a later moved candidate.
                    if world.get_resource::<VerifiedOwnerTreeBank>().and_then(VerifiedOwnerTreeBank::profile_tag)!=play.normal_tree_tag{
                        play.fatal_visual=true;play.status="HD-Baumbank geaendert; expliziten Paket-/Sitzungsneustart erforderlich.".into();
                    }else if play.status.is_empty(){play.status="HD-Weltaufbau: aktueller Koerperkontakt noch nicht bestaetigt.".into();}
                    input.simulation_paused=true;
                    let NativeSessionPlay{controls,bridge,..}=&mut *play;
                    let _=controls.invalidate_configured_scene(bridge);
                }else if selected_hd&&play.status.starts_with("HD-Weltaufbau:"){play.status.clear();}
                let scene_before=native_split::primary_scene_ready(&play.bridge,&stream)&&world.resource::<WorldView>().center.is_some()&&play.scene_snow_usable()
                    && play.object_scene_frame==Some(pilot.frame)&&play.object_stamp.is_some()
                    && play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())==play.object_stamp
                    && play.bridge.guest_session()==play.object_guest_session&&!play.fatal_visual&&stationary_clear&&combined_current;
                // Same exclusive canonical frame; no motion/heat/resource charge
                // can race the original hinge + physical state publication.
                if door_offer&&selected_hd&&!selected_hd_network&&!seated&&scene_before&&!input.simulation_paused
                    &&input.local.controls_enabled&&!input.local.shop_open{
                    match native_doors::toggle(world,&play,pilot.frame,contacts){
                        Ok(true)=>{input.simulation_paused=true;input.local=RuntimeInput{controls_enabled:false,..default()};
                            play.revoke_jetpack_input();if play.status.starts_with("Tuer:"){play.status.clear();}}
                        Ok(false)=>{},Err(e)=>play.status=format!("Tuer: {e}"),
                    }
                }
                // Selected HD Host waits with its one real authority and
                // current source intact while the actual original near
                // scene/stance is unavailable. Never process a new peer
                // spawn or action through an absent/stale scene query.
                if selected_hd_network&&play.bridge.role()==SessionRole::Host&&(!scene_before||hd_network_plan.is_none()){
                    play.revoke_jetpack_input();
                    if let Some(mut owner)=world.get_resource_mut::<global_extended_owner::ExtendedSessionOwner>(){owner.stop_jetpack();}
                    let NativeSessionPlay{controls,bridge,..}=&mut *play;
                    let _=controls.invalidate_configured_scene(bridge);
                    return;
                }
                // A missing current combined Guest geometry may still poll
                // authenticated bootstrap/recovery, never send stale input.
                if selected_combined&&(!scene_before||!combined_dynamic_current){
                    // A valid closed static Host route may still poll/settle
                    // the actual authenticated peer while dynamic original
                    // geometry catches up. No motion, optical action, shop
                    // or time from unverified physical rows in that frame.
                    input.simulation_paused=true;input.local=RuntimeInput{controls_enabled:false,..default()};
                    play.revoke_jetpack_input();
                    if let Some(mut owner)=world.get_resource_mut::<global_extended_owner::ExtendedSessionOwner>(){owner.stop_jetpack();}
                    let NativeSessionPlay{controls,bridge,..}=&mut *play;
                    let _=controls.invalidate_configured_scene(bridge);
                }
                let ready_for_audio=!seated&&!play.bridge.hd_network_quarantined()&&native_audio::ready_before_dispatch(world,&play,&pilot,&stream,input,pending_visual_authority);
                let selected_jetpack=play.bridge.jetpack_solo_selected()||play.bridge.hd_combined_host_jetpack_selected();
                if selected_jetpack&&!scene_before {
                    // A visual-only foot continuation never claims paid
                    // Jetpack controls. Real lost physical proof still pauses.
                    if !pending_visual_authority {input.simulation_paused=true;input.local.controls_enabled=false;}
                    play.revoke_jetpack_input();
                }
                // P2 submits exactly one current typed local input into the
                // existing Host authority tick below. No second update or world.
                if play.bridge.local_split_selected(){
                    let shared_menu=world.get_resource::<cozy_menu::FieldState>().is_some_and(|s|!s.is_hidden());
                    if let Err(e)=native_split::queue_current(world,&mut play,dt,scene_before&&combined_dynamic_current&&!input.simulation_paused&&!shared_menu,split_peer_ready,split_spawn_witness.is_some()){
                        play.status=format!("Local split: {e}");
                    }
                }
                // A normal admitted tick can both melt and move/look. Save
                // only the exact prior that was already admitted at its
                // starting body/frame; the ordinary authority remains strict.
                // Otherwise the first dirty frame would compare against a
                // physically superseded pre-pulse pose and drop the view.
                let prior_frame=pilot.frame;
                let prior_foot=play.bridge.runtime().movement().foot_body();
                let current_prior=if !seated{current_local_snow_motion_prior(&play,&pilot,world.get_resource::<GlobeSnow>())}else{None};
                let admitted_prior=if (scene_before||pending_visual_authority)&&!input.simulation_paused&&!input.local.shop_open{current_prior}else{None};
                // Render continuity also covers the immediate successful snow swap
                // while the independent object/physical stamp catches up.
                let pending_camera_prior=!scene_before&&current_prior.is_some();
                // Move no resource outside its existing Bevy owner scope.
                // The selected path borrows only the actual paid reserve for
                // this same scene tick; all other roles execute once with None.
                let mut trace_pulse=None;
                let mut run_tick=|world:&mut World,play:&mut NativeSessionPlay,owner:Option<&mut global_extended_owner::ExtendedSessionOwner>|->Result<ControlsTick,String>{
                    game_cpu_span!("game_confirmed_control_tick");
                    let local_offer=input.local.shop_open&&input.local.shop_allowed&&input.local.shop.is_none()
                        &&play.bridge.role()!=SessionRole::Guest&&world.get_resource::<native_book::NativeBookController>().is_some_and(|b|b.any_local_purchase_pending());
                    // Read the real terms before the selected owner supplies
                    // its potentially borrowed JetpackStep. No second owner.
                    let (ordinary_local_offer,jetpack_offer,extended_ok,jetpack_ok)=if local_offer{
                        if let Some(b)=world.get_resource::<native_book::NativeBookController>(){
                            let actual=owner.as_deref().or_else(||world.get_resource::<global_extended_owner::ExtendedSessionOwner>());
                            (b.local_purchase_pending(),b.jetpack_purchase_pending(),b.local_purchase_owner_ready(actual),
                                b.jetpack_purchase_preflight(play,actual))
                        }else{(false,false,false,false)}
                    }else{(false,false,false,false)};
                    let token=if selected_jetpack{
                        let owner=owner.ok_or("actual selected local Jetpack owner unavailable")?;
                        if seated{owner.stop_jetpack();None}else{
                            let ready=scene_before&&!input.simulation_paused&&input.local.controls_enabled&&!input.local.shop_open;
                            owner.jetpack_step(&play.bridge,ready,play.jetpack_held)?
                        }
                    }else{None};
                    if local_offer{
                        // All early station/HD/fleet/scene gates above have
                        // resolved; recheck the actual visible page, focus,
                        // owner and exact offer immediately before the single
                        // synchronous authority tick. No queued action is
                        // lost by a preceding return or simulated pause.
                        let visible_shop=world.get_resource::<cozy_menu::FieldState>().is_some_and(|s|!s.is_hidden()&&s.page==cozy_menu::Page::Shop);
                        let focused=world.query_filtered::<&Window,With<PrimaryWindow>>().single(world).is_ok_and(|w|w.focused);
                        let host_near=!(selected_hd_network&&play.bridge.role()==SessionRole::Host)
                            ||hd_view.is_some()&&hd_network_plan.is_some()&&world.contains_resource::<native_owner_trees::NativeOwnerTreeCollision>();
                        let ready=scene_before&&combined_dynamic_current&&!input.simulation_paused&&!seated&&visible_shop&&focused&&host_near;
                        input.local.shop=if ready&&ordinary_local_offer{world.get_resource_mut::<native_book::NativeBookController>()
                            .and_then(|mut b|b.take_local_purchase(play,extended_ok))}else{None};
                        // The paid Jetpack has no synthetic tool index. It
                        // keeps its real post-tick witness and sole debit;
                        // only reserve this in-flight request after the same
                        // final local scene gate as the ordinary purchase.
                        let jetpack_dispatch=ready&&jetpack_offer&&jetpack_ok&&selected_jetpack
                            &&!play.bridge.hd_network_quarantined()&&!play.bridge.station_solo_pending()
                            &&!play.bridge.station_solo_seated()&&play.bridge.runtime().movement().grounded()
                            &&!play.bridge.runtime().movement().swimming()
                            &&world.get_resource_mut::<native_book::NativeBookController>().is_some_and(|mut b|b.take_jetpack_purchase(true));
                        input.local.shop_allowed=input.local.shop.is_some()||jetpack_dispatch;
                    }
                    let scene = contacts.get(world).expect("session native scene query");
                    let view = world.resource::<WorldView>();
                    let industry=world.get_resource::<native_industry_scene::IndustryPresentation>();
                    let robots=world.get_resource::<native_robots::RobotPresentation>();
                    let hd=world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>();
                    let settings=*play.bridge.runtime().settings();
                    let role=play.bridge.role();
                    let (has_peer,waiting_spawn)=if selected_hd_network&&role==SessionRole::Host{
                        (if play.bridge.local_split_selected(){play.bridge.local_partner_binding().is_some()}
                            else{play.controls.hud(&play.bridge).ok().is_some_and(|h|h.authoritative_remote_pose.is_some())},
                            play.controls.hd_selected_host_spawn().map(|s|s.direction))
                    }else{(false,None)};
                    let NativeSessionPlay { controls, bridge, .. } = &mut *play;
                    if station_solo&&seated{
                        // Actual same world time/cooldown and one later Fleet
                        // dispatch, never a parked-foot gravity or heat tick.
                        controls.tick_station_solo_seat(bridge,&view.terrain,input.simulation_paused||!scene_before,dt)
                    }else if selected_hd_network&&role==SessionRole::Host{
                        use global_peer_movement::PeerMovementError as E;
                        use native_owner_trees::OwnerTreeFootRead as R;
                        let (identity,read)=hd_view.ok_or("actual selected HD Host near read missing")?;
                        let collision=hd.ok_or("actual selected HD Host collision missing")?;
                        let plan=hd_network_plan.as_ref().ok_or("actual selected HD Host original plan missing")?;
                        let radius=view.terrain.radius_m();
                        // Both actors remain within the actual single near
                        // publication; never turn unknown/over-budget HD
                        // geometry into Clear, or route a far peer hit.
                        let near=|p:DVec3,center:DVec3|p.try_normalize().is_some_and(|d|d.angle_between(center)*radius<=10.);
                        let sweep=|from:DVec3,to:DVec3,height:f64|->Result<bool,E>{
                            if !from.is_finite()||!to.is_finite()||!height.is_finite(){return Err(E::Simulation("invalid HD near capsule"));}
                            if !near(from,read.observer)||!near(to,read.observer){return Ok(true);}
                            let margin=native_owner_trees::curve_margin(from,to,height,&settings).ok_or(E::Simulation("invalid HD near curve bound"))?;
                            if selected_combined{
                                if !combined_dynamic_current{return Ok(true);}
                                let middle=(from+to)*0.5;
                                let up=middle.try_normalize().ok_or(E::Simulation("invalid V17 capsule axis"))?;
                                // Conservative whole swept body envelope against the exact published
                                // paid geometry. Include current parked/driver chassis for peer/spawn.
                                let padding=from.distance(to)*0.5+margin;
                                let center=middle+up*(height*0.5);
                                if industry.is_none_or(|p|p.blocks_body(center,0.30+padding,height*0.5+padding))
                                    ||robots.is_none_or(|p|p.blocks_body(center,0.30+padding,height*0.5+padding))
                                    ||parked.as_ref().is_none_or(|p|p.blocks_hd_foot_sweep(from,to,height,0.30,margin)){
                                    return Ok(true);}
                            }
                            match collision.sweep_foot(identity,read,from,to,height,0.30,margin){
                                R::Clear=>Ok(false),R::Contact|R::ConservativeBlocked=>Ok(true),
                                _=>Err(E::Simulation("actual current original HD near tree source unavailable")),
                            }
                        };
                        // Before a binding, stay near the actual proved spawn.
                        // Once connected, the verified core checks the Host
                        // candidate against the actual post-peer-step body.
                        let split_selected=bridge.local_split_selected();
                        let local=|from:DVec3,to:DVec3,height:f64|{
                            // Independent movement allows the local Host to
                            // return to the proved spawn after a disconnect.
                            // New/rejoin still requires actual near admission.
                            (!split_selected&&!independent_peer_movement&&!has_peer&&waiting_spawn.is_none_or(|center|!near(to,center)))
                                ||sweep(from,to,height).unwrap_or(true)
                        };
                        let peer=|binding:transport::SessionBinding,from:DVec3,to:DVec3,height:f64|{
                            if binding.world!=identity||binding.peer!=preview_coop::GUEST_PEER{return Err(E::InvalidBinding);}
                            sweep(from,to,height)
                        };
                        let spawn=|binding:transport::SessionBinding,foot:DVec3,height:f64|{
                            if binding.world!=identity||binding.peer!=preview_coop::GUEST_PEER{return Err(E::InvalidBinding);}
                            if !split_selected{return sweep(foot,foot,height);}
                            let Some(witness)=split_spawn_witness else{return Ok(true);};
                            if !witness.covers(binding,foot)||!combined_dynamic_current{return Ok(true);}
                            let Some(margin)=native_owner_trees::curve_margin(foot,foot,height,&settings)else{return Ok(true);};
                            let Some(up)=foot.try_normalize()else{return Ok(true);};
                            let center=foot+up*(height*0.5);
                            if industry.is_none_or(|p|p.blocks_body(center,0.30+margin,height*0.5+margin))
                                ||robots.is_none_or(|p|p.blocks_body(center,0.30+margin,height*0.5+margin))
                                ||parked.as_ref().is_none_or(|p|p.blocks_hd_foot_sweep(foot,foot,height,0.30,margin)){
                                return Ok(true);
                            }
                            Ok(collision.sweep_split_spawn(witness.tree_read(),binding,foot,height,0.30,margin).blocked())
                        };
                        if independent_peer_movement{
                            // Remote geometry is physical movement only.
                            // Unknown/over-budget original tree overlap
                            // blocks that candidate, never an optical hit.
                            let remote=|binding:transport::SessionBinding,from:DVec3,to:DVec3,height:f64|->Result<bool,E>{
                                if binding.world!=identity||binding.peer!=preview_coop::GUEST_PEER{return Err(E::InvalidBinding);}
                                let Some((_,remote))=hd_remote_read else{return Ok(true);};
                                let Some(margin)=native_owner_trees::curve_margin(from,to,height,&settings)else{return Ok(true);};
                                Ok(collision.sweep_authenticated_peer(remote,binding,from,to,height,0.30,margin).blocked())
                            };
                            // Exact current LOCAL terrain/decor publication,
                            // real post-peer pose and actual equipped reach.
                            // Use the same scoped stream as local_ready_current.
                            let near_optics=|binding:transport::SessionBinding,pose:global_peer_movement::PeerPoseSnapshot,reach:f64|{
                                if binding!=pose.binding||binding.world!=identity||binding.peer!=preview_coop::GUEST_PEER
                                    ||!reach.is_finite()||reach<=0.||!near(pose.foot_body,read.observer){return false;}
                                let Some(direction)=pose.foot_body.try_normalize()else{return false;};
                                let offset=direction.angle_between(read.observer)*radius;
                                let required=offset+reach+16.;
                                scene_before&&required.is_finite()&&world.get_resource::<GlobalDecorBridge>().is_some_and(|decor|
                                    decor.status().view==Some(read)&&decor.local_ready(read.observer,read.frame,required)
                                    &&stream.frame()==read.frame&&stream.stats().last_error.is_none()
                                    &&stream.stats().ticks==read.stream_tick&&stream.visible_earth_at(world,read.observer))
                            };
                            controls.tick_scene_with_verified_remote_peer_support(bridge,world,&scene,pilot.frame,&view.terrain,&view.layout,
                                &view.support,plan,input,dt,hd_remote_read.map(|(frontier,_)|frontier),local,remote,peer,near_optics,spawn)
                        }else if selected_combined{
                            let driver=if seated{parked.as_ref().map(|p|p as &dyn global_session_controls::HdCombinedDriverWitness)}else{None};
                            if seated&&driver.is_none(){return Err("actual V17 driver source unavailable".into());}
                            if bridge.local_split_selected(){
                                // Independent P2 original tree and actual paid-body
                                // collision witness, never a camera or guessed distance.
                                // A held/unready partner cannot advance any movement/heat.
                                let split_peer=|binding:transport::SessionBinding,from:DVec3,to:DVec3,height:f64|->Result<bool,E>{
                                    if binding.world!=identity||binding.peer!=preview_coop::GUEST_PEER{return Err(E::InvalidBinding);}
                                    let Some(witness)=split_peer_witness else{return Ok(true);};
                                    if !combined_dynamic_current||!from.is_finite()||!to.is_finite()||!height.is_finite(){return Ok(true);}
                                    let Some(margin)=native_owner_trees::curve_margin(from,to,height,&settings)else{return Ok(true);};
                                    let middle=(from+to)*0.5;
                                    let Some(up)=middle.try_normalize()else{return Ok(true);};
                                    let padding=from.distance(to)*0.5+margin;
                                    let center=middle+up*(height*0.5);
                                    if industry.is_none_or(|p|p.blocks_body(center,0.30+padding,height*0.5+padding))
                                        ||robots.is_none_or(|p|p.blocks_body(center,0.30+padding,height*0.5+padding))
                                        ||parked.as_ref().is_none_or(|p|p.blocks_hd_foot_sweep(from,to,height,0.30,margin)){
                                        return Ok(true);
                                    }
                                    Ok(collision.sweep_split_foot(witness.tree_read(),binding,from,to,height,0.30,margin).blocked())
                                };
                                let split_optics=|binding:transport::SessionBinding,pose:global_peer_movement::PeerPoseSnapshot,reach:f64|
                                    split_peer_witness.is_some_and(|w|w.covers(binding,pose,reach));
                                controls.tick_scene_with_verified_local_split(bridge,world,&scene,pilot.frame,&view.terrain,&view.layout,
                                    &view.support,plan,input,dt,driver,token,local,split_peer,split_optics,spawn)
                            }else{
                                controls.tick_scene_with_verified_combined_motion(bridge,world,&scene,pilot.frame,&view.terrain,&view.layout,
                                    &view.support,plan,input,dt,driver,token,local,peer,spawn)
                            }
                        }else{
                            controls.tick_scene_with_verified_peer_support(bridge,world,&scene,pilot.frame,&view.terrain,&view.layout,
                                &view.support,plan,input,dt,local,peer,spawn)
                        }
                    }else if selected_hd {
                        let sweep=|actor,from,to,height|{
                            if actor!=ControlObstacleActor::Local(if selected_hd_network{role}else{SessionRole::Solo}){return true;}
                            let Some((identity,read))=hd_view else{return true;};
                            let Some(collision)=hd else{return true;};
                            let Some(margin)=native_owner_trees::curve_margin(from,to,height,&settings)else{return true;};
                            // 0.30 m body capsule, real measured HD woody
                            // triangles, no double historical 0.55 m circle.
                            collision.sweep_foot(identity,read,from,to,height,0.30,margin).blocked()
                                ||station&&parked.as_ref().is_none_or(|b|b.blocks_hd_foot_sweep(from,to,height,0.30,margin))
                                ||industry.is_some_and(|p|p.blocks_ground(to,0.30))||robots.is_some_and(|p|p.blocks_ground(to,0.30))
                        };
                        if selected_jetpack{controls.tick_scene_with_sweep_jetpack(bridge,world,&scene,pilot.frame,&view.terrain,&view.support,input,dt,sweep,token)}
                        else{controls.tick_scene_with_sweep(bridge,world,&scene,pilot.frame,&view.terrain,&view.support,input,dt,sweep)}
                    }else if selected_jetpack{
                        // Non-HD selection retains the historical exact
                        // endpoint scene/support checks, now in the same
                        // existing swept movement boundary. No new collider.
                        controls.tick_scene_with_sweep_jetpack(bridge,world,&scene,pilot.frame,&view.terrain,&view.support,input,dt,
                            |actor,_,foot,_|actor!=ControlObstacleActor::Local(SessionRole::Solo)||view.woody.iter().any(|q|arc(*q,foot.normalize()) < 0.55)
                                ||industry.is_some_and(|p|p.blocks_ground(foot,0.30))||robots.is_some_and(|p|p.blocks_ground(foot,0.30)),token)
                    }else{
                        // One actual admitted heat intent frame (held input,
                        // not an invented click). Only direct Compact Solo,
                        // before its one authoritative synchronous tick.
                        if forest_perf_probe::trace_markers_enabled()&&role==SessionRole::Solo
                            &&bridge.compact_tool_only_profile().is_some()&&!bridge.local_split_selected()
                            &&bridge.surface().is_some_and(FrostSurface::is_compact)
                            &&!station_solo&&!station&&!seated&&scene_before&&!input.simulation_paused
                            &&input.local.controls_enabled&&!input.local.shop_open&&input.local.heat_held{
                            trace_pulse=forest_perf_probe::trace_input();
                        }
                        controls.tick_scene(bridge, world, &scene, pilot.frame, &view.terrain, &view.support,
                        input, dt, |foot,_| view.woody.iter().any(|q|arc(*q,foot.normalize()) < TREE_CLEARANCE_M)
                            ||industry.is_some_and(|p|p.blocks_ground(foot,BODY_CLEARANCE_M))||robots.is_some_and(|p|p.blocks_ground(foot,BODY_CLEARANCE_M)))
                    }
                };
                let tick=if selected_jetpack{
                    if !world.contains_resource::<global_extended_owner::ExtendedSessionOwner>(){Err("selected V7 Jetpack owner unavailable".into())}
                    else{world.resource_scope(|world,mut owner:Mut<global_extended_owner::ExtendedSessionOwner>|run_tick(world,&mut play,Some(&mut *owner)))}
                }else{run_tick(world,&mut play,None)};
                drop(run_tick);
                let mut camera_pose = None;
                match tick {
                    Ok(tick) => {
                        if let Some(mut owner)=world.get_resource_mut::<global_extended_owner::ExtendedSessionOwner>() {
                            if let Err(e)=owner.note_direct_receipts(&play.bridge,&tick.session) {
                                play.fatal_visual=true;play.status=format!("Erweiterte Quittungszuordnung: {e}");
                            }
                        }
                        if let Some(mut gate)=world.get_resource_mut::<native_fleet::NativeFleetFrame>() {gate.record_confirmed(&tick);}
                        native_book::accept_jetpack_shop_result(world,&mut play,&tick,scene_before&&!seated&&!input.simulation_paused&&input.local.shop_open&&input.local.shop_allowed);
                        native_book::accept_shop_result(world,&mut play,&tick);
                        native_scanner::confirmed(world, &mut play, &tick.session);
                        if let Err(e) = play.update_history(&tick, &stream, trace_pulse) {
                            play.fatal_visual = true;
                            play.status = format!("Session-Schnee: {e}");
                        } else if let Some(e) = tick.session.authority_fault.as_ref().or(tick.movement_warning.as_ref()) {
                            play.status = e.clone();
                        } else if play.status == "invalid session control input or host frame time" {
                            // A genuine subsequent successful controls/history tick
                            // supersedes this transient input error, not other notices.
                            play.status.clear();
                        }
                        if independent_peer_movement&&play.bridge.role()==SessionRole::Guest&&!play.bridge.hd_network_quarantined(){
                            native_hd_network_activation::notice_guest_remote_motion(&mut play,&tick.hud);
                        }
                        if world.contains_resource::<NativeVisualRig>() {
                            if let Some(mut wet)=world.get_resource_mut::<MeltWetness>() {
                                play.notice_session_wetness(&mut wet,&tick);
                            }
                        }
                        // A guest has NO fallback to its predicted local runtime.
                        if let Some(body) = tick.hud.confirmed_local_pose.filter(|_|!seated) {
                            if play.bridge.role() != SessionRole::Guest || play.bridge.confirmed_object_read().is_some() {
                                let foot = DVec3::from_array(body.foot_body);
                                if let Some(dir) = foot.try_normalize() {
                                    let view = world.resource::<WorldView>();
                                    let support = view.support.support_radius(&view.terrain,dir).map(|r|dir*r).unwrap_or(foot);
                                    if let Ok(frame) = LocalFrame::from_radial(support,dir) {
                                        let pose = global_coop_adapter::body_pose_camera(&body);
                                        if let Some(mut prior)=admitted_prior{
                                            // Real accepted ordinary authority body only;
                                            // do not carry a witness across an epoch/source
                                            // rollback, an authority fault or a failed tick.
                                            let epoch=world.get_resource::<GlobeSnow>().map(|snow|snow.async_snow.epoch());
                                            let now=selected_local_snow_motion_owner(&play);
                                            if tick.session.authority_fault.is_none()&&foot==play.bridge.runtime().movement().foot_body()
                                                &&now.zip(epoch).is_some_and(|(owner,epoch)|prior.matches(owner,epoch,prior_frame,prior_foot)){
                                                prior.advance(frame,foot);
                                                play.snow_motion_prior=Some(prior);
                                            }else{play.snow_motion_prior=None;}
                                        }
                                        pilot.dir = dir;
                                        pilot.heading = DVec3::from_array(body.heading);
                                        pilot.pitch = pose.forward.dot(dir).clamp(-1.,1.).asin();
                                        pilot.frame = frame;
                                        stream.set_frame(frame);
                                        // The selected paired lane publishes both actual accepted
                                        // observer directions after the same authority finalizer.
                                        // Never briefly discard a valid unchanged P2 observer here.
                                        if !play.bridge.local_split_selected(){stream.set_observers(&[dir]).expect("session sole local observer");}
                                        camera_pose = Some(Transform::from_translation(frame.body_to_local(pose.origin_body).as_vec3())
                                            .looking_to(frame.vector_to_local(pose.forward).as_vec3(),frame.vector_to_local(pose.up).as_vec3()));
                                    }
                                }
                            }
                        }
                        // One real post-dispatch read; actual audio presentation
                        // later validates the current scene and guest camera again.
                        if !play.bridge.hd_network_quarantined(){
                            if !seated {
                                native_audio::record(world,&play,&tick,input,ready_for_audio,pending_visual_authority);
                                native_visuals::record_tool(world,&play,&tick,input,pilot.frame,ready_for_audio);
                            }
                            native_configured_fx::record(world,&play,&tick,(scene_before||pending_visual_authority)&&!seated);
                            forest_road_walk_proof::record_heat_tick(world,&play,&tick,&stream);
                        }
                    }
                    Err(e) => {
                        play.audio_pending_held=false;play.audio_pending_interval=false;
                        if play.bridge.local_split_selected(){play.controls.discard_local_partner_input();}
                        native_book::reject_shop_result(world,&mut play);
                        play.status=e;
                        play.wetness_frontier=None;
                        if world.contains_resource::<NativeVisualRig>() {
                            if let Some(mut wet)=world.get_resource_mut::<MeltWetness>() { wet.clear(); }
                        }
                    }
                }
                play.guest_camera_frame=None;
                // Recheck the retained witness after even a paused tick;
                // any source/world/epoch or committed body change revokes it.
                let pending_camera_prior=pending_camera_prior&&current_local_snow_motion_prior(&play,&pilot,world.get_resource::<GlobeSnow>()).is_some();
                let mut cameras = world.query_filtered::<(&mut Transform,&mut Camera), With<GlobalCamera>>();
                if let Ok((mut transform,mut camera)) = cameras.single_mut(world) {
                    if seated {
                        // The actual Fleet control/driver view keeps this same
                        // camera and observer; never restore a stale foot pose.
                        camera.is_active=!play.fatal_visual&&play.bridge.fault().is_none()&&play.snow_ready&&(!station||scene_before);
                    } else if let Some(pose) = camera_pose {
                        *transform = pose;
                        let guest=play.bridge.role()==SessionRole::Guest;
                        if guest { play.guest_camera_frame=Some(pilot.frame); }
                        // Guest activation is delayed until PostUpdate has
                        // refreshed all presenters from this confirmed read.
                        camera.is_active=native_dispatch_camera_active(camera.is_active,guest,selected_hd,scene_before,
                            pending_camera_prior,play.fatal_visual||play.bridge.fault().is_some());
                    } else { camera.is_active = false; }
                }
            });
        });
    });
}
/// One exact finalizer after all real extended work. Guest has no mutable
/// native owner, old sessions no active frame; neither gets a fake serial.
fn finish_native_extended_frame(world:&mut World) {
    if !world.contains_resource::<NativeSessionPlay>()||!world.contains_resource::<global_extended_owner::ExtendedSessionOwner>() {return;}
    game_cpu_span!("game_extended_fleet_finish");
    // Real V6 publication after all actual Fleet/industry work, even an
    // idle/paused Host update. Never publish a parked foot while in the seat.
    if let Err(e)=native_fleet::publish_host_frame(world){if let Some(mut play)=world.get_resource_mut::<NativeSessionPlay>(){play.fatal_visual=true;play.status=format!("Host-Fahrzeugzustand: {e}");}}
    world.resource_scope(|world,mut play:Mut<NativeSessionPlay>|{
        let frame=play.bridge.extended_active_frame();
        world.resource_scope(|_,mut owner:Mut<global_extended_owner::ExtendedSessionOwner>|{
            if let Some(frame)=frame{
                if let Err(e)=owner.finish_confirmed_frame(&mut play.bridge,frame) {
                    play.fatal_visual=true;play.status=format!("Erweiterter Session-Abschluss: {e}");
                }
            }else if !play.fatal_visual{
                // Read demand may arrive during a real idle/paused Host.
                // No new frame is opened; same settled owner publication.
                let _=owner.sync_confirmed_industry_publication(&mut play.bridge);
            }
        });
    });
}
fn native_session_hud(mut hud: Single<&mut Text, With<GlobalHud>>, play: Res<NativeSessionPlay>) {
    let Ok(read) = play.controls.hud(&play.bridge) else { return; };
    let area = read.confirmed_area_m2.map_or("warte auf Host".into(), |v|format!("{v:.3} m2 frei"));
    let balance = read.confirmed_balance.map_or("nicht repliziert".into(), |v|format!("{v:.2}"));
    let tool = play.bridge.economy().map_or("Hauch (Host-Policy)", |e|e.selected().name.as_str());
    let mut text = format!("WALDPLANET E249 - ENTWICKLUNG\n{:?} / {:?} | {} | Guthaben {}\n{}\nWASD / LMB / Esc / B", read.role,read.phase,area,balance,tool);
    if play.shop {
        if let Some(e) = play.bridge.economy() {
            for (i,t) in e.tools().iter().enumerate().skip(play.shop_cursor.saturating_sub(3)).take(7) {
                text.push_str(&format!("\n{} {} - {:.2}",if i==play.shop_cursor { ">" } else { " " },t.name,t.price));
            }
        }
    }
    if !play.status.is_empty() { text.push_str(&format!("\n{}",play.status)); }
    text.push_str("\nKein automatisches Speichern; private Join-Daten nicht im HUD.");
    hud.0=text;
}
fn body_heat_aim(aim: RuntimeHeatAim, frame: LocalFrame) -> BodyHeatAim {
    BodyHeatAim {
        frame,
        origin: aim.camera.origin_body,
        forward: aim.camera.forward,
        eye_height_m: aim.floor_eye_height_m(),
    }
}
/// Exactly one queued foot simulation per native input frame. Fleet handled its
/// existing control branch and returned before queueing. World geometry is read
/// in the previous propagated presentation frame, while the actual post-movement
/// body camera from tick_dispatched is transformed into that same frame.
fn native_foot_dispatch(
    world: &mut World,
    contacts: &mut bevy::ecs::system::SystemState<SceneContactQuery>,
) {
    if !world.contains_resource::<GlobePlay>() {
        return;
    }
    world.resource_scope(|world, mut play: Mut<GlobePlay>| {
        let Some(queued) = play.queued_foot.take() else {
            return;
        };
        game_cpu_span!("game_legacy_foot_dispatch");
        world.resource_scope(|world, mut pilot: Mut<Pilot>| {
            world.resource_scope(|world, mut stream: Mut<GlobalStreamRender>| {
                let mut step = |world:&mut World,wetness:Option<&mut MeltWetness>| {
                    let scene = contacts.get(world).expect("native scene contact query");
                    let view = world.resource::<WorldView>();
                    native_foot_step(world,&scene,view,&mut play,&mut pilot,&mut stream,queued,wetness)
                };
                let camera_transform = if world.contains_resource::<NativeVisualRig>() && world.contains_resource::<MeltWetness>() {
                    world.resource_scope(|world,mut wetness:Mut<MeltWetness>|step(world,Some(&mut *wetness)))
                } else { step(world,None) };
                let mut cameras = world.query_filtered::<&mut Transform, With<GlobalCamera>>();
                if let Ok(mut camera) = cameras.single_mut(world) {
                    *camera = camera_transform;
                }
            });
        });
    });
}

fn native_foot_step(
    ecs: &World,
    scene: &SceneContactQuery,
    world: &WorldView,
    play: &mut GlobePlay,
    pilot: &mut Pilot,
    stream: &mut GlobalStreamRender,
    queued: QueuedFoot,
    mut wetness:Option<&mut MeltWetness>,
) -> Transform {
    let input = queued.input;
    let dt_s = queued.dt_s;
    let frame = pilot.frame;
    let mut ground_hit = None;
    let mut fresh_contact = None;
    let mut target = None;
    let mut fresh_object: Option<ObjectFrostContact> = None;
    let GlobePlay {
        runtime,
        frost,
        economy,
        object_marks,
        ..
    } = play;
    let tick = runtime.tick_dispatched(
        &world.terrain,
        &world.support,
        frost,
        economy,
        input,
        dt_s,
        |foot, _| world.woody.iter().any(|q| arc(*q, foot.normalize()) < 0.55),
        |frost, economy, aim| {
            let picked = resolve_heat_target(
                ecs,
                scene,
                &world.terrain,
                frost,
                economy.selected(),
                body_heat_aim(aim, frame),
                aim.snow_depth_m,
            )
            .map_err(|e| format!("Objektkontakt: {e:?}"))?;
            Ok(RuntimeResolvedTarget {
                target: picked,
                eligible: picked.eligible(),
                ground_contact: match picked {
                    HeatTarget::Ground(g) | HeatTarget::ExposedGround(g) => Some(g),
                    _ => None,
                },
            })
        },
        |frost, economy, aim, pulse| match dispatch_consumed_pulse(
            ecs,
            scene,
            &world.terrain,
            frost,
            economy,
            object_marks,
            body_heat_aim(aim, frame),
            aim.snow_depth_m,
            pulse,
        )
        .map_err(|e| format!("Auftauimpuls: {e:?}"))?
        {
            PulseOutcome::Ground(r) => Ok(RuntimeRoutedPulse::Ground(r)),
            PulseOutcome::Object(r) => Ok(RuntimeRoutedPulse::Object(r)),
            PulseOutcome::NoChange(t) => Ok(RuntimeRoutedPulse::NoChange(t)),
        },
        |_, _| {},
    );
    match tick {
        Ok(result) => {
            let global_gameplay_runtime::DispatchedRuntimeTick {
                runtime: result,
                target: picked,
                object_outcomes,
                ..
            } = result;
            target = picked;
            for o in object_outcomes {
                if o.changed {
                    if let ObjectContactOutcome::Object(hit) = o.outcome {
                        fresh_object = Some(hit);
                    }
                }
            }
            if play.foot_held && matches!(target, Some(HeatTarget::ExposedGround(_))) {
                play.exposed_ground_frames = play.exposed_ground_frames.saturating_add(1);
            }
            if let Some(shop) = result.shop {
                play.status = match shop {
                    Ok(_) => "Werkzeug ausgerüstet".into(),
                    Err(e) => e,
                };
            }
            play.grounded_distance += result.grounded_distance_m;
            ground_hit = result.heat.contact;
            play.valid_contact = input.heat_held
                && input.controls_enabled
                && !input.shop_open
                && target.is_some_and(|t| t.eligible())
                && result.heat.rejected.is_none();
            if let Some(e) = result.heat.rejected.or(result.movement_rejected) {
                play.status = e;
            }
            for receipt in result.heat.receipts {
                if receipt.delta.changed_cells > 0 {
                    play.total_receipts += 1;
                    if queued.proof && play.total_receipts == 1 {
                        println!(
                            "E247_GLOBE_BREATH_RECEIPT newly_thawed_m2={:.9} budget_m2={:.9} distance_m={:.9}",
                            receipt.delta.newly_thawed_m2,
                            receipt.pulse.budget_m2,
                            receipt.contact.distance_m
                        );
                    }
                    if let Err(e) = play.notice_delta(&receipt.delta, &stream) {
                        play.status = e;
                        play.fatal_visual = true;
                        if let Some(wet)=wetness.as_deref_mut() { wet.clear(); }
                    } else if receipt.delta.newly_thawed_m2 > 0.0 {
                        if let Some(wet)=wetness.as_deref_mut() {
                            notice_confirmed_wetness(wet,&receipt.delta,&receipt.before);
                        }
                        fresh_contact = Some(receipt.contact);
                    }
                } else {
                    play.zero_receipts += 1;
                }
            }
        }
        Err(e) => {
            play.status = e;
            play.valid_contact = false;
        }
    }
    let m = play.runtime.movement();
    // Presentation frame stays at immutable ground/floor support; actual
    // camera elevation and crouch are taken from the body-space runtime.
    pilot.dir = m.direction();
    pilot.heading = m.heading();
    pilot.pitch = m.pitch();
    pilot.distance = m.distance_m();
    let foot = world
        .support
        .support_radius(&world.terrain, pilot.dir)
        .map(|r| pilot.dir * r)
        .unwrap_or(m.foot_body());
    pilot.frame = LocalFrame::from_radial(foot, pilot.dir).unwrap();
    stream.set_frame(pilot.frame);
    stream.set_observers(&[pilot.dir]).expect("globe observer");
    let pose_body = play.runtime.camera();
    let pose = play.runtime.camera_in_frame(pilot.frame);
    let camera_transform = Transform::from_translation(pose.position.as_vec3())
        .looking_to(pose.forward.as_vec3(), pose.up.as_vec3());
    let tool = play.economy.selected();
    let index = play.economy.selected_index();
    let interval = tool.pulse_s;
    let base = f64::from(tool.reach_m);
    let eye_height = play
        .runtime
        .standing_ground_eye_height(&world.terrain, &world.support, |foot, _body| {
            world.woody.iter().any(|q| arc(*q, foot.normalize()) < 0.55)
        })
        .unwrap_or(0.0);
    let clearance =
        ((pose_body.origin_body.length() - foot.length()) as f32 - SNOW_M as f32).max(0.0);
    // Ground geometry sinks after the acknowledged pulse. Match radial address, not
    // the vertical before/after snow height; do not suppress a real accepted cue.
    let current_ground = match target {
        Some(HeatTarget::Ground(hit) | HeatTarget::ExposedGround(hit)) => Some(hit),
        _ => ground_hit,
    };
    let fresh_ground = matches!((current_ground,fresh_contact),(Some(current),Some(confirmed)) if arc(current.direction,confirmed.direction)<0.05);
    let fresh_object = matches!((target,fresh_object),(Some(HeatTarget::Object(current)),Some(confirmed)) if current.site.id==confirmed.site.id && current.site.object_point_m.distance(confirmed.site.object_point_m)<0.025);
    let fresh = fresh_ground || fresh_object;
    if fresh {
        // Presentation cue sequence only: never a ground receipt, payout
        // or object mark revision. Cues remain monotone across both routes.
        play.visual_change_sequence = play.visual_change_sequence.saturating_add(1);
        play.foot_receipt = Some(play.visual_change_sequence);
    }
    let contact = match target {
        Some(HeatTarget::Ground(hit) | HeatTarget::ExposedGround(hit)) => ToolContact::Ground {
            contact: hit,
            normal: world
                .terrain
                .sample(hit.direction)
                .map(|s| s.normal)
                .unwrap_or(hit.direction),
            snow_present: fresh_ground || play.frost.frost_at(hit.direction).is_some_and(|v| v > 0),
        },
        Some(HeatTarget::Object(hit)) => ToolContact::Object {
            // VFX/audio endpoint is the actual deformed surface, never the
            // immutable reference-space mark site used above for authority.
            point: hit.live_body_point,
            normal: hit.body_normal,
            confirmed: fresh_object
                || play
                    .object_marks
                    .coverage_at(&hit.site)
                    .is_some_and(|v| v > 0.),
        },
        Some(HeatTarget::Blocked { .. }) => {
            // Only a presentation surface query, never authorizes heat.
            match globe_tool_scene_contact(scene, frame, pose_body, base) {
                ToolContact::Blocked { surface } => ToolContact::Blocked { surface },
                _ => ToolContact::Blocked { surface: None },
            }
        }
        Some(HeatTarget::Miss) => ToolContact::Miss,
        None => ToolContact::Unavailable,
    };
    let held = play.foot_held;
    play.foot_use.advance(index, held, dt_s, interval, fresh);
    play.foot_tool = Some(ToolFrameInput {
        frame: pilot.frame,
        eye: pose_body.origin_body,
        forward: pose_body.forward,
        up: pose_body.up,
        eye_height_m: eye_height,
        clearance_m: clearance,
        controls_enabled: play.foot_controls,
        shop_open: play.shop,
        driving: false,
        held,
        trigger: play.foot_use.trigger,
        fresh_pulse: fresh,
        contact,
    });
    camera_transform
}

/// Actual native exclusive queue consumer, with real canonical terrain and a
/// real ECS triangle blocker. No GPU, no authored-contact fixture fabricated;
/// the dedicated object/roof/cap CPU gates cover their real GLB contacts.
#[test]
fn native_foot_dispatch_consumes_queue_once_and_respects_blocker() {
    let terrain = Arc::new(ForestTerrain::new(42, RADIUS).unwrap());
    let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
    let home = *layout.villages().iter().find(|h| h.is_homebase).unwrap();
    let endpoint = layout
        .roads()
        .iter()
        .find_map(|r| {
            if r.from == home.node {
                Some(r.end)
            } else if r.to == home.node {
                Some(r.start)
            } else {
                None
            }
        })
        .unwrap();
    let heading = tangent(endpoint, home.direction);
    let direction = step_dir(home.direction, heading, 10.);
    let frame =
        LocalFrame::from_radial(terrain.ground_position(direction).unwrap(), direction).unwrap();
    let heading = tangent(endpoint, direction);
    let root=fixture_asset_root();
    bind_native_asset_root(&root).expect("actual movement fixture asset root");
    let runtime = GlobalGameplayRuntime::new(
        &terrain,
        &WorldSupport::default(),
        direction,
        heading,
        -1.35,
        movement_settings(),
        SNOW_M,
    )
    .unwrap();
    let economy = ForestEconomy::load(&root, false).unwrap();
    let mut stream = GlobalStreamRender::new(
        1,
        Arc::clone(&terrain),
        streaming::StreamingSettings::default(),
        frame,
        GlobalStreamMaterials {
            earth: Handle::default(),
            water: Handle::default(),
        },
        GlobalStreamBudget::default(),
    )
    .unwrap();
    stream.set_observers(&[direction]).unwrap();
    let mut app = App::new();
    app.insert_resource(Assets::<Mesh>::default())
        .insert_resource(stream)
        .insert_resource(WorldView {
            terrain,
            layout: Arc::new(layout),
            support: WorldSupport::default(),
            center: Some(direction),
            entities: vec![],
            villages: vec![],
            woody: vec![],
        })
        .insert_resource(Pilot {
            dir: direction,
            heading,
            pitch: -1.35,
            captured: true,
            frame,
            distance: 0.,
        })
        .insert_resource(GlobePlay {
            runtime,
            frost: FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap(),
            economy,
            object_marks: GlobalObjectMarks::default(),
            last_vehicle_witness: None,
            queued_foot: None,
            object_scene_frame: Some(frame),
            visual_change_sequence: 0,
            exposed_ground_frames: 0,
            coverage: None,
            pending: SnowDirtyQueue::default(),
            snow_ready: true,
            revision: 0,
            total_receipts: 0,
            zero_receipts: 0,
            grounded_distance: 0.,
            valid_contact: false,
            foot_tool: None,
            foot_use: ToolUse::default(),
            foot_controls: true,
            foot_held: false,
            foot_receipt: None,
            shop: false,
            shop_cursor: 0,
            status: String::new(),
            fatal_visual: false,
            root,
        })
        .add_systems(Update, native_foot_dispatch);
    app.world_mut().spawn((GlobalCamera, Transform::default()));
    let queue = |app: &mut App, heat: bool| {
        let mut p = app.world_mut().resource_mut::<GlobePlay>();
        p.foot_controls = true;
        p.foot_held = heat;
        p.foot_receipt = None;
        p.queued_foot = Some(QueuedFoot {
            input: RuntimeInput {
                movement: MovementInput {
                    crouch: true,
                    ..default()
                },
                heat_held: heat,
                ..default()
            },
            dt_s: 0.2,
            proof: false,
        });
    };
    queue(&mut app, false);
    app.update();
    let frame = app.world().resource::<Pilot>().frame;
    let camera = app.world().resource::<GlobePlay>().runtime.camera();
    let at = frame
        .body_to_local(camera.origin_body + camera.forward * 0.12)
        .as_vec3();
    let tr = Transform::from_translation(at);
    let mesh = app
        .world_mut()
        .resource_mut::<Assets<Mesh>>()
        .add(Mesh::from(Cuboid::new(0.10, 0.10, 0.10)));
    let blocker = app
        .world_mut()
        .spawn((
            Mesh3d(mesh),
            tr,
            GlobalTransform::from(tr),
            InheritedVisibility::VISIBLE,
            Visibility::Visible,
            SceneContactTag::SolidBlocker,
        ))
        .id();
    queue(&mut app, true);
    app.update();
    {
        let p = app.world().resource::<GlobePlay>();
        assert!(p.queued_foot.is_none());
        assert_eq!(p.economy.area(), 0.);
        assert!(p.object_marks.snapshot().entries.is_empty());
        assert!(matches!(
            p.foot_tool.unwrap().contact,
            ToolContact::Blocked { .. }
        ));
    }
    app.world_mut().despawn(blocker);
    for _ in 0..15 {
        queue(&mut app, true);
        app.update();
        let p = app.world().resource::<GlobePlay>();
        if p.economy.area() > 0. {
            break;
        }
    }
    let area = app.world().resource::<GlobePlay>().economy.area();
    assert!(area > 0.009, "actual ground pulse expected: {area}");
    let seq = app.world().resource::<GlobePlay>().visual_change_sequence;
    assert!(seq > 0);
    // No queue means no movement, cadence consumption or ground/object update.
    app.update();
    assert_eq!(
        app.world().resource::<GlobePlay>().economy.area().to_bits(),
        area.to_bits()
    );
    assert_eq!(
        app.world().resource::<GlobePlay>().visual_change_sequence,
        seq
    );
    for _ in 0..12 {
        queue(&mut app, true);
        app.update();
    }
    let p = app.world().resource::<GlobePlay>();
    assert_eq!(p.economy.area().to_bits(), area.to_bits());
    assert!(p.zero_receipts > 0 || p.exposed_ground_frames > 0);
    assert!(p.object_marks.snapshot().entries.is_empty());
    assert!(!p.fatal_visual);
    println!(
        "E245_NATIVE_FOOT_DISPATCH paid_m2={area:.9} visual_seq={seq} blocker=true queue_once=true repeat_no_pay=true object_marks=0"
    );
    // Real vehicle-style disc witness, synchronous render notice; no extra pay.
    app.world_mut()
        .resource_scope(|ecs, stream: Mut<GlobalStreamRender>| {
            let mut p = ecs.resource_mut::<GlobePlay>();
            let direction = -p.runtime.movement().direction();
            let (delta, before) = p
                .frost
                .apply_budgeted_disc_with_before(direction, 0.4, 0.08)
                .unwrap();
            assert!(delta.changed_cells > 0);
            let revision = p.revision;
            let mut corrupt = delta.clone();
            corrupt.changed_cells += 1;
            assert!(p.notice_vehicle_delta(&corrupt, &before, &stream).is_err());
            assert_eq!(p.revision, revision);
            assert!(p.last_vehicle_witness.is_none());
            p.notice_vehicle_delta(&delta, &before, &stream).unwrap();
            assert_eq!(p.revision, revision + 1);
            let (exact, old) = p.last_vehicle_witness.as_ref().unwrap();
            assert_eq!(exact, &delta);
            let key = delta.changed_tiles[0].key;
            let edge = p.frost.tile_edge();
            let c = thaw::FrostCell {
                face: key.face,
                x: key.x * edge,
                y: key.y * edge,
            };
            assert_eq!(old.frost_cell(c), before.frost_cell(c));
            assert_eq!(p.economy.area().to_bits(), area.to_bits());
            println!(
                "E245_NATIVE_VEHICLE_WITNESS fresh=true malformed_rejected=true no_extra_pay=true"
            );
        });
}

struct GloboParts<'a> {
    runtime: &'a mut GlobalGameplayRuntime,
    frost: &'a mut FrostSurface,
    economy: &'a mut ForestEconomy,
}
fn close_global_tool_view(mut view: Single<&mut Projection, With<GlobalCamera>>) {
    if let Projection::Perspective(lens) = &mut **view {
        lens.near = 0.04;
        lens.near_clip_plane.w = -lens.near;
    }
}
fn globe_tool_view(
    play: Res<GlobePlay>,
    pilot: Res<Pilot>,
    mut tracking: ResMut<GlobalToolFrame>,
    mut view: ResMut<ToolView>,
    complete: Option<Res<CompletePreview>>,
) {
    // Missing frame data (driving, blocked readiness) must hide the held tool,
    // rather than keep a stale world-space endpoint or activation.
    let mut input = play.foot_tool.unwrap_or_else(|| {
        let p = play.runtime.camera();
        ToolFrameInput {
            frame: pilot.frame,
            eye: p.origin_body,
            forward: p.forward,
            up: p.up,
            eye_height_m: 0.0,
            clearance_m: 0.0,
            controls_enabled: false,
            shop_open: play.shop,
            driving: true,
            held: false,
            trigger: false,
            fresh_pulse: false,
            contact: ToolContact::Unavailable,
        }
    });
    if play.runtime.movement().swimming()
        || complete.as_deref().is_some_and(|p| p.third_person || p.fleet_owns_input)
    {
        input.driving = true;
        input.controls_enabled = false;
        input.held = false;
        input.fresh_pulse = false;
    }
    let _ =
        global_tool_presentation::submit_tool_view(&mut tracking, &mut view, &play.economy, input);
}
fn globe_tool_scene_contact(
    scene: &SceneContactQuery,
    frame: LocalFrame,
    pose: CameraPose,
    range: f64,
) -> ToolContact {
    let Some(ray) = AimRay::new(
        frame.body_to_local(pose.origin_body).as_vec3(),
        frame.vector_to_local(pose.forward).as_vec3(),
        range as f32,
    ) else {
        return ToolContact::Unavailable;
    };
    match scene.collect_with_surfaces(ray) {
        Ok(hits) => {
            let Some(hit) = hits
                .into_iter()
                .min_by(|a, b| a.hit.distance_m.total_cmp(&b.hit.distance_m))
            else {
                return ToolContact::Miss;
            };
            ToolContact::Blocked {
                surface: hit.surface.map(|(point, normal)| {
                    (
                        frame.local_to_body(point.as_dvec3()),
                        frame.local_to_body(normal.as_dvec3()) - frame.origin_body(),
                    )
                }),
            }
        }
        Err(_) => ToolContact::Unavailable,
    }
}
fn split_play(play: &mut GlobePlay) -> GloboParts<'_> {
    GloboParts {
        runtime: &mut play.runtime,
        frost: &mut play.frost,
        economy: &mut play.economy,
    }
}
fn sphere_blocker(
    scene: &SceneContactQuery,
    frame: LocalFrame,
    pose: CameraPose,
    range: f64,
) -> Option<f64> {
    let Some(ray) = AimRay::new(
        frame.body_to_local(pose.origin_body).as_vec3(),
        frame.vector_to_local(pose.forward).as_vec3(),
        range as f32,
    ) else {
        return Some(0.);
    };
    // Any actual authored solid/frost in front of the earth stops the ray.
    // Roof/canopy local thaw is not implemented here, so do not award ground
    // money on their far side. Query errors fail closed.
    match scene.collect(ray) {
        Ok(hits) => hits
            .into_iter()
            .map(|h| f64::from(h.distance_m))
            .reduce(f64::min),
        Err(_) => Some(0.),
    }
}
fn try_move(world: &WorldView, pilot: &mut Pilot, heading: DVec3, metres: f64) -> bool {
    let next = step_dir(pilot.dir, heading, metres);
    let Some(foot) = world.support.walkable_ground(&world.terrain, next) else {
        return false;
    };
    let old = world
        .support
        .support_radius(&world.terrain, pilot.dir)
        .unwrap_or_else(||world.terrain.radius_m());
    if (foot.length() - old).abs() > 0.28 || world.woody.iter().any(|q| arc(*q, next) < 0.55) {
        return false;
    }
    pilot.heading = tangent(pilot.heading, next);
    pilot.dir = next;
    pilot.distance += metres;
    true
}
fn vegetation_stem(k: VegetationKind, id: u64) -> &'static str {
    match k {
        VegetationKind::Conifer => {
            if id % 2 == 0 {
                "conifers/pine_a"
            } else {
                "conifers/pine_b"
            }
        }
        VegetationKind::Broadleaf => "trees/broadleaf_canopy",
        VegetationKind::Birch => {
            if id % 2 == 0 {
                "trees/birch_a"
            } else {
                "trees/birch_b"
            }
        }
        VegetationKind::Understory => "shrub-flower/fern",
        VegetationKind::Deadwood => "rocks-deadwood/fallen_log",
        VegetationKind::Meadow => "groundcover/models/grass_a",
        VegetationKind::ShorePlant => "groundcover/models/coastal_reed",
        VegetationKind::FlowerMeadow => "shrub-flower/plant_flowering",
        VegetationKind::Alpine => "groundcover/models/alpine_cushion_a",
        VegetationKind::Tundra => "groundcover/models/lichen_mat_a",
        VegetationKind::Arid => "groundcover/models/dry_tuft",
        VegetationKind::AridRock => "desert/sandstone_arch",
    }
}
fn scene(assets: &AssetServer, path: String) -> WorldAssetRoot {
    global_material_review::trace(&path);
    WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path)))
}
// A radial base can leave the downhill blades in midair. Rotate the intact
// clump around its original anchor. Use the fixed sampler, never the active
// render LOD, so reloading the same patch cannot change its orientation.
fn groundcover_tilt(terrain: &ForestTerrain, kind: VegetationKind, dir: DVec3) -> DQuat {
    if matches!(kind, VegetationKind::Meadow | VegetationKind::ShorePlant | VegetationKind::FlowerMeadow | VegetationKind::Alpine | VegetationKind::Tundra | VegetationKind::Arid) {
        let support = terrain.sample(dir).expect("vegetation support");
        DQuat::from_rotation_arc(support.direction, support.normal)
    } else {
        DQuat::IDENTITY
    }
}

#[test]
fn groundcover_fits_the_bank_without_leaning_the_trees() {
    let terrain = ForestTerrain::new(42, RADIUS).unwrap();
    for point in [
        DVec3::new(1446.9017256407262, -10.703113103643707, -1380.8840731273206),
        DVec3::new(1542.9490385231443, -279.4715503188915, -1241.6191172360504),
    ] {
        let dir = point.normalize();
        let normal = terrain.sample(dir).unwrap().normal;
        assert!(normal.distance(dir) > 0.05);
        for kind in [VegetationKind::ShorePlant, VegetationKind::Meadow] {
            let tilt = groundcover_tilt(&terrain, kind, dir);
            assert!((tilt * dir).distance(normal) < 1e-10);
            let root = tangent(DVec3::X, dir) * 0.075;
            assert!((tilt * root).dot(normal).abs() < 1e-10);
            assert!(((tilt * root).length() - root.length()).abs() < 1e-10);
        }
        assert_eq!(
            groundcover_tilt(&terrain, VegetationKind::Birch, dir),
            DQuat::IDENTITY
        );
    }
}

fn refresh_decor(
    mut commands: Commands,
    mut world: ResMut<WorldView>,
    pilot: Res<Pilot>,
    assets: Res<AssetServer>,
    materials: Res<ViewMaterials>,
    mut painter: global_materials::Painter,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    if world
        .center
        .is_some_and(|c| arc(c, pilot.dir) < DECOR_RECENTER)
    {
        return;
    }
    let basis = PatchBasis::new(pilot.dir, world.terrain.radius_m()).unwrap();
    let local = project_patch(
        &world.layout,
        &world.terrain,
        basis,
        PatchBounds::symmetric(DECOR_RADIUS).unwrap(),
    )
    .expect("local layout from real sphere");
    painter.habitat(&local, &world.terrain);
    let mut support = WorldSupport::default();
    let mut ids = Vec::new();
    for village in &local.villages {
        let buildings = preview_world_placements::place_village(
            &world.layout,
            &world.terrain,
            village.anchor.id,
        )
        .expect("actual authored placements");
        support
            .load(&world.terrain, &buildings)
            .expect("same actual support");
        ids.push(village.anchor.id);
    }
    for e in world.entities.drain(..) {
        commands.entity(e).try_despawn();
    }
    let mut spawned = Vec::new();
    for b in support.buildings() {
        let pose = BodyPose {
            origin: b.frame.origin,
            x: b.frame.right,
            y: b.frame.up,
            z: b.frame.back,
            scale: Vec3::ONE,
        };
        let tr = pose.transform(pilot.frame);
        let stem = format!("forest/claude/{}", b.model);
        let root = commands
            .spawn((
                Name::new(format!("Global cabin {:?}", b.id)),
                scene(&assets, format!("{stem}_lod0.glb")),
                pose,
                tr,
                DoorArt(b.door_openings().collect()),
                SolidSceneRoot,
            ))
            .id();
        spawned.push(root);
        let frost = BodyPose {
            origin: b.frame.origin,
            x: b.frame.right,
            y: b.frame.up,
            z: b.frame.back,
            scale: Vec3::ONE,
        };
        spawned.push(
            commands
                .spawn((
                    Name::new("Authored winter shell"),
                    SolidSceneRoot,
                    scene(&assets, format!("{stem}_frost_lod0.glb")),
                    frost,
                    tr,
                ))
                .id(),
        );
        for step in &b.approach {
            let a = step.bounds;
            let c = DVec3::new(
                (a[0] + a[1]) * 0.5,
                (a[2] + a[3]) * 0.5,
                (a[4] + a[5]) * 0.5,
            );
            let pp = BodyPose {
                origin: b.frame.to_body(c),
                x: b.frame.right,
                y: b.frame.up,
                z: b.frame.back,
                scale: Vec3::ONE,
            };
            let size = Vec3::new(
                (a[1] - a[0]) as f32,
                (a[3] - a[2]) as f32,
                (a[5] - a[4]) as f32,
            );
            let tr = pp.transform(pilot.frame);
            spawned.push(
                commands
                    .spawn((
                        Mesh3d(meshes.add(global_masonry::step_mesh(size, c.as_vec3()))),
                        MeshMaterial3d(materials.step.clone()),
                        SceneContactTag::SolidBlocker,
                        pp,
                        tr,
                    ))
                    .id(),
            );
        }
    }
    world.woody.clear();
    let mut plants = local.vegetation.iter().collect::<Vec<_>>();
    let plant_count = plants.len().min(500);
    plants.sort_by(|a, b| {
        arc(a.anchor.direction, pilot.dir)
            .total_cmp(&arc(b.anchor.direction, pilot.dir))
            .then_with(|| a.anchor.id.0.cmp(&b.anchor.id.0))
    });
    for v in plants.into_iter().take(500) {
        let a = v.anchor;
        let is_tree = matches!(
            a.kind,
            VegetationKind::Conifer | VegetationKind::Broadleaf | VegetationKind::Birch
        );
        if is_tree {
            world.woody.push(a.direction);
        }
        let dir = a.direction;
        let orient = LocalFrame::from_radial(a.ground_position, dir).unwrap();
        let mut pose = BodyPose::from_frame(orient);
        let (si, co) = a.yaw_radians.sin_cos();
        let x = pose.x * co - pose.z * si;
        let z = pose.x * si + pose.z * co;
        let tilt = groundcover_tilt(&world.terrain, a.kind, dir);
        pose.x = tilt * x;
        pose.y = tilt * pose.y;
        pose.z = tilt * z;
        pose.scale = Vec3::splat(a.scale_hint as f32);
        let distance = arc(dir, pilot.dir);
        let lod = if distance < 16. {
            0
        } else if distance < 45. {
            1
        } else {
            2
        };
        let path = format!(
            "forest/nature/{}_lod{lod}.glb",
            vegetation_stem(a.kind, a.id.0)
        );
        let tr = pose.transform(pilot.frame);
        spawned.push(
            commands
                .spawn((
                    Name::new(format!("Native vegetation {}", a.id.0)),
                    SolidSceneRoot,
                    scene(&assets, path),
                    pose,
                    tr,
                ))
                .id(),
        );
    }
    let frame = pilot.frame;
    if let Some(mut mesh) =
        preview_global_roads::road_mesh(&world.terrain, &world.layout, &local, frame)
    {
        let road = painter.road(&mut mesh, frame);
        let pose = BodyPose::from_frame(frame);
        let tr = pose.transform(frame);
        spawned.push(
            commands
                .spawn((
                    Name::new("Actual spherical fieldway corridors"),
                    SceneContactTag::Ignore,
                    bevy::light::NotShadowCaster,
                    Mesh3d(meshes.add(mesh)),
                    road,
                    pose,
                    tr,
                ))
                .id(),
        );
    }
    println!(
        "E244_NATIVE_DECOR villages={} homes_and_outbuildings={} vegetation={} roads={} source_cells={}",
        ids.len(),
        support.buildings().count(),
        plant_count,
        local.roads.len(),
        local.source_cells.len()
    );
    world.support = support;
    world.villages = ids;
    world.entities = spawned;
    world.center = Some(pilot.dir);
}
fn rebase_decor(
    pilot: Res<Pilot>,
    mut objects: Query<(&BodyPose, &mut Transform), Without<GlobalCamera>>,
) {
    for (pose, mut tr) in &mut objects {
        *tr = pose.transform(pilot.frame);
    }
}
fn open_doors(
    mut commands: Commands,
    roots: Query<(Entity, &DoorArt)>,
    children: Query<&Children>,
    mut doors: Query<(&Name, &mut Transform), Without<Opened>>,
) {
    for (root, art) in &roots {
        for e in children.iter_descendants(root) {
            let Ok((name, mut tr)) = doors.get_mut(e) else {
                continue;
            };
            if let Some(d) = art.0.iter().find(|d| d.name == name.as_str()) {
                tr.rotation = Quat::from_rotation_y(d.degrees.to_radians());
                commands.entity(e).insert(Opened);
            }
        }
    }
}
fn setup_globe_gameplay(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut clips: ResMut<Assets<pcm::PcmClip>>,
    mut play: Option<ResMut<GlobePlay>>,
    complete_preview: Option<Res<CompletePreview>>,
    book: Option<Res<native_book::NativeBookController>>,
) {
    commands.insert_resource(GlobeSnow {
        material: materials.add(StandardMaterial {
            base_color: Color::WHITE,
            alpha_mode: AlphaMode::Opaque,
            perceptual_roughness: 0.88,
            reflectance: 0.18,
            ..default()
        }),
        resident: BTreeMap::new(),staged:BTreeMap::new(),staged_dirty:BTreeSet::new(),active_refinement:BTreeMap::new(),staged_refinement:BTreeMap::new(),completed_refinement:BTreeMap::new(),frost_owner:None,async_snow:SnowAsync::default(),schedule:SnowScheduler::default(),active_group_cancel:None,cpu_heightfield_leases:[None;2],
    });
    commands.insert_resource(NativeObjectVisuals {
        caps: GlobalVegetationCaps::default(),
        buildings: Default::default(),
        icicles: Default::default(),
        snow_material: global_vegetation_caps::snow_material(&assets, &mut materials),
        last_error: None,
        last_counts: (0, 0, 0, 0),
    });
    if let Some(play) = play.as_deref_mut() {
        match GlobalAudioCues::load_originals(&play.root, &mut clips) {
            Ok(cues) => commands.insert_resource(cues),
            Err(e) => { play.status = format!("Audio: {e}"); }
        }
    }
    if complete_preview.is_some() { return; }
    let mut cross = Node::default();
    cross.position_type = PositionType::Absolute;
    cross.left = percent(50.);
    cross.top = percent(50.);
    cross.width = px(4.);
    cross.height = px(4.);
    cross.border_radius = BorderRadius::all(px(2.));
    commands.spawn((cross, GlobeCrosshair, BackgroundColor(Color::srgba(0.13,0.24,0.22,0.8)),
        if book.is_some(){Visibility::Hidden}else{Visibility::Inherited}));
}

/// Imported scene meshes, e.g. newly instantiated cabin, roof and tree
/// descendants, are actual contact blockers. Only the terrain owns the
/// canonical globe thaw ledger; do not hit through another rendered surface.
fn mark_solid_meshes(
    mut commands: Commands,
    new_meshes: Query<
        Entity,
        (
            With<Mesh3d>,
            Without<SceneContactTag>,
            Without<GlobalStreamChunkPart>,
        ),
    >,
    parents: Query<&ChildOf>,
    roots: Query<(), With<SolidSceneRoot>>,
) {
    for e in &new_meshes {
        let mut current = e;
        for _ in 0..64 {
            if roots.get(current).is_ok() {
                commands.entity(e).insert(SceneContactTag::SolidBlocker);
                break;
            }
            let Ok(parent) = parents.get(current) else {
                break;
            };
            current = parent.parent();
        }
    }
}

fn drop_snow(commands: &mut Commands, meshes: &mut Assets<Mesh>, resident: SnowResident) {
    if let Some((entity, mesh)) = resident.part {
        commands.entity(entity).try_despawn();
        meshes.remove(mesh.id());
    }
}

/// Install an additional opaque shell only from the actual resident earth
/// request. Rebase is inherited from its parent, so there is no vertex rebuild
/// or canonical state change for camera motion alone.
/// Source replacement is a different Frost owner, not a local melt. The
/// active/hidden pair must not retain old pixels across a reconnect, world
/// capability change or rollback. Existing monotone source/area read is used
/// only for invalidation, never as a replacement for actual dirty receipts.
#[derive(Clone,Copy)]
enum SnowFrostOwner{
    Legacy{revision:u64},
    Native{frontier:SessionWetnessFrontier,extended:Option<replica::WorldIdentity>},
}
impl SnowFrostOwner{
    fn replaces(self,old:Self)->bool{match (self,old){
        (Self::Legacy{revision:a},Self::Legacy{revision:b})=>a<b,
        (Self::Native{frontier:a,extended:x},Self::Native{frontier:b,extended:y})=>x!=y||a.replaces(b),
        _=>true,
    }}
}
struct SnowSyncRead<'a> {
    frost: &'a FrostSurface,
    pending: &'a mut SnowDirtyQueue,
    trace_snow: Option<&'a mut Option<TraceSnowPending>>,
    coverage: Option<&'a BTreeSet<ChunkId>>,
    camera: Option<CameraPose>,
    reach: Option<f64>,
    // Priority only. A second actual selected local pose cannot affect
    // canonical thaw, hit acceptance, payment or shell ownership.
    partner_camera:Option<(CameraPose,f64)>,
    partner_direction:Option<DVec3>,
    status: &'a mut String,
    fatal_visual: &'a mut bool,
    snow_ready: &'a mut bool,
    snow_exact_ready:Option<&'a mut bool>,
    simple_visual_allowed:bool,
    local_resident_ready: Option<&'a mut bool>,
    strict_session: bool,
    allow_active_seam_pair:bool,
    owner:SnowFrostOwner,
    cut_context:Option<SnowCutContext>,
}
/// One original exact Frost-shell build for both active updates and hidden
/// next-LOD requests. No copied/reconstructed frost ledger or second mesh recipe.
fn build_snow_candidate(stream:&GlobalStreamRender,world:&WorldView,play:&SnowSyncRead<'_>,id:ChunkId,request:ChunkMeshRequest,
    prior:Option<&SnowResident>, retry:&mut PendingSnowRefinement)->Result<SnowCandidate,String>{
    let prior_refined=prior.filter(|r|r.request==request).map(|r|r.refined_original.as_slice()).unwrap_or_default();
    build_snow_candidate_cpu(
        stream.state().grid(),stream.terrain(),&world.layout,world.terrain.radius_m(),play.frost,
        play.coverage.is_none(),play.camera.zip(play.reach),play.partner_camera,
        play.pending.frontier(id),id,request,prior_refined,&mut retry.cache,None,&mut SnowSeamBuild::default(),
        play.simple_visual_allowed,&mut retry.simple_visual,None,
    )
}
/// Same existing exact recipe for sync and detached Compact jobs. Only
/// immutable domain inputs: no ECS, current game Assets, dirty queues or authority access.
/// The explicit overflow probe creates only bounded private CPU Assets inside the same worker.
fn build_snow_candidate_cpu(
    grid:streaming::ChunkGrid,terrain:&ForestTerrain,layout:&ForestLayout,layout_radius_m:f64,frost:&FrostSurface,
    exact_geometry:bool,camera:Option<(CameraPose,f64)>,partner_camera:Option<(CameraPose,f64)>,
    local_frontier:u64,id:ChunkId,request:ChunkMeshRequest,prior_refined:&[usize],
    cache:&mut ExactRefinementCache,
    page_diagnostic:Option<forest_snow_pages::SnowPageKey>,
    seam:&mut SnowSeamBuild,
    simple_allowed:bool,simple_visual:&mut bool,basis:Option<(&forest_snow_schedule::SnowBasisBank,&Arc<ForestTerrain>)>,
)->Result<SnowCandidate,String>{
    game_cpu_span!("game_snow_candidate_cpu");
    seam.needed.clear();seam.witnesses.clear();
    *simple_visual=false;
    let mut actual=ResidentFrostLookup::new(frost);
    // Explicit alternative visual path: no exact contour preparation, retry,
    // large candidate allocation or reclassification of canonical frost.
    if simple_allowed&&exact_geometry&&seam.open.is_empty()
        &&terrain.selected_planet_recipe().is_some_and(|r|r.version()==2)
        &&(!prior_refined.is_empty()||actual.intersects_chunk(grid,id)?!=Some(false)){
        let geometry=forest_snow_schedule::SnowBasisBank::geometry(terrain,grid,request.spec,basis)?;
        let plan=SnowWorkPlan::identity(geometry.earth.indices.len()/3);
        let shell=GlobalFrostShell::build_simple_bounded(&geometry,terrain,frost,SNOW_M)?;
        if !shell.simple_bounded_visual()||!shell.visual_candidate_complete()||shell.exact_candidate_complete(){
            return Err("bounded snow visual provenance missing".into());
        }
        cache.clear();*simple_visual=true;
        return finish_snow_candidate_cpu(grid,terrain,layout,layout_radius_m,frost,local_frontier,id,request,&[],
            &geometry,&plan,false,shell,None,seam);
    }
    let (geometry,plan,dirty)=prepare_snow_candidate_geometry(grid,terrain,frost,exact_geometry,camera,partner_camera,id,request,prior_refined,&mut actual,basis)?;
    let shell=if dirty {
        prepare_dirty_snow_candidate(&geometry,terrain,frost,&plan,&mut actual,cache,seam)?.build(cache)?
    }else{GlobalFrostShell::build(&geometry,terrain,frost,SNOW_M)?};
    finish_snow_candidate_cpu(grid,terrain,layout,layout_radius_m,frost,local_frontier,id,request,prior_refined,&geometry,&plan,dirty,shell,page_diagnostic,seam)
}
fn prepare_snow_candidate_geometry(
    grid:streaming::ChunkGrid,terrain:&ForestTerrain,frost:&FrostSurface,
    exact_geometry:bool,camera:Option<(CameraPose,f64)>,partner_camera:Option<(CameraPose,f64)>,
    id:ChunkId,request:ChunkMeshRequest,prior_refined:&[usize],actual:&mut ResidentFrostLookup<'_>,
    basis:Option<(&forest_snow_schedule::SnowBasisBank,&Arc<ForestTerrain>)>,
)->Result<(Arc<preview_streaming_mesh::ChunkGeometry>,SnowWorkPlan,bool),String>{
    let mut geometry=forest_snow_schedule::SnowBasisBank::geometry(terrain,grid,request.spec,basis)?;
    // The historical fleet coverage-mask route remains deliberately coarse.
    // Every actual native shell otherwise derives the refinement candidates
    // from current canonical Frost, not a lifetime list of changed keys.
    let dirty=exact_geometry&&(!prior_refined.is_empty()||actual.intersects_chunk(grid,id)?!=Some(false));
    let count = geometry.earth.indices.len() / 3;
    let plan = if dirty {
        let targets=[camera,partner_camera].map(|view|view.and_then(|(camera,reach)|
            global_heat::first_ground_contact(terrain,frost,SNOW_M,
                camera.origin_body,camera.forward,reach,None)).map(|hit|hit.direction));
        let vertices = &geometry.earth.vertices;
        let indices = &geometry.earth.indices;
        let plan = SnowWorkPlan::new(count, prior_refined, |i| {
            let t = &indices[i * 3..i * 3 + 3];
            let a = vertices[t[0] as usize].direction;
            let b = vertices[t[1] as usize].direction;
            let c = vertices[t[2] as usize].direction;
            targets.into_iter().flatten().any(|q| {
                let ab = a.cross(b);
                let bc = b.cross(c);
                let ca = c.cross(a);
                [
                    ab.dot(q) * ab.dot(c),
                    bc.dot(q) * bc.dot(a),
                    ca.dot(q) * ca.dot(b),
                ].iter().all(|x| *x >= -1e-18)
            })
        });
        if !plan.order().iter().copied().eq(0..count){
            let sorted = plan.order().iter().flat_map(|&i| indices[i*3..i*3+3].iter().copied()).collect();
            Arc::make_mut(&mut geometry).earth.indices=sorted;
        }
        plan
    } else {
        SnowWorkPlan::identity(count)
    };

    Ok((geometry,plan,dirty))
}
fn prepare_dirty_snow_candidate<'a>(geometry:&'a preview_streaming_mesh::ChunkGeometry,terrain:&'a ForestTerrain,
    frost:&'a FrostSurface,plan:&'a SnowWorkPlan,actual:&mut ResidentFrostLookup<'_>,
    cache:&mut ExactRefinementCache,seam:&SnowSeamBuild,
)->Result<global_frost_render::PreparedNativeRefinement<'a>,String>{
    let order=plan.order();
        // A dirty tile can touch two actual adjacent triangles. Select
        // both through canonical tile intersection. At outer chunk
        // edges, keep the old shared chord until exact cross-chunk
        // activation can be proven; no arbitrary crack or clear area.
        let mut edge_pairs = BTreeSet::new();
        for edge in streaming::ChunkEdge::ALL {
            if seam.open.contains(&edge){continue;}
            for pair in geometry.edge(edge).windows(2) {
                edge_pairs.insert((pair[0].min(pair[1]), pair[0].max(pair[1])));
            }
        }
        GlobalFrostShell::prepare_native_refinement(
            geometry,
            terrain,
            frost,
            SNOW_M,
            cache,
            order,
            |t| {
                // Prior exact same-source refinements get their original
                // priority and actual scalar work, even if a later local
                // candidate query exhausts its separate search budget.
                if !plan.was_refined(order[t.triangle_index])&&!actual.intersects_refinement(t)?{return Ok(None);}
                let idx =
                    &geometry.earth.indices[t.triangle_index * 3..t.triangle_index * 3 + 3];
                let preserve = std::array::from_fn(|i| {
                    let a = idx[i];
                    let b = idx[(i + 1) % 3];
                    edge_pairs.contains(&(a.min(b), a.max(b)))
                });
                Ok(Some(preserve))
            },
        )
}
fn finish_snow_candidate_cpu(
    grid:streaming::ChunkGrid,terrain:&ForestTerrain,layout:&ForestLayout,layout_radius_m:f64,frost:&FrostSurface,
    local_frontier:u64,id:ChunkId,request:ChunkMeshRequest,prior_refined:&[usize],
    geometry:&preview_streaming_mesh::ChunkGeometry,plan:&SnowWorkPlan,dirty:bool,mut shell:GlobalFrostShell,
    page_diagnostic:Option<forest_snow_pages::SnowPageKey>,seam:&mut SnowSeamBuild,
)->Result<SnowCandidate,String>{
    let order=plan.order();
    let count=geometry.earth.indices.len()/3;
    let refined_original = shell
        .refined_triangles
        .iter()
        .map(|&i| order[i])
        .collect::<Vec<_>>();
    if dirty {
        let missing_prior = SnowWorkPlan::missing_prior(prior_refined, &refined_original, count);
        let complete = shell.exact_candidate_complete();
        static LIFE_LOG:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
        let logging=*LIFE_LOG.get_or_init(||std::env::var("FOREST_LIFE_LOG").as_deref()==Ok("1"));
        // Successful dirty candidates normally build NO diagnostic string or
        // deferred-ID list. Actual incomplete/regressed candidates keep a
        // bounded informative error; detailed successful logging is opt-in.
        let detail=contour_detail_if(complete,missing_prior,logging,||{
            const SAMPLE:usize=16;
            let deferred_original=shell.deferred_exact_triangles.iter().take(SAMPLE)
                .map(|(i,reason)|(order[*i],reason)).collect::<Vec<_>>();
            format!(
                "chunk={id:?} segments={} local_frontier={} prior_count={} prior_sample={:?} requested={} exact_count={} exact_sample={:?} deferred_ids_count={} deferred_sample={:?} coarse={} unresolved_coarse={} omitted_clear={} deferred={} (neighbor {}, work {}, complexity {}, mesh {}, unknown {}, reused {}, chunk_budget_exhausted {}) vertices={} indices={} max_coarse_edge_m={:.3}",
                request.spec.segments,local_frontier,
                prior_refined.len(),&prior_refined[..prior_refined.len().min(SAMPLE)],
                shell.stats.requested_exact_refinements,
                refined_original.len(),&refined_original[..refined_original.len().min(SAMPLE)],
                shell.deferred_exact_triangles.len(),deferred_original,
                shell.stats.coarse_triangles,shell.stats.unresolved_coarse_triangles,shell.stats.omitted_clear_triangles,
                shell.stats.deferred_refinements,shell.stats.deferred_neighbour_refinements,shell.stats.deferred_work_refinements,
                shell.stats.deferred_complexity_refinements,shell.stats.deferred_mesh_refinements,shell.stats.deferred_unknown_selections,
                shell.stats.reused_refinements,shell.stats.refinement_budget_exhausted,shell.candidate_mesh_counts().0,shell.candidate_mesh_counts().1,
                shell.stats.max_coarse_edge_m
            )
        });
        if logging{info!("E247_CONTOUR_CANDIDATE complete={complete} {}",detail.as_deref().expect("explicit candidate diagnostic"));}
        // Never publish a mixed coarse/exact dirty candidate. This is
        // especially important for an initially empty refinement set or a
        // hidden next-LOD request: stable prior IDs alone are insufficient.
        // Old exact shell retains its owner while this candidate retries.
        if !complete {
            // Sorted triangle indices are the actual builder's current order.
            // Never infer an unlock from a nominal adjacent grid direction.
            for &(i,reason) in &shell.deferred_exact_triangles {
                if reason!=global_frost_render::ExactCandidateDeferral::Neighbor{continue;}
                let idx=&geometry.earth.indices[i*3..i*3+3];
                for edge in streaming::ChunkEdge::ALL {
                    if seam.open.contains(&edge){continue;}
                    if geometry.edge(edge).windows(2).any(|p|(0..3).any(|j|{
                        let (a,b)=(idx[j],idx[(j+1)%3]);(a==p[0]&&b==p[1])||(a==p[1]&&b==p[0])
                    })){seam.needed.insert(edge);}
                }
            }
            let detail=SnowDeferred{detail:detail.expect("actual incomplete contour diagnostic"),original_count:count,exact:refined_original};
            // Only a *measured* aggregate Mesh deferral can request the
            // private page diagnostic. Work/unknown/neighbor/complexity
            // failures remain the original retry path. The current native
            // pair permit is single-part and cannot authorize these pages.
            if let Some(key)=page_diagnostic.filter(|k|seam.open.is_empty()&&!k.staged&&k.id()==id&&k.request==request&&k.frontier==local_frontier&&shell.stats.deferred_mesh_refinements>0) {
                // Release the partial aggregate CPU shell before the private
                // diagnostic allocates any Page mesh. Retain the existing
                // retry cache for real monolithic recovery; no extra worker.
                drop(shell);
                let report=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||{
                let mut actual_pages=ResidentFrostLookup::new(frost);
                let mut edge_pairs=BTreeSet::new();
                for edge in &geometry.earth_edges {for pair in edge.windows(2){edge_pairs.insert((pair[0].min(pair[1]),pair[0].max(pair[1])));}}
                let page_plan=global_frost_render::ExactFrostPagePlan::new(geometry,terrain,frost,SNOW_M,order,|t|{
                    if !plan.was_refined(order[t.triangle_index])&&!actual_pages.intersects_refinement(t)?{return Ok(None);}
                    let idx=&geometry.earth.indices[t.triangle_index*3..t.triangle_index*3+3];
                    Ok(Some(std::array::from_fn(|i| edge_pairs.contains(&(idx[i].min(idx[(i+1)%3]),idx[i].max(idx[(i+1)%3]))))))
                });
                match page_plan{
                    Ok(page_plan)=>match forest_snow_pages::SnowPageAppearance::new(terrain,layout,grid,id,geometry.chunk_origin_body){
                        Ok(appearance)=>forest_snow_pages::diagnose_capacity_overflow(key,&page_plan,&appearance),
                        Err(e)=>forest_snow_pages::PageOverflowReport::failed(e),
                    },
                    Err(e)=>forest_snow_pages::PageOverflowReport::failed(e),
                }
                })).unwrap_or_else(|_|forest_snow_pages::PageOverflowReport::failed("private page diagnostic panicked; original Deferred retained"));
                return Ok(SnowCandidate::DeferredPaged(detail,report));
            }
            return Ok(SnowCandidate::Deferred(detail));
        }
        if missing_prior {
            return Err(format!("exact snow contour regression in {id:?}: {}",detail.expect("actual regression diagnostic")));
        }
    }
    // Selected Waldplanet frost occupies the real water surface rather than
    // invisible lake-bed frost. Keep the same canonical direction, scalar,
    // cell IDs and exact contour topology; this changes only presentation.
    if terrain.selected_planet_recipe().is_some(){
        for v in &mut shell.shell.vertices{
            let actual=terrain.ground_radius_m(v.direction).ok_or("invalid ice support direction")?;
            let heat_support=terrain.frost_support_radius_m(v.direction).ok_or("invalid ice support direction")?;
            let lift=(heat_support-actual).max(0.);
            if lift>0.{
                v.body_position+=v.direction*lift;
                let radius=v.body_position.length();
                if radius<heat_support{v.body_position=v.body_position.try_normalize().ok_or("invalid ice support vertex")?*heat_support;}
            }
        }
    }else{
        // Historical unselected scenes keep the old submerged filter.
        // Water remains Doti's existing water/shore material. Omit only
        // fully submerged triangles, not dry ground or authored shoreline.
        let level = terrain.radius_m() + terrain.settings().lake_level_m;
        let v = &shell.shell.vertices;
        shell.shell.indices = shell
            .shell
            .indices
            .chunks_exact(3)
            .filter(|tri| {
                !tri.iter().all(|&i| {
                    v[i as usize].water_kind == terrain::WaterKind::Lake
                        && v[i as usize].body_position.length() < level - 0.002
                })
            })
            .flatten()
            .copied()
            .collect();
    }
    for &edge in &seam.open{seam.witnesses.insert(edge,shell.outer_seam_witness(geometry,edge)?);}
    let chunk_frame =
        LocalFrame::from_axes(shell.chunk_origin_body, DVec3::X, DVec3::Y, DVec3::Z)
            .map_err(str::to_owned)?;
    let mut mesh = shell.to_bevy_mesh(chunk_frame)?;
    if let Some(mesh) = &mut mesh {
        // Body-space low-amplitude pigment, stable across LOD/rebase,
        // opaque in every channel. Fine contours remain geometry.
        let bound = grid.bounds(id).expect("valid stream bounds");
        // The original road stays on the earth. Packed snow above it
        // has a subdued warmer tint (same thickness and scalar), so
        // the route is readable even before its first thaw.
        let road_in_chunk = layout
            .road_near(bound.center, bound.cap_radius_rad * layout_radius_m + 1.)
            .is_some();
        let roads = road_in_chunk.then(|| layout.roads_in_cap(bound.center, bound.cap_radius_rad, 0.45));
        let tint = shell
            .shell
            .vertices
            .iter()
            .map(|v| {
                let p = v.body_position;
                let shade = (0.5
                    + 0.5 * (p.x * 0.43 + (p.z * 0.73).sin() + p.y * 0.31).sin())
                    as f32;
                let packed = roads.as_ref().and_then(|near| near.road_near(v.direction)).map_or(0., |r| {
                    ((r.half_width_m + 0.45 - r.centerline_distance_m) / 0.8).clamp(0., 1.) as f32
                });
                [
                    (0.83 + 0.12 * shade) * (1. - packed * 0.17),
                    (0.90 + 0.08 * shade) * (1. - packed * 0.23),
                    (0.96 + 0.03 * shade) * (1. - packed * 0.29),
                    1.,
                ]
            })
            .collect::<Vec<_>>();
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, tint);
    }
    Ok(SnowCandidate::Ready(mesh, refined_original))

}
fn spawn_snow_candidate(commands:&mut Commands,meshes:&mut Assets<Mesh>,images:&mut Assets<Image>,materials:&mut Assets<StandardMaterial>,
    stream:&GlobalStreamRender,world:&WorldView,play:&SnowSyncRead<'_>,material:&Handle<StandardMaterial>,
    id:ChunkId,parent:Entity,request:ChunkMeshRequest,mesh:Option<Mesh>,refined_original:Vec<usize>,simple_visual:bool)->Result<SnowResident,String>{
    game_cpu_span!("game_snow_spawn_cpu");
    let refined=refined_original.len();
    if simple_visual{info!("SNOW_SIMPLE_CPU_VISUAL chunk={id:?} frontier={} vertices={} indices={} exact=false",play.pending.frontier(id),mesh.as_ref().map_or(0,Mesh::count_vertices),mesh.as_ref().and_then(Mesh::indices).map_or(0,|i|i.len()));}
    let part=if let Some(mut mesh)=mesh{
        let snow_mat=if play.coverage.is_some_and(|chunks|chunks.contains(&id)){
            fleet::mask(&mut mesh,images,materials,play.frost,stream.state().grid(),id,&world.terrain)
        }else{material.clone()};
        if materials.get(&snow_mat).is_none(){return Err("actual opaque/masked snow material unavailable".into());}
        let handle=meshes.add(mesh);
        let entity=commands.spawn((Name::new(if simple_visual{"Bounded current visual globe snow"}else{"Canonical opaque globe snow"}),Mesh3d(handle.clone()),MeshMaterial3d(snow_mat),
            Transform::IDENTITY,Visibility::Inherited,ChildOf(parent),SceneContactTag::Ignore)).id();
        Some((entity,handle))
    }else{None}; // completed actual empty canonical mesh (never an unbuilt job)
    Ok(SnowResident{request,parent,part,refined,simple_visual,optical_frontier:play.pending.frontier(id),built_tick:stream.stats().ticks,refined_original})
}
fn read_snow<'a>(legacy:Option<&'a mut GlobePlay>,session:Option<&'a mut NativeSessionPlay>,seated:bool)->Option<SnowSyncRead<'a>>{
    if let Some(legacy)=legacy{
        let GlobePlay{runtime,frost,economy,pending,coverage,status,fatal_visual,snow_ready,revision,..}=legacy;
        Some(SnowSyncRead{frost,pending,trace_snow:None,coverage:coverage.as_ref(),camera:Some(runtime.camera()),
            reach:Some(f64::from(economy.selected().reach_m)),partner_camera:None,partner_direction:None,status,fatal_visual,snow_ready,snow_exact_ready:None,simple_visual_allowed:false,local_resident_ready:None,strict_session:false,allow_active_seam_pair:false,cut_context:None,owner:SnowFrostOwner::Legacy{revision:*revision}})
    }else if let Some(session)=session{
        let cut_context=SnowCutContext::from_play(session,seated);
        let NativeSessionPlay{bridge,controls,history_ready,pending,trace_snow,status,fatal_visual,snow_ready,snow_exact_ready,local_snow_resident_ready,normal_tree_tag,..}=session;
        *local_snow_resident_ready=false;*snow_exact_ready=false;
        let Some(frost)=bridge.surface().filter(|_|*history_ready&&!*fatal_visual&&bridge.fault().is_none())else{*trace_snow=None;*snow_ready=false;return None;};
        let owner=SnowFrostOwner::Native{frontier:SessionWetnessFrontier::from_session(bridge),extended:bridge.scene_world_identity()};
        let local_continuity=bridge.role()==SessionRole::Solo && bridge.compact_tool_only_profile().is_some()
            && !bridge.local_split_selected() && normal_tree_tag.is_none() && !seated && frost.is_compact();
        let trace_selected=local_continuity&&forest_perf_probe::trace_markers_enabled();
        let allow_active_seam_pair=bridge.role()==SessionRole::Solo&&!bridge.local_split_selected()&&normal_tree_tag.is_some()&&bridge.station_solo_world().is_some();
        let simple_visual_allowed=allow_active_seam_pair&&frost.is_compact()&&!cfg!(feature="shipping")
            &&std::env::var("FOREST_SNOW_SIMPLE_EDGE").as_deref()==Ok("1");
        if !trace_selected{*trace_snow=None;}
        // Actual vehicle receipts route independently; parked foot aim does
        // not steer visible snow priority while the vehicle owns the seat.
        let partner_camera=if bridge.local_split_selected(){
            controls.trusted_remote_camera().zip(bridge.local_partner_equipment_snapshot()).and_then(|(camera,equipment)|
                equipment.offer(usize::from(equipment.equipped.index)).map(|offer|(camera,f64::from(offer.reach_m))))
        }else{None};
        let partner_direction=if bridge.local_split_selected(){
            controls.local_partner_observer_pose(bridge).and_then(|p|DVec3::from_array(p.foot_body).try_normalize())
        }else{None};
        Some(SnowSyncRead{frost,pending,trace_snow:trace_selected.then_some(trace_snow),coverage:None,camera:if seated{None}else{controls.presentation_camera(bridge)},
            reach:if seated{None}else{bridge.economy().map(|e|f64::from(e.selected().reach_m))
                .or_else(||controls.guest_equipped_tool(bridge).map(|(_,_,offer)|f64::from(offer.reach_m)))},partner_camera,partner_direction,status,fatal_visual,snow_ready,snow_exact_ready:Some(snow_exact_ready),simple_visual_allowed,local_resident_ready:local_continuity.then_some(local_snow_resident_ready),strict_session:true,allow_active_seam_pair,cut_context,owner})
    }else{None}
}
fn clear_snow_rows(commands:&mut Commands,meshes:&mut Assets<Mesh>,snow:&mut GlobeSnow){
    snow.cpu_heightfield_leases=[None;2];
    snow.schedule=SnowScheduler::default();
    snow.cancel_active_group();snow.async_snow.invalidate();snow.async_snow.clear_open_pairs();
    let active=std::mem::take(&mut snow.resident);let staged=std::mem::take(&mut snow.staged);snow.staged_dirty.clear();snow.active_refinement.clear();snow.staged_refinement.clear();snow.completed_refinement.clear();snow.frost_owner=None;
    for (_,old) in active.into_iter().chain(staged){drop_snow(commands,meshes,old);}
}
fn active_snow_wanted(stream:&GlobalStreamRender,parts:&Query<(Entity,&GlobalStreamChunkPart)>)->BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>{
    parts.iter().filter(|(_,part)|part.layer==StreamSurfaceLayer::Earth&&!part.staged)
        .filter(|(e,part)|stream.active_entities(part.request.spec.id).is_some_and(|(active,_)|active==*e))
        .map(|(e,part)|(part.request.spec.id,(e,part.request))).collect()
}
fn prune_snow_rows(commands:&mut Commands,meshes:&mut Assets<Mesh>,rows:&mut BTreeMap<ChunkId,SnowResident>,wanted:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>){
    let obsolete:Vec<_>=rows.iter().filter(|(id,r)|wanted.get(id).is_none_or(|(parent,request)|r.parent!=*parent||r.request!=*request)).map(|(&id,_)|id).collect();
    for id in obsolete{if let Some(old)=rows.remove(&id){drop_snow(commands,meshes,old);}}
}
/// The actual native row's optional mesh must still be parented to its
/// exact Earth request. Successful empty canonical shells need no entity.
/// Exact full original Snow row only; no refined/empty/masked/fake shell.
fn terrain_fade_snow_row_matches(row:&SnowResident,source:&global_streaming_render::TerrainFadeSource)->bool{
    !row.simple_visual&&row.request==source.request&&row.parent==source.earth&&row.refined==0&&row.refined_original.is_empty()
        &&row.part.as_ref().is_some_and(|(e,m)|*e==source.shell&&*m==source.shell_mesh)
}
fn snow_row_actual(row:&SnowResident,meshes:&Assets<Mesh>,shells:&Query<(&ChildOf,&Mesh3d,&Visibility)>)->bool{
    row.part.as_ref().is_none_or(|(e,mesh)|shells.get(*e).is_ok_and(|(parent,m,visibility)|
        parent.parent()==row.parent&&m.0==*mesh&&*visibility==Visibility::Inherited)&&meshes.get(mesh).is_some())
}
fn active_snow_jobs(wanted:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,snow:&GlobeSnow,play:&SnowSyncRead<'_>,
    stream:&GlobalStreamRender,pilot:&Pilot)->Vec<(ChunkId,Entity,ChunkMeshRequest)>{
    let grid=stream.state().grid();
    let mut jobs=wanted.iter().filter(|(id,_)|(!snow.resident.contains_key(id)||play.pending.contains(id))
        && !snow.gpu_cpu_blocks(**id)
        && snow.active_refinement.get(id).is_none_or(|retry|retry.eligible(play.pending.frontier(**id))))
        .map(|(&id,&(parent,request))|{
            let rank=if play.pending.contains(&id){0}else{1};
            let center=grid.center(id).unwrap();
            let primary=arc(center,pilot.dir);
            let distance=play.partner_direction.map_or(primary,|peer|primary.min(arc(center,peer)));
            (rank,distance,id,parent,request)
        }).collect::<Vec<_>>();
    jobs.sort_by(|a,b|a.0.cmp(&b.0).then_with(||a.1.total_cmp(&b.1)));
    jobs.into_iter().map(|(_,_,id,parent,request)|(id,parent,request)).collect()
}
fn snow_build_error(play:&mut SnowSyncRead<'_>,id:ChunkId,e:String){
    *play.status=format!("Schneedarstellung: {e}");*play.fatal_visual=true;*play.snow_ready=false;
    warn!("globe snow {id:?}: {e}");
}
/// Reuse returned exact scratch after a newer local receipt only for the
/// same still-wanted source/row. Cache.resolve checks the actual tile bytes
/// on the next job, so a stale mesh itself can never become current.
fn retain_stale_snow_cache(snow:&mut GlobeSnow,key:SnowJobKey,retry:PendingSnowRefinement,frontier:u64){
    let rows=if key.staged{&mut snow.staged_refinement}else{&mut snow.active_refinement};
    let mut row=PendingSnowRefinement::take(Some(retry),key.parent,key.request,frontier);
    if rows.values().filter(|row|row.cache.allocated_payload_bytes()>0).count()>=SNOW_BUILDS_PER_FRAME{
        row.cache.clear();
    }
    rows.entry(key.id).or_insert(row);
}

/// Only private scratch from a superseded pair may survive. The old pair
/// never grants publication, an open edge or readiness. A member can keep
/// its cache if a new receipt changed only the partner's frontier, but the
/// same current epoch/Earth parent/request and pending work are mandatory.
fn stale_active_pair_scratch_current(key:SnowJobKey,epoch:u64,
    wanted:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,staged_wanted:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,
    frontier:u64,work:bool)->bool {
    !key.staged&&work&&frontier>=key.frontier&&key.same_row(epoch,wanted,staged_wanted)
}
/// A live row's actual edge demands. Published edges carry the actual peer;
/// newly discovered Neighbor deferrals have no published peer yet.
#[derive(Clone)]
struct ActiveSnowGroupRow {
    key:SnowJobKey,pending:bool,
    demands:BTreeMap<streaming::ChunkEdge,Option<ChunkId>>,
}
/// Close the connected same-face Near graph without mutating queue or assets.
/// A prior opened edge always participates; a newly needed edge requires
/// both actually dirty rows, rather than inventing a neighboring receipt.
fn collect_active_snow_group(grid:streaming::ChunkGrid,seed:ChunkId,
    mut read:impl FnMut(ChunkId)->Option<ActiveSnowGroupRow>)->Option<SnowGroupKey>{
    let first=read(seed)?;if !first.pending||first.demands.is_empty(){return None;}
    let epoch=first.key.epoch;
    let mut members=BTreeMap::from([(seed,first)]);let mut queue=vec![seed];
    let mut links=BTreeMap::<(ChunkId,ChunkId),[streaming::ChunkEdge;2]>::new();
    let mut i=0;
    while i<queue.len(){
        let id=queue[i];i+=1;
        let row=members.get(&id)?;let key=row.key;
        if key.staged||key.id!=id||key.epoch!=epoch||key.frontier==0||key.request.spec.id!=id
            ||key.request.ticket.chunk!=id||key.request.spec.grid_side!=grid.side()
            ||key.request.spec.lod!=streaming::ChunkLod::Near{return None;}
        let demands=row.demands.clone();
        for (edge,saved) in demands {
            let peer=grid.neighbor(id,edge)?;let peer_edge=grid.reciprocal_edge(id,peer)?;
            if peer==id||grid.cell_coords(id)?.0!=grid.cell_coords(peer)?.0||saved.is_some_and(|p|p!=peer){return None;}
            if !members.contains_key(&peer){
                if members.len()>=MAX_ACTIVE_SNOW_GROUP{return None;}
                members.insert(peer,read(peer)?);queue.push(peer);
            }
            let other=members.get(&peer)?;
            let other_saved=other.demands.get(&peer_edge).copied().flatten();
            // Every previously published open relationship is reciprocal;
            // no independent/stale row can be promoted as its replacement.
            if other_saved.is_some_and(|p|p!=id)||saved.is_some()!=other_saved.is_some()
                ||!other.pending&&saved.is_none()||other.key.epoch!=epoch||other.key.staged||other.key.id!=peer
                ||other.key.frontier==0||other.key.request.spec.id!=peer||other.key.request.spec.lod!=streaming::ChunkLod::Near
                ||key.request.spec.segments!=other.key.request.spec.segments
                ||key.request.spec.edge_count(edge)!=other.key.request.spec.edge_count(peer_edge){return None;}
            let (ends,edges)=if id<peer{((id,peer),[edge,peer_edge])}else{((peer,id),[peer_edge,edge])};
            if links.insert(ends,edges).is_some_and(|previous|previous!=edges){return None;}
        }
    }
    if members.len()<2||links.len()>2*MAX_ACTIVE_SNOW_GROUP{return None;}
    Some(SnowGroupKey{rows:members.into_values().map(|r|r.key).collect(),
        links:links.into_iter().map(|((a,b),edges)|SnowGroupLink{rows:[a,b],edges}).collect()})
}
fn active_snow_group_row(snow:&GlobeSnow,play:&SnowSyncRead<'_>,wanted:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,
    id:ChunkId,extra:Option<&BTreeSet<streaming::ChunkEdge>>)->Option<ActiveSnowGroupRow>{
    if snow.gpu_cpu_blocks(id){return None;}
    let &(parent,request)=wanted.get(&id)?;
    if !snow.resident.get(&id).is_some_and(|r|r.parent==parent&&r.request==request){return None;}
    let frontier=play.pending.frontier(id);
    let mut demands=BTreeMap::new();
    for (peer,edge) in snow.async_snow.opened_edges(id){
        if demands.insert(edge,Some(peer)).is_some(){return None;}
    }
    if let Some(retry)=snow.active_refinement.get(&id).filter(|r|r.parent==parent&&r.request==request&&r.local_frontier==frontier){
        for &edge in &retry.seam.needed{demands.entry(edge).or_insert(None);}
    }
    if let Some(extra)=extra{for &edge in extra{demands.entry(edge).or_insert(None);}}
    Some(ActiveSnowGroupRow{key:SnowJobKey{epoch:snow.async_snow.epoch(),staged:false,id,parent,request,frontier},
        pending:play.pending.contains(&id),demands})
}
fn active_snow_seam_group(snow:&GlobeSnow,play:&mut SnowSyncRead<'_>,stream:&GlobalStreamRender,
    wanted:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,pilot:&Pilot)->Option<SnowGroupKey>{
    if !play.allow_active_seam_pair||stream.terrain().selected_planet_recipe().is_none_or(|r|r.version()!=global_save_adapter::planet_size::CURATED_PLANET_SIZE_PROFILE_VERSION){return None;}
    for (id,_,_) in active_snow_jobs(wanted,snow,play,stream,pilot){
        if let Some(key)=collect_active_snow_group(stream.state().grid(),id,|id|active_snow_group_row(snow,play,wanted,id,None)){
            // Only already-published reciprocal dependencies can enter here
            // without a dirty work bit. Insert scheduling only, no receipt.
            for k in &key.rows{play.pending.insert(k.id);}
            return Some(key);
        }
    }
    None
}
fn group_member_edges(key:&SnowGroupKey,id:ChunkId)->BTreeSet<streaming::ChunkEdge>{
    key.links.iter().filter_map(|link|link.rows.iter().position(|&r|r==id).map(|i|link.edges[i])).collect()
}
fn validate_snow_group_witnesses(key:&SnowGroupKey,ready:&[SnowGroupReady])->Result<(),String>{
    if ready.len()!=key.rows.len(){return Err("private active group member count".into());}
    for (row,member) in key.rows.iter().zip(ready){
        if member.seams.keys().copied().collect::<BTreeSet<_>>()!=group_member_edges(key,row.id){return Err("missing/foreign actual active group seam witness".into());}
    }
    for link in &key.links{
        let get=|i:usize|key.rows.iter().position(|r|r.id==link.rows[i]).and_then(|row|ready[row].seams.get(&link.edges[i]));
        get(0).ok_or("missing actual reciprocal group edge")?.matches_neighbor(get(1).ok_or("missing actual reciprocal group edge")?)?;
    }
    Ok(())
}
/// A current worker can discover another actual outer Neighbor deferral.
/// Validate a strictly larger graph before retaining any new seam demands.
/// A mismatch, stale frontier, over-cap or unchanged graph stays blocked.
fn active_snow_group_expansion(key:&SnowGroupKey,retries:&[PendingSnowRefinement],snow:&GlobeSnow,
    play:&SnowSyncRead<'_>,stream:&GlobalStreamRender,wanted:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>)
    ->Option<BTreeMap<ChunkId,BTreeSet<streaming::ChunkEdge>>>{
    if retries.len()!=key.rows.len(){return None;}
    let mut demands=BTreeMap::new();let mut grew=false;
    for (row,retry) in key.rows.iter().zip(retries){
        let mut edges=group_member_edges(key,row.id);
        if retry.seam.open!=edges||retry.seam.needed.iter().any(|e|edges.contains(e)){return None;}
        grew|=!retry.seam.needed.is_empty();edges.extend(retry.seam.needed.iter().copied());
        demands.insert(row.id,edges);
    }
    if !grew{return None;}
    let expanded=collect_active_snow_group(stream.state().grid(),key.rows.first()?.id,|id|
        active_snow_group_row(snow,play,wanted,id,demands.get(&id)))?;
    if expanded.links.len()<=key.links.len()||!key.links.iter().all(|l|expanded.links.iter().any(|n|n.rows==l.rows&&n.edges==l.edges))
        ||!key.rows.iter().all(|r|expanded.rows.iter().any(|n|n==r)){return None;}
    Some(demands)
}
/// A member failure cannot be confused with a second lane's cooperative
/// stop. Only an observed actual new edge may expand the current group, and
/// a hard failure from either member must not grant an expansion retry.
#[derive(Debug,PartialEq,Eq)]
enum SnowGroupMemberFailure { Superseded, PeerStopped, Expansion(String), Fatal(String) }
impl SnowGroupMemberFailure {
    fn priority(&self)->u8{match self{Self::Fatal(_)=>0,Self::Superseded=>1,Self::Expansion(_)=>2,Self::PeerStopped=>3}}
    fn message(self)->String{match self{Self::Superseded=>"superseded active snow group".into(),Self::PeerStopped=>"active snow group peer stopped".into(),Self::Expansion(s)|Self::Fatal(s)=>s}}
}
#[test]
fn group_member_failure_priority_never_promotes_a_hard_failure_or_stopped_peer(){
    let hard=SnowGroupMemberFailure::Fatal("invalid exact candidate".into());
    let expansion=SnowGroupMemberFailure::Expansion("actual additional edge".into());
    assert!(hard.priority()<expansion.priority());
    assert!(SnowGroupMemberFailure::Superseded.priority()<expansion.priority());
    assert!(expansion.priority()<SnowGroupMemberFailure::PeerStopped.priority());
}
fn submit_active_snow_seam_group(snow:&mut GlobeSnow,play:&SnowSyncRead<'_>,stream:&GlobalStreamRender,
    world:&WorldView,wanted:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,key:SnowGroupKey,profile:&mut SnowStageProfiler){
    use std::sync::atomic::{AtomicBool,Ordering};
    SnowScheduler::capture_group(snow,play,stream,wanted,&key);
    let prior=key.rows.iter().map(|k|snow.resident.get(&k.id).filter(|r|r.request==k.request&&r.parent==k.parent)
        .map(|r|r.refined_original.clone()).unwrap_or_default()).collect::<Vec<_>>();
    let mut retries=key.rows.iter().map(|k|snow.take_refinement(false,k.id,k.parent,k.request,k.frontier)).collect::<Vec<_>>();
    // Same exact cache checks against current immutable frost bytes and the
    // new per-triangle preservation policy. No old witness reused.
    for (row,retry) in key.rows.iter().zip(&mut retries){retry.attempts=0;retry.progress=SnowRetryProgress::default();
        retry.seam=SnowSeamBuild{open:group_member_edges(&key,row.id),..Default::default()};}
    let frost=(*play.frost).clone();let terrain=Arc::clone(&world.terrain);let layout=Arc::clone(&world.layout);
    let grid=stream.state().grid();let camera=play.camera.zip(play.reach);let partner_camera=play.partner_camera;
    profile.phase(SnowPhase::Build);profile.attempt();
    info!("E247_SNOW_ACTIVE_PAIR_BEGIN ids={:?} links={:?} frontiers={:?}",key.rows.iter().map(|k|k.id).collect::<Vec<_>>(),key.links,key.rows.iter().map(|k|k.frontier).collect::<Vec<_>>());
    let basis=Arc::clone(&snow.schedule.basis);
    let worker_key=key.clone();let cancelled=Arc::new(AtomicBool::new(false));
    debug_assert!(snow.active_group_cancel.is_none());
    snow.active_group_cancel=Some((key.clone(),cancelled.clone()));
    for row in &key.rows{snow.gpu_cpu_submit(row.id,row.parent,row.request,row.frontier);}
    // A group remains one physical detached task. On machines with enough
    // logical CPUs allow one extra scoped worker (no nested pool waits or
    // task queue). All rows share one immutable canonical snapshot; each
    // owns only its own scratch and exact witness. Return ordered members.
    static PARALLEL_GROUP:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
    let parallel=*PARALLEL_GROUP.get_or_init(||std::thread::available_parallelism().is_ok_and(|n|n.get()>=8));
    snow.schedule.submitted(key.rows[0].id);
    snow.async_snow.submit_group(key,retries,move |retries|{
        let stop=AtomicBool::new(false);
        let run_member=|i:usize,retry:&mut PendingSnowRefinement|->Result<SnowGroupReady,SnowGroupMemberFailure>{
            let row=worker_key.rows[i];
            if cancelled.load(Ordering::Relaxed){return Err(SnowGroupMemberFailure::Superseded);}
            if stop.load(Ordering::Relaxed){return Err(SnowGroupMemberFailure::PeerStopped);}
            // Exactly one immutable member preparation per admitted group job.
            // A superseded or expanded group discards this borrowed handle;
            // only the existing bounded revalidated tile cache can survive.
            let mut actual=ResidentFrostLookup::new(&frost);
            let (geometry,plan,dirty)=prepare_snow_candidate_geometry(grid,&terrain,&frost,true,camera,partner_camera,row.id,row.request,&prior[i],&mut actual,Some((&basis,&terrain)))
                .map_err(SnowGroupMemberFailure::Fatal)?;
            let prepared=if dirty{Some(prepare_dirty_snow_candidate(&geometry,&terrain,&frost,&plan,&mut actual,&mut retry.cache,&retry.seam)
                .map_err(SnowGroupMemberFailure::Fatal)?)}else{None};
            loop{
                if cancelled.load(Ordering::Relaxed){return Err(SnowGroupMemberFailure::Superseded);}
                if stop.load(Ordering::Relaxed){return Err(SnowGroupMemberFailure::PeerStopped);}
                retry.seam.needed.clear();retry.seam.witnesses.clear();
                let result={
                    game_cpu_span!("game_snow_candidate_cpu");
                    let shell=match &prepared{Some(p)=>p.build(&mut retry.cache),None=>GlobalFrostShell::build(&geometry,&terrain,&frost,SNOW_M)}
                        .map_err(SnowGroupMemberFailure::Fatal)?;
                    finish_snow_candidate_cpu(grid,&terrain,&layout,terrain.radius_m(),&frost,row.frontier,row.id,row.request,&prior[i],&geometry,&plan,dirty,shell,None,&mut retry.seam)
                        .map_err(SnowGroupMemberFailure::Fatal)?
                };
                match result{
                    SnowCandidate::Ready(mesh,refined)=>return Ok(SnowGroupReady{mesh,refined,seams:std::mem::take(&mut retry.seam.witnesses)}),
                    SnowCandidate::Deferred(detail)|SnowCandidate::DeferredPaged(detail,_)=>{
                        retry.attempts+=1;retry.progress.record(detail.original_count,&detail.exact);
                        if !retry.seam.needed.is_empty(){return Err(SnowGroupMemberFailure::Expansion(format!("additional actual seam deferral {:?}: {:?}",row.id,retry.seam.needed)));}
                        if !retry.progress.can_retry(retry.attempts){return Err(SnowGroupMemberFailure::Fatal(detail.detail));}
                    }
                }
            }
        };
        let run_lane=|rows:Vec<(usize,&mut PendingSnowRefinement)>|{
            let mut out=Vec::with_capacity(rows.len());
            for (i,retry) in rows {
                let result=run_member(i,retry);let failed=result.is_err();out.push((i,result));
                if failed{stop.store(true,Ordering::Relaxed);break;}
            }
            out
        };
        let mut results=if parallel&&retries.len()>1{
            let (even,odd):(Vec<_>,Vec<_>)=retries.iter_mut().enumerate().partition(|(i,_)|i%2==0);
            std::thread::scope(|scope|{
                let run=&run_lane;
                let helper=scope.spawn(move||run(odd));
                let mut out=run_lane(even);
                // Propagate a real worker panic to the existing outer group
                // catch, which clears ALL potentially inconsistent scratch.
                match helper.join(){Ok(mut other)=>out.append(&mut other),Err(payload)=>std::panic::resume_unwind(payload)}
                out
            })
        }else{run_lane(retries.iter_mut().enumerate().collect())};
        // Error selection and publication order are deterministic regardless
        // of which independent member finished first. Never promote a peer
        // stop into a new edge, or let a simultaneous fatal result expand.
        results.sort_unstable_by_key(|(i,_)|*i);
        let mut ready=Vec::with_capacity(worker_key.rows.len());let mut failure:Option<SnowGroupMemberFailure>=None;
        for (_,result) in results{match result{
            Ok(member)=>ready.push(member),Err(e)=>{if failure.as_ref().is_none_or(|old|e.priority()<old.priority()){failure=Some(e);}}
        }}
        if let Some(failure)=failure{
            if !matches!(&failure,SnowGroupMemberFailure::Expansion(_)){
                // No actual expansion is authorized by fatal/cancelled work.
                for retry in retries{retry.seam.needed.clear();}
            }
            return Err(failure.message());
        }
        if cancelled.load(Ordering::Relaxed){return Err("superseded active snow group".into());}
        validate_snow_group_witnesses(&worker_key,&ready)?;
        Ok(ready)
    });
}
/// At most one detached Compact CPU build plus one real result publication
/// per frame. All authority, queue mutations, assets, readiness and pair
/// permits remain in this same original stage system.
fn advance_async_paired_snow(
    commands:&mut Commands,meshes:&mut Assets<Mesh>,images:&mut Assets<Image>,materials:&mut Assets<StandardMaterial>,
    stream:&GlobalStreamRender,world:&WorldView,pilot:&Pilot,play:&mut SnowSyncRead<'_>,snow:&mut GlobeSnow,
    wanted:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,staged_wanted:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,
    staged_jobs:&[(ChunkId,Entity,ChunkMeshRequest)],profile:&mut SnowStageProfiler,
){
    profile.phase(SnowPhase::Selection);
    // A new exact frontier/parent/epoch arriving during a long group must
    // not wait for all obsolete member retries. The one in-flight job still
    // owns its slot until it cooperatively returns revalidatable scratch.
    use std::sync::atomic::Ordering;
    if let Some((key,flag))=snow.active_group_cancel.as_ref(){
        // The submitted graph shape is immutable and already validated;
        // only its bounded row keys can become stale. Full group proof is
        // still rechecked again for publication below.
        if (!play.allow_active_seam_pair||!key.rows.iter().all(|r|play.pending.contains(&r.id)
            &&!snow.gpu_cpu_blocks(r.id)
            &&(r.current(snow.async_snow.epoch(),wanted,staged_wanted,play.pending.frontier(r.id),true)
                ||snow.schedule.can_finish_group(key,play,stream.stats().ticks)
                    &&r.same_row(snow.async_snow.epoch(),wanted,staged_wanted)&&!staged_wanted.contains_key(&r.id)
                    &&r.frontier<=play.pending.frontier(r.id))))
            &&!flag.swap(true,Ordering::Relaxed){info!("E247_SNOW_ACTIVE_GROUP_CANCEL ids={:?}",key.rows.iter().map(|r|r.id).collect::<Vec<_>>());}
    }
    if let Some(result)=snow.async_snow.poll_group(){
        let key=result.key;
        let was_cancelled=snow.active_group_cancel.take().is_some_and(|(running,flag)|running==key&&flag.load(Ordering::Relaxed));
        let ids=key.rows.iter().map(|r|r.id).collect::<Vec<_>>();
        let blocked=key.rows.iter().any(|r|snow.gpu_cpu_blocks(r.id));
        if blocked {for row in &key.rows{snow.gpu_cpu_discard(row.id);}}
        let current=!blocked&&!was_cancelled&&play.allow_active_seam_pair&&key.current(snow.async_snow.epoch(),wanted,staged_wanted,|id|(play.pending.frontier(id),play.pending.contains(&id)));
        let intermediate=!current&&!blocked&&!was_cancelled&&play.allow_active_seam_pair
            &&result.candidate.as_ref().is_ok_and(|ready|SnowScheduler::accepts_group(snow,play,stream,wanted,&key,ready));
        if current||intermediate{
            profile.phase(SnowPhase::Publication);
            let retries=result.retry;
            let expansion=result.candidate.is_err().then(||active_snow_group_expansion(&key,&retries,snow,play,stream,wanted)).flatten();
            if let Some(demands)=expansion {
                // Current real new edge; no old row changes. Preserve only
                // cache and exact planned/new edge requests for the larger
                // graph, never a mesh/witness or retry credit from this job.
                info!("E247_SNOW_ACTIVE_GROUP_EXPAND ids={ids:?} demands={demands:?}");
                for (k,mut retry) in key.rows.iter().copied().zip(retries){
                    retry.attempts=0;retry.progress=SnowRetryProgress::default();retry.page_diagnostic_done=false;
                    retry.seam=SnowSeamBuild{needed:demands[&k.id].clone(),..Default::default()};
                    retain_stale_snow_cache(snow,k,retry,k.frontier);
                }
            }else{
                let group=(||->Result<Vec<SnowResident>,String>{
                    let ready=result.candidate?;
                    validate_snow_group_witnesses(&key,&ready)?;
                    if play.coverage.is_some()||materials.get(&snow.material).is_none(){return Err("actual opaque group material unavailable".into());}
                    let material=snow.material.clone();let mut rows=Vec::with_capacity(key.rows.len());
                    // Validate every member and reciprocal witness before
                    // mutation, retract every new asset if any spawn fails.
                    for (k,member) in key.rows.iter().copied().zip(ready){
                        match spawn_snow_candidate(commands,meshes,images,materials,stream,world,play,&material,k.id,k.parent,k.request,member.mesh,member.refined,false){
                            Ok(row)=>rows.push(row),Err(e)=>{for row in rows{drop_snow(commands,meshes,row);}return Err(e);}
                        }
                    }
                    Ok(rows)
                })();
                match group{
                    Ok(rows)=>{
                        snow.async_snow.mark_open_group(&key);
                        for ((k,mut row),retry) in key.rows.iter().copied().zip(rows).zip(retries){
                            row.optical_frontier=k.frontier;
                            if intermediate{snow.schedule.advanced(k,play,stream);}
                            snow.remember_refinement(false,k.id,retry,stream.stats().ticks);
                            if let Some(old)=snow.resident.insert(k.id,row){drop_snow(commands,meshes,old);}
                            if current{
                                play.pending.remove(&k.id);
                                snow.gpu_cpu_publish(k.id,k.parent,k.request,k.frontier);
                            }
                        }
                        info!("E247_SNOW_ACTIVE_PAIR_PUBLISHED ids={ids:?} links={:?} actual_witness=true",key.links);
                    }
                    Err(e)=>{
                        *play.snow_ready=false;*play.status=format!("Schneenaht bleibt ausstehend: {e}");
                        warn!("E247_SNOW_ACTIVE_PAIR_DEFERRED ids={ids:?} current=true {e}");
                        // No changed mesh or edge. Block failed rows until a
                        // new actual source or additional valid graph demand.
                        for (k,mut retry) in key.rows.iter().copied().zip(retries){
                            play.pending.insert(k.id);retry.cache.clear();
                            retry.progress.no_progress=SnowRetryProgress::MAX_NO_PROGRESS_RETRIES;
                            snow.active_refinement.insert(k.id,retry);
                        }
                    }
                }
            }
        }else{
            info!("E247_SNOW_ACTIVE_PAIR_STALE ids={ids:?}");
            // Exact cache scratch alone may survive a stale result. No
            // planned new edge or prior seam witness can survive a new source.
            if play.allow_active_seam_pair {
                let epoch=snow.async_snow.epoch();
                for (member,mut retry) in key.rows.iter().copied().zip(result.retry) {
                    let frontier=play.pending.frontier(member.id);
                    if stale_active_pair_scratch_current(member,epoch,wanted,staged_wanted,frontier,play.pending.contains(&member.id)) {
                        retry.attempts=0;retry.progress=SnowRetryProgress::default();
                        retry.page_diagnostic_done=false;retry.seam=SnowSeamBuild::default();
                        retain_stale_snow_cache(snow,member,retry,frontier);
                    }
                }
            }
        }
    }
    if let Some(result)=snow.async_snow.poll(){
        game_cpu_span!("game_snow_result_drain");
        let key=result.key;
        let frontier=play.pending.frontier(key.id);
        let epoch=snow.async_snow.epoch();
        let wanted_work=if key.staged{
            !snow.staged.contains_key(&key.id)||snow.staged_dirty.contains(&key.id)
        }else{
            !snow.resident.contains_key(&key.id)||play.pending.contains(&key.id)
        };
        let blocked=!key.staged&&snow.gpu_cpu_blocks(key.id);
        if blocked{snow.gpu_cpu_discard(key.id);}
        let current=!blocked&&wanted_work&&key.current(epoch,wanted,staged_wanted,frontier,play.pending.contains(&key.id));
        // Old authority/economy is never replayed. A complete immutable
        // sampled visual can advance only a previously witnessed active row.
        // Failures/deferred/hidden/seam results retain latest-only semantics.
        let intermediate=!current&&!blocked&&wanted_work&&!result.retry.simple_visual
            &&matches!(&result.candidate,Ok(SnowCandidate::Ready(mesh,_)) if SnowScheduler::accepts_intermediate(snow,play,stream,wanted,key,mesh));
        result.report(current);
        if current||intermediate{
            profile.phase(SnowPhase::Publication);
            match result.candidate{
                Ok(SnowCandidate::Ready(mesh,refined))=>{
                    let material=snow.material.clone();
                    match spawn_snow_candidate(commands,meshes,images,materials,stream,world,play,&material,key.id,key.parent,key.request,mesh,refined,result.retry.simple_visual){
                        Ok(mut row)=>{
                            row.optical_frontier=key.frontier;
                            if intermediate{snow.schedule.advanced(key,play,stream);}
                            snow.remember_refinement(key.staged,key.id,result.retry,stream.stats().ticks);
                            let old=if key.staged{
                                snow.staged_dirty.remove(&key.id);
                                snow.staged.insert(key.id,row)
                            }else{
                                if current{
                                    play.pending.remove(&key.id);
                                    snow.gpu_cpu_publish(key.id,key.parent,key.request,key.frontier);
                                }
                                // Intermediate: keep the current frontier owed.
                                // Do not release a CPU/GPU lease, grant a
                                // stage permit or attribute a later trace.
                                snow.resident.insert(key.id,row)
                            };
                            if let Some(old)=old{drop_snow(commands,meshes,old);}
                            if current && let Some(rows)=play.trace_snow.as_deref_mut().and_then(Option::as_mut){
                                // Same exact live frontier, actual accepted
                                // mesh row; CPU publication only, no GPU claim.
                                if rows.pulse_for(key).is_some_and(|p|Some(p)==result.trace_pulse)&&result.trace_job.is_some(){
                                    forest_perf_probe::trace_pulse(result.trace_pulse,forest_perf_probe::TracePulseStage::Publish,result.trace_job);
                                }
                                rows.published(key);
                            }
                        }
                        Err(e)=>snow_build_error(play,key.id,e),
                    }
                }
                Ok(SnowCandidate::Deferred(detail)|SnowCandidate::DeferredPaged(detail,_))=>{
                    if key.staged{
                        snow.staged_dirty.insert(key.id);
                        if result.retry.defer(&mut snow.staged_refinement,key.id,&detail){
                            *play.status=format!("Schneedarstellung bleibt unvollstaendig: {:?}",key.id);
                        }
                    }else{
                        *play.status=format!("Schneedarstellung wird verfeinert: {:?}",key.id);
                        *play.snow_ready=false;
                        play.pending.insert(key.id);
                        if result.retry.defer(&mut snow.active_refinement,key.id,&detail){
                            *play.status=format!("Schneedarstellung bleibt unvollstaendig: {:?}",key.id);
                        }
                    }
                }
                Err(e)=>snow_build_error(play,key.id,e),
            }
        }else if wanted_work&&key.same_row(epoch,wanted,staged_wanted){
            // Receipt arrived during the detached build. Retain the old
            // visible shell and newest dirty flag; only exact cache witnesses
            // may help the next build. No stale failure or attempt charged.
            retain_stale_snow_cache(snow,key,result.retry,frontier);
        }
    }
    if *play.fatal_visual||snow.async_snow.busy(){return;}
    profile.phase(SnowPhase::Selection);
    let staged_next=||staged_jobs.iter().copied().find(|(id,_,_)|
        !play.pending.contains(id)&&!snow.async_snow.has_open_edge(*id)
        &&(!snow.staged.contains_key(id)||snow.staged_dirty.contains(id))
        &&snow.staged_refinement.get(id).is_none_or(|retry|retry.eligible(play.pending.frontier(*id)))
    ).map(|(id,parent,request)|(true,id,parent,request));
    let next=if forest_snow_schedule::budgeted_enabled(){
        // Stable pair validation above guarantees every wanted active Earth
        // has an actual resident. Only the authoritative dirty set can need
        // active work here. O(d log R), no full resident scans, sort or angle
        // recomputation just to dispatch this ONE physical worker.
        let staged_candidate=staged_next();
        if snow.schedule.stage_turn()&&staged_candidate.is_some(){staged_candidate}else{
            let grid=stream.state().grid();
            let mut single=None;
            let mut seed=None;
            for &id in play.pending.iter(){
                if !wanted.contains_key(&id)||snow.gpu_cpu_blocks(id)
                    ||snow.active_refinement.get(&id).is_some_and(|r|!r.eligible(play.pending.frontier(id))){continue;}
                let open=snow.async_snow.has_open_edge(id);
                if play.allow_active_seam_pair&&(open||snow.active_refinement.get(&id).is_some_and(|r|!r.seam.needed.is_empty()))
                    &&snow.schedule.probe_better(id,seed){seed=Some(id);}
                if open{continue;}
                let Some(center)=grid.center(id)else{continue;};
                let primary=center.dot(pilot.dir);
                let rank=-play.partner_direction.map_or(primary,|d|primary.max(center.dot(d)));
                if snow.schedule.candidate_better(id,rank,single){single=Some((id,rank));}
            }
            if let Some(id)=seed.filter(|_|single.is_none()||snow.schedule.group_turn()){
                snow.schedule.probed(id); // a blocked seam cannot monopolize subsequent probes
                if stream.terrain().selected_planet_recipe().is_some_and(|r|r.version()==global_save_adapter::planet_size::CURATED_PLANET_SIZE_PROFILE_VERSION)
                    &&let Some(group)=collect_active_snow_group(grid,id,|i|active_snow_group_row(snow,play,wanted,i,None)){
                    for k in &group.rows{play.pending.insert(k.id);}
                    submit_active_snow_seam_group(snow,play,stream,world,wanted,group,profile);return;
                }
            }
            single.and_then(|(id,_)|wanted.get(&id).map(|&(parent,q)|(false,id,parent,q))).or(staged_candidate)
        }
    }else{
        // Ordered original control path, including exact proof routes.
        let staged_candidate=staged_next();
        if let Some(key)=active_snow_seam_group(snow,play,stream,wanted,pilot){submit_active_snow_seam_group(snow,play,stream,world,wanted,key,profile);return;}
        active_snow_jobs(wanted,snow,play,stream,pilot).into_iter().find(|(id,_,_)|!snow.async_snow.has_open_edge(*id))
            .map(|(id,parent,request)|(false,id,parent,request)).or(staged_candidate)
    };
    let Some((staged,id,parent,request))=next else{return;};
    game_cpu_span!("game_snow_async_snapshot_submit");
    let prior=if staged{snow.staged.get(&id)}else{snow.resident.get(&id)};
    let prior_refined=prior.filter(|r|r.request==request)
        .map(|r|r.refined_original.clone()).unwrap_or_default();
    let local_frontier=play.pending.frontier(id);
    let key=SnowJobKey{
        epoch:snow.async_snow.epoch(),staged,id,parent,request,frontier:local_frontier,
    };
    let page_diagnostic_allowed=SnowAsync::page_overflow_diagnostic_enabled()&&!staged
        && play.local_resident_ready.is_some()&&play.coverage.is_none()&&play.frost.is_compact()
        && prior.is_some_and(|r|r.request==request&&r.parent==parent&&r.part.as_ref().is_some_and(|(_,h)|meshes.get(h).is_some()));
    let retry=snow.take_refinement(staged,id,parent,request,local_frontier);
    let page_diagnostic=(page_diagnostic_allowed&&!retry.page_diagnostic_done).then_some(forest_snow_pages::SnowPageKey{epoch:key.epoch,frontier:key.frontier,staged:key.staged,parent:key.parent,request:key.request});
    profile.phase(SnowPhase::Build);profile.attempt();
    let start=std::time::Instant::now();
    // Compact Clone shares immutable COW roots and omits the transient
    // partial-cap cache. The gate excludes historical deep-clone storage.
    let frost:FrostSurface=(*play.frost).clone();
    let terrain=Arc::clone(&world.terrain);
    let layout=Arc::clone(&world.layout);
    let grid=stream.state().grid();
    let camera=play.camera.zip(play.reach);
    let partner_camera=play.partner_camera;
    let simple_allowed=play.simple_visual_allowed;
    let snapshot=start.elapsed();
    let trace_pulse=play.trace_snow.as_deref().and_then(Option::as_ref)
        .filter(|_|play.pending.contains(&id)).and_then(|rows|rows.pulse_for(key));
    if !staged{snow.gpu_cpu_submit(id,parent,request,local_frontier);}
    let basis=Arc::clone(&snow.schedule.basis);
    SnowScheduler::capture_cut(snow,play,stream,wanted,key);
    snow.schedule.submitted(id);
    snow.async_snow.submit(key,snapshot,retry,trace_pulse,move |retry|{
        retry.seam.open.clear();
        let result=build_snow_candidate_cpu(
            grid,&terrain,&layout,terrain.radius_m(),&frost,true,camera,partner_camera,
            local_frontier,id,request,&prior_refined,&mut retry.cache,page_diagnostic,&mut retry.seam,
            simple_allowed,&mut retry.simple_visual,Some((&basis,&terrain)),
        );
        if matches!(&result,Ok(SnowCandidate::DeferredPaged(..))){retry.page_diagnostic_done=true;}
        result
    });
}

/// Validate the independently prepared GPU work lease against the *current*
/// canonical owner, row and padded boundary immediately before CPU dispatch.
/// No receipt is removed or old CPU mesh relabelled; debt remains pending.
fn refresh_gpu_cpu_lease(snow:&mut GlobeSnow,play:&mut SnowSyncRead<'_>,stream:&GlobalStreamRender,pilot:&Pilot,
    wanted:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,staged:&BTreeMap<ChunkId,(Entity,ChunkMeshRequest)>,
    offered:[Option<forest_snow_heightfield_pilot::PilotWorkLease>;2],earth_meshes:&Query<&Mesh3d>){
    let mut current=offered.map(|offered|{
        let lease=offered?;
        let SnowFrostOwner::Native{frontier,extended:Some(world)}=play.owner else{return None;};
        let source=frontier.sequence?;
        let id=lease.chunk;let epoch=snow.async_snow.epoch();let local_frontier=play.pending.frontier(id);
        if !gpu_cpu_lease_enabled()||frontier.role!=SessionRole::Solo||!play.allow_active_seam_pair
            ||!play.frost.is_compact()||play.coverage.is_some()||play.camera.is_none()
            ||world!=lease.world||epoch!=lease.epoch||lease.source>source||lease.frontier>local_frontier
            ||stream.terrain().selected_planet_recipe().is_none_or(|r|r.version()!=2)
            ||lease.request.spec.lod!=streaming::ChunkLod::Near
            ||wanted.get(&id)!=Some(&(lease.parent,lease.request))||staged.contains_key(&id)
            ||earth_meshes.get(lease.parent).ok().is_none_or(|m|m.0.id()!=lease.earth_mesh)
            ||snow.async_snow.has_open_edge(id)
            ||snow.active_group_cancel.as_ref().is_some_and(|(k,_)|k.rows.iter().any(|r|r.id==id))
            ||snow.active_refinement.get(&id).is_some_and(|r|!r.seam.needed.is_empty()||!r.seam.open.is_empty()){
            return None;
        }
        let row=snow.resident.get(&id)?;
        if row.parent!=lease.parent||row.request!=lease.request||row.part.is_none(){return None;}
        let grid=stream.state().grid();
        let local=grid.cell_for(pilot.dir)?;
        if gpu_multi_region_enabled(){
            // Stable lane parity mirrors the render owner pair: even column
            // is lane 0 and odd is lane 1, regardless of which holds the
            // observer. An unrelated neighboring row/face is not eligible.
            let (face,col,row)=grid.cell_coords(local)?;
            let (target_face,target_col,target_row)=grid.cell_coords(id)?;
            if face!=target_face||row!=target_row||col/2!=target_col/2
                ||usize::from(target_col%2)!=lease.lane{return None;}
            let (_,local_request)=wanted.get(&local)?;
            if local_request.spec.lod!=streaming::ChunkLod::Near
                ||global_snow_heightfield::SnowHeightfieldRect::canonical_chunk(local_request.spec,play.frost.face_resolution()).ok()?.face!=lease.rect.face{return None;}
        }else if id!=local||lease.lane!=0{return None;}
        for edge in streaming::ChunkEdge::ALL{
            let peer=grid.neighbor(id,edge)?;let &(parent,request)=wanted.get(&peer)?;
            let reciprocal=grid.reciprocal_edge(id,peer)?;
            // Dirty peer work is deliberately NOT suppressed. The canonical
            // pristine padded band independently excludes lease-edge changes
            // while that existing neighboring CPU row rebuilds. Any actual
            // seam demand or staged geometry replacement revokes this lease.
            if staged.contains_key(&peer)||snow.async_snow.has_open_edge(peer)
                ||snow.active_refinement.get(&peer).is_some_and(|r|r.seam.needed.contains(&reciprocal)||r.seam.open.contains(&reciprocal))
                ||!lease.request.compatible_edge(request,grid,edge)
                ||snow.resident.get(&peer).is_none_or(|r|r.parent!=parent||r.request!=request){return None;}
        }
        if global_snow_heightfield::SnowHeightfieldRect::canonical_chunk(lease.request.spec,play.frost.face_resolution()).ok()!=Some(lease.rect)
            ||global_snow_heightfield::certify_live_pilot_boundary(lease.rect,play.frost).is_err(){return None;}
        Some((lease,source,local_frontier,row.built_tick))
    });
    // Two independently certified rows only. Preserve an occupied proof slot
    // (including revoked but owed CPU recovery) until its real recovery, and
    // never permit a second claim on the same row through another lane.
    if current[0].is_some_and(|(first,_,_,_)|current[1].is_some_and(|(other,_,_,_)|first.chunk==other.chunk)){
        current[1]=None;
    }
    let epoch=snow.async_snow.epoch();let tick=stream.stats().ticks;
    // The historical proof path retains its original single debt slot. No
    // opt-out may open another row before its old CPU debt has recovered.
    let slots=if gpu_multi_region_enabled(){2}else{1};
    let mut handled=[false;2];
    let matches=|p:CpuHeightfieldLeaseProof,l:forest_snow_heightfield_pilot::PilotWorkLease|p.same_row(l.world,l.epoch,l.chunk,l.parent,l.request);
    // Existing slots first. If either row disappears or its independently
    // ACK'd frontier stalls, reactivate only that row's original CPU debt.
    for i in 0..snow.cpu_heightfield_leases.len(){
        let Some(mut p)=snow.cpu_heightfield_leases[i]else{continue;};
        if let Some((j, (lease,source,frontier,_)))=current.iter().copied().take(slots).enumerate()
            .find_map(|(j,c)|c.filter(|(lease,_,_,_)|matches(p,*lease)).map(|c|(j,c))) {
            handled[j]=true;
            if (!p.owed||p.active)&&(!forest_snow_schedule::budgeted_enabled()||snow.schedule.gpu_lease_alive(i,lease,frontier,tick)) {
                let eligible=play.pending.contains(&p.chunk)&&snow.active_refinement.get(&p.chunk).is_none_or(|retry|retry.eligible(frontier));
                let new_debt=eligible&&(!p.owed||p.frontier!=frontier);
                p.note_dirty(source,frontier,eligible);
                if new_debt{info!("SNOW_GPU_CPU_LEASE SUPPRESS chunk={:?} source={source} frontier={frontier} baseline={}",p.chunk,p.baseline_built_tick);}
                snow.cpu_heightfield_leases[i]=Some(p);
                continue;
            }
        }
        if p.active{info!("SNOW_GPU_CPU_LEASE REVOKE chunk={:?} frontier={} owed={}",p.chunk,p.frontier,p.owed);}
        p.active=false;
        // Independent source/stream invalidation retires only that proof.
        // Never create a receipt; reinstate actual pending work when live.
        let live=matches!(play.owner,SnowFrostOwner::Native{extended:Some(world),..} if world==p.world)
            &&p.epoch==epoch&&wanted.get(&p.chunk)==Some(&(p.parent,p.request));
        if p.owed&&live{
            if let SnowFrostOwner::Native{frontier,..}=play.owner{if let Some(source)=frontier.sequence{p.source=source;}}
            p.frontier=play.pending.frontier(p.chunk);play.pending.insert(p.chunk);
        }else if !live{p.owed=false;}
        snow.cpu_heightfield_leases[i]=Some(p);
    }
    for (j,lease) in current.into_iter().take(slots).enumerate(){
        let Some((lease,source,frontier,built_tick))=lease else{continue;};
        if handled[j]{continue;}
        let Some(i)=snow.cpu_heightfield_leases[..slots].iter().position(|p|p.is_none_or(|p|!p.active&&!p.owed))else{continue;};
        if forest_snow_schedule::budgeted_enabled()&&!snow.schedule.gpu_lease_alive(i,lease,frontier,tick){continue;}
        let id=lease.chunk;
        let eligible=play.pending.contains(&id)&&snow.active_refinement.get(&id).is_none_or(|retry|retry.eligible(frontier));
        let mut p=CpuHeightfieldLeaseProof{chunk:id,world:lease.world,epoch:lease.epoch,parent:lease.parent,request:lease.request,
            source,frontier,baseline_built_tick:built_tick,suppressed:0,submitted:0,discarded:0,recovered:0,owed:false,active:true};
        p.note_dirty(source,frontier,eligible);
        if eligible{info!("SNOW_GPU_CPU_LEASE SUPPRESS chunk={id:?} source={source} frontier={frontier} baseline={built_tick}");}
        snow.cpu_heightfield_leases[i]=Some(p);
    }
}
/// Native stage phase: all real Frost receipt changes have already happened.
/// Active dirty jobs keep priority; one Compact worker serves both lanes
/// (the original combined six-build budget remains for synchronous proof routes). Publication runs later in this
/// SAME stream set, never as a second terrain/visibility owner.
fn prepare_paired_snow(
    mut commands:Commands,mut meshes:ResMut<Assets<Mesh>>,mut stream:ResMut<GlobalStreamRender>,world:Res<WorldView>,pilot:Res<Pilot>,
    mut legacy:Option<ResMut<GlobePlay>>,mut session:Option<ResMut<NativeSessionPlay>>,fleet:Option<Res<fleet::Fleet>>,
    mut snow:ResMut<GlobeSnow>,parts:Query<(Entity,&GlobalStreamChunkPart)>,shells:Query<(&ChildOf,&Mesh3d,&Visibility)>,
    mut images:ResMut<Assets<Image>>,mut materials:ResMut<Assets<StandardMaterial>>,
    lease_read:forest_snow_heightfield_pilot::PilotWorkLeaseRead,earth_meshes:Query<&Mesh3d>,
    (book,loading):(Option<Res<cozy_menu::FieldState>>,Option<Res<cozy_menu::loading::LoadingScreen>>),
){
    if !stream.snow_pairing_enabled(){return;}
    game_cpu_span!("game_snow_paired_prepare");
    let tick=stream.stats().ticks;
    let mut profile=SnowStageProfiler::new("paired_prepare",tick);
    // Prior render ack may cover a new canonical receipt only through the
    // exact current contiguous journal, never from an old source stamp alone.
    let offered_lease=if gpu_cpu_lease_enabled()&&book.as_ref().is_none_or(|b|b.is_hidden())
        &&loading.as_ref().is_none_or(|l|!l.pending()&&!l.blocks_input()){
        lease_read.work_leases().map(|offer|offer.filter(|lease|session.as_deref().is_some_and(|p|
            !p.shop&&p.history_ready&&!p.fatal_visual&&p.bridge.fault().is_none()
                &&p.bridge.role()==SessionRole::Solo&&!p.bridge.station_solo_pending()&&!p.bridge.station_solo_seated()
                &&!p.bridge.local_split_selected()&&p.bridge.scene_world_identity()==Some(lease.world)
                &&p.bridge.source_sequence().is_some_and(|source|p.heightfield_journal.as_ref().is_some_and(|j|
                    j.covers_region(lease.lane,lease.journal_generation,lease.oldest_source,source))))))
    }else{[None;2]};
    let Some(mut play)=read_snow(legacy.as_deref_mut(),session.as_deref_mut(),fleet.as_ref().is_some_and(|f|f.seated()))else{
        clear_snow_rows(&mut commands,&mut meshes,&mut snow);
        profile.phase(SnowPhase::Permit);let _=stream.submit_snow_permits(tick,false,Vec::new());return;
    };
    if *play.fatal_visual{
        clear_snow_rows(&mut commands,&mut meshes,&mut snow);*play.snow_ready=false;
        profile.phase(SnowPhase::Permit);let _=stream.submit_snow_permits(tick,false,Vec::new());return;
    }
    if snow.frost_owner.is_some_and(|old|play.owner.replaces(old)){
        if let Some(slot)=play.trace_snow.as_deref_mut(){*slot=None;}
        // Source switched or rolled back since a previous successful build.
        // Publish revokes visible old pair this tick, then the new owner
        // builds exact hidden replacements on the next bounded stage.
        clear_snow_rows(&mut commands,&mut meshes,&mut snow);snow.frost_owner=Some(play.owner);*play.snow_ready=false;
        profile.phase(SnowPhase::Permit);let _=stream.submit_snow_permits(tick,false,Vec::new());stream.request_snow_pair_reset();return;
    }
    snow.frost_owner=Some(play.owner);
    let wanted=active_snow_wanted(&stream,&parts);
    snow.async_snow.retain_open_pairs(&wanted);
    let staged_jobs=stream.staged_snow_jobs().into_iter().filter(|(_,parent,request)|parts.get(*parent).is_ok_and(|(_,mark)|
        mark.staged&&mark.layer==StreamSurfaceLayer::Earth&&mark.request==*request)).collect::<Vec<_>>();
    let staged_wanted:BTreeMap<_,_>=staged_jobs.iter().map(|&(id,parent,request)|(id,(parent,request))).collect();
    prune_snow_rows(&mut commands,&mut meshes,&mut snow.resident,&wanted);
    prune_snow_rows(&mut commands,&mut meshes,&mut snow.staged,&staged_wanted);
    PendingSnowRefinement::retain_live(&mut snow.active_refinement, &wanted);
    PendingSnowRefinement::retain_live(&mut snow.staged_refinement, &staged_wanted);
    snow.retain_completed(&wanted,&staged_wanted);
    play.pending.retain_frontiers(|id|wanted.contains_key(&id)||staged_wanted.contains_key(&id));
    if staged_wanted.len()!=stream.staged_count(){
        // A foreign/lost actual Earth marker cannot become a fake permit.
        *play.status="Schnee-/Terrain-Freigabe: inkonsistente versteckte Erdteile".into();*play.fatal_visual=true;*play.snow_ready=false;
        clear_snow_rows(&mut commands,&mut meshes,&mut snow);profile.phase(SnowPhase::Permit);let _=stream.submit_snow_permits(tick,false,Vec::new());return;
    }
    if wanted.len()!=stream.active_count()||wanted.keys().any(|id|!snow.resident.get(id).is_some_and(|r|snow_row_actual(r,&meshes,&shells))){
        if let Some(slot)=play.trace_snow.as_deref_mut(){*slot=None;}
        // Never leave an orphaned visible Earth while a missing actual shell
        // is rebuilt under the budget. Recover the genuine owned roots as
        // hidden staging; no invented snow or missing child grants access.
        clear_snow_rows(&mut commands,&mut meshes,&mut snow);snow.frost_owner=Some(play.owner);*play.snow_ready=false;
        profile.phase(SnowPhase::Permit);let _=stream.submit_snow_permits(tick,false,Vec::new());stream.request_snow_pair_reset();return;
    }
    let lost_stage:Vec<_>=snow.staged.iter().filter(|(_,r)|!snow_row_actual(r,&meshes,&shells)).map(|(&id,_)|id).collect();
    for id in lost_stage{if let Some(row)=snow.staged.remove(&id){drop_snow(&mut commands,&mut meshes,row);}snow.staged_dirty.insert(id);}
    snow.staged_dirty.retain(|id|staged_wanted.contains_key(id));
    // Transfer exact real pending receipt IDs to BOTH pair records. Keep
    // old active pending until it is actually rebuilt; stage-only dirty
    // work lives in staged_dirty and cannot be accidentally forgotten.
    for &id in play.pending.iter(){if staged_wanted.contains_key(&id){snow.staged_dirty.insert(id);}}
    play.pending.retain(|id|wanted.contains_key(id));
    if let Some(rows)=play.trace_snow.as_deref_mut().and_then(Option::as_mut){
        rows.retain(|id,parent,request,frontier|play.pending.contains(&id)&&play.pending.frontier(id)==frontier
            &&wanted.get(&id)==Some(&(parent,request)));
    }
    refresh_gpu_cpu_lease(&mut snow,&mut play,&stream,&pilot,&wanted,&staged_wanted,offered_lease,&earth_meshes);
    if play.strict_session&&play.coverage.is_none()&&play.frost.is_compact()
        &&SnowAsync::enabled()&&std::ptr::eq(world.terrain.as_ref(),stream.terrain()){
        advance_async_paired_snow(
            &mut commands,&mut meshes,&mut images,&mut materials,&stream,&world,&pilot,
            &mut play,&mut snow,&wanted,&staged_wanted,&staged_jobs,&mut profile,
        );
    }else{
        // Explicit same-build comparison, old historical proof/coverage,
        // legacy deep-copy storage or a foreign terrain identity: keep
        // the deterministic existing synchronous path, not a second owner.
        if let Some(slot)=play.trace_snow.as_deref_mut(){*slot=None;}
        if snow.async_snow.busy(){snow.cancel_active_group();snow.async_snow.invalidate();}
        let mut budget=SnowFrameBudget::new(SNOW_BUILDS_PER_FRAME,std::time::Duration::from_millis(3));
        let material=snow.material.clone();
        for (id,parent,request) in active_snow_jobs(&wanted,&snow,&play,&stream,&pilot){
            profile.phase(SnowPhase::Selection);
            if !budget.begin_job(){break;}
            profile.phase(SnowPhase::Build);profile.attempt();
            snow.gpu_cpu_submit(id,parent,request,play.pending.frontier(id));
            let mut retry = snow.take_refinement(false,id,parent,request,play.pending.frontier(id));
            let candidate=build_snow_candidate(&stream,&world,&play,id,request,snow.resident.get(&id),&mut retry);
            profile.phase(SnowPhase::Publication);
            let result=match candidate {
                Ok(SnowCandidate::Ready(mesh,refined)) => spawn_snow_candidate(&mut commands,&mut meshes,&mut images,&mut materials,&stream,&world,&play,&material,id,parent,request,mesh,refined,retry.simple_visual),
                Ok(SnowCandidate::Deferred(detail)|SnowCandidate::DeferredPaged(detail,_)) => {
                    *play.status = format!("Schneedarstellung wird verfeinert: {id:?}");
                    *play.snow_ready = false;
                    play.pending.insert(id);
                    if retry.defer(&mut snow.active_refinement,id,&detail) {
                        *play.status=format!("Schneedarstellung bleibt unvollstaendig: {id:?}");
                    }
                    continue;
                }
                Err(e) => Err(e),
            };
            match result{
                Ok(row)=>{snow.remember_refinement(false,id,retry,stream.stats().ticks);if let Some(old)=snow.resident.insert(id,row){drop_snow(&mut commands,&mut meshes,old);}play.pending.remove(&id);snow.gpu_cpu_publish(id,parent,request,play.pending.frontier(id));},
                Err(e)=>{snow_build_error(&mut play,id,e);break;},
            }
        }
        if !*play.fatal_visual{
            // Existing stream priority covers missing near chunks/edge blockers
            // before far changes. A still-dirty old active record cannot lose
            // a competing staged-dirty bit when one build exhausts the budget.
            for (id,parent,request) in staged_jobs{
                profile.phase(SnowPhase::Selection);
                if play.pending.contains(&id)||snow.staged.contains_key(&id)&&!snow.staged_dirty.contains(&id)
                    ||snow.staged_refinement.get(&id).is_some_and(|retry|!retry.eligible(play.pending.frontier(id))){continue;}
                if !budget.begin_job(){break;}
                profile.phase(SnowPhase::Build);profile.attempt();
                let mut retry = snow.take_refinement(true,id,parent,request,play.pending.frontier(id));
                let candidate=build_snow_candidate(&stream,&world,&play,id,request,snow.staged.get(&id),&mut retry);
                profile.phase(SnowPhase::Publication);
                let result=match candidate {
                    Ok(SnowCandidate::Ready(mesh,refined)) => spawn_snow_candidate(&mut commands,&mut meshes,&mut images,&mut materials,&stream,&world,&play,&material,id,parent,request,mesh,refined,retry.simple_visual),
                    Ok(SnowCandidate::Deferred(detail)|SnowCandidate::DeferredPaged(detail,_)) => {
                        snow.staged_dirty.insert(id);
                        if retry.defer(&mut snow.staged_refinement,id,&detail) {
                            *play.status=format!("Schneedarstellung bleibt unvollstaendig: {id:?}");
                        }
                        continue;
                    }
                    Err(e) => Err(e),
                };
                match result{
                    Ok(row)=>{snow.remember_refinement(true,id,retry,stream.stats().ticks);if let Some(old)=snow.staged.insert(id,row){drop_snow(&mut commands,&mut meshes,old);}snow.staged_dirty.remove(&id);},
                    Err(e)=>{snow_build_error(&mut play,id,e);break;},
                }
            }
        }
    }
    profile.phase(SnowPhase::Permit);
    let valid=!*play.fatal_visual;
    let permits=if valid{snow.staged.iter().filter(|(id,r)|!snow.async_snow.has_open_edge(**id)&&!snow.staged_dirty.contains(id)&&!play.pending.contains(id)&&staged_wanted.get(id)==Some(&(r.parent,r.request)))
        .map(|(_,r)|SnowPairPermit{request:r.request,earth:r.parent,shell:r.part.clone(),built_tick:r.built_tick}).collect()}else{Vec::new()};
    if let Err(e)=stream.submit_snow_permits(tick,valid,permits){
        *play.status=format!("Schnee-/Terrain-Freigabe: {e}");*play.fatal_visual=true;*play.snow_ready=false;
        let _=stream.submit_snow_permits(tick,false,Vec::new());
    }else if stream.terrain_fade_enabled(){
        // Same actual canonical Frost read, same current SnowCandidate rows
        // and dirty receipt frontier as the real E245 publication. The old
        // prior visual admission alone never certifies this new frame.
        let mut lookup=ResidentFrostLookup::new(play.frost);
        let grid=stream.state().grid();
        let rows=if valid&&play.strict_session&&play.coverage.is_none(){
            stream.terrain_fade_admissions().into_iter().filter(|a|{
                let id=a.chunk();
                !play.pending.contains(&id)&&!snow.staged_dirty.contains(&id)
                    &&snow.resident.get(&id).is_some_and(|r|terrain_fade_snow_row_matches(r,&a.old)&&snow_row_actual(r,&meshes,&shells))
                    &&snow.staged.get(&id).is_some_and(|r|r.built_tick<tick&&terrain_fade_snow_row_matches(r,&a.new)&&snow_row_actual(r,&meshes,&shells))
                    &&lookup.intersects_chunk(grid,id)==Ok(Some(false))
            }).collect()
        }else{Vec::new()};
        // Optional retirement cannot fail the established atomic publication.
        let _=stream.submit_terrain_fade_pristine(tick,rows);
    }
}
/// Existing post-stream system remains the dependency for HUD, tools, weather
/// and Fleet. Paired mode only adopts the exact just-published staged rows;
/// old historical proof callers continue the original active-only path.
fn sync_snow(
    mut commands:Commands,mut meshes:ResMut<Assets<Mesh>>,mut stream:ResMut<GlobalStreamRender>,world:Res<WorldView>,pilot:Res<Pilot>,
    mut legacy:Option<ResMut<GlobePlay>>,mut session:Option<ResMut<NativeSessionPlay>>,fleet:Option<Res<fleet::Fleet>>,
    mut snow:ResMut<GlobeSnow>,parts:Query<(Entity,&GlobalStreamChunkPart)>,mut images:ResMut<Assets<Image>>,mut materials:ResMut<Assets<StandardMaterial>>,
){
    game_cpu_span!("game_snow_sync_adopt");
    let mut profile=SnowStageProfiler::new(if stream.snow_pairing_enabled(){"paired_adopt"}else{"legacy_sync"},stream.stats().ticks);
    let Some(mut play)=read_snow(legacy.as_deref_mut(),session.as_deref_mut(),fleet.as_ref().is_some_and(|f|f.seated()))else{
        clear_snow_rows(&mut commands,&mut meshes,&mut snow);return;
    };
    let wanted=active_snow_wanted(&stream,&parts);
    if stream.snow_pairing_enabled(){
        // Move only the actual matching parent published by the sole stream.
        // Its old Earth child was recursively removed; release only its owned
        // mesh handle, not the new child's mesh or shared material.
        let published:Vec<_>=snow.staged.iter().filter(|(id,r)|wanted.get(id)==Some(&(r.parent,r.request))).map(|(&id,_)|id).collect();
        profile.phase(SnowPhase::Publication);
        for id in published{
            let row=snow.staged.remove(&id).expect("actual paired staged row");snow.staged_dirty.remove(&id);
            snow.completed_refinement.remove(&(false,id));
            if let Some(cache)=snow.completed_refinement.remove(&(true,id)) {
                if cache.parent==row.parent && cache.request==row.request { snow.completed_refinement.insert((false,id),cache); }
            }
            if let Some(old)=snow.resident.insert(id,row){
                let claim=snow.resident.get(&id).and_then(|next|old.part.as_ref().zip(next.part.as_ref())
                    .and_then(|(old_shell,new_shell)|stream.claim_terrain_fade_shell(old.request,old.parent,old_shell,
                        next.request,next.parent,new_shell)));
                if let Some(marker)=claim{
                    // The retired stream lease now owns the exact old shell
                    // handle and root. Drop only the row, not its Mesh asset.
                    commands.entity(marker.old_earth).insert(marker);
                }else{drop_snow(&mut commands,&mut meshes,old);}
            }
        }
        profile.phase(SnowPhase::Selection);
        prune_snow_rows(&mut commands,&mut meshes,&mut snow.resident,&wanted);
        for p in snow.cpu_heightfield_leases.iter_mut().flatten().filter(|p|wanted.get(&p.chunk)!=Some(&(p.parent,p.request))){p.active=false;p.owed=false;}
        let staged_wanted:BTreeMap<_,_>=stream.staged_snow_jobs().into_iter().map(|(id,parent,request)|(id,(parent,request))).collect();
        prune_snow_rows(&mut commands,&mut meshes,&mut snow.staged,&staged_wanted);
        snow.staged_dirty.retain(|id|staged_wanted.contains_key(id));
        PendingSnowRefinement::retain_live(&mut snow.active_refinement, &wanted);
        PendingSnowRefinement::retain_live(&mut snow.staged_refinement, &staged_wanted);
        snow.retain_completed(&wanted,&staged_wanted);
        play.pending.retain_frontiers(|id|wanted.contains_key(&id)||staged_wanted.contains_key(&id));
        // Their real active parent/request still matches the previously
        // published shell; no stale/replaced world, hidden LOD or missing row.
        // The shell has SceneContactTag::Ignore; contact/economy continue to
        // use the actual canonical Frost and current object-scene witnesses.
        let local_cell=stream.state().grid().cell_for(pilot.dir);
        let resident=!*play.fatal_visual&&local_cell.is_some_and(|id|
            snow.resident.get(&id).is_some_and(|r|wanted.get(&id)==Some(&(r.parent,r.request))));
        *play.snow_ready=resident&&local_cell.is_some_and(|id|!play.pending.contains(&id));
        if let Some(exact)=play.snow_exact_ready.as_deref_mut(){*exact=*play.snow_ready&&local_cell.is_some_and(|id|snow.resident.get(&id).is_some_and(|r|!r.simple_visual));}
        if let Some(local)=play.local_resident_ready.as_deref_mut(){*local=resident;}
        return;
    }
    snow.cpu_heightfield_leases=[None;2];
    // Historical opt-out preserves existing mesh timing and proof contract.
    // Unloaded pending IDs need no history: future residency reads the actual
    // current Frost again, so this set is bounded by the current streamer.
    prune_snow_rows(&mut commands,&mut meshes,&mut snow.resident,&wanted);
    if snow.frost_owner.is_some_and(|old|play.owner.replaces(old)) {
        clear_snow_rows(&mut commands,&mut meshes,&mut snow);
    }
    snow.frost_owner=Some(play.owner);
    PendingSnowRefinement::retain_live(&mut snow.active_refinement,&wanted);
    snow.staged_refinement.clear();
    snow.retain_completed(&wanted,&BTreeMap::new());
    play.pending.retain_frontiers(|id|wanted.contains_key(&id));
    play.pending.retain(|id|wanted.contains_key(id));
    let material=snow.material.clone();
    for (id,parent,request) in active_snow_jobs(&wanted,&snow,&play,&stream,&pilot).into_iter().take(SNOW_BUILDS_PER_FRAME){
        profile.phase(SnowPhase::Selection);
        profile.phase(SnowPhase::Build);profile.attempt();
        let mut retry = snow.take_refinement(false,id,parent,request,play.pending.frontier(id));
        let candidate=build_snow_candidate(&stream,&world,&play,id,request,snow.resident.get(&id),&mut retry);
        profile.phase(SnowPhase::Publication);
        let result=match candidate {
            Ok(SnowCandidate::Ready(mesh,refined)) => spawn_snow_candidate(&mut commands,&mut meshes,&mut images,&mut materials,&stream,&world,&play,&material,id,parent,request,mesh,refined,retry.simple_visual),
            Ok(SnowCandidate::Deferred(detail)|SnowCandidate::DeferredPaged(detail,_)) => {
                *play.status = format!("Schneedarstellung wird verfeinert: {id:?}");
                *play.snow_ready = false;
                play.pending.insert(id);
                if retry.defer(&mut snow.active_refinement,id,&detail) {
                    *play.status=format!("Schneedarstellung bleibt unvollstaendig: {id:?}");
                }
                continue;
            }
            Err(e) => Err(e),
        };
        match result{
            Ok(row)=>{snow.remember_refinement(false,id,retry,stream.stats().ticks);if let Some(old)=snow.resident.insert(id,row){drop_snow(&mut commands,&mut meshes,old);}play.pending.remove(&id);snow.gpu_cpu_publish(id,parent,request,play.pending.frontier(id));},
            Err(e)=>{snow_build_error(&mut play,id,e);break;},
        }
    }
    profile.phase(SnowPhase::Selection);
    *play.snow_ready=!*play.fatal_visual&&stream.state().grid().cell_for(pilot.dir).is_some_and(|id|snow.resident.contains_key(&id)&&(!play.strict_session||!play.pending.contains(&id)));
    if let Some(exact)=play.snow_exact_ready.as_deref_mut(){*exact=*play.snow_ready&&stream.state().grid().cell_for(pilot.dir).is_some_and(|id|snow.resident.get(&id).is_some_and(|r|!r.simple_visual));}
}

fn globe_audio(
    time: Res<Time>,
    mut commands: Commands,
    clips: Res<Assets<pcm::PcmClip>>,
    cues: Option<Res<GlobalAudioCues>>,
    play: Res<GlobePlay>,
    mut audio: Local<GlobalPreviewAudio>,
) {
    let Some(cues) = cues else {
        return;
    };
    let movement = play.runtime.movement();
    let tool = play.economy.selected();
    audio.tick_active(
        &mut commands,
        &clips,
        &cues,
        &play.frost,
        GlobalAudioFrame {
            dt_s: time.delta_secs(),
            body_direction: movement.direction(),
            distance_m: play.grounded_distance,
            grounded: movement.grounded(),
            world_epoch: 1,
            heat: None,
        },
        GlobalToolAudioInput {
            controls_enabled: play.foot_controls,
            held: play.foot_held,
            selected_index: play.economy.selected_index(),
            tool_id: &tool.id,
            pulse_s: tool.pulse_s,
            supported: tool.supported,
            confirmed_change: play.foot_receipt,
        },
        GlobalAudioConfig::default(),
    );
}

fn complete_hud(
    play: Res<GlobePlay>,
    world: Res<WorldView>,
    pilot: Res<Pilot>,
    preview: Res<CompletePreview>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut hud: ResMut<cozy_hud::HudSnapshot>,
    mut viewport: ResMut<cozy_hud::HudViewport>,
    mut legacy: Single<&mut Visibility, With<GlobalHudPanel>>,
) {
    viewport.0 = Vec2::new(window.width(), window.height());
    // The existing real tool shop is text driven; retain it when explicitly
    // opened rather than removing the purchase UI or overlaying two HUDs.
    **legacy = if play.shop { Visibility::Inherited } else { Visibility::Hidden };
    let scan_direction = play.foot_tool.and_then(|t| match t.contact {
        ToolContact::Ground { contact, .. } => Some(contact.direction), _ => None,
    });
    *hud = global_cozy_hud::snapshot(global_cozy_hud::GlobalHudRead {
        active: !play.shop,
        vehicle_mode: preview.fleet_owns_input,
        economy: Some(&play.economy),
        selected_tool: Some(play.economy.selected()),
        story: None, // no fake story owner in this sandbox
        surface: Some(&play.frost),
        layout: &world.layout,
        direction: pilot.dir,
        scan_direction,
        reticle: pilot.captured && !preview.third_person && !preview.fleet_owns_input,
        reduced_motion: false,
        notice: if !play.status.is_empty() {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            play.status.hash(&mut h);
            Some(cozy_hud::NoticeView { id: h.finish(), text: play.status.clone() })
        } else if !preview.fleet_owns_input {
            Some(cozy_hud::NoticeView { id: if preview.third_person { 2 } else { 1 },
                text: if preview.third_person { "F6: Ego-Ansicht und Auftauen".into() }
                else { "F6: Spielfigur • B: Werkzeuge • G: Fahrzeuge".into() } })
        } else { None },
    });
}
fn globe_hud(
    world: Res<WorldView>,
    pilot: Res<Pilot>,
    stream: Res<GlobalStreamRender>,
    play: Res<GlobePlay>,
    snow: Res<GlobeSnow>,
    mut hud: Single<&mut Text, With<GlobalHud>>,
) {
    let balance = if play.economy.sandbox() {
        "Sandbox".into()
    } else {
        format!("{:.2} €", play.economy.balance())
    };
    let loading = if !stream.observers_ready() || !play.snow_ready {
        " | lädt Terrain/Schnee"
    } else {
        ""
    };
    let mut text = format!(
        "WALDPLANET – Kugel / Spielprobe\nWärme: {} | {:.3} m² frei | {}{}\n{} Siedlungen sichtbar | {:.1} m gelaufen | {} Schneekacheln\nKlick: Maus | WASD | Shift: Sprint | Strg: Bücken | Leertaste: Sprung\nLMB halten: Wärme (Atem: nah am Boden) | B: Shop | Esc: Maus frei",
        play.economy.selected().name,
        play.economy.area(),
        balance,
        loading,
        world.villages.len(),
        pilot.distance,
        snow.resident.len()
    );
    if play.shop {
        text.push_str("\n\nWERKZEUGE | ↑/↓: Auswahl | Enter: Kaufen/Ausrüsten | B: Schließen");
        let count = play.economy.tools().len();
        let first = play
            .shop_cursor
            .saturating_sub(3)
            .min(count.saturating_sub(7));
        for (i, t) in play.economy.tools().iter().enumerate().skip(first).take(7) {
            let status = if !t.supported {
                "noch nicht verfügbar".into()
            } else if play.economy.is_owned(i) {
                "im Besitz".into()
            } else {
                format!("{:.2} €", t.price)
            };
            text.push_str(&format!(
                "\n{} {} — {}",
                if i == play.shop_cursor { ">" } else { " " },
                t.name,
                status
            ));
        }
    }
    if !play.status.is_empty() {
        text.push_str(&format!("\n{}", play.status));
    }
    text.push_str("\nKugel-Vorschau: Save, Coop und lokale Dach-/Baumschmelze noch offen.");
    hud.0 = text;
}

/// Independent visual contact diagnostic using the actual installed Mesh
/// vertex positions, not a resampled analytical terrain. Body-space origin
/// is the same immutable chunk anchor used by its parent render transform.
fn rendered_ray_distance(
    mesh: &Mesh,
    chunk_origin: DVec3,
    origin: DVec3,
    ray: DVec3,
) -> Option<f64> {
    use bevy::mesh::{Indices, VertexAttributeValues};
    let VertexAttributeValues::Float32x3(positions) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)?
    else {
        return None;
    };
    let index_at = |i: usize| match mesh.indices() {
        Some(Indices::U16(v)) => v.get(i).map(|x| *x as usize),
        Some(Indices::U32(v)) => v.get(i).map(|x| *x as usize),
        None => (i < positions.len()).then_some(i),
    };
    let count = mesh.indices().map_or(positions.len(), |i| i.len());
    let mut nearest = None::<f64>;
    let origin = origin - chunk_origin;
    for i in (0..count / 3 * 3).step_by(3) {
        let [Some(a), Some(b), Some(c)] = [index_at(i), index_at(i + 1), index_at(i + 2)] else {
            continue;
        };
        let [Some(a), Some(b), Some(c)] = [positions.get(a), positions.get(b), positions.get(c)]
        else {
            continue;
        };
        let a = Vec3::from_array(*a).as_dvec3();
        let b = Vec3::from_array(*b).as_dvec3();
        let c = Vec3::from_array(*c).as_dvec3();
        let e1 = b - a;
        let e2 = c - a;
        let p = ray.cross(e2);
        let det = e1.dot(p);
        if det <= 1e-12 {
            continue;
        } // match outward front faces, no double-sided proxy
        let t = origin - a;
        let u = t.dot(p) / det;
        if !(0. ..=1.).contains(&u) {
            continue;
        }
        let q = t.cross(e1);
        let v = ray.dot(q) / det;
        if v < 0. || u + v > 1. {
            continue;
        }
        let d = e2.dot(q) / det;
        if d >= 0. && nearest.is_none_or(|old| d < old) {
            nearest = Some(d);
        }
    }
    nearest
}
fn globe_visible_rays(
    stream: &GlobalStreamRender,
    play: &GlobePlay,
    snow: &GlobeSnow,
    meshes: &Assets<Mesh>,
    earth_mesh: &Query<&Mesh3d>,
) -> (usize, Option<f64>, Option<f64>, Option<u8>) {
    let pose = play.runtime.camera();
    let grid = stream.state().grid();
    let up = pose.right.cross(pose.forward).normalize();
    let nearby = snow
        .resident
        .iter()
        .filter_map(|(&id, r)| {
            let bounds = grid.bounds(id)?;
            if bounds.lower_distance_m(pose.origin_body.normalize(), RADIUS) > 2. {
                return None;
            }
            let origin = stream.terrain().ground_position(bounds.center)?;
            let e = earth_mesh.get(r.parent).ok().and_then(|h| meshes.get(&h.0));
            let s = r.part.as_ref().and_then(|(_, h)| meshes.get(h));
            Some((origin, e, s))
        })
        .collect::<Vec<_>>();
    let mut clear = 0;
    let mut center = (None, None, None);
    for y in -2..=2 {
        for x in -2..=2 {
            let ray = (pose.forward + pose.right * (x as f64 * 0.035) + up * (y as f64 * 0.035))
                .normalize();
            let first = |is_snow: bool| {
                nearby
                    .iter()
                    .filter_map(|(origin, e, s)| {
                        let mesh = if is_snow { *s } else { *e }?;
                        rendered_ray_distance(mesh, *origin, pose.origin_body, ray)
                    })
                    .reduce(f64::min)
            };
            let e = first(false);
            let s = first(true);
            let scalar = e.and_then(|d| play.frost.frost_at(pose.origin_body + ray * d));
            if let Some(earth) = e
                && scalar == Some(0)
                && s.is_none_or(|snow| snow >= earth - 0.0002)
            {
                clear += 1;
            }
            if x == 0 && y == 0 {
                center = (e, s, scalar);
            }
        }
    }
    (clear, center.0, center.1, center.2)
}
fn next_proof_road(
    layout: &ForestLayout,
    target: DVec3,
    previous: DVec3,
    heading: DVec3,
) -> Option<DVec3> {
    // Walk the seeded graph; stable IDs break equal-turn ties. Only select a
    // real outgoing authored road, never invent a straight world shortcut.
    let mut choices = layout
        .roads()
        .iter()
        .filter_map(|r| {
            let next = if r.start.dot(target) > 1. - 1e-12 {
                r.end
            } else if r.end.dot(target) > 1. - 1e-12 {
                r.start
            } else {
                return None;
            };
            if next.dot(previous) > 1. - 1e-12 {
                return None;
            }
            Some((next, tangent(next, target).dot(heading), r.id))
        })
        .collect::<Vec<_>>();
    choices.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.2.cmp(&b.2)));
    choices.first().map(|x| x.0)
}

fn globe_gameplay_proof(
    time: Res<Time>,
    mut proof: ResMut<GameplayProof>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
    stream: Res<GlobalStreamRender>,
    world: Res<WorldView>,
    play: Res<GlobePlay>,
    snow: Res<GlobeSnow>,
    meshes: Res<Assets<Mesh>>,
    earth_mesh: Query<&Mesh3d>,
) {
    let now = time.elapsed_secs_f64();
    let origin = *proof.start.get_or_insert(now);
    let t = now - origin;
    let take = |commands: &mut Commands, path: PathBuf| {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    };
    if play.fatal_visual {
        panic!("globe proof snow failure: {}", play.status);
    }
    if proof.phase == 4 && arc(play.runtime.movement().direction(), proof.route_target) < 1.1 {
        let old = proof.route_target;
        let next = next_proof_road(
            &world.layout,
            old,
            proof.route_previous,
            play.runtime.movement().heading(),
        )
        .unwrap_or(proof.route_previous);
        proof.route_previous = old;
        proof.route_target = next;
        println!("E247_GLOBE_ROAD_NEXT target={:?}", next);
    }
    if proof.phase == 0
        && t > 15.
        && play.snow_ready
        && stream.active_count() > 20
        && snow.resident.len() >= 20
        && world.center.is_some()
    {
        take(&mut commands, proof.out.join("01-frozen-globe.png"));
        proof.phase = 1;
        proof.at_phase = now;
    } else if proof.phase == 1 && now - proof.at_phase > 0.8 {
        let (clear, e, s, d) = globe_visible_rays(&stream, &play, &snow, &meshes, &earth_mesh);
        println!(
            "E247_GLOBE_VISUAL_RAY stage=before clear_rays={clear} earth={e:?} snow={s:?} scalar={d:?}"
        );
        take(&mut commands, proof.out.join("02-before-breath.png"));
        proof.phase = 2;
        proof.at_phase = now;
    } else if proof.phase == 2 && now - proof.at_phase > 2. && play.economy.area() > 0.009 {
        proof.first_area = play.economy.area();
        proof.zero_at_first = play.zero_receipts;
        proof.exposed_at_first = play.exposed_ground_frames;
        proof.first_direction = play.runtime.movement().direction();
        proof.first_ground = world
            .terrain
            .ground_position(proof.first_direction)
            .unwrap();
        let refined = snow.resident.values().map(|r| r.refined).sum::<usize>();
        println!(
            "E247_GLOBE_FIRST area={:.9} receipts={} refined_triangles={refined}",
            proof.first_area, play.total_receipts
        );
        assert!(
            refined > 0,
            "first receipt had no visible exact contour mesh"
        );
        let (clear, e, s, d) = globe_visible_rays(&stream, &play, &snow, &meshes, &earth_mesh);
        println!(
            "E247_GLOBE_VISUAL_RAY stage=after clear_rays={clear} earth={e:?} snow={s:?} scalar={d:?}"
        );
        take(&mut commands, proof.out.join("03-first-thaw.png"));
        // Actual indexed clear terrain rays must be discoverable close to
        // the unchanged reticle; refined-triangle count alone is insufficient.
        if clear == 0 {
            warn!("globe native visual contact unresolved despite receipt; not a visual pass");
        }
        proof.phase = 3;
        proof.at_phase = now;
    } else if proof.phase == 3
        && now - proof.at_phase > 1.6
        && (play.zero_receipts > proof.zero_at_first
            || play.exposed_ground_frames > proof.exposed_at_first)
    {
        assert!(
            play.zero_receipts > proof.zero_at_first
                || play.exposed_ground_frames > proof.exposed_at_first,
            "same stationary input produced neither zero receipt nor exposed-ground rejection"
        );
        assert_eq!(
            play.economy.area().to_bits(),
            proof.first_area.to_bits(),
            "stationary duplicate paid again"
        );
        let (clear, e, s, d) = globe_visible_rays(&stream, &play, &snow, &meshes, &earth_mesh);
        println!(
            "E247_GLOBE_VISUAL_RAY stage=stationary_repeat clear_rays={clear} earth={e:?} snow={s:?} scalar={d:?}"
        );
        assert!(
            clear > 0,
            "stationary repeat restored an opaque snow occluder over confirmed clear earth"
        );
        println!(
            "E247_GLOBE_DUPLICATE area_before={:.9} area_after={:.9} zero_receipts={} exposed_ground_frames={} new_area=0 ledger_unchanged=true",
            proof.first_area,
            play.economy.area(),
            play.zero_receipts - proof.zero_at_first,
            play.exposed_ground_frames - proof.exposed_at_first
        );
        proof.phase = 4;
        proof.at_phase = now;
    } else if proof.phase == 4
        && play.economy.balance() >= play.economy.tools()[1].price
        && play.runtime.movement().distance_m() > 0.4
    {
        proof.phase = 5;
        proof.at_phase = now;
    } else if proof.phase == 5 && now - proof.at_phase > 1. && play.economy.is_owned(1) {
        assert_eq!(
            world
                .terrain
                .ground_position(proof.first_direction)
                .unwrap(),
            proof.first_ground
        );
        assert!(play.economy.area() >= proof.first_area);
        println!(
            "E247_GLOBE_PLAY area={:.9} cash={:.9} tool={} distance={:.3} receipts={} snow_chunks={} earth_unchanged=true",
            play.economy.area(),
            play.economy.balance(),
            play.economy.selected().id,
            play.runtime.movement().distance_m(),
            play.total_receipts,
            snow.resident.len()
        );
        take(&mut commands, proof.out.join("04-walk-thaw-buy.png"));
        proof.phase = 6;
        proof.at_phase = now;
    } else if proof.phase == 6 && now - proof.at_phase > 1. {
        exit.write(AppExit::Success);
        proof.phase = 7;
    }
    if t > 110. && proof.phase < 7 {
        panic!(
            "globe gameplay proof incomplete: phase={} area={} status={}",
            proof.phase,
            play.economy.area(),
            play.status
        );
    }
}

#[test]
fn actual_globe_play_receipt_rebuilds_resident_opaque_snow_not_earth() {
    let terrain = Arc::new(ForestTerrain::new(42, RADIUS).unwrap());
    let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
    let home = *layout.villages().iter().find(|h| h.is_homebase).unwrap();
    let endpoint = layout
        .roads()
        .iter()
        .find_map(|r| {
            if r.from == home.node {
                Some(r.end)
            } else if r.to == home.node {
                Some(r.start)
            } else {
                None
            }
        })
        .unwrap();
    let start = step_dir(home.direction, tangent(endpoint, home.direction), 10.);
    let foot = terrain.ground_position(start).unwrap();
    let frame = LocalFrame::from_radial(foot, start).unwrap();
    let heading = tangent(home.direction, start);
    let root=fixture_asset_root();
    bind_native_asset_root(&root).expect("actual movement fixture asset root");
    let runtime = GlobalGameplayRuntime::new(
        &terrain,
        &WorldSupport::default(),
        start,
        heading,
        -0.07,
        movement_settings(),
        SNOW_M,
    )
    .unwrap();
    let economy = ForestEconomy::load(&root, false).expect("actual balancing");
    let mut mats = Assets::<StandardMaterial>::default();
    let material = mats.add(StandardMaterial::default());
    let settings = streaming::StreamingSettings::default();
    let mut stream = GlobalStreamRender::new(
        1,
        Arc::clone(&terrain),
        settings,
        frame,
        GlobalStreamMaterials {
            earth: material.clone(),
            water: material.clone(),
        },
        GlobalStreamBudget::default(),
    )
    .unwrap();
    stream.set_observers(&[start]).unwrap();
    let chunk = stream.state().grid().cell_for(start).unwrap();
    let mut app = App::new();
    app.insert_resource(Assets::<Mesh>::default())
        .insert_resource(Assets::<Image>::default())
        .insert_resource(mats)
        .insert_resource(stream)
        .insert_resource(WorldView {
            terrain: Arc::clone(&terrain),
            layout: Arc::new(layout),
            support: WorldSupport::default(),
            center: Some(start),
            entities: vec![],
            villages: vec![],
            woody: vec![],
        })
        .insert_resource(Pilot {
            dir: start,
            heading,
            pitch: -0.07,
            captured: false,
            frame,
            distance: 0.,
        })
        .insert_resource(GlobePlay {
            runtime,
            frost: FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap(),
            economy,
            object_marks: GlobalObjectMarks::default(),
            last_vehicle_witness: None,
            queued_foot: None,
            object_scene_frame: None,
            visual_change_sequence: 0,
            exposed_ground_frames: 0,
            coverage: None,
            pending: SnowDirtyQueue::default(),
            snow_ready: false,
            revision: 0,
            total_receipts: 0,
            zero_receipts: 0,
            grounded_distance: 0.,
            valid_contact: false,
            foot_tool: None,
            foot_use: ToolUse::default(),
            foot_controls: false,
            foot_held: false,
            foot_receipt: None,
            shop: false,
            shop_cursor: 0,
            status: String::new(),
            fatal_visual: false,
            root,
        })
        .insert_resource(GlobeSnow {
            material,
            resident: BTreeMap::new(),staged:BTreeMap::new(),staged_dirty:BTreeSet::new(),active_refinement:BTreeMap::new(),staged_refinement:BTreeMap::new(),completed_refinement:BTreeMap::new(),frost_owner:None,async_snow:SnowAsync::default(),schedule:SnowScheduler::default(),active_group_cancel:None,cpu_heightfield_leases:[None;2],
        })
        .add_plugins(GlobalStreamingRenderPlugin)
        .add_systems(Update, sync_snow.after(GlobalStreamingRenderSet));
    for _ in 0..130 {
        app.update();
        let stream = app.world().resource::<GlobalStreamRender>();
        if stream.active_count() >= 195
            && stream.staged_count() == 0
            && app.world().resource::<GlobeSnow>().resident.len() == stream.active_count()
        {
            break;
        }
    }
    let stream = app.world().resource::<GlobalStreamRender>();
    println!(
        "GLOBE_CPU_SETTLED active={} staged={} snow={}",
        stream.active_count(),
        stream.staged_count(),
        app.world().resource::<GlobeSnow>().resident.len()
    );
    assert!(stream.active_count() >= 195 && stream.staged_count() == 0);
    assert!(app.world().resource::<GlobePlay>().snow_ready);
    let before = app
        .world()
        .resource::<GlobalStreamRender>()
        .active_entities(chunk)
        .unwrap()
        .0;
    let old_mesh = app.world().resource::<GlobeSnow>().resident[&chunk]
        .part
        .as_ref()
        .unwrap()
        .1
        .clone();
    let original_earth = app.world().get::<Mesh3d>(before).unwrap().0.clone();
    app.world_mut()
        .resource_scope(|world, mut play: Mut<GlobePlay>| {
            let stream = world.resource::<GlobalStreamRender>();
            let view = world.resource::<WorldView>();
            let pitch = play.runtime.movement().pitch();
            let GloboParts {
                runtime,
                frost,
                economy,
            } = split_play(&mut play);
            let out = runtime
                .tick(
                    &view.terrain,
                    &view.support,
                    frost,
                    economy,
                    RuntimeInput {
                        movement: MovementInput {
                            crouch: true,
                            pitch_rad: -movement_settings().max_pitch_rad - pitch,
                            ..default()
                        },
                        heat_held: true,
                        ..default()
                    },
                    0.20,
                    |_, _| false,
                    |_, _| None,
                    |_, _| {},
                )
                .expect("actual movement/heat tick");
            assert!(
                out.heat.newly_thawed_m2() > 0.009,
                "no real breath receipt: {:?}",
                out.heat
            );
            for r in out.heat.receipts {
                if r.delta.changed_cells > 0 {
                    play.notice_delta(&r.delta, stream).unwrap();
                }
            }
        });
    for _ in 0..8 {
        app.update();
        if app.world().resource::<GlobePlay>().pending.is_empty() {
            break;
        }
    }
    let play = app.world().resource::<GlobePlay>();
    assert!(!play.fatal_visual, "{}", play.status);
    assert!(play.pending.is_empty());
    assert!(play.economy.area() > 0.009);
    assert_eq!(terrain.ground_position(start).unwrap(), foot);
    let snow = app.world().resource::<GlobeSnow>();
    // The true contact can fall in an adjacent chunk at a seam. At least one
    // exact resident must exist, while the actual original earth never moves.
    assert!(snow.resident.values().map(|r| r.refined).sum::<usize>() > 0);
    assert_eq!(app.world().get::<Mesh3d>(before).unwrap().0, original_earth);
    for r in snow.resident.values() {
        if let Some((entity, _)) = &r.part {
            assert_eq!(
                app.world().get::<ChildOf>(*entity).unwrap().parent(),
                r.parent
            );
        }
    }
    let dirty = app
        .world()
        .resource::<GlobalStreamRender>()
        .state()
        .grid()
        .cell_for(start)
        .unwrap();
    if snow.resident[&dirty]
        .part
        .as_ref()
        .is_some_and(|(_, h)| *h != old_mesh)
    {
        assert!(
            app.world()
                .resource::<Assets<Mesh>>()
                .get(&old_mesh)
                .is_none()
        );
    }
    fn check_visual(app: &mut App, label: &str) -> usize {
        use bevy::ecs::system::RunSystemOnce;
        let (clear, e, s, d) = app
            .world_mut()
            .run_system_once(
                |stream: Res<GlobalStreamRender>,
                 play: Res<GlobePlay>,
                 snow: Res<GlobeSnow>,
                 meshes: Res<Assets<Mesh>>,
                 earth: Query<&Mesh3d>| {
                    globe_visible_rays(&stream, &play, &snow, &meshes, &earth)
                },
            )
            .unwrap();
        println!(
            "GLOBE_CPU_ACTUAL_VISUAL {label} clear_rays={clear} earth={e:?} snow={s:?} scalar={d:?}"
        );
        let stream = app.world().resource::<GlobalStreamRender>();
        let play = app.world().resource::<GlobePlay>();
        let snow = app.world().resource::<GlobeSnow>();
        let meshes = app.world().resource::<Assets<Mesh>>();
        let pose = play.runtime.camera();
        let grid = stream.state().grid();
        for (&id, r) in &snow.resident {
            let bounds = grid.bounds(id).unwrap();
            if bounds.lower_distance_m(pose.origin_body.normalize(), RADIUS) > 2. {
                continue;
            }
            let origin = stream.terrain().ground_position(bounds.center).unwrap();
            let d = r
                .part
                .as_ref()
                .and_then(|(_, h)| meshes.get(h))
                .and_then(|m| rendered_ray_distance(m, origin, pose.origin_body, pose.forward));
            println!(
                "GLOBE_CPU_NEAR id={id:?} request={:?} refined={} snow_distance={d:?}",
                r.request.spec, r.refined
            );
        }
        clear
    }
    let first = check_visual(&mut app, "first");
    for _ in 0..12 {
        app.world_mut()
            .resource_scope(|world, mut play: Mut<GlobePlay>| {
                let stream = world.resource::<GlobalStreamRender>();
                let view = world.resource::<WorldView>();
                let GloboParts {
                    runtime,
                    frost,
                    economy,
                } = split_play(&mut play);
                let out = runtime
                    .tick(
                        &view.terrain,
                        &view.support,
                        frost,
                        economy,
                        RuntimeInput {
                            movement: MovementInput {
                                crouch: true,
                                ..default()
                            },
                            heat_held: true,
                            ..default()
                        },
                        0.20,
                        |_, _| false,
                        |_, _| None,
                        |_, _| {},
                    )
                    .expect("repeat actual breath");
                for r in out.heat.receipts {
                    if r.delta.changed_cells > 0 {
                        println!(
                            "GLOBE_CPU_REPEAT changed={} area={}",
                            r.delta.changed_cells, r.delta.newly_thawed_m2
                        );
                        play.notice_delta(&r.delta, stream).unwrap();
                    }
                }
            });
        app.update();
    }
    let after = check_visual(&mut app, "settled");
    let play = app.world().resource::<GlobePlay>();
    assert!(!play.fatal_visual, "{}", play.status);
    assert!(
        first > 0 && after > 0,
        "no actual clear-terrain ray close to reticle after settled native stream"
    );
}

fn proof_tick(
    time: Res<Time>,
    mut proof: ResMut<GlobalProof>,
    mut pilot: ResMut<Pilot>,
    world: Res<WorldView>,
    stream: Res<GlobalStreamRender>,
    mut hud: Single<&mut Text, With<GlobalHud>>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    hud.0 = format!(
        "WALDPLANET – Kugelprobe\n{} sichtbare Siedlungen / 24 gesamt  |  {} Terrainchunks\nWASD / Maus, Shift • {:.1} m gelaufen\nE244 native Vorschau, noch keine E247-Spielabnahme",
        world.villages.len(),
        stream.active_count(),
        pilot.distance
    );
    let Some(out) = proof.out.clone() else { return };
    if !proof.started {
        proof.started = true;
        proof.time0 = time.elapsed_secs_f64();
    }
    let t = time.elapsed_secs_f64() - proof.time0;
    if proof.phase == 0
        && t > 15.
        && stream.active_count() > 20
        && world.support.buildings().count() > 0
    {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(out.join("01-world-village.png")));
        println!(
            "E244_GLOBAL_NATIVE_START active={} buildings={} camera_dir={:?}",
            stream.active_count(),
            world.support.buildings().count(),
            pilot.dir
        );
        proof.phase = 1;
    } else if proof.phase == 1 && t > 17. {
        let towards = tangent(proof.route_end, pilot.dir);
        pilot.heading = towards;
        if arc(pilot.dir, proof.route_end) > 0.5 && stream.observers_ready() {
            let distance = (6. * time.delta_secs_f64()).min(0.20);
            try_move(&world, &mut pilot, towards, distance);
        }
        if pilot.distance > 20. || t > 42. {
            proof.phase = 2;
        }
    } else if proof.phase == 2 && t > 45. {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(out.join("02-world-road.png")));
        println!(
            "E244_GLOBAL_NATIVE_WALK distance_m={:.3} active={} staged={} camera_dir={:?}",
            pilot.distance,
            stream.active_count(),
            stream.staged_count(),
            pilot.dir
        );
        proof.phase = 3;
    } else if proof.phase == 3 && t > 48. {
        assert!(pilot.distance > 5. && stream.active_count() > 20);
        exit.write(AppExit::Success);
        proof.phase = 4;
    }
    if t > 70. && proof.phase < 4 {
        panic!("global native proof could not render/walk in time");
    }
}

#[cfg(test)]
mod native_session_mouse_tests {
    use super::*;

    #[test]
    fn pending_local_snow_preserves_only_an_existing_camera_until_final_visibility() {
        assert!(native_dispatch_camera_active(true,false,true,false,true,false));
        assert!(!native_dispatch_camera_active(false,false,true,false,true,false));
        assert!(!native_dispatch_camera_active(true,false,true,false,false,false));
        assert!(!native_dispatch_camera_active(true,true,true,false,true,false));
        assert!(!native_dispatch_camera_active(true,false,true,false,true,true));
        assert!(native_dispatch_camera_active(false,false,true,true,false,false));
        assert!(native_dispatch_camera_active(false,false,false,false,false,false));
    }

    #[test]
    fn native_mouse_look_drops_disabled_capture_and_recenter_frames() {
        let mut look = NativeMouseLook::default();
        let warp = Vec2::new(1920., -1080.);
        assert_eq!(look.sample(warp, false, false), (0., 0.));
        assert_eq!(look.sample(warp, true, true), (0., 0.));
        assert_eq!(look.sample(warp, true, true), (0., 0.));
        let ordinary = Vec2::new(16., -8.);
        assert_eq!(look.sample(ordinary, true, true), (0.04, 0.02));
        // Actual map/menu/fleet/loading branch neutralises the guard, even
        // if the raw OS mouse has accumulated no event on that frame.
        assert_eq!(look.sample(Vec2::ZERO, false, false), (0., 0.));
        assert_eq!(look.sample(warp, true, true), (0., 0.));
        assert_eq!(look.sample(warp, true, true), (0., 0.));
        assert_eq!(look.sample(ordinary, true, true), (0.04, 0.02));
        // Explicit reacquisition from an unlocked cursor is another barrier.
        look.disarm();
        assert_eq!(look.sample(warp, true, true), (0., 0.));
    }

    #[test]
    fn native_mouse_look_scene_wait_drops_without_recapture_or_replay() {
        let mut look = NativeMouseLook::default();
        let warp = Vec2::new(1920., -1080.);
        let ordinary = Vec2::new(16., -8.);
        // OS settle is still counted during genuinely captured scene waits.
        assert_eq!(look.sample(warp, true, false), (0., 0.));
        assert_eq!(look.sample(warp, true, false), (0., 0.));
        assert_eq!(look.sample(ordinary, true, true), (0.04, 0.02));
        for _ in 0..10 { assert_eq!(look.sample(warp, true, false), (0., 0.)); }
        assert_eq!(look.sample(Vec2::ZERO, true, true), (0., 0.));
        assert_eq!(look.sample(ordinary, true, true), (0.04, 0.02));
        assert_eq!(look.reports[4], NativeMouseLook::REPORTS_PER_KIND);
        // Actual capture loss during a scene wait still resets settling.
        assert_eq!(look.sample(Vec2::ZERO, false, false), (0., 0.));
        assert_eq!(look.sample(warp, true, true), (0., 0.));
        assert_eq!(look.sample(warp, true, true), (0., 0.));
        assert_eq!(look.sample(ordinary, true, true), (0.04, 0.02));
    }

    #[test]
    fn native_mouse_look_bounds_only_finite_local_axes_and_retains_invalid_input() {
        let mut look = NativeMouseLook::default();
        for _ in 0..NativeMouseLook::SETTLE_FRAMES { look.sample(Vec2::ZERO, true, true); }
        let pi = std::f64::consts::PI;
        assert_eq!(look.sample(Vec2::new(3000., 2000.), true, true), (pi, -pi));
        assert_eq!(look.sample(Vec2::new(-3000., -2000.), true, true), (-pi, pi));
        assert_eq!(look.sample(Vec2::new(3000., -8.), true, true), (pi, 0.02));
        assert_eq!(look.sample(Vec2::new(-16., 8.), true, true), (-0.04, -0.02));
        let (yaw, pitch) = look.sample(Vec2::new(f32::NAN, f32::INFINITY), true, true);
        assert!(yaw.is_nan() && pitch.is_infinite() && pitch.is_sign_negative());
        // The authority receives malformed active input, not a fake neutral
        // control frame. Per-reason diagnostics cannot grow indefinitely.
        for _ in 0..100 { look.sample(Vec2::new(3000., 2000.), true, true); }
        assert_eq!(look.reports[3], NativeMouseLook::REPORTS_PER_KIND);
    }
}
