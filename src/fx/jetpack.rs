//! E84: bounded decorative light plumes and low, drifting frost.
//! Authoritative reserve and thrust remain entirely in player::jetpack.
use crate::{
    game::home_base::HomeBase,
    input::{CameraMode, InputMode},
    models::jetpack::{JetpackModelSet, JetpackMount, pod_ray},
    planet::{grid::PlanetGrid, ice::IceWorld},
    player::jetpack::Jetpacks,
    preferences::Preferences,
    session::{GameState, LocalPlayer, Players, SnapshotEpoch, types::PlayerId},
    world_origin::{AbsolutePosition, MainCamera},
};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{InheritedVisibility, ViewVisibility},
    core_pipeline::core_3d::Transparent3d,
    diagnostic::FrameCount,
    light::NotShadowCaster,
    math::DVec3,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        render_phase::ViewSortedRenderPhases,
        render_resource::{CachedPipelineState, PipelineCache},
    },
};

const DUST_COUNT: usize = 7;
// Count only frames seen by a view; inactive/loading frames do not consume
// the warm-up budget. This is a render-only lifetime, not a game setting.
const WARMUP_VISIBLE_FRAMES: u8 = 45;

#[derive(Resource)]
struct JetpackFxArt {
    beam_mesh: Handle<Mesh>,
    frost_mesh: Handle<Mesh>,
    core: Handle<StandardMaterial>,
    plume: Handle<StandardMaterial>,
    warmup: Handle<StandardMaterial>,
    mist: [Handle<StandardMaterial>; 4],
}
#[derive(Component)]
struct LightPlume {
    mount: Entity,
    side: f32,
    layer: usize,
}
#[derive(Component)]
struct Frost {
    player: PlayerId,
    index: usize,
}
#[derive(Component)]
struct HasJetpackFx;
#[derive(Component)]
struct PlumeWarmup(u8);

pub struct JetpackFxPlugin;
impl Plugin for JetpackFxPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(OnEnter(GameState::Playing), (create_frost, create_warmup))
            .add_systems(
                Update,
                (create_plumes, show_plumes, show_frost, retire_warmup)
                    .chain()
                    .after(JetpackModelSet)
                    .run_if(in_state(GameState::Playing)),
            );

        // Explicit A/B diagnostic on the same binary. The cold run bypasses
        // only the invisible warm-up mesh, never the actual player effects.
        if matches!(
            std::env::var("EISPLANET_JETPACK_FX_TRACE").as_deref(),
            Ok("warm" | "cold")
        ) && let Some(render) = app.get_sub_app_mut(RenderApp)
        {
            render
                .init_resource::<DrawTrace>()
                .add_systems(ExtractSchedule, extract_draw_trace)
                .add_systems(
                    Render,
                    trace_draws
                        .after(RenderSystems::Render)
                        .before(RenderSystems::Cleanup),
                );
        }
    }
}

