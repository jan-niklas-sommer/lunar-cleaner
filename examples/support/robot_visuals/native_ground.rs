//! Read-only display contact with the already published globe meshes.
//! Never used to buy, authorize, steer or thaw. Missing data means the
//! original, radial display pose for all three levels.
use super::*;
use bevy::{asset::AssetId, mesh::Indices};

// Keep only bounds of contiguous index blocks. Terrain and its refined
// snow patches are emitted in spatially coherent runs. All triangle reads
// go to the installed Mesh, with no second set of vertices or indices.
const LEAF: usize = 32;

struct Surface<'a> {
    points: &'a [[f32; 3]],
    faces: &'a [[u32; 3]],
}

impl<'a> Surface<'a> {
    fn read(mesh: &'a Mesh) -> Option<Self> {
        // SurfaceMeshData::to_bevy_mesh owns both native layouts.
        let VertexAttributeValues::Float32x3(points) =
            mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()?
        else {
            return None;
        };
        let Indices::U32(indices) = mesh.try_indices().ok()? else {
            return None;
        };
        let (faces, tail) = indices.as_chunks::<3>();
        (!faces.is_empty() && tail.is_empty()).then_some(Self { points, faces })
    }

    fn point(&self, i: u32) -> Option<Vec3> {
        self.points.get(i as usize).copied().map(Vec3::from_array)
    }

    // Intersect the axle's local Y line with the outward-facing triangle.
    // Both positive and negative corrections are meaningful on a slope.
    fn height(&self, face: usize, pad: Vec3, axes: Mat3) -> Option<f32> {
        let &[i, j, k] = self.faces.get(face)?;
        let local = |i| self.point(i).map(|p| axes * (p - pad));
        let a = local(i)?;
        let b = local(j)? - a;
        let c = local(k)? - a;
        let normal = b.cross(c);
        if normal.y <= 1e-10 {
            return None;
        }
        let u = (-a).cross(c).y / normal.y;
        let v = b.cross(-a).y / normal.y;
        let y = normal.dot(a) / normal.y;
        (u >= -1e-5 && v >= -1e-5 && u + v <= 1.00001 && y.is_finite()).then_some(y)
    }
}

#[derive(Default)]
struct Layer {
    mesh: Option<AssetId<Mesh>>,
    bounds: Vec<(Vec3, Vec3)>,
}

impl Layer {
    fn bind(&mut self, mesh: Option<AssetId<Mesh>>) {
        if self.mesh != mesh {
            self.mesh = mesh;
            self.bounds.clear();
        }
    }

    fn index(&mut self, surface: &Surface) -> Option<()> {
        let leaves = surface.faces.len().div_ceil(LEAF).next_power_of_two();
        let empty = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        self.bounds.resize(2 * leaves, empty);
        for (i, chunk) in surface.faces.chunks(LEAF).enumerate() {
            let (mut lo, mut hi) = empty;
            for &j in chunk.iter().flatten() {
                let p = surface.point(j)?;
                lo = lo.min(p);
                hi = hi.max(p);
            }
            self.bounds[leaves + i] = (lo, hi);
        }
        for i in (1..leaves).rev() {
            let (a, b) = self.bounds[i * 2];
            let (c, d) = self.bounds[i * 2 + 1];
            self.bounds[i] = (a.min(c), b.max(d));
        }
        Some(())
    }

    // The local Y axis points back toward the outlet. A vertical support
    // sample only needs one face. An inclined ray through a thawed recess
    // can cross several surfaces, so keep the nearest positive distance.
    fn find(
        &self,
        surface: &Surface,
        pad: Vec3,
        axes: Mat3,
        i: usize,
        reach: Option<f32>,
    ) -> Option<(usize, f32)> {
        let (lo, hi) = self.bounds[i];
        if lo.x > hi.x {
            return None;
        }
        let center = axes * ((lo + hi) * 0.5 - pad);
        let half = axes.abs() * ((hi - lo) * 0.5);
        if center.x.abs() > half.x + 1e-4
            || center.z.abs() > half.z + 1e-4
            || reach.is_some_and(|max| center.y > half.y + 1e-4 || center.y + half.y < -max - 1e-4)
        {
            return None;
        }
        let leaves = self.bounds.len() / 2;
        if i < leaves {
            let left = self.find(surface, pad, axes, 2 * i, reach);
            if reach.is_none() && left.is_some() {
                return left;
            }
            let right = self.find(
                surface,
                pad,
                axes,
                2 * i + 1,
                reach.map(|max| left.map_or(max, |(_, h)| -h)),
            );
            return right.or(left);
        }
        let start = (i - leaves) * LEAF;
        let mut hits = (start..(start + LEAF).min(surface.faces.len()))
            .filter_map(|f| surface.height(f, pad, axes).map(|y| (f, y)));
        if let Some(max) = reach {
            hits.filter(|(_, y)| (-max..=0.).contains(y))
                .max_by(|a, b| a.1.total_cmp(&b.1))
        } else {
            hits.next()
        }
    }

