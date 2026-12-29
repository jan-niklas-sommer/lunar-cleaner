//! E281 stable spherical tree icicles, using only the verified original GLB
//! contact anchors shared with the local entry. Real visible cone triangles
//! use the existing generated object-frost attachment; no alternate mark,
//! ground/wallet authority, cap mesh, or speculative contact.
#[path = "vegetation_icicle_anchors.rs"]
mod anchors;
use crate::{
    global_decor_render::{
        DecorBaseSlot, DecorBodyPose, DecorCurrentLod, DecorIdentity, DecorScene,
    },
    global_decor_stream::{DecorId, DecorLod},
    global_object_frost::{
        ConfirmedObjectFrostRead, ObjectFrostSite, ObjectPresentationStamp, ObjectSurface,
        VegetationFrostAttachment, active_geometry, frost_contact_tag, object_site_at_mesh_point,
    },
    preview_scene_contact::SceneContactTag,
    preview_snow_coverage::SnowCoverageMode,
    preview_streaming_mesh::LocalFrame,
};
use bevy::{
    camera::primitives::Aabb, light::NotShadowCaster, material::OpaqueRendererMethod,
    math::DVec3, mesh::VertexAttributeValues, prelude::*,
};
use std::collections::{BTreeMap, BTreeSet};
const MAX_SCENES: usize = 4096;
const MAX_TREE_SOURCES: usize = 256;
const MAX_SOURCE_NODES: usize = 8192;
const MAX_ICICLES_PER_TREE: usize = 3;
const MAX_ROOT_SCALE: f32 = 1.25;
const THAW_RATE: f32 = 2.1; // existing local anchored retraction, no alpha
const HIDDEN_FRACTION: f32 = 0.012;
const AXIS_STEPS: usize = 8; // max .45*1.25/16 axial error < .036m; radius < .049m

/// Native global art only. Preserve every original cone position, normal, UV,
/// index and measured support dimension; add just a linear RGB vertex tint.
/// The authored cone's +Y tip points down after the hanging transform, so the
/// cloudy attachment transitions smoothly into cooler blue ice at the tip.
fn native_ice_mesh() -> Mesh {
    let mut mesh = Mesh::from(Cone::new(anchors::ICE_CONE_RADIUS_M, 1.));
    let Ok(VertexAttributeValues::Float32x3(positions)) =
        mesh.try_attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return mesh;
    };
    let frosted_base = Vec3::new(0.76, 0.88, 0.96);
    let blue_tip = Vec3::new(0.37, 0.61, 0.81);
    let pigment = positions
        .iter()
        .map(|p| {
            let t = (p[1] + 0.5).clamp(0., 1.);
            frosted_base.lerp(blue_tip, t).extend(1.).to_array()
        })
        .collect::<Vec<_>>();
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, pigment);
    mesh
}

/// Opaque dielectric ice with a modest forward PBR highlight, not metallic
/// blue plastic or a transparency-dependent second mesh/coverage layer.
fn native_ice_material() -> StandardMaterial {
    StandardMaterial {
        base_color: Color::WHITE,
        alpha_mode: AlphaMode::Opaque,
        opaque_render_method: OpaqueRendererMethod::Forward,
        metallic: 0.,
        perceptual_roughness: 0.43,
        reflectance: 0.44,
        ior: 1.31,
        clearcoat: 0.22,
        clearcoat_perceptual_roughness: 0.28,
        ..default()
    }
}

