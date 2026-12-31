//! Read-only E245/E281 search. Only the canonical first-contact picker can
//! produce a target. Mesh samples are *directions to try*, never evidence.
//! One representative per persistent DecorId, no area or progress counter.
//!
//! The caller owns session identity, current stream/scene readiness and the
//! active search cadence. Clear on disconnect, role/world change or loss of
//! readiness. A scan is necessarily partial: only locally resident surfaces
//! addressable with the actual equipped tool can be discovered.

use crate::{
    global_decor_render::DecorBodyPose,
    global_decor_stream::DecorId,
    global_object_frost::{
        ActiveObjectGeometry, ConfirmedObjectFrostRead, DeformedObjectMesh, DeformedObjectRestMap,
        IceFrostAttachment, ObjectFrostSite, ObjectPresentationStamp, ObjectSurface,
        VegetationFrostAttachment, active_geometry, object_site_at_mesh_point,
    },
    global_object_heat::{BodyHeatAim, HeatTarget, resolve_heat_target},
    preview_economy::ForestTool,
    preview_scene_contact::{SceneContactQuery, SceneContactTag},
    preview_snow_coverage::SNOW_DISCARD_ALPHA,
    preview_streaming_mesh::LocalFrame,
    terrain::ForestTerrain,
    thaw::FrostSurface,
};
use bevy::{
    asset::AssetId,
    camera::primitives::Aabb,
    ecs::{archetype::ArchetypeId, world::WorldId},
    math::DVec3,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use std::collections::VecDeque;

// Work and cache limits only. No new gameplay reach, cadence or tool terms.
const SOURCE_LIMIT: usize = 32;
const PATCH_LIMIT: usize = 8;
const INDEX_BUDGET: usize = 512;
const TRIANGLE_BUDGET: usize = 128;
const SOURCE_BUDGET: usize = 4;
const MASK_BUDGET: usize = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ObjectScanWork {
    /// Archetype skips and rows in the existing SceneContactTag index.
    pub index_steps: usize,
    pub meshes: usize,
    pub triangles: usize,
    /// Bounded read-only mask hints used to select a ray, never a hit.
    pub mask_probes: usize,
    /// Zero or one full existing scene + canonical terrain query.
    pub rays: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObjectPatch {
    /// Stable owner and undeformed location. Use site.id for labels/selection.
    pub site: ObjectFrostSite,
    /// Optional E244 display metadata from the matching resident. Never
    /// derive this from a rendered mesh name or use it for contact logic.
    pub vegetation: Option<crate::layout::VegetationKind>,
    /// Last exact hit in absolute body space. Never a render-local origin.
    pub live_body_point: DVec3,
    /// Continuous confirmed amount at this one site. Neither area nor a
    /// completion fraction of the object.
    pub coverage: f32,
    pub distance_m: f64,
    /// Set only for the current step's actual first hit. Other sites are
    /// known to retain frost but need a fresh line-of-sight check.
    /// A hit never guarantees that a pulse will grow an existing mark:
    /// only the host can decide cadence, merge limits and mark capacity.
    pub verified_now: bool,
}

#[derive(Debug)]
struct Located {
    patch: ObjectPatch,
    geometry: ActiveObjectGeometry,
    mesh: AssetId<Mesh>,
    publication: (Option<u32>, Option<u32>),
    checked_at: usize,
}

/// Actual E245/E281 writers replace their local AABB alongside any in-place
/// rendered mesh update; the rest map is likewise atomically republished.
/// Transforms/attachment frame witnesses can change on ordinary rebasing,
/// so do not consider them a deformation revision.
fn geometry_publication(world: &World, e: Entity) -> (Option<u32>, Option<u32>) {
    let Ok(entity) = world.get_entity(e) else { return (None, None); };
    (
        entity.get_ref::<Aabb>().map(|r| r.last_changed().get()),
        entity.get_ref::<DeformedObjectRestMap>().map(|r| r.last_changed().get()),
    )
}

impl Located {
    /// Only keep a historical body-space hint while its exact source remains
    /// published. Rebasing a root does not invalidate its absolute position.
    /// The caller checks scene publication; detached generated meshes carry
    /// a separate frame witness. A new hint still needs the full E245 picker.
    fn still_bound(&self, world: &World, frame: LocalFrame) -> bool {
        let g = self.geometry;
        let e = g.mesh;
        tagged(world, e).is_some()
            && active_geometry(world, e).ok() == Some(g)
            && geometry_publication(world, e) == self.publication
            && world
                .get::<Mesh3d>(e)
                .is_some_and(|m| m.0.id() == self.mesh)
            && world
                .get_resource::<Assets<Mesh>>()
                .is_some_and(|m| m.contains(self.mesh))
            && world.get::<DecorBodyPose>(g.root).is_some_and(|pose| {
                world.get::<GlobalTransform>(g.root)
                    == Some(&GlobalTransform::from(pose.transform(frame)))
            })
            && world
                .get::<IceFrostAttachment>(e)
                .is_none_or(|a| a.produced_frame == frame)
            && world
                .get::<VegetationFrostAttachment>(e)
                .is_none_or(|a| a.produced_frame == frame)
            && world.get::<DeformedObjectMesh>(e).is_some()
                == world.get::<DeformedObjectRestMap>(e).is_some()
    }
}

#[derive(Debug, Default)]
struct ContactIndex {
    archetype: usize,
    row: usize,
    pass: usize,
    sources: VecDeque<Source>,
}

#[derive(Debug)]
struct Source {
    entity: Entity,
    triangle: usize,
    sweep: usize,
}
impl Source {
    // Advance only for the face actually examined. In a fair probe the
    // first viable face ends the turn; charging the remaining quota here
    // would starve thin remnants in the skipped faces of dense meshes.
    fn next_face(&mut self, len: usize) -> (usize, usize) {
        self.triangle %= len;
        let result = (self.triangle, self.sweep);
        self.triangle += 1;
        if self.triangle == len {
            self.triangle = 0;
            self.sweep = self.sweep.wrapping_add(1);
        }
        result
    }
}

fn tagged(world: &World, e: Entity) -> Option<SceneContactTag> {
    let tag = *world.get::<SceneContactTag>(e)?;
    matches!(tag, SceneContactTag::SnowSurface(token) | SceneContactTag::ShaderVertexAlpha(token)
        if token == e.to_bits())
    .then_some(tag)
}

fn near(world: &World, e: Entity, eye: Vec3, reach: f32) -> bool {
    if tagged(world, e).is_none()
        || world
            .get::<InheritedVisibility>(e)
            .is_some_and(|v| !v.get())
    {
        return false;
    }
    let Some(t) = world.get::<GlobalTransform>(e) else {
        return false;
    };
    // E245 publishes conservative tree/cap boxes and replaces the cabin
    // bounds together with its deformed mesh. Missing bounds are no proof of
    // absence. Candidate filtering never replaces the exact scene check.
    let Some(bounds) = world.get::<Aabb>(e) else {
        return true;
    };
    let affine = t.affine();
    let center = affine.transform_point3a(bounds.center);
    let half = affine.matrix3.abs() * bounds.half_extents;
    let gap = ((Vec3::from(center) - eye).abs() - Vec3::from(half)).max(Vec3::ZERO);
    gap.length_squared() <= reach * reach
}

impl ContactIndex {
    fn advance(&mut self, world: &World, eye: Vec3, reach: f32, work: &mut ObjectScanWork) {
        let Some(tag) = world.component_id::<SceneContactTag>() else {
            return;
        };
        // Bounded cursor over Bevy's existing component index, including
        // detached generated caps and shells. An iterator.skip(n) here would
        // replay a progressively longer prefix. Archetype migrations can
        // defer a row to the next pass; every cached Entity is revalidated.
        let index = world.archetypes();
        for _ in 0..INDEX_BUDGET {
            work.index_steps += 1;
            let Some(group) = index.get(ArchetypeId::new(self.archetype)) else {
                self.archetype = 0;
                self.row = 0;
                self.pass = self.pass.wrapping_add(1);
                break;
            };
            if !group.contains(tag) || self.row >= group.entities().len() {
                self.archetype += 1;
                self.row = 0;
                continue;
            }
            let entity = group.entities()[self.row].id();
            self.row += 1;
            if !near(world, entity, eye, reach) || self.sources.iter().any(|s| s.entity == entity) {
                continue;
            }
            let source = Source {
                entity,
                // On an oversubscribed queue even a repeatedly evicted
                // source gets a different window of its actual triangles.
                triangle: self.pass.wrapping_mul(TRIANGLE_BUDGET),
                sweep: self.pass,
            };
            if self.sources.len() == SOURCE_LIMIT {
                // Replace a recently inspected entry, not the next one due.
                // Give this new mesh a turn before accepting another.
                self.sources.pop_back();
                self.sources.push_front(source);
                break;
            }
            self.sources.push_back(source);
            if self.sources.len() == SOURCE_LIMIT {
                break;
            }
        }
    }

    fn direction(
        &mut self,
        world: &World,
        aim: BodyHeatAim,
        reach: f32,
        fair: bool,
        confirmed: &dyn ConfirmedObjectFrostRead,
        work: &mut ObjectScanWork,
    ) -> Option<DVec3> {
        let eye = aim.frame.body_to_local(aim.origin).as_vec3();
        let forward = aim
            .frame
            .vector_to_local(aim.forward)
            .as_vec3()
            .try_normalize()?;
        self.advance(world, eye, reach, work);
        let assets = world.get_resource::<Assets<Mesh>>()?;
        let mut best: Option<Proposal> = None;
        let sources = self.sources.len().min(SOURCE_BUDGET);
        for _ in 0..sources {
            let mut cursor = self.sources.pop_front()?;
            let e = cursor.entity;
            work.meshes += 1;
            if !near(world, e, eye, reach) {
                continue;
            }
            let Ok(g) = active_geometry(world, e) else {
                continue;
            };
            if g.surface == ObjectSurface::VegetationSource {
                continue;
            }
            let Some(mesh) = world.get::<Mesh3d>(e).and_then(|h| assets.get(h.0.id())) else {
                continue;
            };
            let Some(view) = Faces::from_mesh(mesh, tagged(world, e)?) else {
                continue;
            };
            let tr = world.get::<GlobalTransform>(e)?;
            // Use existing E281 mark lookups to favour a thin edge of a
            // previously worked object. This is safe only for undeformed
            // authored coordinates. Deformed triangles need actual hit
            // provenance, which only resolve_heat_target can supply.
            let affine = tr.affine();
            let guide = (!fair
                && confirmed.revision() > 0
                && world.get::<DeformedObjectMesh>(e).is_none()
                && world.get::<DeformedObjectRestMap>(e).is_none()
                && affine.matrix3.determinant().abs() > f32::EPSILON)
                .then(|| affine.inverse());
            let n = view.len();
            let count = (TRIANGLE_BUDGET / sources).min(n);
            // Examine every consecutive face, even when a fair turn ends
            // early. Once the cursor completes a lap, vary its interior
            // sample rather than skipping a face at the sweep boundary.
            for _ in 0..count {
                let (face, sweep) = cursor.next_face(n);
                work.triangles += 1;
                let Some(mut proposal) =
                    view.propose(face, sweep, tr, eye, forward, reach)
                else {
                    continue;
                };
                if let Some(inverse) = guide
                    && work.mask_probes < MASK_BUDGET
                {
                    work.mask_probes += 1;
                    let local = inverse.transform_point3(proposal.point);
                    if let Ok(site) = object_site_at_mesh_point(world, e, aim.frame, local)
                        && let Some(value) = confirmed
                            .coverage_at(&site)
                            .filter(|v| v.is_finite() && (0.0..=1.0).contains(v))
                    {
                        proposal.coating = if value == 0. { f32::INFINITY } else { value };
                    }
                }
                if best.is_none_or(|b| proposal.preferred_to(b)) {
                    best = Some(proposal);
                }
                if fair {
                    break;
                }
            }
            self.sources.push_back(cursor);
            if fair && best.is_some() {
                break;
            }
        }
        let point = best?.point;
        (aim.frame.local_to_body(point.as_dvec3()) - aim.origin).try_normalize()
    }
}

struct Faces<'a> {
    positions: &'a [[f32; 3]],
    indices: Option<&'a Indices>,
    alpha: Option<&'a [[f32; 4]]>,
}

#[derive(Clone, Copy)]
struct Proposal {
    point: Vec3,
    alignment: f32,
    coating: f32,
    distance: f32,
    edge: bool,
}
impl Proposal {
    fn preferred_to(self, other: Self) -> bool {
        // Partially receded triangles and eye heading first. The exact
        // confirmed sample at the winning contact alone determines coverage.
        other
            .coating
            .total_cmp(&self.coating)
            .then_with(|| self.edge.cmp(&other.edge))
            .then_with(|| self.alignment.total_cmp(&other.alignment))
            .then_with(|| other.distance.total_cmp(&self.distance))
            .is_gt()
    }
}

impl<'a> Faces<'a> {
    fn from_mesh(mesh: &'a Mesh, tag: SceneContactTag) -> Option<Self> {
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            return None;
        }
        let VertexAttributeValues::Float32x3(positions) =
            mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()?
        else {
            return None;
        };
        let indices = mesh.try_indices_option().ok()?;
        let alpha = if matches!(tag, SceneContactTag::ShaderVertexAlpha(_)) {
            let VertexAttributeValues::Float32x4(colors) =
                mesh.try_attribute(Mesh::ATTRIBUTE_COLOR).ok()?
            else {
                return None;
            };
            if colors.len() != positions.len() {
                return None;
            }
            Some(colors.as_slice())
        } else {
            None
        };
        let view = Self {
            positions,
            indices,
            alpha,
        };
        (view.len() != 0).then_some(view)
    }
    fn len(&self) -> usize {
        self.indices
            .map_or(self.positions.len(), |buffer| buffer.len())
            / 3
    }
    fn propose(
        &self,
        face: usize,
        sweep: usize,
        tr: &GlobalTransform,
        eye: Vec3,
        forward: Vec3,
        reach: f32,
    ) -> Option<Proposal> {
        let ids = [3 * face, 3 * face + 1, 3 * face + 2].map(|i| match self.indices {
            Some(Indices::U16(buf)) => buf[i] as usize,
            Some(Indices::U32(buf)) => buf[i] as usize,
            None => i,
        });
        if ids.iter().any(|i| *i >= self.positions.len()) {
            return None;
        }
        let p = ids.map(|i| tr.transform_point(Vec3::from_array(self.positions[i])));
        let alpha = self.alpha.map_or([1.; 3], |a| ids.map(|i| a[i][3]));
        if p.iter().any(|v| !v.is_finite())
            || alpha.iter().any(|a| !a.is_finite() || !(0. ..=1.).contains(a))
        {
            return None;
        }
        let tip = (0..3).max_by(|&i, &j| alpha[i].total_cmp(&alpha[j]))?;
        if alpha[tip] <= SNOW_DISCARD_ALPHA {
            return None;
        }
        let center = (p[0] + p[1] + p[2]) / 3.;
        let edge = alpha.iter().any(|v| *v < 1.);
        // Prefer a surviving vertex on a clipped edge; stay inside the
        // triangle to avoid ties with its neighbours. For a very large face
        // the eye's nearest interior point may be the only spot in range.
        let mut point = if edge && sweep.is_multiple_of(2) {
            let inset = ((alpha[tip] - SNOW_DISCARD_ALPHA) / alpha[tip]) * 0.5;
            p[tip].lerp(center, inset)
        } else if sweep > 0 && sweep % 4 == 2 {
            // A deterministic progression of interior samples over later
            // visits. No perpetual blind stripe between centroid and tips.
            let n = (sweep / 4).wrapping_add(face);
            let u = ((n as u32).reverse_bits() as f64 / 4294967296.) as f32;
            let v = ((n.wrapping_mul(2654435761) as u32) as f64 / 4294967296.) as f32;
            let (u, v) = if u + v > 1. { (1. - u, 1. - v) } else { (u, v) };
            p[0] + (p[1] - p[0]) * u + (p[2] - p[0]) * v
        } else if sweep.is_multiple_of(4) {
            center
        } else {
            p[(sweep - 1) % 3].lerp(center, 0.125)
        };
        let partially_discarded = alpha.iter().any(|a| *a <= SNOW_DISCARD_ALPHA);
        if (point - eye).length_squared() > reach * reach
            || partially_discarded
                && interpolated_alpha(p, alpha, point).is_none_or(|a| a <= SNOW_DISCARD_ALPHA)
        {
            // The nearest point on a clipped triangle can be entirely bare.
            // Intersect its linear shader-alpha half-plane instead, then aim
            // at a point within that surviving fragment. No shader value is
            // accepted as frost evidence: the actual E245 ray and confirmed
            // E281 continuous coverage still decide whether to publish.
            let (nearest, interior) = if partially_discarded {
                nearest_visible_fragment(p, alpha, eye)?
            } else {
                (closest_point(p, eye)?, center)
            };
            point = nearest.lerp(interior, f32::EPSILON.sqrt());
            if (point - eye).length_squared() > reach * reach {
                point = nearest;
            }
        }
        let offset = point - eye;
        let distance = offset.length();
        if !distance.is_finite() || distance <= 0. || distance > reach {
            return None;
        }
        Some(Proposal {
            point,
            alignment: (offset / distance).dot(forward),
            coating: 1.,
            distance,
            edge,
        })
    }
}