    fn distance(
        &mut self,
        meshes: &Assets<Mesh>,
        from: Vec3,
        axes: Mat3,
        reach: f32,
    ) -> Option<f32> {
        let surface = Surface::read(meshes.get(self.mesh?)?)?;
        if self.bounds.is_empty() && self.index(&surface).is_none() {
            self.bounds.clear();
            return None;
        }
        self.find(&surface, from, axes, 1, Some(reach))
            .map(|(_, height)| -height)
    }

    fn height(
        &mut self,
        meshes: &Assets<Mesh>,
        pad: Vec3,
        axes: Mat3,
        last: &mut Option<usize>,
    ) -> Option<f32> {
        let surface = Surface::read(meshes.get(self.mesh?)?)?;
        // Even after a shell swap a face number is a useful hint. Always
        // test it against the current vertices before accepting the hit.
        if let Some(y) = last.and_then(|f| surface.height(f, pad, axes)) {
            return Some(y);
        }
        if self.bounds.is_empty() && self.index(&surface).is_none() {
            self.bounds.clear();
            return None;
        }
        let (i, y) = self.find(&surface, pad, axes, 1, None)?;
        *last = Some(i);
        Some(y)
    }
}

#[derive(Default)]
struct Chunk {
    used: bool,
    origin: DVec3,
    earth: Layer,
    snow: Layer,
}

// Share one lazy hierarchy per active mesh, not per robot or per wheel.
#[derive(Default)]
pub(super) struct Cache(BTreeMap<ChunkId, Chunk>);

impl Cache {
    pub(super) fn begin(&mut self) {
        self.0.retain(|_, chunk| std::mem::take(&mut chunk.used));
    }

    // Render-only distance along the physical mouth. The canonical Effect
    // has already been resolved. Never feed an optical sample back into it.
    pub(super) fn beam_distance(
        &mut self,
        world: &World,
        pose: LocalFrame,
        from: Vec3,
        forward: Vec3,
        reach: f32,
    ) -> Option<f32> {
        let stream = world.get_resource::<GlobalStreamRender>()?;
        let meshes = world.get_resource::<Assets<Mesh>>()?;
        let grid = stream.state().grid();
        let start = pose.local_to_body(from.as_dvec3());
        let direction =
            (pose.local_to_body(forward.as_dvec3()) - pose.origin_body()).try_normalize()?;
        let up = -direction.as_vec3();
        let right = up.any_orthonormal_vector();
        let axes = Mat3::from_cols(right, up, right.cross(up)).transpose();
        let first = grid.cell_for(start)?;
        let last = grid.cell_for(start + direction * reach as f64)?;
        let mut best = None;
        let mut trace = |id| {
            let Some(point) = grid.center(id) else {
                return;
            };
            let Some(chunk) = self.chunk(world, stream, point) else {
                return;
            };
            let origin = (start - chunk.origin).as_vec3();
            for layer in [&mut chunk.earth, &mut chunk.snow] {
                if let Some(distance) = layer.distance(meshes, origin, axes, best.unwrap_or(reach))
                {
                    best = Some(distance);
                }
            }
        };
        trace(first);
        if first != last {
            trace(last);
            // Even the large head's optical ray is shorter than one native
            // chunk. A diagonal near a corner may cross a shared neighbour.
            let others = grid.neighbors(last)?;
            for id in grid.neighbors(first)? {
                if others.contains(&id) {
                    trace(id);
                }
            }
        }
        best
    }

