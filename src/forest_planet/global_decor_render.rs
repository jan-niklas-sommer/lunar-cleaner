//! E244 stable native decor presentation. Residency owns identities; E246
//! WorldSupport owns building pose and stairs. This adapter owns only entity
//! roots/asset children, and never modifies frost authority or collision.
use crate::global_decor_stream::{DecorAnchor, DecorDelta, DecorId, DecorLod, DecorResident};
use crate::layout::{RoadSegment, VegetationAnchor, VegetationKind};
use crate::preview_streaming_mesh::LocalFrame;
use crate::preview_world_support::{DoorOpening, WorldSupport};
use crate::terrain::ForestTerrain;
use bevy::{
    math::{DQuat, DVec3, Mat3},
    prelude::*,
    world_serialization::{WorldInstance, WorldInstanceSpawner},
};
use std::collections::{BTreeMap, BTreeSet};

#[path = "global_decor_lod_fade.rs"]
pub(crate) mod lod_fade;

#[derive(Clone, Copy, Debug)]
pub struct NatureSpecies {
    pub stem: &'static str,
    pub scale_cap: f32,
}
const fn species(stem: &'static str, scale_cap: f32) -> NatureSpecies {
    NatureSpecies { stem, scale_cap }
}
// Exact overnight-approved GLB families. Caps for low vegetation retain the
// measured authored bounding boxes/visibility of the accepted local habitat.
const CONIFER: &[NatureSpecies] = &[
    species("conifers/pine_a", 1.25),
    species("conifers/pine_b", 1.25),
    species("conifers/pine_sparse", 1.25),
    species("conifers/pine_sapling", 0.48),
    species("conifers/creeping_mountain_pine", 0.66),
];
const BROADLEAF: &[NatureSpecies] = &[
    species("trees/broadleaf_canopy", 1.25),
    species("trees/frost_willow_a", 0.62),
    species("trees/frost_willow_b", 0.54),
    species("trees/frost_willow_c", 0.48),
];
const BIRCH: &[NatureSpecies] = &[
    species("trees/birch_a", 1.25),
    species("trees/birch_b", 1.25),
    species("trees/mountain_birch", 0.56),
];
const DEADWOOD: &[NatureSpecies] = &[
    species("trees/dead_tree", 1.0),
    species("rocks-deadwood/fallen_log", 0.86),
    species("rocks-deadwood/root_stump", 0.75),
    species("rocks-deadwood/mossy_glacial_boulder", 1.0),
    species("rocks-deadwood/stone_a", 0.59),
    species("rocks-deadwood/stone_b", 0.59),
    species("rocks-deadwood/stone_cluster", 0.41),
    species("rocks-deadwood/stone_tall", 0.46),
    species("rocks-deadwood/basalt_cluster", 0.58),
    species("rocks-deadwood/basalt_spire", 0.42),
    species("rocks-deadwood/twig_pebble_group", 0.87),
];
const UNDERSTORY: &[NatureSpecies] = &[
    species("shrub-flower/bush_a", 0.96),
    species("shrub-flower/berry_bush", 0.96),
    species("shrub-flower/bush_flowering", 0.88),
    species("shrub-flower/fern", 0.69),
    species("shrub-flower/plant_flowering", 0.68),
    species("shrub-flower/alpine_flower_carpet", 1.0),
    species("fungi/fungus_cluster", 0.37),
    species("fungi/fungus_low_mat", 0.61),
    species("fungi/fungus_coral_cluster", 0.46),
    species("fungi/fungus_canopy", 0.12),
    species("fungi/fungus_spire", 0.109),
    species("fungi/fungus_luminous_group", 0.49),
];
const MEADOW: &[NatureSpecies] = &[
    species("groundcover/models/grass_a", 0.70),
    species("groundcover/models/grass_sparse", 0.87),
    species("groundcover/models/dry_tuft", 0.90),
    species("groundcover/models/alpine_cushion_a", 1.04),
    species("groundcover/models/moss_patch_a", 1.0),
    species("groundcover/models/lichen_mat_a", 1.0),
    species("groundcover/models/succulent_rosette_a", 1.0),
];
const SHORE: &[NatureSpecies] = &[
    species("groundcover/models/coastal_reed", 0.87),
    species("groundcover/models/marsh_plant_low_a", 1.16),
];
// New-world habitat palettes reuse the same 44 historical originals plus
// separately authored and explicitly staged E290 desert families. Keep the
// historical owner-reviewed bank inventory, URI closure and model IDs exact.
// E290 assets have their own distinct runtime namespace and acceptance gate.
const SAGUARO: NatureSpecies = NatureSpecies { stem: "desert/saguaro", scale_cap: 0.90 };
const SANDSTONE_ARCH: NatureSpecies = NatureSpecies { stem: "desert/sandstone_arch", scale_cap: 0.90 };
const FLOWER_MEADOW: &[NatureSpecies] = &[
    species("groundcover/models/grass_a", 0.70),
    species("groundcover/models/grass_sparse", 0.87),
    species("shrub-flower/plant_flowering", 0.68),
    species("shrub-flower/alpine_flower_carpet", 1.0),
];
const ALPINE: &[NatureSpecies] = &[
    species("groundcover/models/alpine_cushion_a", 1.04),
    species("groundcover/models/lichen_mat_a", 1.0),
    species("shrub-flower/alpine_flower_carpet", 1.0),
];
const TUNDRA: &[NatureSpecies] = &[
    species("groundcover/models/lichen_mat_a", 1.0),
    species("groundcover/models/moss_patch_a", 1.0),
    species("groundcover/models/alpine_cushion_a", 1.04),
    species("groundcover/models/dry_tuft", 0.90),
];
const ARID: &[NatureSpecies] = &[
    species("groundcover/models/dry_tuft", 0.90),
    species("groundcover/models/succulent_rosette_a", 1.0),
    SAGUARO,
];
/// E290 source families are not members of the historical reviewed 44 bank.
/// The separate manifest binds their actual bytes and all three LODs.
pub fn selected_biome_species() -> impl Iterator<Item=NatureSpecies> {
    [SAGUARO,SANDSTONE_ARCH].into_iter()
}
fn palette(k: VegetationKind) -> &'static [NatureSpecies] {
    match k {
        VegetationKind::Conifer => CONIFER,
        VegetationKind::Broadleaf => BROADLEAF,
        VegetationKind::Birch => BIRCH,
        VegetationKind::Deadwood => DEADWOOD,
        VegetationKind::Understory => UNDERSTORY,
        VegetationKind::Meadow => MEADOW,
        VegetationKind::ShorePlant => SHORE,
        VegetationKind::FlowerMeadow => FLOWER_MEADOW,
        VegetationKind::Alpine => ALPINE,
        VegetationKind::Tundra => TUNDRA,
        VegetationKind::Arid => ARID,
        VegetationKind::AridRock => &[SANDSTONE_ARCH],
    }
}
pub fn approved_species() -> impl Iterator<Item = NatureSpecies> {
    [
        CONIFER, BROADLEAF, BIRCH, DEADWOOD, UNDERSTORY, MEADOW, SHORE,
    ]
    .into_iter()
    .flatten()
    .copied()
}
pub fn nature_species(v: &VegetationAnchor) -> NatureSpecies {
    let mut x = v.id.0.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^= x >> 31;
    let group = palette(v.kind);
    group[(x % group.len() as u64) as usize]
}
fn lod_num(lod: DecorLod) -> u8 {
    match lod {
        DecorLod::Lod0 => 0,
        DecorLod::Lod1 => 1,
        DecorLod::Lod2 => 2,
    }
}
pub fn nature_path(v: &VegetationAnchor, lod: DecorLod) -> String {
    let species=nature_species(v);
    if selected_biome_species().any(|s|s.stem==species.stem) {
        return format!("forest/{}_lod{}.glb",species.stem,lod_num(lod));
    }
    format!(
        "forest/nature/{}_lod{}.glb",
        species.stem,
        lod_num(lod)
    )
}
pub fn building_paths(model: &str, lod: DecorLod) -> (String, String) {
    let n = lod_num(lod);
    (
        format!("forest/claude/{model}_lod{n}.glb"),
        format!("forest/claude/{model}_frost_lod{n}.glb"),
    )
}

