//! Actual Bevy mesh contacts for the woodland preview's fictional thaw surface.
//! Only explicitly tagged rendered mesh entities participate. Ground is handled
//! by the terrain sampler and ephemeral visuals are untagged/ignored.

#[path="physical_contact_index.rs"]
mod physical_index;

use crate::preview_aim::{AimRay, SceneHit, SceneKind};
use crate::preview_snow_coverage::{CoverageError, SnowCoverageMode, nearest_visible_after_hit};
use bevy::{
    asset::AssetId,
    camera::primitives::{Aabb, MeshAabb},
    ecs::system::SystemParam,
    math::Affine3A,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    picking::mesh_picking::ray_cast::{Backfaces, ray_aabb_intersection_3d, ray_mesh_intersection},
    prelude::*,
    shape::{Aabb3d, Ray3d},
};

/// Preserve Bevy's change ticks on repeated identical presentation writes.
/// Still repair an externally absent or changed component.
pub(crate) fn set_component_if_changed<T:Component+PartialEq>(
    entity:&mut bevy::ecs::world::EntityWorldMut<'_>,value:T,
)->bool{
    if entity.get::<T>()==Some(&value){return false;}
    entity.insert(value);
    true
}

/// Insert directly on the actual Mesh3d entity after asset classification.
/// Ancestor names are deliberately not inferred here. A SnowSurface ID belongs
/// to the local authored patch, never a whole house or opposite wall.
#[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
pub enum SceneContactTag {
    SolidBlocker,
    SnowSurface(u64),
    /// Only actual animated LocalSnowMesh shader coverage. Missing color fails closed.
    ShaderVertexAlpha(u64),
    Ignore,
}

impl SceneContactTag {
    fn kind(self) -> Option<SceneKind> {
        match self {
            Self::SolidBlocker => Some(SceneKind::SolidBlocker),
            Self::SnowSurface(id) | Self::ShaderVertexAlpha(id) => Some(SceneKind::SnowSurface(id)),
            Self::Ignore => None,
        }
    }
    fn coverage_mode(self) -> SnowCoverageMode {
        match self {
            Self::ShaderVertexAlpha(_) => SnowCoverageMode::ShaderVertexAlpha,
            _ => SnowCoverageMode::Opaque,
        }
    }
}

/// On real GLB primitives and the generated cap mesh only. The latter is
/// batched, so each sorted, exclusive triangle end carries its own owner.
/// Non-tree deposits retain their existing local surface ID.
#[derive(Component)]
pub(crate) enum TreeSurface {
    Branch(u64),
    Caps(Vec<(usize, Option<u64>)>),
}
impl TreeSurface {
    fn owner(&self, triangle: usize) -> Option<u64> {
        match self {
            Self::Branch(id) => Some(*id),
            Self::Caps(ranges) => {
                ranges
                    .get(ranges.partition_point(|(end, _)| *end <= triangle))?
                    .1
            }
        }
    }
}

/// Conservative per-contact work cap; abort rather than guess through a
/// partially examined mesh. Only broad-phase candidates within configured
/// local reach consume this budget.
const MAX_CONTACT_TRIANGLES: usize = 1_500_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SceneContactError {
    MissingMesh(Entity),
    InvalidMesh(Entity),
    InvalidTransform(Entity),
    WorkLimit,
}

