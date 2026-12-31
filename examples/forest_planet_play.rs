//! Playable, native solo ForestSurfaceV1 vertical-slice preview.
//! Explicitly isolated from legacy worlds, saves, economy and multiplayer.
#[allow(dead_code)]
#[path = "../src/audio/pcm.rs"]
mod pcm;
#[path = "../src/forest_planet/homebase_life.rs"]
mod homebase_life;
#[path = "../src/forest_planet/preview_aim.rs"]
mod preview_aim;
#[path = "../src/forest_planet/preview_audio.rs"]
mod preview_audio;
#[path = "../src/forest_planet/preview_contact_runtime.rs"]
mod preview_contact_runtime;
#[path = "../src/forest_planet/preview_economy.rs"]
mod preview_economy;
#[path = "../src/forest_planet/preview_ground.rs"]
mod preview_ground;
#[path = "../src/forest_planet/preview_layout.rs"]
mod preview_layout;
#[path = "../src/forest_planet/preview_local_footsteps.rs"]
mod preview_local_footsteps;
#[path = "../src/forest_planet/preview_local_frost.rs"]
mod preview_local_frost;
#[path = "../src/forest_planet/preview_micro_contour.rs"]
mod preview_micro_contour;
#[path = "../src/forest_planet/preview_persistence.rs"]
mod preview_persistence;
#[path = "../src/forest_planet/preview_scene_contact.rs"]
mod preview_scene_contact;
#[path = "../src/forest_planet/preview_shop.rs"]
mod preview_shop;
#[path = "../src/forest_planet/preview_snow_coverage.rs"]
mod preview_snow_coverage;
#[path = "../src/forest_planet/preview_vegetation_snow.rs"]
mod preview_vegetation_snow;
#[allow(dead_code)]
#[path = "../src/forest_planet/save.rs"]
mod save;
#[allow(dead_code)]
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[allow(dead_code)]
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
#[path = "../src/forest_planet/tool_vfx/mod.rs"]
mod tool_vfx;
use bevy::{
    app::AppExit,
    asset::AssetPlugin,
    audio::{AddAudioSource, Volume},
    input::mouse::AccumulatedMouseMotion,
    math::DVec3,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::{CursorGrabMode, CursorOptions, PresentMode, PrimaryWindow},
};
use preview_economy::ForestEconomy;
use std::path::PathBuf;
use terrain::{ForestTerrain, WaterKind};
use thaw::FrostSurface;
pub const HALF: f32 = 140.0;
const RADIUS: f64 = 2000.0;
// Local, explicit preview-only tuning: not canonical economy/host balancing.
const EYE: f32 = 1.68;
const WARM_RADIUS: f32 = 6.5;
const FINE_RESOLUTION: u32 = 262144;
const CROUCH_EYE: f32 = 0.43;
#[derive(Resource)]
pub struct Patch {
    earth: ForestTerrain,
    mask: FrostSurface,
    up: DVec3,
    east: DVec3,
    south: DVec3,
    pub revision: u64,
    pub changed: Option<(Vec2, Vec2)>,
    pub fine_changed: Option<(Vec2, Vec2)>,
    pub restored_fine: Vec<(Vec2, Vec2)>,
    last_radius: f32,
    area: f64,
}
impl Patch {
    fn new(up: DVec3) -> Self {
        let up = up.normalize();
        let east = if up.cross(DVec3::Z).length_squared() < 0.0001 {
            up.cross(DVec3::Y).normalize()
        } else {
            up.cross(DVec3::Z).normalize()
        };
        let south = east.cross(up).normalize();
        Self {
            earth: ForestTerrain::new(42, RADIUS).unwrap(),
            mask: FrostSurface::new(RADIUS, FINE_RESOLUTION).unwrap(),
            up,
            east,
            south,
            revision: 0,
            changed: None,
            fine_changed: None,
            restored_fine: Vec::new(),
            last_radius: 0.0564,
            area: 0.0,
        }
    }
    pub fn direction(&self, x: f32, z: f32) -> DVec3 {
        (self.up * RADIUS + self.east * x as f64 + self.south * z as f64).normalize()
    }
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let d = self.direction(x, z);
        (self.earth.ground_radius_m(d).unwrap() * d.dot(self.up) - RADIUS) as f32
    }
    pub fn water_height(&self, x: f32, z: f32) -> Option<f32> {
        let d = self.direction(x, z);
        let s = self.earth.sample(d)?;
        (s.water == WaterKind::Lake)
            .then(|| (s.water_surface_radius_m.unwrap() * d.dot(self.up) - RADIUS) as f32)
    }
    pub fn frost(&self, x: f32, z: f32) -> f32 {
        self.mask.frost_at(self.direction(x, z)).unwrap_or(255) as f32 / 255.0
    }
    fn mark_changed(&mut self, p: Vec2, radius: f32, area: f64, fine: bool) {
        self.revision += 1;
        self.last_radius = radius;
        self.area += area;
        let ext = Vec2::splat(radius + 0.06);
        let b = (p - ext, p + ext);
        self.changed = Some(
            self.changed
                .map_or(b, |(lo, hi)| (lo.min(b.0), hi.max(b.1))),
        );
        if fine {
            self.fine_changed = Some(
                self.fine_changed
                    .map_or(b, |(lo, hi)| (lo.min(b.0), hi.max(b.1))),
            );
        }
    }
    fn begin_heat_batch(&mut self) {
        self.changed = None;
        self.fine_changed = None;
    }
    fn heat(&mut self, p: Vec2, radius: f32, amount: u8) -> f64 {
        let d = self.direction(p.x, p.y);
        let delta = self
            .mask
            .apply_disc(d, radius as f64, amount)
            .expect("sandbox heat");
        if delta.changed_cells > 0 {
            self.mark_changed(p, radius, delta.newly_thawed_m2, radius <= 0.65);
        }
        delta.newly_thawed_m2
    }
    fn heat_budget(&mut self, p: Vec2, radius: f32, budget: f64) -> f64 {
        let d = self.direction(p.x, p.y);
        let delta = self
            .mask
            .apply_budgeted_disc(d, radius as f64, budget)
            .expect("budgeted heat");
        if delta.changed_cells > 0 {
            self.mark_changed(p, radius, delta.newly_thawed_m2, radius <= 0.65);
        }
        delta.newly_thawed_m2
    }
    fn save_world(&self) -> Result<save::ForestWorldIdentity, String> {
        preview_persistence::preview_world_identity(&self.earth, self.up, HALF as f64, 0.15)
    }
    fn restore(&mut self, loaded: preview_persistence::LoadedPreview) -> ForestEconomy {
        // Recreate only visible fine-cell bounds from the canonical sparse
        // authority, rather than persisting a second renderer state. 16x16
        // is the versioned E243 wire tile shape; project all four corners.
        let snapshot = loaded.frost.snapshot();
        let mut keys = std::collections::BTreeSet::new();
        let r = snapshot.face_resolution as f64;
        if snapshot.version == thaw::FINE_FROST_VERSION {
            for tile in snapshot.tiles {
                let mut lo = Vec2::splat(f32::INFINITY);
                let mut hi = Vec2::splat(f32::NEG_INFINITY);
                let mut visible = true;
                for dx in [0., 16.] {
                    for dy in [0., 16.] {
                        let u = (tile.key.x as f64 * 16. + dx) * 2. / r - 1.;
                        let v = (tile.key.y as f64 * 16. + dy) * 2. / r - 1.;
                        let q = tile.key.face.direction(u, v);
                        let w = q.dot(self.up);
                        if w <= 0. {
                            visible = false;
                            break;
                        }
                        let p = Vec2::new(
                            (q.dot(self.east) * RADIUS / w) as f32,
                            (q.dot(self.south) * RADIUS / w) as f32,
                        );
                        lo = lo.min(p);
                        hi = hi.max(p);
                    }
                }
                if !visible || hi.min_element() < -HALF || lo.max_element() > HALF {
                    continue;
                }
                let lo = (lo.max(Vec2::splat(-HALF)) + Vec2::splat(HALF)).floor();
                let hi = (hi.min(Vec2::splat(HALF - 0.001)) + Vec2::splat(HALF)).floor();
                for z in lo.y as i32..=hi.y as i32 {
                    for x in lo.x as i32..=hi.x as i32 {
                        keys.insert((x, z));
                    }
                }
            }
        }
        self.restored_fine = keys
            .into_iter()
            .map(|(x, z)| {
                let lo = Vec2::new(x as f32 - HALF, z as f32 - HALF);
                (lo + Vec2::splat(0.001), lo + Vec2::splat(0.999))
            })
            .collect();
        self.mask = loaded.frost;
        self.area = loaded.paid_area_m2;
        self.revision = self.revision.wrapping_add(1);
        self.changed = None;
        self.fine_changed = None;
        loaded.economy
    }
    fn support(&self, x: f32, z: f32) -> f32 {
        preview_layout::support_height(x, z, self.height(x, z))
    }
    fn passable(&self, x: f32, z: f32) -> bool {
        x.abs() < HALF - 2.0
            && z.abs() < HALF - 2.0
            && self.water_height(x, z).is_none()
            && !preview_layout::blocked(x, z)
    }
}
#[derive(Component)]
struct Player {
    yaw: f32,
    pitch: f32,
    altitude: f32,
    velocity: f32,
    eye_height: f32,
}
#[derive(Component)]
struct ProgressReadout;
#[derive(Component)]
struct HelpReadout;
#[derive(Component)]
struct HeatMarker;
#[derive(Resource)]
struct MeltFrames {
    steam: Vec<Handle<Mesh>>,
    splash: Vec<Handle<Mesh>>,
    steam_mat: Handle<StandardMaterial>,
    splash_mat: Handle<StandardMaterial>,
}
#[derive(Component, Default)]
struct MeltParticle {
    age: f32,
    origin: Vec3,
    steam: bool,
    size: f32,
}
#[derive(Resource, Default)]
struct Control {
    tool_aim: tool_vfx::Aim,
    tool_surface: Option<(Vec3, Vec3)>,
    tool_receipt: bool,
    use_cycle: preview_economy::ToolUse,
    capture: bool,
    delay: f32,
    warm_elapsed: f32,
    hot: bool,
    target: Option<Vec2>,
    contact_point: Option<Vec3>,
    local_surface: Option<u64>,
    radius: f32,
    in_reach: bool,
}
#[derive(Resource)]
struct Proof {
    directory: Option<PathBuf>,
    start: Option<f64>,
    phase: u8,
    pulse_count: u32,
    next_pulse: f64,
    point: Option<Vec2>,
    route: Vec<Vec2>,
    route_idx: usize,
}
#[derive(Resource)]
struct PreviewAudio {
    snow: Handle<pcm::PcmClip>,
    ground: Handle<pcm::PcmClip>,
    heat: Handle<pcm::PcmClip>,
    ignite: Handle<pcm::PcmClip>,
    melt: Handle<pcm::PcmClip>,
    tool_cues: std::collections::HashMap<String, Handle<pcm::PcmClip>>,
}
#[derive(Resource)]
struct PreviewAssetRoot(PathBuf);
#[derive(Resource)]
struct PreviewSaveSlot(Option<PathBuf>);

