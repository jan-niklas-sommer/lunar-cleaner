//! Seat the authored post and its frost overlay together. A fence GLB is
//! two metres along local X and contains the post at -X only. A standalone
//! cap on a shared join duplicates that post, leaving the far rail unsupported.
//! This is an appearance fix. World reservations, collision, saves and GLBs
//! stay untouched. Do not adjust unrelated freestanding posts (e.g. piers).
use bevy::{prelude::*, world_serialization::WorldAssetRoot};

const PANEL: &str = "Village villages/details/zaun";
const POST: &str = "Village villages/details/zaun_pfosten";
const CAP: &str = "Village frost villages/details/zaun_pfosten";

fn endpoint(panel: &Transform, side: f32) -> Vec2 {
    panel.transform_point(Vec3::X * side).xz()
}

fn aligned(a: Vec2, b: Vec2) -> bool {
    // Match authored joins to a millimetre, independent of terrain heights.
    a.distance_squared(b) < 1e-6
}

fn missing_end(panels: &[Transform], posts: &[Vec2], join: Vec2) -> Option<Transform> {
    let last = panels.iter().find(|p| aligned(endpoint(p, -1.), join))?;
    let end = endpoint(last, 1.);
    // Only move the duplicate at the last join in a row. If the level ever
    // ships with its endpoint already capped, leave its placements alone.
    if !panels.iter().any(|p| aligned(endpoint(p, 1.), join))
        || panels.iter().any(|p| aligned(endpoint(p, -1.), end))
        || posts.iter().any(|p| aligned(*p, end))
    {
        return None;
    }
    // Same local +Z offset as the built-in post and the rail. The authored
    // footing extends 55 cm down from the panel to accommodate bank slope.
    Some(Transform {
        translation: last.transform_point(Vec3::X),
        ..*last
    })
}

pub(super) fn seat_posts(mut roots: Query<(&Name, &mut Transform), With<WorldAssetRoot>>) {
    let mut panels = vec![];
    let mut posts = vec![];
    for (name, tr) in &roots {
        match name.as_str() {
            PANEL => panels.push(*tr),
            POST => posts.push(tr.translation.xz()),
            _ => {}
        }
    }
    if panels.len() < 2 {
        return;
    }
    for (name, mut tr) in &mut roots {
        if matches!(name.as_str(), POST | CAP)
            && let Some(end) = missing_end(&panels, &posts, tr.translation.xz())
        {
            *tr = end;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    #[test]
    fn fence_post_and_frost_follow_the_row_not_the_world_axes() {
        for yaw in [FRAC_PI_2, -0.74, 0.] {
            let at = Vec3::new(24.2, 1.7, -40.4);
            let rot = Quat::from_rotation_y(yaw);
            let direction = rot * Vec3::X;
            let tr = |p| Transform::from_translation(p).with_rotation(rot);
            let first = tr(at - direction + Vec3::Y * 0.06);
            let last = tr(at + direction - Vec3::Y * 0.11);
            let mut app = App::new();
            for panel in [first, last] {
                app.world_mut()
                    .spawn((Name::new(PANEL), panel, WorldAssetRoot::default()));
            }
            let pair = [POST, CAP].map(|name| {
                app.world_mut()
                    .spawn((
                        Name::new(name),
                        Transform::from_translation(at),
                        WorldAssetRoot::default(),
                    ))
                    .id()
            });
            app.add_systems(PostStartup, seat_posts).update();
            for id in pair {
                let post = app.world().get::<Transform>(id).unwrap();
                for y in [0.30, 0.72] {
                    let rail = last.transform_point(Vec3::new(1., y, 0.05));
                    let hit = post.compute_affine().inverse().transform_point3(rail);
                    assert!(hit.x.abs() < 1e-5 && (-0.03..0.12).contains(&hit.z));
                    assert!((-0.55..1.08).contains(&hit.y));
                }
            }
        }
    }

    #[test]
    fn completed_or_unrelated_rows_do_not_move() {
        let a = Transform::from_xyz(-1., 0., 0.);
        let b = Transform::from_xyz(1., 0., 0.);
        let c = Transform::from_xyz(3., 0., 0.);
        let join = Vec2::ZERO;
        assert!(missing_end(&[a, b], &[join, Vec2::X * 2.], join).is_none());
        assert!(missing_end(&[a, b, c], &[join], join).is_none());
        assert!(missing_end(&[a, b], &[Vec2::Y], Vec2::Y).is_none());
        assert!(missing_end(&[a], &[join], join).is_none());
    }
}