/// Only installed by the native frost owner on its private generated mesh.
/// The paired generation is revoked before each in-place geometry edit. It
/// is not inferred from arbitrary ECS AABBs or authored shared GLB handles.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ContactGeometryEpoch { mesh:AssetId<Mesh>, epoch:u64 }
#[derive(Component, Clone, Copy)]
pub(crate) struct PublishedContactBounds {
    token:ContactGeometryEpoch,
    allocation:usize,
    positions:usize,
    indices:usize,
    live:Aabb,
    published:Aabb,
}
impl PublishedContactBounds {
    /// One actual immutable geometry publication. Native private mesh owners
    /// must revoke and reissue after edits. This is not a hot-reload proof for
    /// arbitrary shared assets; those always use the exact live scan.
    pub(crate) fn capture(id:AssetId<Mesh>,mesh:&Mesh,epoch:u64,published:Aabb)
        ->Option<(ContactGeometryEpoch,Self)>{
        if epoch==0||mesh.primitive_topology()!=PrimitiveTopology::TriangleList{return None;}
        let VertexAttributeValues::Float32x3(p)=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? else{return None;};
        let indices=mesh.try_indices_option().ok()?.map_or(p.len(),|i|i.len());
        let live=live_bounds(mesh)?;
        if !live.center.is_finite()||!live.half_extents.is_finite(){return None;}
        let token=ContactGeometryEpoch{mesh:id,epoch};
        Some((token,Self{token,allocation:p.as_ptr() as usize,positions:p.len(),indices,live,published}))
    }
    fn current(&self,id:AssetId<Mesh>,mesh:&Mesh,epoch:Option<&ContactGeometryEpoch>,aabb:Option<&Aabb>)->Option<Aabb>{
        if self.token.mesh!=id||epoch!=Some(&self.token)||aabb!=Some(&self.published)
            ||mesh.primitive_topology()!=PrimitiveTopology::TriangleList{return None;}
        let VertexAttributeValues::Float32x3(p)=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? else{return None;};
        let indices=mesh.try_indices_option().ok()?.map_or(p.len(),|i|i.len());
        (p.as_ptr() as usize==self.allocation&&p.len()==self.positions&&indices==self.indices).then_some(self.live)
    }
}

#[derive(SystemParam)]
pub struct SceneContactQuery<'w, 's> {
    meshes: Res<'w, Assets<Mesh>>,
    cut: physical_index::ReadCut,
    index: Local<'s, std::cell::RefCell<physical_index::SceneIndex>>,
    bank: Local<'s, std::cell::RefCell<physical_index::MeshBank>>,
    tagged: Query<
        'w,
        's,
        (
            Entity,
            &'static Mesh3d,
            &'static GlobalTransform,
            Option<&'static InheritedVisibility>,
            Option<&'static Aabb>,
            &'static SceneContactTag,
            Option<&'static TreeSurface>,
            Option<&'static PublishedContactBounds>,
            Option<&'static ContactGeometryEpoch>,
        ),
    >,
}

/// Geometry belongs to the same triangle which passed the coverage test.
/// It is never consulted for picking, tie-breaking or authorizing thaw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TriangleWitness {
    pub index: usize,
    pub barycentric: Vec3,
    pub world_vertices: [Vec3; 3],
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct SurfaceHit {
    pub hit: SceneHit,
    pub surface: Option<(Vec3, Vec3)>,
    pub entity: Entity,
    pub mesh: AssetId<Mesh>,
    pub triangle: Option<TriangleWitness>,
}

type ContactRow<'a> = (
    Entity, &'a Mesh3d, &'a GlobalTransform, Option<&'a InheritedVisibility>,
    Option<&'a Aabb>, &'a SceneContactTag, Option<&'a TreeSurface>,
    Option<&'a PublishedContactBounds>, Option<&'a ContactGeometryEpoch>,
);

impl SceneContactQuery<'_, '_> {
    /// Returns actual triangle hits within configured reach. On Err, suppress
    /// thaw for this frame; missing/unsupported visible geometry must not
    /// silently allow a contact behind a wall.
    pub fn collect(&self, aim: AimRay) -> Result<Vec<SceneHit>, SceneContactError> {
        Ok(self
            .collect_with_surfaces(aim)?
            .into_iter()
            .map(|h| h.hit)
            .collect())
    }

