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
    streaming::{
        LiveStreamPlan, Request, StreamKind, StreamLimits, StreamQueue, Ticket, WorkKey,
        live_view_demands,
    },
    volume_round::VolumeRound,
};
use crate::{
    balancing::{Balancing, strata::WorldProfile},
    game::home_base::HomeBase,
    session::{
        GameState, LocalPlayer, Players, SnapshotEpoch,
        types::{BuildKind, HexId, PlayerId},
    },
    supply::placement::{Buildings, great_circle, surface_distance},
    vehicles::fleet::Fleet,
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin, render_translation},
};
#[path = "nature_masks.rs"]
pub(super) mod nature_masks;
#[path = "nature_trunk_detail.rs"]
mod nature_trunk_detail;
use bevy::{
    gltf::{Gltf, GltfMaterial, GltfMesh, GltfNode},
    math::DVec3,
    pbr::gltf::standard_material_from_gltf_material,
    prelude::*,
};
use nature_trunk_detail::{BarkKind, DetailMaps, MapState, detailed_mesh};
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
    pub id: CandidateId,
    pub ground_normal: DVec3,
    pub yaw_rad: f64,
    pub footprint_radius_m: f64,
    pub model_height_m: f64,
    pub direction: DVec3,
    pub ground_pos: DVec3,
    pub clearance_radius_m: f64,
    pub biome: Biome,
    pub kind: super::regrowth::GrowthKind,
    /// Immutable actual selected GLB projection slot; None is fail-closed.
    pub mask_slot: Option<u8>,
    pub stage: GrowthStage,
}
impl NatureTint {
    fn from_record(r: &CandidateView, manifest: &NatureManifest) -> Self {
        let g = &r.growth;
        let m = manifest.variant(g.kind.index(), r.biome, g.candidate.selector);
        debug_assert_eq!(m.key, r.key);
        Self {
            id: g.candidate.id,
            ground_normal: g.normal,
            yaw_rad: g.yaw_rad,
            footprint_radius_m: m.footprint_radius_m * g.scale,
            model_height_m: m.height_m * g.scale,
            direction: g.candidate.direction,
            ground_pos: g.ground_pos,
            clearance_radius_m: g.clearance_radius_m,
            biome: r.biome,
            kind: g.kind,
            mask_slot: nature_masks::model_slot(m),
            stage: g.stage,
        }
    }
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
    // Cursor into immutable candidates from a superseded live sweep. Keep
    // per-field progress across fair local/peer admission rather than
    // starving both under simultaneous continuous actual heating.
    resume_cursor: Option<usize>,
}
struct FieldJob {
    hex: HexId,
    ticket: Ticket,
    // Candidate IDs are immutable for this frozen seed. If a revision
    // arrives during a bounded live sweep, admit a fresh token and finish
    // this cursor before a full follow-up pass, avoiding starvation under
    // continuous actual heating. No older batch is evaluated after cancel.
    rerun: bool,
    candidates: Vec<Candidate>,
    cursor: usize,
}
struct Shown {
    entity: Entity,
    record: CandidateView,
    lod: u8,
    parts: Vec<Entity>,
}
struct GroupView {
    root: Entity,
    anchor: DVec3,
    children: BTreeMap<CandidateId, Shown>,
}
impl GroupView {
    fn insert_shown(&mut self, id: CandidateId, shown: Shown, counts: &mut NatureViewStats) {
        debug_assert!(!self.children.contains_key(&id));
        if self.children.is_empty() {
            counts.groups += 1;
        }
        counts.add_instance(&shown.record);
        self.children.insert(id, shown);
    }
}

