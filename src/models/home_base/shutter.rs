//! E153 actual guided service cover in the existing workbench collision box.
//! This is an automatic decorative inspection cover, not a blocking door or
//! a gameplay object. Both clients derive its opening from replicated players.
use super::{Art, Geometry, Materials};
use crate::{
    game::home_base::HomeBase,
    session::{GameState, Players},
};
use bevy::prelude::*;

struct Layout {
    body: f32,
    t: f32,
    left: f32,
    right: f32,
    front: f32,
    back: f32,
    inner_l: f32,
    inner_r: f32,
    cover_width: f32,
    cover_h: f32,
    travel: f32,
    cover_bottom: f32,
    cover_z: f32,
    cover_depth: f32,
}
impl Layout {
    fn new(x: f32, z: f32, h: f32, w: f32, d: f32, bh: f32, rim: f32) -> Self {
        let body = bh - rim;
        let t = (w * 0.022).min(d * 0.07).min(body * 0.055);
        let left = x - w * 0.48;
        let right = x + w * 0.48;
        let front = z - d * 0.45;
        let back = z + d * 0.45;
        let inner_l = x + t * 0.7;
        let inner_r = right - t;
        let cover_width = (inner_r - inner_l) - t * 0.80;
        let cover_h = body * 0.39;
        let travel = cover_h + body * 0.018;
        let cover_bottom = h + t + body * 0.014;
        let cover_depth = d * 0.035;
        let cover_z = front + d * 0.070;
        Self {
            body,
            t,
            left,
            right,
            front,
            back,
            inner_l,
            inner_r,
            cover_width,
            cover_h,
            travel,
            cover_bottom,
            cover_z,
            cover_depth,
        }
    }
    fn closed(&self) -> Vec3 {
        Vec3::new(
            (self.inner_l + self.inner_r) * 0.5,
            self.cover_bottom,
            self.cover_z,
        )
    }
}
fn piece(g: &mut Geometry, art: Art, min: Vec3, max: Vec3, bevel: f32) {
    let size = max - min;
    if size.min_element() <= 0.0003 {
        return;
    }
    g.block(
        art,
        (min + max) * 0.5,
        size,
        bevel.min(size.min_element() * 0.15),
    );
}
pub(super) fn cabinet(g: &mut Geometry, x: f32, z: f32, h: f32, w: f32, d: f32, bh: f32, rim: f32) {
    let a = Layout::new(x, z, h, w, d, bh, rim);
    let b = h + a.body;
    let t = a.t;
    let gap = (a.body * 0.002).min(0.002);
    // Outer load-carrying shell, closed rear, four interior boundaries. The
    // front face is not a solid cube behind the opening.
    piece(
        g,
        Art::Cabinet,
        Vec3::new(a.left, h, a.front),
        Vec3::new(a.right, h + t, a.back),
        0.01,
    );
    piece(
        g,
        Art::Cabinet,
        Vec3::new(a.left, b - t, a.front),
        Vec3::new(a.right, b, a.back),
        0.01,
    );
    piece(
        g,
        Art::Cabinet,
        Vec3::new(a.left, h + t + gap, a.front),
        Vec3::new(a.left + t, b - t - gap, a.back),
        0.008,
    );
    piece(
        g,
        Art::Cabinet,
        Vec3::new(a.right - t, h + t + gap, a.front),
        Vec3::new(a.right, b - t - gap, a.back),
        0.008,
    );
    piece(
        g,
        Art::Cabinet,
        Vec3::new(a.left + t + gap, h + t + gap, a.back - t),
        Vec3::new(a.right - t - gap, b - t - gap, a.back),
        0.008,
    );
    piece(
        g,
        Art::Steel,
        Vec3::new(x - t * 0.5, h + t + gap, a.front),
        Vec3::new(x + t * 0.5, b - t - gap, a.back - t - gap),
        0.008,
    );
    // Left drawers keep their exact previous position and grip affordances.
    for i in 0..3 {
        let y = h + bh * (0.22 + i as f32 * 0.22);
        let face = Vec3::new(x - w * 0.25, y, z - d * 0.463);
        g.block(
            Art::Steel,
            face,
            Vec3::new(w * 0.455, bh * 0.20, d * 0.045),
            0.018,
        );
        g.block(
            Art::Galvanized,
            face + Vec3::new(0., bh * 0.035, -d * 0.026),
            Vec3::new(w * 0.18, bh * 0.035, d * 0.020),
            0.004,
        );
    }
    // Enclosed upper pocket. Back surface of this fascia never intersects
    // the sliding panel: 0.07d setback vs <=0.04d fascia thickness.
    let pocket_bottom = a.cover_bottom + a.cover_h + gap;
    piece(
        g,
        Art::Cabinet,
        Vec3::new(a.inner_l, pocket_bottom, a.front),
        Vec3::new(a.inner_r, b - t - gap, a.front + d * 0.038),
        0.008,
    );
    let guide_top = (a.cover_bottom + a.cover_h + a.travel).min(b - t - gap);
    let guide_low = h + t + gap;
    let guide_thickness = t * 0.22;
    for gx in [a.inner_l + t * 0.12, a.inner_r - t * 0.12] {
        g.block(
            Art::Utility,
            Vec3::new(gx, (guide_low + guide_top) * 0.5, a.cover_z),
            Vec3::new(guide_thickness, guide_top - guide_low, d * 0.07),
            0.004,
        );
    }
    // The recess reveals a real shelf and rear utility raceway, not a
    // placeholder dark box. Both are entirely behind the cover sweep.
    let cx = (a.inner_l + a.inner_r) * 0.5;
    let recess_w = a.inner_r - a.inner_l;
    g.block(
        Art::Utility,
        Vec3::new(
            cx,
            a.cover_bottom + a.cover_h * 0.19,
            a.back - t - d * 0.065,
        ),
        Vec3::new(recess_w * 0.84, a.cover_h * 0.13, d * 0.12),
        0.004,
    );
    piece(
        g,
        Art::WorkSurface,
        Vec3::new(
            a.inner_l + t,
            a.cover_bottom + a.cover_h * 0.26,
            a.front + d * 0.32,
        ),
        Vec3::new(
            a.inner_r - t,
            a.cover_bottom + a.cover_h * 0.29,
            a.back - t - gap,
        ),
        0.003,
    );
    let label_h = (a.cover_h * 0.23).min(recess_w * 0.75 / (512. / 96.));
    g.marked_block(
        Art::Steel,
        Vec3::new(
            cx,
            a.cover_bottom + a.cover_h * 0.70,
            a.back - t - d * 0.025,
        ),
        Vec3::new(label_h * (512. / 96.), label_h, d * 0.04),
        0.003,
        Vec3::NEG_Z,
        3,
    );
}

