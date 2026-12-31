//! E330 conservative "can anybody see this?" test. Pure geometry in body
//! space, no ECS. Everything uncertain counts as visible: an unknown view, a
//! missing mesh, a grazing edge. A whole moving envelope is tested, never a
//! single centre ray.
use bevy::math::DVec3;

/// One eye that currently shows the world (solo, both split halves, the
/// confirmed remote player).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub eye: DVec3,
    pub forward: DVec3,
    /// Half angle of the cone around the whole picture, margin included.
    pub half_angle: f64,
}
impl View {
    pub fn new(eye: DVec3, forward: DVec3, half_angle: f64) -> Option<Self> {
        let forward = forward.try_normalize()?;
        (eye.is_finite() && half_angle.is_finite() && half_angle > 0.)
            .then_some(Self { eye, forward, half_angle: half_angle.min(std::f64::consts::PI) })
    }
    /// Cone around a perspective picture of any aspect ratio.
    pub fn picture(eye: DVec3, forward: DVec3, fov_y: f64, aspect: f64, margin: f64) -> Option<Self> {
        if !(fov_y > 0. && fov_y < std::f64::consts::PI && aspect > 0. && margin >= 0.) {
            return None;
        }
        let half = (fov_y * 0.5).tan() * (1. + aspect * aspect).sqrt();
        Self::new(eye, forward, half.atan() + margin)
    }
}

/// `Unknown` is not the same as an empty list: a peer without a confirmed
/// pose blocks every change, a closed curtain (menu, loading) blocks none.
#[derive(Clone, Debug, PartialEq)]
pub enum Observers {
    Unknown,
    Known(Vec<View>),
}

/// Oriented box around every pose an actor can take at its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hull {
    pub center: DVec3,
    pub axes: [DVec3; 3],
    pub half: DVec3,
}
impl Hull {
    /// `aabb` = [minx, miny, minz, maxx, maxy, maxz] in the actor frame.
    pub fn from_aabb(origin: DVec3, right: DVec3, up: DVec3, back: DVec3, aabb: [f64; 6], pad: f64) -> Self {
        let lo = DVec3::new(aabb[0], aabb[1], aabb[2]);
        let hi = DVec3::new(aabb[3], aabb[4], aabb[5]);
        let c = (lo + hi) * 0.5;
        Self {
            center: origin + right * c.x + up * c.y + back * c.z,
            axes: [right, up, back],
            half: (hi - lo) * 0.5 + DVec3::splat(pad),
        }
    }
    pub fn radius(&self) -> f64 {
        self.half.length()
    }
    /// Unit cube coordinates -1..=1 to body space.
    pub fn point(&self, u: DVec3) -> DVec3 {
        self.center
            + self.axes[0] * (self.half.x * u.x)
            + self.axes[1] * (self.half.y * u.y)
            + self.axes[2] * (self.half.z * u.z)
    }
    pub fn is_finite(&self) -> bool {
        self.center.is_finite() && self.half.is_finite() && self.axes.iter().all(|a| a.is_finite())
    }
    /// The strip of ground this box may darken. `travel` = direction in which
    /// the light flies. A figure behind the camera still throws a shadow into
    /// the picture, so the shadow has to be hidden as well.
    pub fn shadow(&self, travel: DVec3, longest: f64) -> Option<Self> {
        let travel = travel.try_normalize()?;
        let up = self.axes[1];
        let sink = -travel.dot(up);
        if sink <= 0. {
            return None; // Light from below the horizon draws nothing.
        }
        let height = 2. * self.half.y;
        let length = (height / sink).min(longest);
        let flat = travel - up * travel.dot(up);
        let shift = flat * length;
        let along = flat.try_normalize().unwrap_or(self.axes[2]);
        let side = up.cross(along).try_normalize()?;
        let reach = |axis: DVec3| {
            self.axes[0].dot(axis).abs() * self.half.x + self.axes[2].dot(axis).abs() * self.half.z
        };
        Some(Self {
            center: self.center - up * self.half.y + shift * 0.5,
            axes: [side, up, along],
            half: DVec3::new(reach(side), 0.35, reach(along) + shift.length() * 0.5),
        })
    }
}