fn save_on_key(
    keys: Res<ButtonInput<KeyCode>>,
    slot: Res<PreviewSaveSlot>,
    trees: Res<preview_vegetation_snow::TreeMelt>,
    patch: Res<Patch>,
    economy: Res<ForestEconomy>,
) {
    if !keys.just_pressed(KeyCode::F5) {
        return;
    }
    let Some(path) = &slot.0 else {
        info!("FOREST_SAVE_UNAVAILABLE explicit FOREST_SAVE_PATH required");
        return;
    };
    match patch
        .save_world()
        .and_then(|world| preview_persistence::save_preview(path, &world, &patch.mask, &economy))
    {
        Ok(()) => {
            if let Err(e) = preview_persistence::save_tree_marks(path, trees.marks()) {
                warn!("FOREST_CROWN_SAVE_FAILED {e}");
            }
            println!(
                "FOREST_SAVE_OK area={:.9} balance={:.9} selected={}",
                economy.area(),
                economy.balance(),
                economy.selected().id
            )
        }
        Err(e) => warn!("FOREST_SAVE_REJECTED {e}"),
    }
}
#[path = "../src/forest_planet/material_review.rs"]
mod material_review;
fn main() -> AppExit {
    let review = std::env::var_os("FOREST_REVIEW_ROUTE").is_some();
    if review {
        assert!(
            std::env::var_os("FOREST_PROOF").is_some()
                && std::env::var_os("FOREST_SAVE_PATH").is_none(),
            "review requires isolated FOREST_PROOF"
        );
    }
    let asset_root = std::env::var("FOREST_ASSET_ROOT").unwrap_or_else(|_| {
        std::env::current_dir()
            .unwrap()
            .join("runtime-assets")
            .to_string_lossy()
            .into_owned()
    });
    let proof_dir = std::env::var_os("FOREST_PROOF").map(PathBuf::from);
    if let Some(dir) = &proof_dir {
        std::fs::create_dir_all(dir).unwrap();
    }
    let up = std::env::var("FOREST_PATCH_UP")
        .ok()
        .and_then(|v| {
            let parts: Vec<f64> = v.split(',').filter_map(|s| s.parse().ok()).collect();
            if parts.len() == 3 {
                Some(DVec3::new(parts[0], parts[1], parts[2]))
            } else {
                None
            }
        })
        .unwrap_or_else(default_up);
    let mut patch = Patch::new(up);
    let sandbox = std::env::var("FOREST_SANDBOX").as_deref() == Ok("1");
    let mut economy =
        ForestEconomy::load(&PathBuf::from(&asset_root), sandbox).expect("forest balancing");
    let mut trees = preview_vegetation_snow::TreeMelt::default();
    let save_path = std::env::var_os("FOREST_SAVE_PATH").map(PathBuf::from);
    if std::env::var("FOREST_LOAD").as_deref() == Ok("1") {
        let path = save_path
            .as_ref()
            .expect("explicit FOREST_SAVE_PATH required");
        let loaded = preview_persistence::load_preview(
            path,
            &patch.save_world().expect("save identity"),
            &PathBuf::from(&asset_root),
            sandbox,
        )
        .expect("explicit forest save load");
        assert_eq!(
            loaded.frost.snapshot().face_resolution,
            FINE_RESOLUTION,
            "incompatible native fine grid"
        );
        economy = patch.restore(loaded);
        match preview_persistence::load_tree_marks(path) {
            Ok(marks) => trees.restore(marks),
            Err(e) => warn!("FOREST_CROWN_LOAD_SKIPPED {e}"),
        }
        println!(
            "FOREST_LOAD_OK area={:.9} balance={:.9} selected={} fine_cells={}",
            economy.area(),
            economy.balance(),
            economy.selected().id,
            patch.restored_fine.len()
        );
    }
    println!(
        "FOREST_PREVIEW_START seed=42 radius=2000 up={:?} asset_root={asset_root} immutable_earth=true",
        patch.up
    );
    App::new()
        .insert_resource(PreviewAssetRoot(PathBuf::from(&asset_root)))
        .insert_resource(PreviewSaveSlot(save_path))
        .insert_resource(trees)
        .insert_resource(patch)
        .insert_resource(economy)
        .insert_resource(Control::default())
        .insert_resource(Proof {
            directory: proof_dir,
            start: None,
            phase: 0,
            pulse_count: 0,
            next_pulse: 0.,
            point: None,
            route: Vec::new(),
            route_idx: 0,
        })
        .insert_resource(ClearColor(Color::srgb(0.65, 0.79, 0.87)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.89, 0.94, 1.0),
            brightness: 650.,
            ..default()
        })
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: asset_root,
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Eisplanet • Ein Frühling für den Waldplaneten — Spielprobe".into(),
                        resolution: if review {
                            bevy::window::WindowResolution::new(1920, 1080)
                                .with_scale_factor_override(1.)
                        } else {
                            (1440, 900).into()
                        },
                        present_mode: if review
                            || std::env::var("FOREST_TOOL_REVIEW")
                                .is_ok_and(|route| route.starts_with("bench"))
                        {
                            PresentMode::AutoNoVsync
                        } else {
                            PresentMode::AutoVsync
                        },
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins((
            bevy::pbr::MaterialPlugin::<preview_ground::GroundMaterial>::default(),
            material_review::Review,
            preview_mips::CozyTextureMipsPlugin,
            preview_local_frost::LocalFrostPlugin,
            preview_vegetation_snow::VegetationSnowPlugin,
            preview_layout::PreviewBuildingPlugin,
            preview_shop::PreviewShopPlugin,
            homebase_life::HomebaseLifePlugin,
            tool_vfx::ToolVfx,
        ))
        .add_audio_source::<pcm::PcmClip>()
        .add_systems(Startup, setup)
        .add_systems(
            PostStartup,
            village_finish::seat_posts.before(bevy::transform::TransformSystems::Propagate),
        )
        .add_systems(
            Update,
            (
                control,
                warm,
                preview_ground::update_ground,
                update_hud,
                sound,
                melt_fx,
                save_on_key,
                proof,
            )
                .chain()
                .after(preview_shop::PreviewShopSet::Input),
        )
        .run()
}
fn default_up() -> DVec3 {
    DVec3::new(
        -0.6288524263769303,
        -0.7537499999999999,
        0.19080241963834602,
    )
}
fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut ground: ResMut<Assets<preview_ground::GroundMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
    patch: Res<Patch>,
    root: Res<PreviewAssetRoot>,
    mut clips: ResMut<Assets<pcm::PcmClip>>,
    economy: Res<ForestEconomy>,
    melt_budget: Res<tool_vfx::MeltBudget>,
) {
    let cover =
        preview_layout::spawn_layout(&mut commands, &assets, &mut meshes, &mut materials, &patch);
    preview_ground::spawn_ground(
        &cover,
        &mut commands,
        &mut meshes,
        &mut materials,
        &mut images,
        &mut ground,
        &assets,
        &patch,
    );

    let frames = melt_frames(&mut meshes, &mut materials);
    for _ in 0..melt_budget.0 {
        commands.spawn((
            MeltParticle::default(),
            Visibility::Hidden,
            Mesh3d(frames.steam[0].clone()),
            MeshMaterial3d(frames.steam_mat.clone()),
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ));
    }
    commands.insert_resource(frames);
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0., patch.height(0., 20.) + EYE, 20.),
        DistanceFog {
            color: Color::srgb(0.65, 0.79, 0.87),
            falloff: FogFalloff::Linear {
                start: 75.,
                end: 190.,
            },
            ..default()
        },
        Player {
            yaw: 0.,
            pitch: -0.07,
            altitude: 0.,
            velocity: 0.,
            eye_height: EYE,
        },
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 11500.,
            color: Color::srgb(1.0, 0.91, 0.77),
            shadow_maps_enabled: true,
            ..default()
        },
        bevy::light::CascadeShadowConfigBuilder {
            num_cascades: 2,
            minimum_distance: 0.1,
            first_cascade_far_bound: 22.,
            maximum_distance: 90.,
            overlap_proportion: 0.20,
        }
        .build(),
        Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, -0.83, -0.65, 0.)),
    ));
    // Existing user-provided ambience, no music generation.
    let mut clip = |path: &str| {
        clips.add(
            pcm::PcmClip::from_wav(&std::fs::read(root.0.join(path)).expect("preview audio asset"))
                .and_then(|clip| clip.with_variants(path))
                .expect("PCM clip"),
        )
    };
    let wind = clip("audio/ice_layers/forest_wind.wav");
    let tool_cues = economy
        .tools()
        .iter()
        .filter(|t| t.supported)
        .filter_map(|t| {
            let path = format!("audio/tools/{}.wav", t.id);
            root.0
                .join(&path)
                .is_file()
                .then(|| (t.id.clone(), clip(&path)))
        })
        .collect();
    let audio = PreviewAudio {
        tool_cues,
        // E225 round 3 #19, approved stomp and snow crunch; not the E110 ice-layer step.
        snow: clip("audio/world/step_ice.wav"),
        ground: clip("audio/world/step_ground.wav"),
        heat: clip("audio/world/burner.wav"),
        ignite: clip("audio/tools/feuerzeug_ignite.wav"),
        melt: clip("audio/tools/ice_hiss.wav"),
    };
    commands.insert_resource(audio);
    commands.spawn((
        AudioPlayer(wind),
        PlaybackSettings::LOOP.with_volume(bevy::audio::Volume::Linear(0.15)),
    ));
    let ring = meshes.add(Torus::new(0.19, 0.25));
    let shine = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.87, 0.38, 0.7),
        emissive: LinearRgba::new(1.7, 0.85, 0.18, 1.),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    commands.spawn((
        HeatMarker,
        Mesh3d(ring),
        MeshMaterial3d(shine),
        Transform::default(),
        Visibility::Hidden,
    ));
    let regular = assets.load::<Font>("fonts/FiraSans-Regular.ttf");
    let bold = assets.load::<Font>("fonts/FiraSans-Bold.ttf");
    let cream = Color::srgb(0.99, 0.93, 0.77);
    let ink = Color::srgb(0.10, 0.24, 0.23);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(20.),
                top: px(20.),
                padding: UiRect::all(px(14.)),
                flex_direction: FlexDirection::Column,
                row_gap: px(5.),
                border_radius: BorderRadius::all(px(14.)),
                ..default()
            },
            BackgroundColor(cream),
        ))
        .with_children(|ui| {
            ui.spawn((
                Text::new("WALDPLANET  /  FRÜHLING"),
                TextFont::from_font_size(20.).with_font(bold.clone()),
                TextColor(ink),
            ));
            ui.spawn((
                ProgressReadout,
                Text::new("0 m² aufgetaut"),
                TextFont::from_font_size(23.).with_font(bold.clone()),
                TextColor(ink),
            ));
            ui.spawn((
                Text::new("Erwecke den Wald und die verlassenen Dörfer."),
                TextFont::from_font_size(16.).with_font(regular.clone()),
                TextColor(ink),
            ));
        });
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(50.),
            top: Val::Percent(50.),
            margin: UiRect {
                left: px(-12.),
                top: px(-12.),
                ..default()
            },
            width: px(24.),
            height: px(24.),
            ..default()
        },
        ImageNode::new(assets.load("studio/cozy/hud/reticle.png")),
    ));
    commands.spawn((Node{position_type:PositionType::Absolute,bottom:px(22.),left:px(22.),
         padding:UiRect::all(px(12.)),border_radius:BorderRadius::all(px(12.)),..default()},BackgroundColor(Color::srgba(0.10,0.25,0.24,0.94)),
         HelpReadout,Text::new("Klicken zum Spielen  •  WASD  •  Maus  •  Strg: Bücken   •   LMB: Wärme   •   B: Shop  •  Shift: Sprint  •  Leertaste: Sprung"),
         TextFont::from_font_size(17.).with_font(regular),TextColor(cream)));
    println!("FOREST_PREVIEW_WORLD_READY");
}
fn control(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    proof_mode: Res<Proof>,
    shop: Res<preview_shop::ShopState>,
    mut state: ResMut<Control>,
    patch: Res<Patch>,
    mut window: Single<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut camera: Single<(&mut Transform, &mut Player)>,
) {
    let (w, cursor) = &mut *window;
    if proof_mode.directory.is_some() || shop.open {
        state.capture = false;
        state.delay = 0.25;
        cursor.visible = true;
        cursor.grab_mode = CursorGrabMode::None;
        return;
    }
    if !w.focused || keys.just_pressed(KeyCode::Escape) {
        state.capture = false;
    } else if mouse.just_pressed(MouseButton::Left) && !state.capture {
        state.capture = true;
        state.delay = 0.25;
    }
    cursor.grab_mode = if state.capture {
        CursorGrabMode::Locked
    } else {
        CursorGrabMode::None
    };
    cursor.visible = !state.capture;
    state.delay = (state.delay - time.delta_secs()).max(0.);
    let dt = time.delta_secs().min(0.05);
    let (tr, player) = &mut *camera;
    let crouch = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    let desired = if crouch { CROUCH_EYE } else { EYE };
    player.eye_height += (desired - player.eye_height) * (dt * 14.).min(1.0);
    if state.capture {
        if state.delay <= 0.0 {
            if keys.just_pressed(KeyCode::KeyF) {
                preview_layout::toggle_door(tr.translation.x, tr.translation.z);
            }
            player.yaw -= motion.delta.x * 0.0025;
            player.pitch = (player.pitch - motion.delta.y * 0.0025).clamp(-1.43, 1.30);
        }
        let q = Quat::from_rotation_y(player.yaw);
        let mut dir = Vec3::ZERO;
        if keys.pressed(KeyCode::KeyW) {
            dir -= Vec3::Z;
        }
        if keys.pressed(KeyCode::KeyS) {
            dir += Vec3::Z;
        }
        if keys.pressed(KeyCode::KeyA) {
            dir -= Vec3::X;
        }
        if keys.pressed(KeyCode::KeyD) {
            dir += Vec3::X;
        }
        let d = q
            * dir.normalize_or_zero()
            * dt
            * if crouch {
                1.8
            } else if keys.pressed(KeyCode::ShiftLeft) {
                10.0
            } else {
                5.0
            };
        // Keep sprint collision samples closer than the player's radius, even at low fps.
        let steps = (d.length() / 0.12).ceil().max(1.) as usize;
        let d = d / steps as f32;
        for _ in 0..steps {
            let x = tr.translation.x + d.x;
            let z = tr.translation.z + d.z;
            if patch.passable(x, tr.translation.z)
                && (patch.support(x, tr.translation.z)
                    - patch.support(tr.translation.x, tr.translation.z))
                .abs()
                    <= 0.28
            {
                tr.translation.x = x;
            }
            if patch.passable(tr.translation.x, z)
                && (patch.support(tr.translation.x, z)
                    - patch.support(tr.translation.x, tr.translation.z))
                .abs()
                    <= 0.28
            {
                tr.translation.z = z;
            }
        }
        if keys.just_pressed(KeyCode::Space) && player.altitude <= 0.01 {
            player.velocity = 4.5;
        }
    }
    player.velocity -= 9.81 * dt;
    player.altitude = (player.altitude + player.velocity * dt).max(0.0);
    if player.altitude == 0.0 {
        player.velocity = 0.0;
    }
    tr.translation.y =
        patch.support(tr.translation.x, tr.translation.z) + player.eye_height + player.altitude;
    tr.rotation = Quat::from_euler(EulerRot::YXZ, player.yaw, player.pitch, 0.0);
}
fn ground_target(patch: &Patch, origin: Vec3, forward: Vec3, reach: f32) -> Option<(Vec2, f32)> {
    if !origin.is_finite() || !forward.is_finite() || reach <= 0. || !reach.is_finite() {
        return None;
    }
    let n = (reach / 0.012).ceil().clamp(2., 5000.) as usize;
    let surface = |x: f32, z: f32| patch.support(x, z) + 0.15 * patch.frost(x, z);
    for i in 1..=n {
        let d = reach * i as f32 / n as f32;
        let p = origin + forward * d;
        if p.x.abs() >= HALF || p.z.abs() >= HALF {
            return None;
        }
        if p.y <= surface(p.x, p.z) {
            return Some((p.xz(), d));
        }
    }
    None
}
// Only the two close-up gestures may reach down from a standing pose.
// Preserve the camera ray, including every obstruction. The height gained
// from standing gives a reach envelope towards the floor, never a longer
// reach at walls, foliage or roofs. Jumping adds no extra distance.
fn ground_gesture_range(id: &str, reach: f32, eye_height: f32, down: f32) -> f32 {
    if !matches!(id, "atem" | "feuerstock") || down <= 0. {
        return reach;
    }
    let rise = (eye_height.min(EYE) - CROUCH_EYE).max(0.);
    // The leg of the triangle along the ground grows with stance height.
    // The other leg is vertical. At full crouch the original ray is exact.
    (reach + rise).hypot(rise)
}

