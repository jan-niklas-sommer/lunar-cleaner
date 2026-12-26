//! E53: lokale, gepoolte Funken aus den bestätigten Schlägen.
//! Keine Lichtquelle oder Kamerabewegung; der Treffer bleibt klar lesbar.

use crate::{
    balancing::Balancing,
    heat_tools::StrikeEvents,
    models::{
        early::{ToolModelSet, ToolMount, model_spec},
        registry::ModelReady,
    },
    preferences::Preferences,
    session::{GameState, Players, RoundSetup, SnapshotEpoch, types::PlayerId},
    world_origin::{AbsolutePosition, WorldOrigin, render_translation},
};
use bevy::{light::NotShadowCaster, math::DVec3, prelude::*, transform::TransformSystems};
use std::collections::BTreeMap;

const SPARKS: usize = 8;
const LIFE: f32 = 0.24;

#[derive(Resource, Default)]
struct Seen {
    snapshot: Option<u64>,
    strikes: BTreeMap<PlayerId, u64>,
}

#[derive(Component)]
struct Spark {
    player: PlayerId,
    index: usize,
    age: f32,
    start: DVec3,
    direction: DVec3,
}

pub struct ToolFxPlugin;
impl Plugin for ToolFxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Seen>()
            .add_systems(RoundSetup, reset)
            .add_systems(OnEnter(GameState::Playing), (create, create_pulses))
            .add_systems(
                PostUpdate,
                (show, show_pulses)
                    .after(ToolModelSet)
                    .before(TransformSystems::Propagate)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

fn reset(mut seen: ResMut<Seen>) {
    *seen = Seen::default();
}

fn create(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = meshes.add(Sphere::new(1.0).mesh().uv(8, 6));
    let warm = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.68, 0.24),
        emissive: LinearRgba::new(1.6, 0.45, 0.06, 1.0),
        unlit: true,
        ..default()
    });
    let edge = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.36, 0.08),
        unlit: true,
        ..default()
    });
    for player in [PlayerId::HOST, PlayerId::GUEST] {
        for index in 0..SPARKS {
            commands.spawn((
                Name::new("Bestätigter Funke"),
                Spark {
                    player,
                    index,
                    age: LIFE,
                    start: DVec3::ZERO,
                    direction: DVec3::Y,
                },
                Mesh3d(mesh.clone()),
                MeshMaterial3d(if index % 2 == 0 {
                    warm.clone()
                } else {
                    edge.clone()
                }),
                AbsolutePosition(DVec3::ZERO),
                Transform::default(),
                Visibility::Hidden,
                NotShadowCaster,
                DespawnOnExit(GameState::Playing),
            ));
        }
    }
}

