//! One prelit mesh, isolated from the world, sunlight and split-screen cameras.
use super::{FieldState, LoadingArt, LoadingScreen, Meter, Phase, Sheet, pos};
use bevy::{
    asset::RenderAssetUsages,
    camera::{RenderTarget, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    gltf::GltfAssetLabel,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

// One immutable, linearly sampled atlas for all real progress states. At most
// one UI source rectangle changes per frame; the texture is never rewritten.
const RING_SIZE: usize = 320;
const STEPS_PER_GATE: usize = 6;
const RING_STEPS: usize = 6 * STEPS_PER_GATE;
const ATLAS_COLUMNS: usize = 7;
const ATLAS_WIDTH: usize = ATLAS_COLUMNS * RING_SIZE;
const ATLAS_HEIGHT: usize = (RING_STEPS + 1).div_ceil(ATLAS_COLUMNS) * RING_SIZE;
const RING_RADIUS: f32 = 148.;
const RING_HALF_WIDTH: f32 = 7.5;
const RING_SLEW: f32 = 42.; // presentation frames/second, never load authority
const ICE: [f32; 3] = [125., 204., 235.];
const RED: [f32; 3] = [190., 77., 82.];
const ORANGE: [f32; 3] = [237., 161., 69.];
const TRACK: [f32; 3] = [63., 85., 91.];

#[derive(Component, Default)]
pub(super) struct ProgressRing {
    epoch: Option<u64>,
    position: f32,
}

impl ProgressRing {
    fn advance(&mut self, epoch: Option<u64>, gates: usize, quiet: bool, dt: f32) -> usize {
        let target = gates.min(6) * STEPS_PER_GATE;
        if self.epoch != epoch {
            self.epoch = epoch;
            self.position = 0.;
        }
        if epoch.is_none() {
            self.position = 0.;
        } else if quiet || target == RING_STEPS || self.position > target as f32 {
            // A rollback is immediate. The full confirmed gate set is also
            // immediate, so the closed ring is visible before reveal/fade.
            self.position = target as f32;
        } else if dt.is_finite() {
            self.position = (self.position + dt.clamp(0., 0.05) * RING_SLEW).min(target as f32);
        }
        (self.position.floor() as usize).min(target)
    }
}

fn ring_frame(step: usize) -> Rect {
    let step = step.min(RING_STEPS);
    let x = (step % ATLAS_COLUMNS * RING_SIZE) as f32;
    let y = (step / ATLAS_COLUMNS * RING_SIZE) as f32;
    Rect::new(x, y, x + RING_SIZE as f32, y + RING_SIZE as f32)
}

fn mix_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0., 1.))
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn stroke_rgb(turn: f32) -> [f32; 3] {
    if turn <= 0.58 {
        mix_rgb(ICE, RED, smooth(turn / 0.58))
    } else {
        mix_rgb(RED, ORANGE, smooth((turn - 0.58) / 0.42))
    }
}

#[derive(Clone, Copy)]
struct RingSample {
    angle: f32,
    radius: f32,
    radial_alpha: f32,
    shade: f32,
}

impl RingSample {
    fn at(x: usize, y: usize) -> Option<Self> {
        let dx = x as f32 + 0.5 - RING_SIZE as f32 * 0.5;
        let dy = y as f32 + 0.5 - RING_SIZE as f32 * 0.5;
        let radius = dx.hypot(dy);
        let distance = (radius - RING_RADIUS).abs();
        // Leave transparent color bleed around the antialias fringe for
        // straight-alpha linear sampling at fractional UI scales.
        if distance > RING_HALF_WIDTH + 1.5 {
            return None;
        }
        let rim = smooth((distance / RING_HALF_WIDTH - 0.58) / 0.42);
        Some(Self {
            angle: dx.atan2(-dy).rem_euclid(std::f32::consts::TAU),
            radius,
            radial_alpha: (RING_HALF_WIDTH - distance + 0.5).clamp(0., 1.),
            shade: 1. - 0.22 * rim,
        })
    }