/// What blocks sight between two body points. `None` = cannot tell.
pub trait Solids {
    fn blocks(&mut self, eye: DVec3, point: DVec3) -> Option<bool>;
}
impl<F: FnMut(DVec3, DVec3) -> Option<bool>> Solids for F {
    fn blocks(&mut self, eye: DVec3, point: DVec3) -> Option<bool> {
        self(eye, point)
    }
}

/// Entirely beside the picture, seen as a sphere around the whole hull.
pub fn outside_picture(view: &View, hull: &Hull) -> bool {
    let to = hull.center - view.eye;
    let (distance, r) = (to.length(), hull.radius());
    if !distance.is_finite() || !r.is_finite() || distance <= r {
        return false;
    }
    let off = view.forward.angle_between(to / distance);
    off.is_finite() && off - (r / distance).asin() > view.half_angle
}

fn wobble(seed: u64) -> f64 {
    let mut x = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((x ^ (x >> 31)) >> 11) as f64 / (1u64 << 52) as f64 - 1.
}

/// Eight fixed corners plus a grid on the silhouette that shifts every frame.
/// Over the required hidden time a slit (railing, window, fork of a tree)
/// between two sample points gets hit sooner or later and resets the wait.
pub fn samples(hull: &Hull, frame: u64, side: usize) -> impl Iterator<Item = DVec3> + '_ {
    let corners = (0..8).map(|i| {
        let s = |b: usize| if i >> b & 1 == 1 { 1. } else { -1. };
        DVec3::new(s(0), s(1), s(2))
    });
    let side = side.max(2);
    let cell = 2. / side as f64;
    let inner = (0..side * side * 2).map(move |i| {
        let (plane, i) = (i / (side * side), i % (side * side));
        let key = frame.wrapping_mul(1009).wrapping_add((plane * side * side + i) as u64 * 7919);
        let a = -1. + cell * ((i % side) as f64 + 0.5 + 0.5 * wobble(key));
        let y = -1. + cell * ((i / side) as f64 + 0.5 + 0.5 * wobble(key ^ 0x55aa));
        // Two crossed diagonal sheets cover the silhouette from every side.
        if plane == 0 { DVec3::new(a, y, a) } else { DVec3::new(a, y, -a) }
    });
    corners.chain(inner).map(|u| hull.point(u))
}

/// Every sample of the envelope lies behind something solid.
pub fn occluded(view: &View, hull: &Hull, frame: u64, side: usize, solids: &mut impl Solids) -> bool {
    hull.is_finite()
        && (hull.center - view.eye).length() > hull.radius()
        && samples(hull, frame, side).all(|p| solids.blocks(view.eye, p) == Some(true))
}

/// Nobody sees any part: for each view the hull is beside the picture or
/// behind something solid.
pub fn unseen(observers: &Observers, hulls: &[Hull], frame: u64, side: usize, solids: &mut impl Solids) -> bool {
    let Observers::Known(views) = observers else { return false };
    hulls.iter().all(|h| h.is_finite())
        && views.iter().all(|v| {
            hulls.iter().all(|h| outside_picture(v, h) || occluded(v, h, frame, side, solids))
        })
}

