//! Roof mount basis, operator / automatic bearings and ground search.
//! Search points are hints only. The live ray determines the first contact.
use super::*;
use std::f64::consts::TAU;

pub(super) fn bearing(up: DVec3, forward: DVec3, yaw: f64) -> DVec3 {
    let (s, c) = yaw.sin_cos();
    forward * c + forward.cross(up) * s
}
pub(super) fn rest_pitch(p: &VehicleProfile) -> f64 {
    -p.aux_y_m.atan2(p.camera_m)
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Mount {
    pub pivot: DVec3,
    pub front: DVec3,
    pub(super) forward: DVec3,
    pub(super) up: DVec3,
}
impl Mount {
    pub fn new(f: &Fleet, view: &WorldView, frame: LocalFrame, frost: &FrostSurface) -> Self {
        let p = &f.profiles.tiers[f.index.unwrap()];
        let root = f.pose(view, frame, frost, 0.);
        let at = |y: f64, z: f64| {
            frame.local_to_body(
                root.transform_point(Vec3::new(0., y as f32, z as f32))
                    .as_dvec3(),
            )
        };
        let vector = |v: Vec3| {
            (frame.local_to_body((root.rotation * v).as_dvec3()) - frame.origin_body()).normalize()
        };
        Self {
            pivot: at(p.aux_y_m, p.aux_z_m),
            front: at(p.front_y_m, p.front_z_m),
            forward: vector(Vec3::NEG_Z),
            up: vector(Vec3::Y),
        }
    }
    pub fn at(self, shot: Shot, dir: DVec3, heading: DVec3) -> Self {
        // Use the accepted substep instead of projecting all pulses onto
        // the final seat position of a long frame.
        let rot = DQuat::from_rotation_arc(dir, shot.dir);
        let turn = DQuat::from_rotation_arc(tangent(rot * heading, shot.dir), shot.heading);
        let r = turn * rot;
        let shift = |point| shot.dir * RADIUS + r * (point - dir * RADIUS);
        Self {
            pivot: shift(self.pivot),
            front: shift(self.front),
            up: r * self.up,
            forward: r * self.forward,
        }
    }
    fn angles(self, v: DVec3) -> (f64, f64) {
        (
            v.dot(self.forward.cross(self.up))
                .atan2(v.dot(self.forward)),
            v.dot(self.up).clamp(-1., 1.).asin(),
        )
    }
    pub fn axis(self, p: &VehicleProfile, shot: Shot) -> DVec3 {
        let view = bearing(shot.dir, shot.heading, shot.yaw) * shot.pitch.cos()
            + shot.dir * shot.pitch.sin();
        let (az, el) = self.angles(view);
        let limit = p.aux_yaw_limit_deg.to_radians();
        let az = az.clamp(-limit, limit);
        let el = el.clamp(-p.depression_limit(az), p.aux_rise_limit_deg.to_radians());
        (bearing(self.up, self.forward, az) * el.cos() + self.up * el.sin()).normalize()
    }
    pub fn within(self, p: &VehicleProfile, point: DVec3) -> bool {
        let d = point - self.pivot;
        if d.length_squared() > p.aim_m.powi(2) || d.length_squared() <= p.front_y_m.powi(2) {
            return false;
        }
        let (yaw, pitch) = self.angles(d.normalize());
        yaw.abs() <= p.aux_yaw_limit_deg.to_radians()
            && pitch >= -p.depression_limit(yaw)
            && pitch <= p.aux_rise_limit_deg.to_radians()
    }
}

#[derive(Debug, Default)]
pub(super) struct Tracker {
    pub camera_clearance: Option<f64>,
    pub goal: Option<DVec3>,
    pub building: bool,
    pub scan_in: f64,
    pub yaw: f64,
    pub pitch: f64,
    pub sweeping: bool,
    pub cursor: usize,
    pub house_cursor: usize,
    // Points occluded by a nearer wall, roof edge or tree are reconsidered
    // after moving. They must not starve nearby exposed patches.
    rejected: Vec<DVec3>,
    last_origin: Option<DVec3>,
}

impl Tracker {
    pub fn advance(&mut self, yaw: &mut f64, pitch: &mut f64, cfg: &FleetProfiles, dt: f64) {
        self.scan_in -= dt;
        let slew = cfg.auto_slew_rad_s * dt;
        if self.sweeping {
            self.yaw = wrap_yaw(self.yaw + slew);
        }
        let delta = wrap_yaw(self.yaw - *yaw);
        *yaw = wrap_yaw(*yaw + delta.clamp(-slew, slew));
        *pitch += (self.pitch - *pitch).clamp(-slew, slew);
    }
    pub fn follow(&mut self, head: Mount, at: DVec3, heading: DVec3) {
        if let Some(point) = self.goal {
            let v = point - head.pivot;
            self.yaw = v.dot(heading.cross(at)).atan2(v.dot(heading));
            self.pitch = v.dot(at).atan2(v.reject_from_normalized(at).length());
        }
    }
    pub fn reject(&mut self) {
        if let Some(goal) = self.goal.take() {
            if self.rejected.len() == 64 {
                self.rejected.remove(0);
            }
            self.rejected.push(goal);
            self.scan_in = 0.;
        }
    }
    pub fn skip(&self, point: DVec3, p: &VehicleProfile) -> bool {
        self.rejected
            .iter()
            .any(|q| q.distance_squared(point) < (p.front_fan_m * 0.5).powi(2))
    }
    pub fn begin(&mut self, head: Mount, p: &VehicleProfile, cfg: &FleetProfiles) {
        if self
            .last_origin
            .is_none_or(|old| old.distance_squared(head.pivot) > p.front_fan_m.powi(2))
        {
            self.last_origin = Some(head.pivot);
            self.rejected.clear();
            self.house_cursor = 0;
        }
        self.scan_in = cfg.auto_scan_s;
    }
    pub fn select(
        &mut self,
        goal: Option<DVec3>,
        building: bool,
        head: Mount,
        shot: Shot,
        p: &VehicleProfile,
    ) {
        self.goal = goal;
        self.building = building;
        if goal.is_none() {
            if !self.sweeping {
                self.yaw = shot.yaw;
            }
            self.pitch = rest_pitch(p);
        }
        self.sweeping = goal.is_none();
        self.follow(head, shot.dir, shot.heading);
    }
    pub fn aligned(&self, shot: Shot) -> bool {
        // Round-off tolerance is well below the angular footprint of a pixel.
        wrap_yaw(self.yaw - shot.yaw).abs() < 0.001 && (self.pitch - shot.pitch).abs() < 0.001
    }
    /// Prefer the open travel lane, then advance sector by sector around
    /// the vehicle. Radial and angular sampling both follow the real swath.
    pub fn ground(
        &mut self,
        p: &VehicleProfile,
        head: Mount,
        shot: Shot,
        mut snowy: impl FnMut(DVec3) -> Option<DVec3>,
    ) -> Option<DVec3> {
        let r = p.width_m * 0.5;
        let n = (TAU * p.aim_m / r).ceil().clamp(4., 96.) as usize;
        let start = (-p.front_z_m + p.front_lead_m + r * 0.5).min(p.aim_m);
        let steps = ((p.aim_m - start) / r).ceil().min(64.) as usize;
        for sweep in 0..n {
            let k = if sweep == 0 {
                0
            } else {
                1 + (self.cursor + sweep - 1) % (n - 1)
            };
            let angle = wrap_yaw(TAU * k as f64 / n as f64);
            let dir = bearing(shot.dir, shot.heading, angle);
            for j in 0..=steps {
                let d = (start + j as f64 * r).min(p.aim_m);
                let along = step_dir(
                    head.pivot.normalize(),
                    tangent(dir, head.pivot.normalize()),
                    d,
                );
                let Some(q) = snowy(along) else { continue };
                if !self.skip(q, p) && head.within(p, q) {
                    if k != 0 {
                        self.cursor = k - 1;
                    }
                    return Some(q);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn auto_prefers_snow_ahead_then_surroundings_and_keeps_turning_when_clear() {
        let cfg =
            FleetProfiles::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets")).unwrap();
        for p in &cfg.tiers[2..=HOVER] {
            let at = DVec3::Y;
            let forward = DVec3::NEG_Z;
            let head = Mount {
                pivot: at * (RADIUS + p.aux_y_m),
                front: at * RADIUS,
                forward,
                up: at,
            };
            let shot = Shot {
                dir: at,
                heading: forward,
                yaw: 0.,
                pitch: 0.,
            };
            let mut t = Tracker::default();
            let first = t
                .ground(p, head, shot, |d| Some(d * RADIUS))
                .expect("Spur voraus");
            assert!(first.z < 0. && first.x.abs() < 1e-8);
            for side in [-1., 1.] {
                let found = t
                    .ground(p, head, shot, |d| {
                        (side * d.x > 0. && d.z.abs() < d.x.abs() * 0.25).then_some(d * RADIUS)
                    })
                    .expect("seitlich erreichbarer Schnee");
                t.select(Some(found), false, head, shot, p);
                assert!(side * t.yaw > 1.3);
                let mut yaw = 0.;
                let mut pitch = 0.;
                t.advance(&mut yaw, &mut pitch, &cfg, PI / cfg.auto_slew_rad_s);
                assert!((yaw - t.yaw).abs() < 1e-8 && pitch < 0.);
            }
            assert!(t.ground(p, head, shot, |_| None).is_none());
            t.select(None, false, head, shot, p);
            let mut yaw = 0.;
            let mut pitch = 0.;
            let mut distance = 0.;
            for _ in 0..80 {
                let start = yaw;
                t.advance(
                    &mut yaw,
                    &mut pitch,
                    &cfg,
                    TAU / (80. * cfg.auto_slew_rad_s),
                );
                distance += wrap_yaw(yaw - start);
            }
            assert!((distance - TAU).abs() < 1e-8);
            t.yaw = (-179_f64).to_radians();
            t.sweeping = false;
            yaw = 179_f64.to_radians();
            t.advance(&mut yaw, &mut pitch, &cfg, 0.02);
            assert!((t.yaw - yaw).abs() < 1e-8);
        }
    }
}