/// The selected IDs point back into the authoritative evaluated records;
/// names/model data are copied only for a newly spawned instance.
type Desired = BTreeMap<GrowthGroup, BTreeMap<CandidateId, HexId>>;
struct PendingGroup {
    anchor: DVec3,
    records: BTreeMap<CandidateId, HexId>,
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
    stream: LiveStreamPlan,
    queue: StreamQueue,
    revisions: BTreeMap<HexId, u64>,
    groups: BTreeMap<GrowthGroup, GroupView>,
    zones: ExclusionZones,
    protected_gap: Option<f64>,
    discovery_world: Option<u64>,
    warned: BTreeSet<HexId>,
    selection_eye: Option<DVec3>,
    selection_dirty: bool,
    pending_spawn: BTreeMap<GrowthGroup, PendingGroup>,
    counts: NatureViewStats,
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
    detail_maps: DetailMaps,
    ready: usize,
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
impl NatureViewStats {
    fn add_record(&mut self, r: &CandidateView) {
        if r.growth.stage == GrowthStage::Released {
            self.released_candidates += 1;
            self.released_biome_counts[r.biome.index()] += 1;
        } else {
            self.tint_candidates += 1;
        }
    }
    fn remove_record(&mut self, r: &CandidateView) {
        if r.growth.stage == GrowthStage::Released {
            self.released_candidates -= 1;
            self.released_biome_counts[r.biome.index()] -= 1;
        } else {
            self.tint_candidates -= 1;
        }
    }
    fn add_instance(&mut self, r: &CandidateView) {
        self.spawned_instances += 1;
        self.spawned_biome_counts[r.biome.index()] += 1;
    }
    fn remove_instance(&mut self, r: &CandidateView) {
        self.spawned_instances -= 1;
        self.spawned_biome_counts[r.biome.index()] -= 1;
    }
}
impl FieldView {
    /// A dirty terrain notification alone need not change a candidate. Only
    /// an actual changed release/tint/anchor/model invalidates selection.
    fn update_record(
        &mut self,
        id: CandidateId,
        next: Option<CandidateView>,
        counts: &mut NatureViewStats,
    ) -> bool {
        if self.records.get(&id) == next.as_ref() {
            return false;
        }
        if let Some(old) = self.records.remove(&id) {
            counts.remove_record(&old);
        }
        if let Some(next) = next {
            counts.add_record(&next);
            self.records.insert(id, next);
        }
        true
    }
}
impl Cache {
    fn note_requested(&mut self, id: HexId) {
        if self.nearby.contains(&id) {
            let revision = self.revisions.entry(id).or_default();
            // Every real dirty footprint/zone notification supersedes the
            // previous admission. Saturation is practically unreachable and
            // never wraps stale tokens into a new revision.
            *revision = revision.saturating_add(1);
            self.pending.insert(id);
        }
    }
    fn stream_requests(&self) -> Vec<Request> {
        self.pending
            .iter()
            .copied()
            .chain(self.job.iter().map(|j| j.hex))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|field| Request {
                key: WorkKey {
                    kind: StreamKind::Nature,
                    field,
                },
                source_revision: self.revisions.get(&field).copied().unwrap_or(0),
            })
            .collect()
    }
    fn evict_field(&mut self, id: HexId) {
        if let Some(field) = self.fields.remove(&id) {
            self.selection_dirty |= !field.records.is_empty();
            for record in field.records.values() {
                self.counts.remove_record(record);
            }
        }
    }
    fn set_actors(&mut self, players: Vec<ActorZone>, vehicles: Vec<ActorZone>) {
        // Simulation resources may be written or replicated every tick even
        // at rest. Only the exact exclusion geometry affects selection.
        fn same(a: &[ActorZone], b: &[ActorZone]) -> bool {
            a.len() == b.len()
                && a.iter()
                    .zip(b)
                    .all(|(a, b)| a.position == b.position && a.radius_m == b.radius_m)
        }
        if !same(&self.zones.players, &players) || !same(&self.zones.vehicles, &vehicles) {
            self.zones.players = players;
            self.zones.vehicles = vehicles;
            self.selection_dirty = true;
        }
    }
    fn stats(&self, assets_ready: usize) -> NatureViewStats {
        NatureViewStats {
            cached_fields: self.fields.len(),
            queued_fields: self.pending.len(),
            job_in_progress: self.job.is_some(),
            assets_ready,
            ..self.counts.clone()
        }
    }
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
                    .after(super::strategy_camera_runtime::StrategyCameraSet)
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

pub(crate) fn build_protected(
    buildings: &Buildings,
    values: &Balancing,
    radius_m: f64,
) -> Vec<ExclusionZone> {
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
            cache.note_requested(id);
        }
    }
}
fn view_candidate(
    volume: &VolumeRound,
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
    let Some(growth) = evaluator.evaluate_for_view(c, info, zones)? else {
        return Ok(None);
    };
    if growth.stage == GrowthStage::Released || growth.kind.upright() {
        // Ask E108 about the underlying exposed bed (not the ice top).
        // Pure eligibility probe: no water surface or depth cell is created.
        // Never suggest a terrestrial tree under ice that will become a lake.
        let ground = sample.ground_radius_m;
        let surface = super::volume_round::VolumeSurfaceSample {
            ground_radius_m: ground,
            outer_radius_m: ground,
            remaining_m: 0.,
            removed_m: 0.,
            material: None,
            normal: growth.normal,
        };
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

// Preserve the established 500m/575m actual model visibility contract.
// This is candidate evaluation/retention, not a new Draw/LOD policy.
fn nature_stream_limits() -> StreamLimits {
    StreamLimits {
        in_flight_jobs: 1,
        starts_per_frame: 1,
        admission_ms: CANDIDATE_SLICE.as_secs_f64() * 1000.,
        ..Default::default()
    }
}
fn install_nature_demand(
    cache: &mut Cache,
    tints: &mut NatureTints,
    volume: &VolumeRound,
    nearby: BTreeSet<HexId>,
) {
    cache.nearby = nearby;
    cache.pending.retain(|h| cache.nearby.contains(h));
    cache.revisions.retain(|h, _| cache.nearby.contains(h));
    cache.warned.retain(|h| cache.nearby.contains(h));
    // Only the rebuildable field cache/marker buffers are released. Existing
    // selection handles/mesh groups retire via reconcile's normal path.
    let evicted = cache
        .fields
        .keys()
        .filter(|h| !cache.nearby.contains(h))
        .copied()
        .collect::<Vec<_>>();
    for h in evicted {
        cache.evict_field(h);
        tints.fields.remove(&h);
    }
    for &h in &cache.nearby {
        if volume.excavation.field(h).is_some()
            && cache.fields.get(&h).is_none_or(|f| !f.completed)
            && cache.job.as_ref().is_none_or(|j| j.hex != h)
        {
            cache.pending.insert(h);
        }
    }
}

/// The existing single FieldJob is the consumer, not a duplicate queue of
/// generated candidates. `reconcile` receives current measured admission
/// time, epoch, actual field revisions and finite retained demand every frame.
fn admit_nature_job(
    cache: &mut Cache,
    grid: &PlanetGrid,
    direction: DVec3,
    epoch: u64,
    spent_ms: f64,
) {
    if cache.pending.is_empty() && cache.job.is_none() && cache.queue.in_flight() == 0 {
        return;
    }
    let requests = cache.stream_requests();
    let Some(plan) = cache.stream.get() else {
        return;
    };
    let Ok(admission) = cache.queue.reconcile(epoch, plan, requests, spent_ms) else {
        return;
    };
    if cache
        .job
        .as_ref()
        .is_some_and(|j| admission.cancel.contains(&j.ticket))
    {
        let old = cache.job.take().unwrap();
        if cache.nearby.contains(&old.hex) {
            cache.pending.insert(old.hex);
            let field = cache.fields.entry(old.hex).or_default();
            // Old evaluated records were produced directly from the live
            // source in prior frames. Only immutable IDs and index survive
            // cancellation; the next token evaluates at the new revision.
            field.candidates = Some(old.candidates);
            field.resume_cursor = Some(old.cursor);
            field.completed = false;
        }
    }
    if let Some(ticket) = admission.start.first().copied() {
        let h = ticket.request.key.field;
        debug_assert!(cache.job.is_none());
        cache.pending.remove(&h);
        let resume = cache
            .fields
            .get_mut(&h)
            .and_then(|f| f.resume_cursor.take());
        let generated = cache
            .fields
            .get(&h)
            .and_then(|f| f.candidates.clone())
            .map(Ok)
            .unwrap_or_else(|| cache.sampler.as_ref().unwrap().candidates(grid, h));
        match generated {
            Ok(mut candidates) => {
                let field = cache.fields.entry(h).or_default();
                field.candidates = Some(candidates.clone());
                field.completed = false;
                if resume.is_none() {
                    candidates.sort_by(|a, b| {
                        a.direction
                            .distance_squared(direction)
                            .total_cmp(&b.direction.distance_squared(direction))
                            .then(a.id.cmp(&b.id))
                    });
                }
                let cursor = resume.unwrap_or(0).min(candidates.len());
                cache.job = Some(FieldJob {
                    hex: h,
                    ticket,
                    rerun: cursor > 0,
                    candidates,
                    cursor,
                });
            }
            Err(e) => {
                cache
                    .queue
                    .complete(ticket, epoch, ticket.request.source_revision);
                if cache.warned.insert(h) {
                    error!("Bewuchs Feld {:?}: {e}", h);
                }
            }
        }
    }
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
    (discoveries, strategy): (
        Option<Res<super::discoveries::DiscoveryLayout>>,
        Option<Res<super::strategy_camera_runtime::StrategyCameraRuntime>>,
    ),
    values: Res<Balancing>,
    epoch: Option<Res<SnapshotEpoch>>,
    camera: Query<&Transform, With<MainCamera>>,
    origin: Res<WorldOrigin>,
    local: Option<Res<LocalPlayer>>,
) {
    let refresh_start = Instant::now();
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
    }
    let Some(eye) = camera.iter().next().map(|t| origin.absolute(t.translation)) else {
        return;
    };
    let direction = eye.normalize_or(DVec3::Y);
    let stream_epoch = epoch.unwrap_or(0);
    let views = super::streaming::live_view_demands_with_strategy(
        eye,
        local.as_deref().map_or(PlayerId::HOST, |p| p.0),
        players.as_deref(),
        fleet.as_deref(),
        120.,
        stream_epoch,
        strategy.as_deref(),
    );
    let demand_changed = cache
        .stream
        .refresh(&grid, stream_epoch, &views, nature_stream_limits());
    if cache.stream.get().is_none() {
        return;
    }
    if demand_changed {
        let nearby = cache
            .stream
            .get()
            .unwrap()
            .keep_order(StreamKind::Nature)
            .iter()
            .copied()
            .collect::<BTreeSet<_>>();
        install_nature_demand(cache, &mut tints, volume, nearby);
    }
    for h in std::mem::take(&mut volume.regrowth_dirty_fields) {
        note_field(cache, volume, &grid, h);
    }
    // Static protected areas only rebuild when their input could change.
    // Replicated identical buildings must not restart the candidate jobs.
    let gap = values.versorgung.bauabstand_m;
    let discovery_world = discoveries
        .as_ref()
        .filter(|l| l.same_world(volume, &grid))
        .map(|l| l.world);
    if cache.protected_gap != Some(gap)
        || cache.discovery_world != discovery_world
        || buildings.as_ref().is_some_and(|b| b.is_changed())
        || (buildings.is_none() && discovery_world.is_none() && !cache.zones.protected.is_empty())
    {
        let mut next = buildings
            .as_deref()
            .map_or_else(Vec::new, |b| build_protected(b, &values, grid.radius()));
        if let Some(layout) = discoveries
            .as_ref()
            .filter(|l| Some(l.world) == discovery_world)
        {
            next.extend(layout.nature_exclusions());
        }
        cache.protected_gap = Some(gap);
        cache.discovery_world = discovery_world;
        let old = &cache.zones.protected;
        if old.len() != next.len()
            || !old
                .iter()
                .zip(&next)
                .all(|(a, b)| a.direction == b.direction && a.radius_m == b.radius_m)
        {
            cache.zones.protected = next;
            cache.selection_dirty = true;
            let affected = cache.fields.keys().copied().collect::<Vec<_>>();
            for h in affected {
                cache.note_requested(h);
            }
        }
    }
    let players = players.as_deref().map_or_else(Vec::new, |p| {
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
    let vehicles = fleet.as_deref().map_or_else(Vec::new, |f| {
        f.all
            .values()
            .map(|v| ActorZone {
                position: v.pos,
                radius_m: v.kind.hull_radius_m(),
            })
            .collect()
    });

    cache.set_actors(players, vehicles);

    admit_nature_job(
        cache,
        &grid,
        direction,
        stream_epoch,
        refresh_start.elapsed().as_secs_f64() * 1000.,
    );
    if refresh_start.elapsed() >= CANDIDATE_SLICE {
        return;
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
    let mut processed = 0;
    let mut changed = false;
    for &candidate in &job.candidates[job.cursor..end] {
        let next = match view_candidate(
            volume,
            cache.biome.as_ref().unwrap(),
            &manifest,
            &mut evaluator,
            candidate,
            &cache.zones,
        ) {
            Ok(next) => next,
            Err(e) => {
                if cache.warned.insert(job.hex) {
                    error!("Bewuchs Feld {:?}: {e}", job.hex);
                }
                None
            }
        };
        changed |= field.update_record(candidate.id, next, &mut cache.counts);
        processed += 1;
        if refresh_start.elapsed() >= CANDIDATE_SLICE {
            break;
        }
    }
    job.cursor += processed;
    // Publish tint changes only from actual changed records, never merely
    // because a heat/residual packet touched the same field again.
    if changed {
        cache.selection_dirty = true;
        let tint_values: Vec<_> = field
            .records
            .values()
            .map(|r| NatureTint::from_record(r, &manifest))
            .collect();
        if tint_values.is_empty() {
            if tints.fields.contains_key(&job.hex) {
                tints.fields.remove(&job.hex);
            }
        } else if tints.fields.get(&job.hex) != Some(&tint_values) {
            tints.fields.insert(job.hex, tint_values);
        }
    }
    if job.cursor == job.candidates.len() {
        let h = job.hex;
        let revision = cache.revisions.get(&h).copied().unwrap_or(0);
        let accepted = cache.queue.complete(job.ticket, stream_epoch, revision);
        field.completed = accepted && !job.rerun;
        if !field.completed && cache.nearby.contains(&h) {
            cache.pending.insert(h);
        }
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
    path: &str,
    server: &AssetServer,
    gltfs: &Assets<Gltf>,
    gltf_meshes: &Assets<GltfMesh>,
    gltf_nodes: &Assets<GltfNode>,
    gltf_materials: &Assets<GltfMaterial>,
    render_meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> Option<Vec<PrimitiveView>> {
    // A pending model may take several frames to finish loading. Do not
    // clone its path on each retry; the key is owned only on first request.
    if !art.by_path.contains_key(path) {
        art.by_path.insert(
            path.to_owned(),
            Art {
                gltf: server.load(path.to_owned()),
                parts: None,
                failed: false,
            },
        );
    }
    let entry = art.by_path.get_mut(path).unwrap();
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
    // All approved Cozy meshes are authored in baked metre-space, exactly one
    // node per mesh; reject unknown transformed/instanced geometry instead of
    // silently losing node transforms. Multiple identity meshes are supported.
    let mut node_meshes = BTreeSet::new();
    for handle in &gltf.nodes {
        let node = gltf_nodes.get(handle)?;
        if node.transform != Transform::IDENTITY
            || node
                .mesh
                .as_ref()
                .is_some_and(|m| !node_meshes.insert(m.id()))
        {
            error!("Naturmodell {path} verletzt den gebackenen Ground-Mesh-Vertrag");
            entry.failed = true;
            return None;
        }
    }
    if node_meshes.len() != gltf.meshes.len() || gltf.meshes.is_empty() {
        error!("Naturmodell {path} hat nicht verwendete oder fehlende Meshes");
        entry.failed = true;
        return None;
    }
    let kind = BarkKind::for_path(path);
    let detail = match kind.map(|kind| art.detail_maps.resolve(server, kind)) {
        Some(MapState::Ready(handle)) => Some(handle),
        Some(MapState::Waiting) => return None,
        Some(MapState::Unavailable) => {
            warn!("COZY_NATURE_BARK_DETAIL {path} map unavailable; original material retained");
            None
        }
        None => None,
    };
    let mut parts = Vec::new();
    let mut detail_count = 0;
    for handle in &gltf.meshes {
        let mesh = gltf_meshes.get(handle)?;
        if mesh.primitives.iter().any(|p| {
            p.material
                .as_ref()
                .and_then(|m| gltf_materials.get(m))
                .is_none()
        }) {
            return None;
        }
        for primitive in &mesh.primitives {
            let material_handle = primitive.material.as_ref().unwrap();
            let material = gltf_materials.get(material_handle).unwrap();
            let mut standard = standard_material_from_gltf_material(material);
            let mut render_mesh = primitive.mesh.clone();
            // Exactly named original bark materials, never foliage; a future
            // authored texture/UV pipeline wins over this interim detail.
            let is_bark = kind.is_some_and(|kind| {
                gltf.named_materials
                    .iter()
                    .any(|(name, handle)| handle.id() == material_handle.id() && kind.accepts(name))
            });
            if is_bark
                && standard.normal_map_texture.is_none()
                && standard.base_color_texture.is_none()
            {
                if let Some(texture) = detail.as_ref() {
                    if let Some(mesh) = render_meshes.get(&primitive.mesh).and_then(detailed_mesh) {
                        render_mesh = render_meshes.add(mesh);
                        standard.normal_map_texture = Some(texture.clone());
                        detail_count += 1;
                    } else {
                        warn!(
                            "COZY_NATURE_BARK_DETAIL {path} unavailable mesh UV/tangents; original bark retained"
                        );
                    }
                }
            }
            parts.push(PrimitiveView {
                mesh: render_mesh,
                material: materials.add(standard),
            });
        }
    }
    if kind.is_some() {
        info!(
            "COZY_NATURE_BARK_DETAIL {path} normal_mapped={detail_count} total={}",
            parts.len()
        );
    }
    entry.parts = Some(parts.clone());
    art.ready += 1;
    Some(parts)
}

/// Visual-only distance tiers, with a 10% hysteresis band. The chosen model
/// key, physical footprint, candidate ID and release data never change.
fn nature_lod(model: &NatureModel, record: &CandidateView, eye: DVec3, previous: Option<u8>) -> u8 {
    if model.lod1_path.is_none() {
        return 0;
    }
    let (near, far) = if record.growth.kind.upright() {
        (35., 110.)
    } else {
        (12., 35.)
    };
    let d = record.growth.ground_pos.distance(eye);
    match previous {
        Some(0) if d <= near * 1.1 => 0,
        Some(1) if d >= near * 0.9 && d <= far * 1.1 => 1,
        Some(2) if d >= far * 0.9 => 2,
        _ if d < near => 0,
        _ if d < far => 1,
        _ => 2,
    }
}

fn spawn_nature_parts(
    commands: &mut Commands,
    parent: Entity,
    parts: Vec<PrimitiveView>,
) -> Vec<Entity> {
    parts
        .into_iter()
        .map(|p| {
            commands
                .spawn((
                    ChildOf(parent),
                    Mesh3d(p.mesh),
                    MeshMaterial3d(p.material),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                ))
                .id()
        })
        .collect()
}

fn select_candidates(cache: &Cache, eye: DVec3) -> Desired {
    let profile = cache.profile.as_ref().expect("active nature profile");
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
            candidates.push((distance_sq * if current { 0.85 } else { 1. }, hex, record));
        }
    }
    candidates.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then(a.2.growth.candidate.id.cmp(&b.2.growth.candidate.id))
    });
    let mut desired = Desired::new();
    for (_, hex, r) in candidates.into_iter().take(MAX_VISIBLE) {
        desired
            .entry(r.growth.candidate.group)
            .or_default()
            .insert(r.growth.candidate.id, hex);
    }
    desired
}

/// Exact body-space eye equality deliberately has no quantization/tolerance.
/// Even sub-meter movement/altitude crossing a hysteresis boundary selects
/// again; rotation in place does not affect the existing spherical ranges.
fn select_if_needed(cache: &mut Cache, eye: DVec3) -> Option<Desired> {
    if cache.selection_eye == Some(eye) && !cache.selection_dirty {
        return None;
    }
    cache.selection_eye = Some(eye);
    cache.selection_dirty = false;
    Some(select_candidates(cache, eye))
}

fn install_selection(cache: &mut Cache, mut desired: Desired, commands: &mut Commands) {
    let Cache {
        groups,
        fields,
        counts,
        pending_spawn,
        selection_dirty,
        ..
    } = cache;
    // Despawn invalid/distant groups immediately. Re-check a replaced shown
    // candidate next time: if its revised art is delayed it loses the previous
    // shown-ID hysteresis exactly as in the original per-frame selection.
    groups.retain(|group, g| {
        let was_visible = !g.children.is_empty();
        if let Some(next) = desired.get(group) {
            g.children.retain(|id, old| {
                let same = next
                    .get(id)
                    .and_then(|hex| fields.get(hex))
                    .and_then(|f| f.records.get(id))
                    == Some(&old.record);
                if !same {
                    *selection_dirty |= next.contains_key(id);
                    counts.remove_instance(&old.record);
                    commands.entity(old.entity).try_despawn();
                }
                same
            });
            if was_visible && g.children.is_empty() {
                counts.groups -= 1;
            }
            true
        } else {
            for old in g.children.values() {
                counts.remove_instance(&old.record);
            }
            if was_visible {
                counts.groups -= 1;
            }
            commands.entity(g.root).try_despawn();
            false
        }
    });
    pending_spawn.clear();
    for (group, records) in &mut desired {
        let (&first, &hex) = records.first_key_value().expect("nonempty desired group");
        let anchor = fields[&hex].records[&first].growth.ground_pos;
        if let Some(shown) = groups.get(group) {
            records.retain(|id, _| !shown.children.contains_key(id));
        }
        if !records.is_empty() {
            pending_spawn.insert(
                *group,
                PendingGroup {
                    anchor,
                    records: std::mem::take(records),
                },
            );
        }
    }
}

fn reconcile(
    mut commands: Commands,
    mut cache: ResMut<Cache>,
    manifest: Option<Res<NatureManifest>>,
    mut art: ResMut<NatureArt>,
    server: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    gltf_nodes: Res<Assets<GltfNode>>,
    gltf_materials: Res<Assets<GltfMaterial>>,
    mut render_meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    camera: Query<&Transform, With<MainCamera>>,
    origin: Res<WorldOrigin>,
) {
    let cache = &mut *cache;
    let (Some(manifest), Some(eye)) = (
        manifest,
        camera.iter().next().map(|t| origin.absolute(t.translation)),
    ) else {
        return;
    };
    if cache.profile.is_none() {
        return;
    }
    if let Some(desired) = select_if_needed(cache, eye) {
        install_selection(cache, desired, &mut commands);
    }
    // Keep an already visible object until its target LOD has loaded. Only
    // bounded changes are installed per frame, no physical simulation touched.
    let mut swapped = 0;
    for group in cache.groups.values_mut() {
        for shown in group.children.values_mut() {
            if swapped >= SPAWNS_PER_FRAME {
                break;
            }
            let Some(model) = manifest.by_key(&shown.record.key) else {
                continue;
            };
            let lod = nature_lod(model, &shown.record, eye, Some(shown.lod));
            if lod == shown.lod {
                continue;
            }
            let Some(parts) = ensure_art(
                &mut art,
                model.path_for_lod(lod),
                &server,
                &gltfs,
                &gltf_meshes,
                &gltf_nodes,
                &gltf_materials,
                &mut render_meshes,
                &mut materials,
            ) else {
                continue;
            };
            for part in shown.parts.drain(..) {
                commands.entity(part).try_despawn();
            }
            shown.parts = spawn_nature_parts(&mut commands, shown.entity, parts);
            shown.lod = lod;
            swapped += 1;
        }
        if swapped >= SPAWNS_PER_FRAME {
            break;
        }
    }
    if cache.pending_spawn.is_empty() {
        return;
    }
    // Revisit only unspawned selected IDs while asynchronous GLB dependencies
    // load. A successfully spawned ID is removed from this queue. Boosting
    // only already selected IDs cannot change the top-MAX_VISIBLE membership
    // at a fixed eye/zones/records, so don't re-sort for a successful spawn.
    let Cache {
        groups,
        fields,
        counts,
        pending_spawn,
        ..
    } = cache;
    let mut spawned = 0;
    pending_spawn.retain(|group, pending| {
        if spawned >= SPAWNS_PER_FRAME {
            return true;
        }
        let root = groups.entry(*group).or_insert_with(|| {
            let anchor = pending.anchor;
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
        pending.records.retain(|id, hex| {
            if spawned >= SPAWNS_PER_FRAME {
                return true;
            }
            let record = &fields[&*hex].records[id];
            let Some(model) = manifest.by_key(&record.key) else {
                return true;
            };
            let lod = nature_lod(model, record, eye, None);
            let Some(parts) = ensure_art(
                &mut art,
                model.path_for_lod(lod),
                &server,
                &gltfs,
                &gltf_meshes,
                &gltf_nodes,
                &gltf_materials,
                &mut render_meshes,
                &mut materials,
            ) else {
                return true;
            };
            let child = commands
                .spawn((
                    NatureVisual,
                    crate::models::instances::InstanceSite::nature(*id, *hex),
                    Name::new(record.key.clone()),
                    ChildOf(root.root),
                    candidate_transform(&record.growth, root.anchor),
                    Visibility::Inherited,
                ))
                .id();
            let parts = spawn_nature_parts(&mut commands, child, parts);
            root.insert_shown(
                *id,
                Shown {
                    entity: child,
                    record: record.clone(),
                    lod,
                    parts,
                },
                counts,
            );
            spawned += 1;
            false
        });
        !pending.records.is_empty()
    });
}

fn report_stats(
    cache: Res<Cache>,
    art: Res<NatureArt>,
    mut current: ResMut<NatureViewStats>,
    mut frames: Local<u32>,
) {
    let stats = cache.stats(art.ready);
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
    // E230: retain the old exhaustive selection as an independent test
    // oracle, including shown-ID hysteresis and deterministic tie-breaks.
    fn full_selection(cache: &Cache, eye: DVec3) -> Desired {
        let profile = cache.profile.as_ref().unwrap();
        let shown: BTreeSet<_> = cache
            .groups
            .values()
            .flat_map(|g| g.children.keys().copied())
            .collect();
        let mut candidates = Vec::new();
        for (hex, field) in &cache.fields {
            if !cache.nearby.contains(hex) {
                continue;
            }
            for r in field.records.values() {
                let g = &r.growth;
                if !g.visible(&profile.strata.bewuchs, &cache.zones)
                    || blocked_by_supply(g, &cache.zones, profile)
                {
                    continue;
                }
                let current = shown.contains(&g.candidate.id);
                let range = (if g.kind.upright() {
                    UPRIGHT_DRAW_M
                } else {
                    COVER_DRAW_M
                }) * if current { DRAW_HYSTERESIS } else { 1. };
                let dist = g.ground_pos.distance_squared(eye);
                if dist <= range * range {
                    candidates.push((
                        dist * if current { 0.85 } else { 1. },
                        r.growth.candidate.id,
                        g.candidate.group,
                        *hex,
                    ));
                }
            }
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut out = Desired::new();
        for (_, id, group, hex) in candidates.into_iter().take(MAX_VISIBLE) {
            out.entry(group).or_default().insert(id, hex);
        }
        out
    }
    fn full_counts(cache: &Cache) -> NatureViewStats {
        let mut out = NatureViewStats {
            cached_fields: cache.fields.len(),
            queued_fields: cache.pending.len(),
            job_in_progress: cache.job.is_some(),
            groups: cache
                .groups
                .values()
                .filter(|g| !g.children.is_empty())
                .count(),
            ..default()
        };
        for f in cache.fields.values() {
            for r in f.records.values() {
                match r.growth.stage {
                    GrowthStage::Released => {
                        out.released_candidates += 1;
                        out.released_biome_counts[r.biome.index()] += 1;
                    }
                    GrowthStage::Tint => out.tint_candidates += 1,
                }
            }
        }
        for g in cache.groups.values() {
            for shown in g.children.values() {
                out.spawned_instances += 1;
                out.spawned_biome_counts[shown.record.biome.index()] += 1;
            }
        }
        out
    }
    fn profile() -> (Balancing, WorldProfile) {
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(crate::balancing::strata::WorldSeed(42), &values.welt)
            .unwrap();
        (values, profile)
    }
    #[test]
    fn e227_r30b_real_seed_candidates_keep_exact_original_mask_slot() {
        // Both actual R30b native source IDs, not generated test-only trees.
        let (values, profile) = profile();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let volume = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
        let sampler = RegrowthSampler::new(
            profile.seed.decoration(),
            grid.radius(),
            profile.strata.bewuchs.clone(),
        )
        .unwrap();
        let evaluator = RegrowthEvaluator::new(&grid, &volume, Some(&home), &sampler);
        let manifest =
            NatureManifest::parse(include_str!("../../assets/nature/manifest.toml")).unwrap();
        for (hex, x, y, biome, key, slot, expected_kind, archived_h, archived_rest) in [
            (
                HexId(899),
                1030,
                822,
                Biome::Conifer,
                "birch_a",
                2,
                GrowthKind::Tree,
                5.024173,
                5.389,
            ),
            (
                HexId(881),
                1032,
                824,
                Biome::Mountain,
                "stone_cluster",
                21,
                GrowthKind::Rock,
                1.895275,
                2.311,
            ),
        ] {
            let id = CandidateId { face: 2, x, y };
            let c = sampler
                .candidates(&grid, hex)
                .unwrap()
                .into_iter()
                .find(|c| c.id == id)
                .unwrap();
            let relief = volume.relief.sample(c.direction).unwrap();
            let weights = volume.biome.weights(&relief);
            let region = weights.choose(c.selector);
            assert_eq!(region, biome);
            let hw = volume.biome.habitat(&weights);
            let variant = |k| manifest.variant(k, region, c.selector);
            let habitat = Habitat {
                weights: hw.kinds,
                density: hw.density,
                clear_radius_m: std::array::from_fn(|i| variant(i).footprint_radius_m),
                heights_m: std::array::from_fn(|i| variant(i).height_m),
            };
            let site = evaluator
                .review_site(c, habitat, &ExclusionZones::default())
                .unwrap()
                .unwrap();
            assert_eq!(site.kind, expected_kind);
            assert!((site.model_height_m - archived_h).abs() < 2e-6);
            let selected = variant(site.kind.index());
            assert_eq!(selected.key, key);
            assert_eq!(nature_masks::model_slot(selected), Some(slot));
            // Actual unedited seeded cover is not eligible. The archived
            // R30b measured residuals are inside exactly the old true cap.
            let cap = site.model_height_m + (site.model_height_m * 0.30).min(0.8);
            assert!(volume.sample(&grid, c.direction).unwrap().remaining_m >= cap);
            assert!(archived_rest > site.model_height_m && archived_rest < cap);
        }
    }
    fn test_record(n: u32, kind: GrowthKind, stage: GrowthStage, offset: f64) -> CandidateView {
        let hex = HexId(2);
        let id = CandidateId {
            face: 3,
            x: n,
            y: 0,
        };
        let ground_pos = DVec3::new(2000., offset, 0.);
        CandidateView {
            growth: ReleasedGrowth {
                candidate: Candidate {
                    id,
                    hex,
                    group: GrowthGroup {
                        hex,
                        face: 3,
                        x: n / 8,
                        y: 0,
                    },
                    direction: ground_pos.normalize(),
                    selector: n as u64,
                },
                kind,
                stage,
                ground_pos,
                normal: ground_pos.normalize(),
                yaw_rad: 0.,
                scale: 1.,
                clearance_radius_m: 0.5,
            },
            biome: Biome::ALL[n as usize % 6],
            key: "test-only-selection-record".into(),
        }
    }
    fn put(cache: &mut Cache, record: CandidateView) {
        let c = record.growth.candidate;
        cache.selection_dirty |= cache.fields.entry(c.hex).or_default().update_record(
            c.id,
            Some(record),
            &mut cache.counts,
        );
    }
    fn take_selection(cache: &mut Cache, eye: DVec3) -> Option<Desired> {
        let selected = select_if_needed(cache, eye);
        if let Some(selected) = selected.as_ref() {
            assert_eq!(*selected, full_selection(cache, eye));
        }
        assert_eq!(cache.stats(0), full_counts(cache));
        selected
    }
    #[test]
    fn e230_stationary_selection_skips_and_matches_full_cap_hysteresis() {
        let (_, profile) = profile();
        let mut cache = Cache {
            profile: Some(profile),
            ..default()
        };
        cache.nearby.insert(HexId(2));
        let eye = DVec3::new(2000., 0., 0.);
        // Synthetic dense cache tests only the renderer selection cap and
        // counters. Actual seeded excavation/release is covered below.
        for i in 0..MAX_VISIBLE as u32 + 10 {
            put(
                &mut cache,
                test_record(i, GrowthKind::Tree, GrowthStage::Released, 20.),
            );
        }
        let selected = take_selection(&mut cache, eye).unwrap();
        assert_eq!(
            selected.values().map(BTreeMap::len).sum::<usize>(),
            MAX_VISIBLE
        );
        assert_eq!(
            selected
                .values()
                .next()
                .unwrap()
                .first_key_value()
                .unwrap()
                .0
                .x,
            0
        );
        assert_eq!(
            selected
                .values()
                .next_back()
                .unwrap()
                .last_key_value()
                .unwrap()
                .0
                .x,
            MAX_VISIBLE as u32 - 1
        );
        for _ in 0..30 {
            cache.set_actors(Vec::new(), Vec::new());
            assert!(take_selection(&mut cache, eye).is_none());
        }
        // Rotation doesn't change body eye. A true eye shift, even sub-meter,
        // is not coarsened. Exact actor changes at fixed camera also reselect.
        assert!(take_selection(&mut cache, eye + DVec3::Y * 0.001).is_some());
        let actor = ActorZone {
            position: eye + DVec3::Y * 20.,
            radius_m: 1.,
        };
        cache.set_actors(vec![actor], vec![]);
        assert!(take_selection(&mut cache, eye).unwrap().is_empty());
        cache.set_actors(vec![actor], vec![]);
        assert!(take_selection(&mut cache, eye).is_none());
        cache.set_actors(vec![], vec![]);
        assert_eq!(take_selection(&mut cache, eye).unwrap(), selected);
        cache.evict_field(HexId(2));
        assert!(take_selection(&mut cache, eye).unwrap().is_empty());
        assert_eq!(cache.stats(0), NatureViewStats::default());
    }
    #[test]
    fn e230_reconcile_pending_ids_and_incremental_counts_follow_lod_and_removal() {
        use bevy::ecs::system::RunSystemOnce;
        let (_, profile) = profile();
        let mut cache = Cache {
            profile: Some(profile),
            ..default()
        };
        cache.nearby.insert(HexId(2));
        // Cover at 99m enters; 105m stays only while actually shown; 116m
        // leaves. A tint of another biome contributes only to tint count.
        let record = test_record(0, GrowthKind::Grass, GrowthStage::Released, 99.);
        let c = record.growth.candidate;
        put(&mut cache, record.clone());
        put(
            &mut cache,
            test_record(1, GrowthKind::Moss, GrowthStage::Tint, 4.),
        );
        let mut w = World::new();
        w.insert_resource(cache);
        fn reconcile_ids(w: &mut World, eye: DVec3) -> bool {
            w.run_system_once(move |mut cache: ResMut<Cache>, mut commands: Commands| {
                if let Some(next) = take_selection(&mut cache, eye) {
                    install_selection(&mut cache, next, &mut commands);
                    assert_eq!(cache.stats(0), full_counts(&cache));
                    true
                } else {
                    false
                }
            })
            .unwrap()
        }
        let eye = DVec3::new(2000., 0., 0.);
        assert!(reconcile_ids(&mut w, eye));
        assert!(
            w.resource::<Cache>().pending_spawn[&c.group]
                .records
                .contains_key(&c.id)
        );
        assert!(!reconcile_ids(&mut w, eye));
        // Simulate only the bookkeeping of one completed asset spawn, not a
        // GLB or renderer success. This is the same counter insertion helper
        // called by reconcile after actual ensure_art in the product.
        let root = w.spawn_empty().id();
        let child = w.spawn(ChildOf(root)).id();
        w.resource_scope(|_, mut cache: Mut<Cache>| {
            let Cache {
                groups,
                counts,
                pending_spawn,
                ..
            } = &mut *cache;
            let mut group = GroupView {
                root,
                anchor: record.growth.ground_pos,
                children: BTreeMap::new(),
            };
            group.insert_shown(
                c.id,
                Shown {
                    entity: child,
                    record: record.clone(),
                    lod: 0,
                    parts: Vec::new(),
                },
                counts,
            );
            groups.insert(c.group, group);
            pending_spawn.remove(&c.group);
        });
        assert!(!reconcile_ids(&mut w, eye));
        assert_eq!(
            w.resource::<Cache>().stats(0),
            full_counts(w.resource::<Cache>())
        );
        assert!(reconcile_ids(&mut w, eye - DVec3::Y * 6.));
        assert!(w.get_entity(child).is_ok());
        assert!(w.resource::<Cache>().pending_spawn.is_empty());
        assert!(reconcile_ids(&mut w, eye - DVec3::Y * 17.));
        assert!(w.get_entity(child).is_err());
        assert!(w.resource::<Cache>().groups.is_empty());
        assert_eq!(w.resource::<Cache>().stats(0).spawned_instances, 0);
        // Enter range again; a still-unloaded ID cannot use shown hysteresis.
        assert!(reconcile_ids(&mut w, eye));
        assert!(reconcile_ids(&mut w, eye - DVec3::Y * 6.));
        assert!(w.resource::<Cache>().pending_spawn.is_empty());
        let mut cache = w.resource_mut::<Cache>();
        let mut next = record.clone();
        next.growth.stage = GrowthStage::Tint;
        put(&mut cache, next);
        assert_eq!(cache.stats(0), full_counts(&cache));
        assert_eq!(cache.stats(0).tint_candidates, 2);
    }
    #[test]
    fn e116_actual_nature_queue_cancels_revisions_and_rebuilds_real_remote_ids() {
        use crate::{
            balancing::strata::ToolFamily,
            economy::ledger::Ledger,
            planet::excavation::VolumeHit,
            session::types::{Cause, HitShape, PlayerPose, SurfaceHit},
            tools::thermal::ThermalHit,
        };
        let (values, profile) = profile();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut v = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
        let h = HexId(899);
        let dir = grid.center(h);
        let r = grid.hex_at(-dir);
        let peer = grid.center(r);
        let mut ledger = Ledger::default();
        for (center, player) in [(dir, PlayerId::HOST), (peer, PlayerId::GUEST)] {
            let thermal = ThermalHit {
                family: ToolFamily::Plasma,
                energy_uj: 1_000_000_000_000,
            };
            assert!(
                v.process(
                    &grid,
                    &values,
                    &mut ledger,
                    &[VolumeHit {
                        surface: SurfaceHit {
                            cause: Cause::Player(player),
                            shape: HitShape::Disc {
                                center,
                                radius_m: 0.03
                            },
                            max_area_m2: None,
                            thermal: Some(thermal)
                        },
                        thermal,
                    }]
                )
                .unwrap()
                .1
                .is_some()
            );
        }
        let before = (
            v.simulation_tick,
            v.removed_m3(),
            ledger.earned,
            v.net_dirty.clone(),
            v.render_dirty.clone(),
            v.regrowth_dirty_fields.clone(),
        );
        let mut cache = Cache {
            profile: Some(profile.clone()),
            epoch: Some(44),
            sampler: Some(
                RegrowthSampler::new(
                    profile.seed.decoration(),
                    grid.radius(),
                    profile.strata.bewuchs.clone(),
                )
                .unwrap(),
            ),
            ..default()
        };
        let mut tints = NatureTints::default();
        let mut players = Players::default();
        let forward = dir.any_orthonormal_vector();
        players.join(
            PlayerId::HOST,
            PlayerPose {
                pos: dir * grid.radius(),
                look: forward,
            },
        );
        players.join(
            PlayerId::GUEST,
            PlayerPose {
                pos: peer * grid.radius(),
                look: -forward,
            },
        );
        let eye = dir * (grid.radius() + 18.);
        let limits = nature_stream_limits();
        let update = |cache: &mut Cache, tints: &mut NatureTints, players: &Players, eye: DVec3| {
            let views = live_view_demands(eye, PlayerId::HOST, Some(players), None, 120.);
            let changed = cache.stream.refresh(&grid, 44, &views, limits);
            if changed {
                let nearby = cache
                    .stream
                    .get()
                    .unwrap()
                    .keep_order(StreamKind::Nature)
                    .iter()
                    .copied()
                    .collect();
                install_nature_demand(cache, tints, &v, nearby);
            }
            assert!(
                cache.nearby.len() <= limits.nature_fields
                    && cache.fields.len() <= limits.nature_fields
                    && cache.pending.len() <= limits.nature_fields
            );
            assert!(cache.queue.in_flight() <= 1);
        };
        update(&mut cache, &mut tints, &players, eye);
        assert!(cache.nearby.contains(&h) && cache.nearby.contains(&r));
        admit_nature_job(&mut cache, &grid, dir, 44, 0.);
        let first = cache.job.as_ref().unwrap().ticket;
        assert_eq!(first.request.key.field, h);
        let ids = cache
            .job
            .as_ref()
            .unwrap()
            .candidates
            .iter()
            .map(|c| c.id)
            .collect::<BTreeSet<_>>();
        assert!(ids.len() > 10);
        // Same confirmed field dirty path as refresh_fields. Old admission
        // must never complete, second peer gets the next real candidate job.
        note_field(&mut cache, &v, &grid, h);
        admit_nature_job(&mut cache, &grid, dir, 44, 0.);
        let second = cache.job.as_ref().unwrap().ticket;
        assert_eq!(second.request.key.field, r);
        assert!(
            !cache
                .queue
                .complete(first, 44, first.request.source_revision)
        );
        assert!(cache.pending.contains(&h));
        let remote_ids = cache
            .job
            .as_ref()
            .unwrap()
            .candidates
            .iter()
            .map(|c| c.id)
            .collect::<BTreeSet<_>>();
        assert!(!remote_ids.is_empty());
        // Disconnect peer and reverse actual host direction: only retained
        // nature cache survives, candidate IDs remain deterministic.
        players.get_mut(PlayerId::GUEST).unwrap().connected = false;
        for speed in [
            values.jetpack.lufttempo_m_pro_s,
            values.fahrzeuge["raumschiff"].flugtempo_m_pro_s.unwrap(),
        ] {
            for sign in [1., -1.] {
                players.get_mut(PlayerId::HOST).unwrap().motion.velocity = forward * speed * sign;
                update(&mut cache, &mut tints, &players, eye);
                admit_nature_job(&mut cache, &grid, dir, 44, 0.);
                assert!(!cache.fields.contains_key(&r));
                assert!(!cache.pending.contains(&r));
                assert_eq!(cache.job.as_ref().unwrap().hex, h);
                assert_eq!(
                    cache
                        .job
                        .as_ref()
                        .unwrap()
                        .candidates
                        .iter()
                        .map(|c| c.id)
                        .collect::<BTreeSet<_>>(),
                    ids
                );
                assert!(cache.queue.in_flight() <= 1);
            }
        }
        assert!(
            !cache
                .queue
                .complete(second, 44, second.request.source_revision)
        );
        let after = (
            v.simulation_tick,
            v.removed_m3(),
            ledger.earned,
            v.net_dirty.clone(),
            v.render_dirty.clone(),
            v.regrowth_dirty_fields.clone(),
        );
        assert_eq!(before, after);
    }
    #[test]
    fn e230_real_dirty_field_release_camera_return_and_snapshot_epoch() {
        use crate::{
            balancing::strata::ToolFamily,
            economy::ledger::Ledger,
            planet::excavation::VolumeHit,
            session::types::{Cause, HitShape, PlayerId, SurfaceHit},
            tools::thermal::ThermalHit,
        };
        let (values, profile) = profile();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let volume = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
        let sampler = RegrowthSampler::new(
            profile.seed.decoration(),
            grid.radius(),
            profile.strata.bewuchs.clone(),
        )
        .unwrap();
        // The independently native-reviewed E104/E107 seed42 pine site.
        let id = CandidateId {
            face: 4,
            x: 668,
            y: 1157,
        };
        let hex = HexId(852);
        let candidate = sampler
            .candidates(&grid, hex)
            .unwrap()
            .into_iter()
            .find(|c| c.id == id)
            .unwrap();
        let ground = volume
            .sample(&grid, candidate.direction)
            .unwrap()
            .ground_radius_m;
        let eye = (candidate.direction * (ground + 5.)).as_vec3();
        let mut ice = IceWorld::new(&grid, profile.abschluss_prozent);
        ice.install_volume(volume);
        let manifest =
            NatureManifest::parse(include_str!("../../assets/nature/manifest.toml")).unwrap();
        let mut app = App::new();
        app.insert_resource(values)
            .insert_resource(grid)
            .insert_resource(ice)
            .insert_resource(home)
            .insert_resource(manifest)
            .insert_resource(SnapshotEpoch(1))
            .init_resource::<WorldOrigin>()
            .init_resource::<Ledger>()
            .init_resource::<Cache>()
            .init_resource::<NatureTints>()
            .add_systems(Update, refresh_fields);
        let camera = app
            .world_mut()
            .spawn((MainCamera, Transform::from_translation(eye)))
            .id();
        let eye = eye.as_dvec3();
        fn current(app: &mut App, eye: DVec3) -> Option<Desired> {
            take_selection(&mut app.world_mut().resource_mut::<Cache>(), eye)
        }
        fn settle(app: &mut App, eye: DVec3) -> usize {
            let mut selects = 0;
            for _ in 0..4096 {
                app.update();
                selects += usize::from(current(app, eye).is_some());
                let cache = app.world().resource::<Cache>();
                if cache.job.is_none() && !cache.nearby.iter().any(|h| cache.pending.contains(h)) {
                    return selects;
                }
            }
            panic!("real field evaluation did not settle within bounded frames")
        }
        assert_eq!(settle(&mut app, eye), 1);
        assert_eq!(settle(&mut app, eye), 0);
        app.world_mut().resource_scope(|w, mut ice: Mut<IceWorld>| {
            w.resource_scope(|w, mut ledger: Mut<Ledger>| {
                let thermal = ThermalHit {
                    family: ToolFamily::Plasma,
                    energy_uj: 400_000_000_000,
                };
                let hit = VolumeHit {
                    surface: SurfaceHit {
                        cause: Cause::Player(PlayerId::HOST),
                        shape: HitShape::Disc {
                            center: candidate.direction,
                            radius_m: 8.,
                        },
                        max_area_m2: None,
                        thermal: Some(thermal),
                    },
                    thermal,
                };
                let v = ice.volume_mut().unwrap();
                let (_, receipt) = v
                    .process(
                        w.resource::<PlanetGrid>(),
                        w.resource::<Balancing>(),
                        &mut ledger,
                        &[hit],
                    )
                    .unwrap();
                assert!(receipt.is_some());
                assert!(v.regrowth_dirty_fields.contains(&hex));
            });
        });
        assert!(settle(&mut app, eye) > 0);
        let exact = app.world().resource::<Cache>().fields[&hex].records[&id].clone();
        assert_eq!(
            (exact.growth.stage, exact.biome, exact.key.as_str()),
            (GrowthStage::Released, Biome::Conifer, "pine_b")
        );
        assert_eq!(exact.growth.candidate, candidate);
        assert!(
            exact
                .growth
                .ground_pos
                .distance(candidate.direction * ground)
                < 1e-8
        );
        assert!(
            app.world().resource::<NatureTints>().fields[&hex]
                .iter()
                .any(
                    |r| r.stage == GrowthStage::Released && r.ground_pos == exact.growth.ground_pos
                )
        );
        let before = app.world().resource::<Cache>().stats(0);
        assert!(before.released_candidates > 0);
        assert_eq!(settle(&mut app, eye), 0);
        // Duplicate dirty notification with unchanged exact terrain: evaluate
        // through the real dirty queue, but skip selection and tint rebuild.
        app.world_mut()
            .resource_mut::<IceWorld>()
            .volume_mut()
            .unwrap()
            .mark_received([], [hex]);
        assert_eq!(settle(&mut app, eye), 0);
        assert_eq!(app.world().resource::<Cache>().stats(0), before);
        let far = -eye;
        app.world_mut()
            .get_mut::<Transform>(camera)
            .unwrap()
            .translation = far.as_vec3();
        assert!(settle(&mut app, far) > 0);
        assert!(app.world().resource::<Cache>().fields.is_empty());
        assert!(app.world().resource::<NatureTints>().fields.is_empty());
        app.world_mut()
            .get_mut::<Transform>(camera)
            .unwrap()
            .translation = eye.as_vec3();
        assert!(settle(&mut app, eye) > 0);
        assert_eq!(
            app.world().resource::<Cache>().fields[&hex].records[&id],
            exact
        );
        assert_eq!(app.world().resource::<Cache>().stats(0), before);
        // Same immutable profile with a replacement snapshot epoch: prior
        // selection cannot survive, exact records are regenerated on demand.
        app.world_mut().resource_mut::<SnapshotEpoch>().0 = 2;
        assert!(settle(&mut app, eye) > 0);
        let cache = app.world().resource::<Cache>();
        assert_eq!(cache.epoch, Some(2));
        assert_eq!(cache.fields[&hex].records[&id], exact);
        assert_eq!(cache.stats(0), before);
        assert_eq!(settle(&mut app, eye), 0);
    }
}

#[cfg(test)]
#[path = "e107_nature_regression.rs"]
mod e107_nature_regression;
