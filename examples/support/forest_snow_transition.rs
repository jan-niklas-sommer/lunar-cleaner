//! E343: bounded, display-only morph of real same-topology shell positions.
//! No second snow mesh, no frost mutation and no authority over hit/payment.
//! Topology/LOD/changed shared-edge cases deliberately use exact publication.
use crate::preview_streaming_mesh::{SurfaceMeshData, SurfaceVertex};
use bevy::math::DVec3;
use std::time::Duration;

pub(super) const MAX_SNAPSHOT_VERTICES: usize = 4096;
pub(super) const MAX_SNAPSHOT_INDICES: usize = 24_576;
const MAX_MOVING_VERTICES: usize = 1024;
const UV_EDGE_PAD: f32 = 1e-5;
const POSITION_PAD_M: f64 = 1e-8;

/// K MUST contain the actual ChunkMeshRequest, matching Earth Entity and a
/// Frost-owner invalidation generation; never merely the logical ChunkId.
/// Source replacement clears all lanes. Revision advances only for the
/// actual confirmed, published canonical shell, not aim or offered heat.
pub(super) struct ConfirmedRows<'a, K> {
    pub(super) key: K,
    pub(super) revision: u64,
    pub(super) origin_body: DVec3,
    pub(super) mesh: &'a SurfaceMeshData,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reject {
    Source,
    Capacity,
    Topology,
    Support,
    Boundary,
    NotMelting,
    Orientation,
}

#[derive(Clone, Copy)]
struct Delta {
    index: usize,
    from: DVec3,
    target: DVec3,
}
impl Delta {
    fn at(self, alpha: f64) -> DVec3 {
        if alpha <= 0.0 {
            self.from
        } else if alpha >= 1.0 {
            self.target
        } else {
            self.from.lerp(self.target, alpha)
        }
    }
}

/// A batch uses ONE alpha for all moved vertices in a chunk. This is
/// important for collinear duplicated/internal T-junction positions.
/// External shared edges are immutable during this kind of morph.
pub(super) struct SnowMorph<K> {
    key: K,
    revision: u64,
    origin_body: DVec3,
    vertex_count: usize,
    index_count: usize,
    start: Duration,
    duration: Duration,
    shown_alpha: f64,
    deltas: Vec<Delta>,
}

fn same_support(a: &SurfaceVertex, b: &SurfaceVertex) -> bool {
    a.direction == b.direction
        && a.body_normal == b.body_normal
        && a.uv0 == b.uv0
        && a.support_elevation_m == b.support_elevation_m
        && a.moisture == b.moisture
        && a.water_kind == b.water_kind
        && a.direction.is_finite()
        && a.body_normal.is_finite()
        && (a.body_normal.length_squared() - 1.0).abs() <= 1e-8
}
fn strictly_interior(v: &SurfaceVertex) -> bool {
    v.uv0
        .iter()
        .all(|&x| x > UV_EDGE_PAD && x < 1.0 - UV_EDGE_PAD)
}
fn local(body: DVec3, origin: DVec3) -> [f32; 3] {
    (body - origin).as_vec3().to_array()
}
fn normal_melt(from: DVec3, to: DVec3, normal: DVec3, nominal_m: f64) -> bool {
    if from == to {
        return true;
    }
    let displacement = from - to;
    let along = displacement.dot(normal);
    along.is_finite()
        && along >= 0.0
        && along <= nominal_m + POSITION_PAD_M
        && (displacement - along * normal).length() <= POSITION_PAD_M
}

/// A winding guard for the ENTIRE lerp, not just its endpoints:
/// n . ((b-a) cross (c-a)) is quadratic in alpha. Both ends and any
/// interior minimum must be positive. Reject risky/degenerate morphs.
fn preserves_orientation(from: [DVec3; 3], to: [DVec3; 3], n: DVec3) -> bool {
    let a = from[1] - from[0];
    let b = from[2] - from[0];
    let u = (to[1] - to[0]) - a;
    let v = (to[2] - to[0]) - b;
    let c0 = n.dot(a.cross(b));
    let c1 = n.dot(u.cross(b) + a.cross(v));
    let c2 = n.dot(u.cross(v));
    // Scale-relative numerical guard. A rejected morph is never a rejected
    // canonical thaw: normal exact mesh publication is the fallback.
    let scale = a
        .length_squared()
        .max(b.length_squared())
        .max((a + u).length_squared())
        .max((b + v).length_squared());
    let floor = 1e-12 * scale;
    let minimum = c0.min(n.dot((a + u).cross(b + v)));
    if !minimum.is_finite() || !c1.is_finite() || !c2.is_finite() || minimum <= floor {
        return false;
    }
    if c2 > 0.0 {
        let t = -c1 / (2.0 * c2);
        if t > 0.0 && t < 1.0 && c0 + t * (c1 + t * c2) <= floor {
            return false;
        }
    }
    true
}