/// Stricter rule for fleeing wildlife: looking away never counts. Every
/// player must really have something solid between eye and animal.
pub fn covered(observers: &Observers, hulls: &[Hull], frame: u64, side: usize, solids: &mut impl Solids) -> bool {
    let Observers::Known(views) = observers else { return false };
    !views.is_empty()
        && views
            .iter()
            .all(|v| hulls.iter().all(|h| occluded(v, h, frame, side, solids)))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cat(at: DVec3) -> Hull {
        Hull::from_aabb(at, DVec3::X, DVec3::Y, DVec3::Z, [-0.2, 0., -0.4, 0.2, 0.5, 0.4], 0.05)
    }
    fn view(yaw: f64) -> View {
        View::picture(DVec3::Y * 1.6, DVec3::new(yaw.sin(), 0., -yaw.cos()), 1.2, 16. / 9., 0.1).unwrap()
    }
    /// Endless wall at z = -5 between x0 and x1, optionally with a slit.
    fn wall(x0: f64, x1: f64, slit: Option<(f64, f64)>) -> impl FnMut(DVec3, DVec3) -> Option<bool> {
        move |a, b| {
            let t = (-5. - a.z) / (b.z - a.z);
            let x = a.x + (b.x - a.x) * t;
            Some((0. ..1.).contains(&t) && x > x0 && x < x1 && !slit.is_some_and(|(l, r)| x > l && x < r))
        }
    }
    const OPEN: fn(DVec3, DVec3) -> Option<bool> = |_, _| Some(false);

    #[test]
    fn in_front_is_seen_and_behind_is_not() {
        let h = [cat(DVec3::new(0., 0., -8.))];
        let k = |yaw: f64| Observers::Known(vec![view(yaw)]);
        assert!(!unseen(&k(0.), &h, 0, 4, &mut OPEN.clone()));
        assert!(unseen(&k(std::f64::consts::PI), &h, 0, 4, &mut OPEN.clone()));
    }
    #[test]
    fn picture_corner_of_any_aspect_is_inside_the_cone() {
        for aspect in [4. / 3., 16. / 9., 21. / 9., 32. / 9., 8. / 9.] {
            let v = View::picture(DVec3::ZERO, DVec3::NEG_Z, 1.2, aspect, 0.).unwrap();
            let t = 0.6_f64.tan();
            let corner = DVec3::new(t * aspect, t, -1.).normalize() * 30.;
            assert!(!outside_picture(&v, &cat(corner)), "{aspect}");
        }
    }
    #[test]
    fn unknown_view_or_unknown_geometry_never_hides() {
        let h = [cat(DVec3::new(0., 0., -8.))];
        assert!(!unseen(&Observers::Unknown, &h, 0, 4, &mut wall(-9., 9., None)));
        let known = Observers::Known(vec![view(0.)]);
        assert!(!unseen(&known, &h, 0, 4, &mut |_: DVec3, _: DVec3| None));
        assert!(unseen(&Observers::Known(vec![]), &h, 0, 4, &mut OPEN.clone()));
    }
    #[test]
    fn a_wall_hides_only_the_complete_body() {
        let known = Observers::Known(vec![view(0.)]);
        let h = [cat(DVec3::new(0., 0., -8.))];
        assert!(unseen(&known, &h, 0, 4, &mut wall(-1., 1., None)));
        assert!(!unseen(&known, &h, 0, 4, &mut wall(-1., 0.1, None)));
    }
    #[test]
    fn a_small_slit_is_found_within_a_quarter_second() {
        let known = Observers::Known(vec![view(0.)]);
        let h = [cat(DVec3::new(0., 0., -8.))];
        let seen = (0..15).any(|f| !unseen(&known, &h, f, 4, &mut wall(-1., 1., Some((0.03, 0.06)))));
        assert!(seen);
    }
    #[test]
    fn one_other_player_is_enough_to_keep_it() {
        let other = View::picture(DVec3::new(9., 1.6, -8.), DVec3::NEG_X, 1.2, 1.78, 0.1).unwrap();
        let h = [cat(DVec3::new(0., 0., -8.))];
        let both = Observers::Known(vec![view(0.), other]);
        assert!(!unseen(&both, &h, 0, 4, &mut wall(-1., 1., None)));
    }
    #[test]
    fn looking_away_is_no_cover_for_a_fleeing_animal() {
        let h = [cat(DVec3::new(0., 0., -8.))];
        let away = Observers::Known(vec![view(std::f64::consts::PI)]);
        assert!(!covered(&away, &h, 0, 4, &mut OPEN.clone()));
        assert!(covered(&away, &h, 0, 4, &mut wall(-1., 1., None)));
        assert!(!covered(&Observers::Known(vec![]), &h, 0, 4, &mut wall(-1., 1., None)));
    }
    #[test]
    fn a_shadow_reaching_into_the_picture_counts() {
        // Behind the camera, low sun from the back.
        let body = cat(DVec3::new(0., 0., 3.));
        let known = Observers::Known(vec![view(0.)]);
        assert!(unseen(&known, &[body], 0, 4, &mut OPEN.clone()));
        let shade = body.shadow(DVec3::new(0., -0.05, -1.), 40.).unwrap();
        assert!(!unseen(&known, &[body, shade], 0, 4, &mut OPEN.clone()));
        assert!(body.shadow(DVec3::new(0., 0.2, -1.), 40.).is_none());
    }
}
