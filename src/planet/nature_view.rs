//! E104/E107 production nature view. Reads host/guest's same frozen relief
//! and sparse released depth columns; never owns traversal, collision, melt,
//! economy or network state. A group has one f64 absolute origin and all
//! primitives use cached real GLB meshes/materials (Bevy instancing).
use super::{
    biomes::{Biome, BiomeSampler, NatureManifest, NatureModel},
    grid::PlanetGrid,
    ice::IceWorld,
    regrowth::{
        ActorZone, Candidate, CandidateId, ExclusionZone, ExclusionZones, GrowthGroup, GrowthStage,
        Habitat, RegrowthEvaluator, RegrowthSampler, ReleasedGrowth,
    },
    volume_round::VolumeRound,
};
use crate::{
    balancing::{Balancing, strata::WorldProfile},
    game::home_base::HomeBase,
    session::{
        GameState, Players, SnapshotEpoch,
        types::{BuildKind, HexId},
    },
    supply::placement::{Buildings, great_circle, surface_distance},
    vehicles::fleet::Fleet,
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin, render_translation},
};
use bevy::{
    gltf::{Gltf, GltfMaterial, GltfMesh},
    math::DVec3,
    pbr::gltf::standard_material_from_gltf_material,
    prelude::*,
};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    time::{Duration, Instant},
};

/// Renderer-only streaming/batch budgets, not occupancy, gameplay or save.
/// No hidden physical radius: the manifest/RegrowthSettings set clearance.
const UPRIGHT_DRAW_M: f64 = 500.;
const COVER_DRAW_M: f64 = 100.;
const DRAW_HYSTERESIS: f64 = 1.15;
const CANDIDATES_PER_FRAME: usize = 96;
const CANDIDATE_SLICE: Duration = Duration::from_millis(3);
const SPAWNS_PER_FRAME: usize = 128;
const MAX_VISIBLE: usize = 6000;

/// A candidate with the exact selected species used by E104's footprint
/// proof. This copy has no mutable simulation state.
#[derive(Clone, Debug, PartialEq)]
struct CandidateView {
    growth: ReleasedGrowth,
    biome: Biome,
    key: String,
}

/// Sparse near-bed tint contract for the continuous terrain material.
/// Tint means no geometry may be released, including where ice is thin.
/// Released candidates retain their corresponding ground cover tint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NatureTint {
    pub direction: DVec3,
    pub ground_pos: DVec3,
    pub clearance_radius_m: f64,
    pub biome: Biome,
    pub kind: super::regrowth::GrowthKind,
    pub stage: GrowthStage,
}
#[derive(Resource, Default)]
pub struct NatureTints {
    pub fields: BTreeMap<HexId, Vec<NatureTint>>,
}

#[derive(Default)]
struct FieldView {
    records: BTreeMap<CandidateId, CandidateView>,
    candidates: Option<Vec<Candidate>>,
    completed: bool,
}
struct FieldJob {
    hex: HexId,
    candidates: Vec<Candidate>,
    cursor: usize,
}
struct Shown {
    entity: Entity,
    record: CandidateView,
}
struct GroupView {
    root: Entity,
    anchor: DVec3,
    children: BTreeMap<CandidateId, Shown>,
}

#[derive(Resource, Default)]
struct Cache {
    profile: Option<WorldProfile>,
    epoch: Option<u64>,
    sampler: Option<RegrowthSampler>,
    biome: Option<BiomeSampler>,
    pending: BTreeSet<HexId>,
    fields: BTreeMap<HexId, FieldView>,
    job: Option<FieldJob>,
    nearby: BTreeSet<HexId>,
    near_direction: Option<DVec3>,
    groups: BTreeMap<GrowthGroup, GroupView>,
    zones: ExclusionZones,
    warned: BTreeSet<HexId>,
}