impl<K: Copy + Eq> SnowMorph<K> {
    /// old/new are EXACT post-water-filter shell rows, not generated Frost
    /// guesses. Same topology and immutable support is proved before lerp.
    /// previous (if any) owns the OLD revision of this exact resident mesh.
    /// Returns None when there is no moving geometry; rejection means publish
    /// the already built exact target immediately and discard the old lane.
    pub(super) fn prepare(
        old: ConfirmedRows<'_, K>,
        new: ConfirmedRows<'_, K>,
        previous: Option<&Self>,
        now: Duration,
        duration: Duration,
        nominal_m: f64,
    ) -> Result<Option<Self>, Reject> {
        if old.key != new.key
            || old.revision >= new.revision
            || old.origin_body != new.origin_body
            || !new.origin_body.is_finite()
            || duration.is_zero()
            || !nominal_m.is_finite()
            || nominal_m <= 0.0
            || previous.is_some_and(|p| {
                p.key != old.key
                    || p.revision != old.revision
                    || p.origin_body != old.origin_body
                    || p.vertex_count != old.mesh.vertices.len()
                    || p.index_count != old.mesh.indices.len()
            })
        {
            return Err(Reject::Source);
        }
        let count = new.mesh.vertices.len();
        let indices = &new.mesh.indices;
        if count > MAX_SNAPSHOT_VERTICES
            || old.mesh.vertices.len() > MAX_SNAPSHOT_VERTICES
            || indices.len() > MAX_SNAPSHOT_INDICES
            || old.mesh.indices.len() > MAX_SNAPSHOT_INDICES
        {
            return Err(Reject::Capacity);
        }
        if old.mesh.vertices.len() != count
            || old.mesh.indices != *indices
            || indices.len() % 3 != 0
            || indices.iter().any(|&i| i as usize >= count)
        {
            return Err(Reject::Topology);
        }
        // Repeat pulses start from the LAST committed on-screen positions,
        // never the position we might have shown had every frame run on time.
        let mut previous_rows = previous
            .into_iter()
            .flat_map(|p| p.deltas.iter())
            .peekable();
        let mut deltas = Vec::new();
        let mut from = Vec::with_capacity(count);
        let mut changed_confirmed = false;
        for (index, (a, b)) in old.mesh.vertices.iter().zip(&new.mesh.vertices).enumerate() {
            if !same_support(a, b)
                || !a.body_position.is_finite()
                || !b.body_position.is_finite()
                || !local(a.body_position, old.origin_body)
                    .iter()
                    .all(|p| p.is_finite())
                || !local(b.body_position, new.origin_body)
                    .iter()
                    .all(|p| p.is_finite())
            {
                return Err(Reject::Support);
            }
            let shown = if previous_rows.peek().is_some_and(|row| row.index == index) {
                let row = *previous_rows.next().expect("peeked morph row");
                if row.target != a.body_position {
                    return Err(Reject::Source);
                }
                row.at(previous.expect("rows have a previous owner").shown_alpha)
            } else {
                a.body_position
            };
            changed_confirmed |= a.body_position != b.body_position;
            if !normal_melt(a.body_position, b.body_position, b.body_normal, nominal_m) {
                return Err(Reject::NotMelting);
            }
            from.push(shown);
            if shown == b.body_position {
                continue;
            }
            if !strictly_interior(b) {
                return Err(Reject::Boundary);
            }
            if !normal_melt(shown, b.body_position, b.body_normal, nominal_m) {
                return Err(Reject::NotMelting);
            }
            if deltas.len() == MAX_MOVING_VERTICES {
                return Err(Reject::Capacity);
            }
            deltas.push(Delta {
                index,
                from: shown,
                target: b.body_position,
            });
        }
        if previous_rows.next().is_some() {
            return Err(Reject::Source);
        }
        if deltas.is_empty() {
            return Ok(None);
        }
        for tri in indices.chunks_exact(3) {
            let at = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
            let to = at.map(|i| new.mesh.vertices[i].body_position);
            let start = at.map(|i| from[i]);
            if start == to {
                continue;
            }
            let outward = at
                .iter()
                .map(|&i| new.mesh.vertices[i].direction)
                .sum::<DVec3>()
                .try_normalize()
                .ok_or(Reject::Orientation)?;
            if !preserves_orientation(start, to, outward) {
                return Err(Reject::Orientation);
            }
        }
        // A confirmed revision without a single new local motion must not
        // prolong the active animation. Move the old timing to the new key.
        if !changed_confirmed {
            if let Some(p) = previous {
                return Ok(Some(Self {
                    key: new.key,
                    revision: new.revision,
                    origin_body: new.origin_body,
                    vertex_count: p.vertex_count,
                    index_count: p.index_count,
                    start: p.start,
                    duration: p.duration,
                    shown_alpha: p.shown_alpha,
                    deltas: p.deltas.clone(),
                }));
            }
        }
        Ok(Some(Self {
            key: new.key,
            revision: new.revision,
            origin_body: new.origin_body,
            vertex_count: count,
            index_count: indices.len(),
            start: now,
            duration,
            shown_alpha: 0.0,
            deltas,
        }))
    }