    pub(crate) fn collect_with_surfaces(
        &self,
        aim: AimRay,
    ) -> Result<Vec<SurfaceHit>, SceneContactError> {
        let mode=physical_index::mode();
        if mode==physical_index::Mode::Legacy{
            return self.collect_from_rows(aim,self.tagged.iter(),false);
        }
        // Scope is a single immutable ECS fetch, not a render frame or a
        // change tick. A second heat validation in the same cut may reuse
        // exact physical triangle observations; gameplay remains rechecked.
        if let Some((_,hits))=self.cut.rays.borrow().iter().find(|(r,_)|*r==aim){
            return hits.clone();
        }
        let mut index=self.index.borrow_mut();
        if !self.cut.synced.get(){
            index.sync(self.tagged.iter(),&self.meshes);
            self.cut.synced.set(true);
        }
        let ids=index.candidates(aim);
        drop(index);
        let hits=if let Some(ids)=ids{
            self.collect_from_rows(aim,ids.into_iter().filter_map(|id|self.tagged.get(id).ok()),true)
        }else{self.collect_from_rows(aim,self.tagged.iter(),true)};
        let hits=if mode==physical_index::Mode::Shadow{
            let original=self.collect_from_rows(aim,self.tagged.iter(),false);
            if hits!=original{bevy::log::warn!("physical contact parity mismatch; authoritative legacy result retained");}
            original
        }else{hits};
        let mut memo=self.cut.rays.borrow_mut();
        // Keep only small results (two actors + synchronous rechecks).
        if memo.len()<4 && hits.as_ref().map_or(true,|v|v.len()<=256){memo.push((aim,hits.clone()));}
        hits
    }
    /// Cosmetic callers may restrict the existing exact contact query to a
    /// bounded, currently verified authored scene hierarchy. No change to
    /// canonical thaw queries, ray math, surface coverage, or heat authority.
    /// Callers supply distinct members of the current hierarchy. Missing or
    /// untagged IDs did not participate in the whole-world query either.
    pub(crate) fn collect_from_entities(&self, aim:AimRay, ids:impl IntoIterator<Item=Entity>)
        -> Result<Vec<SurfaceHit>,SceneContactError> {
        self.collect_from_rows(aim,ids.into_iter().filter_map(|id|self.tagged.get(id).ok()),physical_index::mode()==physical_index::Mode::Indexed)
    }