#[derive(Clone)]
struct PrimitiveView {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}
struct Art {
    gltf: Handle<Gltf>,
    parts: Option<Vec<PrimitiveView>>,
    failed: bool,
}
#[derive(Resource, Default)]
struct NatureArt {
    by_path: BTreeMap<String, Art>,
}

/// Read-only review diagnostics: spawned instances have actual loaded GLB
/// Mesh3d + StandardMaterial primitives; this is not a GPU visibility/FPS
/// measurement. Screenshots remain the visual proof.
#[derive(Resource, Default, Clone, Debug, PartialEq, Eq)]
pub struct NatureViewStats {
    pub cached_fields: usize,
    pub queued_fields: usize,
    pub job_in_progress: bool,
    pub tint_candidates: usize,
    pub released_candidates: usize,
    pub spawned_instances: usize,
    pub groups: usize,
    pub assets_ready: usize,
    pub released_biome_counts: [usize; 6],
    pub spawned_biome_counts: [usize; 6],
}
/// Native-review observation of the exact selected seed ID. `mesh_parts`
/// counts real instantiated GLB Mesh3d children, not expected catalog art;
/// inherited visibility still is not itself proof of on-screen pixels.
#[derive(Debug)]
pub(crate) struct ReviewNatureState {
    pub growth: ReleasedGrowth,
    pub biome: Biome,
    pub model_key: String,
    pub mesh_parts: usize,
    pub inherited_visible: bool,
}
pub(crate) fn review_candidate(world: &World, id: CandidateId) -> Option<ReviewNatureState> {
    let cache = world.get_resource::<Cache>()?;
    let record = cache.fields.values().find_map(|v| v.records.get(&id))?;
    let shown = cache.groups.values().find_map(|g| g.children.get(&id));
    let mesh_parts = shown
        .and_then(|s| world.get::<Children>(s.entity))
        .map_or(0, |children| {
            children[..]
                .iter()
                .filter(|&&e| world.get::<Mesh3d>(e).is_some())
                .count()
        });
    let inherited_visible = shown
        .and_then(|s| world.get::<InheritedVisibility>(s.entity))
        .is_some_and(|v| v.get());
    Some(ReviewNatureState {
        growth: record.growth,
        biome: record.biome,
        model_key: record.key.clone(),
        mesh_parts,
        inherited_visible,
    })
}
#[derive(Component)]
struct NatureGroup;
#[derive(Component)]
struct NatureVisual;

pub struct NatureViewPlugin;
impl Plugin for NatureViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Cache>()
            .init_resource::<NatureTints>()
            .init_resource::<NatureArt>()
            .init_resource::<NatureViewStats>()
            .add_systems(Startup, load_catalog)
            .add_systems(OnExit(GameState::Playing), reset_on_exit)
            .add_systems(
                Update,
                (refresh_fields, reconcile, report_stats)
                    .chain()
                    .run_if(in_state(GameState::Playing)),
            );
    }
}
fn load_catalog(mut commands: Commands) {
    match std::fs::read_to_string("assets/nature/manifest.toml")
        .map_err(|e| e.to_string())
        .and_then(|s| NatureManifest::parse(&s))
    {
        Ok(m) => {
            commands.insert_resource(m);
        }
        Err(e) => error!("Naturmanifest fehlt/ungültig; kein ungeprüfter Bewuchs: {e}"),
    }
}

fn reset(cache: &mut Cache, tints: &mut NatureTints, commands: &mut Commands) {
    for (_, group) in std::mem::take(&mut cache.groups) {
        commands.entity(group.root).try_despawn();
    }
    *cache = Cache::default();
    tints.fields.clear();
}
fn reset_on_exit(
    mut cache: ResMut<Cache>,
    mut tints: ResMut<NatureTints>,
    mut commands: Commands,
    mut stats: ResMut<NatureViewStats>,
) {
    reset(&mut cache, &mut tints, &mut commands);
    *stats = NatureViewStats::default();
}