fn warm(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut state: ResMut<Control>,
    mut patch: ResMut<Patch>,
    mut economy: ResMut<ForestEconomy>,
    shop: Res<preview_shop::ShopState>,
    proof_mode: Res<Proof>,
    scene: preview_scene_contact::SceneContactQuery,
    mut trees: ResMut<preview_vegetation_snow::TreeMelt>,
    review: Option<Res<tool_vfx::review::Review>>,
    player: Single<(&Transform, &Player)>,
    mut marker: Single<(&mut Transform, &mut Visibility), (With<HeatMarker>, Without<Player>)>,
) {
    if proof_mode.directory.is_some() && review.is_none() {
        return;
    }
    let (player, body) = *player;
    state.tool_aim = tool_vfx::Aim::Idle;
    state.tool_surface = None;
    state.tool_receipt = false;
    let t = economy.selected();
    let reach = t.reach_m;
    let pulse_budget = t.area_per_s * t.pulse_s as f64;
    let visual_radius = (pulse_budget / std::f64::consts::PI).sqrt() as f32;
    state.radius = t
        .width_m
        .map_or(visual_radius, |w| visual_radius.max(w * 0.5));
    let held = state.capture
        && state.delay <= 0.
        && !shop.open
        && review
            .as_ref()
            .map_or_else(|| mouse.pressed(MouseButton::Left), |r| r.holding);
    let debug = review.is_none()
        && state.capture
        && !shop.open
        && economy.sandbox()
        && keys.pressed(KeyCode::KeyE);
    // Actual nearest visible terrain or tagged roof/tree snow, never the
    // old walking-support proxy behind a solid wall. The sandbox radius is
    // intentionally a separate debug action, not a bypass for normal tools.
    let target = if debug {
        let p = player.translation.xz();
        Some(preview_contact_runtime::ThawTarget {
            point: Vec3::new(
                p.x,
                patch.height(p.x, p.y) + 0.15 * patch.frost(p.x, p.y),
                p.y,
            ),
            world_xz: p,
            distance_m: 0.,
            surface: preview_contact_runtime::ThawSurface::Ground,
        })
    } else if held {
        use preview_contact_runtime::ContactOutcome;
        let eye_height = body
            .eye_height
            .min(player.translation.y - patch.support(player.translation.x, player.translation.z));
        let ground_reach = ground_gesture_range(&t.id, reach, eye_height, -player.forward().y);
        let (outcome, surface) = preview_contact_runtime::resolve_contact_with_surface(
            &scene,
            player.translation,
            *player.forward(),
            ground_reach,
            |xz| {
                if xz.x.abs() >= HALF || xz.y.abs() >= HALF {
                    return None;
                }
                let frost = patch.frost(xz.x, xz.y);
                let water = patch.water_height(xz.x, xz.y);
                Some(preview_contact_runtime::GroundSurface {
                    height_m: water.unwrap_or_else(|| patch.height(xz.x, xz.y) + 0.15 * frost),
                    snow_present: water.is_none() && frost > 0.,
                })
            },
        );
        let ground_hit = matches!(outcome, ContactOutcome::BareTerrain)
            || outcome
                .target()
                .is_some_and(|t| matches!(t.surface, preview_contact_runtime::ThawSurface::Ground));
        // A mesh lying between the normal and floor limits still occludes
        // the floor. Never turn this additional scan into a distant hit.
        let too_far = !ground_hit
            && ground_reach > reach
            && (surface.is_some_and(|(p, _)| p.distance(player.translation) > reach)
                || outcome.target().is_some_and(|t| t.distance_m > reach));
        let (outcome, surface) = if too_far {
            (ContactOutcome::Miss, None)
        } else {
            (outcome, surface)
        };
        // The bare branch remains an occluder. Its silhouette and normal survive
        // removal of the local deposit, even over previously paid ground.
        let outcome = if outcome.target().is_some_and(|t| {
            matches!(t.surface,
            preview_contact_runtime::ThawSurface::Local(id) if preview_vegetation_snow::is_tree(id)
                && !trees.can_heat(id, t.point, state.radius))
        }) {
            ContactOutcome::BareTerrain
        } else {
            outcome
        };
        state.tool_surface = surface.map(|(p, n)| {
            if !ground_hit || patch.water_height(p.x, p.z).is_some() {
                return (p, n);
            }
            // Gradient of the same visible surface, independent of the heat radius.
            let h = |x, z| patch.height(x, z) + 0.15 * patch.frost(x, z);
            let d = 0.08;
            let normal = Vec3::new(
                h(p.x - d, p.z) - h(p.x + d, p.z),
                2. * d,
                h(p.x, p.z - d) - h(p.x, p.z + d),
            );
            (p, normal.normalize_or(Vec3::Y))
        });
        state.tool_aim = match outcome {
            ContactOutcome::Target(t) => tool_vfx::Aim::Contact(t.point),
            // A dry impact deflects the jet without a melt receipt.
            ContactOutcome::Miss => tool_vfx::Aim::Free,
            ContactOutcome::BareTerrain => tool_vfx::Aim::Exposed,
            _ => tool_vfx::Aim::Blocked,
        };
        outcome.target()
    } else {
        None
    };
    state.target = target.map(|t| t.world_xz);
    state.contact_point = target.map(|t| t.point);
    state.local_surface = target.and_then(|t| match t.surface {
        preview_contact_runtime::ThawSurface::Local(id) => Some(id),
        _ => None,
    });
    state.in_reach = target.is_some();
    state.hot = (held || debug) && state.in_reach;
    let (mt, vis) = &mut *marker;
    **vis = Visibility::Hidden;
    if let Some(target) = target {
        let point = target.world_xz;
        if debug {
            state.radius = WARM_RADIUS;
            state.warm_elapsed += time.delta_secs();
            if state.warm_elapsed >= 0.6 {
                state.warm_elapsed = 0.;
                patch.begin_heat_batch();
                let area = patch.heat(point, WARM_RADIUS, 255);
                economy.record_area(area);
            }
            let _ = economy.tick_heat(time.delta_secs_f64(), false, false);
        } else {
            state.warm_elapsed = 0.;
            let pulses = economy.tick_heat(time.delta_secs_f64(), held, true);
            if !pulses.is_empty() {
                patch.begin_heat_batch();
            }
            for pulse in pulses {
                // Ground and elevated mesh targets share the single E243
                // reference-sphere area ledger. A visible local hit supplies
                // the actual constrained center/ID; it is never paid twice.
                let tree = state
                    .local_surface
                    .filter(|&id| preview_vegetation_snow::is_tree(id));
                if tree.is_some_and(|id| !trees.can_heat(id, target.point, pulse.radius_m)) {
                    break;
                }
                let area = patch.heat_budget(point, pulse.radius_m, pulse.budget_m2);
                state.tool_receipt |= area > 0.;
                if let Some(id) = tree {
                    state.tool_receipt |= trees.confirm(id, target.point, pulse.radius_m, area);
                }
                economy.record_area(area);
                if area > 0.
                    && let Some(id) = state.local_surface
                {
                    info!(
                        "FOREST_VISIBLE_LOCAL_CONTACT surface={id} point={:?} reach_m={:.4} area_m2={area:.8}",
                        target.point, target.distance_m
                    );
                }
            }
        }
        mt.translation = target.point + Vec3::Y * 0.012;
        if state.hot && debug {
            **vis = Visibility::Visible;
            mt.scale = Vec3::splat((state.radius / 0.25).clamp(0.15, 3.0));
        }
    } else {
        let _ = economy.tick_heat(time.delta_secs_f64(), held, false);
    }
    let receipt = state.tool_receipt;
    state.use_cycle.advance(
        economy.selected_index(),
        held && !debug && economy.selected().supported,
        time.delta_secs_f64(),
        economy.selected().pulse_s,
        receipt,
    );
}
fn update_hud(
    state: Res<Control>,
    patch: Res<Patch>,
    economy: Res<ForestEconomy>,
    mut progress: Single<&mut Text, With<ProgressReadout>>,
    mut help: Single<&mut Text, (With<HelpReadout>, Without<ProgressReadout>)>,
) {
    if patch.is_changed() {
        progress.0 = format!(
            "{:.4} m² aufgetaut   •   {:.1}% der Spielprobe",
            patch.area,
            100. * patch.area / (4. * HALF as f64 * HALF as f64)
        );
    }
    if state.is_changed() || economy.is_changed() {
        let prompt = match state.tool_aim {
            _ if !state.capture => "Klicken zum Spielen",
            tool_vfx::Aim::Contact(_) => "Schnee im Ziel",
            tool_vfx::Aim::Exposed => "Schon frei",
            tool_vfx::Aim::Blocked => "Hindernis",
            tool_vfx::Aim::Free => "Außer Reichweite",
            tool_vfx::Aim::Idle
                if matches!(economy.selected().id.as_str(), "atem" | "feuerstock") =>
            {
                "Auf nahen Schnee hinunterblicken"
            }
            _ => "WASD zum Gehen",
        };
        let text = format!(
            "{prompt}   •   LMB Wärme   •   Strg Bücken   •   F Tür   •   B Laden   •   Shift Sprint"
        );
        if help.0 != text {
            help.0 = text;
        }
    }
}
fn sound(
    time: Res<Time>,
    state: Res<Control>,
    keys: Res<ButtonInput<KeyCode>>,
    audio: Res<PreviewAudio>,
    economy: Res<ForestEconomy>,
    patch: Res<Patch>,
    shop: Res<preview_shop::ShopState>,
    player: Single<(&Transform, &Player)>,
    mut commands: Commands,
    mut step: Local<preview_local_footsteps::PreviewLocalFootsteps>,
    mut heat: Local<preview_audio::PreviewHeatAudio>,
    mut melt: Local<preview_audio::MeltVoice>,
    mut ignition: Local<Option<Entity>>,
    clips: Res<Assets<pcm::PcmClip>>,
) {
    use preview_local_footsteps::{FootstepConfig, FootstepFrame, FootstepStance};
    let (transform, body) = *player;
    let stance = if keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight) {
        FootstepStance::Crouch
    } else if keys.pressed(KeyCode::ShiftLeft) {
        FootstepStance::Sprint
    } else {
        FootstepStance::Walk
    };
    step.tick(
        &mut commands,
        FootstepFrame {
            position: transform.translation.xz(),
            dt_s: time.delta_secs(),
            grounded: body.altitude <= 0.01,
            active: state.capture && state.delay <= 0.0 && !shop.open,
            stance,
            rebase_serial: 0,
        },
        &FootstepConfig::default(),
        &clips,
        &audio.snow,
        &audio.ground,
        |xz| Some(patch.frost(xz.x, xz.y)),
    );
    let tool = economy.selected();
    let handle = audio.tool_cues.get(&tool.id).unwrap_or(&audio.heat);
    let cue = clips.get(handle).map(|c| (handle, c.seconds()));
    let index = economy.selected_index();
    let enabled = state.capture && state.delay <= 0. && !shop.open && tool.supported;
    let action = &state.use_cycle;
    let valid =
        enabled && (action.active() || heat.finishing_local_impulse(&tool.id, action.serial));
    if action.trigger {
        heat.confirm_local_pulse(action.serial);
    }
    if let Some(hiss) = clips.get(&audio.melt) {
        let level = match tool.id.as_str() {
            "atem" => 0.013,
            "feuerstock" | "feuerzeug" => 0.026,
            _ => 0.046,
        };
        melt.tick(
            &mut commands,
            enabled,
            index,
            state.tool_receipt,
            time.delta_secs(),
            &audio.melt,
            hiss.seconds(),
            level,
        );
    }
    let gain = 0.12;
    let cue_decision = heat.tick(
        &mut commands,
        time.delta_secs(),
        valid,
        action.serial,
        &tool.id,
        tool.pulse_s,
        cue,
        gain,
    );
    // The authored lighter sound has a separate, non-looping wheel strike
    // (src/audio/tools.rs). Only a confirmed loop start can play it. Keep
    // one short voice and discard it immediately on stop or replacement.
    if cue_decision.stop || cue_decision.play.is_some() {
        if let Some(old) = ignition.take() {
            commands.entity(old).try_despawn();
        }
        if cue_decision.play == Some(preview_audio::HeatPlayback::ContinuousLoop)
            && tool.id == "feuerzeug"
        {
            *ignition = Some(
                commands
                    .spawn((
                        AudioPlayer(audio.ignite.clone()),
                        PlaybackSettings::DESPAWN.with_volume(Volume::Linear(gain)),
                    ))
                    .id(),
            );
        }
    }
    if cue_decision.play.is_some() {
        info!(
            "TOOL_CUE_FRAME tool={} revision={} frame={}",
            tool.id,
            patch.revision,
            time.elapsed_secs_f64()
        );
    }
}
fn melt_frames(meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) -> MeltFrames {
    let mut frames = |steam| {
        (0..16)
            .map(|i| meshes.add(tool_vfx::melt_mesh(steam, i)))
            .collect()
    };
    let material = materials.add(StandardMaterial {
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    MeltFrames {
        steam: frames(true),
        splash: frames(false),
        steam_mat: material.clone(),
        splash_mat: material,
    }
}
impl MeltParticle {
    // Apply the contact scale on the first frame too. An
    // identity transform would briefly show a metre-wide puff on a tiny hit.
    fn pose(&self) -> Transform {
        let rise = self.age * self.size * if self.steam { 0.58 } else { 0.12 };
        let origin = self.origin + Vec3::Y * rise;
        let size = self.size
            * if self.steam {
                1.0 + self.age * 0.24
            } else {
                1.0
            };
        Transform::from_translation(origin).with_scale(Vec3::splat(size))
    }
}
fn melt_fx(
    time: Res<Time>,
    state: Res<Control>,
    patch: Res<Patch>,
    frames: Res<MeltFrames>,
    mut particles: Query<
        (
            &mut MeltParticle,
            &mut Transform,
            &mut Mesh3d,
            &mut MeshMaterial3d<StandardMaterial>,
            &mut Visibility,
        ),
        Without<Player>,
    >,
    mut seen: Local<u64>,
    mut gizmos: Gizmos,
    economy: Res<ForestEconomy>,
    mut selected: Local<usize>,
) {
    let switched = *selected != economy.selected_index();
    *selected = economy.selected_index();
    if state.hot && state.tool_aim == tool_vfx::Aim::Idle {
        if let Some(center) = state.target {
            let points = (0..=56).map(|i| {
                let a = i as f32 / 56.0 * std::f32::consts::TAU;
                let x = center.x + a.cos() * state.radius;
                let z = center.y + a.sin() * state.radius;
                Vec3::new(
                    x,
                    state
                        .contact_point
                        .filter(|_| state.local_surface.is_some())
                        .map_or_else(|| patch.height(x, z) + 0.06, |p| p.y + 0.03),
                    z,
                )
            });
            gizmos.linestrip(points, Color::srgba(0.90, 0.68, 0.28, 0.65));
        }
    }
    for (mut p, mut tr, mut mesh, _, mut visibility) in &mut particles {
        if *visibility == Visibility::Hidden {
            continue;
        }
        p.age += time.delta_secs();
        let fps = if p.steam { 14.0 } else { 24.0 };
        let frame = (p.age * fps) as usize;
        if switched || frame >= 16 {
            *visibility = Visibility::Hidden;
            continue;
        }
        let sheet = if p.steam {
            &frames.steam
        } else {
            &frames.splash
        };
        mesh.0 = sheet[frame].clone();
        *tr = p.pose();
    }
    if let Some((lo, hi)) = patch.changed {
        let center = (lo + hi) * 0.5;
        if patch.revision != *seen {
            let breath = economy.selected().id == "atem" && state.tool_aim != tool_vfx::Aim::Idle;
            let mut free = particles
                .iter_mut()
                .filter(|(_, _, _, _, vis)| **vis == Visibility::Hidden);
            let mut emitted = false;
            // A single, small steam puff on the real breath mark lets
            // the player read the newly exposed patch through the cloud.
            for i in if breath { 1..2 } else { 0..3 } {
                let a = (patch.revision as f32 * 2.399 + i as f32 * 2.094) % std::f32::consts::TAU;
                let r = if i == 0 {
                    patch.last_radius * 0.15
                } else {
                    patch.last_radius * 0.68
                };
                let x = center.x + a.cos() * r;
                let z = center.y + a.sin() * r;
                if patch.frost(x, z) < 0.99 {
                    let steam = i != 0;
                    let size =
                        (patch.last_radius * if breath { 1.1 } else { 1.6 }).clamp(0.06, 1.0);
                    let origin = Vec3::new(
                        x,
                        state
                            .contact_point
                            .filter(|_| state.local_surface.is_some())
                            .map_or_else(
                                || patch.support(x, z) + 0.15 * patch.frost(x, z),
                                |p| p.y,
                            )
                            + if steam { 0.65 * size } else { 0.25 * size },
                        z,
                    );
                    let (mesh, material) = if steam {
                        (&frames.steam[0], &frames.steam_mat)
                    } else {
                        (&frames.splash[0], &frames.splash_mat)
                    };
                    let Some((mut particle, mut tr, mut geometry, mut mat, mut visibility)) =
                        free.next()
                    else {
                        break;
                    };
                    if !emitted {
                        info!("FOREST_MELT_FX revision={}", patch.revision);
                        emitted = true;
                    }
                    *particle = MeltParticle {
                        age: 0.,
                        origin,
                        steam,
                        size,
                    };
                    *tr = particle.pose();
                    geometry.0 = mesh.clone();
                    mat.0 = material.clone();
                    *visibility = Visibility::Inherited;
                }
            }
        }
    }
    *seen = patch.revision;
}
fn walk_route(patch: &Patch, start: Vec2, goal: Vec2) -> Option<Vec<Vec2>> {
    use std::collections::{HashMap, VecDeque};
    let step = 0.16_f32;
    let key = |p: Vec2| ((p.x / step).round() as i32, (p.y / step).round() as i32);
    let point = |k: (i32, i32)| Vec2::new(k.0 as f32 * step, k.1 as f32 * step);
    let s = key(start);
    let g = key(goal);
    let mut prev = HashMap::from([(s, s)]);
    let mut queue = VecDeque::from([s]);
    while let Some(k) = queue.pop_front() {
        let a = point(k);
        if k == g || a.distance(goal) < step * 1.6 {
            let mut r = vec![a];
            let mut k2 = k;
            while k2 != s {
                k2 = prev[&k2];
                r.push(point(k2));
            }
            r.reverse();
            return Some(r);
        }
        if prev.len() > 18000 {
            return None;
        }
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let n = (k.0 + dx, k.1 + dz);
            let b = point(n);
            if prev.contains_key(&n) || b.distance(start) > 18. || !patch.passable(b.x, b.y) {
                continue;
            }
            if (patch.support(a.x, a.y) - patch.support(b.x, b.y)).abs() > 0.28 {
                continue;
            }
            prev.insert(n, k);
            queue.push_back(n);
        }
    }
    None
}
fn proof(
    roots: Query<(&Name, &GlobalTransform), Without<Player>>,
    mut sun: Single<&mut DirectionalLight>,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut commands: Commands,
    mut proof: ResMut<Proof>,
    slot: Res<PreviewSaveSlot>,
    mut patch: ResMut<Patch>,
    mut economy: ResMut<ForestEconomy>,
    mut shop: ResMut<preview_shop::ShopState>,
    mut control: ResMut<Control>,
    mut player: Single<(&mut Transform, &mut Player)>,
    mut exit: MessageWriter<AppExit>,
) {
    if proof.directory.is_some()
        && (std::env::var_os("FOREST_REVIEW_ROUTE").is_some()
            || std::env::var_os("FOREST_TOOL_REVIEW").is_some())
    {
        return;
    }
    if keys.just_pressed(KeyCode::F12) {
        let name = format!(
            "forest-{}.png",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs()
        );
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(name));
    }
    let Some(path) = proof.directory.clone() else {
        return;
    };
    if std::env::var("FOREST_LOAD").as_deref() == Ok("1") {
        let start = *proof.start.get_or_insert(time.elapsed_secs_f64());
        let elapsed = time.elapsed_secs_f64() - start;
        if proof.phase == 0 && elapsed >= 12. {
            let initial = Patch::new(patch.up);
            let p = Vec2::new(0., 20.);
            let h = initial.support(p.x, p.y);
            let tr = Transform::from_xyz(p.x + 0.17, h + 0.43, p.y + 0.18)
                .looking_at(Vec3::new(p.x, h + 0.15, p.y), Vec3::Y);
            let (target, _) = ground_target(&initial, tr.translation, *tr.forward(), 0.5)
                .expect("original breath point");
            let before = economy.balance();
            let area = economy.area();
            let old = patch.mask.snapshot();
            let a = patch.heat_budget(
                target,
                (0.01_f64 / std::f64::consts::PI).sqrt() as f32,
                0.01,
            );
            assert_eq!(a, 0.);
            economy.record_area(a);
            assert_eq!(before.to_bits(), economy.balance().to_bits());
            assert_eq!(area.to_bits(), economy.area().to_bits());
            assert_eq!(old, patch.mask.snapshot());
            assert!(economy.selected().id == "feuerstock");
            let (camera, _) = &mut *player;
            **camera = tr;
            println!(
                "E249_NATIVE_RESTORE area={area:.9} balance={before:.9} selected={} duplicate_m2={a} identical_mask=true",
                economy.selected().id
            );
            proof.phase = 1;
        } else if proof.phase == 1 && elapsed >= 15. {
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(path.join("06-save-restored.png")));
            proof.phase = 2;
        } else if proof.phase == 2 && elapsed >= 17. {
            exit.write(AppExit::Success);
            proof.phase = 3;
        }
        return;
    }
    let start = *proof.start.get_or_insert(time.elapsed_secs_f64());
    let elapsed = time.elapsed_secs_f64() - start;
    if std::env::var_os("FOREST_MATERIAL_PROOF").is_some() {
        if elapsed < 10. || elapsed < proof.next_pulse {
            return;
        }
        let (tr, _) = &mut *player;
        let shot = proof.phase / 2;
        let names = [
            "path",
            "track",
            "grass",
            "reeds",
            "shore",
            "amber",
            "service",
            "foundation",
        ];
        if (8..56).contains(&shot) {
            let frame = shot - 8;
            let x = (frame % 24) as f32 / 23.;
            let bank = (0..100)
                .map(|i| Vec2::new(-15. - i as f32, -90.))
                .find(|v| patch.water_height(v.x, v.y).is_some())
                .unwrap();
            let eye = if frame < 24 {
                Vec2::new(1.1 + x * 1.9, 21. - x)
            } else {
                bank + Vec2::new(1.8 - x, 2. - x)
            };
            let ground = patch.height(eye.x, eye.y);
            **tr = Transform::from_xyz(eye.x, ground + 1.05, eye.y)
                .looking_at(Vec3::new(eye.x - 0.6, ground, eye.y - 1.), Vec3::Y);
            if proof.phase % 2 == 1 {
                commands
                    .spawn(Screenshot::primary_window())
                    .observe(save_to_disk(path.join(format!("move-{frame:02}.png"))));
            }
            proof.phase += 1;
            proof.next_pulse = elapsed + if proof.phase == 112 { 1.5 } else { 0.05 };
            return;
        }
        if shot as usize >= names.len() {
            exit.write(AppExit::Success);
            return;
        }
        if proof.phase % 2 == 0 {
            let reed = roots
                .iter()
                .filter(|(n, _)| {
                    n.as_str().starts_with("Understory ")
                        && (n.contains("coastal_reed") || n.contains("marsh_plant"))
                })
                .map(|(_, t)| t.translation().xz())
                .min_by(|a, b| {
                    let target = Vec2::new(-48., -78.);
                    a.distance_squared(target)
                        .total_cmp(&b.distance_squared(target))
                })
                .expect("shore plants");
            let dir = (Vec2::new(-70., -90.) - reed).normalize();
            // Find the actual first wet mesh vertex, independent of plant placement.
            let bank = (0..100)
                .map(|i| Vec2::new(-15. - i as f32, -90.))
                .find(|v| patch.water_height(v.x, v.y).is_some())
                .expect("seed 42 lake");
            let pier = roots
                .iter()
                .filter(|(n, _)| {
                    n.as_str() == "Masonry foundation support"
                        || n.as_str() == "Terraced cabin approach step"
                })
                .map(|(_, t)| t.translation().xz())
                .max_by(|a, b| a.y.total_cmp(&b.y))
                .expect("village masonry");
            let (eye, h, focus, offset) = match shot {
                0 => (Vec2::new(0., 24.), 2.6, Vec2::new(0., -13.), 0.7),
                1 => (Vec2::new(0., 21.), 0.8, Vec2::new(0., 19.8), 0.),
                2 => (Vec2::new(2., 21.), 0.75, Vec2::new(3., 19.9), 0.),
                3 => (reed - dir * 4.8, 2.5, reed + dir * 5., 0.4),
                4 | 5 => (bank + Vec2::new(1.7, 2.1), 1.65, bank, 0.),
                6 => (Vec2::new(-31., 15.), 7., Vec2::new(-31., 7.), 1.),
                _ => (pier + Vec2::new(1.1, 2.1), 0.72, pier, 0.22),
            };
            if !matches!(shot, 1 | 2 | 5) {
                patch.begin_heat_batch();
                if shot == 0 {
                    for z in [20., 10., 0., -10., -20.] {
                        patch.heat(Vec2::new(0., z), 10., 255);
                    }
                } else {
                    patch.heat(focus, 10., 255);
                }
            }
            sun.color = if shot == 5 {
                Color::srgb(1., 0.64, 0.36)
            } else {
                Color::srgb(1., 0.91, 0.77)
            };
            let point = |v: Vec2| {
                Vec3::new(
                    v.x,
                    patch
                        .water_height(v.x, v.y)
                        .unwrap_or_else(|| patch.height(v.x, v.y)),
                    v.y,
                )
            };
            **tr = Transform::from_translation(point(eye) + Vec3::Y * h).looking_at(
                Vec3::new(
                    focus.x,
                    if shot == 3 {
                        point(reed).y
                    } else {
                        point(focus).y
                    },
                    focus.y,
                ) + Vec3::Y * offset,
                Vec3::Y,
            );
            println!("MATERIAL_PROOF shot={shot} eye={eye:?} target={focus:?}");
            proof.next_pulse = elapsed + 2.5;
        } else {
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(
                    path.join(format!("{shot}-{}.png", names[shot as usize])),
                ));
            proof.next_pulse = elapsed + 0.8;
        }
        proof.phase += 1;
        return;
    }
    let eye_for = |patch: &Patch, p: Vec2| {
        let h = patch.support(p.x, p.y);
        Transform::from_xyz(p.x + 0.17, h + 0.43, p.y + 0.18).looking_at(
            Vec3::new(p.x, h + 0.15 * patch.frost(p.x, p.y), p.y),
            Vec3::Y,
        )
    };
    if proof.phase == 0 && elapsed >= 12. {
        let p = Vec2::new(0., 20.);
        let h = patch.support(p.x, p.y);
        assert!(ground_target(&patch, Vec3::new(p.x, h + 1.68, p.y), Vec3::NEG_Y, 0.5).is_none());
        assert!(economy.tick_heat(0.02, true, false).is_empty());
        let (tr, _) = &mut *player;
        **tr = eye_for(&patch, p);
        proof.phase = 1;
    } else if proof.phase == 1 && elapsed >= 14. {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.join("01-breath-before.png")));
        proof.phase = 2;
    } else if proof.phase == 2 && elapsed >= 15. {
        let (tr, _) = &mut *player;
        let (p, reach) = ground_target(
            &patch,
            tr.translation,
            *tr.forward(),
            economy.selected().reach_m,
        )
        .expect("reachable crouched breath");
        let before = patch.height(p.x, p.y);
        let pulses = economy.tick_heat(0.02, true, true);
        assert_eq!(pulses.len(), 1);
        let pulse = &pulses[0];
        assert!((pulse.budget_m2 - 0.01).abs() < 1e-10);
        patch.begin_heat_batch();
        let gained = patch.heat_budget(p, pulse.radius_m, pulse.budget_m2);
        economy.record_area(gained);
        assert!(
            gained >= 0.0099 && gained <= 0.0100000001,
            "breath budget {gained}"
        );
        assert_eq!(before.to_bits(), patch.height(p.x, p.y).to_bits());
        proof.point = Some(p);
        proof.pulse_count = 1;
        control.hot = true;
        control.radius = pulse.radius_m;
        control.target = Some(p);
        println!(
            "E247_BREATH_PROOF budget_m2={:.6} changed_m2={gained:.6} radius_m={:.6} reach_m={reach:.4} unchanged_earth=true",
            pulse.budget_m2, pulse.radius_m
        );
        proof.phase = 3;
    } else if proof.phase == 3 && elapsed >= 17. {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.join("02-breath-after.png")));
        proof.phase = 4;
    } else if proof.phase == 4 && elapsed >= 18. {
        let p = proof.point.unwrap();
        let mut repeat = 0.0;
        let _ = economy.tick_heat(1.0, false, false);
        patch.begin_heat_batch();
        let repeat_pulses = economy.tick_heat(0.02, true, true);
        assert_eq!(repeat_pulses.len(), 1);
        for pulse in repeat_pulses {
            let a = patch.heat_budget(p, pulse.radius_m, pulse.budget_m2);
            economy.record_area(a);
            repeat += a;
        }
        println!("E247_BREATH_REPEAT new_area={repeat:.8}");
        assert!(repeat <= 0.00015, "same breath footprint credited twice");
        proof.next_pulse = elapsed + 1.;
        proof.phase = 5;
    } else if proof.phase == 5 && elapsed >= proof.next_pulse {
        let p = Vec2::new(proof.pulse_count as f32 * 0.17, 20.);
        let (tr, _) = &mut *player;
        **tr = eye_for(&patch, p);
        let (target, _) = ground_target(
            &patch,
            tr.translation,
            *tr.forward(),
            economy.selected().reach_m,
        )
        .expect("breath target");
        patch.begin_heat_batch();
        for pulse in economy.tick_heat(1.0, true, true) {
            let a = patch.heat_budget(target, pulse.radius_m, pulse.budget_m2);
            economy.record_area(a);
            control.radius = pulse.radius_m;
        }
        control.target = Some(target);
        control.hot = true;
        proof.pulse_count += 1;
        proof.next_pulse += 1.0;
        if proof.pulse_count >= 34 {
            println!(
                "E247_NORM_PROGRESSION pulses={} area={:.6} balance={:.6}",
                proof.pulse_count,
                economy.area(),
                economy.balance()
            );
            proof.phase = 6;
            proof.next_pulse = elapsed + 1.;
        }
    } else if proof.phase == 6 && elapsed >= proof.next_pulse {
        let (tr, _) = &mut *player;
        let x = -10.;
        let z = 18.;
        **tr = Transform::from_xyz(x, patch.support(x, z) + EYE, z)
            .looking_at(Vec3::new(-20., patch.support(-20., 18.) + 1., 18.), Vec3::Y);
        control.hot = false;
        let idx = economy
            .tools()
            .iter()
            .position(|t| t.id == "feuerstock")
            .expect("existing firestone");
        assert!(economy.balance() >= economy.tools()[idx].price);
        shop.open = true;
        shop.request_purchase(idx);
        proof.phase = 7;
        proof.next_pulse = elapsed + 2.;
    } else if proof.phase == 7 && elapsed >= proof.next_pulse {
        let idx = economy
            .tools()
            .iter()
            .position(|t| t.id == "feuerstock")
            .unwrap();
        assert!(economy.is_owned(idx), "native shop path did not purchase");
        if let Some(path) = &slot.0 {
            let world = patch.save_world().expect("native proof save identity");
            preview_persistence::save_preview(path, &world, &patch.mask, &economy)
                .expect("native isolated proof save");
            println!(
                "E249_NATIVE_SAVE area={:.9} balance={:.9} selected={}",
                economy.area(),
                economy.balance(),
                economy.selected().id
            );
        }
        println!(
            "E247_NATIVE_SHOP_PROOF owned={} selected={} balance={:.6}",
            economy.tools()[idx].id,
            economy.selected().id,
            economy.balance()
        );
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.join("03-shop-purchased.png")));
        proof.phase = 8;
        proof.next_pulse = elapsed + 2.;
    } else if proof.phase == 8 && elapsed >= proof.next_pulse {
        shop.open = false;
        control.hot = false;
        let (outside, inside) = preview_layout::cabin_route("villages/haeuser/huette_foerster")
            .expect("authored cabin route");
        proof.route = walk_route(&patch, outside, inside).expect("native walkable cabin route");
        proof.route_idx = 0;
        let first = proof.route[0];
        let (tr, _) = &mut *player;
        **tr = Transform::from_xyz(first.x, patch.support(first.x, first.y) + EYE, first.y)
            .looking_at(
                Vec3::new(inside.x, patch.support(inside.x, inside.y) + 1.2, inside.y),
                Vec3::Y,
            );
        println!(
            "E247_NATIVE_CABIN_ROUTE steps={} outside={outside:?} inside={inside:?}",
            proof.route.len()
        );
        proof.next_pulse = elapsed + 1.;
        proof.phase = 9;
    } else if proof.phase == 9 && elapsed >= proof.next_pulse {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.join("04-cabin-exterior.png")));
        proof.next_pulse = elapsed + 0.3;
        proof.phase = 10;
    } else if proof.phase == 10 && elapsed >= proof.next_pulse {
        if proof.route_idx + 1 < proof.route.len() {
            let a = proof.route[proof.route_idx];
            proof.route_idx += 1;
            let p = proof.route[proof.route_idx];
            assert!(patch.passable(p.x, p.y));
            assert!((patch.support(a.x, a.y) - patch.support(p.x, p.y)).abs() <= 0.28);
            let aim = proof.route[(proof.route_idx + 4).min(proof.route.len() - 1)];
            let (tr, _) = &mut *player;
            tr.translation = Vec3::new(p.x, patch.support(p.x, p.y) + EYE, p.y);
            if p.distance(aim) > 0.015 {
                tr.look_at(
                    Vec3::new(aim.x, patch.support(aim.x, aim.y) + EYE, aim.y),
                    Vec3::Y,
                );
            }
            proof.next_pulse = elapsed + 0.06;
        } else {
            proof.next_pulse = elapsed + 1.0;
            proof.phase = 11;
        }
    } else if proof.phase == 11 && elapsed >= proof.next_pulse {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.join("05-cabin-interior.png")));
        println!(
            "E247_NATIVE_CABIN_ENTERED steps={} verified=true",
            proof.route_idx
        );
        proof.next_pulse = elapsed + 1.0;
        proof.phase = 12;
    } else if proof.phase == 12 && elapsed >= proof.next_pulse {
        println!(
            "FOREST_PROOF_COMPLETE area={:.6} balance={:.6} revision={}",
            patch.area,
            economy.balance(),
            patch.revision
        );
        exit.write(AppExit::Success);
        proof.phase = 13;
    }
}
#[cfg(test)]
mod play_tests {
    use super::*;
    #[test]
    fn standing_gestures_reach_nearby_ground_but_do_not_extend_horizontal_aim() {
        for (id, radius) in [("atem", 0.5), ("feuerstock", 0.7)] {
            let down = 52_f32.to_radians().sin();
            let limit = ground_gesture_range(id, radius, EYE, down);
            assert!(limit * down > EYE);
            assert_eq!(ground_gesture_range(id, radius, EYE, 0.), radius);
            assert_eq!(ground_gesture_range(id, radius, EYE, -0.5), radius);
            assert_eq!(ground_gesture_range(id, radius, CROUCH_EYE, down), radius);
            assert_eq!(ground_gesture_range(id, radius, EYE + 1., down), limit);
        }
        assert_eq!(ground_gesture_range("feuerzeug", 0.8, EYE, 1.), 0.8);
    }