    fn collect_from_rows<'a>(&'a self, aim:AimRay, rows:impl IntoIterator<Item=ContactRow<'a>>,use_index:bool)
        ->Result<Vec<SurfaceHit>,SceneContactError> {
        let ray = Ray3d::new(
            aim.origin(),
            Dir3::new(aim.direction()).expect("validated AimRay"),
        );
        let mut budget = MAX_CONTACT_TRIANGLES;
        let mut hits = Vec::new();
        // Shared authored GLBs without an exclusive publisher witness can
        // still reuse the exact scan for this immutable Assets borrow only.
        // Never carry this memo across ray calls or mesh mutation.
        let mut current_bounds=std::collections::HashMap::<AssetId<Mesh>,Option<Aabb>>::new();
        for (entity, mesh3d, global, visibility, aabb, tag, tree, proof, epoch) in rows {
            let Some(kind) = tag.kind() else {
                continue;
            };
            if visibility.is_some_and(|v| !v.get()) {
                continue;
            }
            let transform = global.affine();
            if !transform.is_finite() {
                return Err(SceneContactError::InvalidTransform(entity));
            }
            // Fully collapsed geometry (e.g. melted icicle) has no rendered
            // triangle area. Do not inverse a singular transform.
            if transform.matrix3.determinant().abs() <= f32::MIN_POSITIVE {
                continue;
            }
            let current_mesh = self.meshes.get(&mesh3d.0);

            // Static SOLID meshes can use Bevy's model-space bounds, while
            // animated snow changes positions under the same entity/handle
            // and requires its CURRENT bounds, not Bevy's stale cached AABB.
            let dynamic = matches!(
                tag,
                SceneContactTag::SnowSurface(_) | SceneContactTag::ShaderVertexAlpha(_)
            );
            // Cap batches publish a conservative box spanning the entire
            // extrusion. Do not scan every distant crown on each aim query.
            let cap = matches!(tree, Some(TreeSurface::Caps(_)));
            let bounds = if dynamic && !cap {
                current_mesh.and_then(|mesh|{
                    let id=mesh3d.0.id();
                    proof.and_then(|p|p.current(id,mesh,epoch,aabb))
                        .or_else(||*current_bounds.entry(id).or_insert_with(||live_bounds(mesh)))
                })
            } else {
                aabb.copied()
                    .or_else(|| current_mesh.and_then(MeshAabb::get_aabb))
            };
            let Some(bounds) = bounds.or_else(|| aabb.copied()) else {
                return Err(if current_mesh.is_none() {
                    SceneContactError::MissingMesh(entity)
                } else {
                    SceneContactError::InvalidMesh(entity)
                });
            };
            let Some(near) = ray_aabb_intersection_3d(
                ray,
                &Aabb3d::new(bounds.center, bounds.half_extents),
                &transform,
            ) else {
                continue;
            };
            if !near.is_finite() || near > aim.reach_m() {
                continue;
            }
            let mesh = current_mesh.ok_or(SceneContactError::MissingMesh(entity))?;
            let coverage = if cap {
                SnowCoverageMode::ShaderVertexAlpha
            } else {
                tag.coverage_mode()
            };
            if let Some((distance_m, surface, triangle, witness)) =
                (if use_index && coverage==SnowCoverageMode::Opaque {
                    let published=proof.and_then(|p|p.current(mesh3d.id(),mesh,epoch,aabb)
                        .map(|_|(entity,p.token,p.allocation)));
                    self.bank.borrow_mut().cast(&self.cut,mesh3d.id(),mesh,published,aim,ray,&transform,&mut budget)
                }else{None}).map_or_else(
                    ||mesh_contact(aim,ray,mesh,&transform,coverage,&mut budget),
                    |hit|hit.map(|hit|hit.and_then(|h|finish_hit(aim,h))),
                ).map_err(
                    |e| match e {
                        MeshContactError::Malformed => SceneContactError::InvalidMesh(entity),
                        MeshContactError::WorkLimit => SceneContactError::WorkLimit,
                    },
                )?
            {
                // Only replace the hit on the actual rendered wood/leaf
                // primitive. No root sphere, no ray continuation past it.
                let kind = match tree.and_then(|t| t.owner(triangle)) {
                    Some(id) => SceneKind::SnowSurface(id),
                    None => kind,
                };
                hits.push(SurfaceHit {
                    hit: SceneHit { distance_m, kind },
                    surface,
                    entity,
                    mesh: mesh3d.0.id(),
                    triangle: witness,
                });
            }
        }
        // Stable ordering, including coincident blocker/snow contacts. The
        // final ground/scene priority remains in preview_aim::first_contact.
        hits.sort_by(|a, b| {
            let (a, b) = (a.hit, b.hit);
            a.distance_m
                .total_cmp(&b.distance_m)
                .then_with(|| kind_key(a.kind).cmp(&kind_key(b.kind)))
        });
        Ok(hits)
    }
}

fn kind_key(kind: SceneKind) -> (u8, u64) {
    match kind {
        SceneKind::SolidBlocker => (0, 0),
        SceneKind::SnowSurface(id) => (1, id),
    }
}