    fn chunk(
        &mut self,
        world: &World,
        stream: &GlobalStreamRender,
        point: DVec3,
    ) -> Option<&mut Chunk> {
        let grid = stream.state().grid();
        let id = grid.cell_for(point)?;
        let chunk = self.0.entry(id).or_default();
        if chunk.used {
            return Some(chunk);
        }
        let row = world.get_resource::<GlobeSnow>()?.resident.get(&id)?;
        if stream.active_entities(id)?.0 != row.parent
            || stream.active_request(id)? != row.request
            || !stream.visible_earth_at(world, point)
        {
            return None;
        }
        let earth = world.get::<Mesh3d>(row.parent)?.0.id();
        let snow = if let Some((entity, handle)) = &row.part {
            if world.get::<ChildOf>(*entity)?.parent() != row.parent
                || world.get::<Mesh3d>(*entity)?.0 != *handle
                || world.get::<Transform>(*entity)? != &Transform::IDENTITY
                || world.get::<Visibility>(*entity)? != &Visibility::Inherited
                || !world.get_resource::<Assets<Mesh>>()?.contains(handle.id())
            {
                return None;
            }
            Some(handle.id())
        } else {
            None
        }; // an actively published, completely empty shell
        if chunk.earth.mesh != Some(earth) {
            // Same immutable chunk anchor as globe_visible_rays. The ECS
            // parent can still be in the previous pilot frame before the
            // streaming publish set. Its vertex axes are always body XYZ.
            chunk.origin = stream.terrain().ground_position(grid.center(id)?)?;
        }
        chunk.earth.bind(Some(earth));
        chunk.snow.bind(snow);
        chunk.used = true;
        Some(chunk)
    }
}

#[derive(Clone, Copy, Default)]
struct Probe {
    meshes: [Option<AssetId<Mesh>>; 2],
    faces: [Option<usize>; 2],
    height: f32,
}

#[derive(Default)]
pub(super) struct Stand {
    pose: Option<LocalFrame>,
    probes: [Probe; 6],
    correction: Transform,
}

impl Stand {
    pub(super) fn sample(
        &mut self,
        cache: &mut Cache,
        world: &World,
        pose: LocalFrame,
        pads: [Vec2; 6],
    ) -> Option<Transform> {
        let stream = world.get_resource::<GlobalStreamRender>()?;
        let meshes = world.get_resource::<Assets<Mesh>>()?;
        let axis = |v| pose.vector_to_local(v).as_vec3();
        let axes = Mat3::from_cols(axis(DVec3::X), axis(DVec3::Y), axis(DVec3::Z));
        let moved = self.pose != Some(pose);
        let mut probes = self.probes;
        let mut changed = false;
        for (probe, pad) in probes.iter_mut().zip(pads) {
            let point = pose.local_to_body(DVec3::new(pad.x as f64, 0., pad.y as f64));
            let chunk = cache.chunk(world, stream, point)?;
            let ids = [chunk.earth.mesh, chunk.snow.mesh];
            if !moved && ids == probe.meshes {
                continue;
            }
            let q = (point - chunk.origin).as_vec3();
            let soil = chunk.earth.height(meshes, q, axes, &mut probe.faces[0])?;
            let snow = chunk.snow.height(meshes, q, axes, &mut probe.faces[1]);
            probe.height = snow.map_or(soil, |h| h.max(soil));
            probe.meshes = ids;
            changed = true;
        }
        if changed {
            self.correction = robot_visuals::footing::fit(pads, probes.map(|p| p.height))?;
            self.pose = Some(pose);
            self.probes = probes;
        }
        Some(self.correction)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optical_probe_picks_the_first_forward_face_even_in_another_leaf() {
        let mut meshes = Assets::<Mesh>::default();
        let mut mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default());
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        // Far, behind the source, near but back-facing, then the correct hit.
        for (height, back) in [(-0.7, false), (0.5, false), (-0.1, true), (-0.3, false)] {
            let i = vertices.len() as u32;
            vertices.extend([[-2., height, -2.], [-2., height, 2.], [2., height, -2.]]);
            let triangle = if back {
                [i, i + 2, i + 1]
            } else {
                [i, i + 1, i + 2]
            };
            for _ in 0..LEAF {
                indices.extend(triangle);
            }
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vertices);
        mesh.insert_indices(Indices::U32(indices));
        let handle = meshes.add(mesh);
        let mut layer = Layer::default();
        layer.bind(Some(handle.id()));
        let mouth = Vec3::new(-0.5, 0., -0.5);
        assert!(
            layer
                .distance(&meshes, mouth, Mat3::IDENTITY, 0.2)
                .is_none()
        );
        let angle = 0.25f32;
        let axes = Mat3::from_rotation_x(angle);
        let distance = layer.distance(&meshes, mouth, axes, 1.).unwrap();
        assert!((distance - 0.3 / angle.cos()).abs() < 1e-6);
        layer.bind(None);
        assert!(layer.distance(&meshes, mouth, axes, 1.).is_none());
    }

