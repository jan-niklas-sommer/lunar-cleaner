//! E116: bounded *presentation* demand for the existing terrain owner and
//! E104 candidate queues. Does not own a mesh, LOD, collider, depth store or
//! simulation clock. The authoritative world supplies camera/player positions,
//! current requests, snapshot epoch, and per-job revisions.
use super::grid::PlanetGrid;
use crate::{
    session::{
        Players,
        types::{HexId, PlayerId},
    },
    vehicles::fleet::Fleet,
};
use bevy::math::DVec3;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const PATH_SAMPLES: usize = 5;
const LOOK_AHEAD_S: f64 = 2.5;
const MAX_VIEW_SCAN: usize = 768;
const MAX_VIEWERS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewDemand {
    pub player: PlayerId,
    /// Body-space absolute observer, not the floating-origin Transform.
    pub eye: DVec3,
    /// Body-space velocity from established player/vehicle presentation.
    pub velocity_mps: DVec3,
    /// Existing persisted/local graphics sight budget in metres.
    pub sight_m: f64,
}

/// Take the actual absolute camera and the separate connected peer's body
/// pose. A vehicle provides its confirmed forward/speed rather than using the
/// seated player's zero walking velocity. No guessed flight at spawn/rejoin.
pub fn live_view_demands(
    eye: DVec3,
    local: PlayerId,
    players: Option<&Players>,
    fleet: Option<&Fleet>,
    sight_m: f64,
) -> Vec<ViewDemand> {
    let motion = |p: &crate::session::PlayerState| {
        let v = p.vehicle.and_then(|id| fleet?.all.get(&id));
        let velocity = v.map_or_else(
            || p.motion.velocity + p.pose.pos.normalize_or_zero() * p.motion.vertical_m_s,
            |v| v.forward * v.speed,
        );
        if velocity.is_finite() {
            velocity
        } else {
            DVec3::ZERO
        }
    };
    let local_state = players.and_then(|p| p.get(local)).filter(|p| p.connected);
    let local_motion = local_state.map_or(DVec3::ZERO, motion);
    let mut views = vec![ViewDemand {
        player: local,
        eye,
        velocity_mps: local_motion,
        sight_m,
    }];
    if let Some(players) = players {
        if let Some(remote) = players.0.iter().find(|p| {
            p.connected && p.id != local && p.pose.pos.is_finite() && p.pose.pos.length() > 0.
        }) {
            let remote_eye = remote
                .vehicle
                .and_then(|id| fleet?.all.get(&id))
                .map_or(remote.pose.pos, |v| v.pos);
            if remote_eye.is_finite() && remote_eye.length() > 0. {
                views.push(ViewDemand {
                    player: remote.id,
                    eye: remote_eye,
                    velocity_mps: motion(remote),
                    sight_m,
                });
            }
        }
    }
    views
}

/// Production E210 callers supply the actual camera eye they already read.
/// Only a matching active lease for that very epoch/local observer can replace
/// its velocity. The separate physical partner demand is never modified.
pub(crate) fn live_view_demands_with_strategy(
    eye: DVec3,
    local: PlayerId,
    players: Option<&Players>,
    fleet: Option<&Fleet>,
    sight_m: f64,
    epoch: u64,
    strategy: Option<&super::strategy_camera_runtime::StrategyCameraRuntime>,
) -> Vec<ViewDemand> {
    let mut views = live_view_demands(eye, local, players, fleet, sight_m);
    if let Some(out) = strategy.and_then(|r| r.output())
        && out.binding.epoch == epoch
        && out.binding.player == local
        && out.pose.eye.distance(eye) <= 0.005_f64.max(eye.length() * 1e-7)
        && out.velocity_mps.is_finite()
        && let Some(view) = views.first_mut().filter(|v| v.player == local)
    {
        view.eye = out.pose.eye;
        view.velocity_mps = out.velocity_mps;
    }
    views
}

