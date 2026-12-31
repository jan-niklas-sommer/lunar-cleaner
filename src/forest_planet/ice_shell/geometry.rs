//! A watertight lift of the *actual* visible triangles, in DecorBodyPose space.
//! Never edit the original mesh, its glTF normals, materials or scene graph.
use super::super::{
    PointKey, point_key, positions, push_split, relative_transform, triangles, visible_node,
};
use super::*;
use crate::global_object_frost::{MAX_OBJECT_VERTEX_SAMPLES, canonical_site};
use bevy::{
    asset::RenderAssetUsages,
    gltf::{GltfMaterialName, GltfMeshName},
    mesh::{Indices, PrimitiveTopology},
};
use std::collections::HashMap;
#[path = "exterior.rs"]
mod exterior;
use exterior::Exterior;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Family {
    Wood,
    Rock,
    House(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Sample {
    pub base: Vec3,
    pub lift: Vec3,
    normal: Vec3,
    frost: f32,
    thickness: f32,
    pub shown: f32,
    target: f32,
}
impl Sample {
    pub fn rest(self) -> Vec3 {
        self.base + self.lift
    }
    pub fn live(self) -> Vec3 {
        self.base + self.lift * self.shown
    }
    fn midpoint(self, b: Self) -> Self {
        Self {
            base: (self.base + b.base) * 0.5,
            lift: (self.lift + b.lift) * 0.5,
            normal: (self.normal + b.normal)
                .try_normalize()
                .unwrap_or(self.normal),
            frost: (self.frost + b.frost) * 0.5,
            thickness: (self.thickness + b.thickness) * 0.5,
            shown: (self.shown + b.shown) * 0.5,
            target: (self.target + b.target) * 0.5,
        }
    }
}

#[derive(Default, Clone)]
pub(super) struct Skin {
    pub vertices: Vec<Sample>,
    pub tris: Vec<[u32; 3]>,
}

fn edge(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

#[derive(Default)]
struct Builder {
    welded: HashMap<PointKey, u32>,
    // Stored in the original stable glTF order. Hash lookups never determine
    // vertex numbering, winding or the first-hit triangle order.
    points: Vec<Vec3>,
    tris: Vec<[u32; 3]>,
}
impl Builder {
    fn push(&mut self, p: [Vec3; 3]) {
        if (p[1] - p[0]).cross(p[2] - p[0]).length_squared() < 1e-18 {
            return;
        }
        let t = p.map(|v| {
            *self.welded.entry(point_key(v)).or_insert_with(|| {
                let i = self.points.len() as u32;
                self.points.push(v);
                i
            })
        });
        if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
            self.tris.push(t);
        }
    }

    fn finish(self, width: f32) -> Option<Skin> {
        if self.tris.is_empty() || self.points.len() > MAX_OBJECT_VERTEX_SAMPLES {
            return None;
        }
        let mut normals = vec![Vec3::ZERO; self.points.len()];
        let mut edges = HashMap::<_, usize>::new();
        for t in &self.tris {
            let p = t.map(|i| self.points[i as usize]);
            let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
            for k in 0..3 {
                // Angle-weighting keeps the highlight continuous across UV,
                // paint and bark seams, including a long diagonal on one side.
                let a = p[(k + 1) % 3] - p[k];
                let b = p[(k + 2) % 3] - p[k];
                normals[t[k] as usize] += n * a.angle_between(b);
                *edges.entry(edge(t[k], t[(k + 1) % 3])).or_default() += 1;
            }
        }
        let mut skin = Skin {
            vertices: self
                .points
                .into_iter()
                .zip(normals)
                .map(|(p, n)| {
                    let normal = n.try_normalize().unwrap_or(Vec3::Y);
                    let frost = 0.5
                        + 0.27 * (p.dot(Vec3::new(1.7, 3.8, 1.3))).sin()
                        + 0.16 * (p.dot(Vec3::new(-6.3, 1.4, 4.2))).cos()
                        + 0.07 * (p.dot(Vec3::new(8.9, 10.4, -5.7))).sin();
                    // Existing cap geometry remains the outer layer of upward
                    // faces. Most of the thickness reads on the exposed flanks.
                    let thickness = (0.60 + 0.4 * frost) * (1. - 0.54 * normal.y.max(0.).powi(2));
                    Sample {
                        base: p,
                        lift: normal * (width * thickness),
                        normal,
                        frost,
                        thickness,
                        shown: 1.,
                        target: 1.,
                    }
                })
                .collect(),
            tris: self.tris,
        };
        skin.limit_folds();
        // Roll open boundary loops down onto their exact supports. In
        // particular a cut at a doorway must not leave a floating sheet.
        let mut seam = HashMap::new();
        for i in 0..skin.tris.len() {
            let t = skin.tris[i];
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if edges[&edge(a, b)] != 1 {
                    continue;
                }
                let [aa, bb] = [a, b].map(|j| {
                    *seam.entry(j).or_insert_with(|| {
                        let v = skin.vertices[j as usize];
                        let id = skin.vertices.len() as u32;
                        skin.vertices.push(Sample {
                            lift: Vec3::ZERO,
                            thickness: 0.,
                            ..v
                        });
                        id
                    })
                });
                skin.tris.extend([[b, a, aa], [b, aa, bb]]);
            }
        }
        (skin.vertices.len() <= MAX_OBJECT_VERTEX_SAMPLES).then_some(skin)
    }
}

/// E342 detached export uses *the actual production shell Builder*. The
/// lift, weld, fold limiter and rest positions are identical to the native
/// shell. Boundary closure skirts are presentation-only sidewalls and do not
/// get counted as another layer of the same exposed frost.
pub(super) fn original_cabin_rest_skin<'a>(model:&str, cfg:IceSettings,
    rows:impl IntoIterator<Item=(&'a str,&'a str,[Vec3;3])>)->Option<Vec<[Vec3;3]>>{
    cfg.validate().ok()?;
    let filter=Exterior::for_model(model)?;
    let mut b=Builder::default();
    for (mesh,material,tri) in rows{
        if mesh!="Root"||!filter.accepts_material(material){continue;}
        if tri.iter().any(|p|!p.is_finite()){return None;}
        filter.emit(material,tri,|piece|b.push(piece));
        if b.points.len()>MAX_OBJECT_VERTEX_SAMPLES||b.tris.len()>262_144{return None;}
    }
    let outer=b.tris.len();
    let skin=b.finish(cfg.haus_m)?;
    Some(skin.tris.get(..outer)?.iter().map(|tri|tri.map(|i|skin.vertices[i as usize].rest())).collect())
}