    fn rgba(self, step: usize) -> [u8; 4] {
        let tau = std::f32::consts::TAU;
        let sweep = step.min(RING_STEPS) as f32 * tau / RING_STEPS as f32;
        let (coverage, angle) = if step == 0 {
            (0., 0.)
        } else if step >= RING_STEPS {
            (1., self.angle)
        } else if self.angle <= sweep {
            let distance = self.angle.min(sweep - self.angle) * self.radius;
            ((0.5 + distance).clamp(0., 1.), self.angle)
        } else {
            // Only pixel-footprint AA may touch the start/end boundary. There
            // is no rounded cap extending past a confirmed angular fraction.
            let end = self.angle - sweep;
            let start = tau - self.angle;
            (
                (0.5 - end.min(start) * self.radius).clamp(0., 1.),
                if start < end { 0. } else { sweep },
            )
        };
        let rgb = mix_rgb(TRACK, stroke_rgb(angle / tau), coverage);
        [
            (rgb[0] * self.shade).round() as u8,
            (rgb[1] * self.shade).round() as u8,
            (rgb[2] * self.shade).round() as u8,
            (255. * self.radial_alpha).round() as u8,
        ]
    }
}

fn ring_atlas_pixels() -> Vec<u8> {
    let mut pixels = vec![0; ATLAS_WIDTH * ATLAS_HEIGHT * 4];
    for y in 0..RING_SIZE {
        for x in 0..RING_SIZE {
            let Some(sample) = RingSample::at(x, y) else {
                continue;
            };
            for step in 0..=RING_STEPS {
                let xx = step % ATLAS_COLUMNS * RING_SIZE + x;
                let yy = step / ATLAS_COLUMNS * RING_SIZE + y;
                let offset = (yy * ATLAS_WIDTH + xx) * 4;
                pixels[offset..offset + 4].copy_from_slice(&sample.rgba(step));
            }
        }
    }
    pixels
}