/// Local BFS, no planet-wide raster or nearest-field global sort. The
/// conservative corner radius keeps groups crossing a hex edge in view.
fn nearby_fields(grid: &PlanetGrid, direction: DVec3, distance_m: f64) -> BTreeSet<HexId> {
    let dir = direction.normalize_or(DVec3::Y);
    let mut visit = BTreeSet::new();
    let mut inside = BTreeSet::new();
    let mut queue = VecDeque::from([grid.hex_at(dir)]);
    while let Some(h) = queue.pop_front() {
        if !visit.insert(h) {
            continue;
        }
        let c = grid.center(h);
        let extent = grid
            .corners(h)
            .iter()
            .map(|p| p.distance(c) * grid.radius())
            .fold(0., f64::max);
        if dir.distance(c) * grid.radius() > distance_m + extent {
            continue;
        }
        inside.insert(h);
        queue.extend(grid.neighbors(h).iter().copied());
    }
    inside
}

fn build_protected(buildings: &Buildings, values: &Balancing, radius_m: f64) -> Vec<ExclusionZone> {
    let mut out = Vec::new();
    // Same physical placement clearance as supply system; include continuous
    // pipeline/cable routes, not just endpoint towers.
    let gap = values.versorgung.bauabstand_m;
    if !(gap.is_finite() && gap > 0.) {
        return out;
    }
    for b in buildings.all.values() {
        let direction = b.pos.normalize_or_zero();
        if direction == DVec3::ZERO {
            continue;
        }
        out.push(ExclusionZone {
            direction,
            radius_m: gap,
        });
        let from = match b.kind {
            BuildKind::Pipeline { from } => Some(from),
            BuildKind::Solarzelle { speicher } => Some(speicher),
            _ => None,
        };
        if let Some(from) = from.and_then(|id| buildings.all.get(&id)) {
            let from = from.pos.normalize_or_zero();
            if from == DVec3::ZERO {
                continue;
            }
            let length = surface_distance(from, direction, radius_m);
            let steps = (length / gap).ceil().max(1.) as usize;
            for i in 1..steps {
                out.push(ExclusionZone {
                    direction: great_circle(from, direction, i as f64 / steps as f64),
                    radius_m: gap,
                });
            }
        }
    }
    out
}
fn blocked_by_supply(v: &ReleasedGrowth, zones: &ExclusionZones, profile: &WorldProfile) -> bool {
    // Match the projected reference-sphere envelope used by E104, including
    // upright road margin. This immediate visual suppression also covers new
    // buildings before the corresponding sparse field job completes.
    let extra = if v.kind.upright() {
        profile.strata.bewuchs.fahrweg_reserve_m
    } else {
        0.
    };
    let radius = (v.clearance_radius_m + extra) * profile.radius_m / v.ground_pos.length();
    zones.protected.iter().any(|zone| {
        v.candidate.direction.distance_squared(zone.direction) * profile.radius_m * profile.radius_m
            < (radius + zone.radius_m).powi(2)
    })
}
fn note_field(cache: &mut Cache, volume: &VolumeRound, grid: &PlanetGrid, h: HexId) {
    if h.0 as usize >= grid.len() {
        return;
    }
    // Only touched ledger fields can have released roots. Also invalidate
    // adjacent candidates whose exact footprint crosses the changed edge.
    for id in std::iter::once(h).chain(grid.neighbors(h).iter().copied()) {
        if volume.excavation.field(id).is_some() {
            cache.pending.insert(id);
        }
    }
}
fn view_candidate(
    volume: &VolumeRound,
    grid: &PlanetGrid,
    biome: &BiomeSampler,
    manifest: &NatureManifest,
    evaluator: &mut RegrowthEvaluator<'_>,
    c: Candidate,
    zones: &ExclusionZones,
) -> Result<Option<CandidateView>, String> {
    let sample = volume
        .relief
        .sample(c.direction)
        .ok_or("Bewuchs: kein Relief an Kandidatenrichtung")?;
    let weights = biome.weights(&sample);
    let habitat = biome.habitat(&weights);
    let region = weights.choose(c.selector);
    let model = |k| manifest.variant(k, region, c.selector);
    let info = Habitat {
        weights: habitat.kinds,
        density: habitat.density,
        clear_radius_m: std::array::from_fn(|i| model(i).footprint_radius_m),
        heights_m: std::array::from_fn(|i| model(i).height_m),
    };
    let Some(growth) = evaluator.evaluate(c, info, zones)? else {
        return Ok(None);
    };
    if growth.stage == GrowthStage::Released {
        // E108 is the only water eligibility authority. Terrestrial variants
        // never appear submerged; shore models still occupy actual dry bed.
        let surface = volume.sample(grid, c.direction)?;
        if super::coast::water_sample(
            &volume.profile,
            volume.relief.start_direction(),
            c.direction,
            &surface,
        )
        .is_some()
        {
            return Ok(None);
        }
    }
    let key = model(growth.kind.index()).key.clone();
    Ok(Some(CandidateView {
        growth,
        biome: region,
        key,
    }))
}

