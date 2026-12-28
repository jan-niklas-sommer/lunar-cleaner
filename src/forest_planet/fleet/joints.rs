//! Local poses for the authored Waldflotte joints. No movement, collision or
//! heating state is derived from these transforms.
use super::*;
use std::f64::consts::TAU;

#[derive(Default)]
pub(super) struct Motion {
    tier: Option<usize>,
    last_m: f64,
    ground_m: f64,
    rotor: f64,
}

impl Motion {
    fn sample(&mut self, f: &Fleet, i: usize, dt: f64) {
        let p = &f.profiles.tiers[i];
        if self.tier != Some(i) {
            *self = Self {
                tier: Some(i),
                last_m: f.spin,
                ..default()
            };
        }
        // Keep the parked wheel phase in flight. Changing LOD must not reset
        // an airborne wheel or apply the flight distance on touchdown.
        if i != PLANE || f.altitude <= 0. {
            self.ground_m += f.spin - self.last_m;
        }
        self.last_m = f.spin;
        if f.driven && f.garage.battery[i] > 0. {
            let load = f.speed.abs() / p.motion_reference_m_s();
            let angular = match i {
                PLANE | HOVER => -TAU * p.turn_rad_s * (1. + load),
                UFO => p.turn_rad_s * (1. + load),
                _ => 0.,
            };
            self.rotor = (self.rotor + dt * angular).rem_euclid(TAU);
        }
    }
}

fn steering(p: &VehicleProfile, steer: f64, speed: f64, x: f32) -> Quat {
    // Ackermann geometry. Body clearance of the authored wheel arches is
    // checked through ±0.42 rad by art/pruefen.py. This limit only restricts
    // the visual joint, never the driving model.
    let curvature = steer * p.turn_rad_s / speed.abs().max(p.motion_reference_m_s());
    let angle = (p.wheel_base_m * curvature).atan2(1. - x as f64 * curvature);
    Quat::from_rotation_y(-angle.clamp(-0.42, 0.42) as f32)
}

fn needle(fraction: f64) -> Quat {
    // Dial arc and zero point of the original meshkit instruments.
    Quat::from_rotation_z(((0.5 - fraction.clamp(0., 1.)) * 0.75 * TAU) as f32)
}

