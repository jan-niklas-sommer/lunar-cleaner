//! Frische, bestätigte Eiszellen: kurzlebiger Glanz, Dampf und kleine Splitter.
//! Reine Darstellung; keine Hit- oder Abrechnungsänderung. Snapshot enthält
//! keine FreshThaw-Stichproben.
use super::pool::{FramePool, Slot};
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

struct Effect {
    epoch: u64,
    kind: Kind,
    age: f32,
    life: f32,
    radius: f32,
    velocity: DVec3,
}

/// Presentation cap only, never consulted by IceWorld. Internal override lets
/// the CPU regression exercise deliberately different visual capacities.
#[derive(Resource)]
struct IceVisualBudget(usize);
impl Default for IceVisualBudget {
    fn default() -> Self {
        Self(MAX_FX)
    }
}

pub struct IceFxPlugin;
impl Plugin for IceFxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<IceVisualBudget>()
            .add_systems(Startup, assets)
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
    budget: Res<IceVisualBudget>,
    mut existing: Query<(Entity, &mut Slot<Effect>, &mut Visibility)>,
    mut pool: Local<FramePool>,
    mut last_epoch: Local<Option<u64>>,
) {
    let samples = ice.bypass_change_detection().take_fresh_thaw();
    if *last_epoch != Some(epoch.0) {
        *last_epoch = Some(epoch.0);
        // Scene/epoch can be replaced while still Playing. Keep the hidden
        // reusable entities but retire every old presentation payload.
        for (_, mut slot, mut visible) in &mut existing {
            slot.hide(&mut visible);
        }
        return;
    }
    let Ok(cam) = camera.single() else { return };
    let eye = origin.absolute(cam.translation);
    pool.begin(budget.0);
    let mut active = 0;
    for (entity, slot, _) in &existing {
        pool.record(entity, slot.idle());
        active += usize::from(!slot.idle());
    }
    let mut remaining = budget.0.saturating_sub(active);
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
        pool.take(
            &mut commands,
            (
                Mesh3d(assets.disc.clone()),
                MeshMaterial3d(assets.wet.clone()),
                Transform::from_rotation(Quat::from_rotation_arc(Vec3::Z, n.as_vec3()))
                    .with_scale(Vec3::splat(size)),
                AbsolutePosition(n * (grid.radius() + 0.014)),
                Slot::active(Effect {
                    epoch: epoch.0,
                    kind: Kind::Wet,
                    age: 0.0,
                    life: 0.85,
                    radius: size,
                    velocity: DVec3::ZERO,
                }),
                Visibility::Inherited,
                NotShadowCaster,
                DespawnOnExit(GameState::Playing),
            ),
        );
        if remaining == 0 || reduced {
            continue;
        }
        remaining -= 1;
        pool.take(
            &mut commands,
            (
                Mesh3d(assets.sphere.clone()),
                MeshMaterial3d(assets.mist.clone()),
                Transform::from_scale(Vec3::splat(size * 0.55)),
                AbsolutePosition(n * (grid.radius() + 0.045)),
                Slot::active(Effect {
                    epoch: epoch.0,
                    kind: Kind::Steam,
                    age: 0.0,
                    life: 0.8,
                    radius: size,
                    velocity: n * 0.48 + tangent * 0.09,
                }),
                Visibility::Inherited,
                NotShadowCaster,
                DespawnOnExit(GameState::Playing),
            ),
        );
        if remaining == 0 || sample.area_m2 < 0.03 {
            continue;
        }
        remaining -= 1;
        pool.take(
            &mut commands,
            (
                Mesh3d(assets.shard.clone()),
                MeshMaterial3d(assets.ice.clone()),
                Transform::from_rotation(Quat::from_rotation_arc(Vec3::Y, n.as_vec3()))
                    .with_scale(Vec3::splat(0.035)),
                AbsolutePosition(n * (grid.radius() + 0.028)),
                Slot::active(Effect {
                    epoch: epoch.0,
                    kind: Kind::Shard,
                    age: 0.0,
                    life: 0.42,
                    radius: 0.035,
                    velocity: n * 0.65 + tangent * 0.37,
                }),
                Visibility::Inherited,
                NotShadowCaster,
                DespawnOnExit(GameState::Playing),
            ),
        );
    }
}

