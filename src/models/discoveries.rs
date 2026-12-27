//! E200: original, anchored discovery presentation. Geometry/rewards/interaction
//! authority remains E199/E97 and the game recovery transaction. This layer never
//! modifies depth, journal, ledger, RNG, save or progression.
use crate::{
    models::registry::ModelSlot,
    planet::{
        discoveries::{
            DiscoveryArt, DiscoveryFamily, DiscoveryId, DiscoveryJournal, DiscoverySite,
            FamilySpec, ReservedDisk, RevealStage,
        },
        grid::PlanetGrid,
        volume_round::VolumeRound,
    },
    world_origin::{AbsolutePosition, WorldOrigin, render_translation},
};
use bevy::{math::DVec3, prelude::*};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryMotion {
    BrushSpiral,
    ArchaeologySweep,
    QuietObservation,
    ChestHoist,
    WreckSalvage,
    DataDownload,
    AlienResonance,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RewardCategory {
    LiveryCosmetic,
    ResearchFind,
    Treasure,
}
/// Category metadata only. Values, eligibility, actual completion and grants
/// are owned by the authoritative game transaction; no mandatory tech unlock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiscoveryAssetSpec {
    pub family: DiscoveryFamily,
    pub model: &'static str,
    pub mask: &'static str,
    pub footprint_radius_m: f64,
    pub model_height_m: f64,
    pub recovery: RecoveryMotion,
    pub reward: RewardCategory,
    pub motion_duration_s: f32,
}
macro_rules! asset {
    ($family:ident,$file:literal,$radius:expr,$height:expr,$motion:ident,$reward:ident,$duration:expr) => {
        DiscoveryAssetSpec {
            family: DiscoveryFamily::$family,
            model: concat!("models/discoveries/", $file, ".glb"),
            mask: concat!("models/discoveries/", $file, "_silhouette.png"),
            footprint_radius_m: $radius,
            model_height_m: $height,
            recovery: RecoveryMotion::$motion,
            reward: RewardCategory::$reward,
            motion_duration_s: $duration,
        }
    };
}
/// Measured padded upper bounds from the canonical authored GLBs, not gameplay
/// rarity/burial values. Keep these frozen for a newly generated E199 world.
pub const DISCOVERY_ASSETS: [DiscoveryAssetSpec; 7] = [
    asset!(Fossil, "fossil", 0.90, 0.35, BrushSpiral, ResearchFind, 2.4),
    asset!(
        Dinosaur,
        "dinosaur",
        1.85,
        0.95,
        ArchaeologySweep,
        ResearchFind,
        3.8
    ),
    asset!(
        GiantCreature,
        "giant_creature",
        2.15,
        1.35,
        QuietObservation,
        LiveryCosmetic,
        4.0
    ),
    asset!(Treasure, "treasure", 0.70, 0.70, ChestHoist, Treasure, 2.6),
    asset!(Wreck, "wreck", 1.80, 1.30, WreckSalvage, Treasure, 3.2),
    asset!(
        ResearchStation,
        "research_station",
        1.60,
        1.55,
        DataDownload,
        ResearchFind,
        3.2
    ),
    asset!(
        AlienTechnology,
        "alien_technology",
        0.90,
        1.30,
        AlienResonance,
        LiveryCosmetic,
        3.6
    ),
];
pub fn asset_spec(family: DiscoveryFamily) -> &'static DiscoveryAssetSpec {
    &DISCOVERY_ASSETS[family as usize]
}
impl DiscoveryAssetSpec {
    pub fn model_slot(self) -> ModelSlot {
        ModelSlot::new(self.family.key(), self.model)
    }
    /// Call BEFORE the E199 layout is frozen. Existing saved specs must not be
    /// resized and re-signed behind the host's back.
    pub fn set_new_world_geometry(self, spec: &mut FamilySpec) -> Result<(), String> {
        if spec.family != self.family {
            return Err("E200 wrong discovery family".into());
        }
        spec.footprint_radius_m = self.footprint_radius_m;
        spec.model_height_m = self.model_height_m;
        Ok(())
    }
}
/// `verified` is supplied by caller after actual drawable registry import and
/// Ground-anchor validation. The manifest alone is not native approval.
pub fn install_verified(
    art: &mut DiscoveryArt,
    verified: &BTreeSet<DiscoveryFamily>,
) -> Result<(), String> {
    for &family in verified {
        art.install_approved(family, asset_spec(family).model_slot())?;
    }
    Ok(())
}

/// The exact same ground, normal, yaw and bounds drive both actual GLB and
/// E227 sub-ice proxy. Never independently offset a silhouette or rescale an
/// old-layout model until it appears to fit; that would falsify clearance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiscoveryPlacement {
    pub id: DiscoveryId,
    pub ground: DVec3,
    pub normal: DVec3,
    pub rotation: Quat,
    pub radius_m: f64,
    pub height_m: f64,
}
impl DiscoveryPlacement {
    pub fn at(site: &DiscoverySite) -> Result<Self, String> {
        let spec = asset_spec(site.id.family);
        if !site.ground_pos.is_finite()
            || !site.direction.is_finite()
            || !site.normal.is_finite()
            || (site.direction.length_squared() - 1.).abs() > 1e-8
            || (site.normal.length_squared() - 1.).abs() > 1e-8
            || !site.yaw_rad.is_finite()
            || !site.footprint_radius_m.is_finite()
            || !site.height_m.is_finite()
            || site.footprint_radius_m + 1e-9 < spec.footprint_radius_m
            || site.height_m + 1e-9 < spec.model_height_m
        {
            return Err(format!(
                "E200 invalid or too small frozen {} model envelope",
                site.id.family.key()
            ));
        }
        let rotation = Quat::from_rotation_arc(Vec3::Y, site.normal.as_vec3())
            * Quat::from_rotation_y(site.yaw_rad as f32);
        if !rotation.is_finite() {
            return Err("E200 invalid rotation".into());
        }
        Ok(Self {
            id: site.id,
            ground: site.ground_pos,
            normal: site.normal,
            rotation,
            radius_m: spec.footprint_radius_m,
            height_m: spec.model_height_m,
        })
    }
    pub fn transform(
        self,
        origin: WorldOrigin,
        offset_m: f32,
    ) -> Result<(AbsolutePosition, Transform), String> {
        if !origin.0.is_finite() || !offset_m.is_finite() || !(0. ..=0.25).contains(&offset_m) {
            return Err("E200 invalid presentation offset".into());
        }
        let absolute = self.ground + self.normal * f64::from(offset_m);
        Ok((
            AbsolutePosition(absolute),
            Transform::from_translation(render_translation(absolute, origin.0))
                .with_rotation(self.rotation),
        ))
    }
}

