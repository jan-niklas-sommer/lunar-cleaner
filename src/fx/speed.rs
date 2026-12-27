//! E87: rein optische Bewegung aus bestaetigter Geschwindigkeit/Sitz/Untergrund.
//! Nichts in diesem Modul aendert Position, Antrieb, Eis oder Auszahlung.
use crate::{
    balancing::Balancing,
    input::{CameraMode, InputMode},
    models::transport::VehicleModel,
    planet::{grid::PlanetGrid, ice::IceWorld},
    preferences::Preferences,
    session::{
        GameState, LocalPlayer, PlayerState, Players, RoundSetup, SnapshotEpoch, TICK_HZ,
        types::VehicleId,
    },
    vehicles::fleet::{Fleet, Vehicle, VehicleKind},
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin, render_translation},
};
use bevy::{light::NotShadowCaster, math::DVec3, prelude::*};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
pub struct SpeedSample {
    pub speed: f64,
    pub max_speed: f64,
    pub direction: DVec3,
    pub pos: DVec3,
    pub vehicle: Option<VehicleKind>,
    pub airborne: bool,
}
impl SpeedSample {
    pub fn from_vehicle(v: &Vehicle, bal: &Balancing) -> Self {
        // Surface vehicles can have true lateral drift; flight additionally
        // changes altitude. Road gearing already provides actual signed speed.
        let delta = (v.pos - v.last_pos) * TICK_HZ;
        let road = matches!(v.kind, VehicleKind::GKlasse | VehicleKind::Unimog);
        let speed = if road {
            v.speed.abs()
        } else {
            delta.length().max(v.speed.abs())
        };
        let max_speed = if v.flying {
            v.settings(bal)
                .flugtempo_m_pro_s
                .unwrap_or(v.max_speed(bal))
        } else {
            v.max_speed(bal)
        };
        Self {
            speed,
            max_speed,
            direction: delta.normalize_or(v.forward * v.speed.signum()),
            pos: v.pos,
            vehicle: Some(v.kind),
            airborne: v.flying,
        }
    }
    pub fn from_player(p: &PlayerState, fleet: &Fleet, bal: &Balancing) -> Self {
        if let Some(v) = p.vehicle.and_then(|id| fleet.all.get(&id)) {
            return Self::from_vehicle(v, bal);
        }
        let velocity =
            p.motion.velocity + p.pose.pos.normalize_or(DVec3::Y) * p.motion.vertical_m_s;
        let max_speed = if p.motion.grounded {
            bal.bewegung.sprinttempo_m_pro_s
        } else {
            bal.jetpack
                .lufttempo_m_pro_s
                .hypot(bal.jetpack.max_steigrate_m_pro_s)
        };
        Self {
            speed: velocity.length(),
            max_speed,
            direction: velocity.normalize_or_zero(),
            pos: p.pose.pos,
            vehicle: None,
            airborne: !p.motion.grounded,
        }
    }
    pub fn fraction(self) -> f32 {
        if self.speed.is_finite() && self.max_speed.is_finite() {
            (self.speed / self.max_speed.max(0.1)).clamp(0., 1.) as f32
        } else {
            0.
        }
    }
    pub fn fov_bonus_deg(self, walk_speed: f64, intensity: f32) -> f32 {
        let amount = if intensity.is_finite() {
            intensity.clamp(0., 1.)
        } else {
            0.
        };
        let fraction = if self.vehicle.is_none() && !self.airborne {
            ((self.speed - walk_speed) / (self.max_speed - walk_speed).max(0.1)).clamp(0., 1.)
                as f32
        } else {
            self.fraction()
        };
        // Smootherstep-like soft entry. Never react to throttle alone.
        let f = fraction * fraction * (3. - 2. * fraction);
        let limit = match self.vehicle {
            None if self.airborne => 4.,
            None => 5.0,
            Some(VehicleKind::Raumschiff | VehicleKind::Cessna) => 6.0,
            Some(_) => 4.5,
        };
        limit * f * amount
    }
}

