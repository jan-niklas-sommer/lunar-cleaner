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
    world_origin::AbsolutePosition,
};
use bevy::{light::NotShadowCaster, math::DVec3, prelude::*};

const DUST_COUNT: usize = 7;

#[derive(Resource)]
struct JetpackFxArt {
    ball: Handle<Mesh>,
    core: Handle<StandardMaterial>,
    plume: Handle<StandardMaterial>,
    mist: Handle<StandardMaterial>,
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

pub struct JetpackFxPlugin;
impl Plugin for JetpackFxPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(OnEnter(GameState::Playing), create_frost)
            .add_systems(
                Update,
                (create_plumes, show_plumes, show_frost)
                    .chain()
                    .after(JetpackModelSet)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let core = materials.add(StandardMaterial {
        base_color: Color::srgba(0.54, 0.91, 1.0, 0.74),
        emissive: LinearRgba::new(1.6, 2.1, 2.5, 1.0),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        ..default()
    });
    let plume = materials.add(StandardMaterial {
        base_color: Color::srgba(0.08, 0.59, 0.94, 0.22),
        emissive: LinearRgba::new(0.08, 0.35, 0.85, 1.0),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        ..default()
    });
    let mist = materials.add(StandardMaterial {
        base_color: Color::srgba(0.84, 0.93, 0.97, 0.14),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    commands.insert_resource(JetpackFxArt {
        ball: meshes.add(Sphere::new(1.0).mesh().uv(14, 8)),
        core,
        plume,
        mist,
    });
}
fn create_plumes(
    mut commands: Commands,
    art: Res<JetpackFxArt>,
    mounts: Query<Entity, (With<JetpackMount>, Without<HasJetpackFx>)>,
) {
    for root in &mounts {
        commands.entity(root).insert(HasJetpackFx);
        for side in [-1.0, 1.0] {
            for layer in 0..3 {
                commands.spawn((
                    Name::new("Jetpack light"),
                    LightPlume {
                        mount: root,
                        side,
                        layer,
                    },
                    Mesh3d(art.ball.clone()),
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
        let (center, length, width) = match beam.layer {
            0 => (0.12, 0.15, 0.043),
            1 => (0.25, 0.27, 0.085),
            _ => (0.49, 0.28, 0.11),
        };
        let flash = 1.0 + mount.flash * 0.22;
        tr.translation = start + axis * center * size;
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
                Mesh3d(art.ball.clone()),
                MeshMaterial3d(art.mist.clone()),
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
    mut dust: Query<(
        &Frost,
        &mut Transform,
        &mut AbsolutePosition,
        &mut Visibility,
    )>,
) {
    let changed = *last_epoch != Some(epoch.0);
    *last_epoch = Some(epoch.0);
    let reduced = prefs.as_ref().is_some_and(|p| p.reduced_motion);
    for (frost, mut tr, mut pos, mut visible) in &mut dust {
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
            * (grid.radius() + 0.065 + 0.12 * f64::from(phase));
        tr.rotation = Quat::from_rotation_arc(Vec3::Y, up.as_vec3());
        let size = (0.12 + phase * 0.24) * (strength.sqrt());
        tr.scale = Vec3::new(size, size * 0.42, size);
        *visible = Visibility::Inherited;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frost_needs_real_thrust_near_ice_not_clean_deck() {
        assert_eq!(frost_strength(0.0, 0.0, true, false), 0.0);
        assert_eq!(frost_strength(1.0, 0.0, false, false), 0.0);
        assert_eq!(frost_strength(1.0, 0.0, true, true), 0.0);
        assert_eq!(frost_strength(1.0, 2.5, true, false), 0.0);
        assert!(frost_strength(1.0, 0.2, true, false) > frost_strength(1.0, 1.2, true, false));
    }
}