#[derive(Clone, Copy, Debug)]
struct Source {
    id: DecorId,
    root: Entity,
    scene: Entity,
    pose: DecorBodyPose,
    stem: &'static str,
    anchors: &'static [[f32; 4]],
}
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct GlobalTreeIcicle {
    pub id: DecorId,
    pub index: u8,
    /// Immutable original model coordinate and measured physical support radius.
    pub anchor_model: Vec3,
    pub radius_model: f32,
    pub full_length_model: f32,
    pub fraction: f32,
}
struct Ice {
    entity: Entity,
    model: GlobalTreeIcicle,
    target: f32,
}
struct Tree {
    source: Source,
    ice: Vec<Ice>,
    applied: Vec<(Vec3, f32)>,
}
#[derive(Default, Debug, Clone, Copy)]
pub struct IcicleStats {
    pub authority_available: bool,
    pub trees: usize,
    pub resident: usize,
    pub built: usize,
    pub removed: usize,
    pub updated: usize,
    pub deferred: usize,
}
#[derive(Resource, Default)]
pub struct GlobalVegetationIcicles {
    trees: BTreeMap<DecorId, Tree>,
    revision: Option<ObjectPresentationStamp>,
    /// Presentation-only comparison cache, never an object-mark owner.
    mark_cache: BTreeMap<DecorId, Vec<(Vec3, f32)>>,
    mesh: Option<Handle<Mesh>>,
    material: Option<Handle<StandardMaterial>>,
}
fn visible(world: &World, e: Entity) -> bool {
    world.get_entity(e).is_ok()
        && !world
            .get::<Visibility>(e)
            .is_some_and(|v| *v == Visibility::Hidden)
        && !world
            .get::<InheritedVisibility>(e)
            .is_some_and(|v| !v.get())
}
fn lod_num(lod: DecorLod) -> u8 {
    match lod {
        DecorLod::Lod0 => 0,
        DecorLod::Lod1 => 1,
        DecorLod::Lod2 => 2,
    }
}
fn approved_path(path: &str, lod: DecorLod) -> Option<(&'static str, &'static [[f32; 4]])> {
    // Exact approved path and exact supported LOD. In particular no Claude
    // alias or unverified sapling/willow/deadwood fallback is accepted.
    let suffix = format!("_lod{}.glb", lod_num(lod));
    let stem = path.strip_prefix("forest/nature/")?.strip_suffix(&suffix)?;
    let (canonical, _, lod0, table) = anchors::TREES.iter().find(|(s, _, _, _)| *s == stem)?;
    if (*lod0 && lod != DecorLod::Lod0) || table.is_empty() || table.len() > MAX_ICICLES_PER_TREE {
        return None;
    }
    Some((*canonical, *table))
}
fn valid_pose(p: DecorBodyPose) -> bool {
    p.scale.is_finite()
        && p.scale.min_element() > 0.
        && p.scale.max_element() <= MAX_ROOT_SCALE + 1e-5
        && (p.scale.max_element() - p.scale.min_element()).abs() <= 1e-5
        && LocalFrame::from_axes(p.origin, p.x, p.y, p.z).is_ok()
}
fn ready_source(world: &World, s: &Source, frame: LocalFrame) -> bool {
    let Some(meshes) = world.get_resource::<Assets<Mesh>>() else {
        return false;
    };
    let mut todo = vec![s.scene];
    let mut visited = BTreeSet::new();
    let mut found = false;
    while let Some(e) = todo.pop() {
        if !visited.insert(e) || visited.len() > MAX_SOURCE_NODES {
            return false;
        }
        if !visible(world, e) {
            continue;
        }
        if let Some(children) = world.get::<Children>(e) {
            todo.extend(children.iter());
        }
        let Some(handle) = world.get::<Mesh3d>(e) else {
            continue;
        };
        let Some(mesh) = meshes.get(&handle.0) else {
            return false;
        };
        if mesh.count_vertices() < 3 {
            return false;
        }
        let Ok(g) = active_geometry(world, e) else {
            return false;
        };
        if g.id != s.id
            || g.scene != s.scene
            || g.surface != ObjectSurface::VegetationSource
            || object_site_at_mesh_point(world, e, frame, Vec3::ZERO).is_err()
        {
            return false;
        }
        found = true;
    }
    found
}
fn sources(world: &mut World, frame: LocalFrame, observer: DVec3) -> Option<Vec<Source>> {
    let mut q = world.query::<(Entity, &DecorScene, &ChildOf, &Name)>();
    let candidates = q
        .iter(world)
        .take(MAX_SCENES + 1)
        .map(|(e, s, p, n)| (e, *s, p.parent(), n.as_str().to_owned()))
        .collect::<Vec<_>>();
    if candidates.len() > MAX_SCENES {
        return None;
    }
    let mut all = Vec::new();
    for (scene, s, slot, path) in candidates {
        if s.frost
            || !matches!(s.id, DecorId::Vegetation(_))
            || !visible(world, scene)
            || !visible(world, slot)
        {
            continue;
        }
        let Some((stem, table)) = approved_path(&path, s.lod) else {
            continue;
        };
        let Some(root) = world.get::<ChildOf>(slot).map(ChildOf::parent) else {
            continue;
        };
        if world.get::<DecorBaseSlot>(slot).is_none_or(|b| b.0 != s.id)
            || !visible(world, root)
            || world.get::<DecorIdentity>(root).is_none_or(|i| i.0 != s.id)
            || world
                .get::<DecorCurrentLod>(root)
                .is_none_or(|l| l.0 != s.lod)
        {
            continue;
        }
        let Some(&pose) = world.get::<DecorBodyPose>(root) else {
            continue;
        };
        if !valid_pose(pose) {
            continue;
        }
        all.push(Source {
            id: s.id,
            root,
            scene,
            pose,
            stem,
            anchors: table,
        });
    }
    all.sort_by(|a, b| {
        a.pose
            .origin
            .distance_squared(observer)
            .total_cmp(&b.pose.origin.distance_squared(observer))
            .then(a.id.cmp(&b.id))
    });
    let mut seen = BTreeSet::new();
    let mut duplicates = BTreeSet::new();
    for s in &all {
        if !seen.insert(s.id) {
            duplicates.insert(s.id);
        }
    }
    all.retain(|s| !duplicates.contains(&s.id));
    all.truncate(MAX_TREE_SOURCES);
    all.retain(|s| ready_source(world, s, frame));
    Some(all)
}
fn stable_length(id: DecorId, index: u8) -> f32 {
    let DecorId::Vegetation(v) = id else {
        return anchors::ICE_LENGTH_MIN_M;
    };
    let mut x =
        v.0.wrapping_add(u64::from(index).wrapping_mul(0x9e3779b97f4a7c15))
            .wrapping_add(0xe281_1ce1_c1e5);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^= x >> 31;
    anchors::ICE_LENGTH_MIN_M
        + ((x >> 40) as f32 / (1u32 << 24) as f32) * anchors::ICE_LENGTH_SPAN_M
}
fn site(source: &Source, model: Vec3) -> ObjectFrostSite {
    let p = model * source.pose.scale;
    let d = p.as_dvec3();
    ObjectFrostSite {
        id: source.id,
        surface: ObjectSurface::VegetationSnow,
        model_point: model.as_dvec3(),
        object_point_m: p,
        body_point: source.pose.origin
            + source.pose.x * d.x
            + source.pose.y * d.y
            + source.pose.z * d.z,
    }
}
fn confirmed_fraction(
    source: &Source,
    ice: GlobalTreeIcicle,
    marks: &dyn ConfirmedObjectFrostRead,
) -> Option<f32> {
    // Read the immutable full cone axis (not a synthetic heat hit). Closely
    // spaced samples plus the measured radius are inside the actual cone
    // volume and cover a real surface hit at min .10m mark radius, even
    // after prior retraction. The same stable mark controls later revisit.
    let mut result = 1f32;
    for j in 0..=AXIS_STEPS {
        let p = ice.anchor_model - Vec3::Y * ice.full_length_model * (j as f32 / AXIS_STEPS as f32);
        result = result.min(marks.coverage_at(&site(source, p))?);
    }
    result.is_finite().then_some(result.clamp(0., 1.))
}
fn transform(source: &Source, model: GlobalTreeIcicle, frame: LocalFrame) -> Transform {
    let local = anchors::hanging_transform(
        model.anchor_model,
        model.radius_model,
        model.full_length_model,
        model.fraction.max(0.001),
    );
    source.pose.transform(frame).mul_transform(local)
}
fn publish(world: &mut World, source: &Source, ice: &Ice, frame: LocalFrame) -> bool {
    if world.get_entity(ice.entity).is_err() {
        return false;
    }
    let tr = transform(source, ice.model, frame);
    let shown = ice.model.fraction >= HIDDEN_FRACTION;
    world.entity_mut(ice.entity).insert((
        ice.model,
        tr,
        GlobalTransform::from(tr),
        Visibility::Inherited,
        InheritedVisibility::VISIBLE,
        VegetationFrostAttachment {
            id: source.id,
            source_scene: source.scene,
            produced_frame: frame,
        },
    ));
    // Existing generated-geometry eligibility resolves this actual cone mesh
    // against the real active source and frame. Never invent a snow hit.
    if shown {
        if let Ok(Some(tag)) = frost_contact_tag(world, ice.entity, SnowCoverageMode::Opaque) {
            world.entity_mut(ice.entity).insert(tag);
            return true;
        }
    }
    world.entity_mut(ice.entity).insert((
        Visibility::Hidden,
        InheritedVisibility::HIDDEN,
        SceneContactTag::Ignore,
    ));
    !shown
}
impl GlobalVegetationIcicles {
    pub fn entity(&self, id: DecorId, index: u8) -> Option<Entity> {
        self.trees
            .get(&id)?
            .ice
            .iter()
            .find(|i| i.model.index == index)
            .map(|i| i.entity)
    }
    pub fn invalidate_marks(&mut self) {
        self.revision = None;
        for tree in self.trees.values_mut() {
            tree.applied.clear();
        }
    }
    fn remove(&mut self, world: &mut World, id: DecorId) -> usize {
        let Some(tree) = self.trees.remove(&id) else {
            return 0;
        };
        let n = tree.ice.len();
        for ice in tree.ice {
            if world.get_entity(ice.entity).is_ok() {
                world.despawn(ice.entity);
            }
        }
        n
    }
    pub fn clear(&mut self, world: &mut World) {
        let ids = self.trees.keys().copied().collect::<Vec<_>>();
        for id in ids {
            self.remove(world, id);
        }
        if let Some(h) = self.mesh.take() {
            if let Some(mut meshes) = world.get_resource_mut::<Assets<Mesh>>() {
                meshes.remove(h.id());
            }
        }
        if let Some(h) = self.material.take() {
            if let Some(mut mats) = world.get_resource_mut::<Assets<StandardMaterial>>() {
                mats.remove(h.id());
            }
        }
        self.revision = None;
        self.mark_cache.clear();
    }
    /// After existing decor activation and transform propagation (or explicit
    /// rebase synchronization), before actual contact picks. Never use as an
    /// authority tick: marks are immutable confirmed source only.
    pub fn sync(
        &mut self,
        world: &mut World,
        frame: LocalFrame,
        marks: &dyn ConfirmedObjectFrostRead,
        observer_body: DVec3,
        dt_s: f32,
    ) -> IcicleStats {
        let mut stats = IcicleStats::default();
        let Some(stamp) = marks.presentation_stamp() else {
            self.clear(world);
            return stats;
        };
        if self.revision.is_some_and(|previous| stamp.replaces(previous)) {
            self.clear(world);
        }
        let refresh_all = self.revision.is_none();
        if self.revision != Some(stamp) {
            let mut cache: BTreeMap<DecorId, Vec<(Vec3, f32)>> = BTreeMap::new();
            if !marks.visit_marks(&mut |m| {
                cache.entry(m.id).or_default().push((m.point_m, m.radius_m));
            }) || marks.presentation_stamp() != Some(stamp) {
                self.clear(world);
                return stats;
            }
            self.mark_cache = cache;
            self.revision = Some(stamp);
        }
        stats.authority_available = true;
        if !observer_body.is_finite()
            || !dt_s.is_finite()
            || dt_s < 0.
            || !world.contains_resource::<Assets<Mesh>>()
            || !world.contains_resource::<Assets<StandardMaterial>>()
        {
            self.clear(world);
            return stats;
        }
        let Some(current) = sources(world, frame, observer_body) else {
            self.clear(world);
            return stats;
        };
        let wanted = current
            .iter()
            .map(|s| (s.id, (s.root, s.stem)))
            .collect::<BTreeMap<_, _>>();
        let stale = self
            .trees
            .iter()
            .filter(|(id, t)| {
                wanted.get(id) != Some(&(t.source.root, t.source.stem))
                    || t.ice.iter().any(|i| world.get_entity(i.entity).is_err())
            })
            .map(|(&id, _)| id)
            .collect::<Vec<_>>();
        for id in stale {
            stats.removed += self.remove(world, id);
        }
        if !current.is_empty() {
            if self.mesh.is_none() {
                self.mesh = Some(
                    world
                        .resource_mut::<Assets<Mesh>>()
                        .add(native_ice_mesh()),
                );
            }
            if self.material.is_none() {
                self.material = Some(
                    world
                        .resource_mut::<Assets<StandardMaterial>>()
                        .add(native_ice_material()),
                );
            }
        }
        for source in current {
            let slice = self
                .mark_cache
                .get(&source.id)
                .map_or(&[][..], Vec::as_slice);
            if let Some(tree) = self.trees.get_mut(&source.id) {
                // Supported conifer LOD swaps retain identity/length/marks;
                // update source-scene witness and rebase before contact.
                let same_pose = tree.source.pose.origin == source.pose.origin
                    && tree.source.pose.scale == source.pose.scale
                    && tree.source.pose.x == source.pose.x
                    && tree.source.pose.y == source.pose.y
                    && tree.source.pose.z == source.pose.z;
                let dirty = refresh_all || !same_pose || tree.applied.as_slice() != slice;
                tree.source = source;
                for ice in &mut tree.ice {
                    if dirty {
                        if let Some(v) = confirmed_fraction(&source, ice.model, marks) {
                            ice.target = v;
                        } else {
                            ice.target = 0.;
                        }
                    }
                    let old = ice.model.fraction;
                    let amount = dt_s.min(0.08) * THAW_RATE;
                    ice.model.fraction += (ice.target - old).clamp(-amount, amount);
                    if (ice.target - ice.model.fraction).abs() < 0.0001 {
                        ice.model.fraction = ice.target;
                    }
                    if !publish(world, &source, ice, frame) {
                        stats.deferred += 1;
                    }
                    if ice.model.fraction != old || dirty {
                        stats.updated += 1;
                    }
                }
                if dirty {
                    tree.applied = slice.to_vec();
                }
                continue;
            }
            let mut list = Vec::new();
            for (index, a) in source.anchors.iter().enumerate() {
                let mut model = GlobalTreeIcicle {
                    id: source.id,
                    index: index as u8,
                    anchor_model: Vec3::new(a[0], a[1], a[2]),
                    radius_model: a[3],
                    full_length_model: stable_length(source.id, index as u8),
                    fraction: 1.,
                };
                let Some(target) = confirmed_fraction(&source, model, marks) else {
                    stats.deferred += 1;
                    continue;
                };
                model.fraction = target;
                let tr = transform(&source, model, frame);
                let entity = world
                    .spawn((
                        Name::new("E281 global measured canopy icicle"),
                        model,
                        Mesh3d(self.mesh.as_ref().unwrap().clone()),
                        MeshMaterial3d(self.material.as_ref().unwrap().clone()),
                        tr,
                        GlobalTransform::from(tr),
                        Visibility::Inherited,
                        InheritedVisibility::VISIBLE,
                        Aabb::from_min_max(
                            Vec3::new(
                                -anchors::ICE_CONE_RADIUS_M,
                                -0.5,
                                -anchors::ICE_CONE_RADIUS_M,
                            ),
                            Vec3::new(anchors::ICE_CONE_RADIUS_M, 0.5, anchors::ICE_CONE_RADIUS_M),
                        ),
                        NotShadowCaster,
                        VegetationFrostAttachment {
                            id: source.id,
                            source_scene: source.scene,
                            produced_frame: frame,
                        },
                    ))
                    .id();
                let ice = Ice {
                    entity,
                    model,
                    target,
                };
                if !publish(world, &source, &ice, frame) {
                    world.despawn(entity);
                    stats.deferred += 1;
                    continue;
                }
                list.push(ice);
                stats.built += 1;
            }
            if list.len() != source.anchors.len() {
                for ice in list {
                    world.despawn(ice.entity);
                    stats.removed += 1;
                }
                continue;
            }
            self.trees.insert(
                source.id,
                Tree {
                    source,
                    ice: list,
                    applied: slice.to_vec(),
                },
            );
        }
        stats.trees = self.trees.len();
        stats.resident = self.trees.values().map(|t| t.ice.len()).sum();
        stats
    }
}