    #[test]
    fn only_published_mesh_pairs_support_the_tracks_across_snow_changes() {
        let settings = streaming::StreamingSettings::default();
        let grid = streaming::ChunkGrid::new(settings.graph_face_side).unwrap();
        let id = grid.cell_for(DVec3::new(1., 2., -3.)).unwrap();
        let dir = grid.center(id).unwrap();
        let terrain = Arc::new(ForestTerrain::new(42, RADIUS).unwrap());
        let origin = terrain.ground_position(dir).unwrap();
        let pose = headed_frame(origin + SNOW_M * dir, DVec3::X).unwrap();
        let mut world = World::new();
        world.init_resource::<Assets<Mesh>>();
        let mut stream = GlobalStreamRender::new(
            1,
            terrain,
            settings,
            pose,
            GlobalStreamMaterials {
                earth: default(),
                water: default(),
            },
            GlobalStreamBudget::default(),
        )
        .unwrap();
        stream.set_observers(&[dir]).unwrap();
        for _ in 0..4 {
            stream.tick_exclusive(&mut world).unwrap();
            if stream.visible_earth_at(&world, dir) {
                break;
            }
        }
        let request = stream.active_request(id).unwrap();
        let parent = stream.active_entities(id).unwrap().0;
        let geometry = build_chunk_mesh(stream.terrain(), grid, request.spec).unwrap();
        let frost = FrostSurface::new(RADIUS, FINE_FACE_RESOLUTION).unwrap();
        let shell = GlobalFrostShell::build(&geometry, stream.terrain(), &frost, SNOW_M).unwrap();
        let axes =
            LocalFrame::from_axes(shell.chunk_origin_body, DVec3::X, DVec3::Y, DVec3::Z).unwrap();
        let mesh = shell.to_bevy_mesh(axes).unwrap().unwrap();
        let handle = world.resource_mut::<Assets<Mesh>>().add(mesh);
        let part = world
            .spawn((
                ChildOf(parent),
                Mesh3d(handle.clone()),
                Transform::IDENTITY,
                Visibility::Inherited,
            ))
            .id();
        let row = SnowResident {
            request,
            parent,
            part: Some((part, handle)),
            refined: 0,
            simple_visual: false,
            built_tick: stream.stats().ticks,
            refined_original: vec![],
        };
        world.insert_resource(stream);
        world.insert_resource(GlobeSnow {
            material: default(),
            resident: default(),
            staged: BTreeMap::from([(id, row)]),
            staged_dirty: default(),
            frost_owner: None,
        });

        let pads = std::array::from_fn(|i| {
            Vec2::new(
                if i < 3 { -0.52 } else { 0.52 },
                (i % 3) as f32 * 0.31 - 0.31,
            )
        });
        let mut cache = Cache::default();
        let mut stand = Stand::default();
        let mut read = |world: &World, pose| {
            cache.begin();
            stand.sample(&mut cache, world, pose, pads)
        };
        assert!(read(&world, pose).is_none());
        let mut snow = world.resource_mut::<GlobeSnow>();
        let row = snow.staged.remove(&id).unwrap();
        snow.resident.insert(id, row);
        let covered = read(&world, pose).unwrap();
        assert_eq!(read(&world, pose), Some(covered));
        let lifted = pose.with_origin(pose.origin_body() + 0.1 * dir).unwrap();
        assert!(
            (read(&world, lifted).unwrap().translation.y - covered.translation.y + 0.1).abs()
                < 1e-5
        );
        world.entity_mut(part).insert(Visibility::Hidden);
        assert!(read(&world, pose).is_none());
        world
            .resource_mut::<GlobeSnow>()
            .resident
            .get_mut(&id)
            .unwrap()
            .part = None;
        let bare = read(&world, pose).unwrap();
        assert!((covered.translation.y - bare.translation.y - SNOW_M as f32).abs() < 0.001);
        world.entity_mut(parent).insert(Visibility::Hidden);
        assert!(read(&world, pose).is_none());
        cache.begin();
        assert!(cache.0.is_empty());
    }
}