    #[test]
    fn steam_uses_the_contact_scale_from_its_first_frame() {
        let p = MeltParticle {
            age: 0.,
            origin: Vec3::X,
            steam: true,
            size: 0.061,
        };
        let pose = p.pose();
        assert_eq!(pose.translation, p.origin);
        assert_eq!(pose.scale, Vec3::splat(p.size));
        assert!(pose.rotation.is_finite());
    }
    #[test]
    fn walkable_route_and_unchanged_ground_after_thaw() {
        let mut p = Patch::new(default_up());
        let centers = [
            (0., 20.),
            (0., -5.),
            (-8., -22.),
            (1., -37.),
            (6., -53.),
            (40., -20.),
            (62., -20.),
        ];
        for (x, z) in centers {
            assert!(p.water_height(x, z).is_none());
        }
        let h = p.height(0., 20.);
        p.heat(Vec2::new(0., 20.), WARM_RADIUS, 255);
        assert_eq!(p.height(0., 20.).to_bits(), h.to_bits());
        assert_eq!(p.frost(0., 20.), 0.);
        assert!(p.area > 90. && p.area < 180.);
        let area = p.area;
        p.heat(Vec2::new(0., 20.), WARM_RADIUS, 255);
        assert_eq!(p.area, area);
        assert!(p.water_height(-70., -90.).is_some() || p.water_height(-70., -105.).is_some());
    }
}

#[path = "../src/forest_planet/preview_mips.rs"]
mod preview_mips;
#[path = "../src/forest_planet/preview_village_finish.rs"]
mod village_finish;