    pub(super) fn next_alpha(&self, now: Duration) -> f64 {
        let t = (now.saturating_sub(self.start).as_secs_f64() / self.duration.as_secs_f64())
            .clamp(0.0, 1.0);
        // Continuous, monotonic easing; frame stalls don't rewind a shape.
        (t * t * (3.0 - 2.0 * t)).max(self.shown_alpha)
    }

    pub(super) fn initial_alpha(&self) -> f64 {
        self.shown_alpha
    }

    /// Apply to the real target shell's chunk-local +XYZ position attribute.
    /// No indices, canonical vertices, UV, tint or collision data mutated.
    /// Start with initial_alpha BEFORE inserting/publishing a replacement Mesh.
    /// On subsequent frames write next_alpha and then commit_shown ONLY if that
    /// position array was actually submitted to the matching active Mesh.
    /// The caller can instead feed these endpoint rows to a future GPU morph.
    pub(super) fn write_positions(
        &self,
        key: K,
        revision: u64,
        alpha: f64,
        positions: &mut [[f32; 3]],
    ) -> bool {
        if key != self.key
            || revision != self.revision
            || positions.len() != self.vertex_count
            || !alpha.is_finite()
            || alpha < self.shown_alpha
            || alpha > 1.0
        {
            return false;
        }
        for row in &self.deltas {
            positions[row.index] = local(row.at(alpha), self.origin_body);
        }
        true
    }

    pub(super) fn commit_shown(&mut self, alpha: f64) -> bool {
        if !alpha.is_finite() || alpha < self.shown_alpha || alpha > 1.0 {
            return false;
        }
        self.shown_alpha = alpha;
        true
    }

    pub(super) fn complete(&self) -> bool {
        self.shown_alpha >= 1.0
    }

    pub(super) fn admit_update(&self, budget: &mut MorphFrameBudget) -> bool {
        budget.admit(self.vertex_count, self.index_count)
    }
}