fn refresh_fields(
    mut cache: ResMut<Cache>,
    mut tints: ResMut<NatureTints>,
    mut commands: Commands,
    manifest: Option<Res<NatureManifest>>,
    grid: Option<Res<PlanetGrid>>,
    mut ice: Option<ResMut<IceWorld>>,
    home: Option<Res<HomeBase>>,
    players: Option<Res<Players>>,
    fleet: Option<Res<Fleet>>,
    buildings: Option<Res<Buildings>>,
    values: Res<Balancing>,
    epoch: Option<Res<SnapshotEpoch>>,
    camera: Query<&Transform, With<MainCamera>>,
    origin: Res<WorldOrigin>,
) {
    let cache = &mut *cache;
    let (Some(manifest), Some(grid), Some(ice)) = (manifest, grid, ice.as_deref_mut()) else {
        return;
    };
    let Some(volume) = ice.volume_mut() else {
        if cache.profile.is_some() {
            reset(cache, &mut tints, &mut commands)
        }
        return;
    };
    let epoch = epoch.as_ref().map(|v| v.0);
    if cache.profile.as_ref() != Some(&volume.profile) || cache.epoch != epoch {
        reset(cache, &mut tints, &mut commands);
        let Ok(sampler) = RegrowthSampler::new(
            volume.profile.seed.decoration(),
            grid.radius(),
            volume.profile.strata.bewuchs.clone(),
        ) else {
            error!("E104 RegrowthSampler kann eingefrorene Werte nicht laden");
            return;
        };
        let Ok(biome) = BiomeSampler::new(&volume.profile, &volume.profile.strata.biome) else {
            error!("E107 BiomeSampler kann eingefrorene Werte nicht laden");
            return;
        };
        cache.profile = Some(volume.profile.clone());
        cache.epoch = epoch;
        cache.sampler = Some(sampler);
        cache.biome = Some(biome);
        // Snapshot/Rejoin: only the sparse authoritative ledgers, not every
        // cell/field of the planet. IDs are rebuilt from frozen seed.
        cache
            .pending
            .extend(volume.excavation.field_ledgers().map(|(h, _)| h));
        if let Some(b) = buildings.as_deref() {
            cache.zones.protected = build_protected(b, &values, grid.radius());
        }
    }
    for h in std::mem::take(&mut volume.regrowth_dirty_fields) {
        note_field(cache, volume, &grid, h);
    }
    let Some(eye) = camera.iter().next().map(|t| origin.absolute(t.translation)) else {
        return;
    };
    let direction = eye.normalize_or(DVec3::Y);
    if cache
        .near_direction
        .is_none_or(|d| d.distance(direction) * grid.radius() > 20.)
    {
        cache.nearby = nearby_fields(&grid, direction, UPRIGHT_DRAW_M * DRAW_HYSTERESIS + 32.);
        cache.near_direction = Some(direction);
        // Keep only nearby evaluated caches, reconstruct lazily on return.
        let evicted: Vec<_> = cache
            .fields
            .keys()
            .filter(|h| !cache.nearby.contains(h))
            .copied()
            .collect();
        for h in evicted {
            cache.fields.remove(&h);
            if tints.fields.contains_key(&h) {
                tints.fields.remove(&h);
            }
        }
        if cache
            .job
            .as_ref()
            .is_some_and(|j| !cache.nearby.contains(&j.hex))
        {
            cache.job = None;
        }
        for &h in &cache.nearby {
            if volume.excavation.field(h).is_some() && !cache.fields.contains_key(&h) {
                cache.pending.insert(h);
            }
        }
    }
    // Static protected areas only rebuild if building state changes.
    // Previously released objects are suppressed immediately in reconcile.
    if let Some(b) = buildings.as_ref().filter(|b| b.is_changed()) {
        cache.zones.protected = build_protected(b, &values, grid.radius());
        cache.pending.extend(cache.fields.keys().copied());
        if let Some(job) = cache.job.take() {
            cache.pending.insert(job.hex);
        }
    }
    cache.zones.players = players.as_deref().map_or_else(Vec::new, |p| {
        p.0.iter()
            .filter(|p| p.connected)
            .map(|p| ActorZone {
                position: p.pose.pos,
                radius_m: home
                    .as_deref()
                    .map_or(values.homebase.collision_radius_m, |h| {
                        h.spec.collision_radius_m
                    }),
            })
            .collect()
    });
    cache.zones.vehicles = fleet.as_deref().map_or_else(Vec::new, |f| {
        f.all
            .values()
            .map(|v| ActorZone {
                position: v.pos,
                radius_m: v.kind.hull_radius_m(),
            })
            .collect()
    });

    if cache.job.is_none() {
        // Nearest dirty *touched* field first. Selection among sparse nearby
        // keys; stable tie-break by field ID. Work on one field in bounded
        // candidate slices instead of stalling for the full grove.
        let next = cache
            .pending
            .iter()
            .filter(|h| cache.nearby.contains(h))
            .copied()
            .min_by(|a, b| {
                let da = grid.center(*a).distance_squared(direction);
                let db = grid.center(*b).distance_squared(direction);
                da.total_cmp(&db).then(a.cmp(b))
            });
        if let Some(h) = next {
            cache.pending.remove(&h);
            let generated = cache
                .fields
                .get(&h)
                .and_then(|f| f.candidates.clone())
                .map(Ok)
                .unwrap_or_else(|| cache.sampler.as_ref().unwrap().candidates(&grid, h));
            match generated {
                Ok(mut candidates) => {
                    cache.fields.entry(h).or_default().candidates = Some(candidates.clone());
                    // Same candidate IDs/positions; prioritization is only
                    // render latency and never changes the accepted set.
                    candidates.sort_by(|a, b| {
                        a.direction
                            .distance_squared(direction)
                            .total_cmp(&b.direction.distance_squared(direction))
                            .then(a.id.cmp(&b.id))
                    });
                    cache.fields.entry(h).or_default().completed = false;
                    cache.job = Some(FieldJob {
                        hex: h,
                        candidates,
                        cursor: 0,
                    });
                }
                Err(e) => {
                    if cache.warned.insert(h) {
                        error!("Bewuchs Feld {:?}: {e}", h);
                    }
                }
            }
        }
    }
    let Some(job) = cache.job.as_mut() else {
        return;
    };
    let end = (job.cursor + CANDIDATES_PER_FRAME).min(job.candidates.len());
    let mut evaluator = RegrowthEvaluator::new(
        &grid,
        volume,
        home.as_deref(),
        cache.sampler.as_ref().unwrap(),
    );
    let field = cache.fields.entry(job.hex).or_default();
    let started = Instant::now();
    let mut processed = 0;
    for &candidate in &job.candidates[job.cursor..end] {
        match view_candidate(
            volume,
            &grid,
            cache.biome.as_ref().unwrap(),
            &manifest,
            &mut evaluator,
            candidate,
            &cache.zones,
        ) {
            Ok(Some(record)) => {
                field.records.insert(candidate.id, record);
            }
            Ok(None) => {
                field.records.remove(&candidate.id);
            }
            Err(e) => {
                field.records.remove(&candidate.id);
                if cache.warned.insert(job.hex) {
                    error!("Bewuchs Feld {:?}: {e}", job.hex);
                }
            }
        }
        processed += 1;
        if started.elapsed() >= CANDIDATE_SLICE {
            break;
        }
    }
    job.cursor += processed;
    // Sparse tint contract. No green blockout/geometry before exact release.
    let tint_values: Vec<_> = field
        .records
        .values()
        .map(|r| NatureTint {
            direction: r.growth.candidate.direction,
            ground_pos: r.growth.ground_pos,
            clearance_radius_m: r.growth.clearance_radius_m,
            biome: r.biome,
            kind: r.growth.kind,
            stage: r.growth.stage,
        })
        .collect();
    if tint_values.is_empty() {
        if tints.fields.contains_key(&job.hex) {
            tints.fields.remove(&job.hex);
        }
    } else if tints.fields.get(&job.hex) != Some(&tint_values) {
        tints.fields.insert(job.hex, tint_values);
    }
    if job.cursor == job.candidates.len() {
        field.completed = true;
        cache.job = None;
    }
}