/// Cache only a bounded demand plan, not world state; do not walk the grid
/// each simulation tick. Heading reversal / takeoff / landing / rejoin and
/// graphics-profile changes bypass spatial hysteresis.
#[derive(Default)]
pub struct LiveStreamPlan {
    views: Vec<ViewDemand>,
    epoch: Option<u64>,
    plan: Option<StreamPlan>,
}
impl LiveStreamPlan {
    pub fn refresh(
        &mut self,
        grid: &PlanetGrid,
        epoch: u64,
        views: &[ViewDemand],
        limits: StreamLimits,
    ) -> bool {
        let changed = self.epoch != Some(epoch)
            || self.plan.as_ref().is_none_or(|p| p.limits != limits)
            || self.views.len() != views.len()
            || self.views.iter().zip(views).any(|(old, now)| {
                old.player != now.player
                    || old.sight_m != now.sight_m
                    || old.eye.distance(now.eye) > 20.
                    || old.velocity_mps.distance(now.velocity_mps) > 3.
                    || !now.eye.is_finite()
                    || !now.velocity_mps.is_finite()
            });
        if changed {
            self.plan = StreamPlan::from_viewers(grid, views, limits).ok();
            self.views = views.to_vec();
            self.epoch = Some(epoch);
        }
        changed
    }
    pub fn get(&self) -> Option<&StreamPlan> {
        self.plan.as_ref()
    }
    pub fn has_movement_or_peer(&self) -> bool {
        self.views.len() > 1
            || self
                .views
                .first()
                .is_some_and(|v| v.velocity_mps.length() > 2.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum StreamKind {
    TerrainDetail,
    Nature,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WorkKey {
    pub kind: StreamKind,
    pub field: HexId,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreamLimits {
    pub terrain_fields: usize,
    pub nature_fields: usize,
    pub pending_jobs: usize,
    pub in_flight_jobs: usize,
    pub starts_per_frame: usize,
    /// Scheduler's admission boundary, not a promise of per-job CPU/GPU time.
    pub admission_ms: f64,
}
impl Default for StreamLimits {
    fn default() -> Self {
        Self {
            terrain_fields: 64,
            nature_fields: 384,
            pending_jobs: 128,
            in_flight_jobs: 4,
            starts_per_frame: 2,
            admission_ms: 5.,
        }
    }
}
impl StreamLimits {
    fn valid(self) -> bool {
        self.terrain_fields >= MAX_VIEWERS
            && self.terrain_fields <= 256
            && self.nature_fields >= MAX_VIEWERS
            && self.nature_fields <= 1024
            && self.pending_jobs > 0
            && self.pending_jobs <= 1024
            && self.in_flight_jobs > 0
            && self.in_flight_jobs <= self.pending_jobs
            && self.starts_per_frame > 0
            && self.starts_per_frame <= self.in_flight_jobs
            && self.admission_ms.is_finite()
            && self.admission_ms > 0.0
    }
}
#[derive(Clone, Copy, Debug)]
struct Forecast {
    eye: [DVec3; PATH_SAMPLES],
    ground: [DVec3; PATH_SAMPLES],
    detail_enter: f64,
    detail_exit: f64,
    nature_enter: f64,
    nature_exit: f64,
}

fn forecast(grid: &PlanetGrid, v: ViewDemand) -> Result<Forecast, &'static str> {
    if !v.eye.is_finite()
        || !v.velocity_mps.is_finite()
        || !v.eye.length().is_finite()
        || v.eye.length() <= 0.
        || !v.velocity_mps.length().is_finite()
        || v.sight_m <= 0.
        || !v.sight_m.is_finite()
    {
        return Err("E116 invalid camera demand");
    }
    let radius = grid.radius();
    let up = v.eye.normalize();
    let altitude = v.eye.length() - radius;
    let vertical = v.velocity_mps.dot(up);
    let tangent = v.velocity_mps - up * vertical;
    let speed = tangent.length();
    let heading = tangent
        .try_normalize()
        .unwrap_or(up.any_orthonormal_vector());
    let sight = v.sight_m.clamp(35., 120.);
    let detail_enter = (sight + 45.).min(165.);
    let nature_enter = (sight * (500. / 120.)).clamp(200., 500.);
    // The trajectory exists in the same spherical body frame as PlanetGrid;
    // a reversal replaces the corridor immediately, no stale forward cache.
    let mut eye = [DVec3::ZERO; PATH_SAMPLES];
    let mut ground = eye;
    for i in 0..PATH_SAMPLES {
        let t = LOOK_AHEAD_S * i as f64 / (PATH_SAMPLES - 1) as f64;
        let angle = (speed * t).min((detail_enter + 200.).min(radius * 0.49)) / radius;
        let direction = (up * angle.cos() + heading * angle.sin()).normalize();
        let radial = (radius + altitude + vertical * t.clamp(0., LOOK_AHEAD_S)).max(radius * 0.5);
        if !radial.is_finite() {
            return Err("E116 invalid predicted radial altitude");
        }
        ground[i] = direction * radius;
        eye[i] = direction * radial;
    }
    Ok(Forecast {
        eye,
        ground,
        detail_enter,
        detail_exit: detail_enter + 50.,
        nature_enter,
        nature_exit: nature_enter * 1.15 + 32.,
    })
}

#[derive(Clone, Copy, Debug)]
struct Metric {
    current_gap: f64,
    future_gap: f64,
    first_best: usize,
}
impl Metric {
    fn new(center: DVec3, extent: f64, path: &[DVec3; PATH_SAMPLES]) -> Self {
        let gap = |pos: DVec3| (pos.distance(center) - extent).max(0.);
        let current_gap = gap(path[0]);
        let mut future_gap = current_gap;
        let mut first_best = 0;
        for (i, &p) in path.iter().enumerate().skip(1) {
            let next = gap(p);
            if next < future_gap {
                future_gap = next;
                first_best = i;
            }
        }
        Self {
            current_gap,
            future_gap,
            first_best,
        }
    }
    fn score(self) -> f64 {
        // Prefer visible now but prewarm the approaching corridor. If all
        // samples fall in one large hex, earlier time wins the tie.
        self.current_gap * 0.38 + self.future_gap * 0.62 + self.first_best as f64 * 1.5
    }
}
fn field_extent(grid: &PlanetGrid, h: HexId) -> f64 {
    let c = grid.center(h);
    grid.corners(h)
        .iter()
        .map(|p| p.distance(c) * grid.radius())
        .fold(0., f64::max)
}
fn metrics(grid: &PlanetGrid, h: HexId, v: &Forecast) -> (Metric, Metric) {
    let c = grid.center(h) * grid.radius();
    let extent = field_extent(grid, h);
    (
        Metric::new(c, extent, &v.eye),
        Metric::new(c, extent, &v.ground),
    )
}
#[derive(Clone, Copy, Debug)]
struct Ranked {
    field: HexId,
    score: f64,
}
fn sorted(mut ranks: Vec<Ranked>) -> Vec<HexId> {
    ranks.sort_by(|a, b| {
        a.score
            .total_cmp(&b.score)
            .then_with(|| a.field.cmp(&b.field))
    });
    ranks.into_iter().map(|r| r.field).collect()
}
#[derive(Clone, Debug, Default)]
struct PerViewer {
    terrain: Vec<HexId>,
    nature: Vec<HexId>,
    retain_terrain: Vec<HexId>,
    retain_nature: Vec<HexId>,
}
/// Existing full-planet low-detail shell never leaves solely because the
/// camera moves. Only its detailed owner, or rebuildable visual nature cache,
/// can be retired. BFS bounds the discovery work around both trajectories.
fn viewer_fields(grid: &PlanetGrid, v: &Forecast) -> PerViewer {
    let mut visited = BTreeSet::new();
    let mut queue = v
        .ground
        .iter()
        .map(|p| grid.hex_at(*p))
        .collect::<VecDeque<_>>();
    let mut tw = Vec::new();
    let mut nw = Vec::new();
    let mut tr = Vec::new();
    let mut nr = Vec::new();
    while visited.len() < MAX_VIEW_SCAN {
        let Some(h) = queue.pop_front() else {
            break;
        };
        if !visited.insert(h) {
            continue;
        }
        let (t, n) = metrics(grid, h, v);
        if t.future_gap > v.detail_exit && n.future_gap > v.nature_exit {
            continue;
        }
        if t.future_gap <= v.detail_enter {
            tw.push(Ranked {
                field: h,
                score: t.score(),
            });
        }
        if t.future_gap <= v.detail_exit {
            tr.push(Ranked {
                field: h,
                score: t.score(),
            });
        }
        if n.future_gap <= v.nature_enter {
            nw.push(Ranked {
                field: h,
                score: n.score(),
            });
        }
        if n.future_gap <= v.nature_exit {
            nr.push(Ranked {
                field: h,
                score: n.score(),
            });
        }
        for &neighbor in grid.neighbors(h) {
            if !visited.contains(&neighbor) {
                queue.push_back(neighbor);
            }
        }
    }
    PerViewer {
        terrain: sorted(tw),
        nature: sorted(nw),
        retain_terrain: sorted(tr),
        retain_nature: sorted(nr),
    }
}
/// Deterministic fair interleave of independent player priorities. A remote
/// player with no overlap obtains its own slots even across the planet.
fn fair_union(lists: &[Vec<HexId>], max: usize) -> Vec<HexId> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut cursors = vec![0; lists.len()];
    while out.len() < max {
        let start = out.len();
        for (i, list) in lists.iter().enumerate() {
            while let Some(&h) = list.get(cursors[i]) {
                cursors[i] += 1;
                if seen.insert(h) {
                    out.push(h);
                    break;
                }
            }
            if out.len() == max {
                break;
            }
        }
        if out.len() == start {
            break;
        }
    }
    out
}
#[derive(Clone, Debug)]
pub struct StreamPlan {
    /// Ordered requested owner fields (used directly by terrain/nature job
    /// selectors). Never use this order to change remote physics.
    pub terrain: Vec<HexId>,
    pub nature: Vec<HexId>,
    terrain_keep: Vec<HexId>,
    nature_keep: Vec<HexId>,
    forecasts: Vec<(PlayerId, Forecast)>,
    per_viewer: Vec<PerViewer>,
    limits: StreamLimits,
}
impl StreamPlan {
    pub fn from_viewers(
        grid: &PlanetGrid,
        views: &[ViewDemand],
        limits: StreamLimits,
    ) -> Result<Self, &'static str> {
        if !limits.valid() || views.is_empty() || views.len() > MAX_VIEWERS {
            return Err("E116 invalid budget/viewer count");
        }
        let mut forecasts = Vec::new();
        let mut per = Vec::new();
        let mut unique = BTreeSet::new();
        // Preserve caller order: local view first, remote second, regardless
        // of which peer is the local renderer. Actual contact work is always
        // handled before this speculative planner by the existing renderer.
        for &v in views {
            if !unique.insert(v.player) {
                return Err("E116 duplicate viewer");
            }
            let f = forecast(grid, v)?;
            per.push(viewer_fields(grid, &f));
            forecasts.push((v.player, f));
        }
        let terrain = fair_union(
            &per.iter().map(|p| p.terrain.clone()).collect::<Vec<_>>(),
            limits.terrain_fields,
        );
        let nature = fair_union(
            &per.iter().map(|p| p.nature.clone()).collect::<Vec<_>>(),
            limits.nature_fields,
        );
        let with_retention = |selected: &Vec<HexId>, near: Vec<HexId>, cap: usize| {
            let mut out = selected.clone();
            let mut seen = selected.iter().copied().collect::<BTreeSet<_>>();
            for h in near {
                if out.len() == cap {
                    break;
                }
                if seen.insert(h) {
                    out.push(h);
                }
            }
            out
        };
        let terrain_keep = with_retention(
            &terrain,
            fair_union(
                &per.iter()
                    .map(|p| p.retain_terrain.clone())
                    .collect::<Vec<_>>(),
                limits.terrain_fields,
            ),
            limits.terrain_fields,
        );
        let nature_keep = with_retention(
            &nature,
            fair_union(
                &per.iter()
                    .map(|p| p.retain_nature.clone())
                    .collect::<Vec<_>>(),
                limits.nature_fields,
            ),
            limits.nature_fields,
        );
        Ok(Self {
            terrain,
            nature,
            terrain_keep,
            nature_keep,
            forecasts,
            per_viewer: per,
            limits,
        })
    }
    pub fn wanted(&self, key: WorkKey) -> bool {
        self.order(key.kind).contains(&key.field)
    }
    pub fn order(&self, kind: StreamKind) -> &[HexId] {
        match kind {
            StreamKind::TerrainDetail => &self.terrain,
            StreamKind::Nature => &self.nature,
        }
    }
    /// Dirty already-resident nature in the hysteresis band still needs a
    /// real evaluation; admission includes that finite retain list after the
    /// actual wanted corridor, not an all-world job queue.
    pub fn keep_order(&self, kind: StreamKind) -> &[HexId] {
        match kind {
            StreamKind::TerrainDetail => &self.terrain_keep,
            StreamKind::Nature => &self.nature_keep,
        }
    }
    /// Resident detailed meshes should downgrade using the existing atomic
    /// coarse owner swap. Never despawn a planet's canonical background.
    /// Nature caches/groups may be evicted with their existing cleanup paths.
    pub fn retire(
        &self,
        kind: StreamKind,
        resident: impl IntoIterator<Item = HexId>,
    ) -> Vec<HexId> {
        let keep = match kind {
            StreamKind::TerrainDetail => &self.terrain_keep,
            StreamKind::Nature => &self.nature_keep,
        };
        let keep: BTreeSet<_> = keep.iter().chain(self.order(kind)).copied().collect();
        let victims = resident
            .into_iter()
            .filter(|h| !keep.contains(h))
            .collect::<BTreeSet<_>>();
        victims.into_iter().collect()
    }
    /// Prioritize the existing globe-wide *missing* low-detail shell queue,
    /// not a second render owner. All supplied fields remain queued. Local and
    /// remote fields are interleaved by predicted proximity, even during flight.
    pub fn order_missing_background(
        &self,
        grid: &PlanetGrid,
        missing: impl IntoIterator<Item = HexId>,
    ) -> Vec<HexId> {
        let needed = missing
            .into_iter()
            .filter(|h| (h.0 as usize) < grid.len())
            .collect::<BTreeSet<_>>();
        // A small predicted corridor comes first; do not score every
        // unloaded globally coarse field against ten trajectory points on
        // every camera turn. Preserve ALL remaining canonical owners in
        // the cheap former nearest-camera order.
        let lists = self
            .per_viewer
            .iter()
            .map(|v| {
                v.terrain
                    .iter()
                    .copied()
                    .filter(|h| needed.contains(h))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let mut out = fair_union(&lists, self.limits.terrain_fields);
        let selected = out.iter().copied().collect::<BTreeSet<_>>();
        let up = self.forecasts[0].1.eye[0].normalize_or(DVec3::Y);
        let mut rest = needed.difference(&selected).copied().collect::<Vec<_>>();
        rest.sort_by(|a, b| {
            grid.center(*b)
                .dot(up)
                .total_cmp(&grid.center(*a).dot(up))
                .then(a.cmp(b))
        });
        out.extend(rest);
        out
    }
    pub fn score_for(&self, grid: &PlanetGrid, id: PlayerId, key: WorkKey) -> Option<f64> {
        if key.field.0 as usize >= grid.len() {
            return None;
        }
        self.forecasts.iter().find(|(p, _)| *p == id).map(|(_, f)| {
            let (t, n) = metrics(grid, key.field, f);
            match key.kind {
                StreamKind::TerrainDetail => t.score(),
                StreamKind::Nature => n.score(),
            }
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub key: WorkKey,
    /// Existing owner/contact/dirty revision supplied by the actual consumer.
    /// If this changes, the old result cannot be published.
    pub source_revision: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket {
    pub request: Request,
    pub snapshot_epoch: u64,
    pub serial: u64,
}
#[derive(Clone, Debug, Default)]
pub struct Admission {
    pub cancel: Vec<Ticket>,
    pub start: Vec<Ticket>,
    /// Remaining ranked *current* requests, bounded; obsolete low-LOD work
    /// is not retained and can be regenerated from actual immutable world.
    pub waiting: Vec<Request>,
}
/// Scheduler owns only in-flight tokens. No second pending world/cache copy.
#[derive(Default)]
pub struct StreamQueue {
    epoch: Option<u64>,
    next_serial: u64,
    running: BTreeMap<WorkKey, Ticket>,
    nature_first: bool,
    remote_first: bool,
}
impl StreamQueue {
    /// Supply the current actual missing/dirty requests every admission. A
    /// dirty field revision is read, never drained or generated here.
    /// `spent_ms` is measured on the consumer's frame: no fictitious perf.
    pub fn reconcile(
        &mut self,
        epoch: u64,
        plan: &StreamPlan,
        requests: impl IntoIterator<Item = Request>,
        spent_ms: f64,
    ) -> Result<Admission, &'static str> {
        if !spent_ms.is_finite() || spent_ms < 0. {
            return Err("E116 invalid measured frame time");
        }
        let mut need = BTreeMap::<WorkKey, u64>::new();
        for r in requests {
            if match r.key.kind {
                StreamKind::TerrainDetail => plan.wanted(r.key),
                StreamKind::Nature => plan.keep_order(r.key.kind).contains(&r.key.field),
            } {
                need.entry(r.key)
                    .and_modify(|v| *v = (*v).max(r.source_revision))
                    .or_insert(r.source_revision);
            }
        }
        let stale = self
            .running
            .values()
            .copied()
            .filter(|t| {
                Some(epoch) != self.epoch
                    || need.get(&t.request.key) != Some(&t.request.source_revision)
            })
            .collect::<Vec<_>>();
        for t in &stale {
            self.running.remove(&t.request.key);
        }
        // A live graphics-budget decrease may retire excess staged jobs as
        // well. Never retain more than the new hard cap.
        let mut stale = stale;
        if self.running.len() > plan.limits.in_flight_jobs {
            let mut order = self.running.values().copied().collect::<Vec<_>>();
            order.sort_by_key(|t| {
                (
                    plan.order(t.request.key.kind)
                        .iter()
                        .position(|&h| h == t.request.key.field)
                        .unwrap_or(usize::MAX),
                    t.request.key,
                )
            });
            for t in order.into_iter().skip(plan.limits.in_flight_jobs) {
                self.running.remove(&t.request.key);
                stale.push(t);
            }
        }
        self.epoch = Some(epoch);
        let mut admission = Admission {
            cancel: stale,
            ..Default::default()
        };
        let requests_for = |kind: StreamKind| {
            let mut lists = plan
                .per_viewer
                .iter()
                .map(|view| {
                    let ranked = match kind {
                        StreamKind::TerrainDetail => &view.terrain,
                        StreamKind::Nature => &view.retain_nature,
                    };
                    ranked
                        .iter()
                        .copied()
                        .filter(|&field| {
                            let key = WorkKey { kind, field };
                            need.contains_key(&key) && !self.running.contains_key(&key)
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            if self.remote_first && lists.len() > 1 {
                lists.rotate_left(1);
            }
            fair_union(&lists, plan.limits.pending_jobs)
                .into_iter()
                .map(|field| {
                    let key = WorkKey { kind, field };
                    Request {
                        key,
                        source_revision: need[&key],
                    }
                })
                .collect::<Vec<_>>()
        };
        let terrain = requests_for(StreamKind::TerrainDetail);
        let nature = requests_for(StreamKind::Nature);
        let (a, b) = if self.nature_first {
            (nature, terrain)
        } else {
            (terrain, nature)
        };
        let mut merged = Vec::new();
        for i in 0..a.len().max(b.len()) {
            if let Some(&r) = a.get(i) {
                merged.push(r);
            }
            if let Some(&r) = b.get(i) {
                merged.push(r);
            }
        }
        let available = plan
            .limits
            .in_flight_jobs
            .saturating_sub(self.running.len());
        let starts = if spent_ms < plan.limits.admission_ms {
            plan.limits.starts_per_frame.min(available)
        } else {
            0
        };
        for request in merged.into_iter().take(plan.limits.pending_jobs) {
            if admission.start.len() < starts {
                self.next_serial = self
                    .next_serial
                    .checked_add(1)
                    .ok_or("E116 request token exhaustion")?;
                let t = Ticket {
                    request,
                    snapshot_epoch: epoch,
                    serial: self.next_serial,
                };
                self.running.insert(request.key, t);
                admission.start.push(t);
            } else {
                admission.waiting.push(request);
            }
        }
        if !admission.start.is_empty() {
            self.nature_first = !self.nature_first;
            self.remote_first = !self.remote_first;
        }
        Ok(admission)
    }
    /// Caller publishes only on true; real existing swap/dwell must still
    /// complete atomically and release any staged resources on cancellation.
    /// A canceled result or a superseded depth revision never wins a race.
    pub fn complete(&mut self, ticket: Ticket, actual_epoch: u64, actual_revision: u64) -> bool {
        if self.running.get(&ticket.request.key) != Some(&ticket) {
            return false;
        }
        self.running.remove(&ticket.request.key);
        self.epoch == Some(actual_epoch)
            && ticket.snapshot_epoch == actual_epoch
            && ticket.request.source_revision == actual_revision
    }
    pub fn in_flight(&self) -> usize {
        self.running.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{
            Balancing,
            strata::{ToolFamily, WorldSeed},
        },
        economy::ledger::Ledger,
        game::home_base::HomeBase,
        planet::{excavation::VolumeHit, regrowth::RegrowthSampler, volume_round::VolumeRound},
        session::types::{Cause, HitShape, SurfaceHit},
        tools::thermal::ThermalHit,
    };
    fn real_grid() -> PlanetGrid {
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
        PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2)
    }
    fn view(player: PlayerId, grid: &PlanetGrid, d: DVec3, velocity: DVec3) -> ViewDemand {
        ViewDemand {
            player,
            eye: d.normalize() * (grid.radius() + 18.),
            velocity_mps: velocity,
            sight_m: 120.,
        }
    }
    fn keys(plan: &StreamPlan, revision: u64) -> Vec<Request> {
        [StreamKind::TerrainDetail, StreamKind::Nature]
            .into_iter()
            .flat_map(|kind| {
                plan.order(kind).iter().map(move |&field| Request {
                    key: WorkKey { kind, field },
                    source_revision: revision,
                })
            })
            .collect()
    }

    #[test]
    fn e116_real_seed42_forest_forward_reverse_jetpack_and_flight_preserve_world() {
        let (values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = strata.unwrap().freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut volume = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
        // Native E227 tree field 899; use actual deterministic E104 candidate
        // density and authoritative depth/dirty ledger, not mock flat tiles.
        let h = HexId(899);
        let up = grid.center(h);
        let sampler = RegrowthSampler::new(
            profile.seed.decoration(),
            grid.radius(),
            profile.strata.bewuchs.clone(),
        )
        .unwrap();
        let candidates = sampler.candidates(&grid, h).unwrap().len();
        assert!(
            candidates > 10,
            "real forest field should have many candidates"
        );
        let heat = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: 1_000_000_000_000,
        };
        let hit = VolumeHit {
            thermal: heat,
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center: up,
                    radius_m: 0.03,
                },
                max_area_m2: None,
                thermal: Some(heat),
            },
        };
        let mut ledger = Ledger::default();
        let (_, receipt) = volume.process(&grid, &values, &mut ledger, &[hit]).unwrap();
        assert!(receipt.is_some());
        let before = (
            volume.simulation_tick,
            volume.removed_m3(),
            ledger.earned,
            volume.render_dirty.clone(),
            volume.net_dirty.clone(),
            volume.regrowth_dirty_fields.clone(),
        );
        let forward_field = grid.neighbors(h)[0];
        let to = grid.center(forward_field);
        let forward = (to - up * up.dot(to)).normalize();
        let back_field = grid
            .neighbors(h)
            .iter()
            .copied()
            .min_by(|a, b| {
                grid.center(*a)
                    .dot(forward)
                    .total_cmp(&grid.center(*b).dot(forward))
            })
            .unwrap();
        let limits = StreamLimits::default();
        for speed in [
            values.jetpack.lufttempo_m_pro_s,
            values.fahrzeuge["raumschiff"].flugtempo_m_pro_s.unwrap(),
        ] {
            let v = view(PlayerId::HOST, &grid, up, forward * speed);
            let r = view(PlayerId::HOST, &grid, up, -forward * speed);
            let ahead = StreamPlan::from_viewers(&grid, &[v], limits).unwrap();
            let reverse = StreamPlan::from_viewers(&grid, &[r], limits).unwrap();
            let score = |p: &StreamPlan, field| {
                p.score_for(
                    &grid,
                    PlayerId::HOST,
                    WorkKey {
                        kind: StreamKind::Nature,
                        field,
                    },
                )
                .unwrap()
            };
            assert!(
                score(&ahead, forward_field) < score(&reverse, forward_field),
                "approaching field must be queued sooner"
            );
            assert!(
                score(&reverse, back_field) < score(&ahead, back_field),
                "reversal must prewarm the reverse corridor"
            );
            for sign in [-1., 1.] {
                let mut last = Vec::new();
                for i in 0..12 {
                    let angle = sign * speed * i as f64 * 0.8 / grid.radius();
                    let d = (up * angle.cos() + forward * angle.sin()).normalize();
                    let tangent = (forward * angle.cos() - up * angle.sin()) * speed * sign;
                    let views = [
                        view(PlayerId::HOST, &grid, d, tangent),
                        view(PlayerId::GUEST, &grid, -d, -tangent),
                    ];
                    let plan = StreamPlan::from_viewers(&grid, &views, limits).unwrap();
                    assert!(
                        plan.terrain.len() <= limits.terrain_fields
                            && plan.nature.len() <= limits.nature_fields
                    );
                    assert!(
                        plan.terrain.contains(&grid.hex_at(d))
                            && plan.terrain.contains(&grid.hex_at(-d))
                    );
                    assert!(
                        plan.nature.contains(&grid.hex_at(d))
                            && plan.nature.contains(&grid.hex_at(-d))
                    );
                    assert!(plan.retire(StreamKind::Nature, last.clone()).len() <= last.len());
                    let same = StreamPlan::from_viewers(&grid, &views, limits).unwrap();
                    assert_eq!(plan.terrain, same.terrain);
                    assert_eq!(plan.nature, same.nature);
                    last = plan.nature;
                }
            }
            eprintln!(
                "E116 real field899 {candidates} deterministic candidates; speed {speed} m/s; forward/reverse corridor and opposite-player demand stable, no simulation mutation"
            );
        }
        let after = (
            volume.simulation_tick,
            volume.removed_m3(),
            ledger.earned,
            volume.render_dirty.clone(),
            volume.net_dirty.clone(),
            volume.regrowth_dirty_fields.clone(),
        );
        assert_eq!(before, after);
    }

    #[test]
    fn e116_bounded_fair_queue_reversal_epoch_and_revision_cancel() {
        let grid = real_grid();
        let dir = grid.center(HexId(899));
        let v = [
            view(PlayerId::HOST, &grid, dir, DVec3::ZERO),
            view(PlayerId::GUEST, &grid, -dir, DVec3::ZERO),
        ];
        let limits = StreamLimits {
            terrain_fields: 4,
            nature_fields: 4,
            pending_jobs: 3,
            in_flight_jobs: 2,
            starts_per_frame: 1,
            admission_ms: 5.,
        };
        let p = StreamPlan::from_viewers(&grid, &v, limits).unwrap();
        let req = keys(&p, 1);
        let mut q = StreamQueue::default();
        let a = q.reconcile(5, &p, req.clone(), 0.).unwrap();
        assert_eq!(a.start.len(), 1);
        assert_eq!(a.waiting.len(), 2);
        let local = a.start[0];
        assert_eq!(local.request.key.field, grid.hex_at(dir));
        assert!(q.complete(local, 5, 1));
        // Even if the local field is dirty again before every frame, the
        // opposite client gets first admission on the next turn.
        let b = q.reconcile(5, &p, req.clone(), 0.).unwrap();
        assert_eq!(b.start.len(), 1);
        let remote = b.start[0];
        assert_eq!(remote.request.key.field, grid.hex_at(-dir));
        let c = q.reconcile(5, &p, req.clone(), 6.).unwrap();
        assert!(c.start.is_empty() && c.cancel.is_empty());
        assert_eq!(q.in_flight(), 1);
        let stale = q.reconcile(6, &p, req.clone(), 6.).unwrap();
        assert_eq!(stale.cancel, vec![remote]);
        assert_eq!(q.in_flight(), 0);
        assert!(!q.complete(remote, 6, 1));
        let d = q.reconcile(6, &p, req.clone(), 0.).unwrap().start[0];
        let changed = q.reconcile(6, &p, keys(&p, 2), 0.).unwrap();
        assert!(changed.cancel.contains(&d));
        assert!(!q.complete(d, 6, 2));
        let ticket = changed.start[0];
        assert!(!q.complete(ticket, 6, 3)); // actual dirty revision changed during job
        let single_initial = StreamPlan::from_viewers(&grid, &v[..1], limits).unwrap();
        let mut q = StreamQueue::default();
        let old = q
            .reconcile(7, &single_initial, keys(&single_initial, 1), 0.)
            .unwrap()
            .start[0];
        let distant = StreamPlan::from_viewers(&grid, &v[1..], limits).unwrap();
        let far = q.reconcile(7, &distant, keys(&distant, 1), 0.).unwrap();
        assert!(far.cancel.contains(&old));
        assert!(!q.complete(old, 7, 1));
        assert_eq!(
            distant
                .retire(StreamKind::Nature, single_initial.nature.clone())
                .len(),
            single_initial.nature.len()
        );
        assert_eq!(
            distant
                .retire(StreamKind::TerrainDetail, single_initial.terrain.clone())
                .len(),
            single_initial.terrain.len()
        );
        // Retiring a detailed owner never removes its canonical shell ID.
        let all = p.order_missing_background(&grid, grid.ids());
        assert_eq!(all.len(), grid.len());
        assert_eq!(
            all.into_iter().collect::<BTreeSet<_>>(),
            grid.ids().collect()
        );
        assert!(q.in_flight() <= limits.in_flight_jobs);
    }

    #[test]
    fn e116_bad_inputs_and_dynamic_budget_reduction() {
        let grid = real_grid();
        let d = grid.center(HexId(899));
        let v = view(PlayerId::HOST, &grid, d, DVec3::ZERO);
        assert!(
            StreamPlan::from_viewers(
                &grid,
                &[ViewDemand {
                    eye: DVec3::ZERO,
                    ..v
                }],
                StreamLimits::default()
            )
            .is_err()
        );
        assert!(StreamPlan::from_viewers(&grid, &[v, v], StreamLimits::default()).is_err());
        assert!(
            StreamPlan::from_viewers(
                &grid,
                &[ViewDemand {
                    velocity_mps: DVec3::NAN,
                    ..v
                }],
                StreamLimits::default()
            )
            .is_err()
        );
        let limits = StreamLimits {
            starts_per_frame: 2,
            in_flight_jobs: 2,
            ..Default::default()
        };
        let mut queue = StreamQueue::default();
        let p = StreamPlan::from_viewers(&grid, &[v], limits).unwrap();
        assert_eq!(
            queue.reconcile(1, &p, keys(&p, 3), 0.).unwrap().start.len(),
            2
        );
        let smaller = StreamPlan::from_viewers(
            &grid,
            &[v],
            StreamLimits {
                in_flight_jobs: 1,
                starts_per_frame: 1,
                ..limits
            },
        )
        .unwrap();
        let update = queue.reconcile(1, &smaller, keys(&smaller, 3), 0.).unwrap();
        assert_eq!(update.cancel.len(), 1);
        assert_eq!(queue.in_flight(), 1);
        assert!(
            queue
                .reconcile(1, &smaller, keys(&smaller, 3), f64::NAN)
                .is_err()
        );
    }
}