/// Solve in the chassis frame, after suspension, flight bank and terrain
/// alignment. The roof heads look down their local -Z axes. The belly head
/// is built pointing down (-Y), so its elevation is measured from the nadir.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Head {
    pub yaw: f32,
    pub pitch: f32,
}
impl Head {
    pub(super) fn solve(
        p: &VehicleProfile,
        root: &Transform,
        target: Vec3,
        lateral: f64,
        altitude: f64,
    ) -> Self {
        let local = root.rotation.inverse() * (target - root.translation) / root.scale;
        let delta = local - Vec3::new(0., p.aux_y_m as f32, p.aux_z_m as f32);
        let horizontal = delta.x.hypot(delta.z);
        let pan_limit = p.aux_yaw_limit_deg.to_radians() as f32;
        let tilt_limit = p.aux_pitch_limit_deg.to_radians() as f32;
        let belly = p.id == "cessna";
        // At the downward singularity use the driver's last heading. A
        // submillimetre rounding error must not spin the mounting by 180°.
        let vertical =
            belly && (altitude <= 0. || horizontal <= delta.length() * f32::EPSILON.sqrt());
        let yaw = if vertical {
            -(lateral as f32)
        } else {
            (-delta.x).atan2(-delta.z)
        };
        let pitch = if vertical {
            0.
        } else if belly {
            horizontal.atan2(-delta.y).clamp(0., tilt_limit)
        } else {
            delta.y.atan2(horizontal).clamp(-tilt_limit, 0.)
        };
        Self {
            yaw: yaw.clamp(-pan_limit, pan_limit),
            pitch,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn animate(
    f: Res<Fleet>,
    time: Res<Time>,
    mut motion: Local<Motion>,
    pilot: Res<Pilot>,
    world: Res<WorldView>,
    play: Res<GlobePlay>,
    roots: Query<(Entity, &Transform), With<Rig>>,
    children: Query<&Children>,
    mut joints: Query<(&Name, &mut Transform), Without<Rig>>,
) {
    let Some(i) = f.index else {
        *motion = Motion::default();
        return;
    };
    let p = &f.profiles.tiers[i];
    motion.sample(&f, i, time.delta_secs_f64());
    let steer = if f.driven { f.steer.clamp(-1., 1.) } else { 0. };
    let steering_input = if i == PLANE && f.altitude > 0. {
        0.
    } else {
        steer
    };
    let speed = f.speed.abs() / p.travel_speed_m_s;
    let heating = f.work.active && !f.work.contacts.is_empty();
    let load = if f.driven {
        (p.drive_kw * speed + if f.work.active { p.heat_kw } else { 0. }) / (p.drive_kw + p.heat_kw)
    } else {
        0.
    };
    let axis = match i {
        0 => Vec3::new(0., 0.50, 0.78).normalize(),
        PLANE => Vec3::Z,
        _ => Vec3::new(0., 0.48, 0.88).normalize(),
    };
    // Only traverse the active rig. Other imported scenes can contain joints
    // with the exact same names, and the rig itself owns terrain alignment.
    for (root, pose) in &roots {
        let head = if p.can_heat() && p.aim_m > 0. {
            let at = f.work.target(p, f.dir, f.heading);
            let target = pilot
                .frame
                .body_to_local(drive::surface(&world, &play.frost, at))
                .as_vec3();
            Head::solve(p, pose, target, f.work.lateral, f.altitude)
        } else {
            Head::default()
        };
        let nose_radius = if i == PLANE {
            children.iter_descendants(root).find_map(|e| {
                let (name, tr) = joints.get(e).ok()?;
                (name.as_str() == "Joint_Steer_N").then_some(tr.translation.y as f64)
            })
        } else {
            None
        };
        for entity in children.iter_descendants(root) {
            let Ok((name, mut tr)) = joints.get_mut(entity) else {
                continue;
            };
            let rotation = match name.as_str() {
                "Joint_Steer_FL" | "Joint_Steer_FR" | "Joint_Steer_N" => {
                    steering(p, steering_input, f.speed, tr.translation.x)
                }
                wheel if wheel.starts_with("Joint_Wheel_") => {
                    let radius = if wheel == "Joint_Wheel_N" {
                        // This hub sits at a different height to the main axle.
                        let Some(r) = nose_radius else { continue };
                        r
                    } else {
                        p.wheel_radius_m
                    };
                    if radius <= 0. {
                        continue;
                    }
                    Quat::from_rotation_x((-motion.ground_m / radius % TAU) as f32)
                }
                "Joint_HeatYaw" => Quat::from_rotation_y(head.yaw),
                "Joint_HeatPitch" => Quat::from_rotation_x(head.pitch),
                "Joint_Propeller" => Quat::from_rotation_z(motion.rotor as f32),
                "Joint_Halo" => Quat::from_rotation_y(motion.rotor as f32),
                "Joint_Control" => {
                    Quat::from_axis_angle(axis, -steer as f32 * std::f32::consts::FRAC_PI_3)
                }
                "Joint_Gauge_Speed" => needle(speed),
                "Joint_Gauge_Load" => needle(load),
                "Joint_Gauge_Height" if p.max_altitude_m > 0. => {
                    needle(f.altitude / p.max_altitude_m)
                }
                "Joint_Gauge_Energy" => needle(f.garage.battery[i] / p.capacity_kwh),
                "Joint_Gauge_Work" => needle(if heating { 1. } else { 0. }),
                _ => continue,
            };
            if tr.rotation != rotation {
                tr.rotation = rotation;
            }
        }
    }
}
