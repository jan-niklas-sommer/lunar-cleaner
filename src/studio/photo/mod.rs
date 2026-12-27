//! E183: local, reversible photo-camera transaction. No simulation/input ownership.
use bevy::{
    camera::{Exposure, Projection, visibility::RenderLayers},
    prelude::*,
};

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub transform: Transform,
    pub projection: Projection,
    pub exposure_ev100: f32,
    pub layers: RenderLayers,
    pub camera_active: bool,
    pub focus: Option<Entity>,
    pub hud_visible: bool,
    pub grid_visible: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub local_up: Vec3,
    pub radius_m: f32,
    pub rise_m: f32,
    pub descent_m: f32,
    pub min_fov_deg: f32,
    pub max_fov_deg: f32,
    pub max_ev_offset: f32,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            local_up: Vec3::Y,
            radius_m: 9.,
            rise_m: 5.,
            descent_m: 2.5,
            min_fov_deg: 28.,
            max_fov_deg: 76.,
            max_ev_offset: 2.,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub transform: Transform,
    pub fov_rad: f32,
    pub ev100: f32,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Intent {
    pub local_delta: Vec3,
    pub yaw_rad: f32,
    pub pitch_rad: f32,
    pub fov_delta_deg: f32,
    pub ev_delta: f32,
}
#[derive(Clone, Debug)]
pub struct PhotoSession {
    prior: Snapshot,
    limits: Limits,
    pose: Pose,
    pub show_controls: bool,
    pub show_grid: bool,
    revision: u64,
}
impl PhotoSession {
    pub fn begin(prior: Snapshot, mut limits: Limits) -> Result<Self, &'static str> {
        let Projection::Perspective(lens) = &prior.projection else {
            return Err("perspective camera required");
        };
        if !prior.transform.translation.is_finite()
            || !prior.transform.rotation.is_finite()
            || !prior.transform.scale.is_finite()
            || !prior.exposure_ev100.is_finite()
            || !lens.fov.is_finite()
            || !limits.local_up.is_finite()
            || limits.local_up.length_squared() < 1e-8
            || ![
                limits.radius_m,
                limits.rise_m,
                limits.descent_m,
                limits.min_fov_deg,
                limits.max_fov_deg,
                limits.max_ev_offset,
            ]
            .iter()
            .all(|v| v.is_finite() && *v > 0.)
            || limits.min_fov_deg >= limits.max_fov_deg
            || limits.max_fov_deg >= 160.
            || !prior.camera_active
        {
            return Err("invalid camera or limits");
        }
        limits.local_up = limits.local_up.normalize();
        let pose = Pose {
            transform: prior.transform,
            fov_rad: lens.fov.clamp(
                limits.min_fov_deg.to_radians(),
                limits.max_fov_deg.to_radians(),
            ),
            ev100: prior.exposure_ev100,
        };
        Ok(Self {
            prior,
            limits,
            pose,
            show_controls: true,
            show_grid: true,
            revision: 0,
        })
    }
    pub fn pose(&self) -> Pose {
        self.pose
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn entry(&self) -> &Snapshot {
        &self.prior
    }
    pub fn exit(self) -> Snapshot {
        self.prior
    }
    /// A finite intent is bounded to a local sphere and local vertical band. The
    /// caller additionally owns collision/terrain clearance; if it rejects a
    /// proposed translation, retain the previous position instead of teleporting.
    pub fn adjust(&mut self, input: Intent, clearance: impl FnOnce(Vec3) -> bool) -> bool {
        if !input.local_delta.is_finite()
            || ![
                input.yaw_rad,
                input.pitch_rad,
                input.fov_delta_deg,
                input.ev_delta,
            ]
            .iter()
            .all(|v| v.is_finite())
        {
            return false;
        }
        let old = self.pose;
        let up = self.limits.local_up;
        let yaw =
            Quat::from_axis_angle(up, input.yaw_rad.clamp(-0.2, 0.2)) * old.transform.rotation;
        let forward = yaw * Vec3::NEG_Z;
        let pitch = forward.dot(up).clamp(-1., 1.).asin();
        let target = (pitch + input.pitch_rad.clamp(-0.2, 0.2))
            .clamp(-80f32.to_radians(), 80f32.to_radians());
        let right = (yaw * Vec3::X).normalize_or_zero();
        let rot = (Quat::from_axis_angle(right, target - pitch) * yaw).normalize();
        let flat_forward =
            (rot * Vec3::NEG_Z - up * (rot * Vec3::NEG_Z).dot(up)).normalize_or_zero();
        let flat_right = flat_forward.cross(up).normalize_or_zero();
        let local = input.local_delta.clamp_length_max(0.75);
        let delta = flat_right * local.x + up * local.y + flat_forward * local.z;
        let origin = self.prior.transform.translation;
        let mut offset =
            (old.transform.translation + delta - origin).clamp_length_max(self.limits.radius_m);
        let height = offset.dot(up);
        offset += up * (height.clamp(-self.limits.descent_m, self.limits.rise_m) - height);
        let pos = origin + offset;
        self.pose.transform.rotation = rot;
        if clearance(pos) {
            self.pose.transform.translation = pos;
        }
        self.pose.fov_rad = (old.fov_rad + input.fov_delta_deg.to_radians()).clamp(
            self.limits.min_fov_deg.to_radians(),
            self.limits.max_fov_deg.to_radians(),
        );
        self.pose.ev100 = (old.ev100 + input.ev_delta).clamp(
            self.prior.exposure_ev100 - self.limits.max_ev_offset,
            self.prior.exposure_ev100 + self.limits.max_ev_offset,
        );
        if self.pose.transform != old.transform
            || self.pose.fov_rad != old.fov_rad
            || self.pose.ev100 != old.ev100
        {
            self.revision = self.revision.wrapping_add(1);
            true
        } else {
            false
        }
    }
    pub fn exposure(&self) -> Exposure {
        Exposure {
            ev100: self.pose.ev100,
        }
    }
}

