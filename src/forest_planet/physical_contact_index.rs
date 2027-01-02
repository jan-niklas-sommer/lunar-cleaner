use super::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Legacy,
    Indexed,
    Shadow,
}
pub(super) fn mode() -> Mode {
    if cfg!(feature = "shipping") {
        return Mode::Legacy;
    }
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| match std::env::var_os("ALW_CONTACT_QUERY") {
        Some(v) if v == "shadow" => Mode::Shadow,
        Some(v) if v == "1" => Mode::Indexed,
        Some(_) => Mode::Legacy,
        None if std::env::var_os("ALW_ARCHITECTURE_V2").as_deref()
            == Some(std::ffi::OsStr::new("1")) =>
        {
            Mode::Indexed
        }
        None => Mode::Legacy,
    })
}
use bevy::ecs::{
    change_detection::Tick,
    system::{ReadOnlySystemParam, SystemAccess, SystemMeta, SystemParamValidationError},
    world::unsafe_world_cell::UnsafeWorldCell,
};
use bevy::picking::mesh_picking::ray_cast::RayMeshHit;

/// Fresh on every SystemState::get / system invocation. Not a tick comparison:
/// two exclusive updates can mutate the same mesh within one change tick.
#[derive(Default)]
pub(super) struct ReadCut {
    pub synced: Cell<bool>,
    pub rays: RefCell<Vec<(AimRay, Result<Vec<SurfaceHit>, SceneContactError>)>>,
    built: Cell<bool>,
    verified: RefCell<HashSet<AssetId<Mesh>>>,
}
// SAFETY: this parameter accesses no world or system storage. Its entire
// value is constructed afresh, just like PhantomData's SystemParam.
unsafe impl SystemParam for ReadCut {
    type State = ();
    type Item<'w, 's> = Self;
    fn init_state(_: &mut World) {}
    fn init_access(_: &(), _: &mut SystemMeta, _: &mut SystemAccess, _: &mut World) {}
    unsafe fn get_param<'w, 's>(
        _: &'s mut (),
        _: &SystemMeta,
        _: UnsafeWorldCell<'w>,
        _: Tick,
    ) -> Result<Self, SystemParamValidationError> {
        Ok(Self::default())
    }
}
unsafe impl ReadOnlySystemParam for ReadCut {}

