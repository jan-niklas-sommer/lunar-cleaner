//! Frische, bestätigte Eiszellen: kurzlebiger Glanz, Dampf und kleine Splitter.
//! Reine Darstellung; keine Hit- oder Abrechnungsänderung. Snapshot enthält
//! keine FreshThaw-Stichproben.
use crate::{
    planet::{
        grid::PlanetGrid,
        ice::{FreshThaw, IceWorld},
    },
    preferences::Preferences,
    session::{GameState, SimSet, SnapshotEpoch, types::Cause},
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin},
};
use bevy::{light::NotShadowCaster, math::DVec3, prelude::*};

const MAX_FX: usize = 180;
const MAX_GROUPS: usize = 8;
const VISIBLE_M: f64 = 100.0;
#[derive(Resource)]
struct FxAssets {
    disc: Handle<Mesh>,
    sphere: Handle<Mesh>,
    shard: Handle<Mesh>,
    wet: Handle<StandardMaterial>,
    mist: Handle<StandardMaterial>,
    ice: Handle<StandardMaterial>,
}

#[derive(Clone, Copy)]
enum Kind {
    Wet,
    Steam,
    Shard,
}

#[derive(Component)]
struct Effect {
    kind: Kind,
    age: f32,
    life: f32,
    radius: f32,
    velocity: DVec3,
}

pub struct IceFxPlugin;
impl Plugin for IceFxPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, assets)
            .add_systems(
                FixedUpdate,
                spawn_fx
                    .in_set(SimSet::Output)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(Update, animate.run_if(in_state(GameState::Playing)));
    }
}