/// Linear alpha interpolation for proposals, not a visibility witness.
fn interpolated_alpha(p: [Vec3; 3], alpha: [f32; 3], point: Vec3) -> Option<f32> {
    let [a, b, c] = p.map(|v| v.as_dvec3());
    let u = b - a;
    let v = c - a;
    let q = point.as_dvec3() - a;
    let uu = u.dot(u);
    let uv = u.dot(v);
    let vv = v.dot(v);
    let determinant = uu * vv - uv * uv;
    if !(determinant > 0.) || !determinant.is_finite() {
        return None;
    }
    let y = (vv * q.dot(u) - uv * q.dot(v)) / determinant;
    let z = (uu * q.dot(v) - uv * q.dot(u)) / determinant;
    let value = f64::from(alpha[0]) * (1. - y - z)
        + f64::from(alpha[1]) * y + f64::from(alpha[2]) * z;
    value.is_finite().then_some(value as f32)
}

/// Clip a triangle against the scalar discard plane. Use the first
/// representable positive alpha, not a broader tolerance which could hide
/// a tiny reachable sliver. The caller attempts a tiny inward nudge.
/// At most four vertices and two projections, both on the stack.
fn nearest_visible_fragment(
    p: [Vec3; 3], alpha: [f32; 3], eye: Vec3,
) -> Option<(Vec3, Vec3)> {
    let peak = alpha.into_iter().fold(0., f32::max);
    if peak <= SNOW_DISCARD_ALPHA { return None; }
    let threshold = f32::from_bits(SNOW_DISCARD_ALPHA.to_bits() + 1);
    let mut polygon = [Vec3::ZERO; 4];
    let mut len = 0;
    for i in 0..3 {
        let j = (i + 1) % 3;
        let inside = alpha[i] >= threshold;
        if inside {
            polygon[len] = p[i];
            len += 1;
        }
        if inside != (alpha[j] >= threshold) {
            let t = (threshold - alpha[i]) / (alpha[j] - alpha[i]);
            polygon[len] = p[i].lerp(p[j], t.clamp(0., 1.));
            len += 1;
        }
    }
    if len == 0 { return None; }
    let center = polygon[..len].iter().copied().sum::<Vec3>() / len as f32;
    let nearest = (1..len.saturating_sub(1))
        .filter_map(|i| closest_point([polygon[0], polygon[i], polygon[i + 1]], eye))
        .filter(|p| p.is_finite())
        .min_by(|p, q| p.distance_squared(eye).total_cmp(&q.distance_squared(eye)))
        // If a one-ULP surviving tip collapses numerically, retain it as a
        // proposal. The canonical first-contact picker still has the last word.
        .unwrap_or(center);
    Some((nearest, center))
}

