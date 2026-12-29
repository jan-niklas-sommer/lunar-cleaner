//! E286: collision from actual loaded static house/hangar GLB triangles.
//! No production planet/collider state. A root AABB is only a BVH broad phase;
//! authored door openings remain OPEN when no actual triangle spans them.
use bevy::{
    mesh::{PrimitiveTopology, VertexAttributeValues},
    prelude::*,
    transform::TransformSystems,
    world_serialization::{WorldInstance, WorldInstanceSpawner},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Component)]
pub struct TestFieldSolidRoot;
const EYE_M: f32 = 1.68;
const RADIUS: f32 = 0.30;
const HEAD_SEGMENT: f32 = 0.16;
const CLEARANCE: f32 = 0.004;
const SWEEP_STEP: f32 = 0.075;
const MAX_STEPS: usize = 512;
const MAX_ROOT_TRIANGLES: usize = 500_000;

#[path = "triangle_surface_collision.rs"]
mod triangle_surface_collision;
use triangle_surface_collision::{Bounds, Geometry, Triangle, segment_triangle_sq};

#[derive(Resource, Default)]
pub struct TestFieldCollision {
    roots: BTreeMap<Entity, Geometry>,
    failed: BTreeSet<Entity>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CaptureError {
    Pending,
    Unsupported,
}

pub fn install(app: &mut App) {
    app.init_resource::<TestFieldCollision>()
        .add_systems(PostUpdate, capture.after(TransformSystems::Propagate));
}
fn collect(world: &World, root: Entity) -> Result<Geometry, CaptureError> {
    if !world.get::<WorldInstance>(root).is_some_and(|i| {
        world
            .get_resource::<WorldInstanceSpawner>()
            .is_some_and(|s| s.instance_is_ready(**i))
    }) {
        return Err(CaptureError::Pending);
    }
    let Some(meshes) = world.get_resource::<Assets<Mesh>>() else {
        return Err(CaptureError::Pending);
    };
    let mut stack = vec![root];
    let mut visited = 0;
    let mut triangles = Vec::new();
    while let Some(entity) = stack.pop() {
        visited += 1;
        if visited > 16_384 {
            return Err(CaptureError::Unsupported);
        }
        if world
            .get::<Visibility>(entity)
            .is_some_and(|v| *v == Visibility::Hidden)
        {
            continue;
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter());
        }
        let Some(h) = world.get::<Mesh3d>(entity) else {
            continue;
        };
        let mesh = meshes.get(&h.0).ok_or(CaptureError::Pending)?;
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            continue;
        }
        let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        let tr = world
            .get::<GlobalTransform>(entity)
            .ok_or(CaptureError::Pending)?;
        let vertices: Vec<_> = p
            .iter()
            .map(|&v| tr.transform_point(Vec3::from_array(v)))
            .collect();
        let ids: Vec<_> = mesh
            .indices()
            .map_or_else(|| (0..vertices.len()).collect(), |v| v.iter().collect());
        if ids.len() % 3 != 0 || ids.iter().any(|&i| i >= vertices.len()) {
            return Err(CaptureError::Unsupported);
        }
        if triangles.len() + ids.len() / 3 > MAX_ROOT_TRIANGLES {
            return Err(CaptureError::Unsupported);
        }
        for face in ids.chunks_exact(3) {
            if let Some(t) =
                Triangle::new([vertices[face[0]], vertices[face[1]], vertices[face[2]]])
            {
                triangles.push(t);
            }
        }
    }
    Geometry::new(triangles).ok_or(CaptureError::Unsupported)
}
fn capture(world: &mut World) {
    let roots: BTreeSet<_> = world
        .query_filtered::<Entity, With<TestFieldSolidRoot>>()
        .iter(world)
        .collect();
    world.resource_scope(|world, mut collision: Mut<TestFieldCollision>| {
        collision.roots.retain(|e, _| roots.contains(e));
        collision.failed.retain(|e| roots.contains(e));
        // Static catalog geometry is captured atomically per root only after
        // actual scene readiness and global transform propagation.
        for root in roots {
            if collision.roots.contains_key(&root) || collision.failed.contains(&root) {
                continue;
            }
            match collect(world, root) {
                Ok(mesh) => {
                    let label = world
                        .get::<Name>(root)
                        .map(Name::as_str)
                        .unwrap_or("house/hangar");
                    println!(
                        "E286 COLLISIONS_READY root={root:?} name={label} triangles={}",
                        mesh.triangles.len()
                    );
                    collision.roots.insert(root, mesh);
                    break;
                }
                Err(CaptureError::Pending) => continue,
                Err(CaptureError::Unsupported) => {
                    warn!(
                        "E286: actual solid root {:?} has no supported collision triangles",
                        root
                    );
                    collision.failed.insert(root);
                    break;
                }
            }
        }
    });
}
fn capsule(eye: Vec3) -> (Vec3, Vec3, Bounds) {
    let a = eye - Vec3::Y * (EYE_M - RADIUS);
    let b = eye - Vec3::Y * HEAD_SEGMENT;
    (
        a,
        b,
        Bounds {
            min: a.min(b) - Vec3::splat(RADIUS),
            max: a.max(b) + Vec3::splat(RADIUS),
        },
    )
}
fn floor_y(t: [Vec3; 3], x: f32, z: f32) -> Option<(f32, f32)> {
    let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
    let ny = n.y.abs();
    if ny < 0.65 {
        return None;
    }
    let a = t[0].xz();
    let b = t[1].xz() - a;
    let c = t[2].xz() - a;
    let q = Vec2::new(x, z) - a;
    let d = b.perp_dot(c);
    if d.abs() < 1e-8 {
        return None;
    }
    let i = q.perp_dot(c) / d;
    let j = b.perp_dot(q) / d;
    if i < -1e-5 || j < -1e-5 || i + j > 1. + 1e-5 {
        return None;
    }
    let y = t[0].y + i * (t[1].y - t[0].y) + j * (t[2].y - t[0].y);
    Some((y, ny))
}
impl TestFieldCollision {
    pub fn ready_roots(&self) -> usize {
        self.roots.len()
    }
    pub fn triangle_count(&self) -> usize {
        self.roots.values().map(|g| g.triangles.len()).sum()
    }
    pub fn is_clear(&self, eye: Vec3) -> bool {
        if !eye.is_finite() {
            return false;
        }
        let (a, b, bounds) = capsule(eye);
        let radius_sq = (RADIUS - CLEARANCE).powi(2);
        !self
            .roots
            .values()
            .any(|g| g.visit(bounds, |t| segment_triangle_sq(a, b, t.points) < radius_sq))
    }
    /// Endpoint teleport is intentional, but never into a wall. Use nearest
    /// clear candidate in the destination's vicinity or retain old pose.
    pub fn safe_teleport(&self, old_eye: Vec3, desired_eye: Vec3) -> Vec3 {
        if self.is_clear(desired_eye) {
            return desired_eye;
        }
        if desired_eye.is_finite() {
            for k in 1..=8 {
                let r = k as f32 * 0.25;
                for i in 0..24 {
                    let a = i as f32 * std::f32::consts::TAU / 24.;
                    let candidate = desired_eye + Vec3::new(a.cos() * r, 0., a.sin() * r);
                    if self.is_clear(candidate) {
                        return candidate;
                    }
                }
            }
        }
        old_eye
    }
    fn walk_target(&self, old: Vec3, mut next: Vec3) -> Vec3 {
        let foot = old.y - EYE_M;
        let lo = (foot - 0.35).max(-0.15);
        let hi = foot + 0.32;
        let query = Bounds {
            min: Vec3::new(next.x - 0.001, lo, next.z - 0.001),
            max: Vec3::new(next.x + 0.001, hi, next.z + 0.001),
        };
        let mut surface = if lo <= 0. && hi >= 0. {
            Some((0., 1.))
        } else {
            None
        };
        for g in self.roots.values() {
            g.visit(query, |t| {
                if let Some((y, n)) = floor_y(t.points, next.x, next.z) {
                    if (lo..=hi).contains(&y) && surface.is_none_or(|(best, _)| y > best) {
                        surface = Some((y, n));
                    }
                }
                false
            });
        }
        // Sphere bottom on a tilted actual surface needs slightly more
        // vertical separation than the plane's centre-line height.
        next.y = surface.map_or((foot - 0.16).max(0.) + EYE_M, |(y, n)| {
            y + EYE_M + RADIUS * (n.recip() - 1.)
        });
        next
    }
    fn candidate(&self, old: Vec3, delta: Vec3, walking: bool) -> Vec3 {
        let p = old + delta;
        if walking { self.walk_target(old, p) } else { p }
    }
    fn move_step(&self, old: Vec3, delta: Vec3, walking: bool) -> Vec3 {
        let next = self.candidate(old, delta, walking);
        if self.is_clear(next) {
            return next;
        }
        let mut at = old;
        // Sliding: do not discard the entire movement vector at a wall. Each
        // axis is independently swept in the same bounded substep.
        let order = if delta.x.abs() >= delta.z.abs() {
            [0, 2, 1]
        } else {
            [2, 0, 1]
        };
        for axis in order {
            if walking && axis == 1 {
                continue;
            }
            let mut part = Vec3::ZERO;
            part[axis] = delta[axis];
            if part.length_squared() < 1e-12 {
                continue;
            }
            let p = self.candidate(at, part, walking);
            if self.is_clear(p) {
                at = p;
                continue;
            }
            // Reach the near contact rather than sticking one entire substep
            // away. The capsule remains clear at every accepted midpoint.
            let mut l = 0.;
            let mut r = 1.;
            for _ in 0..7 {
                let mid = (l + r) * 0.5;
                let p = self.candidate(at, part * mid, walking);
                if self.is_clear(p) {
                    l = mid;
                } else {
                    r = mid;
                }
            }
            let p = self.candidate(at, part * l, walking);
            if self.is_clear(p) {
                at = p;
            }
        }
        at
    }
    fn sweep(&self, old_eye: Vec3, desired_eye: Vec3, walking: bool) -> Vec3 {
        if !old_eye.is_finite() || !desired_eye.is_finite() {
            return old_eye;
        }
        // Existing contact from a newly loaded scene: try moving out, but
        // never accept a position still inside the actual mesh.
        if !self.is_clear(old_eye) {
            return self.safe_teleport(old_eye, desired_eye);
        }
        let mut delta = desired_eye - old_eye;
        if walking {
            delta.y = 0.;
        }
        let length = delta.length();
        if !length.is_finite() {
            return old_eye;
        }
        if length < 1e-6 {
            return old_eye;
        }
        // Cap work on a mistaken teleport passed to a movement API; callers
        // have a separate checked intentional teleport entry point.
        let max_distance = SWEEP_STEP * MAX_STEPS as f32;
        if length > max_distance {
            delta *= max_distance / length;
        }
        let n = (delta.length() / SWEEP_STEP).ceil().max(1.) as usize;
        let step = delta / n as f32;
        let mut at = old_eye;
        for _ in 0..n {
            at = self.move_step(at, step, walking);
        }
        at
    }
    /// Three-dimensional swept capsule (free inspection flight as well as
    /// ordinary motion), with solid surfaces including roofs and ceilings.
    pub fn resolve(&self, old_eye: Vec3, desired_eye: Vec3) -> Vec3 {
        self.sweep(old_eye, desired_eye, false)
    }
    /// Walk movement follows the nearest actually supported floor/ramp in a
    /// bounded step height rather than forcibly flattening eye Y to 1.68 m.
    pub fn resolve_walk(&self, old_eye: Vec3, desired_eye: Vec3) -> Vec3 {
        self.sweep(old_eye, desired_eye, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn quad(a: Vec3, b: Vec3, c: Vec3, d: Vec3, out: &mut Vec<Triangle>) {
        out.push(Triangle::new([a, b, c]).unwrap());
        out.push(Triangle::new([a, c, d]).unwrap());
    }
    fn wall(x0: f32, x1: f32, z: f32, out: &mut Vec<Triangle>) {
        quad(
            Vec3::new(x0, 0., z),
            Vec3::new(x1, 0., z),
            Vec3::new(x1, 2.5, z),
            Vec3::new(x0, 2.5, z),
            out,
        );
    }
    fn geometry(triangles: Vec<Triangle>) -> TestFieldCollision {
        let mut w = World::new();
        let e = w.spawn_empty().id();
        TestFieldCollision {
            roots: BTreeMap::from([(e, Geometry::new(triangles).unwrap())]),
            failed: BTreeSet::new(),
        }
    }
    #[test]
    fn exact_wall_door_slide_and_no_tunneling() {
        let mut tris = Vec::new();
        wall(-8., -0.65, 0., &mut tris);
        wall(0.65, 8., 0., &mut tris);
        let c = geometry(tris);
        let eye = |x, z| Vec3::new(x, EYE_M, z);
        let stopped = c.resolve(eye(-3., -8.), eye(-3., 8.));
        assert!(stopped.z <= -RADIUS + CLEARANCE + 0.001 && stopped.z >= -0.4);
        assert!(c.is_clear(stopped));
        let doorway = c.resolve(eye(0., -3.), eye(0., 3.));
        assert!(doorway.distance(eye(0., 3.)) < 0.001);
        let slid = c.resolve(eye(-5., -0.5), eye(-2., 1.5));
        assert!(slid.z <= -RADIUS + CLEARANCE + 0.001);
        assert!(slid.x > -2.05);
        assert!(c.is_clear(slid));
        assert!(!c.is_clear(eye(-3., 0.)));
        assert!(c.is_clear(c.safe_teleport(eye(-3., -2.), eye(-3., 0.))));
        let back = c.resolve(eye(3., 7.), eye(3., -7.));
        assert!(back.z >= RADIUS - CLEARANCE - 0.001);
        assert!(c.is_clear(back));
    }
    #[test]
    fn walk_support_follows_actual_ramp_and_flight_blocks_roof() {
        let mut tris = Vec::new();
        quad(
            Vec3::new(-2., 0., -3.),
            Vec3::new(2., 0., -3.),
            Vec3::new(2., 1.2, 0.),
            Vec3::new(-2., 1.2, 0.),
            &mut tris,
        );
        quad(
            Vec3::new(-2., 1.2, 0.),
            Vec3::new(2., 1.2, 0.),
            Vec3::new(2., 1.2, 3.),
            Vec3::new(-2., 1.2, 3.),
            &mut tris,
        );
        quad(
            Vec3::new(-2., 3.5, 0.),
            Vec3::new(2., 3.5, 0.),
            Vec3::new(2., 3.5, 3.),
            Vec3::new(-2., 3.5, 3.),
            &mut tris,
        );
        let c = geometry(tris);
        let a = Vec3::new(0., EYE_M, -3.3);
        let end = c.resolve_walk(a, Vec3::new(0., EYE_M, 1.));
        assert!(end.z > 0.9 && end.y > 2.8 && c.is_clear(end), "{end:?}");
        let fly = c.resolve(Vec3::new(0., 5.5, 1.), Vec3::new(0., 2.8, 1.));
        assert!(fly.y > 4.8 && c.is_clear(fly), "{fly:?}");
    }
}