fn assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let wet = mats.add(StandardMaterial {
        base_color: Color::srgba(0.35, 0.66, 0.8, 0.20),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.23,
        cull_mode: None,
        ..default()
    });
    let mist = mats.add(StandardMaterial {
        base_color: Color::srgba(0.91, 0.96, 1.0, 0.13),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let ice = mats.add(StandardMaterial {
        base_color: Color::srgb(0.66, 0.87, 0.96),
        perceptual_roughness: 0.24,
        reflectance: 0.5,
        ..default()
    });
    commands.insert_resource(FxAssets {
        disc: meshes.add(Circle::new(1.0).mesh().resolution(16)),
        sphere: meshes.add(Sphere::new(1.0).mesh().uv(10, 6)),
        shard: meshes.add(Cuboid::new(1.0, 1.6, 0.65)),
        wet,
        mist,
        ice,
    });
}

fn group(samples: Vec<FreshThaw>, radius: f64, eye: DVec3) -> Vec<FreshThaw> {
    let mut samples = samples
        .into_iter()
        .filter(|s| (s.dir * radius).distance(eye) < VISIBLE_M)
        .collect::<Vec<_>>();
    samples.sort_by(|a, b| {
        let prio = |cause| !matches!(cause, Cause::Player(_));
        prio(a.cause).cmp(&prio(b.cause)).then(
            (a.dir * radius)
                .distance_squared(eye)
                .total_cmp(&(b.dir * radius).distance_squared(eye)),
        )
    });
    let mut groups: Vec<FreshThaw> = Vec::new();
    for sample in samples {
        if let Some(old) = groups
            .iter_mut()
            .find(|g| g.hex == sample.hex && g.dir.distance(sample.dir) * radius < 0.7)
        {
            old.area_m2 += sample.area_m2;
        } else if groups.len() < MAX_GROUPS {
            groups.push(sample);
        }
    }
    groups
}

fn spawn_fx(
    mut commands: Commands,
    grid: Res<PlanetGrid>,
    mut ice: ResMut<IceWorld>,
    assets: Res<FxAssets>,
    origin: Res<WorldOrigin>,
    camera: Query<&Transform, With<MainCamera>>,
    epoch: Res<SnapshotEpoch>,
    prefs: Option<Res<Preferences>>,
    existing: Query<Entity, With<Effect>>,
    mut last_epoch: Local<Option<u64>>,
) {
    let samples = ice.bypass_change_detection().take_fresh_thaw();
    if *last_epoch != Some(epoch.0) {
        *last_epoch = Some(epoch.0);
        for e in &existing {
            commands.entity(e).despawn();
        }
        return;
    }
    let Ok(cam) = camera.single() else { return };
    let eye = origin.absolute(cam.translation);
    let mut remaining = MAX_FX.saturating_sub(existing.iter().count());
    let reduced = prefs.as_ref().is_some_and(|p| p.reduced_motion);
    for sample in group(samples, grid.radius(), eye) {
        let n = sample.dir;
        let size = (sample.area_m2 / std::f64::consts::PI)
            .sqrt()
            .clamp(0.025, 0.22) as f32;
        let tangent = n.any_orthonormal_vector();
        if remaining == 0 {
            break;
        }
        remaining -= 1;
        commands.spawn((
            Mesh3d(assets.disc.clone()),
            MeshMaterial3d(assets.wet.clone()),
            Transform::from_rotation(Quat::from_rotation_arc(Vec3::Z, n.as_vec3()))
                .with_scale(Vec3::splat(size)),
            AbsolutePosition(n * (grid.radius() + 0.014)),
            Effect {
                kind: Kind::Wet,
                age: 0.0,
                life: 0.85,
                radius: size,
                velocity: DVec3::ZERO,
            },
            NotShadowCaster,
            DespawnOnExit(GameState::Playing),
        ));
        if remaining == 0 || reduced {
            continue;
        }
        remaining -= 1;
        commands.spawn((
            Mesh3d(assets.sphere.clone()),
            MeshMaterial3d(assets.mist.clone()),
            Transform::from_scale(Vec3::splat(size * 0.55)),
            AbsolutePosition(n * (grid.radius() + 0.045)),
            Effect {
                kind: Kind::Steam,
                age: 0.0,
                life: 0.8,
                radius: size,
                velocity: n * 0.48 + tangent * 0.09,
            },
            NotShadowCaster,
            DespawnOnExit(GameState::Playing),
        ));
        if remaining == 0 || sample.area_m2 < 0.03 {
            continue;
        }
        remaining -= 1;
        commands.spawn((
            Mesh3d(assets.shard.clone()),
            MeshMaterial3d(assets.ice.clone()),
            Transform::from_rotation(Quat::from_rotation_arc(Vec3::Y, n.as_vec3()))
                .with_scale(Vec3::splat(0.035)),
            AbsolutePosition(n * (grid.radius() + 0.028)),
            Effect {
                kind: Kind::Shard,
                age: 0.0,
                life: 0.42,
                radius: 0.035,
                velocity: n * 0.65 + tangent * 0.37,
            },
            NotShadowCaster,
            DespawnOnExit(GameState::Playing),
        ));
    }
}

fn animate(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<PlanetGrid>,
    mut q: Query<(Entity, &mut Effect, &mut AbsolutePosition, &mut Transform)>,
) {
    let dt = time.delta_secs().min(0.08);
    for (entity, mut fx, mut pos, mut transform) in &mut q {
        fx.age += dt;
        let t = fx.age / fx.life;
        if t >= 1.0 {
            commands.entity(entity).despawn();
            continue;
        }
        match fx.kind {
            Kind::Wet => transform.scale = Vec3::splat(fx.radius * (1.0 - t).sqrt()),
            Kind::Steam => {
                pos.0 += fx.velocity * f64::from(dt);
                transform.scale = Vec3::splat(fx.radius * (0.6 + 1.6 * t) * (1.0 - t).sqrt());
            }
            Kind::Shard => {
                let up = pos.0.normalize_or(DVec3::Y);
                fx.velocity -= up * (3.0 * f64::from(dt));
                pos.0 += fx.velocity * f64::from(dt);
                transform.rotate_local_z(dt * 5.0);
                transform.scale = Vec3::splat(fx.radius * (1.0 - t).sqrt());
                if pos.0.length() < grid.radius() {
                    commands.entity(entity).despawn();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::types::*;
    #[test]
    fn nur_neue_zellen_liefern_effektstichproben() {
        let grid = PlanetGrid::new(4.0, 12.0);
        let mut host = IceWorld::new(&grid, 98.0);
        let target = grid.center(HexId(0));
        let hit = SurfaceHit {
            cause: Cause::Player(PlayerId::HOST),
            shape: HitShape::Disc {
                center: target,
                radius_m: 0.1,
            },
            thermal: None,
            max_area_m2: None,
        };
        let deltas = host.apply(&grid, &[hit, hit]);
        let samples = host.take_fresh_thaw();
        assert!(!samples.is_empty());
        assert!(samples.iter().all(|s| !host.is_ice(&grid, s.dir)));
        assert!(host.apply(&grid, &[hit]).is_empty());
        assert!(host.take_fresh_thaw().is_empty());
        let mut guest = IceWorld::new(&grid, 98.0);
        guest.replay(&grid, &[hit, hit], &deltas);
        assert_eq!(guest.take_fresh_thaw().len(), samples.len());
        guest.decode(&grid, &host.encode()).unwrap();
        assert!(guest.take_fresh_thaw().is_empty());
    }
}
