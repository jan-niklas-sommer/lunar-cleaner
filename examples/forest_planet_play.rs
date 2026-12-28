//! Playable, native solo ForestSurfaceV1 vertical-slice preview.
//! Explicitly isolated from legacy worlds, saves, economy and multiplayer.
#[allow(dead_code)]
#[path = "../src/audio/pcm.rs"]
mod pcm;
#[path = "../src/forest_planet/preview_ground.rs"]
mod preview_ground;
#[path = "../src/forest_planet/preview_layout.rs"]
mod preview_layout;
#[path = "../src/forest_planet/preview_local_frost.rs"]
mod preview_local_frost;
#[path = "../src/forest_planet/preview_vegetation_snow.rs"]
mod preview_vegetation_snow;
#[allow(dead_code)]
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[allow(dead_code)]
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
use bevy::{
    app::AppExit,
    asset::AssetPlugin,
    audio::AddAudioSource,
    input::mouse::AccumulatedMouseMotion,
    math::DVec3,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::{CursorGrabMode, CursorOptions, PresentMode, PrimaryWindow},
};
use std::path::PathBuf;
use terrain::{ForestTerrain, WaterKind};
use thaw::FrostSurface;
pub const HALF: f32 = 140.0;
const RADIUS: f64 = 2000.0;
// Local, explicit preview-only tuning: not canonical economy/host balancing.
const EYE: f32 = 1.68;
const WARM_RADIUS: f32 = 6.5;
#[derive(Resource)]
pub struct Patch {
    earth: ForestTerrain,
    mask: FrostSurface,
    up: DVec3,
    east: DVec3,
    south: DVec3,
    pub revision: u64,
    pub changed: Option<(Vec2, Vec2)>,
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
            mask: FrostSurface::new(RADIUS, 4096).unwrap(),
            up,
            east,
            south,
            revision: 0,
            changed: None,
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
    fn heat(&mut self, p: Vec2, radius: f32, amount: u8) {
        let d = self.direction(p.x, p.y);
        let delta = self.mask.apply_disc(d, radius as f64, amount).unwrap();
        if delta.changed_cells > 0 {
            self.revision += 1;
            let ext = Vec2::splat(radius + 2.0);
            self.changed = Some((p - ext, p + ext));
            self.area += delta.newly_thawed_m2;
        }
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
#[derive(Component)]
struct MeltParticle {
    age: f32,
    origin: Vec3,
    steam: bool,
}
#[derive(Resource, Default)]
struct Control {
    capture: bool,
    delay: f32,
    warm_elapsed: f32,
    hot: bool,
    target: Option<Vec2>,
}
#[derive(Resource)]
struct Proof {
    directory: Option<PathBuf>,
    start: Option<f64>,
    phase: u8,
}
#[derive(Resource)]
struct PreviewAudio {
    snow: Handle<pcm::PcmClip>,
    ground: Handle<pcm::PcmClip>,
    heat: Handle<pcm::PcmClip>,
}
#[derive(Resource)]
struct PreviewAssetRoot(PathBuf);
fn main() -> AppExit {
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
    let patch = Patch::new(up);
    println!(
        "FOREST_PREVIEW_START seed=42 radius=2000 up={:?} asset_root={asset_root} immutable_earth=true",
        patch.up
    );
    App::new()
        .insert_resource(PreviewAssetRoot(PathBuf::from(&asset_root)))
        .insert_resource(patch)
        .insert_resource(Control::default())
        .insert_resource(Proof {
            directory: proof_dir,
            start: None,
            phase: 0,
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
                        resolution: (1440, 900).into(),
                        present_mode: PresentMode::AutoVsync,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins((
            preview_mips::CozyTextureMipsPlugin,
            preview_local_frost::LocalFrostPlugin,
            preview_vegetation_snow::VegetationSnowPlugin,
        ))
        .add_audio_source::<pcm::PcmClip>()
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                control,
                warm,
                preview_ground::update_ground,
                update_hud,
                sound,
                melt_fx,
                proof,
            )
                .chain(),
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
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
    patch: Res<Patch>,
    root: Res<PreviewAssetRoot>,
    mut clips: ResMut<Assets<pcm::PcmClip>>,
) {
    preview_ground::spawn_ground(&mut commands, &mut meshes, &mut materials, &assets, &patch);
    preview_layout::spawn_layout(&mut commands, &assets, &mut meshes, &mut materials, &patch);
    commands.insert_resource(melt_frames(&assets, &mut meshes, &mut materials));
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
                .expect("PCM clip"),
        )
    };
    let wind = clip("audio/ice_layers/forest_wind.wav");
    let audio = PreviewAudio {
        snow: clip("audio/ice_layers/step_schnee.wav"),
        ground: clip("audio/world/step_ground.wav"),
        heat: clip("audio/world/burner.wav"),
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
         HelpReadout,Text::new("Klicken zum Spielen  •  WASD  •  Maus  •  LMB / E: Wärme  •  Shift: Sprint  •  Leertaste: Sprung"),
         TextFont::from_font_size(17.).with_font(regular),TextColor(cream)));
    println!("FOREST_PREVIEW_WORLD_READY");
}
fn control(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    proof_mode: Res<Proof>,
    mut state: ResMut<Control>,
    patch: Res<Patch>,
    mut window: Single<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut camera: Single<(&mut Transform, &mut Player)>,
) {
    let (w, cursor) = &mut *window;
    if proof_mode.directory.is_some() {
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
    if state.capture {
        if state.delay <= 0.0 {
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
            * if keys.pressed(KeyCode::ShiftLeft) {
                10.0
            } else {
                5.0
            };
        let x = tr.translation.x + d.x;
        let z = tr.translation.z + d.z;
        if patch.passable(x, tr.translation.z) {
            tr.translation.x = x;
        }
        if patch.passable(tr.translation.x, z) {
            tr.translation.z = z;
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
    tr.translation.y = patch.height(tr.translation.x, tr.translation.z) + EYE + player.altitude;
    tr.rotation = Quat::from_euler(EulerRot::YXZ, player.yaw, player.pitch, 0.0);
}
fn warm(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut state: ResMut<Control>,
    mut patch: ResMut<Patch>,
    player: Single<&Transform, With<Player>>,
    mut marker: Single<(&mut Transform, &mut Visibility), (With<HeatMarker>, Without<Player>)>,
) {
    let p = player.translation;
    let forward = *player.forward();
    let mut point = Vec2::new(p.x, p.z) + Vec2::new(forward.x, forward.z).normalize_or_zero() * 8.;
    for i in 1..=64 {
        let t = i as f32 * 0.4;
        let probe = p + forward * t;
        if probe.y <= patch.height(probe.x, probe.z) + 0.15 {
            point = Vec2::new(probe.x, probe.z);
            break;
        }
    }
    if keys.pressed(KeyCode::KeyE) {
        point = Vec2::new(p.x, p.z);
    }
    point = point.clamp(Vec2::splat(-HALF + 9.), Vec2::splat(HALF - 9.));
    state.target = Some(point);
    state.hot = state.capture
        && state.delay <= 0.0
        && (mouse.pressed(MouseButton::Left) || keys.pressed(KeyCode::KeyE));
    let (mt, vis) = &mut *marker;
    **vis = if state.hot {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    mt.translation = Vec3::new(point.x, patch.height(point.x, point.y) + 0.20, point.y);
    mt.scale = Vec3::splat(1.0 + time.elapsed_secs().sin() * 0.1);
    if state.hot {
        state.warm_elapsed += time.delta_secs();
        if state.warm_elapsed >= 0.15 {
            state.warm_elapsed = 0.;
            patch.heat(point, WARM_RADIUS, 52);
        }
    } else {
        state.warm_elapsed = 0.;
    }
}
fn update_hud(
    state: Res<Control>,
    patch: Res<Patch>,
    mut progress: Single<&mut Text, With<ProgressReadout>>,
    mut help: Single<&mut Text, (With<HelpReadout>, Without<ProgressReadout>)>,
) {
    if patch.is_changed() {
        progress.0 = format!(
            "{:.0} m² aufgetaut   •   {:.1}% der Spielprobe",
            patch.area,
            100. * patch.area / (4. * HALF as f64 * HALF as f64)
        );
    }
    if state.is_changed() {
        help.0 = if state.capture {
            "WASD: Gehen   •   LMB: gezielt wärmen   •   E: Umkreis wärmen   •   Shift: Sprint   •   Esc: Maus freigeben".into()
        } else {
            "Klicken zum Spielen   •   WASD   •   Maus   •   LMB / E: Wärme".into()
        };
    }
}
fn sound(
    time: Res<Time>,
    state: Res<Control>,
    keys: Res<ButtonInput<KeyCode>>,
    audio: Res<PreviewAudio>,
    patch: Res<Patch>,
    player: Single<&Transform, With<Player>>,
    mut commands: Commands,
    mut step: Local<f32>,
    mut heat: Local<f32>,
) {
    let moving = state.capture
        && [KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD]
            .into_iter()
            .any(|k| keys.pressed(k));
    *step -= time.delta_secs();
    *heat -= time.delta_secs();
    if moving && *step <= 0.0 {
        *step = if keys.pressed(KeyCode::ShiftLeft) {
            0.28
        } else {
            0.47
        };
        let p = player.translation;
        let cue = if patch.frost(p.x, p.z) > 0.4 {
            audio.snow.clone()
        } else {
            audio.ground.clone()
        };
        commands.spawn((
            AudioPlayer(cue),
            PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(0.20)),
        ));
    }
    if state.hot && *heat <= 0.0 {
        *heat = 0.85;
        commands.spawn((
            AudioPlayer(audio.heat.clone()),
            PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(0.12)),
        ));
    }
}
fn melt_frames(
    assets: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> MeltFrames {
    fn frames(meshes: &mut Assets<Mesh>, size: f32) -> Vec<Handle<Mesh>> {
        (0..16)
            .map(|i| {
                let mut mesh = Mesh::from(Rectangle::new(size, size));
                if let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) =
                    mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
                {
                    let x = (i % 4) as f32 * 0.25;
                    let y = (i / 4) as f32 * 0.25;
                    for u in uv {
                        u[0] = x + 0.001 + u[0] * 0.248;
                        u[1] = y + 0.001 + u[1] * 0.248;
                    }
                }
                meshes.add(mesh)
            })
            .collect()
    }
    let mut mat = |path: &str| {
        materials.add(StandardMaterial {
            base_color_texture: Some(assets.load(path.to_owned())),
            base_color: Color::srgba(1., 1., 1., 0.74),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            cull_mode: None,
            ..default()
        })
    };
    MeltFrames {
        steam: frames(meshes, 1.6),
        splash: frames(meshes, 1.0),
        steam_mat: mat("forest/claude/effekte/dampf.png"),
        splash_mat: mat("forest/claude/effekte/schmelzspritzer.png"),
    }
}
fn melt_fx(
    time: Res<Time>,
    state: Res<Control>,
    patch: Res<Patch>,
    frames: Res<MeltFrames>,
    player: Single<&Transform, With<Player>>,
    mut particles: Query<(Entity, &mut MeltParticle, &mut Transform, &mut Mesh3d), Without<Player>>,
    mut commands: Commands,
    mut seen: Local<u64>,
    mut gizmos: Gizmos,
) {
    if state.hot {
        if let Some(center) = state.target {
            let points = (0..=56).map(|i| {
                let a = i as f32 / 56.0 * std::f32::consts::TAU;
                let x = center.x + a.cos() * WARM_RADIUS;
                let z = center.y + a.sin() * WARM_RADIUS;
                Vec3::new(x, patch.height(x, z) + 0.06, z)
            });
            gizmos.linestrip(points, Color::srgba(0.90, 0.68, 0.28, 0.65));
        }
    }
    if let Some((lo, hi)) = patch.changed {
        let center = (lo + hi) * 0.5;
        if patch.revision != *seen && particles.iter().len() < 32 {
            info!("FOREST_MELT_FX revision={}", patch.revision);
            for i in 0..3 {
                let a = (patch.revision as f32 * 2.399 + i as f32 * 2.094) % std::f32::consts::TAU;
                let r = if i == 0 { 1.0 } else { WARM_RADIUS * 0.68 };
                let x = center.x + a.cos() * r;
                let z = center.y + a.sin() * r;
                if patch.frost(x, z) < 0.99 {
                    let steam = i != 0;
                    let origin =
                        Vec3::new(x, patch.height(x, z) + if steam { 0.65 } else { 0.25 }, z);
                    let (mesh, material) = if steam {
                        (&frames.steam[0], &frames.steam_mat)
                    } else {
                        (&frames.splash[0], &frames.splash_mat)
                    };
                    commands.spawn((
                        MeltParticle {
                            age: 0.,
                            origin,
                            steam,
                        },
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(material.clone()),
                        Transform::from_translation(origin),
                        bevy::light::NotShadowCaster,
                        bevy::light::NotShadowReceiver,
                    ));
                }
            }
        }
    }
    *seen = patch.revision;
    for (e, mut p, mut tr, mut mesh) in &mut particles {
        p.age += time.delta_secs();
        let fps = if p.steam { 14.0 } else { 24.0 };
        let frame = (p.age * fps) as usize;
        if frame >= 16 {
            commands.entity(e).despawn();
            continue;
        }
        mesh.0 = if p.steam {
            frames.steam[frame].clone()
        } else {
            frames.splash[frame].clone()
        };
        tr.translation = p.origin + Vec3::Y * p.age * if p.steam { 0.58 } else { 0.12 };
        let d = player.translation - tr.translation;
        tr.rotation = Quat::from_rotation_y(d.x.atan2(d.z));
        tr.scale = Vec3::splat(if p.steam { 1.0 + p.age * 0.24 } else { 1.0 });
    }
}
fn proof(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut commands: Commands,
    mut proof: ResMut<Proof>,
    mut patch: ResMut<Patch>,
    mut player: Single<(&mut Transform, &mut Player)>,
    tree_roots: Query<(&Name, &GlobalTransform), Without<Player>>,
    mut exit: MessageWriter<AppExit>,
) {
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
    let start = *proof.start.get_or_insert(time.elapsed_secs_f64());
    let elapsed = time.elapsed_secs_f64() - start;
    // Locate the actual authored rotated snow anchor on the heated side of the
    // forester cottage. This camera shows its normal thickness edge-on.
    let birch_view = |tr: &mut Transform| -> Vec3 {
        let origin = Vec3::new(0., 0., 20.);
        let birch = tree_roots
            .iter()
            .filter(|(n, _)| n.as_str().starts_with("Woodland trees/birch_a"))
            .min_by(|(_, a), (_, b)| {
                a.translation()
                    .xz()
                    .distance_squared(origin.xz())
                    .total_cmp(&b.translation().xz().distance_squared(origin.xz()))
            })
            .expect("approved birch")
            .1
            .translation();
        *tr = Transform::from_translation(birch + Vec3::new(4.5, 5.2, 5.0))
            .looking_at(birch + Vec3::new(0., 3.7, 0.), Vec3::Y);
        birch
    };
    let roof_view = |tr: &mut Transform| {
        let target = Vec2::new(-6., -42.);
        let roof = tree_roots
            .iter()
            .filter(|(n, _)| {
                n.as_str().starts_with("Frost_Dach_00") || n.as_str().starts_with("Frost_Dach_01")
            })
            .min_by(|(_, a), (_, b)| {
                a.translation()
                    .xz()
                    .distance_squared(target)
                    .total_cmp(&b.translation().xz().distance_squared(target))
            })
            .expect("authored roof frost anchor")
            .1;
        let eye = roof.transform_point(Vec3::new(-5.1, 1.35, 3.8));
        let aim = roof.transform_point(Vec3::new(-1.35, 0.14, 0.0));
        *tr = Transform::from_translation(eye).looking_at(aim, Vec3::Y);
        println!(
            "FOREST_THICKNESS_CAMERA anchor={:?} eye={eye:?} aim={aim:?} normal={:?}",
            roof.translation(),
            roof.affine().transform_vector3(Vec3::Y).normalize()
        );
    };
    if proof.phase == 0 && elapsed >= 14. {
        let (tr, _) = &mut *player;
        roof_view(tr);
        proof.phase = 1;
    } else if proof.phase == 1 && elapsed >= 18. {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.join("01-roof-full.png")));
        proof.phase = 2;
    } else if proof.phase == 2 && elapsed >= 20. {
        let near = Vec2::new(-6., -42.);
        let far = Vec2::new(-13., -42.);
        patch.heat(Vec2::new(-2., -42.), WARM_RADIUS, 128);
        assert!(patch.frost(near.x, near.y) > 0.45 && patch.frost(near.x, near.y) < 0.55);
        assert_eq!(patch.frost(far.x, far.y), 1.);
        println!(
            "FOREST_THICKNESS_HALF near={:.3} opposite={:.3}",
            patch.frost(near.x, near.y),
            patch.frost(far.x, far.y)
        );
        proof.phase = 3;
    } else if proof.phase == 3 && elapsed >= 23. {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.join("02-roof-half.png")));
        proof.phase = 4;
    } else if proof.phase == 4 && elapsed >= 25. {
        let near = Vec2::new(-6., -42.);
        let far = Vec2::new(-13., -42.);
        let h = patch.height(near.x, near.y);
        patch.heat(Vec2::new(-2., -42.), WARM_RADIUS, 255);
        assert_eq!(patch.height(near.x, near.y).to_bits(), h.to_bits());
        assert_eq!(patch.frost(near.x, near.y), 0.);
        assert_eq!(patch.frost(far.x, far.y), 1.);
        println!(
            "FOREST_THICKNESS_ZERO near=0 opposite=1 immutable_height=true area={:.3}",
            patch.area
        );
        proof.phase = 5;
    } else if proof.phase == 5 && elapsed >= 28. {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.join("03-roof-zero.png")));
        proof.phase = 6;
    } else if proof.phase == 6 && elapsed >= 29. {
        let (tr, _) = &mut *player;
        **tr = Transform::from_xyz(1., patch.height(1., -31.) + 8.5, -31.).looking_at(
            Vec3::new(-10., patch.height(-10., -42.) + 2.7, -42.),
            Vec3::Y,
        );
        proof.phase = 7;
    } else if proof.phase == 7 && elapsed >= 32. {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.join("04-roof-local-wide.png")));
        proof.phase = 8;
    } else if proof.phase == 8 && elapsed >= 34. {
        let (tr, _) = &mut *player;
        let _ = birch_view(tr);
        proof.phase = 9;
    } else if proof.phase == 9 && elapsed >= 37. {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.join("05-birch-snow.png")));
        proof.phase = 10;
    } else if proof.phase == 10 && elapsed >= 39. {
        let (tr, _) = &mut *player;
        let birch = birch_view(tr);
        patch.heat(birch.xz(), WARM_RADIUS, 255);
        proof.phase = 11;
    } else if proof.phase == 11 && elapsed >= 42. {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.join("06-birch-thawed.png")));
        proof.phase = 12;
    } else if proof.phase == 12 && elapsed >= 43. {
        let (tr, _) = &mut *player;
        for z in [20., 10., 0., -10., -20.] {
            patch.heat(Vec2::new(0., z), 10., 255);
        }
        patch.changed = Some((Vec2::new(-13., -33.), Vec2::new(13., 33.)));
        **tr = Transform::from_xyz(0., patch.height(0., 24.) + 2.6, 24.)
            .looking_at(Vec3::new(0., patch.height(0., -13.) + 0.7, -13.), Vec3::Y);
        proof.phase = 13;
    } else if proof.phase == 13 && elapsed >= 47. {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.join("07-grass-and-path.png")));
        proof.phase = 14;
    } else if proof.phase == 14 && elapsed >= 49. {
        let (tr, _) = &mut *player;
        let shore_target = Vec2::new(-48., -78.);
        let reed = tree_roots
            .iter()
            .filter(|(n, _)| {
                n.as_str().starts_with("Understory ")
                    && (n.as_str().contains("coastal_reed") || n.as_str().contains("marsh_plant"))
            })
            .min_by(|(_, a), (_, b)| {
                a.translation()
                    .xz()
                    .distance_squared(shore_target)
                    .total_cmp(&b.translation().xz().distance_squared(shore_target))
            })
            .expect("native shore plants")
            .1
            .translation();
        let lake = Vec2::new(-70., -90.);
        let toward = (lake - reed.xz()).normalize_or_zero();
        let center = reed.xz() - toward * 4.8;
        **tr = Transform::from_xyz(center.x, patch.height(center.x, center.y) + 2.5, center.y)
            .looking_at(reed + Vec3::new(toward.x * 5., 0.4, toward.y * 5.), Vec3::Y);
        println!("FOREST_SHORE_PROOF reed={reed:?}");
        proof.phase = 15;
    } else if proof.phase == 15 && elapsed >= 52. {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.join("08-wetland-reeds.png")));
        proof.phase = 16;
    } else if proof.phase == 16 && elapsed >= 54. {
        println!(
            "FOREST_PROOF_COMPLETE area={:.3} revision={}",
            patch.area, patch.revision
        );
        exit.write(AppExit::Success);
        proof.phase = 17;
    }
}
#[cfg(test)]
mod play_tests {
    use super::*;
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

mod preview_mips {
    //! Complete filtered mip chains for the delivered Cozy PBR texture set.
    //!
    //! PNGs remain byte-identical in the asset package. The glTF loader assigns
    //! colorspace and addressing from the authored material; this plugin adds only
    //! the missing in-memory mip levels and trilinear/anisotropic filtering.
    use bevy::{
        asset::AssetEvent,
        image::ImageFilterMode,
        prelude::*,
        render::render_resource::{TextureDimension, TextureFormat},
    };
    use std::path::Path;