/// Actual four tyre anchor positions of our high and low LOD road models.
/// On the curved surface sample under each tyre, not the vehicle centre.
pub fn wheel_contacts(v: &Vehicle) -> Option<[DVec3; 4]> {
    let (half_track, half_base) = match v.kind {
        VehicleKind::GKlasse => (0.93, 1.42),
        VehicleKind::Unimog => (1.22, 1.55),
        _ => return None,
    };
    let up = v.pos.normalize_or(DVec3::Y);
    let forward = v.forward.normalize_or(up.any_orthonormal_vector());
    let right = forward.cross(up).normalize_or(up.any_orthonormal_vector());
    Some([
        v.pos + forward * half_base - right * half_track,
        v.pos + forward * half_base + right * half_track,
        v.pos - forward * half_base - right * half_track,
        v.pos - forward * half_base + right * half_track,
    ])
}
pub fn ice_fraction(v: &Vehicle, grid: &PlanetGrid, ice: &IceWorld) -> Option<f32> {
    let contacts = wheel_contacts(v)?;
    Some(
        contacts
            .iter()
            .filter(|p| ice.is_ice(grid, p.normalize_or(DVec3::Y)))
            .count() as f32
            / 4.,
    )
}

const MAX_REIF: usize = 80;
#[derive(Resource)]
struct SpeedAssets {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}
#[derive(Component)]
struct Whorl {
    age: f32,
    duration: f32,
    drift: DVec3,
    size: Vec3,
}
#[derive(Resource, Default)]
struct Wake {
    epoch: Option<u64>,
    distance: f64,
    seq: u32,
    seat: Option<VehicleId>,
}
#[derive(Clone, Copy, Debug, Default)]
struct Chassis {
    phase: f64,
    speed: f64,
    heave: f32,
}
impl Chassis {
    fn advance(&mut self, speed: f64, ice: f32, fraction: f32, intensity: f32, dt: f64) {
        let dt = dt.clamp(0.001, 0.1);
        let previous = self.speed;
        self.speed += (speed - self.speed) * (1. - (-dt * 13.).exp());
        let delta = ((self.speed - previous) / dt).abs();
        self.phase = (self.phase + speed * dt * std::f64::consts::TAU / 2.6)
            .rem_euclid(std::f64::consts::TAU);
        let rough = (1. - ice) * 0.018 + 0.006;
        // Very small sprung-body displacements. Wheels retain ground contact.
        let desired = ((self.phase.sin() as f32 * rough * fraction)
            - (delta as f32 * 0.0016).min(0.012))
            * intensity;
        self.heave += (desired - self.heave) * (1. - (-dt * 13.).exp()) as f32;
        if speed < 0.05 && self.heave.abs() < 0.0003 {
            self.heave = 0.;
        }
    }
}
#[derive(Resource, Default)]
struct Suspensions {
    epoch: Option<u64>,
    items: BTreeMap<VehicleId, Chassis>,
}

pub struct SpeedFxPlugin;
impl Plugin for SpeedFxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Wake>()
            .init_resource::<Suspensions>()
            .add_systems(Startup, assets)
            .add_systems(
                RoundSetup,
                (
                    |mut a: ResMut<Wake>| *a = default(),
                    |mut a: ResMut<Suspensions>| *a = default(),
                ),
            )
            .add_systems(
                Update,
                (wake, animate_wake, chassis)
                    .chain()
                    .run_if(in_state(GameState::Playing)),
            );
    }
}
fn assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(SpeedAssets {
        mesh: meshes.add(Sphere::new(1.).mesh().uv(7, 4)),
        material: materials.add(StandardMaterial {
            base_color: Color::srgba(0.82, 0.94, 1., 0.23),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            perceptual_roughness: 0.9,
            ..default()
        }),
    });
}
fn intensity(prefs: Option<&Preferences>) -> f32 {
    prefs.map_or(1., |p| {
        if p.reduced_motion {
            0.
        } else {
            p.speed_effects.clamp(0., 1.)
        }
    })
}