#[cfg(test)]
mod pigment_tests {
    use super::*;

    #[test]
    fn native_pigment_changes_only_color_on_the_original_opaque_cone() {
        let original = Mesh::from(Cone::new(anchors::ICE_CONE_RADIUS_M, 1.));
        let painted = native_ice_mesh();
        for attribute in [
            Mesh::ATTRIBUTE_POSITION,
            Mesh::ATTRIBUTE_NORMAL,
            Mesh::ATTRIBUTE_UV_0,
        ] {
            assert_eq!(
                original.try_attribute(attribute).unwrap(),
                painted.try_attribute(attribute).unwrap()
            );
        }
        assert_eq!(
            original.try_indices_option().unwrap(),
            painted.try_indices_option().unwrap()
        );
        let VertexAttributeValues::Float32x3(positions) =
            painted.try_attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            panic!("original cone positions changed");
        };
        let VertexAttributeValues::Float32x4(colors) =
            painted.try_attribute(Mesh::ATTRIBUTE_COLOR).unwrap()
        else {
            panic!("expected opaque linear vertex pigment");
        };
        assert_eq!(colors.len(), positions.len());
        for (p, c) in positions.iter().zip(colors) {
            assert_eq!(c[3], 1.);
            assert!(c.iter().all(|v| v.is_finite() && (0. ..=1.).contains(v)));
            let expected = if p[1] > 0. {
                Vec3::new(0.37, 0.61, 0.81)
            } else {
                Vec3::new(0.76, 0.88, 0.96)
            };
            assert!(Vec3::new(c[0], c[1], c[2]).distance(expected) < 1e-6);
        }
        let material = native_ice_material();
        assert_eq!(material.alpha_mode, AlphaMode::Opaque);
        assert_eq!(material.metallic, 0.);
        assert_eq!(material.specular_transmission, 0.);
        assert_eq!(material.diffuse_transmission, 0.);
        assert!(material.clearcoat > 0. && material.clearcoat < 0.30);
    }
}