/// One continuous stylized plume silhouette instead of disconnected droplets.
/// Vertex alpha tapers down the visual length; no physical simulation here.
fn plume_mesh() -> Mesh {
    let rings = [
        (0.0, 0.52, 0.82),
        (0.14, 0.78, 1.0),
        (0.33, 1.0, 0.76),
        (0.58, 0.75, 0.44),
        (0.82, 0.36, 0.13),
        (1.0, 0.025, 0.0),
    ];
    let mut pos = Vec::new();
    let mut colors = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    const N: usize = 16;
    for (r, (h, rad, alpha)) in rings.into_iter().enumerate() {
        for i in 0..N {
            let a = i as f32 * std::f32::consts::TAU / N as f32;
            let (s, c) = a.sin_cos();
            pos.push([c * rad, h, s * rad]);
            normals.push([c, 0.0, s]);
            colors.push([1.0, 1.0, 1.0, alpha]);
            if r > 0 {
                let b = ((r - 1) * N + i) as u32;
                let next = ((r - 1) * N + (i + 1) % N) as u32;
                indices.extend([b, b + N as u32, next, b + N as u32, next + N as u32, next]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}
/// Soft frost card: a real radial alpha falloff, not an opaque ball.
fn frost_mesh() -> Mesh {
    let rings = [(0.0, 0.85), (0.30, 0.70), (0.62, 0.28), (1.0, 0.0)];
    let mut pos = Vec::new();
    let mut colors = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    const N: usize = 20;
    for (r, (rad, alpha)) in rings.into_iter().enumerate() {
        for i in 0..N {
            let a = i as f32 * std::f32::consts::TAU / N as f32;
            let (s, c) = a.sin_cos();
            pos.push([c * rad, 0.0, s * rad]);
            normals.push([0.0, 1.0, 0.0]);
            colors.push([1.0, 1.0, 1.0, alpha]);
            if r > 0 {
                let b = ((r - 1) * N + i) as u32;
                let next = ((r - 1) * N + (i + 1) % N) as u32;
                indices.extend([b, b + N as u32, next, b + N as u32, next + N as u32, next]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

fn plume_material(color: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: color,
        cull_mode: None,
        alpha_mode: AlphaMode::Add,
        unlit: true,
        ..default()
    }
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let core = materials.add(plume_material(Color::srgba(0.56, 0.91, 1.0, 0.68)));
    let plume = materials.add(plume_material(Color::srgba(0.10, 0.58, 0.95, 0.32)));
    // Same material specialization (only the color uniform differs). In the
    // additive transparent pass, black with zero alpha adds zero, writes no
    // depth and cannot affect exposure. NotShadowCaster also excludes shadows.
    let warmup = materials.add(plume_material(Color::srgba(0.0, 0.0, 0.0, 0.0)));
    let mist = [0.28, 0.20, 0.11, 0.045].map(|a| {
        materials.add(StandardMaterial {
            base_color: Color::srgba(0.84, 0.93, 0.97, a),
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            unlit: true,
            ..default()
        })
    });
    commands.insert_resource(JetpackFxArt {
        beam_mesh: meshes.add(plume_mesh()),
        frost_mesh: meshes.add(frost_mesh()),
        core,
        plume,
        warmup,
        mist,
    });
}
/// Request the actual additive plume pipeline before the first thrust pulse.
fn create_warmup(
    mut commands: Commands,
    art: Res<JetpackFxArt>,
    cameras: Query<Entity, With<MainCamera>>,
) {
    if matches!(
        std::env::var("EISPLANET_JETPACK_FX_TRACE").as_deref(),
        Ok("cold")
    ) {
        return;
    }
    let Ok(camera) = cameras.single() else {
        return;
    };
    commands.spawn((
        Name::new("Jetpack FX pipeline warmup"),
        PlumeWarmup(WARMUP_VISIBLE_FRAMES),
        // The same mesh and render phase, not a different shader or vertex layout.
        Mesh3d(art.beam_mesh.clone()),
        MeshMaterial3d(art.warmup.clone()),
        Transform::from_xyz(0.0, 0.0, -1.0).with_scale(Vec3::splat(0.015)),
        Visibility::Visible,
        Pickable::IGNORE,
        NotShadowCaster,
        ChildOf(camera),
        DespawnOnExit(GameState::Playing),
    ));
}

fn retire_warmup(
    mut commands: Commands,
    mut warmups: Query<(Entity, &mut PlumeWarmup, &ViewVisibility)>,
) {
    for (entity, mut warmup, visible) in &mut warmups {
        if visible.get() {
            warmup.0 = warmup.0.saturating_sub(1);
            if warmup.0 == 0 {
                commands.entity(entity).despawn();
            }
        }
    }
}

fn create_plumes(
    mut commands: Commands,
    art: Res<JetpackFxArt>,
    mounts: Query<Entity, (With<JetpackMount>, Without<HasJetpackFx>)>,
) {
    for root in &mounts {
        commands.entity(root).insert(HasJetpackFx);
        for side in [-1.0, 1.0] {
            for layer in 0..2 {
                commands.spawn((
                    Name::new("Jetpack light"),
                    LightPlume {
                        mount: root,
                        side,
                        layer,
                    },
                    Mesh3d(art.beam_mesh.clone()),
                    MeshMaterial3d(if layer == 0 {
                        art.core.clone()
                    } else {
                        art.plume.clone()
                    }),
                    Transform::default(),
                    Visibility::Hidden,
                    NotShadowCaster,
                    ChildOf(root),
                    DespawnOnExit(GameState::Playing),
                ));
            }
        }
    }
}
fn show_plumes(
    time: Res<Time>,
    mounts: Query<&JetpackMount>,
    mut beams: Query<(&LightPlume, &mut Transform, &mut Visibility)>,
) {
    for (beam, mut tr, mut visible) in &mut beams {
        let Ok(mount) = mounts.get(beam.mount) else {
            *visible = Visibility::Hidden;
            continue;
        };
        let power = mount.power;
        if power <= 0.0 {
            *visible = Visibility::Hidden;
            continue;
        }
        let (start, axis) = pod_ray(beam.side, mount.angle);
        let pulse = 0.93 + 0.07 * (time.elapsed_secs() * 32.0 + beam.side).sin();
        let size = (0.50 + 0.50 * power) * pulse;
        let (length, width) = if beam.layer == 0 {
            (0.43, 0.052)
        } else {
            (0.84, 0.104)
        };
        let flash = 1.0 + mount.flash * 0.22;
        tr.translation = start;
        tr.rotation = Quat::from_rotation_arc(Vec3::Y, axis);
        tr.scale = Vec3::new(
            width * size * flash,
            length * size * flash,
            width * size * flash,
        );
        *visible = Visibility::Inherited;
    }
}

fn create_frost(mut commands: Commands, art: Res<JetpackFxArt>) {
    for player in [PlayerId::HOST, PlayerId::GUEST] {
        for index in 0..DUST_COUNT {
            commands.spawn((
                Name::new("Jetpack frost"),
                Frost { player, index },
                Mesh3d(art.frost_mesh.clone()),
                MeshMaterial3d(art.mist[0].clone()),
                AbsolutePosition(DVec3::ZERO),
                Transform::default(),
                Visibility::Hidden,
                NotShadowCaster,
                DespawnOnExit(GameState::Playing),
            ));
        }
    }
}
fn frost_strength(power: f32, height: f64, ice: bool, deck: bool) -> f32 {
    if !ice || deck || !height.is_finite() {
        return 0.0;
    }
    power.clamp(0.0, 1.0) * (1.0 - height.max(0.0) as f32 / 2.4).clamp(0.0, 1.0)
}
fn show_frost(
    time: Res<Time>,
    epoch: Res<SnapshotEpoch>,
    mut last_epoch: Local<Option<u64>>,
    packs: Res<Jetpacks>,
    players: Res<Players>,
    local: Res<LocalPlayer>,
    mode: Res<InputMode>,
    camera: Res<CameraMode>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    base: Option<Res<HomeBase>>,
    prefs: Option<Res<Preferences>>,
    art: Res<JetpackFxArt>,
    mut dust: Query<(
        &Frost,
        &mut Transform,
        &mut AbsolutePosition,
        &mut Visibility,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let changed = *last_epoch != Some(epoch.0);
    *last_epoch = Some(epoch.0);
    let reduced = prefs.as_ref().is_some_and(|p| p.reduced_motion);
    for (frost, mut tr, mut pos, mut visible, mut mat) in &mut dust {
        let p = players
            .get(frost.player)
            .filter(|p| p.connected && p.vehicle.is_none() && !p.motion.grounded);
        let Some(p) = p.filter(|_| {
            !changed
                && (!reduced || frost.index < 3)
                && (frost.player != local.0
                    || (*mode == InputMode::Play && *camera == CameraMode::Walk))
        }) else {
            *visible = Visibility::Hidden;
            continue;
        };
        let power = packs.state(frost.player).map_or(0.0, |p| p.thrust);
        let up = p.pose.pos.normalize_or(DVec3::Y);
        let height = (p.pose.pos.length() - grid.radius()).max(0.0);
        let floor = base
            .as_ref()
            .map_or(0.0, |b| b.support_floor(up, up, height));
        let strength = frost_strength(
            power,
            (height - floor).max(0.0),
            ice.is_ice(&grid, up),
            floor > 0.04,
        );
        if strength < 0.015 {
            *visible = Visibility::Hidden;
            continue;
        }
        let tangent = up.any_orthonormal_vector();
        let side = up.cross(tangent).normalize();
        let phase = (time.elapsed_secs() * 1.7 + frost.index as f32 / DUST_COUNT as f32).fract();
        let angle = frost.index as f64 * 2.39996323;
        let dir = tangent * angle.cos() + side * angle.sin();
        let spread = f64::from((0.16 + phase * 0.8) * strength.sqrt());
        pos.0 = (up * grid.radius() + dir * spread).normalize()
            * (grid.radius() + 0.025 + 0.025 * f64::from(phase));
        tr.rotation = Quat::from_rotation_arc(Vec3::Y, up.as_vec3());
        let size = (0.18 + phase * 0.38) * strength.sqrt();
        tr.scale = Vec3::new(size, 1.0, size);
        mat.0 = art.mist[((phase * 4.0) as usize).min(3)].clone();
        *visible = Visibility::Inherited;
    }
}
// Opt-in diagnostics of the *actual* main camera transparent render phase.
// Commanded Visibility alone cannot tell if a pipeline was ready to draw.
#[derive(Resource, Default)]
struct DrawTrace {
    frame: u32,
    camera: Option<Entity>,
    items: Vec<DrawSample>,
}
struct DrawSample {
    entity: Entity,
    player: Option<PlayerId>,
    power: f32,
    shown: bool,
    inherited: bool,
    in_view: bool,
}

fn extract_draw_trace(
    mut commands: Commands,
    frame: Extract<Res<FrameCount>>,
    cameras: Extract<Query<Entity, With<MainCamera>>>,
    warmups: Extract<
        Query<(Entity, &Visibility, &InheritedVisibility, &ViewVisibility), With<PlumeWarmup>>,
    >,
    beams: Extract<
        Query<(
            Entity,
            &LightPlume,
            &Visibility,
            &InheritedVisibility,
            &ViewVisibility,
        )>,
    >,
    mounts: Extract<Query<&JetpackMount>>,
) {
    let mut items = Vec::new();
    for (entity, visible, inherited, in_view) in &warmups {
        items.push(DrawSample {
            entity,
            player: None,
            power: 0.0,
            shown: *visible != Visibility::Hidden,
            inherited: inherited.get(),
            in_view: in_view.get(),
        });
    }
    for (entity, beam, visible, inherited, in_view) in &beams {
        if let Ok(mount) = mounts.get(beam.mount) {
            items.push(DrawSample {
                entity,
                player: Some(mount.player),
                power: mount.power,
                shown: *visible != Visibility::Hidden,
                inherited: inherited.get(),
                in_view: in_view.get(),
            });
        }
    }
    commands.insert_resource(DrawTrace {
        frame: frame.0,
        camera: cameras.iter().next(),
        items,
    });
}

fn trace_draws(
    trace: Res<DrawTrace>,
    phases: Res<ViewSortedRenderPhases<Transparent3d>>,
    cache: Res<PipelineCache>,
) {
    let Some(camera) = trace.camera else { return };
    let phase = phases
        .iter()
        .find(|(view, _)| view.main_entity.id() == camera && view.subview_index == 0)
        .map(|(_, phase)| phase);
    for sample in &trace.items {
        let item = phase.and_then(|phase| {
            phase
                .items
                .values()
                .find(|item| item.entity.1.id() == sample.entity)
        });
        let state = match item.map(|item| cache.get_render_pipeline_state(item.pipeline)) {
            None => "not_queued",
            Some(CachedPipelineState::Queued) => "queued",
            Some(CachedPipelineState::Creating(_)) => "creating",
            Some(CachedPipelineState::Ok(_)) => "ready",
            Some(CachedPipelineState::Err(_)) => "error",
        };
        info!(
            "E84_DRAW frame={} player={:?} power={:.3} shown={} inherited={} in_view={} pipeline={:?} state={}",
            trace.frame,
            sample.player,
            sample.power,
            sample.shown,
            sample.inherited,
            sample.in_view,
            item.map(|item| item.pipeline),
            state,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn warmup_is_same_additive_specialization_with_zero_output() {
        let normal = plume_material(Color::srgb(0.1, 0.58, 0.95));
        let warmup = plume_material(Color::srgba(0.0, 0.0, 0.0, 0.0));
        assert_eq!(normal.alpha_mode, AlphaMode::Add);
        assert_eq!(normal.alpha_mode, warmup.alpha_mode);
        assert_eq!(normal.cull_mode, warmup.cull_mode);
        assert_eq!(normal.unlit, warmup.unlit);
        assert_eq!(
            warmup.base_color.to_linear(),
            LinearRgba::new(0.0, 0.0, 0.0, 0.0)
        );
    }

    #[test]
    fn warmup_is_removed_after_visible_frames_only() {
        let mut app = App::new();
        app.add_systems(Update, retire_warmup);
        let entity = app
            .world_mut()
            .spawn((PlumeWarmup(2), ViewVisibility::HIDDEN))
            .id();
        app.update();
        assert_eq!(app.world().get::<PlumeWarmup>(entity).unwrap().0, 2);
        app.world_mut()
            .entity_mut(entity)
            .insert(ViewVisibility::VISIBLE);
        app.update();
        assert_eq!(app.world().get::<PlumeWarmup>(entity).unwrap().0, 1);
        app.update();
        assert!(app.world().get::<PlumeWarmup>(entity).is_none());
    }

    #[test]
    fn frost_needs_real_thrust_near_ice_not_clean_deck() {
        assert_eq!(frost_strength(0.0, 0.0, true, false), 0.0);
        assert_eq!(frost_strength(1.0, 0.0, false, false), 0.0);
        assert_eq!(frost_strength(1.0, 0.0, true, true), 0.0);
        assert_eq!(frost_strength(1.0, 2.5, true, false), 0.0);
        assert!(frost_strength(1.0, 0.2, true, false) > frost_strength(1.0, 1.2, true, false));
    }
}