type Key = [i32; 3];
const BIN: f64 = 8.;
fn range(lo: Vec3, hi: Vec3, limit: u64) -> Option<(Key, Key)> {
    let mut a = [0; 3];
    let mut b = [0; 3];
    let mut n = 1u64;
    if !lo.is_finite() || !hi.is_finite() {
        return None;
    }
    for i in 0..3 {
        let l = (f64::from(lo[i]) / BIN).floor();
        let h = (f64::from(hi[i]) / BIN).floor();
        if l < -1e8 || h > 1e8 || h < l {
            return None;
        }
        a[i] = l as i32;
        b[i] = h as i32;
        n = n.checked_mul((b[i] - a[i] + 1) as u64)?;
        if n > limit {
            return None;
        }
    }
    Some((a, b))
}
fn bins((a, b): (Key, Key)) -> impl Iterator<Item = Key> {
    (a[0]..=b[0])
        .flat_map(move |x| (a[1]..=b[1]).flat_map(move |y| (a[2]..=b[2]).map(move |z| [x, y, z])))
}
#[derive(Clone, Copy, PartialEq)]
enum Membership {
    Ignore,
    Always,
    Bounded(Key, Key),
}
#[derive(Default)]
pub(super) struct SceneIndex {
    bins: HashMap<Key, HashSet<Entity>>,
    always: HashSet<Entity>,
    rows: HashMap<Entity, (Membership, usize, u64)>,
    version: u64,
}
impl SceneIndex {
    fn remove(&mut self, e: Entity, m: Membership) {
        match m {
            Membership::Always => {
                self.always.remove(&e);
            }
            Membership::Bounded(a, b) => {
                for k in bins((a, b)) {
                    if let Some(es) = self.bins.get_mut(&k) {
                        es.remove(&e);
                        if es.is_empty() {
                            self.bins.remove(&k);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    fn insert(&mut self, e: Entity, m: Membership) {
        match m {
            Membership::Always => {
                self.always.insert(e);
            }
            Membership::Bounded(a, b) => {
                for k in bins((a, b)) {
                    self.bins.entry(k).or_default().insert(e);
                }
            }
            _ => {}
        }
    }
    fn membership(row: ContactRow<'_>, assets: &Assets<Mesh>) -> Membership {
        let (_, mesh, global, vis, aabb, tag, tree, proof, epoch) = row;
        if tag.kind().is_none() || vis.is_some_and(|v| !v.get()) {
            return Membership::Ignore;
        }
        let af = global.affine();
        if !af.is_finite() {
            return Membership::Always;
        }
        if af.matrix3.determinant().abs() <= f32::MIN_POSITIVE {
            return Membership::Ignore;
        }
        // Only index an actual conservative bound that the exact picker
        // itself accepts. Shared mutable snow + unsupported poses stay live.
        let b = match (tag, tree) {
            (SceneContactTag::SolidBlocker, _) | (_, Some(TreeSurface::Caps(_))) => aabb.copied(),
            _ => proof.and_then(|p| p.current(mesh.id(), assets.get(mesh.id())?, epoch, aabb)),
        };
        let Some(b) = b else {
            return Membership::Always;
        };
        let c = af.transform_point3a(b.center);
        let m = af.matrix3;
        let h = m.x_axis.abs() * b.half_extents.x
            + m.y_axis.abs() * b.half_extents.y
            + m.z_axis.abs() * b.half_extents.z;
        if !h.is_finite() || b.half_extents.min_element() < 0. {
            return Membership::Always;
        }
        // A transformed center may suffer cancellation (model coordinates
        // counter-translated at the instance). Bound rounding using term
        // magnitudes, not just the small resulting |center|.
        let center_terms = af.translation.abs()
            + m.x_axis.abs() * b.center.x.abs()
            + m.y_axis.abs() * b.center.y.abs()
            + m.z_axis.abs() * b.center.z.abs();
        let pad = (center_terms + h + bevy::math::Vec3A::ONE) * (64. * f32::EPSILON)
            + bevy::math::Vec3A::splat(0.001);
        range((c - h - pad).into(), (c + h + pad).into(), 32)
            .map_or(Membership::Always, |(a, b)| Membership::Bounded(a, b))
    }
    pub fn sync<'a>(&mut self, rows: impl Iterator<Item = ContactRow<'a>>, assets: &Assets<Mesh>) {
        self.version = self.version.wrapping_add(1);
        if self.version == 0 {
            *self = Self::default();
            self.version = 1;
        }
        for (ordinal, row) in rows.enumerate() {
            let e = row.0;
            let m = Self::membership(row, assets);
            if let Some((old, i, v)) = self.rows.get_mut(&e) {
                *i = ordinal;
                *v = self.version;
                if *old == m {
                    continue;
                }
                let was = *old;
                *old = m;
                self.remove(e, was);
            } else {
                self.rows.insert(e, (m, ordinal, self.version));
            }
            self.insert(e, m);
        }
        let expired = self
            .rows
            .iter()
            .filter_map(|(&e, &(m, _, v))| (v != self.version).then_some((e, m)))
            .collect::<Vec<_>>();
        for (e, m) in expired {
            self.rows.remove(&e);
            self.remove(e, m);
        }
    }
    pub fn candidates(&self, aim: AimRay) -> Option<Vec<Entity>> {
        let o = aim.origin();
        let p = aim.point_at(aim.reach_m());
        let pad = (o.abs() + p.abs() + Vec3::ONE) * (32. * f32::EPSILON) + Vec3::splat(0.001);
        let keys = range(o.min(p) - pad, o.max(p) + pad, 2048)?;
        let mut set = self.always.clone();
        for k in bins(keys) {
            if let Some(es) = self.bins.get(&k) {
                set.extend(es.iter().copied());
            }
        }
        let mut out = set.into_iter().collect::<Vec<_>>();
        // Preserve the exact old encounter order for equal-distance/equal-kind witnesses and errors.
        out.sort_unstable_by_key(|e| self.rows[e].1);
        Some(out)
    }
}

#[derive(Clone, Copy)]
struct Primitive {
    tri: usize,
    lo: Vec3,
    hi: Vec3,
}
struct Node {
    lo: Vec3,
    hi: Vec3,
    span: std::ops::Range<usize>,
    child: Option<(usize, usize)>,
}
struct PhysicalMesh {
    positions: Vec<[f32; 3]>,
    indices: Option<Indices>,
    items: Vec<Primitive>,
    nodes: Vec<Node>,
}
const MIN_BLAS: usize = 48;
const MAX_BLAS: usize = 4096;
impl PhysicalMesh {
    fn new(pos: &[[f32; 3]], ids: Option<&Indices>) -> Option<Self> {
        let len = ids.map_or(pos.len(), Indices::len);
        if len % 3 != 0
            || !(MIN_BLAS..=MAX_BLAS).contains(&(len / 3))
            || pos.len() > 3 * MAX_BLAS
            || pos.iter().any(|p| !Vec3::from(*p).is_finite())
        {
            return None;
        }
        let mut items = Vec::with_capacity(len / 3);
        for tri in 0..len / 3 {
            let at = |j: usize| match ids {
                None => j,
                Some(Indices::U16(v)) => v[j] as usize,
                Some(Indices::U32(v)) => v[j] as usize,
            };
            let a = Vec3::from(*pos.get(at(tri * 3))?);
            let b = Vec3::from(*pos.get(at(tri * 3 + 1))?);
            let c = Vec3::from(*pos.get(at(tri * 3 + 2))?);
            items.push(Primitive {
                tri,
                lo: a.min(b).min(c),
                hi: a.max(b).max(c),
            });
        }
        let mut s = Self {
            positions: pos.to_vec(),
            indices: ids.cloned(),
            items,
            nodes: Vec::new(),
        };
        s.build(0, len / 3);
        Some(s)
    }
    fn build(&mut self, a: usize, b: usize) -> usize {
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for x in &self.items[a..b] {
            lo = lo.min(x.lo);
            hi = hi.max(x.hi);
        }
        let id = self.nodes.len();
        self.nodes.push(Node {
            lo,
            hi,
            span: a..b,
            child: None,
        });
        if b - a > 12 {
            let d = hi - lo;
            let k = if d.x >= d.y && d.x >= d.z {
                0
            } else if d.y >= d.z {
                1
            } else {
                2
            };
            let m = a + (b - a) / 2;
            self.items[a..b].select_nth_unstable_by(m - a, |x, y| {
                (x.lo[k] * 0.5 + x.hi[k] * 0.5)
                    .total_cmp(&(y.lo[k] * 0.5 + y.hi[k] * 0.5))
                    .then(x.tri.cmp(&y.tri))
            });
            let l = self.build(a, m);
            let r = self.build(m, b);
            self.nodes[id].child = Some((l, r));
        }
        id
    }
    fn same(&self, pos: &[[f32; 3]], ids: Option<&Indices>) -> bool {
        self.positions.len() == pos.len()
            && self
                .positions
                .iter()
                .zip(pos)
                .all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits))
            && match (&self.indices, ids) {
                (None, None) => true,
                (Some(Indices::U16(a)), Some(Indices::U16(b))) => a == b,
                (Some(Indices::U32(a)), Some(Indices::U32(b))) => a == b,
                _ => false,
            }
    }
    fn vertex(&self, j: usize) -> usize {
        match &self.indices {
            None => j,
            Some(Indices::U16(v)) => v[j] as usize,
            Some(Indices::U32(v)) => v[j] as usize,
        }
    }
    // Use the ORIGINAL library intersection on a subset in original order.
    // Nearest local-distance comparisons and triangle-index ties are exactly Bevy's.
    fn cast(&self, ray: Ray3d, model: &Affine3A, reach: f32) -> Result<Option<RayMeshHit>, ()> {
        let inv = model.inverse();
        let ro = inv.transform_point3(ray.origin);
        let rd = inv.transform_vector3(*ray.direction);
        if !ro.is_finite() || !rd.is_finite() {
            return Err(());
        }
        let extent = rd.abs() * reach;
        if !extent.is_finite() {
            return Err(());
        }
        let mut list = Vec::new();
        let mut stack = vec![0];
        while let Some(i) = stack.pop() {
            let n = &self.nodes[i];
            let pad = (ro.abs() + extent + n.lo.abs() + n.hi.abs() + Vec3::ONE)
                * (64. * f32::EPSILON)
                + Vec3::splat(1e-5);
            // Slab test in f64 with outward padding; no 0*infinity at planar faces.
            let (mut near, mut far) = (0f64, f64::from(reach));
            for k in 0..3 {
                let l = f64::from(n.lo[k]) - f64::from(pad[k]);
                let h = f64::from(n.hi[k]) + f64::from(pad[k]);
                let o = f64::from(ro[k]);
                let d = f64::from(rd[k]);
                if d == 0. {
                    if o < l || o > h {
                        near = 1.;
                        far = 0.;
                        break;
                    }
                } else {
                    let t = (l - o) / d;
                    let u = (h - o) / d;
                    near = near.max(t.min(u));
                    far = far.min(t.max(u));
                }
            }
            if far < near {
                continue;
            }
            if let Some((l, r)) = n.child {
                stack.push(r);
                stack.push(l);
            } else {
                list.extend(self.items[n.span.clone()].iter().map(|p| p.tri));
            }
        }
        if list.is_empty() {
            return Ok(None);
        }
        list.sort_unstable();
        let indices = list
            .iter()
            .flat_map(|t| {
                [
                    self.vertex(3 * t) as u32,
                    self.vertex(3 * t + 1) as u32,
                    self.vertex(3 * t + 2) as u32,
                ]
            })
            .collect::<Vec<_>>();
        let mut hit = ray_mesh_intersection(
            ray,
            model,
            &self.positions,
            None,
            Some(&indices),
            None,
            Backfaces::Include,
        );
        if let Some(h) = &mut hit {
            let id = h.triangle_index.ok_or(())?;
            h.triangle_index = Some(*list.get(id).ok_or(())?);
        }
        Ok(hit)
    }
}

#[derive(Default)]
pub(super) struct MeshBank {
    meshes: HashMap<AssetId<Mesh>, Arc<PhysicalMesh>>,
    owner_stamps: HashMap<AssetId<Mesh>, (Entity, ContactGeometryEpoch, usize)>,
    tris: usize,
}
impl MeshBank {
    pub fn cast(
        &mut self,
        cut: &ReadCut,
        id: AssetId<Mesh>,
        mesh: &Mesh,
        owner: Option<(Entity, ContactGeometryEpoch, usize)>,
        aim: AimRay,
        ray: Ray3d,
        xf: &Affine3A,
        budget: &mut usize,
    ) -> Option<Result<Option<RayMeshHit>, MeshContactError>> {
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            return None;
        }
        let VertexAttributeValues::Float32x3(p) =
            mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()?
        else {
            return None;
        };
        let ids = mesh.try_indices_option().ok()?;
        let len = ids.map_or(p.len(), Indices::len);
        let triangles = len / 3;
        if len % 3 != 0 || !(MIN_BLAS..=MAX_BLAS).contains(&triangles) || p.len() > 3 * MAX_BLAS {
            return None;
        }
        if *budget < triangles {
            return Some(Err(MeshContactError::WorkLimit));
        }
        let mut verified = cut.verified.borrow_mut();
        if !verified.contains(&id) || !self.meshes.contains_key(&id) {
            // The private publisher revokes its previously verified shape
            // before mutation; unlike authored shared assets it has an actual
            // monotone generation. Reuse it across reads without an array scan.
            let certified = owner.is_some()
                && self.owner_stamps.get(&id) == owner.as_ref()
                && self.meshes.contains_key(&id);
            if !certified && !self.meshes.get(&id).is_some_and(|s| s.same(p, ids)) {
                // One bounded cold mesh preparation per borrowed scene. Other
                // misses take the original exact picker, never a delayed hit.
                if cut.built.replace(true) {
                    return None;
                }
                let s = PhysicalMesh::new(p, ids)?;
                if let Some(old) = self.meshes.remove(&id) {
                    self.tris -= old.items.len();
                }
                // Bounded per SystemState, no global lock or unbounded retention.
                if self.meshes.len() >= 24 || self.tris + triangles > 32768 {
                    self.meshes.clear();
                    self.owner_stamps.clear();
                    verified.clear();
                    self.tris = 0;
                }
                self.tris += triangles;
                self.meshes.insert(id, Arc::new(s));
            }
            if let Some(stamp) = owner {
                self.owner_stamps.insert(id, stamp);
            } else {
                self.owner_stamps.remove(&id);
            }
            verified.insert(id);
        }
        let hit = self.meshes.get(&id)?.cast(ray, xf, aim.reach_m()).ok()?;
        *budget -= triangles;
        Some(Ok(hit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::SystemState;

    #[test]
    fn exact_original_triangle_and_barycentrics_survive_partition_ties_and_nonuniform_scale() {
        let mut positions = Vec::new();
        // Two coincident triangles at x=0, widely scattered triangles elsewhere.
        for n in 0..96 {
            let x = if n == 9 || n == 77 {
                0.
            } else {
                (n + 1) as f32 * 2.
            };
            positions.extend([[x, 0., 0.], [x + 1., 0., 0.], [x, 1., 0.]]);
        }
        let xf = Affine3A::from_scale_rotation_translation(
            Vec3::new(1.7, -0.75, 2.1),
            Quat::from_rotation_y(0.31),
            Vec3::new(2., 3., 5.),
        );
        let ray = Ray3d::new(
            xf.transform_point3(Vec3::new(0.2, 0.2, -1.)),
            Dir3::new(xf.transform_vector3(Vec3::Z)).unwrap(),
        );
        for ind in [
            None,
            Some(Indices::U16((0..positions.len() as u16).collect())),
            Some(Indices::U32((0..positions.len() as u32).collect())),
        ] {
            let shape = PhysicalMesh::new(&positions, ind.as_ref()).unwrap();
            let a = shape.cast(ray, &xf, 3.).unwrap().unwrap();
            let b = ray_mesh_intersection::<u32>(
                ray,
                &xf,
                &positions,
                None,
                None,
                None,
                Backfaces::Include,
            )
            .unwrap();
            assert_eq!(a.triangle_index, Some(9));
            assert_eq!(
                (
                    a.triangle_index,
                    a.barycentric_coords,
                    a.triangle,
                    a.point,
                    a.distance
                ),
                (
                    b.triangle_index,
                    b.barycentric_coords,
                    b.triangle,
                    b.point,
                    b.distance
                )
            );
            assert!(shape.cast(ray, &xf, 0.01).unwrap().is_none());
        }
    }

    #[test]
    fn spatial_bins_drop_removed_rows_and_include_new_pose_without_render_frames() {
        let mut world = World::new();
        let mut assets = Assets::<Mesh>::default();
        let h = assets.add(Mesh::from(Cuboid::new(1., 1., 1.)));
        world.insert_resource(assets);
        let b = Aabb::from_min_max(Vec3::splat(-0.5), Vec3::splat(0.5));
        let e = world
            .spawn((
                Mesh3d(h.clone()),
                GlobalTransform::from_translation(Vec3::Z),
                b,
                SceneContactTag::SolidBlocker,
            ))
            .id();
        let mut param = SystemState::<SceneContactQuery>::new(&mut world);
        let mut index = SceneIndex::default();
        let aim = AimRay::new(Vec3::ZERO, Vec3::Z, 2.).unwrap();
        {
            let q = param.get(&world).unwrap();
            index.sync(q.tagged.iter(), &q.meshes);
            assert!(index.candidates(aim).unwrap().contains(&e));
            q.cut.synced.set(true);
        }
        *world.get_mut::<GlobalTransform>(e).unwrap() =
            GlobalTransform::from_translation(Vec3::splat(50.));
        {
            let q = param.get(&world).unwrap();
            assert!(!q.cut.synced.get());
            index.sync(q.tagged.iter(), &q.meshes);
            assert!(!index.candidates(aim).unwrap().contains(&e));
        }
        world.despawn(e);
        let q = param.get(&world).unwrap();
        index.sync(q.tagged.iter(), &q.meshes);
        assert!(index.rows.is_empty());
        assert!(index.bins.is_empty());
    }
}