impl Skin {
    /// Evaluate every corner of the three independent 0..1 lift weights.
    /// The signed projected area is multi-affine, hence no intermediate
    /// combination can be worse. Reduce only vertices of offending faces.
    fn limit_folds(&mut self) {
        for _ in 0..16 {
            let mut changed = false;
            for t in &self.tris {
                let v = t.map(|i| self.vertices[i as usize]);
                let [a, b, c] = v.map(|p| p.base);
                let area = (b - a).cross(c - a);
                let floor = 0.08 * area.length_squared();
                if (1..8).any(|mask| {
                    let [p, q, r] = [0, 1, 2].map(|k| {
                        if mask & (1 << k) != 0 {
                            v[k].rest()
                        } else {
                            v[k].base
                        }
                    });
                    (q - p).cross(r - p).dot(area) < floor
                }) {
                    for &i in t {
                        let p = &mut self.vertices[i as usize];
                        p.lift *= 0.5;
                        p.thickness *= 0.5;
                    }
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    pub(super) fn from_scene(
        w: &World,
        root: Entity,
        base: Entity,
        family: Family,
        cfg: IceSettings,
    ) -> Option<Self> {
        let (width, outer) = match family {
            Family::Wood => (cfg.baum_m, None),
            Family::Rock => (cfg.fels_m, None),
            Family::House(model) => (cfg.haus_m, Some(Exterior::for_model(model)?)),
        };
        let mut b = Builder::default();
        let meshes = w.resource::<Assets<Mesh>>();
        let mut stack = vec![base];
        while let Some(e) = stack.pop() {
            if !visible_node(w, e) {
                continue;
            }
            if let Some(children) = w.get::<Children>(e) {
                stack.extend(children.iter());
            }
            let Some(h) = w.get::<Mesh3d>(e) else {
                continue;
            };
            if w.get::<SceneContactTag>(e) != Some(&SceneContactTag::SolidBlocker) {
                continue;
            }
            let name = w.get::<GltfMaterialName>(e).map_or("", |n| n.0.as_str());
            if let Some(filter) = &outer {
                if w.get::<GltfMeshName>(e).is_none_or(|n| n.0 != "Root")
                    || !filter.accepts_material(name)
                {
                    continue;
                }
            }
            let mesh = meshes.get(&h.0)?;
            let transform = relative_transform(w, e, root)?;
            let verts = positions(mesh)?;
            let flip = transform.matrix3.determinant() < 0.;
            for mut t in triangles(mesh, verts.len())? {
                if flip {
                    t.swap(1, 2);
                }
                let p = t.map(|i| transform.transform_point3(Vec3::from_array(verts[i as usize])));
                if p.iter().any(|v| !v.is_finite()) {
                    return None;
                }
                if let Some(f) = &outer {
                    f.emit(name, p, |q| b.push(q));
                } else {
                    b.push(p);
                }
            }
        }
        b.finish(width)
    }

    pub(super) fn mesh(&self) -> Option<Mesh> {
        let mut indices = Vec::with_capacity(self.tris.len() * 3);
        for t in &self.tris {
            if t.iter().any(|&i| self.vertices[i as usize].shown > CLEAR) {
                indices.extend_from_slice(t);
            }
        }
        if indices.is_empty() {
            return None;
        }
        let mut p = Vec::with_capacity(self.vertices.len());
        let mut n = Vec::with_capacity(p.capacity());
        let mut uv = Vec::with_capacity(p.capacity());
        let mut data = Vec::with_capacity(p.capacity());
        for v in &self.vertices {
            p.push(v.live().to_array());
            n.push(v.normal.to_array());
            uv.push(v.rest().xz().to_array());
            data.push([v.thickness * v.shown, v.frost, v.rest().y, v.shown]);
        }
        Some(
            Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, n)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, data)
            .with_inserted_indices(Indices::U32(indices)),
        )
    }

    /// Split affected faces in the immutable frozen frame. Neighbours split
    /// the identical edge too. The box is broad phase only. ALL coverage
    /// (including that of the new samples) is read from the canonical marks.
    fn refine(&mut self, scale: Vec3, changed: &[&ObjectMarkEntry]) {
        for _ in 0..10 {
            let mut selected = HashMap::<_, Option<u32>>::new();
            for t in &self.tris {
                let p = t.map(|i| self.vertices[i as usize].rest() * scale);
                let mut detail = f32::INFINITY;
                for m in changed {
                    if super::super::overlaps(p, m) {
                        detail = detail.min((m.radius_m * 0.25).min(super::super::DETAIL_M));
                    }
                }
                if !detail.is_finite() {
                    continue;
                }
                for k in 0..3 {
                    let j = (k + 1) % 3;
                    if p[k].distance_squared(p[j]) > detail * detail {
                        selected.insert(edge(t[k], t[j]), None);
                    }
                }
            }
            if selected.is_empty()
                || selected.len() + self.vertices.len() > MAX_OBJECT_VERTEX_SAMPLES
            {
                break;
            }
            let mut result = Vec::with_capacity(self.tris.len() + selected.len() * 2);
            for &t in &self.tris {
                let mid = [0, 1, 2].map(|k| {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    let slot = selected.get_mut(&edge(a, b))?;
                    Some(*slot.get_or_insert_with(|| {
                        let m = self.vertices[a as usize].midpoint(self.vertices[b as usize]);
                        let id = self.vertices.len() as u32;
                        self.vertices.push(m);
                        id
                    }))
                });
                push_split(&mut result, t, mid);
            }
            self.tris = result;
        }
    }

    pub(super) fn confirm(
        &mut self,
        g: ActiveObjectGeometry,
        pose: DecorBodyPose,
        marks: &dyn ConfirmedObjectFrostRead,
        changed: &[&ObjectMarkEntry],
        fresh: bool,
    ) -> Option<()> {
        self.refine(pose.scale, changed);
        for v in &mut self.vertices {
            let site = canonical_site(g, pose, v.rest().as_dvec3()).ok()?;
            v.target = marks.coverage_at(&site)?;
            if !(0.0..=1.0).contains(&v.target) {
                return None;
            }
            if fresh {
                v.shown = v.target;
            }
        }
        Some(())
    }
    pub(super) fn advance(&mut self, step: f32) -> bool {
        let mut moving = false;
        for v in &mut self.vertices {
            let delta = v.target - v.shown;
            if delta.abs() <= step {
                v.shown = v.target;
            } else {
                v.shown += step.copysign(delta);
                moving = true;
            }
        }
        moving
    }
}

#[cfg(test)]
#[path = "source_tests.rs"]
mod source_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        global_decor_stream::DecorLod,
        global_object_frost::{GlobalObjectMarks, ObjectMarkSnapshot, ObjectSurface},
        layout::VegetationId,
    };
    use bevy::math::DVec3;