/// The host certifies the exact isolated render target; Unknown and Sensitive
/// are never eligible. Surface identity changes revoke outstanding tickets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Surface {
    #[default]
    Unknown,
    Sensitive,
    Isolated {
        id: u64,
        width: u32,
        height: u32,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket {
    generation: u64,
    surface: Surface,
    revision: u64,
}
#[derive(Clone, Debug, Default)]
pub struct CaptureGate {
    surface: Surface,
    generation: u64,
    pending: Option<Ticket>,
}
impl CaptureGate {
    pub fn set_surface(&mut self, surface: Surface) {
        if self.surface != surface {
            self.surface = surface;
            self.generation = self.generation.wrapping_add(1);
            self.pending = None
        }
    }
    pub fn surface(&self) -> Surface {
        self.surface
    }
    pub fn request(&mut self, session: Option<&PhotoSession>) -> Option<Ticket> {
        let session = session?;
        let Surface::Isolated { width, height, .. } = self.surface else {
            return None;
        };
        if width == 0 || height == 0 || width > 7680 || height > 4320 || self.pending.is_some() {
            return None;
        }
        let t = Ticket {
            generation: self.generation,
            surface: self.surface,
            revision: session.revision(),
        };
        self.pending = Some(t);
        Some(t)
    }
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
    pub fn accepts(
        &mut self,
        t: Ticket,
        session: Option<&PhotoSession>,
        actual: (u32, u32),
    ) -> bool {
        let ok = matches!(t.surface,Surface::Isolated{width,height,..} if (width,height)==actual)
            && self.pending == Some(t)
            && t.generation == self.generation
            && t.surface == self.surface
            && session.is_some_and(|s| s.revision() == t.revision);
        if self.pending == Some(t) {
            self.pending = None;
        }
        ok
    }
    pub fn revoke(&mut self) {
        self.set_surface(Surface::Unknown);
        self.generation = self.generation.wrapping_add(1);
        self.pending = None;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn snapshot() -> Snapshot {
        Snapshot {
            transform: Transform::from_xyz(0., 3., 5.).looking_at(Vec3::ZERO, Vec3::Y),
            projection: Projection::Perspective(PerspectiveProjection {
                fov: 48f32.to_radians(),
                far: 133.,
                near: 0.1,
                ..default()
            }),
            exposure_ev100: 10.,
            layers: RenderLayers::from_layers(&[0, 7, 29]),
            camera_active: true,
            focus: Some(Entity::PLACEHOLDER),
            hud_visible: true,
            grid_visible: false,
        }
    }
    #[test]
    fn movement_lens_exposure_bounded_and_exact_restore() {
        let prior = snapshot();
        let mut s = PhotoSession::begin(prior.clone(), Limits::default()).unwrap();
        for _ in 0..200 {
            s.adjust(
                Intent {
                    local_delta: Vec3::new(1., 1., 1.),
                    yaw_rad: 1.,
                    pitch_rad: 1.,
                    fov_delta_deg: 6.,
                    ev_delta: 1.,
                },
                |_| true,
            );
        }
        let p = s.pose();
        assert!(
            p.transform
                .translation
                .distance(prior.transform.translation)
                <= 9.001
        );
        assert!((p.transform.translation.y - prior.transform.translation.y) <= 5.001);
        assert!((p.fov_rad.to_degrees() - 76.).abs() < 0.01);
        assert_eq!(p.ev100, 12.);
        let end = s.exit();
        assert_eq!(end.transform, prior.transform);
        assert_eq!(end.exposure_ev100, 10.);
        assert_eq!(end.layers, prior.layers);
        assert_eq!(end.focus, prior.focus);
        assert!(end.hud_visible && !end.grid_visible);
        let Projection::Perspective(lens) = end.projection else {
            panic!()
        };
        assert_eq!(lens.far, 133.);
        assert_eq!(lens.near, 0.1);
        assert!((lens.fov.to_degrees() - 48.).abs() < 0.01)
    }
    #[test]
    fn clearance_nonfinite_and_non_perspective() {
        let mut s = PhotoSession::begin(snapshot(), Limits::default()).unwrap();
        let pos = s.pose().transform.translation;
        assert!(!s.adjust(
            Intent {
                local_delta: Vec3::splat(f32::NAN),
                ..default()
            },
            |_| true
        ));
        s.adjust(
            Intent {
                local_delta: Vec3::Z,
                ..default()
            },
            |_| false,
        );
        assert_eq!(s.pose().transform.translation, pos);
        let mut p = snapshot();
        p.projection = Projection::Orthographic(OrthographicProjection::default_3d());
        assert!(PhotoSession::begin(p, Limits::default()).is_err())
    }
    #[test]
    fn fail_closed_and_stale_capture() {
        let mut gate = CaptureGate::default();
        let mut s = PhotoSession::begin(snapshot(), Limits::default()).unwrap();
        assert!(gate.request(Some(&s)).is_none());
        gate.set_surface(Surface::Sensitive);
        assert!(gate.request(Some(&s)).is_none());
        gate.set_surface(Surface::Isolated {
            id: 1,
            width: 1280,
            height: 720,
        });
        assert!(gate.request(None).is_none());
        let t = gate.request(Some(&s)).unwrap();
        assert!(gate.request(Some(&s)).is_none());
        s.adjust(
            Intent {
                fov_delta_deg: 5.,
                ..default()
            },
            |_| true,
        );
        assert!(!gate.accepts(t, Some(&s), (1280, 720)));
        let t = gate.request(Some(&s)).unwrap();
        gate.revoke();
        assert!(!gate.accepts(t, Some(&s), (1280, 720)));
        gate.set_surface(Surface::Isolated {
            id: 2,
            width: 1280,
            height: 720,
        });
        let t = gate.request(Some(&s)).unwrap();
        assert!(!gate.accepts(t, Some(&s), (1279, 720)));
        let t = gate.request(Some(&s)).unwrap();
        assert!(gate.accepts(t, Some(&s), (1280, 720)));
        assert!(!gate.accepts(t, Some(&s), (1280, 720)));
    }
}