fn wake(
    mut commands: Commands,
    time: Res<Time>,
    values: Res<Balancing>,
    prefs: Option<Res<Preferences>>,
    players: Res<Players>,
    local: Res<LocalPlayer>,
    fleet: Res<Fleet>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    origin: Res<WorldOrigin>,
    epoch: Res<SnapshotEpoch>,
    mode: Res<InputMode>,
    camera_mode: Res<CameraMode>,
    assets: Res<SpeedAssets>,
    mut state: ResMut<Wake>,
    existing: Query<Entity, With<Whorl>>,
) {
    let amount = intensity(prefs.as_deref());
    let Some(p) = players.get(local.0).filter(|p| p.connected) else {
        return;
    };
    let allowed = amount > 0. && *mode == InputMode::Play && *camera_mode != CameraMode::Fly;
    if !allowed || state.epoch != Some(epoch.0) || state.seat != p.vehicle {
        for entity in &existing {
            commands.entity(entity).try_despawn();
        }
        state.distance = 0.;
        state.epoch = Some(epoch.0);
        state.seat = p.vehicle;
        return;
    }
    let sample = SpeedSample::from_player(p, &fleet, &values);
    if sample.airborne || sample.speed < 0.05 || sample.direction.length_squared() < 0.5 {
        state.distance = 0.;
        return;
    }
    let road = p.vehicle.and_then(|id| fleet.all.get(&id));
    let up = sample.pos.normalize_or(DVec3::Y);
    let f = (sample.direction - up * sample.direction.dot(up)).normalize_or_zero();
    let r = f.cross(up).normalize_or_zero();
    // Ice particles only at actual wheel/contact points near the surface.
    // No false snow on exposed rock, station deck or high ship/jetpack.
    let points: Vec<DVec3> = if let Some(v) = road {
        if let Some(c) = wheel_contacts(v) {
            let mut c = c.to_vec();
            if sample.direction.dot(v.forward) < 0. {
                c.reverse();
            }
            c
        } else if v.kind == VehicleKind::Hovercraft && sample.pos.length() - grid.radius() < 1. {
            vec![
                sample.pos - f * 2.7 + r * 1.6,
                sample.pos - f * 2.7 - r * 1.6,
            ]
        } else {
            return;
        }
    } else {
        if sample.pos.length() - grid.radius() > 0.22
            || sample.speed < values.bewegung.gehtempo_m_pro_s * 1.10
        {
            return;
        }
        vec![sample.pos + r * 0.24, sample.pos - r * 0.24]
    };
    if sample.fraction() < 0.20 {
        state.distance = 0.;
        return;
    }
    state.distance += sample.speed * time.delta_secs_f64().min(0.1) * f64::from(amount);
    let spacing = if road.is_some() { 1.15 } else { 0.62 };
    if state.distance < spacing || existing.iter().count() >= MAX_REIF {
        return;
    }
    state.distance = state.distance.rem_euclid(spacing);
    let mut budget = MAX_REIF.saturating_sub(existing.iter().count()).min(2);
    for point in points.iter().rev() {
        let g = point.normalize_or(up);
        if !ice.is_ice(&grid, g) || budget == 0 {
            continue;
        }
        budget -= 1;
        state.seq = state.seq.wrapping_add(1);
        let seed = ((state.seq.wrapping_mul(2654435761) >> 17) & 0xffff) as f32 / 65535.;
        let power = sample.fraction() * amount;
        let size = Vec3::new(
            0.045 + 0.035 * seed,
            0.020 + 0.025 * seed,
            0.11 + 0.16 * power,
        );
        let pos = g * (grid.radius() + 0.055) + r * f64::from((seed - 0.5) * 0.16);
        let rot = Transform::default()
            .looking_to(f.as_vec3(), g.as_vec3())
            .rotation;
        commands.spawn((
            Mesh3d(assets.mesh.clone()),
            MeshMaterial3d(assets.material.clone()),
            NotShadowCaster,
            AbsolutePosition(pos),
            Transform::from_translation(render_translation(pos, origin.0))
                .with_rotation(rot)
                .with_scale(size),
            Whorl {
                age: 0.,
                duration: 0.32 + 0.22 * seed,
                drift: -f * (0.6 + sample.speed * 0.045) + g * (0.17 + 0.26 * f64::from(power)),
                size,
            },
            DespawnOnExit(GameState::Playing),
        ));
    }
}
fn animate_wake(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut Whorl, &mut AbsolutePosition, &mut Transform)>,
) {
    let dt = time.delta_secs().min(0.1);
    for (entity, mut whorl, mut pos, mut transform) in &mut q {
        whorl.age += dt;
        if whorl.age >= whorl.duration {
            commands.entity(entity).try_despawn();
            continue;
        }
        pos.0 += whorl.drift * f64::from(dt);
        let t = (1. - whorl.age / whorl.duration).clamp(0., 1.);
        transform.scale = whorl.size * (t * t).max(0.02);
    }
}
fn model_vehicle(
    mut e: Entity,
    parents: &Query<&ChildOf>,
    models: &Query<&VehicleModel>,
) -> Option<VehicleId> {
    for _ in 0..24 {
        if let Ok(m) = models.get(e) {
            return Some(m.0);
        }
        e = parents.get(e).ok()?.parent();
    }
    None
}
fn chassis(
    time: Res<Time>,
    values: Res<Balancing>,
    prefs: Option<Res<Preferences>>,
    fleet: Res<Fleet>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    epoch: Res<SnapshotEpoch>,
    mut state: ResMut<Suspensions>,
    parents: Query<&ChildOf>,
    models: Query<&VehicleModel>,
    mut nodes: Query<(Entity, &Name, &mut Transform)>,
) {
    let amount = intensity(prefs.as_deref());
    if state.epoch != Some(epoch.0) {
        state.items.clear();
        state.epoch = Some(epoch.0);
    }
    state.items.retain(|id, _| fleet.all.contains_key(id));
    for v in fleet.all.values() {
        let Some(under) = ice_fraction(v, &grid, &ice) else {
            continue;
        };
        let sample = SpeedSample::from_vehicle(v, &values);
        let spring = state.items.entry(v.id).or_insert_with(|| Chassis {
            speed: sample.speed,
            ..default()
        });
        // Active work device must remain exactly aligned with its true probe.
        if amount == 0. || v.working {
            spring.heave = 0.;
            spring.speed = sample.speed;
        } else {
            spring.advance(
                sample.speed,
                under,
                sample.fraction(),
                amount,
                time.delta_secs_f64(),
            );
        }
    }
    for (e, name, mut t) in &mut nodes {
        let n = name.as_str();
        // Ground is the imported sprung body; only the four top-level axle
        // joints are counter-translated. Their spinning/steering transforms
        // remain owned by the original vehicle model systems.
        if n != "Ground" && !n.starts_with("Joint_Steer_") && !n.starts_with("Joint_Wheel_R") {
            continue;
        }
        let Some(id) = model_vehicle(e, &parents, &models) else {
            continue;
        };
        let Some(m) = state.items.get(&id) else {
            continue;
        };
        let Some(v) = fleet.all.get(&id) else {
            continue;
        };
        if n == "Ground" {
            t.translation.y = m.heave;
        } else {
            let axle = if v.kind == VehicleKind::Unimog {
                crate::models::work::UNIMOG_VISUAL_WHEEL_RADIUS_M
            } else {
                0.48
            };
            t.translation.y = axle - m.heave;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn e87_sichtfeld_aus_realtempo_und_sanfte_ruhe() {
        let mut sample = SpeedSample {
            speed: 0.,
            max_speed: 20.,
            direction: DVec3::X,
            pos: DVec3::Y,
            vehicle: Some(VehicleKind::GKlasse),
            airborne: false,
        };
        assert_eq!(sample.fov_bonus_deg(3., 1.), 0.);
        sample.speed = 10.;
        assert!((sample.fov_bonus_deg(3., 1.) - 2.25).abs() < 0.001);
        sample.speed = 20.;
        assert_eq!(sample.fov_bonus_deg(3., 1.), 4.5);
        assert_eq!(sample.fov_bonus_deg(3., 0.), 0.);
        sample.vehicle = None;
        sample.max_speed = 6.;
        sample.speed = 3.;
        assert_eq!(sample.fov_bonus_deg(3., 1.), 0.);
        sample.speed = 6.;
        assert_eq!(sample.fov_bonus_deg(3., 1.), 5.);
        let mut c = Chassis::default();
        for _ in 0..600 {
            c.advance(16., 0., 0.8, 1., 1. / 60.);
            assert!(c.heave.abs() < 0.04);
        }
        for _ in 0..600 {
            c.advance(0., 1., 0., 1., 1. / 60.);
        }
        assert_eq!(c.heave, 0.);
    }
    #[test]
    fn e87_reifen_lesen_die_tatsaechliche_eisoberflaeche() {
        use crate::session::types::{Cause, HitShape, SurfaceHit};
        let grid = PlanetGrid::new(100., 300.);
        let mut ice = IceWorld::new(&grid, 98.);
        let v = Vehicle {
            id: VehicleId(7),
            kind: VehicleKind::GKlasse,
            pos: DVec3::Y * grid.radius(),
            last_pos: DVec3::Y * grid.radius(),
            forward: DVec3::X,
            speed: 12.,
            breite_stufe: 0,
            tempo_stufe: 0,
            driver: None,
            intent: Default::default(),
            energy: 0.,
            working: false,
            flying: false,
        };
        let contacts = wheel_contacts(&v).unwrap();
        assert_eq!(ice_fraction(&v, &grid, &ice), Some(1.));
        assert!((contacts[0].distance(contacts[1]) - 1.86).abs() < 1e-6);
        let thaw = SurfaceHit {
            cause: Cause::Dev,
            shape: HitShape::Disc {
                center: v.pos.normalize(),
                radius_m: 6.,
            },
            thermal: None,
            max_area_m2: None,
        };
        let delta = ice.apply(&grid, &[thaw]);
        assert!(!delta.is_empty());
        assert_eq!(ice_fraction(&v, &grid, &ice), Some(0.));
        let bal = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        assert_eq!(SpeedSample::from_vehicle(&v, &bal).speed, 12.);
    }
}