fn candidate_transform(g: &ReleasedGrowth, anchor: DVec3) -> Transform {
    let n = g.normal.as_vec3().normalize_or_zero();
    let align = Quat::from_rotation_arc(Vec3::Y, if n == Vec3::ZERO { Vec3::Y } else { n });
    Transform::from_translation((g.ground_pos - anchor).as_vec3())
        .with_rotation(align * Quat::from_rotation_y(g.yaw_rad as f32))
        .with_scale(Vec3::splat(g.scale as f32))
}

fn ensure_art(
    art: &mut NatureArt,
    model: &NatureModel,
    server: &AssetServer,
    gltfs: &Assets<Gltf>,
    gltf_meshes: &Assets<GltfMesh>,
    gltf_materials: &Assets<GltfMaterial>,
    materials: &mut Assets<StandardMaterial>,
) -> Option<Vec<PrimitiveView>> {
    let entry = art
        .by_path
        .entry(model.path.clone())
        .or_insert_with(|| Art {
            gltf: server.load(model.path.clone()),
            parts: None,
            failed: false,
        });
    if entry.failed {
        return None;
    }
    if let Some(parts) = entry.parts.as_ref() {
        return Some(parts.clone());
    }
    if !server.is_loaded_with_dependencies(entry.gltf.id()) {
        return None;
    }
    let gltf = gltfs.get(&entry.gltf)?;
    // E92/E107 model contract: one baked meter-space mesh at Ground.
    // No implicit root/node transformations are dropped from arbitrary GLBs.
    if gltf.meshes.len() != 1 {
        error!(
            "Naturmodell {} verletzt den gebackenen Ground-Mesh-Vertrag",
            model.path
        );
        entry.failed = true;
        return None;
    }
    let mesh = gltf_meshes.get(&gltf.meshes[0])?;
    if mesh.primitives.iter().any(|p| {
        p.material
            .as_ref()
            .and_then(|m| gltf_materials.get(m))
            .is_none()
    }) {
        return None;
    }
    let mut parts = Vec::with_capacity(mesh.primitives.len());
    for primitive in &mesh.primitives {
        let material = gltf_materials
            .get(primitive.material.as_ref().unwrap())
            .unwrap();
        parts.push(PrimitiveView {
            mesh: primitive.mesh.clone(),
            material: materials.add(standard_material_from_gltf_material(material)),
        });
    }
    entry.parts = Some(parts.clone());
    Some(parts)
}