#[derive(Component, Clone, Copy, Debug)]
pub struct DecorIdentity(pub DecorId);
#[derive(Component, Clone, Copy, Debug)]
pub struct DecorBodyPose {
    pub origin: DVec3,
    pub x: DVec3,
    pub y: DVec3,
    pub z: DVec3,
    pub scale: Vec3,
}
impl DecorBodyPose {
    pub fn from_frame(frame: LocalFrame) -> Self {
        let o = frame.origin_body();
        Self {
            origin: o,
            x: frame.local_to_body(DVec3::X) - o,
            y: frame.local_to_body(DVec3::Y) - o,
            z: frame.local_to_body(DVec3::Z) - o,
            scale: Vec3::ONE,
        }
    }
    pub fn transform(self, frame: LocalFrame) -> Transform {
        let m = Mat3::from_cols(
            frame.vector_to_local(self.x).as_vec3(),
            frame.vector_to_local(self.y).as_vec3(),
            frame.vector_to_local(self.z).as_vec3(),
        );
        Transform::from_translation(frame.body_to_local(self.origin).as_vec3())
            .with_rotation(Quat::from_mat3(&m))
            .with_scale(self.scale)
    }
    pub fn plant(v: &VegetationAnchor, terrain: &ForestTerrain) -> Result<Self, String> {
        let support = terrain
            .sample(v.direction)
            .ok_or("invalid vegetation support")?;
        if support.ground_position().distance(v.ground_position) > 1e-7 {
            return Err("foreign vegetation anchor terrain".into());
        }
        let mut p = Self::from_frame(LocalFrame::from_radial(v.ground_position, v.direction)?);
        let (si, co) = v.yaw_radians.sin_cos();
        (p.x, p.z) = (p.x * co - p.z * si, p.x * si + p.z * co);
        // E258: rotate an intact grass/reed clump about its immutable anchor
        // to the actual sampled slope. Do not lean trees or move a clump.
        if matches!(v.kind, VegetationKind::Meadow | VegetationKind::ShorePlant
            | VegetationKind::FlowerMeadow | VegetationKind::Alpine | VegetationKind::Tundra | VegetationKind::Arid)
            && nature_species(v).stem!=SAGUARO.stem {
            let tilt = DQuat::from_rotation_arc(support.direction, support.normal);
            p.x = tilt * p.x;
            p.y = tilt * p.y;
            p.z = tilt * p.z;
        }
        p.scale = Vec3::splat((v.scale_hint as f32).min(nature_species(v).scale_cap));
        Ok(p)
    }
}
/// Stable component on the shell slot; keep authoritative thaw/presentation
/// association here (not on disposable LOD scene children).
#[derive(Component, Clone, Copy, Debug)]
pub struct DecorFrostSlot(pub DecorId);
#[derive(Component, Clone, Copy, Debug)]
pub struct DecorBaseSlot(pub DecorId);
#[derive(Component, Clone, Copy, Debug)]
pub struct DecorScene {
    pub id: DecorId,
    pub lod: DecorLod,
    pub frost: bool,
}
#[derive(Component, Clone, Copy, Debug)]
pub struct DecorCurrentLod(pub DecorLod);
#[derive(Component, Clone, Copy, Debug)]
pub struct DecorRequestedLod(pub DecorLod);
#[derive(Component)]
pub struct DecorApproachStep;
#[derive(Component)]
pub struct DecorRoadMesh;

