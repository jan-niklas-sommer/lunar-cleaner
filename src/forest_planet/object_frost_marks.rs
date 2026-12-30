//! Shared E281 object coating marks. Pure geometry and growth only; callers
//! own identity, confirmed-contact policy, revision and persistence.
use bevy::prelude::Vec3;

pub(crate) fn coat_radius(r: f32) -> Vec3 {
    Vec3::new(r, r.min(0.42), r)
}

pub(crate) fn coverage(marks: &[(Vec3, f32)], point: Vec3) -> f32 {
    let mut amount = 1f32;
    for &(p, r) in marks {
        let d = ((point - p) / coat_radius(r)).length();
        let t = ((d - 0.65) / 0.35).clamp(0., 1.);
        amount = amount.min(t * t * (3. - 2. * t));
        if amount == 0. {
            break;
        }
    }
    amount
}

pub(crate) fn can_heat(marks: &[(Vec3, f32)], point: Vec3, radius: f32) -> bool {
    if !radius.is_finite() || radius <= 0. || !point.is_finite() {
        return false;
    }
    let limit = radius.max(0.10);
    !marks
        .iter()
        .any(|&(p, r)| r >= limit && ((point - p) / coat_radius(r)).length_squared() <= 0.65 * 0.65)
}

/// Returns the exact proposed replacement or append, without mutation. The
/// local preview uses already-paid area (including zero); the globe supplies
/// only a confirmed tool's visual budget, never a new ledger receipt.
pub(crate) fn growth(
    marks: &[(Vec3, f32)],
    point: Vec3,
    radius: f32,
    area: f64,
) -> Option<(Option<usize>, f32)> {
    if !can_heat(marks, point, radius) || !area.is_finite() || area < 0. {
        return None;
    }
    let limit = radius.max(0.10);
    let same = marks
        .iter()
        .position(|&(p, _)| p.distance_squared(point) < 0.065 * 0.065);
    let old = same.map_or(0., |i| marks[i].1);
    grow_radius(old,limit,area).map(|radius|(same,radius))
}
/// Exact existing scalar growth step, also used by the lossless paged
/// canonical mark groups without assembling a contiguous object copy.
pub(crate) fn grow_radius(old:f32,limit:f32,area:f64)->Option<f32>{
    let radius=if area==0.{limit}else{(old*old+(area/std::f64::consts::PI)as f32).sqrt().clamp(0.10,limit)};
    (radius>old).then_some(radius)
}