fn live_bounds(mesh: &Mesh) -> Option<Aabb> {
    let VertexAttributeValues::Float32x3(p) = mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()?
    else {
        return None;
    };
    Aabb::enclosing(p.iter().copied().map(Vec3::from_array))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MeshContactError {
    Malformed,
    WorkLimit,
}

/// Use Bevy's actual mesh triangle intersection, not its SimplifiedMesh or
/// bounds as a hit. Both front and back faces block local thaw contact, which
/// is important for interior cabin walls; no hit is invented for empty bounds.
fn mesh_contact(
    aim: AimRay,
    ray: Ray3d,
    mesh: &Mesh,
    affine: &Affine3A,
    coverage_mode: SnowCoverageMode,
    budget: &mut usize,
) -> Result<Option<(f32, Option<(Vec3, Vec3)>, usize, Option<TriangleWitness>)>, MeshContactError> {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return Err(MeshContactError::Malformed);
    }
    let Ok(VertexAttributeValues::Float32x3(positions)) =
        mesh.try_attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return Err(MeshContactError::Malformed);
    };
    let indices = mesh
        .try_indices_option()
        .map_err(|_| MeshContactError::Malformed)?;
    let len = match indices {
        Some(Indices::U16(i)) => i.len(),
        Some(Indices::U32(i)) => i.len(),
        None => positions.len(),
    };
    if len % 3 != 0 {
        return Err(MeshContactError::Malformed);
    }
    let triangles = len / 3;
    *budget = budget
        .checked_sub(triangles)
        .ok_or(MeshContactError::WorkLimit)?;
    if positions.iter().any(|p| !Vec3::from_array(*p).is_finite()) {
        return Err(MeshContactError::Malformed);
    }
    let hit = match indices {
        Some(Indices::U16(i)) => {
            if i.iter().any(|&v| v as usize >= positions.len()) {
                return Err(MeshContactError::Malformed);
            }
            ray_mesh_intersection(
                ray,
                affine,
                positions,
                None,
                Some(i),
                None,
                Backfaces::Include,
            )
        }
        Some(Indices::U32(i)) => {
            if i.iter().any(|&v| v as usize >= positions.len()) {
                return Err(MeshContactError::Malformed);
            }
            ray_mesh_intersection(
                ray,
                affine,
                positions,
                None,
                Some(i),
                None,
                Backfaces::Include,
            )
        }
        None => ray_mesh_intersection::<u32>(
            ray,
            affine,
            positions,
            None,
            None,
            None,
            Backfaces::Include,
        ),
    };
    // The initial geometric nearest point may have been discarded by the
    // animated snow shader. Keep the same bounded triangle budget for searching
    // another visible triangle on that mesh. Unrelated opaque meshes, including
    // icicles and ordinary caps, never interpret their color as coverage.
    let Some(hit) = hit else {
        return Ok(None);
    };
    if metric(aim,&hit).is_none() {
        return Ok(None);
    }
    let visible = nearest_visible_after_hit(mesh, affine, ray, hit, coverage_mode, budget)
        .map_err(|e| match e {
            CoverageError::WorkLimit => MeshContactError::WorkLimit,
            _ => MeshContactError::Malformed,
        })?;
    Ok(visible.and_then(|hit|finish_hit(aim,hit)))
}

fn metric(aim:AimRay,h:&bevy::picking::mesh_picking::ray_cast::RayMeshHit)->Option<f32>{
        let d = (h.point - aim.origin()).dot(aim.direction());
        let sideways = (h.point - aim.point_at(d)).length();
        (d.is_finite() && d >= 0. && d <= aim.reach_m() && sideways <= 0.0003).then_some(d)
}