/// External host/confirmed recovery snapshot; no local clock starts or commits
/// recovery. A cancellation removes only cosmetic animation, never the find.
/// `discovery_seq` must identify the actual E199 journal entry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RecoveryState {
    Idle,
    Active {
        discovery_seq: u64,
        attempt: u64,
        elapsed_s: f32,
    },
    Aborted {
        discovery_seq: u64,
        attempt: u64,
    },
    Recovered {
        discovery_seq: u64,
        receipt: u64,
    },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecoveryFrame {
    pub style: RecoveryMotion,
    /// 0..1, normalized to the actual visual cue duration; repeated sampling is
    /// pure, including playback/rejoin. Reaching 1 does NOT complete recovery.
    pub progress: f32,
    pub sweep: f32,
    pub pulse: f32,
    pub offset_m: f32,
    pub recovered: bool,
    pub model_present: bool,
}
impl RecoveryFrame {
    fn grounded(s: &DiscoveryAssetSpec) -> Self {
        Self {
            style: s.recovery,
            progress: 0.,
            sweep: 0.,
            pulse: 0.,
            offset_m: 0.,
            recovered: false,
            model_present: true,
        }
    }
    pub fn sample(
        spec: &DiscoveryAssetSpec,
        seq: u64,
        state: RecoveryState,
    ) -> Result<Self, String> {
        let mut frame = Self::grounded(spec);
        match state {
            RecoveryState::Idle => {}
            RecoveryState::Aborted {
                discovery_seq,
                attempt,
            } if discovery_seq == seq && attempt > 0 => {}
            RecoveryState::Active {
                discovery_seq,
                attempt,
                elapsed_s,
            } if discovery_seq == seq
                && attempt > 0
                && elapsed_s.is_finite()
                && elapsed_s >= 0. =>
            {
                let p = (elapsed_s / spec.motion_duration_s).clamp(0., 1.);
                frame.progress = p;
                frame.sweep = p;
                frame.pulse = match spec.recovery {
                    RecoveryMotion::BrushSpiral => {
                        (p * 4. * std::f32::consts::PI).sin().abs() * 0.43
                    }
                    RecoveryMotion::ArchaeologySweep => {
                        (p * 2. * std::f32::consts::PI).sin().abs() * 0.55
                    }
                    RecoveryMotion::QuietObservation => (p * std::f32::consts::PI).sin() * 0.35,
                    RecoveryMotion::ChestHoist => p * (1. - p) * 3.2,
                    RecoveryMotion::WreckSalvage => {
                        (p * 3. * std::f32::consts::PI).sin().abs() * 0.62
                    }
                    RecoveryMotion::DataDownload => {
                        (p * 5. * std::f32::consts::PI).sin().abs() * 0.7
                    }
                    RecoveryMotion::AlienResonance => {
                        (p * 2. * std::f32::consts::PI).sin().powi(2) * 0.9
                    }
                };
                // No positional animation for grounded archaeological assets,
                // survey station, or the sleeping animal. Transportable small
                // articles can rise vertically within the fully thawed disk.
                frame.offset_m = match spec.recovery {
                    RecoveryMotion::ChestHoist => (p * std::f32::consts::PI).sin().max(0.) * 0.18,
                    RecoveryMotion::WreckSalvage => (p * std::f32::consts::PI).sin().max(0.) * 0.12,
                    RecoveryMotion::AlienResonance => {
                        (p * std::f32::consts::PI).sin().max(0.) * 0.10
                    }
                    _ => 0.,
                };
            }
            RecoveryState::Recovered {
                discovery_seq,
                receipt,
            } if discovery_seq == seq && receipt > 0 => {
                frame.progress = 1.;
                frame.sweep = 1.;
                frame.recovered = true;
                // In-situ observation/scan leaves its distinctive archaeological
                // object in the world. Small salvage is absent only when the
                // actual confirmed recovery receipt says complete.
                frame.model_present = !matches!(
                    spec.recovery,
                    RecoveryMotion::ChestHoist
                        | RecoveryMotion::WreckSalvage
                        | RecoveryMotion::AlienResonance
                );
            }
            _ => return Err("E200 stale or invalid recovery presentation state".into()),
        }
        Ok(frame)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiscoveryProxy {
    pub placement: DiscoveryPlacement,
    pub mask: &'static str,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DiscoveryPresentation {
    Hidden,
    /// E227 adapter must interpret this as a bounded under-ice projection,
    /// not a translucent duplicated GLB or surface decal.
    UnderIce(DiscoveryProxy),
    Exposed {
        placement: DiscoveryPlacement,
        model: ModelSlot,
        frame: RecoveryFrame,
    },
    /// Actual confirmed receipt and removal of transportable model.
    Recovered,
}
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiscoveryVisualRoot(pub DiscoveryId);
impl DiscoveryPresentation {
    /// Runtime adapter: create/upsert ONE entity keyed by `DiscoveryVisualRoot`
    /// with the normal shared ModelRegistry. Hidden/proxy/recovered produce no
    /// solid entity; caller despawns previous root atomically, never spawns two.
    pub fn model_bundle(
        self,
        origin: WorldOrigin,
    ) -> Result<Option<(DiscoveryVisualRoot, AbsolutePosition, Transform, ModelSlot)>, String> {
        match self {
            Self::Exposed {
                placement,
                model,
                frame,
            } if frame.model_present => {
                let (absolute, tx) = placement.transform(origin, frame.offset_m)?;
                Ok(Some((
                    DiscoveryVisualRoot(placement.id),
                    absolute,
                    tx,
                    model,
                )))
            }
            _ => Ok(None),
        }
    }
}
/// Single presentation result follows actual E199 depth and confirmed journal,
/// checks all occupancy and actual approved model, and chooses exactly one
/// visual mode. No duplicated discovery, collider, award, or independent thaw.
pub fn presentation(
    site: &DiscoverySite,
    round: &VolumeRound,
    grid: &PlanetGrid,
    journal: &DiscoveryJournal,
    art: &DiscoveryArt,
    occupied: &[ReservedDisk],
    eye: DVec3,
    near_m: f64,
    recovery: RecoveryState,
) -> Result<DiscoveryPresentation, String> {
    let placement = DiscoveryPlacement::at(site)?;
    let spec = asset_spec(site.id.family);
    match site.stage(round, grid)? {
        RevealStage::Buried => Ok(DiscoveryPresentation::Hidden),
        RevealStage::Thin => {
            if site.outline_at(round, grid, eye, near_m)? {
                Ok(DiscoveryPresentation::UnderIce(DiscoveryProxy {
                    placement,
                    mask: spec.mask,
                }))
            } else {
                Ok(DiscoveryPresentation::Hidden)
            }
        }
        RevealStage::Exposed => {
            let Some(entry) = journal.entries().find(|e| e.id == site.id) else {
                return Ok(DiscoveryPresentation::Hidden);
            };
            let frame = RecoveryFrame::sample(spec, entry.confirmed_seq, recovery)?;
            if !frame.model_present {
                return Ok(DiscoveryPresentation::Recovered);
            }
            if !site.display_full(round, grid, occupied)? {
                return Ok(DiscoveryPresentation::Hidden);
            }
            let Some(model) = art.model(site.id.family) else {
                return Ok(DiscoveryPresentation::Hidden);
            };
            if model.path != spec.model || model.key != spec.family.key() {
                return Err("E200 wrong approved asset".into());
            }
            Ok(DiscoveryPresentation::Exposed {
                placement,
                model,
                frame,
            })
        }
    }
}

/// E200 actual native importer and bounded presentation. No proxy mesh is
/// drawn into opaque ice. The E227 material consumes actual authored mask
/// requests from matching live sites; no duplicate model or overlay cards.
#[derive(Clone, Debug)]
struct ImportRecord {
    scene: AssetId<bevy::world_serialization::WorldAsset>,
    meshes: Vec<AssetId<Mesh>>,
    materials: Vec<AssetId<StandardMaterial>>,
}
#[derive(Resource, Default)]
struct DiscoveryImportAudit {
    checked: std::collections::BTreeMap<DiscoveryFamily, ImportRecord>,
}
fn changed_ids<T: Asset>(
    events: Option<Res<bevy::ecs::message::Messages<AssetEvent<T>>>>,
    cursor: &mut bevy::ecs::message::MessageCursor<AssetEvent<T>>,
) -> Vec<AssetId<T>> {
    events.map_or_else(Vec::new, |events| {
        cursor
            .read(&events)
            .filter_map(|e| match *e {
                AssetEvent::Modified { id }
                | AssetEvent::Removed { id }
                | AssetEvent::LoadedWithDependencies { id } => Some(id),
                _ => None,
            })
            .collect()
    })
}
fn imported_dependencies(
    scene: &bevy::world_serialization::WorldAsset,
    handle: AssetId<bevy::world_serialization::WorldAsset>,
) -> ImportRecord {
    let mut record = ImportRecord {
        scene: handle,
        meshes: Vec::new(),
        materials: Vec::new(),
    };
    if let Some(mut q) = scene
        .world
        .try_query::<(&Mesh3d, &MeshMaterial3d<StandardMaterial>)>()
    {
        for (m, mat) in q.iter(&scene.world) {
            record.meshes.push(m.0.id());
            record.materials.push(mat.0.id());
        }
    }
    record
}
#[derive(Resource, Clone, Debug, Default)]
pub struct DiscoveryVisualState {
    pub confirmed_local_roots: usize,
    pub imported_local_roots: usize,
    pub near_mask_requests: Vec<DiscoveryProxy>,
    /// True only when the actual E227 material producer has published a
    /// validated mask slot for this live world. Not a GPU screenshot proof.
    pub mask_rendering_connected: bool,
    pub approved_art_families: usize,
    /// A cue is a presentation of a confirmed E199 exposure, NOT a paid
    /// E200 recovery receipt or an awarded unlock.
    pub visible_reveal_cues: Vec<DiscoveryRevealFrame>,
}
const MAX_LOCAL_DISCOVERY_ROOTS: usize = 32;
const MAX_NEAR_DISCOVERY_MASKS: usize = 32;
fn scene_matrix(world: &World, mut e: Entity, ground: Entity) -> Option<(Mat4, bool)> {
    let mut m = Mat4::IDENTITY;
    let mut has_ground = false;
    let mut seen = BTreeSet::new();
    for _ in 0..64 {
        if !seen.insert(e) {
            return None;
        }
        has_ground |= e == ground;
        // A glTF scene may contain an unnamed identity wrapper, but the
        // actual Ground node and drawable nodes must have transforms.
        if let Some(t) = world.get::<Transform>(e) {
            m = t.to_matrix() * m;
        } else if e == ground || world.get::<Mesh3d>(e).is_some() {
            return None;
        }
        if let Some(parent) = world.get::<ChildOf>(e) {
            e = parent.parent();
        } else {
            return m
                .to_cols_array()
                .iter()
                .all(|v| v.is_finite())
                .then_some((m, has_ground));
        }
    }
    None
}
fn validate_imported_scene(
    scene: &bevy::world_serialization::WorldAsset,
    meshes: &Assets<Mesh>,
    materials: &Assets<StandardMaterial>,
    spec: &DiscoveryAssetSpec,
) -> Result<(), String> {
    let w = &scene.world;
    let mut names = w
        .try_query::<(Entity, &Name)>()
        .ok_or("E200 imported scene has no named Ground")?;
    let mut found = names
        .iter(w)
        .filter(|(_, name)| name.as_str() == crate::models::registry::anchor::GROUND)
        .map(|(e, _)| e);
    let g = found.next().ok_or("E200 imported scene has no Ground")?;
    if found.next().is_some() {
        return Err("E200 imported scene has multiple Ground anchors".into());
    }
    let (ground, _) = scene_matrix(w, g, g).ok_or("E200 invalid imported Ground transform")?;
    if ground
        .to_cols_array()
        .into_iter()
        .zip(Mat4::IDENTITY.to_cols_array())
        .any(|(a, b)| (a - b).abs() > 1e-4)
    {
        return Err("E200 imported Ground is not the measured origin/scale".into());
    }
    let mut draw = w
        .try_query::<(Entity, &Mesh3d, &MeshMaterial3d<StandardMaterial>)>()
        .ok_or("E200 scene has no drawable GLB mesh/material pair")?;
    let mut vertices = 0usize;
    for (entity, mesh, mat) in draw.iter(w) {
        if materials.get(&mat.0).is_none() {
            return Err("E200 imported material not loaded".into());
        }
        let (m, under_ground) =
            scene_matrix(w, entity, g).ok_or("E200 invalid imported drawable transform")?;
        if !under_ground {
            return Err("E200 drawable displaced from unique Ground hierarchy".into());
        }
        let mesh = meshes.get(&mesh.0).ok_or("E200 imported mesh missing")?;
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return Err("E200 actual imported vertex positions unavailable".into());
        };
        for p in positions {
            let v = m.transform_point3(Vec3::from_array(*p));
            if !v.is_finite()
                || f64::from(v.x.hypot(v.z)) > spec.footprint_radius_m + 0.002
                || f64::from(v.y) > spec.model_height_m + 0.002
                || v.y < -0.02
            {
                return Err(format!(
                    "E200 actual imported {} vertex outside authored envelope: {:?}",
                    spec.family.key(),
                    v
                ));
            }
        }
        vertices = vertices.saturating_add(positions.len());
    }
    if vertices == 0 {
        return Err("E200 actual imported scene contains no drawable vertices".into());
    }
    Ok(())
}
fn verify_imports(
    runtime: Option<Res<crate::planet::discovery_runtime::DiscoveryRuntime>>,
    server: Option<Res<AssetServer>>,
    scenes: Option<Res<Assets<bevy::world_serialization::WorldAsset>>>,
    meshes: Option<Res<Assets<Mesh>>>,
    materials: Option<Res<Assets<StandardMaterial>>>,
    registry: Option<ResMut<crate::models::registry::ModelRegistry>>,
    mut cache: ResMut<DiscoveryImportAudit>,
    mut art: ResMut<DiscoveryArt>,
    scene_events: Option<
        Res<bevy::ecs::message::Messages<AssetEvent<bevy::world_serialization::WorldAsset>>>,
    >,
    mesh_events: Option<Res<bevy::ecs::message::Messages<AssetEvent<Mesh>>>>,
    material_events: Option<Res<bevy::ecs::message::Messages<AssetEvent<StandardMaterial>>>>,
    mut scene_cursor: Local<
        bevy::ecs::message::MessageCursor<AssetEvent<bevy::world_serialization::WorldAsset>>,
    >,
    mut mesh_cursor: Local<bevy::ecs::message::MessageCursor<AssetEvent<Mesh>>>,
    mut material_cursor: Local<bevy::ecs::message::MessageCursor<AssetEvent<StandardMaterial>>>,
) {
    // Filter only actual dependencies. Terrain streaming modifies unrelated
    // mesh assets continuously; never re-scan all seven source models for it.
    let scene_changed = changed_ids(scene_events, &mut scene_cursor);
    let mesh_changed = changed_ids(mesh_events, &mut mesh_cursor);
    let mat_changed = changed_ids(material_events, &mut material_cursor);
    cache.checked.retain(|family, record| {
        let valid = !scene_changed.contains(&record.scene)
            && !record.meshes.iter().any(|id| mesh_changed.contains(id))
            && !record.materials.iter().any(|id| mat_changed.contains(id));
        if !valid {
            art.revoke(*family);
        }
        valid
    });
    if runtime.is_none_or(|r| !r.active()) {
        return;
    }
    let (Some(server), Some(scenes), Some(meshes), Some(materials), Some(mut registry)) =
        (server, scenes, meshes, materials, registry)
    else {
        return;
    };
    for spec in DISCOVERY_ASSETS {
        let handle = registry.scene(&server, spec.model);
        if !server.is_loaded_with_dependencies(handle.id()) {
            art.revoke(spec.family);
            cache.checked.remove(&spec.family);
            continue;
        }
        if cache
            .checked
            .get(&spec.family)
            .is_some_and(|record| record.scene == handle.id())
        {
            continue;
        }
        let Some(scene) = scenes.get(&handle) else {
            art.revoke(spec.family);
            continue;
        };
        let result = validate_imported_scene(scene, &meshes, &materials, &spec);
        let deps = imported_dependencies(scene, handle.id());
        cache.checked.insert(spec.family, deps);
        match result {
            Ok(()) => {
                if let Err(e) = art.install_approved(spec.family, spec.model_slot()) {
                    warn!("{e}");
                    continue;
                }
                info!(
                    "DISCOVERY_ART_IMPORTED family={} actual_ground_envelope=true model={}",
                    spec.family.key(),
                    spec.model
                );
            }
            Err(e) => {
                art.revoke(spec.family);
                warn!(
                    "DISCOVERY_ART_REJECTED family={} reason={e}",
                    spec.family.key()
                );
            }
        }
    }
}
#[derive(Resource, Default)]
struct DiscoveryBuildingDisks(Vec<ReservedDisk>);
fn cache_building_disks(
    runtime: Option<Res<crate::planet::discovery_runtime::DiscoveryRuntime>>,
    buildings: Option<Res<crate::supply::placement::Buildings>>,
    grid: Option<Res<PlanetGrid>>,
    values: Option<Res<crate::balancing::Balancing>>,
    mut out: ResMut<DiscoveryBuildingDisks>,
) {
    let (Some(runtime), Some(b), Some(grid), Some(values)) = (runtime, buildings, grid, values)
    else {
        if !out.0.is_empty() {
            out.0.clear();
        }
        return;
    };
    if !runtime.active() {
        if !out.0.is_empty() {
            out.0.clear();
        }
        return;
    }
    if b.is_changed() || grid.is_changed() || values.is_changed() || runtime.is_added() {
        out.0 = crate::planet::nature_view::build_protected(&b, &values, grid.radius())
            .into_iter()
            .map(|z| ReservedDisk {
                direction: z.direction,
                radius_ref_m: z.radius_m,
            })
            .collect();
    }
}
/// Dynamic real actor/building reservations. The discovery itself has no
/// invisible collider and cannot block the last ice rest or thaw receipt.
fn occupied_near_site(
    world: &World,
    round: &VolumeRound,
    grid: &PlanetGrid,
    site: &DiscoverySite,
    static_disks: &[ReservedDisk],
) -> Option<Vec<ReservedDisk>> {
    let values = world.get_resource::<crate::balancing::Balancing>()?;
    let mut occupied = static_disks
        .iter()
        .copied()
        .filter(|d| {
            d.direction.distance(site.direction) * grid.radius()
                < site.footprint_ref_m + d.radius_ref_m + 1.
        })
        .collect::<Vec<_>>();
    let mut actor = |pos: DVec3, radius_m: f64| {
        let Some(d) = pos.try_normalize() else {
            return;
        };
        if !pos.is_finite() || !radius_m.is_finite() || radius_m <= 0. {
            return;
        }
        if d.distance(site.direction) * grid.radius() > site.footprint_ref_m + radius_m + 1. {
            return;
        }
        // A high airborne vehicle has no intersection with the grounded
        // art envelope. Existing grounded actors remain unblocked.
        let Some(bed) = round.relief.ground_radius(d) else {
            return;
        };
        if pos.length() - bed > site.height_m + radius_m + 0.2 {
            return;
        }
        occupied.push(ReservedDisk {
            direction: d,
            radius_ref_m: radius_m * grid.radius() / bed,
        });
    };
    if let Some(ps) = world.get_resource::<crate::session::Players>() {
        for p in ps.0.iter().filter(|p| p.connected && p.vehicle.is_none()) {
            actor(p.pose.pos, values.homebase.collision_radius_m);
        }
    }
    if let Some(fleet) = world.get_resource::<crate::vehicles::fleet::Fleet>() {
        for v in fleet.all.values() {
            actor(v.pos, v.kind.hull_radius_m());
        }
    }
    if let Some(robots) = world.get_resource::<crate::automation::robots::Robots>() {
        for r in robots.all.values() {
            if let Some(spec) = round.profile.strata.fahrwerk.roboter.get(&r.key) {
                actor(r.pos, spec.half_extent());
            }
        }
    }
    Some(occupied)
}
fn wanted_views(
    world: &World,
    eye: DVec3,
    origin: WorldOrigin,
) -> (
    Vec<(DiscoveryVisualRoot, AbsolutePosition, Transform, ModelSlot)>,
    DiscoveryVisualState,
) {
    use crate::planet::discovery_runtime::DiscoveryRuntime;
    let mut stats = DiscoveryVisualState::default();
    let (
        Some(runtime),
        Some(layout),
        Some(journal),
        Some(art),
        Some(ice),
        Some(grid),
        Some(prefs),
        Some(values),
    ) = (
        world.get_resource::<DiscoveryRuntime>(),
        world.get_resource::<crate::planet::discoveries::DiscoveryLayout>(),
        world.get_resource::<DiscoveryJournal>(),
        world.get_resource::<DiscoveryArt>(),
        world.get_resource::<crate::planet::ice::IceWorld>(),
        world.get_resource::<PlanetGrid>(),
        world.get_resource::<crate::preferences::Preferences>(),
        world.get_resource::<crate::balancing::Balancing>(),
    )
    else {
        return (Vec::new(), stats);
    };
    let Some(round) = ice.volume() else {
        return (Vec::new(), stats);
    };
    if !runtime.active()
        || !layout.same_world(round, grid)
        || journal.last_seen_seq() != round.accounting.last_seq()
    {
        return (Vec::new(), stats);
    }
    stats.approved_art_families = DiscoveryFamily::ALL
        .into_iter()
        .filter(|&f| art.model(f).is_some())
        .count();
    let recovery = world
        .get_resource::<crate::game::discovery_recovery::DiscoveryRecovery>()
        .filter(|r| {
            world
                .get_resource::<crate::session::SnapshotEpoch>()
                .is_some_and(|epoch| r.matches_world(layout.world, epoch.0))
        });
    let sight = f64::from(prefs.graphics.sight_m);
    if !eye.is_finite() || sight <= 0. {
        return (Vec::new(), stats);
    }
    // Match the existing bounded E227 quality-distance envelope for mask
    // requests. This is a rendering work bound, not a discovery rule.
    let near = (sight * 0.22).clamp(8., 26.);
    let static_disks = world
        .get_resource::<DiscoveryBuildingDisks>()
        .map_or(&[] as &[ReservedDisk], |d| d.0.as_slice());
    let mut local = layout
        .sites()
        .filter_map(|s| {
            let d = eye.distance(s.ground_pos);
            (d <= sight + s.height_m).then_some((d, s))
        })
        .collect::<Vec<_>>();
    local.sort_by(|(a, s), (b, t)| a.total_cmp(b).then(s.id.cmp(&t.id)));
    let mut desired = Vec::new();
    for (distance, site) in local {
        let Some(model) = art.model(site.id.family) else {
            continue;
        };
        let Ok(placement) = DiscoveryPlacement::at(site) else {
            continue;
        };
        if let Some(e) = journal.entry(site.id) {
            // Only confirmed, matching, monotonic journal records can enter
            // this path. E97 never refreezes the already cleared footprint.
            if desired.len() >= MAX_LOCAL_DISCOVERY_ROOTS {
                continue;
            }
            let Some(occupied) = occupied_near_site(world, round, grid, site, static_disks) else {
                continue;
            };
            if !site.visual_clear_of(grid, &occupied).unwrap_or(false) {
                continue;
            }
            let mut state = recovery.map_or(RecoveryState::Idle, |r| {
                r.visual(site.id, round.simulation_tick)
            });
            if prefs.reduced_motion && matches!(state, RecoveryState::Active { .. }) {
                state = RecoveryState::Idle; // leave genuine portable model grounded during reduced motion
            }
            let Ok(frame) =
                RecoveryFrame::sample(asset_spec(site.id.family), e.confirmed_seq, state)
            else {
                continue;
            };
            if let Ok(Some(bundle)) = (DiscoveryPresentation::Exposed {
                placement,
                model,
                frame,
            })
            .model_bundle(origin)
            {
                desired.push(bundle);
            }
        } else if distance <= near
            && stats.near_mask_requests.len() < MAX_NEAR_DISCOVERY_MASKS
            && site.outline_at(round, grid, eye, near).unwrap_or(false)
        {
            // True authored mask/position/height, handed only to the E227
            // near-ice material. Never spawn the solid GLB inside ice.
            stats.near_mask_requests.push(DiscoveryProxy {
                placement,
                mask: asset_spec(site.id.family).mask,
            });
        }
    }
    stats.confirmed_local_roots = desired.len();
    stats.mask_rendering_connected = world
        .get_resource::<crate::planet::volume_view::DiscoveryMaskRenderStatus>()
        .is_some_and(|s| s.world == Some(layout.world) && s.published_markers > 0);
    (desired, stats)
}
/// The real journal floor advances only with a confirmed host/E101 receipt;
/// the guest consumes the exact validated journal. Never infer a reward or
/// recovery attempt from this reveal, a new visible root, elapsed time or a
/// locally authored animation. Old/rejoined journal entries seed silently.
#[derive(Resource, Default, Clone, Debug)]
struct DiscoveryRevealCues {
    identity: Option<(u64, u64)>,
    floor: Option<u64>,
    active: BTreeMap<DiscoveryId, RevealCue>,
}
#[derive(Clone, Copy, Debug)]
struct RevealCue {
    seq: u64,
    started_s: f64,
}
const MAX_PENDING_CUES: usize = 16;
const MAX_VISIBLE_REVEAL_LIGHTS: usize = 3;
impl DiscoveryRevealCues {
    fn observe(
        &mut self,
        identity: (u64, u64),
        floor: Option<u64>,
        entries: &[crate::planet::discoveries::DiscoveryEntry],
        now: f64,
    ) {
        if !now.is_finite() || now < 0. {
            self.active.clear();
            return;
        }
        if self.identity != Some(identity) || floor < self.floor {
            self.identity = Some(identity);
            self.floor = floor;
            self.active.clear();
            return;
        }
        self.active.retain(|id, cue| {
            now >= cue.started_s
                && now - cue.started_s < f64::from(asset_spec(id.family).motion_duration_s)
        });
        if floor == self.floor {
            return;
        }
        let old = self.floor;
        self.floor = floor;
        let Some(floor) = floor else { return };
        for entry in entries.iter().filter(|e| {
            e.id.world == identity.0
                && e.confirmed_seq <= floor
                && old.is_none_or(|old| e.confirmed_seq > old)
        }) {
            if self.active.len() >= MAX_PENDING_CUES {
                break;
            }
            self.active.entry(entry.id).or_insert(RevealCue {
                seq: entry.confirmed_seq,
                started_s: now,
            });
        }
    }
}
/// Local presentation observation for native inspection. Categories label
/// the authored find type, never a delivered reward or claimed inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscoveryCuePhase {
    Exposed,
    Recovering,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiscoveryRevealFrame {
    pub id: DiscoveryId,
    pub confirmed_seq: u64,
    pub phase: DiscoveryCuePhase,
    pub style: RecoveryMotion,
    pub category: RewardCategory,
    pub progress: f32,
}
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
struct DiscoveryRevealLight(DiscoveryId);
#[derive(Clone, Copy, Debug)]
struct RevealLightSpec {
    position: DVec3,
    color: Color,
    intensity: f32,
    range: f32,
    frame: DiscoveryRevealFrame,
}
fn reveal_light(
    site: &DiscoverySite,
    cue: RevealCue,
    now: f64,
    quiet: bool,
) -> Option<RevealLightSpec> {
    let art = asset_spec(site.id.family);
    if !(now.is_finite() && now >= cue.started_s && cue.started_s.is_finite()) {
        return None;
    }
    let t = ((now - cue.started_s) / f64::from(art.motion_duration_s)) as f32;
    if !(0.0..1.0).contains(&t) {
        return None;
    }
    let ease = t * t * (3. - 2. * t);
    let fade = (std::f32::consts::PI * t).sin().max(0.);
    let x = Quat::from_rotation_arc(Vec3::Y, site.normal.as_vec3())
        * Quat::from_rotation_y(site.yaw_rad as f32)
        * Vec3::X;
    let z = site.normal.cross(x.as_dvec3()).normalize_or_zero();
    let x = x.as_dvec3();
    let radius = site.footprint_radius_m * 0.52;
    let (a, b, light, pulse) = match art.recovery {
        RecoveryMotion::BrushSpiral => {
            let a = ease * std::f32::consts::TAU;
            (
                a.cos() as f64 * (1. - f64::from(ease)),
                a.sin() as f64 * (1. - f64::from(ease)),
                Color::srgb(1., 0.78, 0.42),
                0.90,
            )
        }
        RecoveryMotion::ArchaeologySweep => (
            f64::from(ease) * 2. - 1.,
            0.20,
            Color::srgb(1., 0.86, 0.58),
            0.95,
        ),
        RecoveryMotion::QuietObservation => (0., 0., Color::srgb(0.64, 0.90, 1.), 0.48),
        RecoveryMotion::ChestHoist => (0., -0.25, Color::srgb(1., 0.66, 0.24), 0.95),
        RecoveryMotion::WreckSalvage => (
            f64::from((ease * std::f32::consts::TAU).cos()),
            0.2,
            Color::srgb(1., 0.76, 0.46),
            0.8,
        ),
        RecoveryMotion::DataDownload => (
            f64::from(ease) * 1.5 - 0.75,
            -0.2,
            Color::srgb(0.42, 0.96, 0.76),
            0.72,
        ),
        RecoveryMotion::AlienResonance => {
            let a = ease * std::f32::consts::TAU;
            (
                f64::from(a.cos()),
                f64::from(a.sin()),
                Color::srgb(0.42, 0.86, 1.),
                0.82,
            )
        }
    };
    // Real light on the original art/ground, not a cutout/card over the ice.
    // No strobe. Reduced motion/flash keeps a static gentle source. Even a
    // normally portable object stays grounded during a *reveal*, not a claim.
    let position = site.ground_pos
        + site.normal * (site.height_m * 0.75 + 0.35)
        + if quiet {
            DVec3::ZERO
        } else {
            (x * a + z * b) * radius
        };
    let intensity = if quiet { 600. } else { 3500. * pulse } * fade;
    Some(RevealLightSpec {
        position,
        color: light,
        intensity,
        range: (site.footprint_radius_m as f32 * 2.7 + 1.6).clamp(2.4, 7.),
        frame: DiscoveryRevealFrame {
            id: site.id,
            confirmed_seq: cue.seq,
            phase: DiscoveryCuePhase::Exposed,
            style: art.recovery,
            category: art.reward,
            progress: t,
        },
    })
}
fn update_reveal_cues(world: &mut World) {
    use crate::planet::discovery_runtime::DiscoveryRuntime;
    let data = (|| {
        let runtime = world.get_resource::<DiscoveryRuntime>()?;
        let layout = world.get_resource::<crate::planet::discoveries::DiscoveryLayout>()?;
        let journal = world.get_resource::<DiscoveryJournal>()?;
        let ice = world
            .get_resource::<crate::planet::ice::IceWorld>()?
            .volume()?;
        let grid = world.get_resource::<PlanetGrid>()?;
        let epoch = world.get_resource::<crate::session::SnapshotEpoch>()?.0;
        let now = world.get_resource::<Time>()?.elapsed_secs_f64();
        if !runtime.active()
            || !layout.same_world(ice, grid)
            || journal.last_seen_seq() != ice.accounting.last_seq()
        {
            return None;
        }
        let identity = (layout.world, epoch);
        let floor = journal.last_seen_seq();
        let entries = if world
            .get_resource::<DiscoveryRevealCues>()
            .is_some_and(|c| c.identity == Some(identity) && c.floor == floor)
        {
            Vec::new()
        } else {
            journal.entries().cloned().collect::<Vec<_>>()
        };
        Some((identity, floor, entries, now))
    })();
    let mut cue = world.resource_mut::<DiscoveryRevealCues>();
    if let Some((id, floor, entries, now)) = data {
        cue.observe(id, floor, &entries, now);
    } else {
        *cue = DiscoveryRevealCues::default();
    }
}
fn sync_reveal_lights(world: &mut World) {
    let roots = {
        let mut q = world
            .query_filtered::<&DiscoveryVisualRoot, With<crate::models::registry::ModelReady>>();
        q.iter(world).map(|r| r.0).collect::<BTreeSet<_>>()
    };
    let desired = (|| {
        let cues = world.get_resource::<DiscoveryRevealCues>()?;
        let layout = world.get_resource::<crate::planet::discoveries::DiscoveryLayout>()?;
        let origin = *world.get_resource::<WorldOrigin>()?;
        let prefs = world.get_resource::<crate::preferences::Preferences>()?;
        let now = world.get_resource::<Time>()?.elapsed_secs_f64();
        let quiet = prefs.reduced_motion || prefs.reduce_flash;
        let recovery = world
            .get_resource::<crate::game::discovery_recovery::DiscoveryRecovery>()
            .filter(|r| {
                world
                    .get_resource::<crate::session::SnapshotEpoch>()
                    .is_some_and(|epoch| r.matches_world(layout.world, epoch.0))
            });
        let round = world
            .get_resource::<crate::planet::ice::IceWorld>()?
            .volume()?;
        let mut lights = Vec::new();
        let mut active_ids = BTreeSet::new();
        // A genuine host attempt (or centrally validated guest replacement)
        // owns the sweep; never start it from mere GLB visibility/local time.
        if let Some(recovery) = recovery {
            for attempt in recovery.active_attempts() {
                let id = attempt.id;
                active_ids.insert(id);
                if lights.len() >= MAX_VISIBLE_REVEAL_LIGHTS || !roots.contains(&id) {
                    continue;
                }
                let (Some(site), RecoveryState::Active { elapsed_s, .. }) =
                    (layout.site(id), recovery.visual(id, round.simulation_tick))
                else {
                    continue;
                };
                let cue = RevealCue {
                    seq: attempt.reveal_seq,
                    started_s: now - f64::from(elapsed_s),
                };
                if let Some(mut spec) = reveal_light(site, cue, now, quiet) {
                    spec.frame.phase = DiscoveryCuePhase::Recovering;
                    lights.push((id, spec, origin));
                }
            }
        }
        for (&id, &cue) in &cues.active {
            if lights.len() >= MAX_VISIBLE_REVEAL_LIGHTS {
                break;
            }
            if !roots.contains(&id)
                || active_ids.contains(&id)
                || recovery.is_some_and(|r| r.receipt(id).is_some())
            {
                continue;
            }
            let Some(site) = layout.site(id) else {
                continue;
            };
            if let Some(spec) = reveal_light(site, cue, now, quiet) {
                lights.push((id, spec, origin));
            }
            if lights.len() >= MAX_VISIBLE_REVEAL_LIGHTS {
                break;
            }
        }
        Some(lights)
    })()
    .unwrap_or_default();
    let frames = desired
        .iter()
        .map(|(_, spec, _)| spec.frame)
        .collect::<Vec<_>>();
    let mut wanted = desired
        .into_iter()
        .map(|(id, spec, origin)| (id, (spec, origin)))
        .collect::<BTreeMap<_, _>>();
    let existing = {
        let mut q = world.query::<(Entity, &DiscoveryRevealLight)>();
        q.iter(world).map(|(e, id)| (e, id.0)).collect::<Vec<_>>()
    };
    let light = |s: RevealLightSpec| PointLight {
        color: s.color,
        intensity: s.intensity,
        range: s.range,
        radius: 0.35,
        shadow_maps_enabled: false,
        ..default()
    };
    for (entity, id) in existing {
        if let Some((spec, origin)) = wanted.remove(&id) {
            world.entity_mut(entity).insert((
                AbsolutePosition(spec.position),
                Transform::from_translation(render_translation(spec.position, origin.0)),
                light(spec),
            ));
        } else {
            world.despawn(entity);
        }
    }
    for (id, (spec, origin)) in wanted {
        world.spawn((
            DiscoveryRevealLight(id),
            AbsolutePosition(spec.position),
            Transform::from_translation(render_translation(spec.position, origin.0)),
            light(spec),
        ));
    }
    world
        .resource_mut::<DiscoveryVisualState>()
        .visible_reveal_cues = frames;
}

fn sync_native_views(world: &mut World) {
    let origin = world.get_resource::<WorldOrigin>().copied();
    let eye = origin.and_then(|o| {
        let mut q = world.query_filtered::<&Transform, With<crate::world_origin::MainCamera>>();
        q.iter(world).next().map(|t| o.absolute(t.translation))
    });
    let (desired, mut stats) = match (eye, origin) {
        (Some(eye), Some(origin)) => wanted_views(world, eye, origin),
        _ => (Vec::new(), DiscoveryVisualState::default()),
    };
    let mut existing = {
        let mut q = world.query::<(
            Entity,
            &DiscoveryVisualRoot,
            Option<&crate::models::registry::ModelReady>,
        )>();
        q.iter(world)
            .map(|(e, id, ready)| (e, id.0, ready.is_some()))
            .collect::<Vec<_>>()
    };
    existing.sort_by_key(|(e, id, _)| (*id, e.to_bits()));
    let mut wanted = desired
        .into_iter()
        .map(|b| (b.0.0, b))
        .collect::<std::collections::BTreeMap<_, _>>();
    for (entity, id, ready) in existing {
        if let Some((_, absolute, transform, slot)) = wanted.remove(&id) {
            // Same root and real imported handles for the life of this stable
            // discovery. Update only differing state (FloatingOrigin handles
            // normal camera recentering). No simultaneous duplicate roots.
            if world.get::<ModelSlot>(entity).copied() != Some(slot) {
                world.despawn(entity);
                world.spawn((DiscoveryVisualRoot(id), absolute, transform, slot));
            } else {
                if world
                    .get::<AbsolutePosition>(entity)
                    .is_none_or(|p| p.0 != absolute.0)
                {
                    world.entity_mut(entity).insert(absolute);
                }
                stats.imported_local_roots += usize::from(ready);
            }
        } else {
            world.despawn(entity);
        }
    }
    for (_, bundle) in wanted {
        world.spawn(bundle);
    }
    world.insert_resource(stats);
}
fn clear_native_views(
    mut commands: Commands,
    roots: Query<Entity, Or<(With<DiscoveryVisualRoot>, With<DiscoveryRevealLight>)>>,
    mut stats: ResMut<DiscoveryVisualState>,
    mut cues: ResMut<DiscoveryRevealCues>,
) {
    for e in &roots {
        commands.entity(e).try_despawn();
    }
    *stats = DiscoveryVisualState::default();
    *cues = DiscoveryRevealCues::default();
}
pub struct DiscoveryModelsPlugin;
impl Plugin for DiscoveryModelsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DiscoveryArt>()
            .init_resource::<DiscoveryImportAudit>()
            .init_resource::<DiscoveryVisualState>()
            .init_resource::<DiscoveryRevealCues>()
            .init_resource::<DiscoveryBuildingDisks>()
            .add_systems(
                Update,
                (
                    verify_imports,
                    cache_building_disks,
                    update_reveal_cues,
                    sync_native_views,
                    sync_reveal_lights,
                )
                    .chain()
                    .run_if(in_state(crate::session::GameState::Playing)),
            )
            .add_systems(
                OnExit(crate::session::GameState::Playing),
                clear_native_views,
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{Balancing, strata::WorldSeed},
        game::home_base::HomeBase,
        planet::discoveries::{DiscoveryConfig, DiscoveryLayout},
    };
    #[test]
    fn e200_real_fossil_thaw_cutover_and_abort_follow_confirmed_e199() {
        use crate::{
            balancing::strata::ToolFamily,
            economy::ledger::Ledger,
            planet::{
                excavation::{VolumeHit, melt_cell},
                patch::{self, CELL_M},
            },
            session::{
                Role,
                types::{Cause, HitShape, PlayerId, SurfaceHit},
            },
            tools::thermal::ThermalHit,
        };
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut round = VolumeRound::new(profile, &grid, &home).unwrap();
        let config = DiscoveryConfig {
            min_gap_m: 4.,
            attempts_per_family: 4096,
            family: DISCOVERY_ASSETS
                .iter()
                .map(|a| FamilySpec {
                    family: a.family,
                    count: if a.family == DiscoveryFamily::Fossil {
                        1
                    } else {
                        0
                    },
                    footprint_radius_m: a.footprint_radius_m,
                    model_height_m: a.model_height_m,
                    burial_cover_m: 2.5,
                    outline_cover_m: 0.8,
                    biomes: [true; 6],
                    min_biome_weight: 0.12,
                    max_slope_deg: 35.,
                    bed_tolerance_m: 0.4,
                    dry_bed: true,
                    scanner_min_level: 2,
                })
                .collect(),
        };
        let layout = DiscoveryLayout::generate(&round, &grid, &home, config, &[]).unwrap();
        let site = layout.sites().next().unwrap();
        let eye = site.ground_pos + site.normal * (site.height_m + 1.);
        let mut journal = DiscoveryJournal::new(&layout);
        let mut art = DiscoveryArt::default();
        // CPU contract fixture only; real drawable registry approval remains required.
        install_verified(&mut art, &BTreeSet::from([site.id.family])).unwrap();
        let mut ledger = Ledger::default();
        let hit = |center, radius_m, energy_uj| {
            let thermal = ThermalHit {
                family: ToolFamily::GasMachine,
                energy_uj,
            };
            VolumeHit {
                surface: SurfaceHit {
                    cause: Cause::Player(PlayerId::HOST),
                    shape: HitShape::Disc { center, radius_m },
                    thermal: Some(thermal),
                    max_area_m2: None,
                },
                thermal,
            }
        };
        let thin = {
            let baseline = round.strata.baseline(&grid, &round.relief);
            let col = round
                .excavation
                .sample_at(&grid, &baseline, site.direction)
                .unwrap();
            let area = patch::fixture_cell_area(&grid, col.key.hex);
            let rules = round.rules.for_cell_area(area).unwrap();
            let (mut lo, mut hi) = (0u64, 1_000_000_000u64);
            while lo < hi {
                let m = lo + (hi - lo) / 2;
                let c =
                    melt_cell(&col.baseline, col.cell, ToolFamily::GasMachine, m, &rules).unwrap();
                if col.baseline.remaining_mm(c.next) <= 250 {
                    hi = m
                } else {
                    lo = m + 1
                }
            }
            let gx = i32::from(col.key.x) * 64 + i32::from(col.x);
            let gy = i32::from(col.key.y) * 64 + i32::from(col.y);
            hit(
                grid.from_local(col.key.hex, patch::fixture_cell_center(gx, gy)),
                CELL_M * 0.4,
                lo,
            )
        };
        let (report, receipt) = round.process(&grid, &values, &mut ledger, &[thin]).unwrap();
        let receipt = receipt.unwrap();
        assert!(
            journal
                .observe_confirmed(Role::Host, &layout, &round, &grid, &report, &receipt)
                .unwrap()
                .is_empty()
        );
        let proxy = presentation(
            site,
            &round,
            &grid,
            &journal,
            &art,
            &[],
            eye,
            6.,
            RecoveryState::Idle,
        )
        .unwrap();
        assert!(matches!(proxy, DiscoveryPresentation::UnderIce(_)));
        assert!(
            proxy
                .model_bundle(WorldOrigin::default())
                .unwrap()
                .is_none()
        );
        assert_eq!(
            presentation(
                site,
                &round,
                &grid,
                &journal,
                &art,
                &[],
                -eye,
                6.,
                RecoveryState::Idle
            )
            .unwrap(),
            DiscoveryPresentation::Hidden
        );
        let mut cues = DiscoveryRevealCues::default();
        cues.observe(
            (layout.world, 7),
            journal.last_seen_seq(),
            &journal.entries().cloned().collect::<Vec<_>>(),
            10.,
        );
        assert!(cues.active.is_empty());
        let (report, receipt) = round
            .process(
                &grid,
                &values,
                &mut ledger,
                &[hit(
                    site.direction,
                    site.footprint_ref_m + 0.25,
                    500_000_000_000,
                )],
            )
            .unwrap();
        let receipt = receipt.unwrap();
        let entries = journal
            .observe_confirmed(Role::Host, &layout, &round, &grid, &report, &receipt)
            .unwrap();
        assert_eq!(entries.len(), 1);
        let seq = entries[0].confirmed_seq;
        let observed = journal.entries().cloned().collect::<Vec<_>>();
        cues.observe((layout.world, 7), journal.last_seen_seq(), &observed, 11.);
        let cue = cues.active[&site.id];
        assert_eq!(cue.seq, seq);
        let frame = reveal_light(site, cue, 12., false).unwrap();
        assert_eq!(frame.frame.confirmed_seq, seq);
        assert_eq!(frame.frame.category, RewardCategory::ResearchFind);
        assert!(frame.position.is_finite() && frame.intensity > 0.);
        let quiet = reveal_light(site, cue, 12., true).unwrap();
        assert!(quiet.intensity < frame.intensity);
        assert!(
            (quiet.position - site.ground_pos)
                .reject_from_normalized(site.normal)
                .length()
                < 1e-8
        );
        cues.observe((layout.world, 7), journal.last_seen_seq(), &observed, 12.);
        assert_eq!(
            cues.active[&site.id].started_s, 11.,
            "same receipt cannot restart cue"
        );
        cues.observe((layout.world, 8), journal.last_seen_seq(), &observed, 12.);
        assert!(cues.active.is_empty(), "rejoin epoch must seed silently");
        let vis = || {
            presentation(
                site,
                &round,
                &grid,
                &journal,
                &art,
                &[],
                eye,
                6.,
                RecoveryState::Idle,
            )
            .unwrap()
        };
        assert!(matches!(vis(), DiscoveryPresentation::Exposed { .. }));
        let (id, position, _, slot) = vis().model_bundle(WorldOrigin::default()).unwrap().unwrap();
        assert_eq!(id.0, site.id);
        assert_eq!(position.0, site.ground_pos);
        assert_eq!(slot.path, asset_spec(site.id.family).model);
        assert_eq!(
            presentation(
                site,
                &round,
                &grid,
                &journal,
                &art,
                &[ReservedDisk {
                    direction: site.direction,
                    radius_ref_m: 0.8
                }],
                eye,
                6.,
                RecoveryState::Idle
            )
            .unwrap(),
            DiscoveryPresentation::Hidden
        );
        let snap = journal.snapshot();
        let active = presentation(
            site,
            &round,
            &grid,
            &journal,
            &art,
            &[],
            eye,
            6.,
            RecoveryState::Active {
                discovery_seq: seq,
                attempt: 7,
                elapsed_s: 1.0,
            },
        )
        .unwrap();
        assert!(matches!(
            active,
            DiscoveryPresentation::Exposed {
                frame: RecoveryFrame {
                    recovered: false,
                    ..
                },
                ..
            }
        ));
        let aborted = presentation(
            site,
            &round,
            &grid,
            &journal,
            &art,
            &[],
            eye,
            6.,
            RecoveryState::Aborted {
                discovery_seq: seq,
                attempt: 7,
            },
        )
        .unwrap();
        assert_eq!(aborted, vis());
        assert_eq!(snap, journal.snapshot());
        assert_eq!(round.accounting.last_seq(), Some(seq));
        println!(
            "E200 actual E97 fossil {:?}, Buried -> near-only Thin proxy -> confirmed full GLB bundle; abort unchanged",
            site.id
        );
    }
    #[test]
    fn e200_actual_envelopes_use_actual_ground_and_distinct_canonical_assets() {
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let round = VolumeRound::new(profile, &grid, &home).unwrap();
        let config = DiscoveryConfig {
            min_gap_m: 4.,
            attempts_per_family: 4096,
            family: DISCOVERY_ASSETS
                .iter()
                .map(|a| FamilySpec {
                    family: a.family,
                    count: 1,
                    footprint_radius_m: a.footprint_radius_m,
                    model_height_m: a.model_height_m,
                    burial_cover_m: 2.5,
                    outline_cover_m: 0.8,
                    biomes: [true; 6],
                    min_biome_weight: 0.12,
                    max_slope_deg: 35.,
                    bed_tolerance_m: 0.40,
                    dry_bed: true,
                    scanner_min_level: 2,
                })
                .collect(),
        };
        let layout = DiscoveryLayout::generate(&round, &grid, &home, config, &[]).unwrap();
        let journal = DiscoveryJournal::new(&layout);
        let art = DiscoveryArt::default();
        assert_eq!(layout.sites().count(), 7);
        let mut paths = BTreeSet::new();
        for site in layout.sites() {
            let a = asset_spec(site.id.family);
            assert!(paths.insert(a.model));
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
            let glb = std::fs::read(root.join(a.model)).unwrap();
            assert_eq!(&glb[..4], b"glTF");
            let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
            let json = std::str::from_utf8(&glb[20..20 + json_len]).unwrap();
            assert!(json.contains("\"name\":\"Ground\"") || json.contains("\"name\": \"Ground\""));
            assert_eq!(
                &std::fs::read(root.join(a.mask)).unwrap()[..8],
                b"\x89PNG\r\n\x1a\n"
            );
            let p = DiscoveryPlacement::at(site).unwrap();
            let origin = WorldOrigin(site.ground_pos + site.normal * 3.);
            let (absolute, tx) = p.transform(origin, 0.).unwrap();
            assert_eq!(absolute.0, site.ground_pos);
            assert!((tx.rotation * Vec3::Y - site.normal.as_vec3()).length() < 1e-5);
            assert!((tx.translation + site.normal.as_vec3() * 3.).length() < 1e-5);
            assert_eq!(
                presentation(
                    site,
                    &round,
                    &grid,
                    &journal,
                    &art,
                    &[],
                    site.ground_pos + site.normal * 3.,
                    6.,
                    RecoveryState::Idle
                )
                .unwrap(),
                DiscoveryPresentation::Hidden
            );
        }
    }
    #[test]
    fn e200_recovery_never_completes_on_time_repeated_cancel_or_wrong_receipt() {
        let mut motions = BTreeSet::new();
        let mut rewards = BTreeSet::new();
        for a in &DISCOVERY_ASSETS {
            assert!(motions.insert(a.recovery as u8));
            rewards.insert(a.reward as u8);
            let active = RecoveryState::Active {
                discovery_seq: 12,
                attempt: 7,
                elapsed_s: a.motion_duration_s * 0.5,
            };
            let frame = RecoveryFrame::sample(a, 12, active).unwrap();
            assert_eq!(frame, RecoveryFrame::sample(a, 12, active).unwrap());
            assert!(
                frame.model_present
                    && !frame.recovered
                    && frame.offset_m <= 0.25
                    && frame.pulse >= 0.
                    && frame.pulse <= 1.
            );
            let finished = RecoveryFrame::sample(
                a,
                12,
                RecoveryState::Active {
                    discovery_seq: 12,
                    attempt: 7,
                    elapsed_s: 1000.,
                },
            )
            .unwrap();
            assert!(finished.model_present && !finished.recovered);
            assert_eq!(
                RecoveryFrame::sample(
                    a,
                    12,
                    RecoveryState::Aborted {
                        discovery_seq: 12,
                        attempt: 7
                    }
                )
                .unwrap(),
                RecoveryFrame::sample(a, 12, RecoveryState::Idle).unwrap()
            );
            assert!(
                RecoveryFrame::sample(
                    a,
                    12,
                    RecoveryState::Recovered {
                        discovery_seq: 11,
                        receipt: 7
                    }
                )
                .is_err()
            );
            assert!(
                RecoveryFrame::sample(
                    a,
                    12,
                    RecoveryState::Recovered {
                        discovery_seq: 12,
                        receipt: 0
                    }
                )
                .is_err()
            );
            let recovered = RecoveryState::Recovered {
                discovery_seq: 12,
                receipt: 8,
            };
            let result = RecoveryFrame::sample(a, 12, recovered).unwrap();
            assert!(result.recovered);
            assert_eq!(result, RecoveryFrame::sample(a, 12, recovered).unwrap());
        }
        assert_eq!(rewards.len(), 3);
    }
}