fn reconcile(
    mut commands: Commands,
    mut cache: ResMut<Cache>,
    manifest: Option<Res<NatureManifest>>,
    mut art: ResMut<NatureArt>,
    server: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    gltf_materials: Res<Assets<GltfMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    camera: Query<&Transform, With<MainCamera>>,
    origin: Res<WorldOrigin>,
) {
    let cache = &mut *cache;
    let (Some(manifest), Some(profile), Some(eye)) = (
        manifest,
        cache.profile.as_ref(),
        camera.iter().next().map(|t| origin.absolute(t.translation)),
    ) else {
        return;
    };
    let shown: BTreeSet<_> = cache
        .groups
        .values()
        .flat_map(|g| g.children.keys().copied())
        .collect();
    // Range/Hysteresis are presentation only. Exact same candidate exists on
    // a guest even when that camera is too far to draw its small blades.
    let mut candidates = Vec::new();
    for (&hex, field) in &cache.fields {
        if !cache.nearby.contains(&hex) {
            continue;
        }
        for record in field.records.values() {
            let g = &record.growth;
            if !g.visible(&profile.strata.bewuchs, &cache.zones)
                || blocked_by_supply(g, &cache.zones, profile)
            {
                continue;
            }
            let current = shown.contains(&g.candidate.id);
            let distance_sq = g.ground_pos.distance_squared(eye);
            let range = if g.kind.upright() {
                UPRIGHT_DRAW_M
            } else {
                COVER_DRAW_M
            } * if current { DRAW_HYSTERESIS } else { 1. };
            if distance_sq > range * range {
                continue;
            }
            candidates.push((distance_sq * if current { 0.85 } else { 1. }, record));
        }
    }
    candidates.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then(a.1.growth.candidate.id.cmp(&b.1.growth.candidate.id))
    });
    let mut desired: BTreeMap<GrowthGroup, BTreeMap<CandidateId, CandidateView>> = BTreeMap::new();
    for (_, r) in candidates.into_iter().take(MAX_VISIBLE) {
        desired
            .entry(r.growth.candidate.group)
            .or_default()
            .insert(r.growth.candidate.id, r.clone());
    }
    // Despawn invalid/distant groups immediately; no last frame floating
    // crowns after snapshot reset and no stale plant over newly placed object.
    cache.groups.retain(|group, g| {
        if let Some(next) = desired.get(group) {
            g.children.retain(|id, old| {
                if next.get(id) == Some(&old.record) {
                    true
                } else {
                    commands.entity(old.entity).try_despawn();
                    false
                }
            });
            true
        } else {
            commands.entity(g.root).try_despawn();
            false
        }
    });
    let mut spawned = 0;
    for (group, records) in desired {
        if spawned >= SPAWNS_PER_FRAME {
            break;
        }
        let root = cache.groups.entry(group).or_insert_with(|| {
            let anchor = records.values().next().unwrap().growth.ground_pos;
            let entity = commands
                .spawn((
                    NatureGroup,
                    Name::new("Naturgruppe"),
                    AbsolutePosition(anchor),
                    Transform::from_translation(render_translation(anchor, origin.0)),
                    Visibility::Inherited,
                ))
                .id();
            GroupView {
                root: entity,
                anchor,
                children: BTreeMap::new(),
            }
        });
        for (id, record) in records {
            if spawned >= SPAWNS_PER_FRAME {
                break;
            }
            if root.children.contains_key(&id) {
                continue;
            }
            let Some(model) = manifest.by_key(&record.key) else {
                continue;
            };
            let Some(parts) = ensure_art(
                &mut art,
                model,
                &server,
                &gltfs,
                &gltf_meshes,
                &gltf_materials,
                &mut materials,
            ) else {
                continue;
            };
            let child = commands
                .spawn((
                    NatureVisual,
                    Name::new(record.key.clone()),
                    ChildOf(root.root),
                    candidate_transform(&record.growth, root.anchor),
                    Visibility::Inherited,
                ))
                .id();
            for p in parts {
                commands.spawn((
                    ChildOf(child),
                    Mesh3d(p.mesh),
                    MeshMaterial3d(p.material),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                ));
            }
            root.children.insert(
                id,
                Shown {
                    entity: child,
                    record,
                },
            );
            spawned += 1;
        }
    }
}