fn show(
    time: Res<Time>,
    epoch: Res<SnapshotEpoch>,
    values: Res<Balancing>,
    preferences: Option<Res<Preferences>>,
    events: Res<StrikeEvents>,
    players: Res<Players>,
    origin: Res<WorldOrigin>,
    mounts: Query<(&ToolMount, &AbsolutePosition, &Transform), (With<ModelReady>, Without<Spark>)>,
    mut seen: ResMut<Seen>,
    mut sparks: Query<(
        &mut Spark,
        &mut AbsolutePosition,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    let dt = time.delta_secs().min(0.1);
    let reduced = preferences.as_ref().is_some_and(|p| p.reduced_motion);
    if seen.snapshot != Some(epoch.0) {
        seen.snapshot = Some(epoch.0);
        seen.strikes = events.latest.iter().map(|(p, e)| (*p, e.serial)).collect();
        for (mut spark, _, _, mut visible) in &mut sparks {
            spark.age = LIFE;
            *visible = Visibility::Hidden;
        }
        return;
    }
    for (&id, event) in &events.latest {
        if seen.strikes.insert(id, event.serial) == Some(event.serial) {
            continue;
        }
        let Some(p) = players
            .get(id)
            .filter(|p| p.connected && p.tool == "feuerstock" && p.vehicle.is_none())
        else {
            continue;
        };
        let up = p.pose.pos.normalize_or(DVec3::Y);
        let point = mounts
            .iter()
            .find(|(mount, _, _)| mount.player == id && mount.key == "feuerstock")
            .and_then(|(_, position, transform)| {
                model_spec("feuerstock").and_then(|spec| {
                    spec.outlets[0]
                        .map(|anchor| position.0 + (transform.rotation * anchor).as_dvec3())
                })
            })
            .unwrap_or(
                p.pose.pos + up * (values.bewegung.augenhoehe_m * 0.78) + p.pose.look * 0.24,
            );
        let toward = (event.target * values.welt.radius_m as f64 - point).normalize_or(-up);
        let side = toward.cross(up).normalize_or(up.any_orthonormal_vector());
        for (mut spark, _, _, _) in &mut sparks {
            if spark.player != id {
                continue;
            }
            if reduced && spark.index >= 2 {
                spark.age = LIFE;
                continue;
            }
            let n = spark.index as f64;
            let angle = n * 2.399963;
            spark.start = point;
            spark.direction =
                (toward * 0.72 + side * (angle.sin() * 0.72) + up * (angle.cos() * 0.62))
                    .normalize_or(toward);
            spark.age = 0.0;
        }
    }

    for (mut spark, mut position, mut transform, mut visible) in &mut sparks {
        if spark.age >= LIFE {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        }
        if players
            .get(spark.player)
            .is_none_or(|p| !p.connected || p.vehicle.is_some() || p.tool != "feuerstock")
        {
            spark.age = LIFE;
            visible.set_if_neq(Visibility::Hidden);
            continue;
        }
        let t = spark.age / LIFE;
        let speed = if reduced { 0.35 } else { 1.15 };
        position.0 = spark.start + spark.direction * (speed * spark.age) as f64;
        transform.translation = render_translation(position.0, origin.0);
        transform.rotation = Quat::from_rotation_arc(Vec3::Y, spark.direction.as_vec3());
        let size = 0.005 * (1.0 - t).max(0.05);
        transform.scale = Vec3::new(size, size * 3.1, size);
        visible.set_if_neq(Visibility::Visible);
        spark.age += dt;
    }
}

#[derive(Component)]
struct OutletPulse(PlayerId);

#[derive(Resource)]
struct OutletLooks {
    warm: Handle<StandardMaterial>,
    cool: Handle<StandardMaterial>,
}
fn create_pulses(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let ball = meshes.add(Sphere::new(1.0).mesh().uv(12, 8));
    let warm = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.42, 0.13, 0.65),
        emissive: LinearRgba::new(1.5, 0.40, 0.08, 1.0),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        ..default()
    });
    let cool = materials.add(StandardMaterial {
        base_color: Color::srgba(0.61, 0.48, 1.0, 0.65),
        emissive: LinearRgba::new(0.62, 0.2, 1.7, 1.0),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        ..default()
    });
    for p in [PlayerId::HOST, PlayerId::GUEST] {
        commands.spawn((
            Name::new("Bestätigte Lichtpulse"),
            OutletPulse(p),
            Mesh3d(ball.clone()),
            MeshMaterial3d(warm.clone()),
            AbsolutePosition(DVec3::ZERO),
            Transform::default(),
            Visibility::Hidden,
            NotShadowCaster,
            DespawnOnExit(GameState::Playing),
        ));
    }
    commands.insert_resource(OutletLooks { warm, cool });
}

/// Short nonfunctional light cue at the decorative outlet. The actual
/// projectile position, contact radius and travel stay in the shared game
/// state and are never displaced or re-created by this visual pulse.
fn show_pulses(
    motion: Res<crate::models::animation::ToolMotion>,
    players: Res<Players>,
    local: Res<crate::session::LocalPlayer>,
    mode: Res<crate::input::InputMode>,
    prefs: Option<Res<Preferences>>,
    art: Res<OutletLooks>,
    origin: Res<WorldOrigin>,
    mounts: Query<
        (&ToolMount, &AbsolutePosition, &Transform),
        (With<ModelReady>, Without<OutletPulse>),
    >,
    mut pulses: Query<
        (
            &OutletPulse,
            &mut AbsolutePosition,
            &mut Transform,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        Without<ToolMount>,
    >,
) {
    let reduced = prefs.as_ref().is_some_and(|p| p.reduced_motion);
    for (pulse, mut pos, mut tr, mut visible, mut mat) in &mut pulses {
        let Some(p) = players.get(pulse.0).filter(|p| {
            p.connected
                && p.vehicle.is_none()
                && (p.id != local.0 || *mode == crate::input::InputMode::Play)
        }) else {
            *visible = Visibility::Hidden;
            continue;
        };
        let power = motion.pose(p.id).shot_flash;
        let found = mounts
            .iter()
            .find(|(m, _, _)| m.player == p.id && m.key == p.tool)
            .and_then(|(_, pos, tr)| {
                model_spec(&p.tool)
                    .and_then(|s| s.outlets[0].map(|point| (pos.0, tr.rotation, point)))
            });
        let Some((base, rotation, point)) = found.filter(|_| power > 0.0) else {
            *visible = Visibility::Hidden;
            continue;
        };
        let size = (0.035 + power * 0.050) * if reduced { 0.65 } else { 1.0 };
        pos.0 = base + (rotation * (point + Vec3::NEG_Z * size * 0.65)).as_dvec3();
        tr.translation = render_translation(pos.0, origin.0);
        tr.rotation = rotation;
        tr.scale = Vec3::new(size, size, size * 1.6);
        mat.0 = if p.tool.starts_with("plasma") {
            art.cool.clone()
        } else {
            art.warm.clone()
        };
        *visible = Visibility::Inherited;
    }
}