#[derive(Component)]
pub(super) struct Cover {
    closed: Vec3,
    travel: f32,
    progress: f32,
}
fn cover_geometry(a: &Layout) -> Geometry {
    let mut g = Geometry::default();
    let w = a.cover_width;
    let h = a.cover_h;
    let d = a.cover_depth;
    let gap = (h * 0.012).min(0.003);
    // Same solid, actual manufactured cover. Its enamel warning band is
    // one of the nested segments rather than another mesh on its face.
    let label_h = (w / (512. / 96.)).min(h * 0.49);
    let label_w = (label_h * (512. / 96.)).min(w);
    let y = h * 0.43;
    piece(
        &mut g,
        Art::Steel,
        Vec3::new(-w * 0.5, 0., -d * 0.5),
        Vec3::new(w * 0.5, y - label_h * 0.5 - gap, d * 0.5),
        0.004,
    );
    piece(
        &mut g,
        Art::Steel,
        Vec3::new(-w * 0.5, y + label_h * 0.5 + gap, -d * 0.5),
        Vec3::new(w * 0.5, h, d * 0.5),
        0.004,
    );
    if w - label_w > 0.004 {
        piece(
            &mut g,
            Art::Steel,
            Vec3::new(-w * 0.5, y - label_h * 0.5, -d * 0.5),
            Vec3::new(-label_w * 0.5 - gap, y + label_h * 0.5, d * 0.5),
            0.002,
        );
        piece(
            &mut g,
            Art::Steel,
            Vec3::new(label_w * 0.5 + gap, y - label_h * 0.5, -d * 0.5),
            Vec3::new(w * 0.5, y + label_h * 0.5, d * 0.5),
            0.002,
        );
    }
    g.marked_block(
        Art::Steel,
        Vec3::new(0., y, 0.),
        Vec3::new(label_w, label_h, d),
        0.002,
        Vec3::NEG_Z,
        2,
    );
    // Real low-profile pull flange fits the clearance of the upper pocket.
    // The grip is recessed relative to the upper fascia rather than jutting
    // outward through it. Its secondary material is a physical segment.
    g.block(
        Art::Utility,
        Vec3::new(0., h * 0.91, -d * 0.49),
        Vec3::new(w * 0.32, h * 0.046, d * 0.26),
        0.003,
    );
    g
}
pub(super) fn attach(
    commands: &mut Commands,
    root: Entity,
    base: &HomeBase,
    art: &Materials,
    meshes: &mut Assets<Mesh>,
) {
    let c = base.workbench_center();
    let s = &base.spec;
    let h = s.deck_height_m as f32;
    let bh = s.bench_height_m as f32;
    let a = Layout::new(
        c.x as f32,
        c.y as f32,
        h,
        s.bench_width_m as f32,
        s.bench_depth_m as f32,
        bh,
        (bh * 0.09).min(0.10),
    );
    let closed = a.closed();
    let entity = commands
        .spawn((
            Name::new("Station / guided service cover"),
            Cover {
                closed,
                travel: a.travel,
                progress: 0.,
            },
            Transform::from_translation(closed),
            Visibility::Inherited,
            ChildOf(root),
        ))
        .id();
    for (kind, batch) in cover_geometry(&a).0 {
        if batch.indices.is_empty() {
            continue;
        }
        commands.spawn((
            Name::new(format!("Service cover / {kind:?}")),
            Mesh3d(meshes.add(batch.mesh())),
            MeshMaterial3d(art.0[&kind].clone()),
            Transform::IDENTITY,
            ChildOf(entity),
        ));
    }
}
fn nearby(base: &HomeBase, players: &Players) -> bool {
    let c = base.workbench_center();
    players
        .0
        .iter()
        .filter(|p| p.connected && p.vehicle.is_none())
        .any(|p| {
            let q = base.local(p.pose.pos);
            let front = c.y - base.spec.bench_depth_m * 0.45;
            let dy = q.y - base.spec.deck_height_m;
            // Approach from the aisle side, not through the rear deck rail.
            dy.abs() < 2.4
                && (q.x - c.x).abs() < base.spec.bench_width_m * 0.65 + 0.65
                && q.z < front
                && q.z > front - 1.9
        })
}
pub(super) fn animate(
    time: Res<Time>,
    game: Res<State<GameState>>,
    base: Option<Res<HomeBase>>,
    players: Option<Res<Players>>,
    mut covers: Query<(&mut Cover, &mut Transform)>,
) {
    let playing = *game.get() == GameState::Playing;
    // Explicit, isolated native render fixture for a labelled open position.
    // It changes only the preview model, never real gameplay state.
    let review_open = !playing
        && std::env::var_os("EISPLANET_REVIEW_PNG").is_some()
        && std::env::var("EISPLANET_REVIEW_CASE").as_deref() == Ok("station:cover-open");
    let wanted = if review_open
        || playing
            && base
                .as_deref()
                .zip(players.as_deref())
                .is_some_and(|(b, p)| nearby(b, p))
    {
        1.
    } else {
        0.
    };
    for (mut cover, mut tr) in &mut covers {
        let speed = time.delta_secs() * 1.60;
        let diff = (wanted - cover.progress).clamp(-speed, speed);
        let old = cover.progress;
        cover.progress += diff;
        if playing
            && old < 0.999
            && cover.progress >= 0.999
            && std::env::var_os("EISPLANET_REVIEW_PNG").is_some()
            && std::env::var("EISPLANET_REVIEW_CASE").as_deref() == Ok("station:play")
        {
            info!(
                "REVIEW E153: actual player-proximity cover opened, travel={:.3}m",
                cover.travel
            );
        }
        let smooth = cover.progress * cover.progress * (3. - 2. * cover.progress);
        tr.translation = cover.closed + Vec3::Y * (cover.travel * smooth);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cover_stays_in_physical_slot_and_decal_moves_with_it() {
        for (w, d, bh) in [(2., 0.8, 1.1), (1.2, 0.5, 0.68), (2.6, 0.9, 1.3)] {
            let rim = (bh * 0.09_f32).min(0.10);
            let a = Layout::new(0., 0., 0., w, d, bh, rim);
            let g = cover_geometry(&a);
            assert!(g.0.contains_key(&Art::PaintedDecal));
            assert!(a.cover_bottom + a.cover_h + a.travel < a.body - a.t);
            assert!(a.cover_width < (a.inner_r - a.inner_l));
            assert!(a.cover_z - a.cover_depth * 0.63 > a.front + d * 0.038);
            for b in g.0.values() {
                assert!(b.p.iter().all(|p| Vec3::from_array(*p).is_finite()));
                for step in 0..=20 {
                    let t = step as f32 / 20.;
                    for p in &b.p {
                        let p = Vec3::from_array(*p) + a.closed() + Vec3::Y * (a.travel * t);
                        assert!(p.x > a.inner_l && p.x < a.inner_r);
                        assert!(p.y >= a.cover_bottom - 0.0001 && p.y < a.body - a.t);
                        assert!(p.z > a.front + d * 0.038 && p.z < a.back - a.t);
                    }
                }
            }
        }
    }
}
