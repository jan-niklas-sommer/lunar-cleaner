//! E265 local map-modal orchestration. GlobalMapUi owns open/visible state;
//! the caller owns keyboard/controller bindings, capture application, session
//! and fleet/shop priorities. This adapter cannot mutate frost, story or wallet.
use crate::{
    global_gameplay_runtime::RuntimeInput,
    global_map_adapter::{GlobalMapAdapter, GlobalMapFrame, MapPlayerPose},
    global_map_ui::GlobalMapUi,
    global_movement::{GlobalMovement, MovementInput},
    global_story_adapter::{GlobalStoryAdapter, GlobalStoryView},
    thaw::FrostSurface,
};
use bevy::prelude::{Resource, Vec2, World};

/// One paired, already-confirmed session read. Current GlobalSessionBridge
/// exposes host story/surface/movement; a guest without a published, validated
/// GlobalStoryView must pass None rather than fabricating frozen/default story.
/// Guest pose must come from the session's verified actual body pose, never
/// local prediction, camera pitch, or untrusted transport input.
#[derive(Clone, Copy)]
pub enum MapConfirmedRead<'a> {
    Host {
        surface: &'a FrostSurface,
        story: &'a GlobalStoryAdapter,
        pose: MapPlayerPose,
    },
    Guest {
        surface: &'a FrostSurface,
        story: &'a GlobalStoryView,
        pose: MapPlayerPose,
    },
}
impl<'a> MapConfirmedRead<'a> {
    pub fn from_host_movement(
        surface: &'a FrostSurface,
        story: &'a GlobalStoryAdapter,
        movement: &GlobalMovement,
    ) -> Result<Self, String> {
        Ok(Self::Host {
            surface,
            story,
            pose: MapPlayerPose::from_movement(movement)?,
        })
    }
    fn frame(
        self,
        adapter: &GlobalMapAdapter,
    ) -> Result<(&'a FrostSurface, GlobalMapFrame), String> {
        match self {
            Self::Host {
                surface,
                story,
                pose,
            } => Ok((surface, adapter.host_frame(surface, story, pose)?)),
            Self::Guest {
                surface,
                story,
                pose,
            } => Ok((surface, adapter.guest_frame(surface, story, pose)?)),
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct MapInputFrame {
    /// Central input owner translates existing M or its configured controller
    /// equivalent into an edge; never read raw keys independently here.
    pub toggle_pressed: bool,
    pub escape_pressed: bool,
    pub focused: bool,
    pub captured: bool,
    /// True for any higher-priority menu/shop/pause/garage input context.
    pub competing_modal: bool,
    /// A vehicle with its own M/tool-mode mapping wins this same binding.
    pub fleet_owns_toggle: bool,
    /// Actual session/play context allows map (including driver's policy).
    pub allow_map: bool,
    /// Raw local held heat, before suppression. Used solely to inhibit a held
    /// mouse click from becoming a fresh tool onset after closing the map.
    pub heat_held: bool,
}
impl Default for MapInputFrame {
    fn default() -> Self {
        Self {
            toggle_pressed: false,
            escape_pressed: false,
            focused: true,
            captured: true,
            competing_modal: false,
            fleet_owns_toggle: false,
            allow_map: true,
            heat_held: false,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
pub enum MapCaptureAction {
    #[default]
    Leave,
    /// Unlock cursor / stop capture without changing any OS focus.
    Release,
    /// Restore the capture state that existed before a safe, explicit close.
    /// Caller still checks live window focus before applying CursorGrabMode.
    Restore,
}
#[derive(Debug, Default)]
pub struct MapControlDecision {
    /// GlobalMapUi is the only source of map-open state.
    pub open: bool,
    pub consumed_toggle: bool,
    pub consumed_escape: bool,
    /// Suppress local gameplay/fleet/shop edges for this particular frame. Do
    /// NOT convert into simulation_paused: a host map never pauses the guest.
    pub block_local_input: bool,
    pub capture: MapCaptureAction,
    pub redrawn: bool,
    pub error: Option<String>,
    /// Holds heat until raw release after interacting with the map; no change
    /// to actual gameplay cadence, and no new action or payment is generated.
    pub block_heat_until_release: bool,
}
impl MapControlDecision {
    pub fn filter_runtime_input(&self, mut input: RuntimeInput) -> RuntimeInput {
        if self.block_local_input {
            input.movement = MovementInput::default();
            input.heat_held = false;
            input.controls_enabled = false;
            input.shop_allowed = false;
            input.shop = None;
            // Preserve visible shop-open state; this adapter owns no shop.
        } else if self.block_heat_until_release {
            input.heat_held = false;
        }
        input
    }
}
/// Only a transient pre-map capture witness and heat-release latch, NOT a map
/// open state, second renderer, story state or player controller.
#[derive(Resource, Default)]
pub struct GlobalMapController {
    capture_before: Option<bool>,
    heat_rearm: bool,
    guest_session:Option<u64>,
    // Source is allowed to advance between UI frames. Changing role, world,
    // homebase, immutable geometry or rolling back to a checkpoint is not.
    last_read:Option<(crate::progression::ProgressWorldId,bool,usize,u64,bevy::math::DVec3,Option<crate::layout::VillageId>)>,
}
impl GlobalMapController {
    /// The caller already has an authenticated Guest session ID. An equal
    /// source/world after rejoin is not necessarily the same displayed cut.
    /// Forget the prior raster before accepting a new pointer interaction.
    pub(crate) fn observe_guest_session(&mut self,ui:&mut GlobalMapUi,session:Option<u64>){
        if self.guest_session!=session{
            self.guest_session=session;
            self.last_read=None;
            ui.invalidate_confirmed_view();
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        world: &mut World,
        ui: &mut GlobalMapUi,
        adapter: &GlobalMapAdapter,
        read: Option<MapConfirmedRead<'_>>,
        input: MapInputFrame,
        viewport: Vec2,
        dt_s: f32,
    ) -> MapControlDecision {
        let was_open = ui.is_open();
        let mut d = MapControlDecision::default();
        let eligible =
            input.focused && input.allow_map && !input.competing_modal && !input.fleet_owns_toggle;
        let has_confirmed = read.is_some();
        if !eligible || !has_confirmed || !dt_s.is_finite() || dt_s < 0. {
            if was_open {
                // Forced close cannot restore capture on lost focus, competing
                // modal/driver, stale guest pose, disconnect or invalid time.
                ui.set_open(world, false);
                self.capture_before = None;
                d.block_local_input = true;
                d.capture = MapCaptureAction::Release;
                d.consumed_escape = input.escape_pressed
                    && input.focused
                    && !input.competing_modal
                    && !input.fleet_owns_toggle;
                d.consumed_toggle = input.toggle_pressed && eligible;
                if eligible && !has_confirmed {
                    d.error = Some("confirmed map state unavailable".into());
                }
            } else if eligible && input.toggle_pressed {
                // No confirmed story/pose yet (e.g. guest before Welcome). M is
                // a map action here, but never opens a fabricated map.
                d.consumed_toggle = true;
                d.block_local_input = true;
                d.error = Some(
                    if !has_confirmed {
                        "confirmed map state unavailable"
                    } else {
                        "invalid map frame time"
                    }
                    .into(),
                );
            }
            return self.finish(d, ui, input, was_open);
        }
        if was_open && (input.toggle_pressed || input.escape_pressed) {
            d.consumed_toggle = input.toggle_pressed;
            d.consumed_escape = input.escape_pressed;
            d.block_local_input = true;
            ui.set_open(world, false);
            let before = self.capture_before.take().unwrap_or(false);
            d.capture = if before {
                MapCaptureAction::Restore
            } else {
                MapCaptureAction::Release
            };
            return self.finish(d, ui, input, was_open);
        }
        if !was_open && input.toggle_pressed && !input.escape_pressed {
            self.capture_before = Some(input.captured);
            d.consumed_toggle = true;
            d.block_local_input = true;
            d.capture = MapCaptureAction::Release;
            ui.set_open(world, true);
        }
        if ui.is_open() {
            d.block_local_input = true;
            if input.captured {
                d.capture = MapCaptureAction::Release;
            }
            let read=read.expect("confirmed paired read");
            let result=(||{
                let (surface, world_id,source,pose,guest)=match read {
                    MapConfirmedRead::Host{surface,story,pose}=>(surface,story.world(),story.last_source_sequence(),pose,false),
                    MapConfirmedRead::Guest{surface,story,pose}=>(surface,story.world(),story.last_source_sequence(),pose,true),
                };
                adapter.surface_profile(surface)?;
                if world_id!=adapter.world() || guest&&adapter.homebase_village().is_none(){
                    return Err("unconfirmed or foreign map story".into());
                }
                let pose=MapPlayerPose::new(pose.direction,pose.heading)?;
                // Match normalization in the raster key; consumers can never
                // observe an old-world annotation after a rejoin/rollback.
                let key_pose=MapPlayerPose::new(pose.direction,pose.heading)?;
                let key=(world_id,guest,adapter as *const GlobalMapAdapter as usize,source,
                    adapter.homebase_direction(),adapter.homebase_village());
                if !was_open || self.last_read.is_none_or(|old|old.0!=key.0||old.1!=key.1||old.2!=key.2
                    ||old.3>source||old.4!=key.4||old.5!=key.5) { ui.invalidate_confirmed_view(); }
                self.last_read=Some(key);
                if !ui.prepare_frame(world,adapter,world_id,key_pose,viewport,dt_s)?{return Ok(false);}
                let (_,frame)=read.frame(adapter)?;
                ui.paint_frame(world,adapter,surface,&frame)
            })();
            match result {
                Ok(redrawn) => d.redrawn = redrawn,
                Err(error) => {
                    ui.set_open(world, false);
                    self.capture_before = None;
                    d.capture = MapCaptureAction::Release;
                    d.error = Some(error);
                }
            }
        }
        self.finish(d, ui, input, was_open)
    }
    fn finish(
        &mut self,
        mut d: MapControlDecision,
        ui: &GlobalMapUi,
        input: MapInputFrame,
        was_open: bool,
    ) -> MapControlDecision {
        d.open = ui.is_open();
        // Clear latch only when the physical local trigger is released. In
        // particular a click held at explicit close cannot start a heat loop.
        if !input.heat_held {
            self.heat_rearm = false;
        } else if was_open || d.open || d.block_local_input {
            self.heat_rearm = true;
        }
        d.block_heat_until_release = self.heat_rearm;
        if !d.open && !was_open {
            self.capture_before = None;
        }
        d
    }
    /// Caller may force close on world teardown before supplying another read.
    /// Never auto-recapture after a world/session handover.
    pub fn force_close(&mut self, world: &mut World, ui: &mut GlobalMapUi) -> MapCaptureAction {
        if ui.is_open() {
            ui.set_open(world, false);
            self.capture_before = None;
            MapCaptureAction::Release
        } else {
            self.capture_before = None;
            MapCaptureAction::Leave
        }
    }
}

#[cfg(test)]
mod controller_tests {
    use super::*;
    use crate::{
        global_gameplay_runtime::ShopAction,
        global_heat::tick_global_heat_with_receipt,
        global_map_ui::MapUiAssetState,
        global_movement::MovementSettings,
        layout::{ForestLayout, ForestLayoutSettings},
        preview_economy::ForestEconomy,
        preview_story::StorySettings,
        preview_world_support::WorldSupport,
        progression::{VillageMilestone, VillageStatus},
        terrain::ForestTerrain,
        thaw::FINE_FACE_RESOLUTION,
    };
    use bevy::{
        asset::{AssetApp, AssetPlugin},
        image::{CompressedImageFormats, ImageLoader},
        prelude::*,
        text::FontLoader,
    };
    use std::{
        path::PathBuf,
        time::{Duration, Instant},
    };
    fn settings() -> StorySettings {
        StorySettings {
            village_region_extra_m: 0.,
            village_milestones: vec![
                VillageMilestone {
                    id: 8,
                    threshold_ppm: 1,
                    status: VillageStatus::LightsOn,
                    reward: 3,
                },
                VillageMilestone {
                    id: 9,
                    threshold_ppm: 8,
                    status: VillageStatus::Habitable,
                    reward: 5,
                },
                VillageMilestone {
                    id: 10,
                    threshold_ppm: 1_000_000,
                    status: VillageStatus::Restored,
                    reward: 7,
                },
            ],
            planet_completion_reward: 13,
        }
    }
    #[test]
    fn canonical_host_guest_map_focus_capture_input_rearm_and_real_assets() {
        let assets = PathBuf::from(
            std::env::var_os("FOREST_MAP_ASSET_ROOT")
                .or_else(|| std::env::var_os("FOREST_ASSET_ROOT"))
                .expect("provide exact verified staged assets"),
        );
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let home = *layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let mut frost = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let settings = settings();
        let mut story = GlobalStoryAdapter::new(&layout, &frost, &settings).unwrap();
        let adapter = GlobalMapAdapter::new(&layout, &frost, &settings, 17).unwrap();
        let mut eco = ForestEconomy::load(&assets, false).unwrap();
        let origin = terrain.ground_position(home.direction).unwrap() + home.direction * 0.35;
        let heat = tick_global_heat_with_receipt(
            &terrain,
            &mut frost,
            &mut eco,
            0.15,
            1.,
            true,
            origin,
            -home.direction,
            None,
            |after, r| {
                story.observe_next(after, r).unwrap();
            },
        )
        .unwrap();
        assert!(heat.newly_thawed_m2() > 0.);
        let paid = eco.area();
        let wallet = eco.balance();
        assert_eq!(
            story.village(home.id.0).unwrap().progress.status,
            VillageStatus::LightsOn
        );
        let movement_settings = MovementSettings {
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
            max_dt_s: 0.2,
            max_substep_s: 0.025,
            max_substep_distance_m: 0.1,
            max_pitch_rad: 1.35,
            swim: None,
        };
        let support = WorldSupport::default();
        let movement = GlobalMovement::new(
            &terrain,
            &support,
            home.direction,
            home.access_heading,
            0.,
            &movement_settings,
        )
        .unwrap();
        let host = MapConfirmedRead::from_host_movement(&frost, &story, &movement).unwrap();
        let pose = MapPlayerPose::from_movement(&movement).unwrap();
        let host_frame = adapter.host_frame(&frost, &story, pose).unwrap();
        let saved = story.checkpoint(&frost, paid).unwrap();
        let replica = FrostSurface::from_snapshot(frost.snapshot()).unwrap();
        let guest =
            GlobalStoryView::from_host_snapshot(&layout, &replica, &settings, saved).unwrap();
        let guest_read = MapConfirmedRead::Guest {
            surface: &replica,
            story: &guest,
            pose,
        };
        assert_eq!(
            host_frame,
            adapter.guest_frame(&replica, &guest, pose).unwrap()
        );
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin {
                file_path: assets.to_string_lossy().into_owned(),
                ..default()
            },
        ))
        .init_asset::<Image>()
        .register_asset_loader(ImageLoader::new(CompressedImageFormats::NONE))
        .init_asset::<Font>()
        .init_asset_loader::<FontLoader>();
        let mut ui = GlobalMapUi::spawn(app.world_mut()).unwrap();
        let mut control = GlobalMapController::default();
        let viewport = Vec2::new(1280., 720.);
        let raw = RuntimeInput {
            movement: MovementInput {
                forward: 1.,
                yaw_rad: 0.25,
                jump_pressed: true,
                ..default()
            },
            heat_held: true,
            controls_enabled: true,
            shop_open: false,
            shop_allowed: true,
            shop: Some(ShopAction::Purchase(1)),
        };
        let tick = |control: &mut GlobalMapController,
                    app: &mut App,
                    ui: &mut GlobalMapUi,
                    read: Option<MapConfirmedRead<'_>>,
                    input: MapInputFrame| {
            control.tick(app.world_mut(), ui, &adapter, read, input, viewport, 0.05)
        };
        // Existing vehicle M and existing shop modal remain entirely untouched.
        for input in [
            MapInputFrame {
                toggle_pressed: true,
                fleet_owns_toggle: true,
                heat_held: true,
                ..default()
            },
            MapInputFrame {
                toggle_pressed: true,
                competing_modal: true,
                heat_held: true,
                ..default()
            },
        ] {
            let d = tick(&mut control, &mut app, &mut ui, Some(host), input);
            assert!(!d.open && !d.consumed_toggle && !d.block_local_input);
            assert_eq!(d.capture, MapCaptureAction::Leave);
            assert_eq!(d.filter_runtime_input(raw), raw);
        }
        // M opens the exact canonical host map; modal input already blocked
        // while actual staged icons/fonts are still loading, not fake handles.
        let d = tick(
            &mut control,
            &mut app,
            &mut ui,
            Some(host),
            MapInputFrame {
                toggle_pressed: true,
                heat_held: true,
                ..default()
            },
        );
        assert!(d.open && d.consumed_toggle && d.block_local_input && !d.redrawn);
        assert_eq!(d.capture, MapCaptureAction::Release);
        assert_eq!(ui.asset_state(app.world()), MapUiAssetState::Pending);
        let filtered = d.filter_runtime_input(raw);
        assert_eq!(filtered.movement, MovementInput::default());
        assert!(
            !filtered.controls_enabled
                && !filtered.heat_held
                && !filtered.shop_allowed
                && filtered.shop.is_none()
        );
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            app.update();
            match ui.asset_state(app.world()) {
                MapUiAssetState::Ready => break,
                MapUiAssetState::Failed => panic!("actual staged map icons/fonts failed"),
                MapUiAssetState::Pending => {
                    assert!(Instant::now() < deadline);
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
        let d = tick(
            &mut control,
            &mut app,
            &mut ui,
            Some(host),
            MapInputFrame {
                captured: false,
                heat_held: true,
                ..default()
            },
        );
        assert!(d.open && d.redrawn && d.block_local_input);
        assert!(ui.layout().is_some());
        assert_eq!(d.capture, MapCaptureAction::Leave);
        // Explicit Esc belongs to map (no pause propagation); prior capture is
        // restored, but the close frame and held click still cannot heat.
        let d = tick(
            &mut control,
            &mut app,
            &mut ui,
            Some(host),
            MapInputFrame {
                escape_pressed: true,
                captured: false,
                heat_held: true,
                ..default()
            },
        );
        assert!(!d.open && d.consumed_escape && d.block_local_input && d.block_heat_until_release);
        assert_eq!(d.capture, MapCaptureAction::Restore);
        assert!(!d.filter_runtime_input(raw).heat_held);
        let d = tick(
            &mut control,
            &mut app,
            &mut ui,
            Some(host),
            MapInputFrame {
                heat_held: true,
                ..default()
            },
        );
        assert!(!d.open && !d.block_local_input && d.block_heat_until_release);
        let filtered = d.filter_runtime_input(raw);
        assert!(!filtered.heat_held);
        assert_eq!(filtered.movement, raw.movement);
        assert_eq!(filtered.shop, raw.shop);
        let d = tick(
            &mut control,
            &mut app,
            &mut ui,
            Some(host),
            MapInputFrame {
                heat_held: false,
                ..default()
            },
        );
        assert!(!d.block_heat_until_release);
        let d = tick(
            &mut control,
            &mut app,
            &mut ui,
            Some(host),
            MapInputFrame {
                heat_held: true,
                ..default()
            },
        );
        assert!(d.filter_runtime_input(raw).heat_held);
        // Open from free cursor then close with M: no accidental capture.
        let d = tick(
            &mut control,
            &mut app,
            &mut ui,
            Some(host),
            MapInputFrame {
                toggle_pressed: true,
                captured: false,
                ..default()
            },
        );
        assert!(d.open && d.consumed_toggle);
        let d = tick(
            &mut control,
            &mut app,
            &mut ui,
            Some(host),
            MapInputFrame {
                toggle_pressed: true,
                captured: false,
                ..default()
            },
        );
        assert!(!d.open && d.consumed_toggle && d.block_local_input);
        assert_eq!(d.capture, MapCaptureAction::Release);
        // Focus loss never recaptures even if capture was previously locked.
        tick(
            &mut control,
            &mut app,
            &mut ui,
            Some(host),
            MapInputFrame {
                toggle_pressed: true,
                ..default()
            },
        );
        let d = tick(
            &mut control,
            &mut app,
            &mut ui,
            Some(host),
            MapInputFrame {
                focused: false,
                captured: false,
                ..default()
            },
        );
        assert!(!d.open && d.block_local_input);
        assert_eq!(d.capture, MapCaptureAction::Release);
        let d = tick(
            &mut control,
            &mut app,
            &mut ui,
            Some(host),
            MapInputFrame {
                captured: false,
                ..default()
            },
        );
        assert_eq!(d.capture, MapCaptureAction::Leave);
        // A truly paired canonical read-only guest story can show the same map.
        let d = tick(
            &mut control,
            &mut app,
            &mut ui,
            Some(guest_read),
            MapInputFrame {
                toggle_pressed: true,
                ..default()
            },
        );
        assert!(d.open && d.redrawn && d.block_local_input);
        let d = tick(
            &mut control,
            &mut app,
            &mut ui,
            None,
            MapInputFrame {
                captured: false,
                ..default()
            },
        );
        assert!(!d.open && d.block_local_input && d.error.is_some());
        assert_eq!(d.capture, MapCaptureAction::Release);
        let d = tick(
            &mut control,
            &mut app,
            &mut ui,
            None,
            MapInputFrame {
                toggle_pressed: true,
                captured: false,
                ..default()
            },
        );
        assert!(!d.open && d.consumed_toggle && d.error.is_some());
        let d = tick(
            &mut control,
            &mut app,
            &mut ui,
            None,
            MapInputFrame {
                escape_pressed: true,
                captured: false,
                ..default()
            },
        );
        assert!(!d.consumed_escape);
        // Competing menu owns its Escape, forced close does not recapture.
        tick(
            &mut control,
            &mut app,
            &mut ui,
            Some(host),
            MapInputFrame {
                toggle_pressed: true,
                ..default()
            },
        );
        let d = tick(
            &mut control,
            &mut app,
            &mut ui,
            Some(host),
            MapInputFrame {
                competing_modal: true,
                escape_pressed: true,
                captured: false,
                ..default()
            },
        );
        assert!(!d.open && !d.consumed_escape && d.block_local_input);
        assert_eq!(d.capture, MapCaptureAction::Release);
        // UI failure closes instead of trapping an input modal with stale data.
        tick(
            &mut control,
            &mut app,
            &mut ui,
            Some(host),
            MapInputFrame {
                toggle_pressed: true,
                ..default()
            },
        );
        let d = control.tick(
            app.world_mut(),
            &mut ui,
            &adapter,
            Some(host),
            MapInputFrame {
                captured: false,
                ..default()
            },
            Vec2::ZERO,
            0.05,
        );
        assert!(!d.open && d.error.is_some() && d.block_local_input);
        assert_eq!(d.capture, MapCaptureAction::Release);
        assert_eq!(eco.area().to_bits(), paid.to_bits());
        assert_eq!(eco.balance(), wallet);
        assert_eq!(story.last_source_sequence(), 1);
        ui.despawn(app.world_mut());
        println!(
            "E265_MAP_CONTROLLER actual_paid_area={paid:.9} host_guest_same=true required_real_assets_ready=true m_fleet_priority=true m_shop_priority=true escape_consumed=true capture_restore_only_explicit=true focus_loss_releases=true heat_rearm_until_release=true guest_missing_story_closed=true wallet_unchanged=true"
        );
    }
}