fn report_stats(
    cache: Res<Cache>,
    art: Res<NatureArt>,
    mut current: ResMut<NatureViewStats>,
    mut frames: Local<u32>,
) {
    let mut stats = NatureViewStats {
        cached_fields: cache.fields.len(),
        queued_fields: cache.pending.len(),
        job_in_progress: cache.job.is_some(),
        groups: cache
            .groups
            .values()
            .filter(|g| !g.children.is_empty())
            .count(),
        assets_ready: art.by_path.values().filter(|a| a.parts.is_some()).count(),
        ..default()
    };
    for field in cache.fields.values() {
        for r in field.records.values() {
            if r.growth.stage == GrowthStage::Released {
                stats.released_candidates += 1;
                stats.released_biome_counts[r.biome.index()] += 1;
            } else {
                stats.tint_candidates += 1;
            }
        }
    }
    for g in cache.groups.values() {
        for r in g.children.values() {
            stats.spawned_instances += 1;
            stats.spawned_biome_counts[r.record.biome.index()] += 1;
        }
    }
    if *current != stats {
        *current = stats;
    }
    *frames = frames.wrapping_add(1);
    if *frames % 120 == 0 && std::env::var("EISPLANET_NATURE_REVIEW").is_ok_and(|s| s == "1") {
        println!("NATURE {current:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::super::regrowth::GrowthKind;
    use super::*;
    #[test]
    fn plant_transform_preserves_body_ground_anchor_and_surface_normal_after_origin_shift() {
        let g = ReleasedGrowth {
            candidate: Candidate {
                id: CandidateId {
                    face: 3,
                    x: 7,
                    y: 8,
                },
                hex: HexId(2),
                group: GrowthGroup {
                    hex: HexId(2),
                    face: 3,
                    x: 0,
                    y: 1,
                },
                direction: DVec3::X,
                selector: 42,
            },
            kind: GrowthKind::Tree,
            stage: GrowthStage::Released,
            ground_pos: DVec3::new(2001., 2., -3.),
            normal: DVec3::new(1., 0.12, 0.04).normalize(),
            yaw_rad: 1.8,
            scale: 1.1,
            clearance_radius_m: 2.,
        };
        let anchor = DVec3::new(2000., 0., 0.);
        let t = candidate_transform(&g, anchor);
        assert!(anchor + t.translation.as_dvec3() == g.ground_pos);
        assert!((t.rotation * Vec3::Y).as_dvec3().distance(g.normal) < 1e-6);
        for origin in [DVec3::ZERO, DVec3::new(1980., 20., 30.)] {
            let reconstructed =
                origin + render_translation(anchor, origin).as_dvec3() + t.translation.as_dvec3();
            assert!(reconstructed.distance(g.ground_pos) < 1e-6);
        }
    }
    #[test]
    fn streaming_fields_only_nearby_on_round_default_radius() {
        let g = PlanetGrid::new(2000., 10000.);
        let near = nearby_fields(&g, DVec3::Z, 600.);
        assert!(near.contains(&g.hex_at(DVec3::Z)));
        assert!(!near.contains(&g.hex_at(DVec3::NEG_Z)));
        assert!(near.len() < g.len() / 8);
    }
}

#[cfg(test)]
#[path = "e107_nature_regression.rs"]
mod e107_nature_regression;
