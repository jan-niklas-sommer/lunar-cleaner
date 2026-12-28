//! E286: real authored frost siblings in the isolated asset testfield.
//! No FrostSurface, wallet, network or production state is touched.
use crate::asset_testfield_snow::TestFieldHeatInput;
use bevy::{
    camera::primitives::Aabb,
    math::Affine3A,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
    transform::TransformSystems,
    world_serialization::{WorldInstance, WorldInstanceSpawner},
};
use std::collections::{BTreeMap, BTreeSet};

/// The painted `*_frost_lod0.glb` sibling, never the ordinary base GLB.
#[derive(Component)]
pub struct TestShellRoot;
/// Actual paired base GLB; both roots have the same direct display parent.
#[derive(Component)]
pub struct TestShellBaseRoot;

const MAX_BASE_TRIANGLES: usize = 250_000;
const MAX_PAIR_SHELL_VERTICES: usize = 100_000;
const MAX_RAY_M: f32 = 35.0;
const CLEAR: f32 = 0.0001;
const THAW_SECONDS: f32 = 0.50;

#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct TestShellStats {
    pub pairs: usize,
    pub shell_meshes: usize,
    pub paired_support_vertices: usize,
    pub authored_support_vertices: usize,
    pub icicles: usize,
    pub changed_meshes: usize,
    pub hit: bool,
    pub blocked: bool,
}
#[derive(Resource, Default)]
struct ShellField {
    pairs: BTreeMap<Entity, Pair>,
    unsupported: BTreeSet<Entity>,
}
#[derive(Clone, Copy, Debug)]
struct Bounds {
    min: Vec3,
    max: Vec3,
}
impl Bounds {
    fn new() -> Self {
        Self {
            min: Vec3::splat(f32::INFINITY),
            max: Vec3::splat(f32::NEG_INFINITY),
        }
    }
    fn include(&mut self, p: Vec3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }
    fn overlaps(self, rhs: Self) -> bool {
        self.min.cmple(rhs.max).all() && self.max.cmpge(rhs.min).all()
    }
    fn sphere(self, p: Vec3, r: f32) -> bool {
        self.min.cmple(p + Vec3::splat(r)).all() && self.max.cmpge(p - Vec3::splat(r)).all()
    }
    fn ray(self, origin: Vec3, direction: Vec3, cap: f32) -> bool {
        let mut lo: f32 = 0.;
        let mut hi = cap;
        for k in 0..3 {
            if direction[k].abs() < 1e-8 {
                if origin[k] < self.min[k] || origin[k] > self.max[k] {
                    return false;
                }
            } else {
                let a = (self.min[k] - origin[k]) / direction[k];
                let b = (self.max[k] - origin[k]) / direction[k];
                lo = lo.max(a.min(b));
                hi = hi.min(a.max(b));
                if lo > hi {
                    return false;
                }
            }
        }
        hi >= 0.
    }
}
#[derive(Clone, Copy)]
struct Triangle {
    vertices: [Vec3; 3],
    bounds: Bounds,
}
impl Triangle {
    fn new(vertices: [Vec3; 3]) -> Self {
        let mut bounds = Bounds::new();
        for p in vertices {
            bounds.include(p);
        }
        Self { vertices, bounds }
    }
}
struct Pair {
    base: Entity,
    solid: Vec<Triangle>,
    bounds: Bounds,
    sources: Vec<Source>,
}
struct Source {
    entity: Entity,
    original: Handle<Mesh>,
    original_aabb: Option<Aabb>,
    original_visibility: Option<Visibility>,
    owned: Option<Handle<Mesh>>,
    rest: Vec<Vec3>,
    target: Vec<Vec3>,
    rest_world: Vec<Vec3>,
    live_world: Vec<Vec3>,
    transform: Affine3A,
    triangles: Vec<[usize; 3]>,
    remaining: Vec<f32>,
    bounds: Bounds,
    ice: bool,
    paired: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CaptureError {
    Pending,
    Unsupported,
}

pub fn install(app: &mut App) {
    app.init_resource::<ShellField>()
        .init_resource::<TestShellStats>()
        .add_systems(PostUpdate, tick_shells.after(TransformSystems::Propagate));
}
fn ready(world: &World, root: Entity) -> bool {
    world.get::<WorldInstance>(root).is_some_and(|i| {
        world
            .get_resource::<WorldInstanceSpawner>()
            .is_some_and(|s| s.instance_is_ready(**i))
    })
}
fn descendants(world: &World, root: Entity) -> Result<Vec<Entity>, CaptureError> {
    let mut result = Vec::new();
    let mut stack = vec![root];
    while let Some(e) = stack.pop() {
        if result.len() >= 8192 {
            return Err(CaptureError::Unsupported);
        }
        if world
            .get::<Visibility>(e)
            .is_some_and(|v| *v == Visibility::Hidden)
        {
            continue;
        }
        result.push(e);
        if let Some(children) = world.get::<Children>(e) {
            stack.extend(children.iter());
        }
    }
    Ok(result)
}
fn positions(mesh: &Mesh) -> Option<Vec<Vec3>> {
    match mesh.attribute(Mesh::ATTRIBUTE_POSITION)? {
        VertexAttributeValues::Float32x3(v) => {
            Some(v.iter().copied().map(Vec3::from_array).collect())
        }
        _ => None,
    }
}
fn triangles(mesh: &Mesh, n: usize) -> Option<Vec<[usize; 3]>> {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return None;
    }
    let ids: Vec<_> = mesh
        .indices()
        .map_or_else(|| (0..n).collect(), |i| i.iter().collect());
    if ids.len() % 3 != 0 || ids.iter().any(|&i| i >= n) {
        return None;
    }
    Some(ids.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect())
}
fn affine(world: &World, e: Entity) -> Result<Affine3A, CaptureError> {
    world
        .get::<GlobalTransform>(e)
        .map(GlobalTransform::affine)
        .ok_or(CaptureError::Pending)
}
fn anchor(world: &World, mut e: Entity, root: Entity) -> Option<(Entity, bool)> {
    for _ in 0..64 {
        if e == root {
            return None;
        }
        if let Some(name) = world.get::<Name>(e).map(Name::as_str) {
            if name.starts_with("Eiszapfen_") {
                return Some((e, true));
            }
            if name.starts_with("Frost_") {
                return Some((e, false));
            }
        }
        e = world.get::<ChildOf>(e)?.parent();
    }
    None
}
fn y_on_triangle(triangle: [Vec3; 3], point: Vec3) -> Option<f32> {
    let a = triangle[0].xz();
    let b = triangle[1].xz() - a;
    let c = triangle[2].xz() - a;
    let q = point.xz() - a;
    let d = b.perp_dot(c);
    if d.abs() < 1e-8 {
        return None;
    }
    let i = q.perp_dot(c) / d;
    let j = b.perp_dot(q) / d;
    (i >= -1e-5 && j >= -1e-5 && i + j <= 1. + 1e-5).then_some(
        triangle[0].y + (triangle[1].y - triangle[0].y) * i + (triangle[2].y - triangle[0].y) * j,
    )
}
/// Two-sided actual triangle hit; bounding boxes only prune, never select.
fn hit_triangle(origin: Vec3, direction: Vec3, vertices: [Vec3; 3], cap: f32) -> Option<f32> {
    let a = vertices[1] - vertices[0];
    let b = vertices[2] - vertices[0];
    let p = direction.cross(b);
    let det = a.dot(p);
    if det.abs() < 1e-8 {
        return None;
    }
    let inv = det.recip();
    let t = origin - vertices[0];
    let u = t.dot(p) * inv;
    if !(-1e-5..=1.00001).contains(&u) {
        return None;
    }
    let q = t.cross(a);
    let v = direction.dot(q) * inv;
    if v < -1e-5 || u + v > 1.00001 {
        return None;
    }
    let dist = b.dot(q) * inv;
    (dist >= 0.001 && dist <= cap && dist.is_finite()).then_some(dist)
}
fn collect_base(world: &World, base: Entity) -> Result<(Vec<Triangle>, Bounds), CaptureError> {
    let meshes = world.resource::<Assets<Mesh>>();
    let mut tris = Vec::new();
    let mut all = Bounds::new();
    for e in descendants(world, base)? {
        let Some(h) = world.get::<Mesh3d>(e) else {
            continue;
        };
        let m = meshes.get(&h.0).ok_or(CaptureError::Pending)?;
        let Some(p) = positions(m) else {
            continue;
        };
        let Some(ids) = triangles(m, p.len()) else {
            continue;
        };
        let x = affine(world, e)?;
        if tris.len() + ids.len() > MAX_BASE_TRIANGLES {
            return Err(CaptureError::Unsupported);
        }
        let points: Vec<_> = p.iter().map(|&v| x.transform_point3(v)).collect();
        for id in ids {
            let vertices = id.map(|i| points[i]);
            if vertices.iter().any(|v| !v.is_finite()) {
                continue;
            }
            for v in vertices {
                all.include(v);
            }
            tris.push(Triangle::new(vertices));
        }
    }
    if tris.is_empty() {
        return Err(CaptureError::Unsupported);
    }
    Ok((tris, all))
}
/// Author's Frost_* local +Y is the coating normal. Match real support
/// triangles in that plane; a curved overhang with no direct support uses the
/// explicitly authored plane, never arbitrary world Y or whole-model scale.
fn support_targets(
    rest: &[Vec3],
    transform: Affine3A,
    plane: Affine3A,
    solid: &[Triangle],
    ice: bool,
) -> Result<(Vec<Vec3>, usize), CaptureError> {
    let world_to_plane = plane.inverse();
    let world_to_mesh = transform.inverse();
    let mesh_to_plane = world_to_plane * transform;
    let coords: Vec<_> = rest
        .iter()
        .map(|&v| mesh_to_plane.transform_point3(v))
        .collect();
    if coords.iter().any(|p| !p.is_finite()) {
        return Err(CaptureError::Unsupported);
    }
    let mut ext = Bounds::new();
    for &p in &coords {
        ext.include(p);
    }
    if ice {
        // The GLB node origin is the eave attachment. Retract toward that
        // original anchor, including width (not toward a mesh centroid).
        if ext.min.y >= -0.05 || ext.max.y > 0.25 {
            return Err(CaptureError::Unsupported);
        }
        let a = world_to_mesh.transform_point3(plane.transform_point3(Vec3::ZERO));
        return Ok((vec![a; rest.len()], 0));
    }
    if ext.min.y < -0.20 || ext.min.y > 0.035 || ext.max.y <= 0.005 || ext.max.y > 1.5 {
        return Err(CaptureError::Unsupported);
    }
    // Candidate triangle clipping by world-space shell box is cheap before
    // exact plane-space projection. Include the authored contact margin.
    let mut wb = Bounds::new();
    let local_lo = ext.min - Vec3::new(0.02, 0.12, 0.02);
    let local_hi = ext.max + Vec3::new(0.02, 0.04, 0.02);
    for x in [local_lo.x, local_hi.x] {
        for y in [local_lo.y, local_hi.y] {
            for z in [local_lo.z, local_hi.z] {
                wb.include(plane.transform_point3(Vec3::new(x, y, z)));
            }
        }
    }
    let candidates: Vec<_> = solid
        .iter()
        .filter(|t| t.bounds.overlaps(wb))
        .filter_map(|t| {
            let p = t.vertices.map(|v| world_to_plane.transform_point3(v));
            let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
            (n.y.abs() > 0.25).then_some(p)
        })
        .collect();
    let mut paired = 0;
    let mut target = Vec::with_capacity(coords.len());
    for q in coords {
        // Sheet normals and true surface height rather than global Y. A
        // source bottom already buried in base never moves outward.
        let support = candidates
            .iter()
            .filter_map(|&t| y_on_triangle(t, q))
            .filter(|&y| y >= ext.min.y - 0.09 && y <= ext.max.y + 0.025 && y <= q.y + 0.06)
            .max_by(f32::total_cmp);
        if support.is_some() {
            paired += 1;
        }
        let y = if q.y <= 0.0 {
            q.y
        } else {
            support.unwrap_or(0.).min(q.y)
        };
        target.push(world_to_mesh.transform_point3(plane.transform_point3(Vec3::new(q.x, y, q.z))));
    }
    if paired == 0 {
        // Some authored caps overhang a plank/rounded chimney. Accept only
        // their explicitly checked near-zero plane, never inferred orientation.
        if ext.min.y > 0.015 {
            return Err(CaptureError::Unsupported);
        }
    }
    Ok((target, paired))
}
fn capture_pair(world: &World, frost: Entity, base: Entity) -> Result<Pair, CaptureError> {
    if !ready(world, frost) || !ready(world, base) {
        return Err(CaptureError::Pending);
    }
    let (solid, mut bounds) = collect_base(world, base)?;
    let meshes = world.resource::<Assets<Mesh>>();
    let materials = world.resource::<Assets<StandardMaterial>>();
    let mut sources = Vec::new();
    let mut total = 0;
    for e in descendants(world, frost)? {
        let Some(h) = world.get::<Mesh3d>(e) else {
            continue;
        };
        let Some((datum, ice)) = anchor(world, e, frost) else {
            continue;
        };
        let m = meshes.get(&h.0).ok_or(CaptureError::Pending)?;
        let Some(mat) = world.get::<MeshMaterial3d<StandardMaterial>>(e) else {
            continue;
        };
        let mat = materials.get(&mat.0).ok_or(CaptureError::Pending)?;
        if !matches!(mat.alpha_mode, AlphaMode::Opaque) {
            continue;
        }
        let Some(rest) = positions(m) else {
            continue;
        };
        let Some(triangles) = triangles(m, rest.len()) else {
            continue;
        };
        if rest.is_empty() || triangles.is_empty() {
            continue;
        }
        total += rest.len();
        if total > MAX_PAIR_SHELL_VERTICES {
            return Err(CaptureError::Unsupported);
        }
        let transform = affine(world, e)?;
        let plane = affine(world, datum)?;
        let Ok((target, paired)) = support_targets(&rest, transform, plane, &solid, ice) else {
            continue;
        };
        let rest_world: Vec<_> = rest
            .iter()
            .map(|&v| transform.transform_point3(v))
            .collect();
        let mut own = Bounds::new();
        for p in rest_world
            .iter()
            .copied()
            .chain(target.iter().map(|&v| transform.transform_point3(v)))
        {
            own.include(p);
            bounds.include(p);
        }
        sources.push(Source {
            entity: e,
            original: h.0.clone(),
            original_aabb: world.get::<Aabb>(e).cloned(),
            original_visibility: world.get::<Visibility>(e).copied(),
            owned: None,
            target,
            remaining: vec![1.; rest.len()],
            live_world: rest_world.clone(),
            rest,
            rest_world,
            transform,
            triangles,
            bounds: own,
            ice,
            paired,
        });
    }
    if sources.is_empty() {
        return Err(CaptureError::Unsupported);
    }
    Ok(Pair {
        base,
        solid,
        bounds,
        sources,
    })
}
fn nearest_solid_data(
    solid: &[Triangle],
    bounds: Bounds,
    origin: Vec3,
    direction: Vec3,
    mut cap: f32,
) -> Option<f32> {
    if !bounds.ray(origin, direction, cap) {
        return None;
    }
    let mut result = None;
    for t in solid {
        if t.bounds.ray(origin, direction, cap) {
            if let Some(d) = hit_triangle(origin, direction, t.vertices, cap) {
                cap = d;
                result = Some(d);
            }
        }
    }
    result
}
fn nearest_solid(pair: &Pair, origin: Vec3, direction: Vec3, cap: f32) -> Option<f32> {
    nearest_solid_data(&pair.solid, pair.bounds, origin, direction, cap)
}
fn nearest_source(source: &Source, origin: Vec3, direction: Vec3, mut cap: f32) -> Option<f32> {
    if !source.bounds.ray(origin, direction, cap) {
        return None;
    }
    let mut result = None;
    for t in &source.triangles {
        if t.iter().all(|&i| source.remaining[i] <= CLEAR) {
            continue;
        }
        if let Some(d) = hit_triangle(origin, direction, t.map(|i| source.live_world[i]), cap) {
            cap = d;
            result = Some(d);
        }
    }
    result
}
fn reset_source(world: &mut World, s: &mut Source) {
    if let Some(h) = s.owned.take() {
        if let Ok(mut e) = world.get_entity_mut(s.entity) {
            e.insert(Mesh3d(s.original.clone()));
            if let Some(v) = s.original_visibility {
                e.insert(v);
            } else {
                e.remove::<Visibility>();
            }
            if let Some(a) = s.original_aabb.clone() {
                e.insert(a);
            } else {
                e.remove::<Aabb>();
            }
        }
        world.resource_mut::<Assets<Mesh>>().remove(h.id());
    }
    s.remaining.fill(1.);
    s.live_world.clone_from(&s.rest_world);
}
fn deform(world: &mut World, s: &mut Source, centre: Vec3, radius: f32, dt: f32) -> bool {
    let step = dt.min(0.1) / THAW_SECONDS;
    let weight = |p: Vec3| {
        let d = p.distance(centre) / radius;
        if d >= 1. {
            0.
        } else {
            let q = (1. - d).clamp(0., 1.);
            q * q * (3. - 2. * q)
        }
    };
    let mut changed = false;
    let ice_weight = if s.ice {
        s.live_world.iter().copied().map(weight).fold(0., f32::max)
    } else {
        0.
    };
    for (i, v) in s.remaining.iter_mut().enumerate() {
        let w = if s.ice {
            ice_weight
        } else {
            weight(s.live_world[i])
        };
        if w <= 0. || *v <= CLEAR {
            continue;
        }
        let old = *v;
        *v = (*v - step * w).max(0.);
        if *v <= CLEAR {
            *v = 0.;
        }
        changed |= old != *v;
    }
    if !changed {
        return false;
    }
    let points: Vec<_> = s
        .rest
        .iter()
        .zip(&s.target)
        .zip(&s.remaining)
        .map(|((&p, &t), &r)| t.lerp(p, r))
        .collect();
    for (w, p) in s.live_world.iter_mut().zip(&points) {
        *w = s.transform.transform_point3(*p);
    }
    let indices: Vec<u32> = s
        .triangles
        .iter()
        .filter(|t| !t.iter().all(|&i| s.remaining[i] <= CLEAR))
        .flat_map(|t| t.iter().map(|&i| i as u32))
        .collect();
    let all_clear = indices.is_empty();
    let coords: Vec<[f32; 3]> = points.iter().map(|p| p.to_array()).collect();
    let mut assets = world.resource_mut::<Assets<Mesh>>();
    let h = if let Some(h) = s.owned.clone() {
        h
    } else {
        let Some(original) = assets.get(&s.original).cloned() else {
            return false;
        };
        let h = assets.add(original);
        s.owned = Some(h.clone());
        h
    };
    let Some(mut m) = assets.get_mut(&h) else {
        return false;
    };
    // Preserve authored UV, normal maps, tangents, materials and opacity. Only
    // geometry changes. Fully collapsed faces have no drawn indices, never an
    // alpha mask or random triangle removal while they retain thickness.
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, coords);
    m.insert_indices(Indices::U32(indices));
    drop(m);
    drop(assets);
    let mut local = Bounds::new();
    for &p in &points {
        local.include(p);
    }
    if let Ok(mut e) = world.get_entity_mut(s.entity) {
        if all_clear {
            e.insert(Visibility::Hidden);
        }
        e.insert((
            Mesh3d(h),
            Aabb::from_min_max(local.min - Vec3::splat(1e-5), local.max + Vec3::splat(1e-5)),
        ));
    }
    true
}
fn update(world: &mut World, field: &mut ShellField, input: TestFieldHeatInput) -> TestShellStats {
    let existing: BTreeMap<Entity, Entity> = world
        .query_filtered::<(Entity, &ChildOf), With<TestShellBaseRoot>>()
        .iter(world)
        .map(|(e, p)| (p.parent(), e))
        .collect();
    let roots: Vec<_> = world
        .query_filtered::<(Entity, &ChildOf), With<TestShellRoot>>()
        .iter(world)
        .map(|(e, p)| (e, p.parent()))
        .collect();
    let live: BTreeSet<_> = roots.iter().map(|(e, _)| *e).collect();
    let old: Vec<_> = field
        .pairs
        .keys()
        .copied()
        .filter(|e| !live.contains(e))
        .collect();
    for e in old {
        if let Some(mut pair) = field.pairs.remove(&e) {
            for s in &mut pair.sources {
                reset_source(world, s);
            }
        }
    }
    field.unsupported.retain(|e| live.contains(e));
    // Bound per-frame initial capture. Any later scene can still become ready.
    for (frost, parent) in roots {
        if field.pairs.contains_key(&frost) || field.unsupported.contains(&frost) {
            continue;
        }
        let Some(&base) = existing.get(&parent) else {
            continue;
        };
        match capture_pair(world, frost, base) {
            Ok(pair) => {
                field.pairs.insert(frost, pair);
                break;
            }
            Err(CaptureError::Unsupported) => {
                field.unsupported.insert(frost);
                break;
            }
            Err(CaptureError::Pending) => continue,
        }
    }
    let mut stats = TestShellStats {
        pairs: field.pairs.len(),
        ..default()
    };
    for p in field.pairs.values() {
        for s in &p.sources {
            stats.shell_meshes += 1;
            stats.paired_support_vertices += s.paired;
            stats.authored_support_vertices += if s.ice { 0 } else { s.rest.len() - s.paired };
            stats.icicles += usize::from(s.ice);
        }
    }
    if input.reset {
        for p in field.pairs.values_mut() {
            for s in &mut p.sources {
                if s.owned.is_some() {
                    stats.changed_meshes += 1;
                }
                reset_source(world, s);
            }
        }
        return stats;
    }
    if !input.held
        || !input.origin.is_finite()
        || !input.direction.is_finite()
        || !input.radius_m.is_finite()
        || !input.dt_s.is_finite()
        || input.radius_m <= 0.
        || input.dt_s <= 0.
    {
        return stats;
    }
    let Some(direction) = input.direction.try_normalize() else {
        return stats;
    };
    let mut hit = None;
    let mut cap = MAX_RAY_M;
    for (&id, p) in &field.pairs {
        if !p.bounds.ray(input.origin, direction, cap) {
            continue;
        }
        for (index, s) in p.sources.iter().enumerate() {
            if let Some(d) = nearest_source(s, input.origin, direction, cap) {
                cap = d;
                hit = Some((id, index));
            }
        }
    }
    let Some((id, index)) = hit else {
        return stats;
    };
    // Paired original geometry occludes the shell, including another row.
    if field
        .pairs
        .values()
        .any(|p| nearest_solid(p, input.origin, direction, (cap - 0.002).max(0.)).is_some())
    {
        stats.blocked = true;
        return stats;
    }
    let centre = input.origin + direction * cap;
    let radius = input.radius_m.clamp(0.04, 4.0);
    let Some(pair) = field.pairs.get_mut(&id) else {
        return stats;
    };
    if world.get_entity(pair.base).is_err() {
        return stats;
    }
    stats.hit = true;
    for (i, s) in pair.sources.iter_mut().enumerate() {
        if !s.bounds.sphere(centre, radius) {
            continue;
        }
        // Adjacent caps or icicles can thaw together, but a second side behind
        // the base is not affected merely because it shares a scene.
        if i != index {
            let p = s
                .live_world
                .iter()
                .copied()
                .min_by(|a, b| {
                    a.distance_squared(centre)
                        .total_cmp(&b.distance_squared(centre))
                })
                .unwrap_or(centre);
            let delta = p - input.origin;
            let dist = delta.length();
            if dist > 0.005
                && nearest_solid_data(
                    &pair.solid,
                    pair.bounds,
                    input.origin,
                    delta / dist,
                    (dist - 0.015).max(0.),
                )
                .is_some()
            {
                continue;
            }
        }
        if deform(world, s, centre, radius, input.dt_s) {
            stats.changed_meshes += 1;
        }
    }
    stats
}
fn tick_shells(world: &mut World) {
    let Some(input) = world.get_resource::<TestFieldHeatInput>().copied() else {
        return;
    };
    world.resource_scope(|world, mut field: Mut<ShellField>| {
        let stats = update(world, &mut field, input);
        *world.resource_mut::<TestShellStats>() = stats;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_triangle_and_plane_support_are_local() {
        let tri = [
            Vec3::new(-1., 0., -1.),
            Vec3::new(1., 0., -1.),
            Vec3::new(0., 0., 1.),
        ];
        assert_eq!(hit_triangle(Vec3::Y, Vec3::NEG_Y, tri, 2.), Some(1.));
        assert!(hit_triangle(Vec3::new(0.9, 1., 0.9), Vec3::NEG_Y, tri, 2.).is_none());
        let rest = vec![
            Vec3::new(0., 0.08, 0.),
            Vec3::new(0., 0., 0.),
            Vec3::new(0.2, 0.10, 0.),
        ];
        let tilt =
            Affine3A::from_rotation_translation(Quat::from_rotation_z(0.6), Vec3::new(3., 2., -5.));
        let base = Triangle::new(tri.map(|p| tilt.transform_point3(p)));
        let (target, n) = support_targets(&rest, tilt, tilt, &[base], false).unwrap();
        assert_eq!(n, 3);
        assert!(target[0].distance(Vec3::ZERO) < 1e-5);
        assert!((target[2] - Vec3::new(0.2, 0., 0.)).length() < 1e-5);
        let ice = vec![
            Vec3::ZERO,
            Vec3::new(0.1, -1., 0.),
            Vec3::new(-0.1, -0.5, 0.1),
        ];
        let (target, _) = support_targets(&ice, tilt, tilt, &[], true).unwrap();
        assert!(target.iter().all(|p| p.length() < 1e-5));
    }
}
