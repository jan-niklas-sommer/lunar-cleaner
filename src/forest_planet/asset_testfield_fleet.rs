//! E286: drive the *existing* authored vehicle rows, on the isolated flat
//! testfield. The shared Waldflotte profile is the single source of vehicle
//! speed, acceleration, turning, flight angle/rate and model joint sizes.
//! No production planet, save, heat receipt, economy or additional rig.
#[path = "fleet_profiles.rs"]
mod profiles;
use bevy::{ecs::query::QueryFilter, prelude::*};
use profiles::{FleetProfiles, VehicleProfile};
use std::{collections::BTreeMap, path::Path};

#[derive(Component, Debug, Clone)]
pub struct TestFieldVehicle {
    tier: usize,
    home: Option<Transform>,
    speed: f32,
    altitude: f32,
    steer: f32,
    distance: f32,
    rotor: f32,
    driving: bool,
}
impl TestFieldVehicle {
    /// A catalog row is the actual GLB scene root. Every other asset remains
    /// a static inspection model, and no new vehicle entity is spawned.
    pub fn from_path(path: &str) -> Option<Self> {
        let tier = match path {
            "models/waldflotte/front/gelaendewagen_lod0.glb" => 0,
            "models/waldflotte/front/buschflugzeug_lod0.glb" => 1,
            "models/waldflotte/front/unimog_lod0.glb" => 2,
            "models/waldflotte/front/hovercraft_lod0.glb" => 3,
            "models/waldflotte/ufo/ufo_lod0.glb" => 4,
            _ => return None,
        };
        Some(Self {
            tier,
            home: None,
            speed: 0.,
            altitude: 0.,
            steer: 0.,
            distance: 0.,
            rotor: 0.,
            driving: false,
        })
    }
    fn remember(&mut self, transform: &Transform) {
        self.home.get_or_insert(*transform);
    }
    fn reset(&mut self, transform: &mut Transform) {
        if let Some(home) = self.home {
            *transform = home;
        }
        self.speed = 0.;
        self.altitude = 0.;
        self.steer = 0.;
        self.distance = 0.;
        self.rotor = 0.;
        self.driving = false;
    }
}
#[derive(Resource)]
pub struct TestFieldFleet {
    catalog: FleetProfiles,
    bounds: [f32; 4],
    active: Option<Entity>,
    yaw: f32,
    pitch: f32,
    name: String,
    speed: f32,
    altitude: f32,
    message: String,
}
impl TestFieldFleet {
    pub fn load(root: &Path, bounds: [f32; 4]) -> Result<Self, String> {
        if !bounds.iter().all(|v| v.is_finite())
            || bounds[1] - bounds[0] < 10.
            || bounds[3] - bounds[2] < 10.
        {
            return Err("Fahrzeug-Testfeld: ungültige Begrenzung".into());
        }
        Ok(Self {
            catalog: FleetProfiles::load(root)?,
            bounds,
            active: None,
            yaw: 0.,
            pitch: 0.22,
            name: String::new(),
            speed: 0.,
            altitude: 0.,
            message: String::new(),
        })
    }
    pub fn active(&self) -> bool {
        self.active.is_some()
    }
    pub fn status(&self) -> String {
        if self.active() {
            format!(
                "{} · {:.0} km/h · Höhe {:.1} m\nWASD fahren/steuern · Leertaste/Strg Höhe · E aussteigen · T zurückstellen{}",
                self.name,
                self.speed.abs() * 3.6,
                self.altitude,
                if self.message.is_empty() {
                    String::new()
                } else {
                    format!("\n{}", self.message)
                }
            )
        } else if self.message.is_empty() {
            "E: Fahrzeug in der Nähe betreten · T: Fahrzeugreihe zurückstellen".into()
        } else {
            format!(
                "{}\nE: Fahrzeug betreten · T: Reihe zurückstellen",
                self.message
            )
        }
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct FleetInput {
    pub dt_s: f32,
    /// Focused input/captured mouse; zero movement while unfocused.
    pub enabled: bool,
    pub interact: bool,
    pub drive: f32,
    pub steer: f32,
    pub climb: f32,
    pub camera_delta: Vec2,
    /// Root owns zone teleport and walking. Forced teleport safely restores an
    /// airborne active rig before releasing the inspection camera.
    pub leave_for_teleport: bool,
    /// T restores exact original row pose for all five real entities.
    pub return_home: bool,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct FleetFrame {
    /// Suppress the ordinary inspector camera move/rotation for this frame.
    pub camera_owned: bool,
    pub active: bool,
    pub entered: bool,
    pub exited: bool,
}
/// Optional single registration. Call tick manually from the existing
/// PreUpdate controls, and use this to load the real catalog and update only
/// the existing authored transform joints in Update.
pub fn install(app: &mut App, root: &Path, bounds: [f32; 4]) -> Result<(), String> {
    app.insert_resource(TestFieldFleet::load(root, bounds)?)
        .add_systems(Update, animate_joints);
    Ok(())
}
fn axis(v: f32) -> f32 {
    if v.is_finite() { v.clamp(-1., 1.) } else { 0. }
}
fn footprint(p: &VehicleProfile) -> f32 {
    // Profile wheelbase and real front assembly bounds. The plane and UFO
    // have wider lateral authoring than a chassis' wheelbase; their chase
    // radius is from that same validated model-specific profile.
    (p.front_width_m as f32 * 0.5)
        .max(p.wheel_base_m as f32 * 0.5)
        .max(if p.max_altitude_m > 0. {
            p.camera_m as f32 * 0.24
        } else {
            0.
        })
        .max(0.75)
}
fn clamped_position(pos: Vec3, b: [f32; 4], margin: f32) -> Vec3 {
    let xmargin = margin.min((b[1] - b[0]) * 0.45);
    let zmargin = margin.min((b[3] - b[2]) * 0.45);
    Vec3::new(
        pos.x.clamp(b[0] + xmargin, b[1] - xmargin),
        pos.y,
        pos.z.clamp(b[2] + zmargin, b[3] - zmargin),
    )
}
fn chase_camera(camera: &mut Transform, tr: &Transform, p: &VehicleProfile, yaw: f32, pitch: f32) {
    // Authored Waldflotte axes: +Y up, -Z forward. Default third person
    // behind the actual rig, with independent mouse orbit (no fake motion).
    let forward = tr.rotation * Vec3::NEG_Z;
    let horizontal = Quat::from_rotation_y(yaw) * (-forward);
    let distance = p.camera_m as f32;
    let target = tr.translation + Vec3::Y * (0.6 + distance * 0.07);
    let offset = horizontal * distance * pitch.cos() + Vec3::Y * (distance * pitch.sin() + 0.9);
    *camera = Transform::from_translation(target + offset).looking_at(target, Vec3::Y);
}
fn exit_camera(camera: &mut Transform, tr: &Transform, p: &VehicleProfile, bounds: [f32; 4]) {
    let offset = tr.rotation * Vec3::X * (footprint(p) + 1.2);
    let mut at = clamped_position(tr.translation + offset, bounds, 0.6);
    at.y = tr.translation.y + 1.68;
    let face = (tr.translation - at).with_y(0.).normalize_or(Vec3::NEG_Z);
    *camera = Transform::from_translation(at).looking_to(face, Vec3::Y);
}
/// Same acceleration and steering/flight authority as the live fleet's
/// drive.rs, with a planar transform instead of a planetary tangent step.
/// No planetary collisions, energy charge, or snow-receipt effects here.
fn move_vehicle(
    v: &mut TestFieldVehicle,
    tr: &mut Transform,
    p: &VehicleProfile,
    cfg: &FleetProfiles,
    b: [f32; 4],
    input: FleetInput,
) -> bool {
    let dt = if input.dt_s.is_finite() {
        input.dt_s.clamp(0., 0.1)
    } else {
        0.
    };
    if dt <= 0. || !input.enabled {
        return false;
    }
    v.remember(tr);
    let drive = axis(input.drive);
    let steer = axis(input.steer);
    let climb = axis(input.climb);
    let n = (dt / 0.025).ceil().max(1.) as usize;
    let h = dt / n as f32;
    let mut edge = false;
    for _ in 0..n {
        let desired = drive * p.travel_speed_m_s as f32;
        let accel = p.acceleration_m_s2 as f32 * h;
        v.speed += (desired - v.speed).clamp(-accel, accel);
        if p.climb_m_s > 0. {
            let min = cfg.min_flight_speed_m_s as f32;
            let can_climb = if v.tier == 1 && v.speed < min {
                if drive <= 0. { -1. } else { climb.min(0.) }
            } else {
                climb
            };
            v.altitude = (v.altitude + can_climb * p.climb_m_s as f32 * h)
                .clamp(0., p.max_altitude_m as f32);
        }
        let authority = if v.tier >= 3 || v.altitude > 0. {
            1.
        } else {
            (v.speed / 4.).clamp(-1., 1.)
        };
        // Local -Z forward: positive D turns right, negative A turns left.
        tr.rotation = (Quat::from_rotation_y(-steer * p.turn_rad_s as f32 * h * authority)
            * tr.rotation)
            .normalize();
        let forward = (tr.rotation * Vec3::NEG_Z)
            .with_y(0.)
            .normalize_or(Vec3::NEG_Z);
        let mut next = tr.translation + forward * v.speed * h;
        next.y = v.home.map_or(tr.translation.y, |home| home.translation.y) + v.altitude;
        let clamped = clamped_position(next, b, footprint(p));
        if (next - clamped).length_squared() > 1e-8 {
            v.speed = 0.;
            edge = true;
        } else if v.tier != 1 || v.altitude <= 0. {
            v.distance += v.speed * h;
        }
        tr.translation = clamped;
        v.steer = steer;
        if matches!(v.tier, 1 | 3 | 4) {
            let load = v.speed.abs() / p.motion_reference_m_s() as f32;
            let angular = if v.tier == 4 {
                p.turn_rad_s as f32 * (1. + load)
            } else {
                -std::f32::consts::TAU * p.turn_rad_s as f32 * (1. + load)
            };
            v.rotor = (v.rotor + h * angular).rem_euclid(std::f32::consts::TAU);
        }
    }
    edge
}
/// Run once in the existing testfield controls. With root Query's own
/// Without<FieldCamera> filter, the original single camera continues to work.
/// No `Commands`, no scene loading/spawning, no proxy vehicle.
pub fn tick<F: QueryFilter>(
    fleet: &mut TestFieldFleet,
    vehicles: &mut Query<(Entity, &mut Transform, &mut TestFieldVehicle), F>,
    camera: &mut Transform,
    input: FleetInput,
) -> FleetFrame {
    let mut result = FleetFrame::default();
    for (_, tr, mut v) in vehicles.iter_mut() {
        v.remember(&tr);
    }
    if input.return_home {
        let old = fleet.active.take();
        for (e, mut tr, mut v) in vehicles.iter_mut() {
            v.reset(&mut tr);
            if Some(e) == old {
                exit_camera(camera, &tr, &fleet.catalog.tiers[v.tier], fleet.bounds);
            }
        }
        fleet.speed = 0.;
        fleet.altitude = 0.;
        fleet.name.clear();
        fleet.message = "Fahrzeugreihe zurückgestellt".into();
        result.exited = old.is_some();
        result.camera_owned = old.is_some();
        return result;
    }
    if input.leave_for_teleport {
        if let Some(id) = fleet.active.take() {
            if let Ok((_, mut tr, mut v)) = vehicles.get_mut(id) {
                if v.altitude > 0. {
                    v.reset(&mut tr);
                } else {
                    v.speed = 0.;
                    v.steer = 0.;
                    v.driving = false;
                }
            }
            fleet.name.clear();
            fleet.speed = 0.;
            fleet.altitude = 0.;
            result.exited = true;
        }
        return result;
    }
    if let Some(id) = fleet.active {
        if let Ok((_, mut tr, mut v)) = vehicles.get_mut(id) {
            let p = &fleet.catalog.tiers[v.tier];
            if input.interact && input.enabled {
                if v.altitude > 0.05 {
                    fleet.message = "Vor dem Ausstieg landen".into();
                } else {
                    v.speed = 0.;
                    v.steer = 0.;
                    v.driving = false;
                    fleet.active = None;
                    fleet.name.clear();
                    fleet.speed = 0.;
                    fleet.altitude = 0.;
                    fleet.message = "Ausgestiegen".into();
                    exit_camera(camera, &tr, p, fleet.bounds);
                    return FleetFrame {
                        camera_owned: true,
                        exited: true,
                        ..default()
                    };
                }
            }
            let edge = move_vehicle(&mut v, &mut tr, p, &fleet.catalog, fleet.bounds, input);
            if edge {
                fleet.message = "Testfeldgrenze erreicht – wenden".into();
            } else if input.enabled
                && input.drive != 0.
                && fleet.message != "Vor dem Ausstieg landen"
            {
                fleet.message.clear();
            }
            if input.enabled && input.camera_delta.is_finite() {
                fleet.yaw = (fleet.yaw - input.camera_delta.x * 0.003 + std::f32::consts::PI)
                    .rem_euclid(std::f32::consts::TAU)
                    - std::f32::consts::PI;
                fleet.pitch = (fleet.pitch - input.camera_delta.y * 0.003).clamp(-0.15, 1.1);
            }
            fleet.name = p.name.clone();
            fleet.speed = v.speed;
            fleet.altitude = v.altitude;
            chase_camera(camera, &tr, p, fleet.yaw, fleet.pitch);
            return FleetFrame {
                camera_owned: true,
                active: true,
                ..default()
            };
        }
        fleet.active = None;
        fleet.message = "Fahrzeug nicht mehr verfügbar".into();
        result.exited = true;
    }
    if !input.interact || !input.enabled {
        return result;
    }
    let from = camera.translation;
    let nearest = vehicles
        .iter_mut()
        .filter_map(|(e, tr, v)| {
            let p = &fleet.catalog.tiers[v.tier];
            let d = (tr.translation - from).with_y(0.).length();
            let dist_y = (from.y - (tr.translation.y + 1.2)).abs();
            (v.altitude <= 0.05
                && dist_y < 3.
                && d <= fleet.catalog.entry_radius_m as f32 + footprint(p))
            .then_some((e, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((id, _)) = nearest {
        if let Ok((_, tr, mut v)) = vehicles.get_mut(id) {
            v.driving = true;
            v.speed = 0.;
            v.steer = 0.;
            fleet.active = Some(id);
            fleet.yaw = 0.;
            fleet.pitch = 0.22;
            let p = &fleet.catalog.tiers[v.tier];
            fleet.name = p.name.clone();
            fleet.speed = 0.;
            fleet.altitude = v.altitude;
            fleet.message.clear();
            chase_camera(camera, &tr, p, fleet.yaw, fleet.pitch);
            return FleetFrame {
                camera_owned: true,
                active: true,
                entered: true,
                exited: false,
            };
        }
    }
    fleet.message = "Kein Fahrzeug in Einstiegsreichweite".into();
    result
}
/// Actual authored local joint names from the production Waldflotte, animated
/// only within their existing row roots. Preserve each node's initial local
/// rotation, so reset restores the exact authored shape.
pub fn animate_joints(
    fleet: Res<TestFieldFleet>,
    roots: Query<(Entity, &TestFieldVehicle)>,
    children: Query<&Children>,
    mut joints: Query<(&Name, &mut Transform), Without<TestFieldVehicle>>,
    mut originals: Local<BTreeMap<Entity, Quat>>,
) {
    for (root, v) in &roots {
        let p = &fleet.catalog.tiers[v.tier];
        for e in children.iter_descendants(root) {
            let Ok((name, mut tr)) = joints.get_mut(e) else {
                continue;
            };
            let name = name.as_str();
            let rot = match name {
                "Joint_Steer_FL" | "Joint_Steer_FR" | "Joint_Steer_N" => {
                    let steer = if v.tier == 1 && v.altitude > 0. {
                        0.
                    } else {
                        v.steer
                    };
                    let curve = steer * p.turn_rad_s as f32
                        / v.speed.abs().max(p.motion_reference_m_s() as f32);
                    let angle =
                        (p.wheel_base_m as f32 * curve).atan2(1. - tr.translation.x * curve);
                    Quat::from_rotation_y(-angle.clamp(-0.42, 0.42))
                }
                w if w.starts_with("Joint_Wheel_") && p.wheel_radius_m > 0. => {
                    Quat::from_rotation_x(
                        (-v.distance / p.wheel_radius_m as f32).rem_euclid(std::f32::consts::TAU),
                    )
                }
                "Joint_Propeller" => Quat::from_rotation_z(v.rotor),
                "Joint_Halo" => Quat::from_rotation_y(v.rotor),
                "Joint_Gauge_Speed" => Quat::from_rotation_z(
                    -v.speed.abs() / p.travel_speed_m_s as f32 * std::f32::consts::TAU * 0.75,
                ),
                "Joint_Gauge_Height" if p.max_altitude_m > 0. => Quat::from_rotation_z(
                    -v.altitude / p.max_altitude_m as f32 * std::f32::consts::TAU * 0.75,
                ),
                _ => continue,
            };
            let initial = *originals.entry(e).or_insert(tr.rotation);
            let rotation = initial * rot;
            if tr.rotation != rotation {
                tr.rotation = rotation;
            }
        }
    }
    originals.retain(|e, _| joints.get(*e).is_ok());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_profiles_move_five_original_catalog_types_and_plane_takes_off() {
        let cfg = FleetProfiles::from_toml(include_str!("../../assets/balancing.toml")).unwrap();
        let paths = [
            "models/waldflotte/front/gelaendewagen_lod0.glb",
            "models/waldflotte/front/buschflugzeug_lod0.glb",
            "models/waldflotte/front/unimog_lod0.glb",
            "models/waldflotte/front/hovercraft_lod0.glb",
            "models/waldflotte/ufo/ufo_lod0.glb",
        ];
        for (i, path) in paths.into_iter().enumerate() {
            let mut v = TestFieldVehicle::from_path(path).unwrap();
            let home = Transform::from_xyz(0., 0.1, 100.);
            let mut tr = home;
            for _ in 0..40 {
                move_vehicle(
                    &mut v,
                    &mut tr,
                    &cfg.tiers[i],
                    &cfg,
                    [-1000., 1000., -1000., 1000.],
                    FleetInput {
                        dt_s: 0.1,
                        enabled: true,
                        drive: 1.,
                        climb: 1.,
                        ..default()
                    },
                );
            }
            assert!(tr.translation.z < home.translation.z);
            assert!(v.speed > 0.);
            if matches!(i, 1 | 4) {
                assert!(v.altitude > 1.);
                assert!(tr.translation.y > home.translation.y + 1.);
            } else {
                assert_eq!(v.altitude, 0.);
            }
            v.reset(&mut tr);
            assert_eq!(tr, home);
            assert_eq!(v.speed, 0.);
            assert_eq!(v.altitude, 0.);
        }
        assert!(TestFieldVehicle::from_path("models/e226/g_klasse_lod0.glb").is_none());
    }
}