/// Projection onto a triangle in the live local frame; used only to choose
/// a ray for large roof panels whose centroids lie outside the tool envelope.
fn closest_point([a, b, c]: [Vec3; 3], eye: Vec3) -> Option<Vec3> {
    let n = (b - a).cross(c - a).try_normalize()?;
    let q = eye - n * n.dot(eye - a);
    let edges = [(a, b), (b, c), (c, a)];
    if edges
        .iter()
        .all(|&(u, v)| n.dot((v - u).cross(q - u)) >= 0.)
    {
        return Some(q);
    }
    edges
        .into_iter()
        .map(|(u, v)| {
            let d = v - u;
            u + d * ((eye - u).dot(d) / d.length_squared()).clamp(0., 1.)
        })
        .min_by(|p, q| p.distance_squared(eye).total_cmp(&q.distance_squared(eye)))
}

#[derive(Debug, Default)]
pub struct ObjectScan {
    index: ContactIndex,
    found: Vec<Located>,
    /// Old LOD points are only directions to retry, never visible targets.
    revisit: VecDeque<(DecorId, DVec3)>,
    /// The one visible bearing gets the next ray if its mesh changes.
    bearing: Option<DecorId>,
    world: Option<(WorldId, u64, u64, u32)>,
    stamp: Option<ObjectPresentationStamp>,
    step: usize,
    requested: bool,
    work: ObjectScanWork,
}

