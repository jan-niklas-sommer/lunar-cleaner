//! Opt-in exact snow page staging for the selected normal Waldplanet path.
//! No central caller is enabled here. Actual current world/frontier and the
//! existing native paired Earth/snow publication still own admission.
use crate::{
    global_frost_render::{
        ExactFrostCoarseGroup, ExactFrostGroupBudget, ExactFrostPage, ExactFrostPageId,
        ExactFrostPagePlan, ExactFrostPageWitness, RefinementError,
    },
    layout::ForestLayout,
    preview_streaming_mesh::{ChunkMeshRequest, LocalFrame, SurfaceMeshData, SurfaceVertex},
    streaming::{ChunkEdge, ChunkGrid, ChunkId},
    terrain::ForestTerrain,
};
use bevy::{math::DVec3, prelude::*};
use std::collections::{BTreeMap, BTreeSet};

/// Corresponds to the existing native SnowJobKey, without a dependency on
/// the default monolithic worker. Caller must supply the actual current row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SnowPageKey {
    pub epoch: u64,
    pub frontier: u64,
    pub staged: bool,
    pub parent: Entity,
    pub request: ChunkMeshRequest,
}
impl SnowPageKey {
    pub fn id(self) -> ChunkId {
        self.request.spec.id
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SnowPageJob {
    pub key: SnowPageKey,
    pub id: ExactFrostPageId,
    pub cells: usize,
    serial: u64,
}
impl SnowPageJob {
    /// Existing detached compute pool should invoke this on its bounded,
    /// immutable actual canonical snapshot. No assets or world operations.
    pub fn build(self, plan: &ExactFrostPagePlan<'_>) -> Result<ExactFrostPage, RefinementError> {
        if plan.page_cell_charge(self.id)? != self.cells {
            return Err(RefinementError::InvalidInput);
        }
        plan.build_page(self.id, self.cells)
    }
}
#[derive(Clone, Copy, Debug)]
pub struct SnowPageLimits {
    pub max_pending_chunks: usize,
    pub max_live_pages: usize,
    /// Actual selected upload POSITION/NORMAL/UV0/COLOR/indices payload,
    /// both old and newly staged. Not driver allocation; root reserves that.
    pub max_live_mesh_payload_bytes: usize,
    pub max_retained_witness_bytes: usize,
    /// At most one held page CPU vector capacity, no historical result queue.
    pub max_held_cpu_mesh_bytes: usize,
}
#[derive(Clone, Copy, Debug)]
pub struct SnowPageFrameBudget {
    pub jobs_left: usize,
    pub cells_left: usize,
    pub uploads_left: usize,
    pub finalizations_left: usize,
    pub upload_bytes_left: usize,
    pub entity_ops_left: usize,
}
impl SnowPageFrameBudget {
    fn upload(&mut self, bytes: usize) -> bool {
        if bytes == 0 {
            return true;
        }
        if self.uploads_left == 0 || self.upload_bytes_left < bytes {
            return false;
        }
        self.uploads_left -= 1;
        self.upload_bytes_left -= bytes;
        true
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct SnowPageUsage {
    pub pages: usize,
    pub mesh_payload_bytes: usize,
    pub witness_bytes: usize,
    pub held_cpu_bytes: usize,
}

/// This is the existing selected-normal snow presentation, separated from
/// the previous monolithic shell. Same chosen terrain frost support and
/// opaque body-space road tint; no coverage-mask or legacy route admitted.
pub struct SnowPageAppearance<'a> {
    terrain: &'a ForestTerrain,
    id: ChunkId,
    origin: DVec3,
    packed_road: Box<dyn Fn(DVec3) -> f32 + 'a>,
}
impl<'a> SnowPageAppearance<'a> {
    pub fn new(
        terrain: &'a ForestTerrain,
        layout: &'a ForestLayout,
        grid: ChunkGrid,
        id: ChunkId,
        origin: DVec3,
    ) -> Result<Self, String> {
        if terrain.selected_planet_recipe().is_none()
            || !layout.matches_terrain(terrain)
            || grid.bounds(id).is_none()
            || !origin.is_finite()
        {
            return Err("paged snow requires actual selected normal Waldplanet".into());
        }
        let bound = grid.bounds(id).ok_or("invalid snow chunk")?;
        let roads = layout
            .road_near(bound.center, bound.cap_radius_rad * layout.radius_m() + 1.)
            .is_some()
            .then(|| layout.roads_in_cap(bound.center, bound.cap_radius_rad, 0.45));
        let packed_road = Box::new(move |direction| {
            roads
                .as_ref()
                .and_then(|near| near.road_near(direction))
                .map_or(0., |r| {
                    ((r.half_width_m + 0.45 - r.centerline_distance_m) / 0.8).clamp(0., 1.) as f32
                })
        });
        Ok(Self {
            terrain,
            id,
            origin,
            packed_road,
        })
    }
    fn convert(&self, mut data: SurfaceMeshData) -> Result<Option<Mesh>, String> {
        if data.is_empty() {
            return Ok(None);
        }
        // Exactly the productive selected-world lift. The exact raw witness
        // remains body-space and unmodified; both sides use the same terrain.
        for v in &mut data.vertices {
            let actual = self
                .terrain
                .ground_radius_m(v.direction)
                .ok_or("invalid ice support direction")?;
            let support = self
                .terrain
                .frost_support_radius_m(v.direction)
                .ok_or("invalid ice support direction")?;
            let lift = (support - actual).max(0.);
            if lift > 0. {
                v.body_position += v.direction * lift;
                if v.body_position.length() < support {
                    v.body_position = v
                        .body_position
                        .try_normalize()
                        .ok_or("invalid ice support vertex")?
                        * support;
                }
            }
        }
        let frame = LocalFrame::from_axes(self.origin, DVec3::X, DVec3::Y, DVec3::Z)
            .map_err(str::to_owned)?;
        let mut mesh = data.to_bevy_mesh(frame).map_err(str::to_owned)?;
        let tint = data
            .vertices
            .iter()
            .map(|v| {
                let p = v.body_position;
                let shade =
                    (0.5 + 0.5 * (p.x * 0.43 + (p.z * 0.73).sin() + p.y * 0.31).sin()) as f32;
                let packed = (self.packed_road)(v.direction);
                [
                    (0.83 + 0.12 * shade) * (1. - packed * 0.17),
                    (0.90 + 0.08 * shade) * (1. - packed * 0.23),
                    (0.96 + 0.03 * shade) * (1. - packed * 0.29),
                    1.,
                ]
            })
            .collect::<Vec<_>>();
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, tint);
        Ok(Some(mesh))
    }
}
fn payload(data: &SurfaceMeshData) -> usize {
    if data.is_empty() {
        0
    } else {
        data.vertices.len() * 48 + data.indices.len() * 4
    }
}
fn cpu_capacity(data: &SurfaceMeshData) -> usize {
    data.vertices.capacity() * std::mem::size_of::<SurfaceVertex>() + data.indices.capacity() * 4
}
#[derive(Debug)]
struct PageAsset {
    witness: ExactFrostPageWitness,
    handle: Option<Handle<Mesh>>,
    bytes: usize,
    origin: DVec3,
}
#[derive(Clone, Copy, Debug)]
struct CoarseChord {
    directions: [DVec3; 2],
    bodies: [DVec3; 2],
}
fn coarse_chords(mesh: &SurfaceMeshData) -> Result<Vec<CoarseChord>, String> {
    let mut counts = BTreeMap::<(u32, u32), u8>::new();
    for tri in mesh.indices.chunks_exact(3) {
        for j in 0..3 {
            let (a, b) = (tri[j], tri[(j + 1) % 3]);
            if a as usize >= mesh.vertices.len() || b as usize >= mesh.vertices.len() {
                return Err("invalid coarse edge index".into());
            }
            let count = counts.entry((a.min(b), a.max(b))).or_default();
            *count = count.checked_add(1).ok_or("nonmanifold coarse edge")?;
            if *count > 2 {
                return Err("nonmanifold coarse edge".into());
            }
        }
    }
    Ok(counts
        .into_iter()
        .filter(|(_, count)| *count == 1)
        .map(|((a, b), _)| {
            let v = [mesh.vertices[a as usize], mesh.vertices[b as usize]];
            CoarseChord {
                directions: v.map(|p| p.direction),
                bodies: v.map(|p| p.body_position),
            }
        })
        .collect())
}
#[derive(Debug)]
struct Ready {
    coarse: Option<Handle<Mesh>>,
    bytes: usize,
    chords: Vec<CoarseChord>,
    outer: Vec<(ExactFrostPageId, usize)>,
    ids: Vec<ExactFrostPageId>,
    origin: DVec3,
}
impl Ready {
    fn metadata_bytes(&self) -> usize {
        self.chords.capacity() * std::mem::size_of::<CoarseChord>()
            + self.outer.capacity() * std::mem::size_of::<(ExactFrostPageId, usize)>()
            + self.ids.capacity() * std::mem::size_of::<ExactFrostPageId>()
    }
}
struct Pending {
    key: SnowPageKey,
    ids: BTreeSet<ExactFrostPageId>,
    reuse: BTreeSet<ExactFrostPageId>,
    pages: BTreeMap<ExactFrostPageId, PageAsset>,
    ready: Option<Ready>,
    failure: Option<String>,
}
struct Resident {
    key: SnowPageKey,
    pages: BTreeMap<ExactFrostPageId, PageAsset>,
    ready: Ready,
    parts: Vec<(Entity, Handle<Mesh>)>,
}
#[derive(Component, Clone, Copy, Debug)]
pub struct NativeExactSnowPage {
    pub key: SnowPageKey,
    pub page: Option<ExactFrostPageId>,
}
/// Returned evidence for native pairing. Every entry (including empty
/// canonical row) corresponds to the complete current transaction.
#[derive(Debug)]
pub struct PublishedSnowPageRow {
    pub key: SnowPageKey,
    pub parts: Vec<(Entity, Handle<Mesh>)>,
    pub original_pages: Vec<ExactFrostPageId>,
}

pub struct SnowPageStager {
    limits: SnowPageLimits,
    pending: BTreeMap<ChunkId, Pending>,
    resident: BTreeMap<ChunkId, Resident>,
    in_flight: Option<SnowPageJob>,
    held: Option<(SnowPageJob, ExactFrostPage)>,
    serial: u64,
}
fn remove_handle(assets: &mut Assets<Mesh>, handle: Option<Handle<Mesh>>) {
    if let Some(h) = handle {
        assets.remove(h.id());
    }
}
impl SnowPageStager {
    pub fn new(limits: SnowPageLimits) -> Self {
        Self {
            limits,
            pending: BTreeMap::new(),
            resident: BTreeMap::new(),
            in_flight: None,
            held: None,
            serial: 0,
        }
    }
    pub fn usage(&self) -> SnowPageUsage {
        let mut u = SnowPageUsage::default();
        let mut count = |pages: &BTreeMap<ExactFrostPageId, PageAsset>, ready: Option<&Ready>| {
            u.pages += pages.len();
            for p in pages.values() {
                u.mesh_payload_bytes += p.bytes;
                u.witness_bytes += p.witness.retained_witness_bytes();
            }
            if let Some(r) = ready {
                u.mesh_payload_bytes += r.bytes;
                u.witness_bytes += r.metadata_bytes();
            }
        };
        for p in self.pending.values() {
            count(&p.pages, p.ready.as_ref());
        }
        for r in self.resident.values() {
            count(&r.pages, Some(&r.ready));
        }
        u.held_cpu_bytes = self.held.as_ref().map_or(0, |(_, p)| {
            cpu_capacity(p.mesh()) + p.witness().retained_witness_bytes()
        });
        u
    }
    pub fn resident_key(&self, id: ChunkId) -> Option<SnowPageKey> {
        self.resident.get(&id).map(|r| r.key)
    }
    pub fn resident_parts(&self, id: ChunkId) -> Option<&[(Entity, Handle<Mesh>)]> {
        self.resident.get(&id).map(|r| r.parts.as_slice())
    }
    pub fn busy(&self) -> bool {
        self.in_flight.is_some() || self.held.is_some()
    }
    fn fits(&self, pages: usize, bytes: usize, witness: usize) -> bool {
        let u = self.usage();
        u.pages
            .checked_add(pages)
            .is_some_and(|n| n <= self.limits.max_live_pages)
            && u.mesh_payload_bytes
                .checked_add(bytes)
                .is_some_and(|n| n <= self.limits.max_live_mesh_payload_bytes)
            && u.witness_bytes
                .checked_add(witness)
                .is_some_and(|n| n <= self.limits.max_retained_witness_bytes)
    }
    /// Start the exact current candidate. A superseded pending row loses only
    /// its own staged assets. The installed same-world resident is untouched.
    /// An actual source epoch change requires reset before beginning again.
    pub fn begin(
        &mut self,
        key: SnowPageKey,
        plan: &ExactFrostPagePlan<'_>,
        assets: &mut Assets<Mesh>,
    ) -> Result<(), String> {
        let id = key.id();
        let ids = plan.selected_pages().collect::<BTreeSet<_>>();
        if key.request.ticket.chunk != id
            || ids.iter().any(|p| p.chunk != id)
            || plan.unresolved_pages().next().is_some()
        {
            return Err("invalid or unresolved paged current row".into());
        }
        if self.resident.values().any(|r| r.key.epoch != key.epoch)
            || self.pending.values().any(|p| p.key.epoch != key.epoch)
        {
            return Err("reset actual snow source before new epoch".into());
        }
        if let Some(p) = self.pending.get(&id) {
            if p.key == key {
                return if p.ids == ids {
                    Ok(())
                } else {
                    Err("selection changed without current frontier".into())
                };
            }
        }
        self.cancel_pending(id, assets);
        if self.pending.len() >= self.limits.max_pending_chunks
            || ids.len() > self.limits.max_live_pages
        {
            return Err("paged staging row limit".into());
        }
        let reuse = self.resident.get(&id).map_or_else(BTreeSet::new, |r| {
            r.pages
                .iter()
                .filter(|(id, p)| {
                    ids.contains(id)
                        && plan.can_retain(&p.witness)
                        && p.handle.as_ref().is_none_or(|h| assets.get(h).is_some())
                })
                .map(|(id, _)| *id)
                .collect()
        });
        self.pending.insert(
            id,
            Pending {
                key,
                ids,
                reuse,
                pages: BTreeMap::new(),
                ready: None,
                failure: None,
            },
        );
        Ok(())
    }
    pub fn cancel_pending(&mut self, id: ChunkId, assets: &mut Assets<Mesh>) {
        if self.held.as_ref().is_some_and(|(j, _)| j.key.id() == id) {
            self.held = None;
        }
        if let Some(p) = self.pending.remove(&id) {
            for (_, a) in p.pages {
                remove_handle(assets, a.handle);
            }
            if let Some(r) = p.ready {
                remove_handle(assets, r.coarse);
            }
        }
        // Never clear a running job until it returns, even across cancellation.
    }
    pub fn next_job(
        &mut self,
        key: SnowPageKey,
        plan: &ExactFrostPagePlan<'_>,
        frame: &mut SnowPageFrameBudget,
    ) -> Result<Option<SnowPageJob>, String> {
        if self.busy() || frame.jobs_left == 0 {
            return Ok(None);
        }
        let p = self
            .pending
            .get(&key.id())
            .filter(|p| p.key == key)
            .ok_or("paged row no longer current")?;
        if let Some(e) = &p.failure {
            return Err(e.clone());
        }
        if p.ready.is_some() {
            return Ok(None);
        }
        for id in p
            .ids
            .iter()
            .filter(|id| !p.reuse.contains(id) && !p.pages.contains_key(id))
        {
            let cells = plan
                .page_cell_charge(*id)
                .map_err(|e| format!("page charge {e:?}"))?;
            if cells > frame.cells_left {
                continue;
            }
            let serial = self
                .serial
                .checked_add(1)
                .ok_or("snow page job serial exhausted")?;
            self.serial = serial;
            let j = SnowPageJob {
                key,
                id: *id,
                cells,
                serial,
            };
            frame.jobs_left -= 1;
            frame.cells_left -= cells;
            self.in_flight = Some(j);
            return Ok(Some(j));
        }
        Ok(None)
    }
    /// Called once per completed real async task, including stale/failure.
    /// Unknown duplicate results cannot clear the actually running ticket.
    pub fn complete(
        &mut self,
        job: SnowPageJob,
        result: Result<ExactFrostPage, RefinementError>,
    ) -> Result<bool, String> {
        if self.in_flight != Some(job) {
            return Ok(false);
        }
        self.in_flight = None;
        let Some(p) = self
            .pending
            .get_mut(&job.key.id())
            .filter(|p| p.key == job.key && p.ids.contains(&job.id))
        else {
            return Ok(false);
        };
        match result {
            Ok(page)
                if page.witness().id() == job.id
                    && page.witness().spec() == job.key.request.spec
                    && cpu_capacity(page.mesh()) + page.witness().retained_witness_bytes()
                        <= self.limits.max_held_cpu_mesh_bytes =>
            {
                self.held = Some((job, page));
                Ok(true)
            }
            other => {
                let e = format!(
                    "exact page worker rejected: {}",
                    match other {
                        Err(e) => format!("{e:?}"),
                        Ok(_) => "foreign or over CPU stage budget".into(),
                    }
                );
                p.failure = Some(e.clone());
                Err(e)
            }
        }
    }
    /// Upload one completed page, invisible because it is an asset only.
    /// Frame permit exhaustion retains the one result; residency cap or stale
    /// witness fail closed. No mutable authority or unbounded queue.
    pub fn stage_completed(
        &mut self,
        key: SnowPageKey,
        plan: &ExactFrostPagePlan<'_>,
        appearance: &SnowPageAppearance<'_>,
        assets: &mut Assets<Mesh>,
        frame: &mut SnowPageFrameBudget,
    ) -> Result<bool, String> {
        let Some((j, p)) = self.held.as_ref() else {
            return Ok(false);
        };
        if j.key != key
            || appearance.id != key.id()
            || !plan.can_retain(p.witness())
            || self.pending.get(&key.id()).is_none_or(|r| r.key != key)
        {
            self.held = None;
            return Err("stale exact page completion".into());
        }
        let bytes = payload(p.mesh());
        let witness = p.witness().retained_witness_bytes();
        if !self.fits(1, bytes, witness) {
            self.held = None;
            return Err("global old+staged exact page residency budget exhausted".into());
        }
        if !frame.upload(bytes) {
            return Ok(false);
        }
        let (j, p) = self.held.take().unwrap();
        let (mesh, witness) = p.into_parts();
        let handle = appearance.convert(mesh)?.map(|m| assets.add(m));
        let old = self.pending.get_mut(&key.id()).unwrap().pages.insert(
            j.id,
            PageAsset {
                witness,
                handle,
                bytes,
                origin: appearance.origin,
            },
        );
        assert!(old.is_none());
        Ok(true)
    }
    fn pending_page<'a>(&'a self, p: &'a Pending, id: ExactFrostPageId) -> Option<&'a PageAsset> {
        p.pages.get(&id).or_else(|| {
            p.reuse
                .contains(&id)
                .then(|| self.resident.get(&p.key.id())?.pages.get(&id))
                .flatten()
        })
    }
    /// Complete all page witnesses then stage the small pristine coarse rest.
    /// No entity is visible yet. This uses exactly the core local seam gate.
    pub fn prepare(
        &mut self,
        key: SnowPageKey,
        plan: &ExactFrostPagePlan<'_>,
        appearance: &SnowPageAppearance<'_>,
        assets: &mut Assets<Mesh>,
        frame: &mut SnowPageFrameBudget,
    ) -> Result<bool, String> {
        let p = self
            .pending
            .get(&key.id())
            .filter(|p| p.key == key)
            .ok_or("missing current paged row")?;
        if p.ready.is_some() {
            return Ok(true);
        }
        if let Some(e) = &p.failure {
            return Err(e.clone());
        }
        if p.ids.iter().any(|id| self.pending_page(p, *id).is_none())
            || frame.finalizations_left == 0
            || frame.uploads_left == 0
        {
            return Ok(false);
        }
        frame.finalizations_left -= 1;
        let refs = p
            .ids
            .iter()
            .map(|id| &self.pending_page(p, *id).unwrap().witness)
            .collect::<Vec<_>>();
        let group = plan.finish_group(
            refs,
            ExactFrostGroupBudget {
                max_pages: self.limits.max_live_pages,
                max_mesh_payload_bytes: self.limits.max_live_mesh_payload_bytes,
                max_retained_witness_bytes: self.limits.max_retained_witness_bytes,
            },
        )?;
        if group.spec != key.request.spec
            || appearance.id != key.id()
            || appearance.origin != group.chunk_origin_body
            || p.ids
                .iter()
                .any(|id| self.pending_page(p, *id).unwrap().origin != group.chunk_origin_body)
        {
            return Err("paged group actual transform/request mismatch".into());
        }
        let ExactFrostCoarseGroup {
            coarse,
            pages: ids,
            outer_pages: outer,
            chunk_origin_body: origin,
            ..
        } = group;
        let chords = coarse_chords(&coarse)?;
        let bytes = payload(&coarse);
        let metadata = chords.capacity() * std::mem::size_of::<CoarseChord>()
            + outer.capacity() * std::mem::size_of::<(ExactFrostPageId, usize)>()
            + ids.capacity() * std::mem::size_of::<ExactFrostPageId>();
        if !self.fits(0, bytes, metadata) {
            return Err("global coarse+page residency budget exhausted".into());
        }
        if !frame.upload(bytes) {
            return Ok(false);
        }
        let handle = appearance.convert(coarse)?.map(|m| assets.add(m));
        self.pending.get_mut(&key.id()).unwrap().ready = Some(Ready {
            coarse: handle,
            bytes,
            chords,
            outer,
            ids,
            origin,
        });
        Ok(true)
    }
    fn current_ready(
        &self,
        key: SnowPageKey,
        plan: &ExactFrostPagePlan<'_>,
        assets: &Assets<Mesh>,
    ) -> bool {
        let Some(p) = self
            .pending
            .get(&key.id())
            .filter(|p| p.key == key && p.failure.is_none())
        else {
            return false;
        };
        let Some(r) = &p.ready else {
            return false;
        };
        plan.unresolved_pages().next().is_none()
            && plan.selected_pages().eq(r.ids.iter().copied())
            && r.coarse.as_ref().is_none_or(|h| assets.get(h).is_some())
            && r.ids.iter().all(|id| {
                self.pending_page(p, *id).is_some_and(|p| {
                    plan.can_retain(&p.witness)
                        && p.handle.as_ref().is_none_or(|h| assets.get(h).is_some())
                })
            })
    }
    fn neighbor_match(
        &self,
        w: &ExactFrostPageWitness,
        edge: usize,
        other_key: SnowPageKey,
        group: &BTreeSet<ChunkId>,
        world: &World,
    ) -> bool {
        let (ready, pages) = if group.contains(&other_key.id()) {
            let Some(p) = self
                .pending
                .get(&other_key.id())
                .filter(|p| p.key == other_key)
            else {
                return false;
            };
            let Some(r) = &p.ready else {
                return false;
            };
            (
                r,
                r.ids
                    .iter()
                    .filter_map(|id| self.pending_page(p, *id))
                    .collect::<Vec<_>>(),
            )
        } else {
            let Some(r) = self
                .resident
                .get(&other_key.id())
                .filter(|r| r.key == other_key)
            else {
                return false;
            };
            let Some(assets) = world.get_resource::<Assets<Mesh>>() else {
                return false;
            };
            if world.get_entity(r.key.parent).is_err()
                || world.get::<Visibility>(r.key.parent) == Some(&Visibility::Hidden)
                || r.parts.iter().any(|(e, h)| {
                    world.get::<Mesh3d>(*e).is_none_or(|m| m.0 != *h)
                        || world
                            .get::<ChildOf>(*e)
                            .is_none_or(|p| p.parent() != r.key.parent)
                        || world.get::<Visibility>(*e) != Some(&Visibility::Inherited)
                        || assets.get(h).is_none()
                })
            {
                return false;
            }
            (&r.ready, r.pages.values().collect::<Vec<_>>())
        };
        if ready.ids.len() != pages.len() {
            return false;
        }
        for p in pages {
            for e in 0..3 {
                if w.matches_outer_edge(edge, &p.witness, e) {
                    return true;
                }
            }
        }
        let Some([a, b]) = w.source_edge(edge) else {
            return false;
        };
        ready.chords.iter().any(|c| {
            let [x, y] = c.directions;
            ((a.distance(x) <= 1e-11 && b.distance(y) <= 1e-11)
                || (a.distance(y) <= 1e-11 && b.distance(x) <= 1e-11))
                && w.matches_outer_coarse_chord(edge, c.bodies[0], c.bodies[1])
        })
    }
    fn certify_outer(
        &self,
        key: SnowPageKey,
        current: &BTreeMap<ChunkId, SnowPageKey>,
        group: &BTreeSet<ChunkId>,
        world: &World,
    ) -> Result<(), String> {
        let p = self.pending.get(&key.id()).unwrap();
        let ready = p.ready.as_ref().unwrap();
        let grid = ChunkGrid::new(key.request.spec.grid_side).map_err(str::to_owned)?;
        for &(id, edge) in &ready.outer {
            let w = &self
                .pending_page(p, id)
                .ok_or("missing actual outer page")?
                .witness;
            let ok = ChunkEdge::ALL.into_iter().any(|side| {
                let Some(other) = grid.neighbor(key.id(), side) else {
                    return false;
                };
                let Some(other_side) = grid.reciprocal_edge(key.id(), other) else {
                    return false;
                };
                let Some(k) = current.get(&other).copied() else {
                    return false;
                };
                k.epoch == key.epoch
                    && k.request.ticket.stream_epoch == key.request.ticket.stream_epoch
                    && k.request.spec.grid_side == key.request.spec.grid_side
                    && key.request.spec.edge_count(side) == k.request.spec.edge_count(other_side)
                    && self.neighbor_match(w, edge, k, group, world)
            });
            if !ok {
                return Err(format!(
                    "outer page {:?}/{} not certified with actual current neighbor",
                    id, edge
                ));
            }
        }
        Ok(())
    }
    // Keep an actual same-parent page entity as well as its mesh/witness.
    // Reparenting, material replacement, or request change uses normal hidden
    // staging instead. No unvalidated mutable entity is reused.
    fn reusable_entity(
        &self,
        p: &Pending,
        id: ExactFrostPageId,
        world: &World,
        material: &Handle<StandardMaterial>,
    ) -> Option<(Entity, Handle<Mesh>)> {
        if !p.reuse.contains(&id) {
            return None;
        }
        let old = self.resident.get(&p.key.id())?;
        if old.key.parent != p.key.parent || old.key.request != p.key.request {
            return None;
        }
        let handle = old.pages.get(&id)?.handle.as_ref()?;
        old.parts
            .iter()
            .find(|(e, h)| {
                h == handle
                    && world
                        .get::<NativeExactSnowPage>(*e)
                        .is_some_and(|m| m.key == old.key && m.page == Some(id))
                    && world
                        .get::<MeshMaterial3d<StandardMaterial>>(*e)
                        .is_some_and(|m| m.0 == *material)
            })
            .cloned()
    }
    /// Exclusive World transaction. Caller supplies current canonical plan
    /// for every replaced row and the actual current neighbor row map; old
    /// root single-part permit CANNOT represent this group. All validation,
    /// material/asset/parent checks and frame admission happen before any
    /// visible entity mutation. New entities initially Hidden, old same-world
    /// resident retained on every error; no render extraction inside commit.
    /// `tag` is the existing native contact-ignore bundle supplied by root.
    pub fn publish<T: Bundle + Clone>(
        &mut self,
        world: &mut World,
        rows: Vec<(SnowPageKey, &ExactFrostPagePlan<'_>)>,
        current: &BTreeMap<ChunkId, SnowPageKey>,
        material: Handle<StandardMaterial>,
        frame: &mut SnowPageFrameBudget,
        tag: T,
    ) -> Result<Vec<PublishedSnowPageRow>, String> {
        self.publish_prepared_terrain_group(
            world,
            rows,
            current,
            material,
            frame,
            tag,
            &BTreeSet::new(),
        )
    }
    /// Central terrain pairing must have already certified these exact hidden
    /// next-LOD Earth parent rows and their complete compatible group. This
    /// explicit permit is only accepted for selected staged rows and exactly
    /// their hidden parents. All snow validation happens *before* changing
    /// any parent's visibility. The central owner must retire old Earth/water
    /// and update pairing ownership in the same exclusive transaction.
    pub fn publish_prepared_terrain_group<T: Bundle + Clone>(
        &mut self,
        world: &mut World,
        mut rows: Vec<(SnowPageKey, &ExactFrostPagePlan<'_>)>,
        current: &BTreeMap<ChunkId, SnowPageKey>,
        material: Handle<StandardMaterial>,
        frame: &mut SnowPageFrameBudget,
        tag: T,
        prepared_hidden_parents: &BTreeSet<Entity>,
    ) -> Result<Vec<PublishedSnowPageRow>, String> {
        rows.sort_by_key(|(k, _)| k.id());
        let group = rows.iter().map(|(k, _)| k.id()).collect::<BTreeSet<_>>();
        if rows.is_empty() || group.len() != rows.len() {
            return Err("duplicate or empty exact page transaction".into());
        }
        if world
            .get_resource::<Assets<StandardMaterial>>()
            .and_then(|a| a.get(&material))
            .is_none()
        {
            return Err("actual opaque snow material unavailable".into());
        }
        let assets = world
            .get_resource::<Assets<Mesh>>()
            .ok_or("mesh assets unavailable")?;
        let actual_hidden = rows
            .iter()
            .filter(|(k, _)| world.get::<Visibility>(k.parent) == Some(&Visibility::Hidden))
            .map(|(k, _)| k.parent)
            .collect::<BTreeSet<_>>();
        if actual_hidden != *prepared_hidden_parents
            || rows
                .iter()
                .any(|(k, _)| actual_hidden.contains(&k.parent) && !k.staged)
        {
            return Err("hidden Earth parent lacks complete prepared terrain group".into());
        }
        let mut ops = actual_hidden.len();
        let mut keep_entities = BTreeSet::new();
        for (k, plan) in &rows {
            if current.get(&k.id()) != Some(k)
                || world.get_entity(k.parent).is_err()
                || !self.current_ready(*k, plan, assets)
            {
                return Err("current exact page publication revalidation failed".into());
            }
            self.certify_outer(*k, current, &group, world)?;
            let p = self.pending.get(&k.id()).unwrap();
            let ready = p.ready.as_ref().unwrap();
            let kept = ready
                .ids
                .iter()
                .filter_map(|id| self.reusable_entity(p, *id, world, &material))
                .map(|(e, _)| e)
                .collect::<BTreeSet<_>>();
            let new_parts = ready.coarse.is_some() as usize
                + ready
                    .ids
                    .iter()
                    .filter(|id| self.pending_page(p, **id).unwrap().handle.is_some())
                    .count()
                - kept.len();
            // New pieces spawn hidden + reveal; a retained existing entity
            // only changes its current-frontier marker in the transaction.
            ops += 2 * new_parts + kept.len();
            keep_entities.extend(kept.iter().copied());
            if let Some(old) = self.resident.get(&k.id()) {
                if old.key.epoch != k.epoch
                    || old.parts.iter().any(|(e, h)| {
                        world.get::<Mesh3d>(*e).is_none_or(|m| m.0 != *h)
                            || world
                                .get::<ChildOf>(*e)
                                .is_none_or(|p| p.parent() != old.key.parent)
                            || world.get::<Visibility>(*e) != Some(&Visibility::Inherited)
                            || assets.get(h).is_none()
                    })
                {
                    return Err("old resident source no longer current/owned".into());
                }
                ops += old
                    .parts
                    .iter()
                    .filter(|(e, _)| !keep_entities.contains(e))
                    .count();
            }
        }
        if ops > frame.entity_ops_left {
            return Err("complete atomic entity group exceeds frame publication permit".into());
        }
        frame.entity_ops_left -= ops;
        let mut created = BTreeMap::<ChunkId, Vec<(Entity, Handle<Mesh>)>>::new();
        for (k, _) in &rows {
            let p = self.pending.get(&k.id()).unwrap();
            let r = p.ready.as_ref().unwrap();
            let mut parts = Vec::new();
            for (page, handle) in
                std::iter::once((None, r.coarse.as_ref())).chain(r.ids.iter().map(|id| {
                    (
                        Some(*id),
                        self.pending_page(p, *id).unwrap().handle.as_ref(),
                    )
                }))
            {
                if let Some(h) = handle {
                    if let Some((e, old_handle)) =
                        page.and_then(|id| self.reusable_entity(p, id, world, &material))
                    {
                        debug_assert!(keep_entities.contains(&e));
                        parts.push((e, old_handle));
                        continue;
                    }
                    let e = world
                        .spawn((
                            Name::new("Canonical opaque snow page"),
                            NativeExactSnowPage { key: *k, page },
                            Mesh3d(h.clone()),
                            MeshMaterial3d(material.clone()),
                            Transform::IDENTITY,
                            Visibility::Hidden,
                            ChildOf(k.parent),
                            tag.clone(),
                        ))
                        .id();
                    parts.push((e, h.clone()));
                }
            }
            created.insert(k.id(), parts);
        }
        // Only after every validation and every new mesh entity exists
        // HIDDEN do we activate the explicitly prepared Earth parent group.
        for parent in actual_hidden {
            world.entity_mut(parent).insert(Visibility::Inherited);
        }
        let mut output = Vec::new();
        for (k, _) in rows {
            let mut p = self.pending.remove(&k.id()).unwrap();
            let ready = p.ready.take().unwrap();
            let mut old = self.resident.remove(&k.id());
            for id in &p.reuse {
                let asset = old
                    .as_mut()
                    .expect("validated reused row")
                    .pages
                    .remove(id)
                    .expect("validated reused page");
                assert!(p.pages.insert(*id, asset).is_none());
            }
            if let Some(old) = old {
                for (e, _) in old.parts {
                    if !keep_entities.contains(&e) {
                        world.despawn(e);
                    }
                }
                let mut assets = world.resource_mut::<Assets<Mesh>>();
                for (_, a) in old.pages {
                    remove_handle(&mut assets, a.handle);
                }
                remove_handle(&mut assets, old.ready.coarse);
            }
            let parts = created.remove(&k.id()).unwrap();
            output.push(PublishedSnowPageRow {
                key: k,
                parts: parts.clone(),
                original_pages: ready.ids.clone(),
            });
            self.resident.insert(
                k.id(),
                Resident {
                    key: k,
                    pages: p.pages,
                    ready,
                    parts,
                },
            );
        }
        for row in &output {
            for (e, _) in &row.parts {
                if keep_entities.contains(e) {
                    let page = world
                        .get::<NativeExactSnowPage>(*e)
                        .expect("validated retained page")
                        .page;
                    world
                        .entity_mut(*e)
                        .insert(NativeExactSnowPage { key: row.key, page });
                } else {
                    world.entity_mut(*e).insert(Visibility::Inherited);
                }
            }
        }
        Ok(output)
    }
    /// Explicit row retirement after the central stream owner removes this
    /// world/parent. Only own staged and published assets are touched.
    pub fn retire(&mut self, id: ChunkId, world: &mut World) {
        if let Some(mut assets) = world.get_resource_mut::<Assets<Mesh>>() {
            self.cancel_pending(id, &mut assets);
        }
        if let Some(r) = self.resident.remove(&id) {
            for (e, _) in r.parts {
                world.despawn(e);
            }
            if let Some(mut assets) = world.get_resource_mut::<Assets<Mesh>>() {
                for (_, p) in r.pages {
                    remove_handle(&mut assets, p.handle);
                }
                remove_handle(&mut assets, r.ready.coarse);
            }
        }
    }
    pub fn reset(&mut self, world: &mut World) {
        let ids = self
            .pending
            .keys()
            .chain(self.resident.keys())
            .copied()
            .collect::<BTreeSet<_>>();
        for id in ids {
            self.retire(id, world);
        }
        self.held = None; /* in_flight remains until real completion */
    }
}

/// On an actual monolithic capacity overflow, prove the exact candidate
/// through the same page staging adapter in PRIVATE CPU-only Assets. No
/// current World, render extraction, entity, pairing permit or publication
/// enters this diagnostic. The central worker must report its currentness.
#[derive(Debug)]
pub struct PageOverflowReport {
    pub selected: usize,
    pub staged: usize,
    pub scanned_cells: usize,
    pub vertices: usize,
    pub indices: usize,
    pub mesh_payload_bytes: usize,
    pub witness_bytes: usize,
    pub peak_held_cpu_bytes: usize,
    pub outer_required: usize,
    pub local_group_complete: bool,
    pub private_assets_remaining: usize,
    pub status: String,
    pub elapsed_us: u128,
}
impl PageOverflowReport {
    pub fn failed(reason: impl Into<String>) -> Self {
        Self {
            selected: 0,
            staged: 0,
            scanned_cells: 0,
            vertices: 0,
            indices: 0,
            mesh_payload_bytes: 0,
            witness_bytes: 0,
            peak_held_cpu_bytes: 0,
            outer_required: 0,
            local_group_complete: false,
            private_assets_remaining: 0,
            status: reason.into(),
            elapsed_us: 0,
        }
    }
}
/// A deliberately bounded one-shot diagnostic, not another background pool
/// or a replacement for the existing runtime FrameBudget. Even successful
/// local staging leaves all outer edges and the actual native multi-part
/// permit unproven; the caller must keep the original Deferred result.
pub fn diagnose_capacity_overflow(
    key: SnowPageKey,
    plan: &ExactFrostPagePlan<'_>,
    appearance: &SnowPageAppearance<'_>,
) -> PageOverflowReport {
    const MAX_PAGES: usize = 512;
    const MAX_TOTAL_CELLS: usize = 8 * 1024 * 1024;
    const DEADLINE: std::time::Duration = std::time::Duration::from_secs(2);
    let start = std::time::Instant::now();
    let mut report = PageOverflowReport::failed("diagnostic not started");
    report.selected = plan.selected_pages().count();
    if report.selected == 0
        || report.selected > MAX_PAGES
        || plan.unresolved_pages().next().is_some()
    {
        report.status = "unresolved selection or diagnostic page bound".into();
        return report;
    }
    let mut stager = SnowPageStager::new(SnowPageLimits {
        max_pending_chunks: 1,
        max_live_pages: MAX_PAGES,
        max_live_mesh_payload_bytes: 64 * 1024 * 1024,
        max_retained_witness_bytes: 32 * 1024 * 1024,
        max_held_cpu_mesh_bytes: 32 * 1024 * 1024,
    });
    // Real Bevy CPU asset semantics, but not the game's Assets resource:
    // nothing can extract these meshes or put them in the visible scene.
    let mut assets = Assets::<Mesh>::default();
    let run = (|| -> Result<(), String> {
        stager.begin(key, plan, &mut assets)?;
        let mut remaining = MAX_TOTAL_CELLS;
        while report.staged < report.selected {
            if start.elapsed() > DEADLINE {
                return Err("bounded diagnostic deadline, no publish".into());
            }
            if report.staged >= MAX_PAGES || remaining == 0 {
                return Err("bounded diagnostic work budget, no publish".into());
            }
            let mut frame = SnowPageFrameBudget {
                jobs_left: 1,
                cells_left: remaining.min(65_536),
                uploads_left: 1,
                finalizations_left: 1,
                upload_bytes_left: 16 * 1024 * 1024,
                entity_ops_left: 0,
            };
            let j = stager
                .next_job(key, plan, &mut frame)?
                .ok_or("diagnostic page does not fit remaining cell budget")?;
            remaining -= j.cells;
            report.scanned_cells += j.cells;
            if !stager.complete(j, j.build(plan))? {
                return Err("diagnostic page completion rejected".into());
            }
            report.peak_held_cpu_bytes = report
                .peak_held_cpu_bytes
                .max(stager.usage().held_cpu_bytes);
            if !stager.stage_completed(key, plan, appearance, &mut assets, &mut frame)? {
                return Err("bounded diagnostic upload, no publish".into());
            }
            report.staged += 1;
        }
        if start.elapsed() > DEADLINE {
            return Err("bounded diagnostic deadline before group finalize, no publish".into());
        }
        let mut frame = SnowPageFrameBudget {
            jobs_left: 0,
            cells_left: 0,
            uploads_left: 1,
            finalizations_left: 1,
            upload_bytes_left: 16 * 1024 * 1024,
            entity_ops_left: 0,
        };
        if !stager.prepare(key, plan, appearance, &mut assets, &mut frame)? {
            return Err("diagnostic group prepare rejected".into());
        }
        let p = stager
            .pending
            .get(&key.id())
            .ok_or("missing diagnostic row")?;
        report.outer_required = p
            .ready
            .as_ref()
            .ok_or("missing local diagnostic group")?
            .outer
            .len();
        report.local_group_complete = true;
        Ok(())
    })();
    if let Some(p) = stager.pending.get(&key.id()) {
        report.vertices = p.pages.values().map(|p| p.witness.vertices()).sum();
        report.indices = p.pages.values().map(|p| p.witness.indices()).sum();
    }
    let used = stager.usage();
    report.mesh_payload_bytes = used.mesh_payload_bytes;
    report.witness_bytes = used.witness_bytes;
    report.elapsed_us = start.elapsed().as_micros();
    report.status = match run {
        Ok(()) => "local group staged; outer/native multi-part permit NOT published".into(),
        Err(e) => format!("diagnostic incomplete: {e}"),
    };
    // Release every private staged asset, including partial candidates.
    stager.cancel_pending(key.id(), &mut assets);
    report.private_assets_remaining = assets.len();
    debug_assert_eq!(report.private_assets_remaining, 0);
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        global_frost_render::DirtyFrostTiles,
        layout::ForestLayout,
        planet_size::{PlanetSize, PlanetSizeProfiles},
        preview_streaming_mesh::{ChunkGeometry, ChunkMeshSpec, build_chunk_mesh},
        streaming::{ChunkLod, ChunkTicket},
        thaw::FrostSurface,
    };
    const NOMINAL: f64 = 0.15;
    fn inputs() -> (ForestTerrain, ForestLayout, ChunkGrid, FrostSurface) {
        let profiles =
            PlanetSizeProfiles::from_toml(include_str!("../../assets/balancing.toml")).unwrap();
        let p = profiles.get(PlanetSize::Small);
        let t = p.terrain(42).unwrap();
        let l = ForestLayout::new(&t, p.layout_settings()).unwrap();
        let grid = ChunkGrid::new(p.layout_settings().graph_face_side).unwrap();
        let f = FrostSurface::new_compact(t.radius_m(), p.face_resolution()).unwrap();
        (t, l, grid, f)
    }
    fn limits() -> SnowPageLimits {
        SnowPageLimits {
            max_pending_chunks: 8,
            max_live_pages: 1024,
            max_live_mesh_payload_bytes: 128 * 1024 * 1024,
            max_retained_witness_bytes: 64 * 1024 * 1024,
            max_held_cpu_mesh_bytes: 32 * 1024 * 1024,
        }
    }
    fn frame() -> SnowPageFrameBudget {
        SnowPageFrameBudget {
            jobs_left: 1,
            cells_left: 65_536,
            uploads_left: 1,
            finalizations_left: 1,
            upload_bytes_left: 8 * 1024 * 1024,
            entity_ops_left: 4096,
        }
    }
    fn world() -> (World, Handle<StandardMaterial>) {
        let mut w = World::new();
        w.insert_resource(Assets::<Mesh>::default());
        let mut materials = Assets::<StandardMaterial>::default();
        let mat = materials.add(StandardMaterial::default());
        w.insert_resource(materials);
        (w, mat)
    }
    fn geom(t: &ForestTerrain, grid: ChunkGrid, id: ChunkId, segments: u16) -> ChunkGeometry {
        build_chunk_mesh(
            t,
            grid,
            ChunkMeshSpec::new(id, grid, ChunkLod::Near, segments, [segments; 4]).unwrap(),
        )
        .unwrap()
    }
    fn key(g: &ChunkGeometry, parent: Entity, frontier: u64) -> SnowPageKey {
        SnowPageKey {
            epoch: 1,
            frontier,
            staged: false,
            parent,
            request: ChunkMeshRequest {
                ticket: ChunkTicket {
                    chunk: g.spec.id,
                    stream_epoch: 1,
                    generation: 1,
                },
                spec: g.spec,
            },
        }
    }
    fn center(g: &ChunkGeometry, x: u16, y: u16) -> DVec3 {
        let target = bevy::math::DVec2::new(f64::from(x) + 0.3, f64::from(y) + 0.3);
        let tri = g
            .earth
            .indices
            .chunks_exact(3)
            .min_by(|a, b| {
                let distance = |tri: &[u32]| {
                    let p = tri
                        .iter()
                        .map(|&i| {
                            let [x, y] = g.earth_lattice[i as usize];
                            bevy::math::DVec2::new(f64::from(x), f64::from(y))
                        })
                        .sum::<bevy::math::DVec2>()
                        / 3.;
                    p.distance_squared(target)
                };
                distance(a).total_cmp(&distance(b))
            })
            .unwrap();
        tri.iter()
            .map(|&i| g.earth.vertices[i as usize].direction)
            .sum::<DVec3>()
            .normalize()
    }
    fn plan<'a>(
        g: &'a ChunkGeometry,
        t: &ForestTerrain,
        f: &'a FrostSurface,
        dirty: &DirtyFrostTiles,
    ) -> ExactFrostPagePlan<'a> {
        let order = (0..g.earth.triangle_count()).collect::<Vec<_>>();
        ExactFrostPagePlan::new(g, t, f, NOMINAL, &order, |tri| {
            Ok(dirty.intersects_refinement(tri)?.then_some([false; 3]))
        })
        .unwrap()
    }
    fn stage_all(
        s: &mut SnowPageStager,
        key: SnowPageKey,
        plan: &ExactFrostPagePlan<'_>,
        appearance: &SnowPageAppearance<'_>,
        world: &mut World,
    ) -> usize {
        let mut jobs = 0;
        loop {
            let mut budget = frame();
            if let Some(job) = s.next_job(key, plan, &mut budget).unwrap() {
                assert_eq!(budget.jobs_left, 0);
                let r = job.build(plan);
                assert!(s.complete(job, r).unwrap());
                jobs += 1;
                // No upload permit: exactly one held result, no second job.
                let mut blocked = frame();
                blocked.uploads_left = 0;
                blocked.upload_bytes_left = 0;
                assert!(
                    !s.stage_completed(
                        key,
                        plan,
                        appearance,
                        &mut world.resource_mut::<Assets<Mesh>>(),
                        &mut blocked
                    )
                    .unwrap()
                );
                assert!(s.busy());
                assert!(s.next_job(key, plan, &mut budget).unwrap().is_none());
                assert!(
                    s.stage_completed(
                        key,
                        plan,
                        appearance,
                        &mut world.resource_mut::<Assets<Mesh>>(),
                        &mut budget
                    )
                    .unwrap()
                );
            } else {
                break;
            }
        }
        assert!(
            s.prepare(
                key,
                plan,
                appearance,
                &mut world.resource_mut::<Assets<Mesh>>(),
                &mut frame()
            )
            .unwrap()
        );
        jobs
    }
    fn row_visible(s: &SnowPageStager, id: ChunkId, w: &World) -> bool {
        s.resident_parts(id).is_some_and(|p| {
            !p.is_empty()
                && p.iter().all(|(e, h)| {
                    w.get::<Visibility>(*e) == Some(&Visibility::Inherited)
                        && w.get::<Mesh3d>(*e).is_some_and(|m| m.0 == *h)
                        && w.resource::<Assets<Mesh>>().get(h).is_some()
                })
        })
    }
    #[test]
    fn native_pages_stage_actual_assets_fail_closed_retain_and_atomically_publish() {
        let (t, l, grid, mut frost) = inputs();
        let id = grid
            .cell_for(DVec3::new(-0.63, -0.75, 0.19).normalize())
            .unwrap();
        let g = geom(&t, grid, id, 32);
        let mut s = SnowPageStager::new(limits());
        let (mut w, mat) = world();
        let parent = w.spawn((Transform::IDENTITY, Visibility::Inherited)).id();
        let k1 = key(&g, parent, 1);
        let a = center(&g, 10, 16);
        let b = center(&g, 22, 16);
        let r = (0.12 / std::f64::consts::PI).sqrt();
        let d0 = frost.apply_budgeted_disc(a, r, 0.12).unwrap();
        let d1 = frost.apply_budgeted_disc(b, r, 0.12).unwrap();
        let mut dirty = DirtyFrostTiles::from_delta(&d0).unwrap();
        dirty.merge_delta(&d1).unwrap();
        let start = std::time::Instant::now();
        let appearance = SnowPageAppearance::new(&t, &l, grid, id, g.chunk_origin_body).unwrap();
        let initial_jobs;
        let old_parts;
        {
            let p = plan(&g, &t, &frost, &dirty);
            let before_assets = w.resource::<Assets<Mesh>>().len();
            let diagnostic = diagnose_capacity_overflow(k1, &p, &appearance);
            assert!(
                diagnostic.local_group_complete
                    && diagnostic.selected == diagnostic.staged
                    && diagnostic.vertices > 0
                    && diagnostic.private_assets_remaining == 0
            );
            assert!(diagnostic.status.contains("NOT published"));
            assert_eq!(w.resource::<Assets<Mesh>>().len(), before_assets);
            println!("GLOBAL_SNOW_OVERFLOW_PRIVATE_PROBE {diagnostic:?}");
            s.begin(k1, &p, &mut w.resource_mut::<Assets<Mesh>>())
                .unwrap();
            initial_jobs = stage_all(&mut s, k1, &p, &appearance, &mut w);
            assert!(initial_jobs > 1);
            assert!(s.resident_key(id).is_none());
            assert_eq!(w.query::<&NativeExactSnowPage>().iter(&w).count(), 0);
            let current = BTreeMap::from([(id, k1)]);
            let mut no_ops = frame();
            no_ops.entity_ops_left = 0;
            assert!(
                s.publish(
                    &mut w,
                    vec![(k1, &p)],
                    &current,
                    mat.clone(),
                    &mut no_ops,
                    ()
                )
                .is_err()
            );
            assert_eq!(w.query::<&NativeExactSnowPage>().iter(&w).count(), 0);
            let published = s
                .publish(
                    &mut w,
                    vec![(k1, &p)],
                    &current,
                    mat.clone(),
                    &mut frame(),
                    (),
                )
                .unwrap();
            assert_eq!(published.len(), 1);
            assert!(row_visible(&s, id, &w));
            old_parts = s.resident_parts(id).unwrap().to_vec();
            // Every actual native upload contains the original opaque tint.
            for (_, h) in &old_parts {
                let m = w.resource::<Assets<Mesh>>().get(h).unwrap();
                assert!(
                    matches!(m.attribute(Mesh::ATTRIBUTE_COLOR),Some(bevy::mesh::VertexAttributeValues::Float32x4(v)) if v.iter().all(|c|c[3]==1.))
                );
            }
        }
        let mut usage_peak = s.usage();
        let d2 = frost.apply_budgeted_disc(a, r * 1.65, 0.12).unwrap();
        dirty.merge_delta(&d2).unwrap();
        let k2 = key(&g, parent, 2);
        let (stale_job, stale_mesh);
        {
            let p = plan(&g, &t, &frost, &dirty);
            s.begin(k2, &p, &mut w.resource_mut::<Assets<Mesh>>())
                .unwrap();
            let j = s
                .next_job(k2, &p, &mut frame())
                .unwrap()
                .expect("local changed page");
            stale_mesh = j.build(&p);
            stale_job = j;
            assert!(row_visible(&s, id, &w));
        }
        let d3 = frost.apply_budgeted_disc(a, r * 1.9, 0.12).unwrap();
        dirty.merge_delta(&d3).unwrap();
        let k3 = key(&g, parent, 3);
        {
            let p = plan(&g, &t, &frost, &dirty);
            s.begin(k3, &p, &mut w.resource_mut::<Assets<Mesh>>())
                .unwrap();
            assert!(s.next_job(k3, &p, &mut frame()).unwrap().is_none());
            assert!(!s.complete(stale_job, stale_mesh).unwrap());
            assert!(row_visible(&s, id, &w));
            let job = s.next_job(k3, &p, &mut frame()).unwrap().unwrap();
            assert!(s.complete(job, Err(RefinementError::WorkLimit)).is_err());
            assert!(
                s.prepare(
                    k3,
                    &p,
                    &appearance,
                    &mut w.resource_mut::<Assets<Mesh>>(),
                    &mut frame()
                )
                .is_err()
            );
            assert!(row_visible(&s, id, &w));
        }
        let d4 = frost.apply_budgeted_disc(a, r * 2.15, 0.12).unwrap();
        dirty.merge_delta(&d4).unwrap();
        let k4 = key(&g, parent, 4);
        let p = plan(&g, &t, &frost, &dirty);
        s.begin(k4, &p, &mut w.resource_mut::<Assets<Mesh>>())
            .unwrap();
        let rebuilt = stage_all(&mut s, k4, &p, &appearance, &mut w);
        assert!(rebuilt > 0 && rebuilt < p.selected_pages().count());
        assert!(row_visible(&s, id, &w));
        usage_peak = s.usage();
        let current = BTreeMap::from([(id, k4)]);
        let mut no_ops = frame();
        no_ops.entity_ops_left = 0;
        assert!(
            s.publish(
                &mut w,
                vec![(k4, &p)],
                &current,
                mat.clone(),
                &mut no_ops,
                ()
            )
            .is_err()
        );
        assert!(row_visible(&s, id, &w));
        let pub2 = s
            .publish(&mut w, vec![(k4, &p)], &current, mat, &mut frame(), ())
            .unwrap();
        assert_eq!(pub2.len(), 1);
        assert!(row_visible(&s, id, &w));
        assert_eq!(s.resident_key(id), Some(k4));
        let retained_entities = old_parts
            .iter()
            .filter(|(e, _)| w.get_entity(*e).is_ok())
            .count();
        assert_eq!(retained_entities, p.selected_pages().count() - rebuilt);
        assert!(
            old_parts
                .iter()
                .filter(|(e, _)| w.get_entity(*e).is_ok())
                .all(|(e, _)| w
                    .get::<NativeExactSnowPage>(*e)
                    .is_some_and(|m| m.key == k4))
        );
        assert_eq!(
            w.query::<&NativeExactSnowPage>().iter(&w).count(),
            pub2[0].parts.len()
        );
        let now = s.usage();
        println!(
            "GLOBAL_SNOW_NATIVE_PAGES jobs_initial={initial_jobs} rebuilt={rebuilt} retained_entities={retained_entities} final_parts={} pending_old_new_payload={} pending_old_new_witness={} resident_payload={} resident_witness={} elapsed_ms={}",
            pub2[0].parts.len(),
            usage_peak.mesh_payload_bytes,
            usage_peak.witness_bytes,
            now.mesh_payload_bytes,
            now.witness_bytes,
            start.elapsed().as_millis()
        );
        // Actual aggregate cap denies a completed true page before Assets.add.
        let mut tiny = SnowPageStager::new(SnowPageLimits {
            max_live_mesh_payload_bytes: 1,
            ..limits()
        });
        tiny.begin(k4, &p, &mut w.resource_mut::<Assets<Mesh>>())
            .unwrap();
        let j = tiny.next_job(k4, &p, &mut frame()).unwrap().unwrap();
        tiny.complete(j, j.build(&p)).unwrap();
        let assets_before = w.resource::<Assets<Mesh>>().len();
        assert!(
            tiny.stage_completed(
                k4,
                &p,
                &appearance,
                &mut w.resource_mut::<Assets<Mesh>>(),
                &mut frame()
            )
            .is_err()
        );
        assert_eq!(w.resource::<Assets<Mesh>>().len(), assets_before);
        assert!(row_visible(&s, id, &w));
        s.reset(&mut w);
        assert_eq!(w.query::<&NativeExactSnowPage>().iter(&w).count(), 0);
        assert_eq!(s.usage(), SnowPageUsage::default());
        assert_eq!(w.resource::<Assets<Mesh>>().len(), 0);
    }

    #[test]
    fn native_pages_outer_pair_cannot_publish_half_transaction() {
        let (t, l, grid, mut f) = inputs();
        let n = u32::from(grid.side());
        let a_id = ChunkId((n / 2) * n);
        let side = ChunkEdge::UMin;
        let b_id = grid.neighbor(a_id, side).unwrap();
        let ga = geom(&t, grid, a_id, 64);
        let gb = geom(&t, grid, b_id, 64);
        let e = ga.edge(side);
        let c = (ga.earth.vertices[e[e.len() / 2] as usize].direction
            + ga.earth.vertices[e[e.len() / 2 + 1] as usize].direction)
            .normalize();
        let d = f
            .apply_budgeted_disc(c, (0.01 / std::f64::consts::PI).sqrt(), 0.01)
            .unwrap();
        let dirty = DirtyFrostTiles::from_delta(&d).unwrap();
        let pa = plan(&ga, &t, &f, &dirty);
        let pb = plan(&gb, &t, &f, &dirty);
        let aa = SnowPageAppearance::new(&t, &l, grid, a_id, ga.chunk_origin_body).unwrap();
        let ab = SnowPageAppearance::new(&t, &l, grid, b_id, gb.chunk_origin_body).unwrap();
        let (mut w, mat) = world();
        let ea = w.spawn((Transform::IDENTITY, Visibility::Hidden)).id();
        let eb = w.spawn((Transform::IDENTITY, Visibility::Hidden)).id();
        let ka = SnowPageKey {
            staged: true,
            ..key(&ga, ea, 1)
        };
        let kb = SnowPageKey {
            staged: true,
            ..key(&gb, eb, 1)
        };
        let mut s = SnowPageStager::new(limits());
        s.begin(ka, &pa, &mut w.resource_mut::<Assets<Mesh>>())
            .unwrap();
        s.begin(kb, &pb, &mut w.resource_mut::<Assets<Mesh>>())
            .unwrap();
        let ja = stage_all(&mut s, ka, &pa, &aa, &mut w);
        let jb = stage_all(&mut s, kb, &pb, &ab, &mut w);
        let current = BTreeMap::from([(a_id, ka), (b_id, kb)]);
        assert!(
            s.pending
                .get(&a_id)
                .unwrap()
                .ready
                .as_ref()
                .unwrap()
                .outer
                .len()
                > 0
        );
        assert!(
            s.publish(
                &mut w,
                vec![(ka, &pa)],
                &current,
                mat.clone(),
                &mut frame(),
                ()
            )
            .is_err()
        );
        assert_eq!(w.query::<&NativeExactSnowPage>().iter(&w).count(), 0);
        assert!(
            s.publish_prepared_terrain_group(
                &mut w,
                vec![(ka, &pa)],
                &current,
                mat.clone(),
                &mut frame(),
                (),
                &BTreeSet::from([ea])
            )
            .is_err()
        );
        assert_eq!(w.get::<Visibility>(ea), Some(&Visibility::Hidden));
        assert_eq!(w.get::<Visibility>(eb), Some(&Visibility::Hidden));
        assert!(
            s.publish(
                &mut w,
                vec![(kb, &pb), (ka, &pa)],
                &current,
                mat.clone(),
                &mut frame(),
                ()
            )
            .is_err()
        );
        let rows = s
            .publish_prepared_terrain_group(
                &mut w,
                vec![(kb, &pb), (ka, &pa)],
                &current,
                mat,
                &mut frame(),
                (),
                &BTreeSet::from([ea, eb]),
            )
            .unwrap();
        assert_eq!(w.get::<Visibility>(ea), Some(&Visibility::Inherited));
        assert_eq!(w.get::<Visibility>(eb), Some(&Visibility::Inherited));
        assert_eq!(rows.len(), 2);
        assert!(row_visible(&s, a_id, &w) && row_visible(&s, b_id, &w));
        println!(
            "GLOBAL_SNOW_NATIVE_PAIR a_pages={ja} b_pages={jb} parts={} payload={} witness={}",
            rows.iter().map(|r| r.parts.len()).sum::<usize>(),
            s.usage().mesh_payload_bytes,
            s.usage().witness_bytes
        );
    }
}