/// Conservative upload budget: Bevy can re-extract the ENTIRE Mesh after a
/// position-attribute edit. Charge full rows, not merely changed vertices.
/// The existing canonical target publication is never delayed by this budget.
/// Caller uses bounded active slots and rotates by ChunkId each frame.
pub(super) struct MorphFrameBudget {
    vertices_left: usize,
    indices_left: usize,
    batches_left: usize,
}
impl MorphFrameBudget {
    pub(super) fn new(vertices: usize, indices: usize, batches: usize) -> Self {
        Self {
            vertices_left: vertices,
            indices_left: indices,
            batches_left: batches,
        }
    }
    fn admit(&mut self, vertices: usize, indices: usize) -> bool {
        if self.batches_left == 0 || vertices > self.vertices_left || indices > self.indices_left {
            return false;
        }
        self.vertices_left -= vertices;
        self.indices_left -= indices;
        self.batches_left -= 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::WaterKind;

    fn mesh(depth: f64) -> SurfaceMeshData {
        let vertices = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]
            .map(|xy| {
                let support = DVec3::new(xy[0], xy[1], 100.0);
                SurfaceVertex {
                    body_position: support + DVec3::Z * depth,
                    body_normal: DVec3::Z,
                    direction: support.normalize(),
                    uv0: [0.25, 0.25],
                    support_elevation_m: 0.0,
                    moisture: 0.0,
                    water_kind: WaterKind::Dry,
                }
            })
            .to_vec();
        SurfaceMeshData {
            vertices,
            indices: vec![0, 1, 2],
        }
    }
    fn rows(mesh: &SurfaceMeshData, revision: u64) -> ConfirmedRows<'_, u64> {
        ConfirmedRows {
            key: 7,
            revision,
            origin_body: DVec3::Z * 100.0,
            mesh,
        }
    }
    fn positions(mesh: &SurfaceMeshData) -> Vec<[f32; 3]> {
        mesh.vertices
            .iter()
            .map(|v| local(v.body_position, DVec3::Z * 100.0))
            .collect()
    }
    const NOMINAL: f64 = 0.15;
    fn time(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn repeat_receipt_uses_last_published_position_not_elapsed_prediction() {
        let a = mesh(0.15);
        let b = mesh(0.09);
        let c = mesh(0.01);
        let mut first =
            SnowMorph::prepare(rows(&a, 1), rows(&b, 2), None, time(0), time(100), NOMINAL)
                .unwrap()
                .unwrap();
        let mut shown = positions(&b);
        assert!(first.write_positions(7, 2, first.initial_alpha(), &mut shown));
        assert_eq!(shown, positions(&a));
        let alpha = first.next_alpha(time(25));
        assert!(first.write_positions(7, 2, alpha, &mut shown));
        assert!(first.commit_shown(alpha));
        // A skipped frame is NOT a submitted mesh. The replacement at t=90
        // must start exactly where the successful t=25 publication ended.
        let mut second = SnowMorph::prepare(
            rows(&b, 2),
            rows(&c, 3),
            Some(&first),
            time(90),
            time(100),
            NOMINAL,
        )
        .unwrap()
        .unwrap();
        let mut target = positions(&c);
        assert!(second.write_positions(7, 3, second.initial_alpha(), &mut target));
        assert_eq!(target, shown);
        let mut prior = target[0][2];
        for t in (90..=190).step_by(5) {
            let alpha = second.next_alpha(time(t));
            assert!(second.write_positions(7, 3, alpha, &mut target));
            assert!(second.commit_shown(alpha));
            assert!(target[0][2] <= prior && target[0][2] >= positions(&c)[0][2]);
            prior = target[0][2];
        }
        assert!(second.complete());
        assert_eq!(target, positions(&c));
        assert!(!second.write_positions(7, 2, 1.0, &mut target)); // stale
    }

    #[test]
    fn topology_world_edge_and_refreeze_use_exact_path() {
        let a = mesh(0.15);
        let mut b = mesh(0.05);
        b.indices.clear();
        assert_eq!(
            SnowMorph::prepare(rows(&a, 1), rows(&b, 2), None, time(0), time(100), NOMINAL).err(),
            Some(Reject::Topology)
        );
        let mut a = a;
        b = mesh(0.05);
        a.vertices[0].uv0[0] = 0.0;
        b.vertices[0].uv0[0] = 0.0;
        assert_eq!(
            SnowMorph::prepare(rows(&a, 1), rows(&b, 2), None, time(0), time(100), NOMINAL).err(),
            Some(Reject::Boundary)
        );
        a.vertices[0].uv0[0] = 0.25;
        b.vertices[0].uv0[0] = 0.25;
        let mut other = rows(&b, 2);
        other.key = 8;
        assert_eq!(
            SnowMorph::prepare(rows(&a, 1), other, None, time(0), time(100), NOMINAL).err(),
            Some(Reject::Source)
        );
        assert_eq!(
            SnowMorph::prepare(rows(&b, 1), rows(&a, 2), None, time(0), time(100), NOMINAL).err(),
            Some(Reject::NotMelting)
        );
        let mut budget = MorphFrameBudget::new(4, 6, 2);
        assert!(budget.admit(3, 3));
        assert!(!budget.admit(3, 3)); // charge WHOLE mesh, not a few deltas
        assert!(budget.admit(1, 3));
        assert!(!budget.admit(0, 0));
    }
}