fn animate(
    time: Res<Time>,
    epoch: Res<SnapshotEpoch>,
    grid: Res<PlanetGrid>,
    mut q: Query<(
        &mut Slot<Effect>,
        &mut AbsolutePosition,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    let dt = time.delta_secs().min(0.08);
    for (mut slot, mut pos, mut transform, mut visible) in &mut q {
        let Some(fx) = slot.0.as_mut() else {
            continue;
        };
        if fx.epoch != epoch.0 {
            slot.hide(&mut visible);
            continue;
        }
        fx.age += dt;
        let t = fx.age / fx.life;
        if t >= 1.0 {
            slot.hide(&mut visible);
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
                    slot.hide(&mut visible);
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
    /// Real existing confirmed thaw events are consumed by the ordinary
    /// production particle systems. Vary only the cosmetic budget, never
    /// the world or how much confirmed work was done.
    #[test]
    fn e119_small_large_particle_budgets_leave_ice_equal_and_reuse_slots() {
        use bevy::ecs::system::RunSystemOnce;
        use std::{collections::BTreeSet, time::Duration};
        fn scenario(cap: usize) -> (Vec<u8>, usize, usize) {
            let grid = PlanetGrid::new(4.0, 12.0);
            let sites = grid
                .ids()
                .take(12)
                .map(|id| grid.center(id))
                .collect::<Vec<_>>();
            let mut w = World::new();
            w.insert_resource(IceWorld::new(&grid, 98.0));
            w.insert_resource(grid);
            w.insert_resource(Assets::<Mesh>::default());
            w.insert_resource(Assets::<StandardMaterial>::default());
            w.insert_resource(Time::<()>::default());
            w.insert_resource(SnapshotEpoch(1));
            w.insert_resource(WorldOrigin::default());
            w.insert_resource(IceVisualBudget(cap));
            w.spawn((MainCamera, Transform::from_xyz(0., 0., 5.)));
            w.run_system_once(assets).unwrap();
            let mut spawn = Schedule::default();
            spawn.add_systems(spawn_fx);
            let mut age = Schedule::default();
            age.add_systems(animate);
            spawn.run(&mut w); // establish epoch before confirmed samples
            let mut seen = BTreeSet::new();
            let mut emitted = 0;
            for (i, d) in sites.into_iter().enumerate() {
                let hit = SurfaceHit {
                    cause: Cause::Player(PlayerId::HOST),
                    shape: HitShape::Disc {
                        center: d,
                        radius_m: 0.14,
                    },
                    thermal: None,
                    max_area_m2: None,
                };
                w.resource_scope(|w, mut ice: Mut<IceWorld>| {
                    let deltas = ice.apply(w.resource::<PlanetGrid>(), &[hit]);
                    assert!(!deltas.is_empty(), "fixture needs new confirmed cells");
                });
                spawn.run(&mut w);
                let mut q = w.query::<(Entity, &Slot<Effect>, &Visibility)>();
                let mut active = 0;
                for (e, slot, vis) in q.iter(&w) {
                    if let Some(fx) = &slot.0 {
                        seen.insert(e);
                        active += 1;
                        assert_eq!(fx.age, 0.);
                        assert_eq!(*vis, Visibility::Inherited);
                    } else {
                        assert_eq!(*vis, Visibility::Hidden);
                    }
                }
                emitted += active;
                assert!(active > 0 && active <= cap);
                // Replace a snapshot while an effect is live once.
                if i == 3 {
                    w.resource_mut::<SnapshotEpoch>().0 = 2;
                    age.run(&mut w);
                    spawn.run(&mut w);
                } else {
                    for _ in 0..13 {
                        w.resource_mut::<Time>()
                            .advance_by(Duration::from_millis(80));
                        age.run(&mut w);
                    }
                }
                assert!(
                    q.iter(&w)
                        .all(|(_, slot, vis)| slot.idle() && *vis == Visibility::Hidden)
                );
            }
            (w.resource::<IceWorld>().encode(), seen.len(), emitted)
        }
        let small = scenario(1);
        let large = scenario(MAX_FX);
        assert_eq!(
            small.0, large.0,
            "presentation budget changed authoritative ice"
        );
        assert_eq!(small.1, 1);
        assert!(large.1 <= MAX_FX && large.2 > large.1 && small.2 > small.1);
        println!(
            "E119 actual IceFx slots/emissions small={}/{} large={}/{}",
            small.1, small.2, large.1, large.2
        );
    }
}
