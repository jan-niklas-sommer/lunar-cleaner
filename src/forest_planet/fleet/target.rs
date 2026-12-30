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
        Self::from_pose(p, frame, f.pose(view, frame, frost, 0.))
    }
    pub fn from_pose(p: &VehicleProfile, frame: LocalFrame, root: Transform) -> Self {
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
    pub fn at(self, shot: Shot, dir: DVec3, heading: DVec3, radius_m:f64) -> Self {
        // Use the accepted substep instead of projecting all pulses onto
        // the final seat position of a long frame.
        let rot = DQuat::from_rotation_arc(dir, shot.dir);
        let turn = DQuat::from_rotation_arc(tangent(rot * heading, shot.dir), shot.heading);
        let r = turn * rot;
        let shift = |point| shot.dir * radius_m + r * (point - dir * radius_m);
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
    pub ground_ready: bool,
    pub site: Option<crate::global_object_frost::ObjectFrostSite>,
    pub preferred_object: Option<crate::global_decor_stream::DecorId>,
    pub scan_in: f64,
    pub yaw: f64,
    pub pitch: f64,
    pub sweeping: bool,
    pub object_cursor: usize,
    velocity: bevy::math::DVec2,
    // Points occluded by a nearer wall, roof edge or tree are reconsidered
    // after moving. They must not starve nearby exposed patches.
    rejected: Vec<DVec3>,
    last_origin: Option<DVec3>,
}

impl Tracker {
    fn error(&self, yaw: f64, pitch: f64) -> bevy::math::DVec2 {
        bevy::math::DVec2::new(wrap_yaw(self.yaw - yaw), self.pitch - pitch)
    }

    pub fn advance(&mut self, yaw: &mut f64, pitch: &mut f64, cfg: &FleetProfiles, dt: f64) {
        if dt <= 0. {
            return;
        }
        self.scan_in -= dt;
        // Exact critically damped step in the two-axis error plane. Limit the
        // spring's extension (rather than clipping each angle independently)
        // so diagonals, small corrections and the +/-pi seam feel identical.
        let omega = 2. / cfg.auto_smooth_s;
        let decay = (-omega * dt).exp();
        if self.goal.is_none() {
            // A lost target must not pull the head any further. Coast only
            // as far as the existing angular momentum takes it, then park.
            let step = self.velocity * ((1. - decay) / omega);
            self.velocity *= decay;
            *yaw = wrap_yaw(*yaw + step.x);
            *pitch += step.y;
            self.yaw = *yaw;
            self.pitch = *pitch;
            return;
        }
        let mut delta = self.error(*yaw, *pitch);
        if delta.x * self.velocity.x < 0.
            && delta.x.abs()
                > std::f64::consts::PI
                    - (self.velocity.x.abs() / omega).min(std::f64::consts::FRAC_PI_2)
        {
            // An almost directly aft target can straddle the seam as we drive.
            // Keep the ongoing turn until reversing really is the shorter way.
            delta.x -= TAU * delta.x.signum();
        }
        let offset = delta.clamp_length_max(2. * cfg.auto_slew_rad_s / omega);
        let change = (self.velocity - omega * offset) * dt;
        let step = (offset + (change - offset) * decay).clamp_length_max(cfg.auto_slew_rad_s * dt);
        self.velocity =
            ((self.velocity - omega * change) * decay).clamp_length_max(cfg.auto_slew_rad_s);
        *yaw = wrap_yaw(*yaw + step.x);
        *pitch += step.y;
    }

    pub fn can_emit(&self, shot: Shot, cfg: &FleetProfiles) -> bool {
        self.goal.is_some()
            && self.error(shot.yaw, shot.pitch).length() <= cfg.auto_spray_deg.to_radians()
    }
    pub fn follow(&mut self, head: Mount, at: DVec3, heading: DVec3) {
        if let Some(point) = self.goal {
            let v = point - head.pivot;
            self.yaw = v.dot(heading.cross(at)).atan2(v.dot(heading));
            self.pitch = v.dot(at).atan2(v.reject_from_normalized(at).length());
        }
    }
    pub fn finish(&mut self, cfg: &FleetProfiles) {
        self.goal = None;
        self.site = None;
        self.building = false;
        self.scan_in = cfg.auto_dwell_s;
        // Keep the last commanded direction. The spring brakes naturally
        // while the sensor scans, with no unsolicited return or idle spin.
    }
    pub fn reject(&mut self, cfg: &FleetProfiles) {
        if let Some(goal) = self.goal {
            if self.rejected.len() == 64 {
                self.rejected.remove(0);
            }
            self.rejected.push(goal);
            self.finish(cfg);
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
            self.object_cursor = 0;
        }
        self.scan_in = cfg.auto_scan_s;
    }
    pub fn select(
        &mut self,
        goal: Option<DVec3>,
        site: Option<crate::global_object_frost::ObjectFrostSite>,
        head: Mount,
        shot: Shot,
    ) {
        self.goal = goal;
        self.site = site;
        self.building =
            site.is_some_and(|s| matches!(s.id, crate::global_decor_stream::DecorId::Building(_)));
        self.ground_ready = site.is_none();
        if let Some(site) = site {
            self.preferred_object = Some(site.id);
        }
        self.sweeping = goal.is_none();
        if self.sweeping {
            self.yaw = shot.yaw;
            self.pitch = shot.pitch;
        }
        self.follow(head, shot.dir, shot.heading);
    }
    pub fn aligned(&self, shot: Shot) -> bool {
        // Only reject a blocked line once the sight actually settled on it.
        self.goal.is_some() && self.error(shot.yaw, shot.pitch).length() < 0.001
    }
    /// Clear the nearest reachable ring before the distant lane. Within
    /// a ring the next sector is chosen by shortest angular distance.
    pub fn ground(
        &self,
        p: &VehicleProfile,
        head: Mount,
        shot: Shot,
        mut snowy: impl FnMut(DVec3) -> Option<DVec3>,
    ) -> Option<DVec3> {
        let r = p.width_m * 0.5;
        let n = (TAU * p.aim_m / r).ceil().clamp(4., 96.) as i32;
        let start = r.min(p.aim_m);
        let steps = ((p.aim_m - start) / r).ceil().min(64.) as usize;
        let sector = TAU / f64::from(n);
        let nearest = (shot.yaw / sector).round() as i32;
        let side = if shot.yaw >= f64::from(nearest) * sector {
            1
        } else {
            -1
        };
        for j in 0..=steps {
            let d = (start + j as f64 * r).min(p.aim_m);
            for sweep in 0..n {
                let offset = if sweep % 2 == 0 {
                    -(sweep / 2)
                } else {
                    (sweep + 1) / 2
                };
                let k = (nearest + side * offset).rem_euclid(n);
                let angle = wrap_yaw(sector * f64::from(k));
                let dir = bearing(shot.dir, shot.heading, angle);
                let along = step_dir(
                    head.pivot.normalize(),
                    tangent(dir, head.pivot.normalize()),
                    d,
                );
                let Some(q) = snowy(along) else { continue };
                if !self.skip(q, p) && head.within(p, q) {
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

    fn profiles() -> FleetProfiles {
        FleetProfiles::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets")).unwrap()
    }

    #[test]
    fn auto_clears_nearest_ring_before_distant_lane_then_parks() {
        let cfg = profiles();
        for p in &cfg.tiers[2..=HOVER] {
            let at = DVec3::Y;
            let forward = DVec3::NEG_Z;
            let head = Mount {
                pivot: at * (RADIUS + p.aux_y_m),
                front: at * RADIUS,
                forward,
                up: at,
            };
            let mut shot = Shot {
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
            let near = t
                .ground(p, head, shot, |d| {
                    let side = d.x.abs() > d.z.abs() && d.x.abs() * RADIUS < p.width_m;
                    let distant = -d.z * RADIUS > p.width_m;
                    (side || distant).then_some(d * RADIUS)
                })
                .unwrap();
            assert!(near.x.abs() > near.z.abs());
            for side in [-1., 1.] {
                shot.yaw = side * 0.72;
                let found = t
                    .ground(p, head, shot, |d| {
                        (d.z.abs() < d.x.abs() * 0.25).then_some(d * RADIUS)
                    })
                    .expect("seitlich erreichbarer Schnee");
                t.select(Some(found), None, head, shot);
                assert!(side * t.yaw > 1.3);
                assert!(!t.can_emit(shot, &cfg));
                for _ in 0..240 {
                    t.advance(&mut shot.yaw, &mut shot.pitch, &cfg, 1. / 60.);
                }
                assert!(t.can_emit(shot, &cfg));
                assert!(t.aligned(shot) && shot.pitch < 0.);
            }
            t.finish(&cfg);
            assert!(!t.can_emit(shot, &cfg));
            assert_eq!(t.scan_in, cfg.auto_dwell_s);
            assert!(t.ground(p, head, shot, |_| None).is_none());
            t.select(None, None, head, shot);
            let start = shot.yaw;
            for _ in 0..600 {
                t.advance(&mut shot.yaw, &mut shot.pitch, &cfg, 1. / 60.);
            }
            assert!(wrap_yaw(shot.yaw - start).abs() < 0.001);
        }
    }

    #[test]
    fn long_slew_eases_at_both_ends_and_crosses_the_seam_by_the_short_arc() {
        let cfg = profiles();
        for hz in [30, 60, 144] {
            let mut t = Tracker::default();
            t.goal = Some(DVec3::Y);
            t.yaw = 155_f64.to_radians();
            t.pitch = 47_f64.to_radians();
            let mut yaw = 0.;
            let mut pitch = 0.;
            let dt = 1. / f64::from(hz);
            let mut peak = 0_f64;
            let mut initial = 0.;
            let mut final_speed = 0.;
            for k in 0..(hz * 5) {
                let (y0, p0) = (yaw, pitch);
                t.advance(&mut yaw, &mut pitch, &cfg, dt);
                let speed = wrap_yaw(yaw - y0).hypot(pitch - p0) / dt;
                if k == 0 {
                    initial = speed;
                }
                final_speed = speed;
                peak = peak.max(speed);
                assert!(yaw >= y0 - 1e-10 && pitch >= p0 - 1e-10);
                assert!(yaw <= t.yaw + 1e-9 && pitch <= t.pitch + 1e-9);
                assert!(speed <= cfg.auto_slew_rad_s + 1e-8);
            }
            assert!(peak > cfg.auto_slew_rad_s * 0.8 && initial < peak * 0.25);
            assert!(final_speed < peak * 0.001);
            assert!((yaw - t.yaw).abs() < 0.001);
            let mut t = Tracker::default();
            t.goal = Some(DVec3::Y);
            t.yaw = (-179_f64).to_radians();
            yaw = 179_f64.to_radians();
            pitch = 0.;
            let mut travelled = 0.;
            for _ in 0..(hz * 2) {
                let before = yaw;
                t.advance(&mut yaw, &mut pitch, &cfg, dt);
                travelled += wrap_yaw(yaw - before).abs();
            }
            assert!((travelled - PI / 90.).abs() < 1e-5);
        }
    }

    #[test]
    fn losing_a_distant_target_brakes_instead_of_finishing_a_blind_turn() {
        let cfg = profiles();
        let mut t = Tracker::default();
        t.goal = Some(DVec3::Y);
        t.yaw = 2.8;
        let (mut yaw, mut pitch) = (0., 0.);
        for _ in 0..30 {
            t.advance(&mut yaw, &mut pitch, &cfg, 1. / 60.);
        }
        let start = yaw;
        t.finish(&cfg);
        for _ in 0..240 {
            t.advance(&mut yaw, &mut pitch, &cfg, 1. / 60.);
        }
        assert!(yaw > start && yaw - start <= cfg.auto_slew_rad_s * cfg.auto_smooth_s / 2. + 1e-8);
        assert!(t.velocity.length() < 1e-8);
    }

    #[test]
    fn changing_goal_does_not_reverse_the_turret_in_one_frame() {
        let cfg = profiles();
        let mut t = Tracker::default();
        t.goal = Some(DVec3::Y);
        t.yaw = 2.2;
        let (mut yaw, mut pitch) = (0., 0.);
        for _ in 0..42 {
            t.advance(&mut yaw, &mut pitch, &cfg, 1. / 60.);
        }
        let start = yaw;
        t.yaw = -1.;
        t.advance(&mut yaw, &mut pitch, &cfg, 1. / 60.);
        assert!(yaw > start);
        for _ in 0..180 {
            t.advance(&mut yaw, &mut pitch, &cfg, 1. / 60.);
        }
        assert!((yaw - t.yaw).abs() < 0.001);
    }
}