fn ring_atlas() -> Image {
    let mut atlas = Image::new(
        Extent3d {
            width: ATLAS_WIDTH as u32,
            height: ATLAS_HEIGHT as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        ring_atlas_pixels(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    atlas.sampler = ImageSampler::linear();
    atlas
}

#[derive(Component)]
pub(super) struct Turntable;
#[derive(Component)]
pub(super) struct Portrait;
#[derive(Component)]
pub(super) struct View;

pub(super) fn spawn(
    mut commands: Commands,
    sheet: Query<Entity, With<Sheet>>,
    server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Ok(parent) = sheet.single() else { return };
    let layer = RenderLayers::layer(61);
    let target = images.add(Image::new_target_texture(
        448,
        448,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    let mesh = server.load(
        GltfAssetLabel::Primitive {
            mesh: 0,
            primitive: 0,
        }
        .from_asset("ui/winterwald.glb"),
    );
    commands.spawn((
        Name::new("Winterwald"),
        Turntable,
        Mesh3d(mesh),
        layer.clone(),
        MeshMaterial3d(materials.add(StandardMaterial {
            unlit: true,
            ..default()
        })),
    ));
    commands.spawn((
        Name::new("Fieldbook miniature"),
        View,
        Camera3d::default(),
        Camera {
            order: -51,
            is_active: false,
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
        RenderTarget::Image(target.clone().into()),
        Tonemapping::None,
        layer,
        Projection::Perspective(PerspectiveProjection {
            fov: 0.56,
            ..default()
        }),
        Transform::from_xyz(0., 1.45, 6.05).looking_at(Vec3::ZERO, Vec3::Y),
        Msaa::Off,
    ));
    commands.spawn((
        ChildOf(parent),
        Portrait,
        LoadingArt,
        Pickable::IGNORE,
        ImageNode::new(target),
        pos(208., 125., 184., 184.),
    ));
    commands.spawn((
        Name::new("E341 confirmed circular loading progress"),
        ChildOf(parent),
        Portrait,
        ProgressRing::default(),
        LoadingArt,
        Pickable::IGNORE,
        ImageNode {
            rect: Some(ring_frame(0)),
            ..ImageNode::new(images.add(ring_atlas()))
        },
        pos(208., 125., 184., 184.),
    ));
}

pub(super) fn rotate(
    model: Res<LoadingScreen>,
    settings: Option<Res<FieldState>>,
    time: Res<Time<Real>>,
    mut world: Query<&mut Transform, With<Turntable>>,
    mut epoch: Local<Option<u64>>,
) {
    if !model.blocks_input() {
        return;
    }
    let Ok(mut pose) = world.single_mut() else {
        return;
    };
    if *epoch != model.epoch() || settings.is_some_and(|s| s.quiet) {
        *epoch = model.epoch();
        pose.rotation = Quat::IDENTITY;
    } else {
        // Presentation animation only. Never catch up a blocked world-build frame.
        pose.rotate_y(time.delta_secs().min(0.05) * std::f32::consts::TAU / 16.);
    }
}

// The session samples readiness after transform and visibility propagation.
// Switch the artwork during UI layout without imposing a second propagation.
pub(super) fn update(
    model: Res<LoadingScreen>,
    settings: Option<Res<FieldState>>,
    time: Res<Time<Real>>,
    meshes: Res<Assets<Mesh>>,
    images: Res<Assets<Image>>,
    world: Query<&Mesh3d, With<Turntable>>,
    mut camera: Query<&mut Camera, With<View>>,
    mut artwork: Query<(&mut Node, Has<Portrait>, Has<ProgressRing>), With<LoadingArt>>,
    mut ring: Query<(&mut ProgressRing, &mut ImageNode)>,
    meter: Query<&ChildOf, With<Meter>>,
    mut tracks: Query<&mut Node, (Without<LoadingArt>, Without<Meter>)>,
) {
    let on = model.blocks_input();
    let mut active = false;
    if let Ok(mut view) = camera.single_mut() {
        active = on && world.single().is_ok_and(|mesh| meshes.contains(mesh.id()));
        if view.is_active != active {
            view.is_active = active;
        }
    }
    if !on {
        return;
    }
    let mut ring_active = false;
    if let Ok((mut state, mut image)) = ring.single_mut() {
        ring_active = active && images.contains(image.image.id());
        let count = model.gates.ordered().iter().filter(|&&b| b).count();
        let instant = settings.is_some_and(|s| s.quiet) || model.phase != Phase::Building;
        let step = state.advance(model.epoch(), count, instant, time.delta_secs());
        let rect = Some(ring_frame(step));
        if image.rect != rect {
            image.rect = rect;
        }
        // The parent paint owns opacity and applies it to every LoadingArt.
    }
    for (mut node, planet, progress) in &mut artwork {
        let show = if progress {
            ring_active
        } else {
            planet == active
        };
        let display = if show { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
    // The parent's accurate straight meter remains a fallback if the globe OR
    // ring is absent. Its track is identified only through the existing Meter
    // child relationship; no unrelated UI node or layout gets touched.
    if let Ok(meter) = meter.single() {
        if let Ok(mut track) = tracks.get_mut(meter.parent()) {
            let display = if ring_active {
                Display::None
            } else {
                Display::Flex
            };
            if track.display != display {
                track.display = display;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_only_moves_toward_confirmed_gates_and_resets() {
        let mut state = ProgressRing::default();
        assert_eq!(state.advance(Some(1), 0, false, 1_000.), 0);
        assert_eq!(state.advance(Some(1), 2, false, f32::NAN), 0);
        for _ in 0..20 {
            assert!(state.advance(Some(1), 2, false, 0.05) <= 12);
        }
        assert_eq!(state.advance(Some(1), 2, false, 0.05), 12);
        assert_eq!(state.advance(Some(1), 1, false, 0.), 6);
        assert_eq!(state.advance(Some(1), 6, false, 0.), 36);
        assert_eq!(state.advance(Some(2), 0, false, 1_000.), 0);
        assert_eq!(state.advance(Some(2), 4, true, 0.), 24);
        assert_eq!(state.advance(None, 6, true, 0.), 0);
    }

    fn sample(turn: f32) -> RingSample {
        RingSample {
            angle: turn * std::f32::consts::TAU,
            radius: RING_RADIUS,
            radial_alpha: 1.,
            shade: 1.,
        }
    }

    #[test]
    fn exact_clockwise_arc_with_blue_red_orange_and_no_early_fill() {
        let track = sample(0.25).rgba(0);
        assert_eq!(sample(0.05).rgba(0), track);
        assert_eq!(sample(0.25).rgba(STEPS_PER_GATE), track);
        let blue = sample(0.04).rgba(STEPS_PER_GATE);
        assert!(blue[2] > blue[0] && blue[2] > blue[1]);
        let red = sample(0.58).rgba(24);
        assert!(red[0] > red[1] * 2 && red[0] > red[2] * 2);
        let orange = sample(0.97).rgba(36);
        assert!(orange[0] > orange[1] && orange[1] > orange[2] * 2);
        assert_eq!(sample(0.99).rgba(35), track);
        assert_ne!(sample(0.99).rgba(36), track);
        // UI coordinates: north→east→south→west (not counterclockwise).
        let c = RING_SIZE / 2;
        let r = RING_RADIUS as usize;
        let north = RingSample::at(c, c - r).unwrap().angle;
        let east = RingSample::at(c + r - 1, c).unwrap().angle;
        let south = RingSample::at(c - 1, c + r - 1).unwrap().angle;
        let west = RingSample::at(c - r, c - 1).unwrap().angle;
        assert!(north < east && east < south && south < west);
    }

    #[test]
    fn ui_switches_between_actual_globe_and_logo_meter_fallback() {
        // No RenderApp, GPU, GLB load, or world session: exercise the exact
        // production ECS update and its fallback relationship in isolation.
        let mut app = App::new();
        let mut screen = LoadingScreen::default();
        screen.render_available = true;
        let epoch = screen.begin(super::super::Route::New).unwrap();
        screen.observe(
            epoch,
            super::super::Gates {
                session: true,
                ..default()
            },
        );
        app.insert_resource(screen)
            .insert_resource(Time::<Real>::default())
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<Image>>()
            .add_systems(Update, update);
        let world = app.world_mut();
        let logo = world.spawn((LoadingArt, Node::default())).id();
        let portrait = world.spawn((LoadingArt, Portrait, Node::default())).id();
        let ring_image = world.resource_mut::<Assets<Image>>().add(Image::default());
        let ring = world
            .spawn((
                LoadingArt,
                Portrait,
                ProgressRing::default(),
                Node::default(),
                ImageNode::new(ring_image.clone()),
            ))
            .id();
        let track = world.spawn(Node::default()).id();
        world.spawn((Meter, ChildOf(track), Node::default()));
        let view = world
            .spawn((
                View,
                Camera {
                    is_active: false,
                    ..default()
                },
            ))
            .id();
        let globe = world.spawn((Turntable, Mesh3d::default())).id();
        app.update();
        let display = |app: &App, id| app.world().get::<Node>(id).unwrap().display;
        assert_eq!(display(&app, logo), Display::Flex);
        assert_eq!(display(&app, track), Display::Flex);
        assert_eq!(display(&app, portrait), Display::None);
        assert_eq!(display(&app, ring), Display::None);
        let mesh = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(Cuboid::default());
        app.world_mut().entity_mut(globe).insert(Mesh3d(mesh));
        app.update();
        assert!(app.world().get::<Camera>(view).unwrap().is_active);
        assert_eq!(display(&app, logo), Display::None);
        assert_eq!(display(&app, track), Display::None);
        assert_eq!(display(&app, portrait), Display::Flex);
        assert_eq!(display(&app, ring), Display::Flex);
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .remove(ring_image.id());
        app.update();
        assert_eq!(display(&app, ring), Display::None);
        assert_eq!(display(&app, track), Display::Flex);
        assert_eq!(display(&app, portrait), Display::Flex);
    }

    #[test]
    fn atlas_frames_are_disjoint_and_have_clear_centers_and_edges() {
        let pixels = ring_atlas_pixels();
        assert_eq!(pixels.len(), ATLAS_WIDTH * ATLAS_HEIGHT * 4);
        for step in 0..=RING_STEPS {
            let frame = ring_frame(step);
            let x = frame.min.x as usize;
            let y = frame.min.y as usize;
            let alpha = |xx, yy| pixels[((y + yy) * ATLAS_WIDTH + x + xx) * 4 + 3];
            assert_eq!(alpha(0, 0), 0);
            assert_eq!(alpha(RING_SIZE / 2, RING_SIZE / 2), 0);
            assert_eq!(
                alpha(RING_SIZE / 2, RING_SIZE / 2 - RING_RADIUS as usize),
                255
            );
            assert!(frame.max.x <= ATLAS_WIDTH as f32 && frame.max.y <= ATLAS_HEIGHT as f32);
        }
        assert!(
            RingSample::at(RING_SIZE / 2, RING_SIZE / 2 - RING_RADIUS as usize - 7)
                .unwrap()
                .radial_alpha
                > 0.
        );
    }
}