impl ObjectScan {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    /// Set from the actual current list selection before the next update.
    /// No hit, location or coating is carried over by this hint.
    pub fn keep_visible(&mut self, id: DecorId) {
        self.bearing = Some(id);
    }
    pub fn request_aim(&mut self) {
        self.requested = true;
    }
    pub fn patches(&self) -> impl Iterator<Item = &ObjectPatch> {
        self.found.iter().map(|p| &p.patch)
    }
    /// Stack snapshot of the complete presentation, including distance and
    /// fresh line-of-sight state. No allocation or borrow across the step.
    pub fn signature(&self) -> [Option<ObjectPatch>; PATCH_LIMIT] {
        std::array::from_fn(|i| self.found.get(i).map(|p| p.patch))
    }
    pub fn last_work(&self) -> ObjectScanWork {
        self.work
    }

    /// Call after the current scene and transforms have been published. The
    /// exact picker considers all local solid blockers and the E243 surface,
    /// even when the candidate came from a single detached tree cap.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        world: &World,
        scene: &SceneContactQuery<'_, '_>,
        terrain: &ForestTerrain,
        frost: &FrostSurface,
        confirmed: &dyn ConfirmedObjectFrostRead,
        tool: &ForestTool,
        aim: BodyHeatAim,
        thickness: f64,
    ) -> Result<(), String> {
        self.step_in_range(
            world,
            scene,
            terrain,
            frost,
            confirmed,
            tool,
            aim,
            thickness,
            f64::MAX,
        )
    }

    /// Limit both camera distance and map arc before ranking any contacts.
    /// As in E247, the frame origin is the radial support under the confirmed
    /// foot. The window never changes the tool or its canonical contact ray.
    #[allow(clippy::too_many_arguments)]
    pub fn step_in_range(
        &mut self,
        world: &World,
        scene: &SceneContactQuery<'_, '_>,
        terrain: &ForestTerrain,
        frost: &FrostSurface,
        confirmed: &dyn ConfirmedObjectFrostRead,
        tool: &ForestTool,
        aim: BodyHeatAim,
        thickness: f64,
        radius_m: f64,
    ) -> Result<(), String> {
        self.advance(
            world, scene, terrain, frost, confirmed, tool, aim, thickness, radius_m, true,
        )
    }

    /// The native adapter may skip the expensive discovery ray on alternate
    /// frames. Always drop invalid/cleared sites. LOD rebinding may spend the
    /// same single probe on immediate re-acquisition.
    #[allow(clippy::too_many_arguments)]
    pub fn advance(
        &mut self,
        world: &World,
        scene: &SceneContactQuery<'_, '_>,
        terrain: &ForestTerrain,
        frost: &FrostSurface,
        confirmed: &dyn ConfirmedObjectFrostRead,
        tool: &ForestTool,
        aim: BodyHeatAim,
        thickness: f64,
        radius_m: f64,
        probe: bool,
    ) -> Result<(), String> {
        let Some(stamp) = confirmed.presentation_stamp() else {
            self.clear();
            return Err("Object frost is not confirmed".into());
        };
        let key = (
            world.id(),
            terrain.seed(),
            terrain.radius_m().to_bits(),
            frost.face_resolution(),
        );
        if self.world != Some(key)
            || self
                .stamp
                .is_some_and(|s| stamp.replaces(s) || stamp.revision < s.revision)
        {
            self.clear();
        }
        let Some(center) = aim.frame.origin_body().try_normalize() else {
            self.clear();
            return Err("Object search has no chart center".into());
        };
        let reach = f64::from(tool.reach_m).min(radius_m);
        if !aim.origin.is_finite()
            || aim.forward.try_normalize().is_none()
            || !aim.eye_height_m.is_finite()
            || aim.eye_height_m < 0.
            || !tool.supported
            || !tool.reach_m.is_finite()
            || !radius_m.is_finite()
            || reach <= 0.
            || !thickness.is_finite()
            || thickness < 0.
            || terrain.radius_m().to_bits() != frost.radius_m().to_bits()
            || confirmed.revision() != stamp.revision
        {
            self.clear();
            return Err("Invalid object search context".into());
        }
        self.world = Some(key);
        self.stamp = Some(stamp);
        let in_window = |point: DVec3| -> Option<f64> {
            let distance = aim.origin.distance(point);
            (distance > 0.
                && distance <= reach
                && super::survey::arc_m(center, point.try_normalize()?, terrain.radius_m())
                    <= radius_m)
                .then_some(distance)
        };
        self.work = ObjectScanWork::default();
        // Object wetness is a lossy cosmetic journal. Re-read only the few
        // actual sites in the cache from the indexed confirmed owner instead
        // of taking a planet-wide snapshot or inferring unreported changes.
        self.revisit
            .retain(|&(_, point)| in_window(point).is_some());
        let bearing = self.bearing.take();
        let mut rebind = None;
        self.found.retain_mut(|p| {
            let Some(distance) = in_window(p.patch.live_body_point) else {
                return false;
            };
            let Some(v) = amount(confirmed, &p.patch.site) else {
                return false;
            };
            if !p.still_bound(world, aim.frame) {
                // Multiple LOD swaps can arrive together. Keep at most one
                // suggestion per lost owner and never spend extra rays.
                if bearing == Some(p.patch.site.id) {
                    rebind = Some(p.patch.live_body_point);
                } else if self.revisit.len() < PATCH_LIMIT {
                    self.revisit
                        .push_back((p.patch.site.id, p.patch.live_body_point));
                }
                return false;
            }
            p.patch.verified_now = false;
            p.patch.distance_m = distance;
            p.patch.coverage = v;
            true
        });

        if !probe && !self.requested && self.revisit.is_empty() && rebind.is_none() {
            return Ok(());
        }
        let step = self.step;
        self.step = self.step.wrapping_add(1);
        let mut recheck = None;
        let forward = if let Some(point) = rebind {
            // Even the periodic camera sample or scheduled discovery must
            // not unpin the selected contact on an atomic LOD swap. A new
            // explicit camera request survives until the next free ray.
            (point - aim.origin).try_normalize()
        } else if std::mem::take(&mut self.requested) || step.is_multiple_of(8) {
            // Reserve a small share of the same single-ray budget for aim.
            Some(aim.forward)
        } else if step % 4 == 2 && !self.found.is_empty() {
            // Sorting by distance or coverage must not starve any recheck.
            let target = self
                .found
                .iter()
                .max_by_key(|p| step.wrapping_sub(p.checked_at))
                .expect("nonempty object list")
                .patch;
            recheck = Some(target.site.id);
            (target.live_body_point - aim.origin).try_normalize()
        } else if step % 4 != 3
            && let Some((_, point)) = self.revisit.pop_front()
        {
            (point - aim.origin).try_normalize()
        } else {
            // Discovery keeps its turn against the background retry queue.
            // Only a new aim or the actual selected LOD can preempt it.
            self.index.direction(
                world,
                aim,
                reach as f32,
                step % 4 == 3,
                confirmed,
                &mut self.work,
            )
        };
        if let Some(forward) = forward {
            self.work.rays = 1;
            let result = resolve_heat_target(
                world,
                scene,
                terrain,
                frost,
                tool,
                BodyHeatAim { forward, ..aim },
                thickness,
            );
            if let Some(id) = recheck {
                self.found.retain(|p| p.patch.site.id != id);
            }
            match result {
                Ok(HeatTarget::Object(hit)) => {
                    if let Some(distance_m) = in_window(hit.live_body_point)
                        && let Some(coverage) = amount(confirmed, &hit.site)
                        && let Some(mesh) = world.get::<Mesh3d>(hit.geometry.mesh)
                    {
                        let found = Located {
                            patch: ObjectPatch {
                                site: hit.site,
                                vegetation: None,
                                live_body_point: hit.live_body_point,
                                coverage,
                                distance_m,
                                verified_now: true,
                            },
                            geometry: hit.geometry,
                            mesh: mesh.0.id(),
                            publication: geometry_publication(world, hit.geometry.mesh),
                            checked_at: step,
                        };
                        self.record(found);
                    }
                }
                Ok(_) => {}
                Err(error) => {
                    let work = self.work;
                    self.clear();
                    self.work = work;
                    return Err(format!("Object search contact unavailable: {error:?}"));
                }
            }
        }
        if confirmed.presentation_stamp() != Some(stamp) || confirmed.revision() != stamp.revision {
            self.clear();
            return Err("Object authority changed during search".into());
        }
        Ok(())
    }

    fn record(&mut self, next: Located) {
        let p = next.patch;
        self.revisit.retain(|&(id, _)| id != p.site.id);
        if let Some(existing) = self.found.iter_mut().find(|r| r.patch.site.id == p.site.id) {
            // Keep a stable, previously discovered thin remnant instead of
            // moving its marker to another full-snow triangle every frame.
            if existing.patch.coverage > p.coverage || existing.patch.site == p.site {
                *existing = next;
            }
        } else {
            self.found.push(next);
        }
        self.found.sort_unstable_by(|a, b| {
            a.patch
                .coverage
                .total_cmp(&b.patch.coverage)
                .then_with(|| a.patch.distance_m.total_cmp(&b.patch.distance_m))
                .then_with(|| a.patch.site.id.cmp(&b.patch.site.id))
        });
        self.found.truncate(PATCH_LIMIT);
    }
}

fn amount(confirmed: &dyn ConfirmedObjectFrostRead, site: &ObjectFrostSite) -> Option<f32> {
    if !matches!(
        (site.id, site.surface),
        (DecorId::Building(_), ObjectSurface::BuildingShell)
            | (DecorId::Vegetation(_), ObjectSurface::VegetationSnow)
    ) {
        return None;
    }
    // scalar_at rounds away small positive continuous E281 remnants.
    confirmed.coverage_at(site).filter(|v| *v > 0. && *v <= 1.)
}

#[cfg(test)]
#[path = "object_tests.rs"]
mod tests;