    pub struct CozyTextureMipsPlugin;
    impl Plugin for CozyTextureMipsPlugin {
        fn build(&self, app: &mut App) {
            app.add_systems(Update, prepare);
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Usage {
        Color,
        Normal,
        Orm,
    }

    fn usage(path: &Path) -> Option<Usage> {
        if path.parent()? != Path::new("forest/claude/texturen") {
            return None;
        }
        let name = path.file_name()?.to_str()?;
        if name.ends_with("_basecolor.png") || name.ends_with("_emissive.png") {
            Some(Usage::Color)
        } else if name.ends_with("_normal.png") {
            Some(Usage::Normal)
        } else if name.ends_with("_orm.png") {
            Some(Usage::Orm)
        } else {
            None
        }
    }

    fn srgb_to_lin(x: f32) -> f32 {
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    }

    fn lin_to_srgb(x: f32) -> f32 {
        if x <= 0.0031308 {
            x * 12.92
        } else {
            1.055 * x.powf(1. / 2.4) - 0.055
        }
    }

    fn pixel(x: f32) -> u8 {
        (x.clamp(0., 1.) * 255.).round() as u8
    }

    fn filter(p: [[u8; 4]; 4], kind: Usage, linear: &[f32; 256]) -> [u8; 4] {
        let alpha: u32 = p.iter().map(|s| s[3] as u32).sum();
        let mut out = [0, 0, 0, ((alpha + 2) / 4) as u8];
        match kind {
            Usage::Color => {
                for c in 0..3 {
                    // Keep unassociated RGB under transparent pixels. In a partially
                    // covered block, only visible samples contribute to the color.
                    let v = if alpha == 0 {
                        p.iter().map(|s| linear[s[c] as usize]).sum::<f32>() * 0.25
                    } else {
                        p.iter()
                            .map(|s| linear[s[c] as usize] * s[3] as f32)
                            .sum::<f32>()
                            / alpha as f32
                    };
                    out[c] = pixel(lin_to_srgb(v));
                }
            }
            Usage::Normal => {
                let sum = p.iter().fold(Vec3::ZERO, |acc, s| {
                    acc + Vec3::new(
                        s[0] as f32 * 2. - 255.,
                        s[1] as f32 * 2. - 255.,
                        s[2] as f32 * 2. - 255.,
                    )
                });
                let n = sum.try_normalize().unwrap_or(Vec3::Z) * 0.5 + Vec3::splat(0.5);
                [out[0], out[1], out[2]] = [pixel(n.x), pixel(n.y), pixel(n.z)];
            }
            Usage::Orm => {
                for c in 0..3 {
                    out[c] = ((p.iter().map(|s| s[c] as u32).sum::<u32>() + 2) / 4) as u8;
                }
            }
        }
        out
    }

    /// The Bevy/DDS image data layout is sequential mip-major for one 2D layer.
    /// Keep mip zero untouched and append every square level down to 1x1.
    fn add_levels(data: &mut Vec<u8>, size: usize, kind: Usage) -> u32 {
        debug_assert!(size.is_power_of_two() && data.len() == size * size * 4);
        let linear = std::array::from_fn(|i| srgb_to_lin(i as f32 / 255.));
        let mut w = size;
        let mut start = 0usize;
        let mut levels = 1u32;
        // Bound fully by the geometric series: < 1/3 of the original pixel data.
        data.reserve(size * size * 4 / 3);
        while w > 1 {
            let next_start = data.len();
            for y in (0..w).step_by(2) {
                for x in (0..w).step_by(2) {
                    let at = start + (y * w + x) * 4;
                    let block = [at, at + 4, at + w * 4, at + w * 4 + 4]
                        .map(|i| data[i..i + 4].try_into().unwrap());
                    data.extend_from_slice(&filter(block, kind, &linear));
                }
            }
            start = next_start;
            w /= 2;
            levels += 1;
        }
        levels
    }

    fn eligible(image: &Image, kind: Usage) -> bool {
        let desc = &image.texture_descriptor;
        let size = desc.size.width;
        let expected = match kind {
            Usage::Color => TextureFormat::Rgba8UnormSrgb,
            Usage::Normal | Usage::Orm => TextureFormat::Rgba8Unorm,
        };
        desc.dimension == TextureDimension::D2
            && desc.mip_level_count == 1
            && desc.size.height == size
            && desc.size.depth_or_array_layers == 1
            && matches!(size, 512 | 1024)
            && desc.format == expected
            && image
                .data
                .as_ref()
                .is_some_and(|d| d.len() == size as usize * size as usize * 4)
    }

    fn prepare(
        mut changed: MessageReader<AssetEvent<Image>>,
        server: Res<AssetServer>,
        mut images: ResMut<Assets<Image>>,
    ) {
        for ev in changed.read() {
            let id = match *ev {
                AssetEvent::Added { id } | AssetEvent::Modified { id } => id,
                _ => continue,
            };
            let Some(path) = server.get_path(id) else {
                continue;
            };
            let Some(kind) = usage(path.path()) else {
                continue;
            };
            // Check the completed chain (and every other guard) immutably first.
            // AssetMut reports mutable access; do not generate another event for
            // our own already processed assets.
            if !images.get(id).is_some_and(|img| eligible(img, kind)) {
                continue;
            }
            let Some(mut img) = images.get_mut(id) else {
                continue;
            };
            let size = img.texture_descriptor.size.width as usize;
            let levels = add_levels(img.data.as_mut().unwrap(), size, kind);
            img.texture_descriptor.mip_level_count = levels;
            // The glTF loader has already created a descriptor using the original
            // wrap/clamp modes. Mutate filters only; never replace the descriptor.
            let sampler = img.sampler.get_or_init_descriptor();
            sampler.set_filter(ImageFilterMode::Linear);
            sampler.lod_max_clamp = (levels - 1) as f32;
            // All three filters are now linear, satisfying the sampler constraint.
            // 4x keeps the cost bounded even for the dense landscape.
            if sampler.compare.is_none() {
                sampler.anisotropy_clamp = 4;
            }
            info!("COZY_TEXTURE_MIPS {path}: {levels} levels ({size}..1), {kind:?}");
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_delivery_pbr_paths_are_selected() {
            for (name, expected) in [
                ("holz_basecolor.png", Usage::Color),
                ("fenster_emissive.png", Usage::Color),
                ("holz_normal.png", Usage::Normal),
                ("birkenlaub_orm.png", Usage::Orm),
            ] {
                assert_eq!(
                    usage(&Path::new("forest/claude/texturen").join(name)),
                    Some(expected)
                );
            }
            assert_eq!(usage(Path::new("materials/trims/station/normal.png")), None);
            assert_eq!(usage(Path::new("forest/claude/texturen/unknown.png")), None);
            assert_eq!(usage(Path::new("claude_fx/holz_basecolor.png")), None);
        }

        #[test]
        fn filters_work_in_correct_spaces() {
            let lut = std::array::from_fn(|i| srgb_to_lin(i as f32 / 255.));
            let block = [
                [0, 0, 0, 255],
                [255, 255, 255, 255],
                [0, 0, 0, 255],
                [255, 255, 255, 255],
            ];
            assert_eq!(filter(block, Usage::Color, &lut), [188, 188, 188, 255]);
            assert_eq!(filter(block, Usage::Orm, &lut), [128, 128, 128, 255]);
            let edge = [
                [255, 40, 0, 255],
                [0, 0, 255, 0],
                [0, 0, 255, 0],
                [0, 0, 255, 0],
            ];
            assert_eq!(filter(edge, Usage::Color, &lut), [255, 40, 0, 64]);
            let normals = [
                [255, 128, 128, 255],
                [0, 128, 128, 255],
                [127, 127, 255, 255],
                [128, 127, 255, 255],
            ];
            let n = filter(normals, Usage::Normal, &lut);
            assert!(n[2] >= 254 && (126..=129).contains(&n[0]));
        }

        #[test]
        fn mip_zero_unchanged_and_full_chain_through_single_pixel() {
            for size in [512usize, 1024] {
                let base = [50u8, 100, 150, 255].repeat(size * size);
                let mut data = base.clone();
                let levels = add_levels(&mut data, size, Usage::Orm);
                assert_eq!(levels, size.ilog2() + 1);
                assert_eq!(data.len(), (size * size * 4 - 1) / 3 * 4);
                assert_eq!(&data[..base.len()], &base);
                assert_eq!(&data[data.len() - 4..], &[50, 100, 150, 255]);
            }
        }
    }
}