fn finish_hit(aim:AimRay,hit:bevy::picking::mesh_picking::ray_cast::RayMeshHit)
    ->Option<(f32, Option<(Vec3,Vec3)>, usize, Option<TriangleWitness>)> {
        let distance = metric(aim,&hit)?;
        // Bevy returns world-space vertices. Using their cross product
        // also handles nonuniform scale and a back-facing winding.
        let surface = hit.triangle.and_then(|[a, b, c]| {
            let n = (b - a).cross(c - a).try_normalize()?;
            Some((hit.point, if n.dot(aim.direction()) > 0. { -n } else { n }))
        });
        let witness = hit
            .triangle_index
            .zip(hit.triangle)
            .map(|(index, world_vertices)| TriangleWitness {
                index,
                world_vertices,
                barycentric: hit.barycentric_coords,
            });
        Some((
            distance,
            surface,
            hit.triangle_index.unwrap_or(usize::MAX),
            witness,
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview_aim::{ContactKind, first_contact, pick_thaw_surface};
    use bevy::{asset::RenderAssetUsages, ecs::system::SystemState};

    fn panel(indexed: bool) -> Mesh {
        // Real triangle surface, with a triangular empty area inside its AABB.
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD,
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[0., 0., 0.], [0.8, 0., 0.], [0., 0.8, 0.]],
        );
        if indexed {
            mesh.insert_indices(Indices::U16(vec![0, 1, 2]));
        }
        mesh
    }
    fn aim(origin: Vec3, reach: f32) -> AimRay {
        AimRay::new(origin, Vec3::Z, reach).unwrap()
    }
    fn query_hits(world: &mut World, aim: AimRay) -> Result<Vec<SceneHit>, SceneContactError> {
        let mut state = SystemState::<SceneContactQuery>::new(world);
        state.get(world).unwrap().collect(aim)
    }
    fn spawn(
        world: &mut World,
        mesh: Handle<Mesh>,
        translation: Vec3,
        tag: Option<SceneContactTag>,
        visible: bool,
    ) -> Entity {
        let mut e = world.spawn((
            Mesh3d(mesh),
            GlobalTransform::from_translation(translation),
            if visible {
                InheritedVisibility::VISIBLE
            } else {
                InheritedVisibility::HIDDEN
            },
        ));
        if let Some(tag) = tag {
            e.insert(tag);
        }
        e.id()
    }

    #[test]
    fn bounded_shelter_ray_is_exact_and_does_not_visit_unrelated_meshes() {
        let mut world = World::new();
        let mut assets = Assets::<Mesh>::default();
        let mesh = assets.add(panel(true));
        world.insert_resource(assets);
        let selected = spawn(&mut world, mesh.clone(), Vec3::Z * 0.4, Some(SceneContactTag::SolidBlocker), true);
        let stale = spawn(&mut world, mesh.clone(), Vec3::Z * 0.1, Some(SceneContactTag::SolidBlocker), true);
        world.despawn(stale);
        let ignored = spawn(&mut world, mesh.clone(), Vec3::Z * 0.2, None, true);
        let invalid = spawn(&mut world, mesh, Vec3::splat(f32::NAN), Some(SceneContactTag::SolidBlocker), true);
        let mut state = SystemState::<SceneContactQuery>::new(&mut world);
        let q = state.get(&world).unwrap();
        let ray = aim(Vec3::new(0.1,0.1,0.0),1.0);
        let hits = q.collect_from_entities(ray, [stale, ignored, selected]).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].entity, selected);
        assert!((hits[0].hit.distance_m - 0.4).abs() < 0.00001);
        assert!(hits[0].triangle.is_some());
        assert!(matches!(q.collect_from_entities(ray,[invalid]), Err(SceneContactError::InvalidTransform(e)) if e==invalid));
        assert!(matches!(q.collect(ray), Err(SceneContactError::InvalidTransform(e)) if e==invalid));
    }

    #[test]
    fn actual_triangle_not_bounds_and_exact_local_reach() {
        let mut world = World::new();
        let mut assets = Assets::<Mesh>::default();
        let solid = assets.add(panel(true));
        let near = assets.add(panel(false));
        world.insert_resource(assets);
        spawn(
            &mut world,
            solid,
            Vec3::new(0., 0., 0.3),
            Some(SceneContactTag::SolidBlocker),
            true,
        );
        spawn(
            &mut world,
            near,
            Vec3::new(0.5, 0.5, 0.5),
            Some(SceneContactTag::SnowSurface(44)),
            true,
        );
        // Inside panel AABB but outside its triangle. Far snow really hit.
        let r = aim(Vec3::new(0.65, 0.65, 0.), 0.5);
        let hits = query_hits(&mut world, r).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, SceneKind::SnowSurface(44));
        assert_eq!(hits[0].distance_m, 0.5);
        assert!(
            query_hits(&mut world, aim(Vec3::new(0.65, 0.65, 0.), 0.4999))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn near_solid_blocks_far_snow_hidden_fx_and_ground_never_participate() {
        let mut world = World::new();
        let mut assets = Assets::<Mesh>::default();
        let mesh = assets.add(panel(true));
        world.insert_resource(assets);
        spawn(&mut world, mesh.clone(), Vec3::new(0., 0., 0.1), None, true); // ground/FX not tagged
        spawn(
            &mut world,
            mesh.clone(),
            Vec3::new(0., 0., 0.12),
            Some(SceneContactTag::Ignore),
            true,
        );
        spawn(
            &mut world,
            mesh.clone(),
            Vec3::new(0., 0., 0.15),
            Some(SceneContactTag::SnowSurface(9)),
            false,
        );
        spawn(
            &mut world,
            mesh.clone(),
            Vec3::new(0., 0., 0.3),
            Some(SceneContactTag::SolidBlocker),
            true,
        );
        spawn(
            &mut world,
            mesh,
            Vec3::new(0., 0., 0.45),
            Some(SceneContactTag::SnowSurface(2)),
            true,
        );
        let r = aim(Vec3::new(0.1, 0.1, 0.), 0.5);
        let hits = query_hits(&mut world, r).unwrap();
        assert_eq!(hits.len(), 2);
        let hit = first_contact(r, |_| Some(-2.), hits.clone()).unwrap();
        assert_eq!(hit.kind, ContactKind::SolidBlocker);
        assert!(pick_thaw_surface(r, |_| Some(-2.), hits).is_none());
    }

    #[test]
    fn current_snow_positions_not_stale_aabb_and_nonuniform_transform() {
        let mut world = World::new();
        let mut assets = Assets::<Mesh>::default();
        let mesh = assets.add(panel(false));
        world.insert_resource(assets);
        let e = spawn(
            &mut world,
            mesh.clone(),
            Vec3::ZERO,
            Some(SceneContactTag::SnowSurface(7)),
            true,
        );
        world.entity_mut(e).insert(Aabb::from_min_max(
            Vec3::new(10., 10., 10.),
            Vec3::new(11., 11., 11.),
        ));
        world.entity_mut(e).insert(GlobalTransform::from(
            Transform::from_xyz(0., 0., 0.1).with_scale(Vec3::new(2., 0.5, 2.)),
        ));
        let r = aim(Vec3::new(0.1, 0.1, 0.), 0.5);
        assert!((query_hits(&mut world, r).unwrap()[0].distance_m - 0.1).abs() < 1e-6);
        world
            .resource_mut::<Assets<Mesh>>()
            .get_mut(&mesh)
            .unwrap()
            .insert_attribute(
                Mesh::ATTRIBUTE_POSITION,
                vec![[0., 0., 0.15], [0.8, 0., 0.15], [0., 0.8, 0.15]],
            );
        assert!((query_hits(&mut world, r).unwrap()[0].distance_m - 0.4).abs() < 1e-6);
    }

    #[test]
    fn shader_tag_skips_discarded_actual_triangle_without_hiding_opaque_caps() {
        let mut world = World::new();
        let mut assets = Assets::<Mesh>::default();
        let mut animated = panel(false);
        animated.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [0., 0., 0.2],
                [0.8, 0., 0.2],
                [0., 0.8, 0.2],
                [0., 0., 0.4],
                [0.8, 0., 0.4],
                [0., 0.8, 0.4],
            ],
        );
        animated.insert_attribute(
            Mesh::ATTRIBUTE_COLOR,
            vec![
                [1., 1., 1., 0.],
                [1., 1., 1., 0.],
                [1., 1., 1., 0.],
                [1., 1., 1., 1.],
                [1., 1., 1., 1.],
                [1., 1., 1., 1.],
            ],
        );
        let animated = assets.add(animated);
        let mut opaque = panel(false);
        opaque.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1., 1., 1., 0.]; 3]);
        let opaque = assets.add(opaque);
        world.insert_resource(assets);
        spawn(
            &mut world,
            animated.clone(),
            Vec3::ZERO,
            Some(SceneContactTag::ShaderVertexAlpha(81)),
            true,
        );
        let r = aim(Vec3::new(0.1, 0.1, 0.), 0.5);
        let hits = query_hits(&mut world, r).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, SceneKind::SnowSurface(81));
        assert!((hits[0].distance_m - 0.4).abs() < 1e-6);
        assert!(
            query_hits(&mut world, aim(Vec3::new(0.1, 0.1, 0.), 0.3))
                .unwrap()
                .is_empty()
        );
        // Fully collapsed animated surface no longer occludes ordinary opaque
        // geometry, even if the opaque mesh also has zero vertex alpha.
        world
            .resource_mut::<Assets<Mesh>>()
            .get_mut(&animated)
            .unwrap()
            .insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1., 1., 1., 0.]; 6]);
        spawn(
            &mut world,
            opaque,
            Vec3::new(0., 0., 0.35),
            Some(SceneContactTag::SnowSurface(9)),
            true,
        );
        let hits = query_hits(&mut world, r).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, SceneKind::SnowSurface(9));
        assert!((hits[0].distance_m - 0.35).abs() < 1e-6);
    }

    #[test]
    fn shader_tag_required_color_fails_closed_in_scene_query() {
        let mut world = World::new();
        let mut assets = Assets::<Mesh>::default();
        let mesh = assets.add(panel(false));
        world.insert_resource(assets);
        let e = spawn(
            &mut world,
            mesh,
            Vec3::new(0., 0., 0.2),
            Some(SceneContactTag::ShaderVertexAlpha(9)),
            true,
        );
        assert_eq!(
            query_hits(&mut world, aim(Vec3::new(0.1, 0.1, 0.), 0.5)),
            Err(SceneContactError::InvalidMesh(e))
        );
    }
    #[test]
    fn malformed_triangle_fail_closed_and_work_budget() {
        let mut mesh = panel(false);
        mesh.insert_indices(Indices::U32(vec![0, 1, 9]));
        let r = aim(Vec3::new(0.1, 0.1, -0.1), 0.5);
        let ray = Ray3d::new(r.origin(), Dir3::Z);
        assert_eq!(
            mesh_contact(
                r,
                ray,
                &mesh,
                &Affine3A::IDENTITY,
                SnowCoverageMode::Opaque,
                &mut 10
            ),
            Err(MeshContactError::Malformed)
        );
        assert_eq!(
            mesh_contact(
                r,
                ray,
                &panel(false),
                &Affine3A::IDENTITY,
                SnowCoverageMode::Opaque,
                &mut 0
            ),
            Err(MeshContactError::WorkLimit)
        );
    }
}