    fn patch() -> Skin {
        let mut b = Builder::default();
        let [a, b0, c, d] = [
            Vec3::new(-1., -1., 0.),
            Vec3::new(1., -1., 0.),
            Vec3::new(1., 1., 0.),
            Vec3::new(-1., 1., 0.),
        ];
        b.push([a, b0, c]);
        b.push([a, c, d]);
        b.finish(0.04).unwrap()
    }
    fn geometry() -> ActiveObjectGeometry {
        ActiveObjectGeometry {
            id: DecorId::Vegetation(VegetationId(74)),
            lod: DecorLod::Lod0,
            surface: ObjectSurface::VegetationSnow,
            root: Entity::PLACEHOLDER,
            scene: Entity::PLACEHOLDER,
            mesh: Entity::PLACEHOLDER,
            slot: Entity::PLACEHOLDER,
        }
    }
    fn proof(radius_m: f32, point_m: Vec3) -> (GlobalObjectMarks, ObjectMarkEntry) {
        let e = ObjectMarkEntry {
            id: geometry().id,
            point_m,
            radius_m,
        };
        let m = GlobalObjectMarks::from_snapshot(
            ObjectMarkSnapshot {
                revision: 1,
                entries: vec![e.clone()],
            },
            |id| id == geometry().id,
        )
        .unwrap();
        (m, e)
    }
    fn pose() -> DecorBodyPose {
        let f = LocalFrame::from_radial(DVec3::Y * 2000., DVec3::Y).unwrap();
        let mut p = DecorBodyPose::from_frame(f);
        p.scale = Vec3::splat(1.25);
        p
    }
    #[test]
    fn original_coordinates_are_welded_once_and_the_cut_edges_return_to_the_support() {
        let skin = patch();
        assert_eq!(skin.vertices.len(), 8);
        assert_eq!(skin.tris.len(), 10);
        let mut width = 0.;
        for v in &skin.vertices[..4] {
            assert!(v.lift.length() > 0. && v.lift.length() <= 0.04);
            assert!(v.normal.dot(Vec3::Z) > 0.99);
            width += v.lift.length();
        }
        assert!(
            skin.vertices
                .iter()
                .take(4)
                .any(|v| (v.lift.length() - width * 0.25).abs() > 1e-4)
        );
        for v in &skin.vertices[4..] {
            assert_eq!(v.live(), v.base);
        }
        let mut edges = HashMap::<_, usize>::new();
        for t in skin.tris {
            for i in 0..3 {
                *edges.entry(edge(t[i], t[(i + 1) % 3])).or_default() += 1;
            }
        }
        assert_eq!(edges.values().filter(|&&count| count == 1).count(), 4);
        assert!(
            edges
                .iter()
                .filter(|&(_, &count)| count == 1)
                .all(|(&(a, b), _)| a >= 4 && b >= 4)
        );
    }
    #[test]
    fn ten_centimetre_mark_inside_long_triangle_recedes_locally_and_reloads_settled() {
        let mut skin = patch();
        let template = skin.clone();
        let (m, e) = proof(0.1, Vec3::new(0.29, -0.43, 0.04));
        let p = pose();
        skin.confirm(geometry(), p, &m, &[&e], false).unwrap();
        let i = skin
            .vertices
            .iter()
            .position(|v| v.target == 0.)
            .expect("small local hole");
        let center = skin.vertices[i];
        assert_eq!(center.live(), center.rest());
        assert!(skin.advance(0.5));
        assert_eq!(skin.vertices[i].shown, 0.5);
        assert!(skin.vertices[i].live().z < center.rest().z);
        assert!(!skin.advance(0.5));
        assert_eq!(skin.vertices[i].live(), center.base);
        assert_eq!(skin.vertices[i].rest(), center.rest());
        assert!(skin.vertices[..4].iter().all(|v| v.shown == 1.));
        assert!(skin.vertices.iter().any(|v| v.shown > 0. && v.shown < 1.));
        let live = skin.mesh().unwrap();
        assert!(live.indices().unwrap().len() < skin.tris.len() * 3);
        assert_eq!(template.vertices.len(), 8);
        let mut revisit = template;
        revisit.confirm(geometry(), p, &m, &[&e], true).unwrap();
        assert_eq!(positions(&live), positions(&revisit.mesh().unwrap()));
        assert!(!revisit.advance(0.1));
    }
    #[test]
    fn entirely_clear_patch_no_longer_publishes_any_mesh_or_triangle() {
        let mut skin = patch();
        let (m, e) = proof(1., Vec3::ZERO);
        let mut p = pose();
        p.scale = Vec3::splat(0.10);
        skin.confirm(geometry(), p, &m, &[&e], true).unwrap();
        assert!(skin.mesh().is_none());
    }
    #[test]
    fn narrow_authored_bevels_keep_their_winding_at_partial_thaw() {
        let mut b = Builder::default();
        let a = Vec3::ZERO;
        let z = Vec3::Z * 0.001;
        let y = Vec3::Y;
        b.push([a, y, z]);
        b.push([a, z, -y]);
        b.push([a, -y, Vec3::X]);
        b.push([a, Vec3::X, y]);
        let skin = b.finish(0.04).unwrap();
        for t in &skin.tris[..4] {
            let v = t.map(|i| skin.vertices[i as usize]);
            let [a, b, c] = v.map(|p| p.base);
            let area = (b - a).cross(c - a);
            for mask in 0..8 {
                let [a, b, c] = [0, 1, 2].map(|i| {
                    if mask & (1 << i) != 0 {
                        v[i].rest()
                    } else {
                        v[i].base
                    }
                });
                assert!((b - a).cross(c - a).dot(area) > 0.);
            }
        }
    }
}