#[path = "ice_shell/material.rs"]
pub(crate) mod ice_material;

#[derive(Clone)]
pub struct DecorMaterials {
    pub cube: Handle<Mesh>,
    pub step: Handle<StandardMaterial>,
}
/// Exact support-owned geometry contract for caller's authored masonry UVs.
/// The callback chooses a mesh only; actual placement and collider dimensions
/// are always derived from these immutable WorldSupport bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecorStepGeometry {
    pub bounds: [f64; 6],
    pub center: Vec3,
    pub size: Vec3,
}
impl DecorStepGeometry {
    fn new(a: [f64; 6]) -> Result<Self, String> {
        let center = Vec3::new(
            ((a[0] + a[1]) * 0.5) as f32,
            ((a[2] + a[3]) * 0.5) as f32,
            ((a[4] + a[5]) * 0.5) as f32,
        );
        let size = Vec3::new(
            (a[1] - a[0]) as f32,
            (a[3] - a[2]) as f32,
            (a[5] - a[4]) as f32,
        );
        if !center.is_finite() || !size.is_finite() || size.min_element() <= 0. {
            return Err("invalid authored approach step".into());
        }
        Ok(Self {
            bounds: a,
            center,
            size,
        })
    }
}
#[derive(Clone)]
pub struct DecorStepVisual {
    mesh: Handle<Mesh>,
    scale: Vec3,
}
impl DecorStepVisual {
    pub fn unit_cube(mesh: Handle<Mesh>, step: DecorStepGeometry) -> Self {
        Self {
            mesh,
            scale: step.size,
        }
    }
    /// Mesh already constructed with `step.size` and the authored UV frame,
    /// e.g. global_masonry::step_mesh(size, center). Root installs center.
    pub fn authored(mesh: Handle<Mesh>) -> Self {
        Self {
            mesh,
            scale: Vec3::ONE,
        }
    }
}
/// Actor-facing availability for a stable root. Pending children are hidden;
/// the visible old LOD remains usable until the complete replacement pair is
/// ready and the caller's material/contact preparation gate has passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecorPresence {
    pub root: Entity,
    pub requested: DecorLod,
    pub visible: Option<DecorLod>,
    pub active_main: Option<Entity>,
    pub active_frost: Option<Entity>,
    pub pending_main: Option<Entity>,
    pub pending_frost: Option<Entity>,
}