#[cfg(test)]
mod publisher_bounds_tests {
    use super::*;
    #[test]
    fn published_bounds_require_matching_private_mesh_epoch_shape_and_ecs_bounds() {
        let mut assets=Assets::<Mesh>::default();
        let handle=assets.add(Mesh::from(Cuboid::new(1.,2.,3.)));
        let another=assets.add(Mesh::from(Cuboid::new(1.,2.,3.)));
        let mesh=assets.get(&handle).unwrap();
        let bounds=live_bounds(mesh).unwrap();
        let (epoch,proof)=PublishedContactBounds::capture(handle.id(),mesh,1,bounds).unwrap();
        assert_eq!(proof.current(handle.id(),mesh,Some(&epoch),Some(&bounds)),Some(bounds));
        assert!(proof.current(handle.id(),mesh,None,Some(&bounds)).is_none());
        assert!(proof.current(another.id(),assets.get(&another).unwrap(),Some(&epoch),Some(&bounds)).is_none());
        let next=ContactGeometryEpoch{mesh:handle.id(),epoch:2};
        assert!(proof.current(handle.id(),mesh,Some(&next),Some(&bounds)).is_none());
        let stale=Aabb::from_min_max(Vec3::splat(-0.1),Vec3::splat(0.1));
        assert!(proof.current(handle.id(),mesh,Some(&epoch),Some(&stale)).is_none());
    }
    #[derive(Component,PartialEq)]
    struct Probe(u32);
    #[test]
    fn equal_component_write_preserves_change_tick_and_repairs_missing_data() {
        let mut w=World::new();
        let e=w.spawn(Probe(1)).id();
        let original=w.entity(e).get_ref::<Probe>().unwrap().last_changed();
        w.increment_change_tick();
        assert!(!set_component_if_changed(&mut w.entity_mut(e),Probe(1)));
        assert_eq!(w.entity(e).get_ref::<Probe>().unwrap().last_changed(),original);
        assert!(set_component_if_changed(&mut w.entity_mut(e),Probe(2)));
        assert_ne!(w.entity(e).get_ref::<Probe>().unwrap().last_changed(),original);
        w.entity_mut(e).remove::<Probe>();
        assert!(set_component_if_changed(&mut w.entity_mut(e),Probe(2)));
        assert_eq!(w.get::<Probe>(e).unwrap().0,2);
    }
}