/// Road mesh vertices are expressed in the supplied absolute-body LocalFrame.
/// The caller owns road generation/material and can reuse its mesh cache.
pub struct RoadVisual {
    pub frame: LocalFrame,
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
}
#[derive(Clone, Copy, Debug)]
struct ScenePair {
    main: Entity,
    frost: Option<Entity>,
    lod: DecorLod,
}
struct Record {
    root: Entity,
    base: Entity,
    frost: Option<Entity>,
    active: Option<ScenePair>,
    pending: Option<ScenePair>,
    road: Option<Entity>,
    doors: Vec<DoorOpening>,
    requested: DecorResident,
}
#[derive(Resource, Default)]
pub struct GlobalDecorRender {
    records: BTreeMap<DecorId, Record>,
    // Only hidden replacements require readiness polling. Preserve DecorId
    // ordering and keep active render visibility entirely Bevy-owned.
    pending_ids: BTreeSet<DecorId>,
    visible_roots: usize,
    frame: Option<LocalFrame>,
}
struct Plan {
    resident: DecorResident,
    pose: DecorBodyPose,
    doors: Vec<DoorOpening>,
    steps: Vec<(DecorStepGeometry, DecorStepVisual)>,
    road: Option<RoadVisual>,
    paths: Option<(String, Option<String>)>,
}
impl Plan {
    fn new(
        world: &mut World,
        r: &DecorResident,
        support: &WorldSupport,
        terrain: &ForestTerrain,
        step: &mut impl FnMut(&mut World, DecorStepGeometry) -> Result<DecorStepVisual, String>,
        road: &mut impl FnMut(&mut World, &RoadSegment, DecorLod) -> Result<RoadVisual, String>,
        build_steps: bool,
    ) -> Result<Self, String> {
        let mut p = Self {
            resident: r.clone(),
            pose: DecorBodyPose {
                origin: DVec3::ZERO,
                x: DVec3::X,
                y: DVec3::Y,
                z: DVec3::Z,
                scale: Vec3::ONE,
            },
            doors: Vec::new(),
            steps: Vec::new(),
            road: None,
            paths: None,
        };
        match &r.anchor {
            DecorAnchor::Vegetation(v) => {
                p.pose = DecorBodyPose::plant(v, terrain)?;
                p.paths = Some((nature_path(v, r.lod), None));
            }
            DecorAnchor::Building(b) => {
                let b = support
                    .buildings()
                    .find(|c| c.id == b.id && c.model == b.model)
                    .ok_or("missing exact building support")?;
                p.pose = DecorBodyPose {
                    origin: b.frame.origin,
                    x: b.frame.right,
                    y: b.frame.up,
                    z: b.frame.back,
                    scale: Vec3::ONE,
                };
                p.doors = b.door_openings().collect();
                for a in b.approach.iter().map(|s| s.bounds) {
                    let g = DecorStepGeometry::new(a)?;
                    // Steps belong to the immutable root, not to an LOD.
                    // Recreating their meshes during a LOD switch did not
                    // publish those meshes at all, but still allocated them.
                    if build_steps {
                        let visual = step(world, g)?;
                        p.steps.push((g, visual));
                    }
                }
                let (a, f) = building_paths(b.model, r.lod);
                p.paths = Some((a, Some(f)));
            }
            DecorAnchor::Road(r) => {
                let visual = road(world, r, p.resident.lod)?;
                p.pose = DecorBodyPose::from_frame(visual.frame);
                p.road = Some(visual);
            }
        }
        Ok(p)
    }
}
fn despawn(world: &mut World, entity: Entity) {
    let _ = world.despawn(entity);
}
fn drop_pair(world: &mut World, p: ScenePair) {
    despawn(world, p.main);
    if let Some(f) = p.frost {
        despawn(world, f);
    }
}
fn slot(world: &mut World, parent: Entity, name: &str, id: DecorId, frost: bool) -> Entity {
    let mut e = world.spawn((
        Name::new(name.to_owned()),
        Transform::IDENTITY,
        Visibility::Inherited,
        ChildOf(parent),
    ));
    if frost {
        e.insert(DecorFrostSlot(id));
    } else {
        e.insert(DecorBaseSlot(id));
    }
    e.id()
}
fn spawn_scene(
    world: &mut World,
    parent: Entity,
    path: &str,
    id: DecorId,
    lod: DecorLod,
    frost: bool,
    load: &mut impl FnMut(&str) -> WorldAssetRoot,
) -> Entity {
    world
        .spawn((
            Name::new(path.to_owned()),
            load(path),
            DecorScene { id, lod, frost },
            Transform::IDENTITY,
            Visibility::Hidden,
            ChildOf(parent),
        ))
        .id()
}
fn stage_pair(
    world: &mut World,
    r: &Record,
    paths: (String, Option<String>),
    lod: DecorLod,
    load: &mut impl FnMut(&str) -> WorldAssetRoot,
) -> ScenePair {
    let id = r.requested.id();
    let main = spawn_scene(world, r.base, &paths.0, id, lod, false, load);
    let frost = paths.1.as_ref().map(|p| {
        spawn_scene(
            world,
            r.frost.expect("building frost slot"),
            p,
            id,
            lod,
            true,
            load,
        )
    });
    ScenePair { main, frost, lod }
}
fn spawn_road(world: &mut World, parent: Entity, road: RoadVisual) -> Entity {
    world
        .spawn((
            Name::new("Actual spherical fieldway"),
            DecorRoadMesh,
            Mesh3d(road.mesh),
            MeshMaterial3d(road.material),
            Transform::IDENTITY,
            Visibility::Inherited,
            ChildOf(parent),
        ))
        .id()
}
fn descendants(world: &World, root: Entity) -> Vec<Entity> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(e) = stack.pop() {
        if let Some(children) = world.get::<Children>(e) {
            for child in children.iter() {
                out.push(child);
                stack.push(child);
            }
        }
    }
    out
}
fn open_doors(world: &mut World, root: Entity, doors: &[DoorOpening]) {
    // Every vegetation scene has no doors; avoid its full scene-tree walk.
    if doors.is_empty() {
        return;
    }
    for e in descendants(world, root) {
        let angle = world.get::<Name>(e).and_then(|n| {
            doors
                .iter()
                .find(|d| d.name == n.as_str())
                .map(|d| d.degrees)
        });
        if let Some(angle) = angle {
            if let Some(mut tr) = world.get_mut::<Transform>(e) {
                tr.rotation = Quat::from_rotation_y(angle.to_radians());
            }
        }
    }
}
/// Keep road residency/merged geometry entirely caller-owned. Use this adapter
/// when the road renderer builds joined meshes across multiple road IDs.
pub fn nonroad_delta(delta: &DecorDelta) -> DecorDelta {
    DecorDelta {
        added: delta
            .added
            .iter()
            .filter(|r| !matches!(r.id(), DecorId::Road(_)))
            .cloned()
            .collect(),
        removed: delta
            .removed
            .iter()
            .filter(|id| !matches!(id, DecorId::Road(_)))
            .copied()
            .collect(),
        lod_changed: delta
            .lod_changed
            .iter()
            .filter(|r| !matches!(r.id(), DecorId::Road(_)))
            .cloned()
            .collect(),
        loaded_villages: delta.loaded_villages.clone(),
        unloaded_villages: delta.unloaded_villages.clone(),
    }
}
impl GlobalDecorRender {
    pub fn root(&self, id: DecorId) -> Option<Entity> {
        self.records.get(&id).map(|r| r.root)
    }
    pub fn frost_slot(&self, id: DecorId) -> Option<Entity> {
        self.records.get(&id).and_then(|r| r.frost)
    }
    pub fn presence(&self, id: DecorId) -> Option<DecorPresence> {
        let r = self.records.get(&id)?;
        Some(DecorPresence {
            root: r.root,
            requested: r.requested.lod,
            visible: r
                .active
                .map(|p| p.lod)
                .or_else(|| r.road.map(|_| r.requested.lod)),
            active_main: r.active.map(|p| p.main),
            active_frost: r.active.and_then(|p| p.frost),
            pending_main: r.pending.map(|p| p.main),
            pending_frost: r.pending.and_then(|p| p.frost),
        })
    }
    // Scene readiness, not camera visibility: collision/Koop callers use this
    // counter even while the owning object is behind the view frustum.
    pub fn visible_count(&self) -> usize {
        self.visible_roots
    }
    pub fn active_count(&self) -> usize {
        self.records.len()
    }
    pub fn pending_count(&self) -> usize {
        self.pending_ids.len()
    }
    pub fn clear(&mut self, world: &mut World) {
        for (_, r) in std::mem::take(&mut self.records) {
            despawn(world, r.root);
        }
        self.pending_ids.clear();
        self.visible_roots = 0;
        self.frame = None;
    }
    /// Call from main-thread/exclusive system after loading/unloading exact
    /// WorldSupport groups from DecorDelta. Road factory is called only for
    /// changed road IDs. The existing roots and visual slots survive LOD swaps.
    pub fn apply(
        &mut self,
        world: &mut World,
        delta: &DecorDelta,
        support: &WorldSupport,
        terrain: &ForestTerrain,
        frame: LocalFrame,
        materials: &DecorMaterials,
        road: impl FnMut(&mut World, &RoadSegment, DecorLod) -> Result<RoadVisual, String>,
    ) -> Result<(), String> {
        self.apply_with_step(
            world,
            delta,
            support,
            terrain,
            frame,
            materials,
            |_, g| Ok(DecorStepVisual::unit_cube(materials.cube.clone(), g)),
            road,
        )
    }
    pub fn apply_with_step(
        &mut self,
        world: &mut World,
        delta: &DecorDelta,
        support: &WorldSupport,
        terrain: &ForestTerrain,
        frame: LocalFrame,
        materials: &DecorMaterials,
        mut step: impl FnMut(&mut World, DecorStepGeometry) -> Result<DecorStepVisual, String>,
        mut road: impl FnMut(&mut World, &RoadSegment, DecorLod) -> Result<RoadVisual, String>,
    ) -> Result<(), String> {
        let assets = world
            .get_resource::<AssetServer>()
            .ok_or("missing AssetServer")?
            .clone();
        self.apply_with_loader(
            world,
            delta,
            support,
            terrain,
            frame,
            materials,
            &mut step,
            &mut road,
            &mut |path| {
                WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path.to_owned())))
            },
        )
    }
    fn apply_with_loader(
        &mut self,
        world: &mut World,
        delta: &DecorDelta,
        support: &WorldSupport,
        terrain: &ForestTerrain,
        frame: LocalFrame,
        materials: &DecorMaterials,
        step: &mut impl FnMut(&mut World, DecorStepGeometry) -> Result<DecorStepVisual, String>,
        road: &mut impl FnMut(&mut World, &RoadSegment, DecorLod) -> Result<RoadVisual, String>,
        load: &mut impl FnMut(&str) -> WorldAssetRoot,
    ) -> Result<(), String> {
        // Preflight delta and all immutable poses before touching resident roots.
        let mut seen = BTreeSet::new();
        for id in &delta.removed {
            if !seen.insert(*id) || !self.records.contains_key(id) {
                return Err("invalid decor removal".into());
            }
        }
        for p in &delta.added {
            if !seen.insert(p.id()) || self.records.contains_key(&p.id()) {
                return Err("duplicate decor addition".into());
            }
        }
        for p in &delta.lod_changed {
            if !seen.insert(p.id())
                || self
                    .records
                    .get(&p.id())
                    .is_none_or(|r| r.requested.anchor != p.anchor || r.requested.lod == p.lod)
            {
                return Err("invalid decor LOD change".into());
            }
        }
        let additions = delta
            .added
            .iter()
            .map(|p| Plan::new(world, p, support, terrain, step, road, true))
            .collect::<Result<Vec<_>, _>>()?;
        let changes = delta
            .lod_changed
            .iter()
            .map(|p| Plan::new(world, p, support, terrain, step, road, false))
            .collect::<Result<Vec<_>, _>>()?;
        for id in &delta.removed {
            let removed = self.records.remove(id).unwrap();
            self.pending_ids.remove(id);
            self.visible_roots -= usize::from(removed.active.is_some() || removed.road.is_some());
            despawn(world, removed.root);
        }
        for p in additions {
            let id = p.resident.id();
            let name = match &p.resident.anchor {
                DecorAnchor::Vegetation(v) => format!(
                    "{} {} {:?}",
                    if matches!(
                        v.kind,
                        VegetationKind::Conifer | VegetationKind::Broadleaf | VegetationKind::Birch
                    ) {
                        "Woodland"
                    } else {
                        "Understory"
                    },
                    nature_species(v).stem,
                    v.id
                ),
                DecorAnchor::Building(b) => format!("Village {} {:?}", b.model, b.id),
                DecorAnchor::Road(r) => format!("Road {:?}", r.id),
            };
            let root = world
                .spawn((
                    Name::new(name),
                    DecorIdentity(id),
                    p.pose,
                    p.pose.transform(frame),
                    Visibility::Inherited,
                    DecorRequestedLod(p.resident.lod),
                ))
                .id();
            let base = slot(world, root, "Stable base visual", id, false);
            let frost = matches!(&p.resident.anchor, DecorAnchor::Building(_))
                .then(|| slot(world, root, "Stable authored frost shell", id, true));
            let mut r = Record {
                root,
                base,
                frost,
                active: None,
                pending: None,
                road: None,
                doors: p.doors,
                requested: p.resident,
            };
            for (g, visual) in p.steps {
                world.spawn((
                    Name::new("Exact foundation approach step"),
                    DecorApproachStep,
                    Mesh3d(visual.mesh),
                    MeshMaterial3d(materials.step.clone()),
                    Transform::from_translation(g.center).with_scale(visual.scale),
                    Visibility::Inherited,
                    ChildOf(root),
                ));
            }
            if let Some(paths) = p.paths {
                r.pending = Some(stage_pair(world, &r, paths, r.requested.lod, load));
                self.pending_ids.insert(id);
            }
            if let Some(v) = p.road {
                r.road = Some(spawn_road(world, base, v));
                self.visible_roots += 1;
                world
                    .entity_mut(root)
                    .insert(DecorCurrentLod(r.requested.lod));
            }
            self.records.insert(id, r);
        }
        for p in changes {
            let id = p.resident.id();
            let r = self.records.get_mut(&id).unwrap();
            let lod = p.resident.lod;
            r.requested = p.resident;
            world.entity_mut(r.root).insert(DecorRequestedLod(lod));
            if let Some(paths) = p.paths {
                if let Some(old) = r.pending.take() {
                    drop_pair(world, old);
                    self.pending_ids.remove(&id);
                }
                if r.active.is_none_or(|a| a.lod != lod) {
                    r.pending = Some(stage_pair(world, r, paths, lod, load));
                    self.pending_ids.insert(id);
                }
            }
            if let Some(v) = p.road {
                let child = spawn_road(world, r.base, v);
                if let Some(old) = r.road.replace(child) {
                    despawn(world, old);
                }
                world.entity_mut(r.root).insert((
                    p.pose,
                    p.pose.transform(frame),
                    DecorCurrentLod(lod),
                ));
            }
        }
        self.rebase(world, frame);
        Ok(())
    }
    /// Reprojection in f64 body space; no model/road rebuild during origin shift.
    pub fn rebase(&mut self, world: &mut World, frame: LocalFrame) {
        if self.frame == Some(frame) {
            return;
        }
        for r in self.records.values() {
            if let Some(p) = world.get::<DecorBodyPose>(r.root).copied() {
                world.entity_mut(r.root).insert(p.transform(frame));
            }
        }
        self.frame = Some(frame);
    }
    /// Commit only when both real world instances are ready. Keep old LOD
    /// visible throughout loading and preserve slot-level frost attachments.
    pub fn activate_ready(&mut self, world: &mut World) -> usize {
        self.activate_ready_with(world, |_, _, _| true)
    }
    /// Native loaded WorldInstance plus caller gate. Caller prepares hidden
    /// descendants (frost material, cap meshes, contact tags) first and may
    /// reject either scene of a pair until both are safe to reveal.
    pub fn activate_ready_with(
        &mut self,
        world: &mut World,
        gate: impl Fn(&World, Entity, &DecorScene) -> bool,
    ) -> usize {
        self.activate_with(world, |w, e| {
            let loaded = w.get::<WorldAssetRoot>(e).is_some_and(|h| {
                w.get_resource::<AssetServer>()
                    .is_some_and(|s| s.is_loaded_with_dependencies(h.0.id()))
            });
            if !loaded {
                return false;
            }
            w.get::<WorldInstance>(e).is_some_and(|i| {
                w.get_resource::<WorldInstanceSpawner>()
                    .is_some_and(|s| s.instance_is_ready(**i))
            }) && w
                .get::<DecorScene>(e)
                .is_some_and(|scene| gate(w, e, scene))
        })
    }
    fn activate_with(
        &mut self,
        world: &mut World,
        ready: impl Fn(&World, Entity) -> bool,
    ) -> usize {
        // Only a separately installed native presenter can admit an outgoing
        // visual. Any hand-off it failed to consume is destroyed still hidden
        // before this tick can create another. Old standalone worlds have no
        // queue and keep the original immediate atomic replacement.
        lod_fade::discard_unclaimed(world);
        let mut count = 0;
        let records = &mut self.records;
        let visible_roots = &mut self.visible_roots;
        // O(pending) only, including the steady state of zero pending roots.
        // retain keeps iteration in DecorId order exactly as before.
        self.pending_ids.retain(|id| {
            let r = records.get_mut(id).expect("pending decor root index");
            let p = r.pending.expect("pending decor pair index");
            if !ready(world, p.main) || p.frost.is_some_and(|f| !ready(world, f)) {
                return true;
            }
            if r.active.is_none() && r.road.is_none() {
                *visible_roots += 1;
            }
            open_doors(world, p.main, &r.doors);
            if let Some(f) = p.frost {
                open_doors(world, f, &r.doors);
            }
            if let Some(old) = r.active.take() {
                // The old instance can ONLY be handed off hidden, never as
                // another active DecorPresence/contact scene. Native current
                // marks/material/clearance are required again before the late
                // presenter may expose a purely visual outgoing instance.
                let retirement = lod_fade::RetiredDecorPair {
                    id:r.requested.id(),root:r.root,slot:r.base,old_scene:old.main,new_scene:p.main,
                    old_lod:old.lod,new_lod:p.lod,
                };
                let retired = old.frost.is_none() && p.frost.is_none()
                    && world.contains_resource::<lod_fade::DecorFadeQueue>()
                    && ready(world,old.main) && lod_fade::retire_hidden(world,retirement);
                if !retired {drop_pair(world, old);}
            }
            world.entity_mut(p.main).insert(Visibility::Inherited);
            if let Some(f) = p.frost {
                world.entity_mut(f).insert(Visibility::Inherited);
            }
            world.entity_mut(r.root).insert(DecorCurrentLod(p.lod));
            r.active = Some(p);
            r.pending = None;
            count += 1;
            false
        });
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        layout::{ForestLayout, ForestLayoutSettings},
        preview_world_placements::place_village,
        terrain::ForestTerrain,
    };
    #[test]
    fn approved_paths_cover_exact_44_original_families() {
        let stems = approved_species().map(|s| s.stem).collect::<BTreeSet<_>>();
        assert_eq!(stems.len(), 44);
        assert_eq!(approved_species().count(), 44);
        assert_eq!(SHORE.len(), 2);
        assert!(
            SHORE
                .iter()
                .all(|s| s.stem.contains("reed") || s.stem.contains("marsh"))
        );
        assert!(
            [CONIFER, BROADLEAF, BIRCH, DEADWOOD, UNDERSTORY, MEADOW]
                .into_iter()
                .flatten()
                .all(|s| !s.stem.contains("reed") && !s.stem.contains("marsh"))
        );
    }
    #[test]
    fn selected_habitats_only_use_original_lod_families_and_original_caps() {
        let originals=approved_species().map(|s|(s.stem,s.scale_cap.to_bits())).collect::<BTreeMap<_,_>>();
        for group in [FLOWER_MEADOW,ALPINE,TUNDRA] {
            assert!(group.iter().all(|s| originals.get(s.stem)==Some(&s.scale_cap.to_bits())));
            assert!(group.iter().all(|s| !s.stem.starts_with("trees/")&&!s.stem.starts_with("conifers/")));
        }
        assert_eq!(ARID.iter().map(|s|s.stem).collect::<Vec<_>>(),vec![
            "groundcover/models/dry_tuft","groundcover/models/succulent_rosette_a","desert/saguaro"]);
        assert!(ARID[..2].iter().all(|s| originals.get(s.stem)==Some(&s.scale_cap.to_bits())));
        let desert=selected_biome_species().map(|s|s.stem).collect::<BTreeSet<_>>();
        assert_eq!(desert,BTreeSet::from(["desert/saguaro","desert/sandstone_arch"]));
        assert!(desert.iter().all(|s|!originals.contains_key(s)));
        assert_eq!(approved_species().count(),44);
        let anchor=(0..128).map(|id|VegetationAnchor{id:crate::layout::VegetationId(id),
            direction:DVec3::X,ground_position:DVec3::X*2000.,kind:VegetationKind::Arid,
            yaw_radians:0.,scale_hint:1.0}).find(|a|nature_species(a).stem==SAGUARO.stem).unwrap();
        assert_eq!(nature_path(&anchor,DecorLod::Lod0),"forest/desert/saguaro_lod0.glb");
        assert_eq!(nature_path(&anchor,DecorLod::Lod1),"forest/desert/saguaro_lod1.glb");
        assert_eq!(nature_path(&anchor,DecorLod::Lod2),"forest/desert/saguaro_lod2.glb");
        let arch=VegetationAnchor{kind:VegetationKind::AridRock,..anchor};
        assert_eq!(nature_path(&arch,DecorLod::Lod0),"forest/desert/sandstone_arch_lod0.glb");
        assert_eq!(nature_path(&arch,DecorLod::Lod1),"forest/desert/sandstone_arch_lod1.glb");
        assert_eq!(nature_path(&arch,DecorLod::Lod2),"forest/desert/sandstone_arch_lod2.glb");
    }
    #[test]
    fn ecs_actual_world_building_and_vegetation_root_lifecycle() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let home = layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let village = place_village(&layout, &terrain, home.id).unwrap();
        let mut support = WorldSupport::default();
        support
            .load_for_layout(&terrain, &layout, &village)
            .unwrap();
        let b = village.buildings[0].clone();
        let a = layout
            .vegetation_for_cell(&terrain, layout.cell_for(home.direction).unwrap())
            .into_iter()
            .next()
            .unwrap_or_else(|| {
                let q = (home.direction + home.access_heading * 0.06).normalize();
                layout
                    .vegetation_for_cell(&terrain, layout.cell_for(q).unwrap())
                    .into_iter()
                    .next()
                    .expect("actual nearby vegetation")
            });
        let road = layout.roads()[0];
        let frame = LocalFrame::from_radial(home.ground_position, home.direction).unwrap();
        let mut world = World::new();
        let baseline = world.query::<Entity>().iter(&world).count();
        let mut state = GlobalDecorRender::default();
        let mats = DecorMaterials {
            cube: Handle::default(),
            step: Handle::default(),
        };
        let mut paths = Vec::new();
        let mut load = |p: &str| {
            paths.push(p.to_owned());
            WorldAssetRoot(Handle::default())
        };
        let mut road_calls = 0;
        let mut road_factory = |_: &mut World, _: &RoadSegment, _: DecorLod| {
            road_calls += 1;
            Ok(RoadVisual {
                frame,
                mesh: Handle::default(),
                material: Handle::default(),
            })
        };
        let descriptors = vec![
            DecorAnchor::Building(b),
            DecorAnchor::Vegetation(a),
            DecorAnchor::Road(road),
        ]
        .into_iter()
        .map(|anchor| DecorResident {
            anchor,
            lod: DecorLod::Lod0,
        })
        .collect::<Vec<_>>();
        state
            .apply_with_loader(
                &mut world,
                &DecorDelta {
                    added: descriptors.clone(),
                    ..default()
                },
                &support,
                &terrain,
                frame,
                &mats,
                &mut |_, g| Ok(DecorStepVisual::unit_cube(mats.cube.clone(), g)),
                &mut road_factory,
                &mut load,
            )
            .unwrap();
        let ids = descriptors
            .iter()
            .map(DecorResident::id)
            .collect::<Vec<_>>();
        let roots = ids
            .iter()
            .map(|id| state.root(*id).unwrap())
            .collect::<Vec<_>>();
        let frost = state.frost_slot(ids[0]).unwrap();
        let pending = state.records[&ids[0]].pending.unwrap();
        assert_eq!(state.pending_count(), 2);
        assert_eq!(state.visible_count(), 1); // only road until both LOD pairs load
        assert_eq!(
            *world.get::<Visibility>(pending.main).unwrap(),
            Visibility::Hidden
        );
        // Make an actual authored pivot under the GLB world instance; commit
        // only after both model and authored frost child are ready.
        let door = state.records[&ids[0]].doors[0];
        let pivot = world
            .spawn((
                Name::new(door.name),
                Transform::IDENTITY,
                ChildOf(pending.main),
            ))
            .id();
        assert_eq!(
            state.activate_with(&mut world, |_, e| e != pending.frost.unwrap()),
            1
        );
        assert_eq!(state.visible_count(), 2);
        assert_eq!(state.pending_count(), 1);
        assert_eq!(state.activate_with(&mut world, |_, _| true), 1);
        assert_eq!(state.visible_count(), 3);
        assert_eq!(state.pending_count(), 0);
        assert_eq!(state.activate_with(&mut world, |_, _| panic!("steady root polled")), 0);
        assert!(
            world
                .get::<Transform>(pivot)
                .unwrap()
                .rotation
                .dot(Quat::from_rotation_y(door.degrees.to_radians()))
                .abs()
                > 0.99999
        );
        assert_eq!(
            *world.get::<Visibility>(pending.main).unwrap(),
            Visibility::Inherited
        );
        let frame2 = frame
            .with_origin(home.ground_position + home.access_heading * 12.)
            .unwrap();
        let old_pos = world.get::<Transform>(roots[0]).unwrap().translation;
        state.rebase(&mut world, frame2);
        assert!(old_pos.distance(world.get::<Transform>(roots[0]).unwrap().translation) > 11.9);
        let changes = descriptors
            .iter()
            .cloned()
            .map(|mut p| {
                p.lod = DecorLod::Lod1;
                p
            })
            .collect::<Vec<_>>();
        state
            .apply_with_loader(
                &mut world,
                &DecorDelta {
                    lod_changed: changes,
                    ..default()
                },
                &support,
                &terrain,
                frame2,
                &mats,
                &mut |_, _| panic!("LOD switch must not allocate foundation step meshes"),
                &mut road_factory,
                &mut load,
            )
            .unwrap();
        assert_eq!(state.visible_count(), 3);
        assert_eq!(state.pending_count(), 2);
        assert_eq!(state.root(ids[0]), Some(roots[0]));
        assert_eq!(state.frost_slot(ids[0]), Some(frost));
        assert!(world.get_entity(pending.main).is_ok());
        let staged = state.presence(ids[0]).unwrap();
        assert_eq!(staged.visible, Some(DecorLod::Lod0));
        assert_eq!(staged.requested, DecorLod::Lod1);
        assert_eq!(
            *world
                .get::<Visibility>(staged.pending_main.unwrap())
                .unwrap(),
            Visibility::Hidden
        );
        // A caller material/snow/contact gate rejecting just the frost half
        // must never expose the new unfrosted base or remove the old pair.
        assert_eq!(
            state.activate_with(&mut world, |_, e| e != staged.pending_frost.unwrap()),
            1
        );
        assert_eq!(
            state.presence(ids[0]).unwrap().active_main,
            Some(pending.main)
        );
        assert_eq!(
            *world
                .get::<Visibility>(staged.pending_main.unwrap())
                .unwrap(),
            Visibility::Hidden
        );
        assert_eq!(state.activate_with(&mut world, |_, _| true), 1);
        assert!(world.get_entity(pending.main).is_err());
        assert!(world.get_entity(pivot).is_err());
        assert_eq!(
            world.get::<DecorCurrentLod>(roots[0]).unwrap().0,
            DecorLod::Lod1
        );
        // Camera moves out then back before LOD2 loads. The pending pair is
        // destroyed, not activated or restaged; original visible root and
        // both stable scene slots survive the reversal.
        let visible = state.presence(ids[0]).unwrap();
        let mut switch = descriptors[0].clone();
        switch.lod = DecorLod::Lod2;
        state
            .apply_with_loader(
                &mut world,
                &DecorDelta {
                    lod_changed: vec![switch.clone()],
                    ..default()
                },
                &support,
                &terrain,
                frame2,
                &mats,
                &mut |_, g| Ok(DecorStepVisual::unit_cube(mats.cube.clone(), g)),
                &mut road_factory,
                &mut load,
            )
            .unwrap();
        let cancel = state.presence(ids[0]).unwrap();
        assert_eq!(cancel.active_main, visible.active_main);
        assert_eq!(cancel.visible, Some(DecorLod::Lod1));
        switch.lod = DecorLod::Lod1;
        state
            .apply_with_loader(
                &mut world,
                &DecorDelta {
                    lod_changed: vec![switch],
                    ..default()
                },
                &support,
                &terrain,
                frame2,
                &mats,
                &mut |_, g| Ok(DecorStepVisual::unit_cube(mats.cube.clone(), g)),
                &mut road_factory,
                &mut load,
            )
            .unwrap();
        assert_eq!(state.presence(ids[0]).unwrap(), visible);
        assert!(world.get_entity(cancel.pending_main.unwrap()).is_err());
        assert!(world.get_entity(cancel.pending_frost.unwrap()).is_err());
        assert_eq!(state.pending_count(), 0);
        state
            .apply_with_loader(
                &mut world,
                &DecorDelta {
                    removed: ids.clone(),
                    ..default()
                },
                &support,
                &terrain,
                frame2,
                &mats,
                &mut |_, g| Ok(DecorStepVisual::unit_cube(mats.cube.clone(), g)),
                &mut road_factory,
                &mut load,
            )
            .unwrap();
        assert_eq!(state.active_count(), 0);
        assert_eq!(state.visible_count(), 0);
        assert_eq!(state.pending_count(), 0);
        state.clear(&mut world);
        assert_eq!(state.visible_count(), 0);
        assert_eq!(state.pending_count(), 0);
        let live = world
            .query::<(Entity, Option<&Name>)>()
            .iter(&world)
            .map(|(e, n)| (e, n.map(|n| n.as_str().to_owned())))
            .collect::<Vec<_>>();
        assert_eq!(live.len(), baseline, "remaining entities {live:?}");
        assert!(roots.iter().all(|e| world.get_entity(*e).is_err()));
        assert!(world.get_entity(frost).is_err());
        assert_eq!(road_calls, 2);
        assert_eq!(paths.len(), 8);
        assert!(
            paths
                .iter()
                .filter(|p| p.starts_with("forest/nature/"))
                .count()
                == 2
        );
        assert!(
            paths.iter().all(
                |p| p.starts_with("forest/nature/") || p.starts_with("forest/claude/villages/")
            )
        );
        println!(
            "DECOR_ECS_OK stable_roots=3 asset_children=8 road_builds=2 atomic_gate=true canceled_reverse=true cleanup=0"
        );
    }
}
