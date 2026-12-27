//! Volume transfer (including independent volatile pose credits in protocol 6). Full baselines and absolute sparse updates are
//! distinct generations. At most one immutable logical transfer is in flight;
//! newer host changes coalesce in VolumeRound's independent network dirty sets.
//! The guest requests bounded pages/precise missing tile keys and never
//! evaluates heat or books income locally.
use super::sync::pose::{GuestPose, HostPose, PoseFrame, PoseId};
use crate::{
    balancing::Balancing,
    economy::{ledger::Ledger, volume::VolumeAccountingUpdate},
    game::home_base::HomeBase,
    planet::{
        depth_store::MAX_PATCH_BYTES, excavation::FieldLedger, grid::PlanetGrid, ice::IceWorld,
        patch::PatchKey, volume_round::VolumeRound,
    },
    player::jetpack::Jetpacks,
    save::{
        self,
        depth::{
            BoundedVec, MAX_SAVE_PAYLOAD, TileBatch, TileKey, TileRecord, TileWriter, checksum,
        },
        format_v4::{self, SaveSnapshot, SavedWorld, VolumeSave},
    },
    session::{self, types::*, *},
    shop::Inventory,
    vehicles::fleet::Fleet,
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub(crate) const PAGE_BYTES: usize = 4 << 20;
const MAX_DELTA_BYTES: usize = 16 << 20;
const MAX_META_BYTES: usize = 8 << 20;
const MAX_TILES: usize = 8192;
const MAX_FIELDS: usize = 8192;
const TILE_CREDIT: usize = 64;
const RETRY_AFTER: Duration = Duration::from_secs(2);
const HOST_TIMEOUT: Duration = Duration::from_secs(12);
// E90 full endgame can require thousands of independent exact generated
// field denominator validations after the final byte has arrived. Separate
// transfer idle timeout from an immutable, hard staging deadline. 600s is
// a conservative engineering bound, not a measured full-scale join time.
const TRANSFER_HARD_TIMEOUT: Duration = Duration::from_secs(600);
const STAGING_HARD_TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TransferId {
    pub epoch: u64,
    pub seq: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Key {
    hex: u32,
    x: i16,
    y: i16,
}
impl From<PatchKey> for Key {
    fn from(k: PatchKey) -> Self {
        Self {
            hex: k.hex.0,
            x: k.x,
            y: k.y,
        }
    }
}
impl From<Key> for PatchKey {
    fn from(k: Key) -> Self {
        Self {
            hex: HexId(k.hex),
            x: k.x,
            y: k.y,
        }
    }
}
impl From<Key> for TileKey {
    fn from(k: Key) -> Self {
        Self {
            hex: k.hex,
            x: k.x,
            y: k.y,
        }
    }
}
impl From<TileKey> for Key {
    fn from(k: TileKey) -> Self {
        Self {
            hex: k.hex,
            x: k.x,
            y: k.y,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Page {
    id: TransferId,
    index: u32,
    digest: u64,
    bytes: Vec<u8>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct SnapshotOffer {
    id: TransferId,
    total_len: u32,
    digest: u64,
    first: Page,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct TileDescriptor {
    key: Key,
    len: u32,
    digest: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct DeltaMeta {
    id: TransferId,
    simulation_tick: u64,
    fields: Vec<(HexId, FieldLedger)>,
    accounting: VolumeAccountingUpdate,
    states: Vec<StateBlob>,
    manifest: Vec<TileDescriptor>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct DeltaOffer {
    meta: DeltaMeta,
    digest: u64,
    first: Vec<u8>,
}
#[cfg(test)]
impl DeltaOffer {
    /// Test-only inspect immutable real atomic payload without changing it.
    pub(super) fn has_pose_states_and_tiles(&self) -> bool {
        !self.meta.manifest.is_empty()
            && ["spieler", "flotte"]
                .into_iter()
                .all(|key| self.meta.states.iter().any(|blob| blob.key == key))
    }
    /// Deliberately omit the inline credit on the real transport path. Test
    /// code keeps the immutable host transfer alive for precise repair.
    pub(super) fn omit_inline_tiles(&mut self) -> usize {
        let n = self.meta.manifest.len();
        self.first = TileWriter::new(PAGE_BYTES, MAX_PATCH_BYTES)
            .unwrap()
            .finish();
        n
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) enum HostFrame {
    Snapshot(SnapshotOffer),
    Page(Page),
    Delta(DeltaOffer),
    Tiles { id: TransferId, block: Vec<u8> },
    Ready(TransferId),
    Error(String),
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) enum GuestFrame {
    Page {
        id: TransferId,
        index: u32,
    },
    Tiles {
        id: TransferId,
        keys: Vec<Key>,
    },
    Complete(TransferId),
    /// All snapshot bytes and the total checksum have arrived. This is not
    /// permission to control, and cannot extend the hard staging deadline.
    Staging(TransferId),
}

fn encode_tiles(
    id: TransferId,
    tiles: &BTreeMap<Key, Vec<u8>>,
    keys: &[Key],
) -> Result<Vec<u8>, String> {
    if keys.len() > TILE_CREDIT || keys.windows(2).any(|p| p[0] >= p[1]) {
        return Err("Ungültige Kachel-Nachforderung.".into());
    }
    let mut writer = TileWriter::new(PAGE_BYTES, MAX_PATCH_BYTES)?;
    for &key in keys {
        let bytes = tiles
            .get(&key)
            .ok_or("Kachel wurde in diesem Delta nicht angekündigt.")?;
        writer.push(TileRecord {
            key: key.into(),
            revision: id.seq,
            payload: bytes,
        })?;
    }
    Ok(writer.finish())
}

fn page(id: TransferId, bytes: &[u8], index: u32) -> Result<Page, String> {
    let start = (index as usize)
        .checked_mul(PAGE_BYTES)
        .ok_or("Seitenindex überläuft.")?;
    if start >= bytes.len() {
        return Err("Unbekannte Snapshot-Seite.".into());
    }
    let payload = &bytes[start..(start + PAGE_BYTES).min(bytes.len())];
    Ok(Page {
        id,
        index,
        digest: checksum(payload),
        bytes: payload.to_vec(),
    })
}
enum Outgoing {
    Snapshot {
        bytes: Option<Vec<u8>>,
        next_page: u32,
        total_pages: u32,
    },
    Delta(BTreeMap<Key, Vec<u8>>),
}
struct Pending {
    id: TransferId,
    body: Outgoing,
    touched: Instant,
    began: Instant,
    staging_since: Option<Instant>,
}
impl Pending {
    fn timed_out(&self) -> bool {
        match self.staging_since {
            Some(t) => t.elapsed() > STAGING_HARD_TIMEOUT,
            None => {
                self.touched.elapsed() > HOST_TIMEOUT
                    || self.began.elapsed() > TRANSFER_HARD_TIMEOUT
            }
        }
    }
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    #[default]
    Baseline,
    Catchup,
    Live,
}
#[derive(Default)]
pub(crate) struct HostDepth {
    epoch: u64,
    phase: Phase,
    pending: Option<Pending>,
    pub ready: bool,
    pub bytes: usize,
    started: Option<Instant>,
    pose: HostPose,
    last_rule_head: Option<session::mode::RuleRevisionHead>,
    last_station:Option<crate::game::station_runtime::StationWire>,
    last_geology_seq:Option<u64>,
    last_sandbox: Option<crate::game::sandbox::Snapshot>,
    last_upgrades:Option<crate::vehicles::upgrade_runtime::UpgradeWire>,
}
impl HostDepth {
    pub fn reset(&mut self) {
        self.pending = None;
        self.phase = Phase::Baseline;
        self.ready = false;
        self.bytes = 0;
        self.started = None;
        self.pose = HostPose::default();
        self.last_rule_head = None;
        self.last_station=None;
        self.last_geology_seq=None;
        self.last_sandbox = None;
        self.last_upgrades=None;
    }
    pub(super) fn upgrades_changed(&self,world:&World)->bool{crate::vehicles::upgrade_runtime::host_changed(world,self.last_upgrades.as_ref())}
    pub(super) fn station_changed(&self,world:&World)->bool{
        crate::game::station_runtime::host_station_changed(world,self.last_station.as_ref())
    }
    pub(super) fn sandbox_changed(&self,world:&World)->bool {
        world.get_resource::<crate::game::sandbox::SandboxReplica>().and_then(|r|r.0.as_ref())!=self.last_sandbox.as_ref()
    }
    pub(super) fn rule_revision_changed(&self, world:&World)->bool {
        session::rules::revision_head(world).is_some_and(|head|head.revision>0&&Some(head)!=self.last_rule_head)
    }
    pub(super) fn next_pose(&mut self, world: &World) -> Option<PoseFrame> {
        if !self.ready || !self.pending() {
            return None;
        }
        let tick = world.resource::<IceWorld>().volume()?.simulation_tick;
        self.pose.next(world, self.epoch, tick)
    }
    pub(super) fn pose_ack(&mut self, id: PoseId) {
        self.pose.ack(id);
    }
    pub(super) fn pose_refresh_needed(&self) -> bool {
        self.pose.refresh_needed()
    }
    pub(super) fn pose_atomic_captured(&mut self) {
        self.pose.atomic_captured();
    }
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
    pub fn timed_out(&self) -> bool {
        self.pending.as_ref().is_some_and(Pending::timed_out)
    }
    #[cfg(test)]
    pub(crate) fn staging_confirmed_for_test(&self) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|p| p.staging_since.is_some())
    }
    pub fn needs_catchup(&self) -> bool {
        self.phase == Phase::Catchup
    }
    pub fn start_snapshot(
        &mut self,
        world: &mut World,
        mut states: Vec<StateBlob>,
        seq: u64,
    ) -> Result<HostFrame, String> {
        self.reset();
        self.epoch = self
            .epoch
            .checked_add(1)
            .ok_or("Netzgeneration überläuft.")?;
        let id = TransferId {
            epoch: self.epoch,
            seq,
        };
        self.started = Some(Instant::now());
        let volume = world
            .resource::<IceWorld>()
            .volume()
            .ok_or("Keine Volumenrunde.")?;
        let saved = VolumeSave::from_excavation(
            &volume.profile,
            &volume.excavation,
            &volume.accounting,
            volume.simulation_tick,
        )?;
        session::append_campaign_snapshot(world, &mut states)?;
        session::mode::append_active(world,&mut states)?;
        session::append_expedition(world,&mut states)?;
        let station=crate::game::station_runtime::append_host_station(world,&mut states,None,true)?;
        crate::economy::geology_income::append_state_blob(world,&mut states)?;
        let geology_seq=volume.geology_income.as_ref().map(|g|g.last_seq());
        let sandbox=crate::game::sandbox::append_host(world,&mut states,volume.simulation_tick)?;
        let upgrades=crate::vehicles::upgrade_runtime::append_host(world,&mut states,None,true)?;
        if let Some(research) = crate::economy::research::replica_blob(world) {
            if !states.iter().any(|b| b.key == research.key) {
                states.push(research);
            }
        }
        let bytes = format_v4::encode_payload(&SaveSnapshot {
            balancing: world.resource::<Balancing>().clone(),
            states,
            world: SavedWorld::Volume(saved),
        })?;
        let offer = SnapshotOffer {
            id,
            total_len: u32::try_from(bytes.len()).map_err(|_| "Snapshot zu groß.")?,
            digest: checksum(&bytes),
            first: page(id, &bytes, 0)?,
        };
        let total_pages = bytes.len().div_ceil(PAGE_BYTES) as u32;
        let now = Instant::now();
        self.pending = Some(Pending {
            id,
            body: Outgoing::Snapshot {
                bytes: Some(bytes),
                next_page: 1,
                total_pages,
            },
            touched: now,
            began: now,
            staging_since: None,
        });
        self.last_sandbox=sandbox;
        self.last_rule_head=session::rules::revision_head(world);
        self.last_station=station;
        self.last_geology_seq=geology_seq;
        self.last_upgrades=upgrades;
        clear_dirty(world);
        Ok(HostFrame::Snapshot(offer))
    }
    /// Serialize only dirty absolute tiles and affected field/account rows.
    /// No complete map at each tick. A finished field implicitly clears its
    /// previous tiles, which need not be transmitted one by one.
    pub fn start_delta(
        &mut self,
        world: &mut World,
        mut states: Vec<StateBlob>,
        seq: u64,
    ) -> Result<HostFrame, String> {
        session::append_expedition_delta(world,&mut states)?;
        let station=crate::game::station_runtime::append_host_station(world,&mut states,self.last_station.as_ref(),false)?;
        let upgrades=crate::vehicles::upgrade_runtime::append_host(world,&mut states,self.last_upgrades.as_ref(),false)?;
        let rule_head=super::mode_sync::append_delta(world,&mut states,self.last_rule_head)?;
        let id = TransferId {
            epoch: self.epoch,
            seq,
        };
        let volume = world
            .resource::<IceWorld>()
            .volume()
            .ok_or("Keine Volumenrunde.")?;
        if volume.net_dirty.len() > MAX_TILES || volume.net_dirty_fields.len() > MAX_FIELDS {
            return Err("Volumenänderungen benötigen einen neuen Snapshot.".into());
        }
        let fields: Vec<_> = volume
            .net_dirty_fields
            .iter()
            .map(|&h| {
                volume
                    .excavation
                    .field(h)
                    .cloned()
                    .map(|f| (h, f))
                    .ok_or("Fehlende Feldbilanz.")
            })
            .collect::<Result<_, _>>()?;
        let field_ids: Vec<_> = fields.iter().map(|(h, _)| *h).collect();
        let accounting = volume.accounting.update(&field_ids);
        let geology_seq=volume.geology_income.as_ref().map(|g|g.last_seq());
        if geology_seq!=self.last_geology_seq {
            if geology_seq<self.last_geology_seq {return Err("E128 active geology audit changed without a new world snapshot".into());}
            crate::economy::geology_income::append_state_blob(world,&mut states)?;
        }
        let mut tiles = BTreeMap::new();
        let mut total = 0usize;
        for &key in &volume.net_dirty {
            if volume.excavation.is_complete(key.hex) {
                continue;
            }
            let bytes = volume.excavation.depth().snapshot_patch(key);
            total = total
                .checked_add(bytes.len() + 28)
                .filter(|n| *n <= MAX_DELTA_BYTES)
                .ok_or("Volumendelta überschreitet das Speicherlimit.")?;
            tiles.insert(Key::from(key), bytes);
        }
        let manifest = tiles
            .iter()
            .map(|(&key, b)| TileDescriptor {
                key,
                len: b.len() as u32,
                digest: checksum(b),
            })
            .collect();
        let sandbox=crate::game::sandbox::append_host(world,&mut states,volume.simulation_tick)?;
        let meta = DeltaMeta {
            id,
            simulation_tick: volume.simulation_tick,
            fields,
            accounting,
            states,
            manifest,
        };
        let meta_bytes = postcard::to_io(&meta, BoundedVec::new(MAX_META_BYTES))
            .map_err(|e| format!("Volumenmetadaten zu groß: {e}"))?
            .into_inner();
        let digest = checksum(&meta_bytes);
        let keys: Vec<_> = tiles.keys().take(TILE_CREDIT).copied().collect();
        let first = encode_tiles(id, &tiles, &keys)?;
        let now = Instant::now();
        self.pending = Some(Pending {
            id,
            body: Outgoing::Delta(tiles),
            touched: now,
            began: now,
            staging_since: None,
        });
        self.last_sandbox=sandbox;
        self.last_rule_head=rule_head;
        self.last_station=station;
        self.last_geology_seq=geology_seq;
        self.last_upgrades=upgrades;
        clear_dirty(world);
        Ok(HostFrame::Delta(DeltaOffer {
            meta,
            digest,
            first,
        }))
    }
    /// Only the exact immutable generation can be acknowledged or repaired.
    pub fn answer(&mut self, request: GuestFrame) -> Result<Option<HostFrame>, String> {
        let Some(pending) = self.pending.as_mut() else {
            return Ok(None);
        };
        let request_id = match &request {
            GuestFrame::Complete(id) | GuestFrame::Staging(id) => *id,
            GuestFrame::Page { id, .. } | GuestFrame::Tiles { id, .. } => *id,
        };
        if pending.id != request_id {
            return Ok(None);
        }
        if pending.timed_out() {
            return Err("Netztransfer-Frist abgelaufen.".into());
        }
        match request {
            GuestFrame::Page { id, index } => {
                let Outgoing::Snapshot {
                    bytes: Some(bytes),
                    next_page,
                    total_pages,
                } = &mut pending.body
                else {
                    return Ok(None);
                };
                // Allow retries of offered pages, never skipping a credit
                // to fake having received the complete transfer.
                if index > *next_page || index >= *total_pages {
                    return Err("Unbekannte oder übersprungene Snapshot-Seite.".into());
                }
                let p = page(id, bytes, index)?;
                if index == *next_page {
                    *next_page += 1;
                }
                pending.touched = Instant::now();
                Ok(Some(HostFrame::Page(p)))
            }
            GuestFrame::Tiles { id, keys } => {
                let Outgoing::Delta(tiles) = &pending.body else {
                    return Ok(None);
                };
                if keys.is_empty() {
                    return Ok(None);
                }
                let block = encode_tiles(id, tiles, &keys)?;
                pending.touched = Instant::now();
                Ok(Some(HostFrame::Tiles { id, block }))
            }
            GuestFrame::Staging(id) => {
                let Outgoing::Snapshot {
                    bytes,
                    next_page,
                    total_pages,
                } = &mut pending.body
                else {
                    return Err("Staging-Bestätigung gehört nur zu vollständigem Snapshot.".into());
                };
                if *next_page != *total_pages {
                    return Err("Staging vor vollständigen Snapshot-Seiten.".into());
                }
                if pending.staging_since.is_none() {
                    pending.staging_since = Some(Instant::now());
                    *bytes = None; // guest verified whole immutable payload; release host copy
                    info!(
                        "Koop-Volumen Generation {} wird vollständig validiert",
                        id.epoch
                    );
                }
                // Duplicate claims must NOT reset the fixed deadline.
                Ok(None)
            }
            GuestFrame::Complete(id) => {
                if matches!(&pending.body, Outgoing::Snapshot { .. })
                    && pending.staging_since.is_none()
                {
                    return Err("Snapshot-Übernahme ohne Staging-Bestätigung.".into());
                }
                let pending = self.pending.take().unwrap();
                match pending.body {
                    Outgoing::Snapshot { .. } => {
                        self.phase = Phase::Catchup;
                        Ok(None)
                    }
                    Outgoing::Delta(_) if self.phase == Phase::Catchup => {
                        self.phase = Phase::Live;
                        self.ready = true;
                        info!(
                            "Koop-Volumen Steuerung bereit: Generation {}, Delta {}, {} Bytes, {:.3}s",
                            id.epoch,
                            id.seq,
                            self.bytes,
                            self.started.map_or(0.0, |t| t.elapsed().as_secs_f64())
                        );
                        Ok(Some(HostFrame::Ready(id)))
                    }
                    Outgoing::Delta(_) => Ok(None),
                }
            }
        }
    }
}

/// Dirty keys are only a coalescing index, never the canonical state. If
/// replication waits longer than this budget, discard the index and schedule
/// a fresh baseline containing *all* changes from the authoritative store.
pub(crate) fn backlog_over_limit(world: &World) -> bool {
    world
        .resource::<IceWorld>()
        .volume()
        .is_some_and(|v| v.net_dirty.len() > MAX_TILES || v.net_dirty_fields.len() > MAX_FIELDS)
}

pub(crate) fn clear_dirty(world: &mut World) {
    if let Some(mut ice) = world.get_resource_mut::<IceWorld>()
        && let Some(v) = ice.volume_mut()
    {
        v.net_dirty.clear();
        v.net_dirty_fields.clear();
    }
}

struct IncomingSnapshot {
    id: TransferId,
    total: usize,
    digest: u64,
    bytes: Vec<u8>,
}
impl IncomingSnapshot {
    fn new(offer: &SnapshotOffer) -> Result<Self, String> {
        let total = offer.total_len as usize;
        if total == 0
            || total > MAX_SAVE_PAYLOAD
            || offer.id.epoch == 0
            || offer.first.id != offer.id
            || offer.first.index != 0
        {
            return Err("Ungültiges Snapshot-Angebot.".into());
        }
        Ok(Self {
            id: offer.id,
            total,
            digest: offer.digest,
            bytes: Vec::new(),
        })
    }
    fn next_index(&self) -> u32 {
        (self.bytes.len() / PAGE_BYTES) as u32
    }
    fn add(&mut self, p: Page) -> Result<(), String> {
        if p.id != self.id
            || p.index != self.next_index()
            || p.bytes.len() != (self.total - self.bytes.len()).min(PAGE_BYTES)
            || p.bytes.is_empty()
            || checksum(&p.bytes) != p.digest
        {
            return Err("Fehlende oder beschädigte Snapshot-Seite.".into());
        }
        let next = self.bytes.len() + p.bytes.len();
        if next > self.bytes.capacity() {
            let target = self
                .bytes
                .capacity()
                .saturating_mul(2)
                .max(next)
                .min(self.total);
            self.bytes
                .try_reserve_exact(target - self.bytes.len())
                .map_err(|_| "Snapshot hat nicht genügend Speicher.")?;
        }
        self.bytes.extend_from_slice(&p.bytes);
        Ok(())
    }
    fn complete(&self) -> bool {
        self.bytes.len() == self.total
    }
}
struct IncomingDelta {
    meta: DeltaMeta,
    tiles: BTreeMap<Key, Vec<u8>>,
}
impl IncomingDelta {
    fn new(meta: DeltaMeta, digest: u64) -> Result<Self, String> {
        if meta.id.epoch == 0
            || meta.fields.len() > MAX_FIELDS
            || meta.manifest.len() > MAX_TILES
            || meta.fields.windows(2).any(|w| w[0].0 >= w[1].0)
            || meta.manifest.windows(2).any(|w| w[0].key >= w[1].key)
        {
            return Err("Ungültiges Tiefendelta-Manifest.".into());
        }
        let mut total = 0usize;
        for desc in &meta.manifest {
            if desc.len == 0
                || desc.len as usize > MAX_PATCH_BYTES
                || meta
                    .fields
                    .binary_search_by_key(&HexId(desc.key.hex), |(h, _)| *h)
                    .is_err()
            {
                return Err("Ungültige Kachelangabe im Delta.".into());
            }
            total = total
                .checked_add(desc.len as usize + 28)
                .filter(|n| *n <= MAX_DELTA_BYTES)
                .ok_or("Tiefendelta überschreitet das Speicherlimit.")?;
        }
        let encoded = postcard::to_io(&meta, BoundedVec::new(MAX_META_BYTES))
            .map_err(|_| "Tiefendelta-Metadaten zu groß.")?
            .into_inner();
        if checksum(&encoded) != digest {
            return Err("Tiefendelta-Metadaten-Prüfsumme falsch.".into());
        }
        Ok(Self {
            meta,
            tiles: BTreeMap::new(),
        })
    }
    /// DPT1 verifies each key/revision and checksum before any installed
    /// records. The manifest also binds the canonical contents to this batch.
    fn add(&mut self, bytes: &[u8]) -> Result<(), String> {
        let batch = TileBatch::decode(bytes, PAGE_BYTES, MAX_PATCH_BYTES)?;
        if batch.count() as usize > TILE_CREDIT {
            return Err("Zu viele Kacheln in einer Netzseite.".into());
        }
        for record in batch.iter() {
            let key = Key::from(record.key);
            let d = self
                .meta
                .manifest
                .binary_search_by_key(&key, |d| d.key)
                .ok()
                .map(|i| &self.meta.manifest[i])
                .ok_or("Nicht angekündigte Tiefenkachel.")?;
            if record.revision != self.meta.id.seq
                || record.payload.len() != d.len as usize
                || checksum(record.payload) != d.digest
            {
                return Err("Tiefenkachel passt nicht zu Delta oder Revision.".into());
            }
        }
        for r in batch.iter() {
            self.tiles
                .entry(Key::from(r.key))
                .or_insert_with(|| r.payload.to_vec());
        }
        Ok(())
    }
    fn missing(&self) -> Vec<Key> {
        self.meta
            .manifest
            .iter()
            .filter(|d| !self.tiles.contains_key(&d.key))
            .take(TILE_CREDIT)
            .map(|d| d.key)
            .collect()
    }
    fn complete(&self) -> bool {
        self.tiles.len() == self.meta.manifest.len()
    }
}
enum Incoming {
    Snapshot(IncomingSnapshot),
    Delta(IncomingDelta),
}
impl Incoming {
    fn request(&self) -> GuestFrame {
        match self {
            Self::Snapshot(s) => GuestFrame::Page {
                id: s.id,
                index: s.next_index(),
            },
            Self::Delta(d) => GuestFrame::Tiles {
                id: d.meta.id,
                keys: d.missing(),
            },
        }
    }
}
/// The exact local generation captured when the authenticated transfer is
/// checksum-complete. A newly selected world/role/session cannot acquire it.
#[derive(Clone, Copy, Debug)]
struct StageGuard {
    epoch: u64,
    state: GameState,
    role: Role,
    player: PlayerId,
}
impl StageGuard {
    fn capture(world: &World) -> Self {
        Self {
            epoch: world.resource::<SnapshotEpoch>().0,
            state: *world.resource::<State<GameState>>().get(),
            role: *world.resource::<Role>(),
            player: world.resource::<LocalPlayer>().0,
        }
    }
    fn current(self, world: &World) -> bool {
        self.epoch == world.resource::<SnapshotEpoch>().0
            && self.state == *world.resource::<State<GameState>>().get()
            && self.role == *world.resource::<Role>()
            && self.player == world.resource::<LocalPlayer>().0
            && matches!(
                world.resource::<NextState<GameState>>(),
                NextState::Unchanged
            )
    }
}
struct PendingStage {
    incoming: IncomingSnapshot,
    guard: StageGuard,
    since: Instant,
}
/// A lease belongs to exactly one GuestDepth connection generation. Dropping
/// it on reset/leave/new offer cancels computation but does not detach another
/// worker to contend with it. The persistent per-App slot is reaped separately.
struct StageLease {
    serial: u64,
    id: TransferId,
    guard: StageGuard,
    since: Instant,
    cancel: Arc<AtomicBool>,
    polls: u64,
    max_poll_ms: f64,
}
impl Drop for StageLease {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}
struct RunningStage {
    serial: u64,
    cancel: Arc<AtomicBool>,
    handle: JoinHandle<Result<PreparedVolumeSnapshot, String>>,
}
#[derive(Resource, Default)]
pub(crate) struct SnapshotWorkers {
    serial: u64,
    running: Option<RunningStage>,
}
impl Drop for SnapshotWorkers {
    fn drop(&mut self) {
        if let Some(job) = &self.running {
            job.cancel.store(true, Ordering::Release);
        }
    }
}
impl SnapshotWorkers {
    fn reap_abandoned(&mut self) {
        if self
            .running
            .as_ref()
            .is_some_and(|job| job.cancel.load(Ordering::Acquire) && job.handle.is_finished())
        {
            let job = self.running.take().unwrap();
            let _ = job.handle.join();
        }
    }
    fn idle(&mut self) -> bool {
        self.reap_abandoned();
        self.running.is_none()
    }
    fn start(
        &mut self,
        pending: PendingStage,
        registry: Replication,
        context: crate::test_world::Context,
    ) -> Result<StageLease, String> {
        if !self.idle() {
            return Err("Vorherige Volumenpruefung wird noch abgebrochen.".into());
        }
        let serial = self
            .serial
            .checked_add(1)
            .ok_or("Volumen-Staging-Generation uebergelaufen.")?;
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        let id = pending.incoming.id;
        let guard = pending.guard;
        let since = pending.since;
        let bytes = pending.incoming.bytes;
        let handle = thread::Builder::new()
            .name("eisplanet-snapshot-staging".into())
            .spawn(move || {
                ensure_not_canceled(&token)?;
                // No borrow of live ECS, no GPU/assets, scopes or connection.
                // Registry functions decode only ordinary replicated resources.
                let mut registry_only = World::new();
                registry_only.insert_resource(registry);
                registry_only.insert_resource(context);
                let snapshot = format_v4::decode_payload(&bytes)?;
                drop(bytes);
                ensure_not_canceled(&token)?;
                prepare_volume_snapshot(&registry_only, snapshot, Some(&token))
            })
            .map_err(|e| format!("Volumen-Staging-Worker konnte nicht starten: {e}"))?;
        self.serial = serial;
        self.running = Some(RunningStage {
            serial,
            cancel: cancel.clone(),
            handle,
        });
        Ok(StageLease {
            serial,
            id,
            guard,
            since,
            cancel,
            polls: 0,
            max_poll_ms: 0.,
        })
    }
    fn poll(&mut self, serial: u64) -> Result<Option<PreparedVolumeSnapshot>, String> {
        let Some(job) = self.running.as_ref().filter(|j| j.serial == serial) else {
            return Err("Volumen-Staging-Worker gehoert nicht mehr zur Verbindung.".into());
        };
        if !job.handle.is_finished() {
            return Ok(None);
        }
        let job = self.running.take().unwrap();
        let canceled = job.cancel.load(Ordering::Acquire);
        let result = job
            .handle
            .join()
            .map_err(|_| "Volumen-Staging-Worker abgebrochen.")?;
        if canceled {
            return Err("Volumen-Staging abgebrochen.".into());
        }
        result.map(Some)
    }
}
/// Release completed canceled work even if the player stays in the menu and
/// never reconnects. Never join a running worker on the frame/tick thread.
pub(crate) fn reap_abandoned_snapshot_jobs(mut workers: ResMut<SnapshotWorkers>) {
    workers.reap_abandoned();
}
fn ensure_not_canceled(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Acquire) {
        Err("Volumen-Staging abgebrochen.".into())
    } else {
        Ok(())
    }
}
struct PendingJoinReview {
    prepared:PreparedVolumeSnapshot,id:TransferId,guard:StageGuard,since:Instant,token:u64,
    polls:u64,max_poll_ms:f64,
}
#[derive(Default)]
pub(crate) struct GuestDepth {
    epoch: Option<u64>,
    last: Option<TransferId>,
    incoming: Option<Incoming>,
    staging: Option<PendingStage>,
    stage_lease: Option<StageLease>,
    join_review: Option<PendingJoinReview>,
    requested: Option<Instant>,
    retries: u8,
    bad_chunks: u8,
    pub ready: bool,
    started: Option<Instant>,
    received: usize,
    pose: GuestPose,
    /// Never clear on a same-transport resync: missing or changed origin/
    /// identity cannot revoke a previously validated world-mode lock.
    verified_mode: Option<Option<session::mode::ModeRecord>>,
    verified_expedition: Option<Option<crate::balancing::campaign::ExpeditionSettings>>,
}
#[derive(Default)]
pub(crate) struct Reception {
    pub request: Option<GuestFrame>,
    pub resumed: bool,
}
impl GuestDepth {
    pub fn reset(&mut self) {
        self.last = None;
        self.incoming = None;
        self.staging = None;
        self.stage_lease = None;
        self.join_review = None;
        self.requested = None;
        self.retries = 0;
        self.bad_chunks = 0;
        self.ready = false;
        self.pose = GuestPose::default();
    }
    pub(super) fn receive_pose(
        &mut self,
        world: &mut World,
        frame: PoseFrame,
        wire_bytes: usize,
    ) -> Result<Option<PoseId>, String> {
        let Some(epoch) = self.epoch.filter(|_| self.ready && self.last.is_some()) else {
            return Ok(None);
        };
        self.pose.receive(world, epoch, frame, wire_bytes)
    }
    pub fn active(&self) -> bool {
        self.epoch.is_some()
    }
    pub fn has_staging(&self) -> bool {
        self.staging.is_some() || self.stage_lease.is_some() || self.join_review.is_some()
    }
    /// A retry from the still-active confirmed guest round retains world/mode
    /// provenance across transport replacement; explicit main-menu joins are
    /// new rounds and never inherit the old profile or eligibility.
    pub(super) fn remember_current_round(&mut self,world:&World){
        if *world.resource::<State<GameState>>().get()==GameState::Playing&&*world.resource::<Role>()==Role::Guest{
            self.verified_mode=Some(world.get_resource::<session::mode::ModeRecord>().cloned());
            self.verified_expedition=Some(world.get_resource::<crate::balancing::campaign::ExpeditionSettings>().cloned());
        }
    }
    fn finish_prepared(&mut self,world:&mut World,prepared:PreparedVolumeSnapshot,id:TransferId,since:Instant,polls:u64,max_poll_ms:f64)->Result<Option<TransferId>,String>{
        if self.verified_mode.is_some(){
            let old=world.get_resource::<IceWorld>().and_then(|i|i.volume()).and_then(|v|v.geology_income.as_ref());
            crate::economy::geology_income::preserve_successor(old,prepared.volume.geology_income.as_ref())?;
        }
        self.verified_mode=Some(prepared.mode.clone());
        self.verified_expedition=Some(prepared.expedition.as_ref().map(|p|p.settings.clone()));
        super::mode_sync::clear_join_offer(world);
        let install_start=Instant::now();
        install_volume_snapshot(world,prepared);
        let install_ms=install_start.elapsed().as_secs_f64()*1000.;
        self.last=Some(id);
        info!("Koop-Volumen-Snapshot vollständig und atomar übernommen ({:.3}s Validierung)",since.elapsed().as_secs_f64());
        info!("Koop-Volumen-Snapshot asynchron polls={polls} max_main_poll_ms={max_poll_ms:.3} atomic_install_ms={install_ms:.3}");
        #[cfg(test)]
        println!("E112 guest async exact staging polls={polls} max_main_poll_ms={max_poll_ms:.3} atomic_install_ms={install_ms:.3} total_s={:.3}",since.elapsed().as_secs_f64());
        Ok(Some(id))
    }
    /// A complete checksum ACK was sent already. Start/poll the bounded
    /// worker without waiting for it, and install only on the owning live
    /// connection's current generation, immediately before Complete credit.
    pub fn stage_snapshot(&mut self, world: &mut World) -> Result<Option<TransferId>, String> {
        if let Some(pending)=self.join_review.take(){
            if !pending.guard.current(world)||self.epoch!=Some(pending.id.epoch)||pending.since.elapsed()>=STAGING_HARD_TIMEOUT
                ||world.get_resource::<super::mode_sync::JoinOffer>().is_none_or(|o|o.token!=pending.token){
                super::mode_sync::clear_join_offer(world);return Err("Hostregel-Angebot ist abgelaufen oder nicht mehr aktuell.".into());
            }
            if world.get_resource::<super::mode_sync::JoinAccepted>().is_some_and(|a|a.0==pending.token){
                return self.finish_prepared(world,pending.prepared,pending.id,pending.since,pending.polls,pending.max_poll_ms);
            }
            self.join_review=Some(pending);return Ok(None);
        }
        if let Some(lease) = self.stage_lease.as_mut() {
            if !lease.guard.current(world)
                || self.epoch != Some(lease.id.epoch)
                || lease.since.elapsed() >= STAGING_HARD_TIMEOUT
            {
                self.stage_lease = None;
                return Err("Volumen-Staging ist abgelaufen oder nicht mehr aktuell.".into());
            }
            let id = lease.id;
            let since = lease.since;
            let guard=lease.guard;
            let serial = lease.serial;
            let poll_start = Instant::now();
            let polled = world.resource_mut::<SnapshotWorkers>().poll(serial);
            lease.polls = lease.polls.saturating_add(1);
            lease.max_poll_ms = lease
                .max_poll_ms
                .max(poll_start.elapsed().as_secs_f64() * 1000.);
            let (polls, max_poll_ms) = (lease.polls, lease.max_poll_ms);
            match polled {
                Ok(None) => return Ok(None),
                Err(e) => {
                    self.stage_lease = None;
                    return Err(e);
                }
                Ok(Some(prepared)) => {
                    // The coordinator returned exactly the finished matching
                    // job. The live guard was rechecked this invocation;
                    // no other thread can mutate this live ECS or transport.
                    self.stage_lease = None;
                    if let Some(old)=self.verified_mode.as_ref(){
                        match (old.as_ref(),prepared.mode.as_ref()){
                            (None,None)=>{},
                            (Some(before),Some(after))=>{
                                super::mode_sync::validate_rejoin(world,before,after,&prepared.values,
                                    &prepared.volume.profile,prepared.campaign.as_ref(),prepared.volume.simulation_tick)?;
                            }
                            _=>return Err("rejoin may not add or remove explicit world mode metadata".into()),
                        }
                    }
                    let incoming=prepared.expedition.as_ref().map(|p|p.settings.clone());
                    if self.verified_expedition.as_ref().is_some_and(|old|*old!=incoming){
                        return Err("rejoin may not add, remove or change frozen expedition".into());
                    }
                    // If the same verified connection receives a replacement,
                    // existing discoveries and awards must be retained. Initial
                    // joins use only the separately validated host baseline.
                    if self.verified_expedition.is_some() {
                        if let Some(p)=prepared.expedition.as_ref(){
                            if let Some(old)=world.get_resource::<crate::planet::discoveries::DiscoveryJournal>(){
                                let old=old.snapshot();
                                if old.world!=p.journal.world || old.last_seen_seq>p.journal.last_seen_seq
                                    || old.entries.iter().any(|e|!p.journal.entries.contains(e)){
                                    return Err("E199 rejoin rewrote existing discoveries".into());
                                }
                            }
                            if let Some(old)=world.get_resource::<crate::stats::achievements::AchievementState>().and_then(|s|s.snapshot()){
                                let next=p.achievement.as_ref().ok_or("E163 rejoin dropped earned state")?;
                                if next.receipt_floor()<old.receipt_floor() || next.revision()<old.revision()
                                    || !next.awards().starts_with(old.awards())
                                    || [PlayerId::HOST,PlayerId::GUEST].into_iter().any(|p|next.breath_m3(p)<old.breath_m3(p)){
                                    return Err("E163 rejoin rewrote confirmed progress".into());
                                }
                            }
                        }
                    }
                    if self.verified_mode.is_some(){
                        let old=crate::game::station_runtime::StationSave::capture(world);
                        crate::game::station_runtime::validate_station_successor(old.as_ref(),prepared.station.as_ref())?;
                        crate::vehicles::upgrade_runtime::validate_live_successor(world,prepared.upgrades.as_ref(),prepared.states.resource::<Fleet>())?;
                    }
                    // Initial interactive explicit-mode join: authentic host
                    // offer is fully checked; no local world installed and no
                    // Complete credit until deliberate menu confirmation.
                    if self.verified_mode.is_none()&&*world.resource::<State<GameState>>().get()==GameState::Menu
                        && world.contains_resource::<super::mode_sync::InteractiveJoinReview>(){
                        if let Some(mode)=prepared.mode.as_ref(){
                            let offer=super::mode_sync::JoinOffer::new(serial,&prepared.values,mode,&prepared.volume.profile,
                                prepared.campaign.as_ref(),incoming.as_ref())?;
                            super::mode_sync::clear_join_offer(world);
                            world.insert_resource(offer);
                            self.join_review=Some(PendingJoinReview{prepared,id,guard,since,token:serial,polls,max_poll_ms});
                            return Ok(None);
                        }
                    }
                    return self.finish_prepared(world,prepared,id,since,polls,max_poll_ms);
                }
            }
        }
        let Some(pending) = self.staging.as_ref() else {
            return Ok(None);
        };
        if !pending.guard.current(world)
            || self.epoch != Some(pending.incoming.id.epoch)
            || pending.since.elapsed() >= STAGING_HARD_TIMEOUT
        {
            self.staging = None;
            return Err("Volumen-Staging ist abgelaufen oder nicht mehr aktuell.".into());
        }
        // If a canceled previous connection is still finishing its current
        // exact field/chunk, do not launch a second job or extend deadlines.
        if !world.resource_mut::<SnapshotWorkers>().idle() {
            return Ok(None);
        }
        let registry = world.resource::<Replication>().clone();
        let context=crate::test_world::for_world(world).clone();
        let pending = self.staging.take().unwrap();
        self.stage_lease = Some(
            world
                .resource_mut::<SnapshotWorkers>()
                .start(pending, registry, context)?,
        );
        Ok(None)
    }
    pub fn retry(&mut self) -> Result<Option<GuestFrame>, String> {
        if self.requested.is_none_or(|t| t.elapsed() < RETRY_AFTER) {
            return Ok(None);
        }
        let Some(i) = &self.incoming else {
            return Ok(None);
        };
        self.retries += 1;
        if self.retries > 5 {
            return Err("Timeout beim Empfang der Volumendaten.".into());
        }
        self.requested = Some(Instant::now());
        Ok(Some(i.request()))
    }
    pub fn receive(
        &mut self,
        world: &mut World,
        frame: HostFrame,
        wire_bytes: usize,
    ) -> Result<Reception, String> {
        self.received = self.received.saturating_add(wire_bytes);
        let mut out = Reception::default();
        match frame {
            HostFrame::Error(e) => return Err(e),
            HostFrame::Snapshot(offer) => {
                let id = offer.id;
                if self.epoch.is_some_and(|e| id.epoch < e) {
                    return Ok(out);
                }
                if self.last == Some(id) {
                    out.request = Some(GuestFrame::Complete(id));
                    return Ok(out);
                }
                if self.epoch == Some(id.epoch) {
                    return Ok(out);
                }
                let mut s = IncomingSnapshot::new(&offer)?;
                // A corrupt first page is retrievable by its exact index.
                let good = s.add(offer.first).is_ok();
                self.reset();
                super::mode_sync::clear_join_offer(world);
                self.bad_chunks = u8::from(!good);
                self.epoch = Some(id.epoch);
                self.received = wire_bytes;
                self.started = Some(Instant::now());
                self.incoming = Some(Incoming::Snapshot(s));
            }
            HostFrame::Page(p) => {
                let Some(Incoming::Snapshot(s)) = &mut self.incoming else {
                    return Ok(out);
                };
                if p.id != s.id || p.index < s.next_index() {
                    return Ok(out);
                }
                self.bad_chunks = if s.add(p).is_ok() {
                    0
                } else {
                    self.bad_chunks.saturating_add(1)
                };
            }
            HostFrame::Delta(offer) => {
                let id = offer.meta.id;
                if self.epoch != Some(id.epoch) {
                    return Ok(out);
                }
                let Some(last) = self.last else {
                    return Ok(out);
                };
                if id.seq == last.seq {
                    out.request = Some(GuestFrame::Complete(id));
                    return Ok(out);
                }
                if id.seq < last.seq {
                    return Ok(out);
                }
                if id.seq != last.seq.checked_add(1).ok_or("Delta-Sequenz überläuft.")? {
                    return Err("Lücke in der Volumen-Delta-Sequenz.".into());
                }
                if self.incoming.is_some() {
                    return Ok(out);
                }
                let mut d = IncomingDelta::new(offer.meta, offer.digest)?;
                // A corrupted/omitted initial tile block causes targeted
                // requests for the still missing manifest keys, not a resync.
                self.bad_chunks = u8::from(d.add(&offer.first).is_err());
                self.incoming = Some(Incoming::Delta(d));
            }
            HostFrame::Tiles { id, block } => {
                let Some(Incoming::Delta(d)) = &mut self.incoming else {
                    return Ok(out);
                };
                if id != d.meta.id {
                    return Ok(out);
                }
                let before = d.tiles.len();
                self.bad_chunks = if d.add(&block).is_ok() && d.tiles.len() > before {
                    0
                } else {
                    self.bad_chunks.saturating_add(1)
                };
            }
            HostFrame::Ready(id) => {
                if self.last == Some(id) && self.incoming.is_none() {
                    if !self.ready {
                        self.pose.activate(world);
                    }
                    self.ready = true;
                    out.resumed = true;
                    info!(
                        "Koop-Volumen Gast steuerbar: Generation {}, Delta {}, {} Bytes, {:.3}s",
                        id.epoch,
                        id.seq,
                        self.received,
                        self.started.map_or(0.0, |t| t.elapsed().as_secs_f64())
                    );
                }
                return Ok(out);
            }
        }
        if self.bad_chunks > 5 {
            return Err("Zu viele beschädigte oder fehlende Volumenseiten.".into());
        }
        let complete = match &self.incoming {
            Some(Incoming::Snapshot(s)) => s.complete(),
            Some(Incoming::Delta(d)) => d.complete(),
            None => return Ok(out),
        };
        if complete {
            let id = match self.incoming.take().unwrap() {
                Incoming::Snapshot(s) => {
                    if checksum(&s.bytes) != s.digest {
                        return Err("Volumen-Snapshot-Prüfsumme falsch.".into());
                    }
                    let id = s.id;
                    // The initial/multi-page transfer is checksum-complete.
                    // Give the host the explicit staging ACK BEFORE blocking
                    // on potentially thousands of exact field validations.
                    self.staging = Some(PendingStage {
                        incoming: s,
                        guard: StageGuard::capture(world),
                        since: Instant::now(),
                    });
                    self.requested = None;
                    self.retries = 0;
                    out.request = Some(GuestFrame::Staging(id));
                    return Ok(out);
                }
                Incoming::Delta(d) => {
                    let id = d.meta.id;
                    let tick = d.meta.simulation_tick;
                    apply_delta(world, d, self.ready)?;
                    self.verified_mode=Some(world.get_resource::<session::mode::ModeRecord>().cloned());
                    self.pose.after_atomic(world, tick);
                    id
                }
            };
            self.last = Some(id);
            self.requested = None;
            self.retries = 0;
            out.request = Some(GuestFrame::Complete(id));
        } else {
            // Credit pulls one bounded page or at most 64 missing keys.
            self.requested = Some(Instant::now());
            self.retries = 0;
            out.request = self.incoming.as_ref().map(Incoming::request);
        }
        Ok(out)
    }
}

/// Fully validate every frozen input and component before installing the
/// volume on the active guest. Host state is installed as-is; unlike loading a
/// disk save, no player positions or current motion are normalized locally.
struct PreparedVolumeSnapshot {
    mode:Option<session::mode::ModeRecord>,
    expedition: Option<session::PreparedExpedition>,
    station:Option<crate::game::station_runtime::PreparedStation>,
    sandbox: crate::game::sandbox::SandboxReplica,
    upgrades:Option<crate::vehicles::upgrade_runtime::PreparedUpgrades>,
    campaign: Option<FrozenCampaignProfile>,
    research: Option<crate::economy::research::ResearchState>,
    values: Balancing,
    grid: PlanetGrid,
    volume: VolumeRound,
    states: World,
    seed: u64,
}
/// Fully validate the replicated typed state and exact frozen volume in a
/// detached World. This function never has access to the active ECS or link.
fn prepare_volume_snapshot(
    world: &World,
    snapshot: SaveSnapshot,
    cancel: Option<&AtomicBool>,
) -> Result<PreparedVolumeSnapshot, String> {
    if let Some(cancel) = cancel {
        ensure_not_canceled(cancel)?;
    }
    let SaveSnapshot {
        balancing: values,
        states: mut blobs,
        world: stored,
    } = snapshot;
    let SavedWorld::Volume(saved) = stored else {
        return Err("Volumensnapshot ohne Volumenprofil.".into());
    };
    values.validate()?;
    let campaign = session::take_campaign_snapshot(&mut blobs)?;
    let mode_bytes=session::mode::take_mode_blob(&mut blobs)?;
    let expedition_archive=session::take_expedition(&mut blobs)?;
    let station_wire=crate::game::station_runtime::take_host_station(&mut blobs)?;
    let geology=crate::economy::geology_income::take_state_blob(&mut blobs)?;
    let sandbox=crate::game::sandbox::take_wire(&mut blobs)?;
    let upgrade_wire=crate::vehicles::upgrade_runtime::take_host(&mut blobs)?;
    let research = crate::economy::research::take_replica(
        &mut blobs,
        campaign.as_ref().map(|p| p.settings()),
        None,
    )?
    .map(|(state, _)| state)
    .or(campaign
        .as_ref()
        .map(|p| crate::economy::research::ResearchState::from_frozen(p.settings()))
        .transpose()?);
    let states = Replication::prepare_all(world, &blobs)?;
    let seed = states.resource::<RoundInfo>().seed;
    let mode=session::mode::validate_mode_blob(mode_bytes.as_deref(),session::mode::Rules{
        seed:crate::balancing::strata::WorldSeed(seed),balancing:&values,volume:Some(&saved.profile),campaign:campaign.as_ref(),
    },crate::test_world::for_world(world))?;
    if let Some(record)=mode.as_ref(){record.validate_revision_tick(saved.simulation_tick)?;}
    crate::game::sandbox::validate_wire(&sandbox,mode.as_ref(),crate::test_world::for_world(world),saved.simulation_tick)?;
    let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
    if saved.profile.seed.0 != seed || saved.profile.radius_m != grid.radius() {
        return Err("Volumenprofil passt nicht zur Runde.".into());
    }
    let base = states.resource::<HomeBase>();
    base.validate(&grid, &values.homebase)?;
    states.resource::<Jetpacks>().validate(&values.jetpack)?;
    if !states
        .resource::<Players>()
        .get(PlayerId::GUEST)
        .is_some_and(|p| p.connected)
    {
        return Err("Volumensnapshot ohne verbundenen Gast.".into());
    }
    let mut volume = VolumeRound::new(saved.profile.clone(), &grid, base)?;
    volume.excavation = saved.stage_generated_excavation_cancellable(&grid, &volume, cancel)?;
    saved.validate_accounting(states.resource::<Ledger>(), &values, grid.len())?;
    save::validate_states(
        &states,
        &values,
        &grid,
        volume.excavation.completed_count() as u32,
        true,
        |h| volume.excavation.is_complete(h),
    )?;
    volume.accounting = saved.accounting;
    volume.geology_income=crate::economy::geology_income::validate_detached(geology,campaign.as_ref().map(|p|p.settings()),research.as_ref(),&volume.profile,&volume.accounting)?;
    volume.simulation_tick = saved.simulation_tick;
    let keys = volume.excavation.depth().changed_keys().collect::<Vec<_>>();
    let fields = volume
        .excavation
        .field_ledgers()
        .map(|(h, _)| h)
        .collect::<Vec<_>>();
    volume.mark_received(keys, fields);
    if let Some(cancel) = cancel {
        ensure_not_canceled(cancel)?;
    }
    let expedition=session::prepare_expedition(expedition_archive,mode.as_ref(),crate::test_world::for_world(world),
        Some(&volume),&grid,&states,&values)?;
    let station=crate::game::station_runtime::prepare_host_station(station_wire,campaign.as_ref(),research.as_ref(),Some(&volume),&grid,&values,&states,None)?;
    let paid=station.as_ref().is_some_and(|s|s.paid_workshop());
    let upgrades=match upgrade_wire{
        Some(wire)=>Some(crate::vehicles::upgrade_runtime::prepare_host_upgrades(wire,campaign.as_ref(),research.as_ref(),states.resource::<Fleet>(),&values,paid)?),
        None=>crate::vehicles::upgrade_runtime::prepare_upgrades(None,campaign.as_ref(),research.as_ref(),states.resource::<Fleet>(),&values,paid)?,
    };
    if let Some(cancel)=cancel { ensure_not_canceled(cancel)?; }
    Ok(PreparedVolumeSnapshot {
        mode,
        expedition,
        station,
        sandbox,
        upgrades,
        campaign,
        research,
        values,
        grid,
        volume,
        states,
        seed,
    })
}
/// Only called on the owning UI/simulation thread after an exact matching
/// job and its connection/epoch guard were verified. No fallible decode or
/// regeneration remains on this path.
fn install_volume_snapshot(world: &mut World, prepared: PreparedVolumeSnapshot) {
    let PreparedVolumeSnapshot {
        mode,
        expedition,
        station,
        sandbox,
        upgrades,
        campaign,
        research,
        values,
        grid,
        volume,
        mut states,
        seed,
    } = prepared;
    let same = *world.resource::<State<GameState>>().get() == GameState::Playing
        && *world.resource::<Role>() == Role::Guest
        && world.resource::<LocalPlayer>().0 == PlayerId::GUEST
        && world.get_resource::<FrozenCampaignProfile>() == campaign.as_ref()
        && world.resource::<RoundInfo>().seed == seed
        && super::mode_sync::same_round_rules(world,mode.as_ref(),&values,&volume.profile,campaign.as_ref(),volume.simulation_tick)
        && world
            .resource::<IceWorld>()
            .volume()
            .is_some_and(|v| v.profile == volume.profile);
    if !same {
        session::begin_session_with_research_geometry(
            world,
            Role::Guest,
            PlayerId::GUEST,
            values.clone(),
            seed,
            grid,
            campaign,
            research,
        );
    } else {
        world.insert_resource(values.clone());
        session::rules::clear_pending(world);
        world.remove_resource::<crate::economy::research::ResearchState>();
        if let Some(state) = research {
            world.insert_resource(state);
        }
        world.insert_resource(crate::economy::research::ResearchFeedback::default());
        world.insert_resource(crate::economy::research::ResearchPurchaseOutcomes::default());
    }
    let grid = world.resource::<PlanetGrid>();
    let mut ice = IceWorld::new(grid, values.welt.abschluss_prozent);
    ice.install_volume(volume);
    world.insert_resource(ice);
    Replication::install_prepared(world, &mut states);
    world.remove_resource::<session::mode::ModeRecord>();
    if let Some(mode)=mode{world.insert_resource(mode);}
    let mut tick = world.resource_mut::<TickVolume>();
    tick.deltas.clear();
    tick.contacts.clear();
    tick.receipt = None;
    {
        let mut epoch = world.resource_mut::<SnapshotEpoch>();
        epoch.0 = epoch.0.wrapping_add(1);
    }
    session::install_expedition(world,expedition)
        .expect("exact expedition prepared and validated before host snapshot publication");
    crate::game::station_runtime::install_prepared_station(world,station,true);
    crate::game::sandbox::install_guest_delta(world,sandbox);
    crate::game::sandbox::install_round(world,crate::game::sandbox::InstallKind::Guest)
        .expect("sandbox context and replica validated before host snapshot publication");
    crate::vehicles::upgrade_runtime::install_prepared(world,upgrades,true);
}

pub(crate) fn validate_core_changes(
    world: &World,
    prepared: &PreparedChanges,
    count: u32,
    is_complete: impl Fn(HexId) -> bool,
) -> Result<(), String> {
    validate_core_changes_with_values(world,prepared,world.resource::<Balancing>(),count,is_complete)
}
fn validate_core_changes_with_values(world:&World,prepared:&PreparedChanges,values:&Balancing,count:u32,is_complete:impl Fn(HexId)->bool)->Result<(),String>{
    let grid = world.resource::<PlanetGrid>();
    if prepared.get::<RoundInfo>(world).seed != world.resource::<RoundInfo>().seed
        || postcard::to_stdvec(prepared.get::<HomeBase>(world)).ok()
            != postcard::to_stdvec(world.resource::<HomeBase>()).ok()
    {
        return Err("Delta darf das eingefrorene Rundenprofil nicht ändern.".into());
    }
    prepared.get::<Jetpacks>(world).validate(&values.jetpack)?;
    let mut states = World::new();
    states.insert_resource(prepared.get::<Ledger>(world).clone());
    states.insert_resource(prepared.get::<Players>(world).clone());
    states.insert_resource(prepared.get::<Inventory>(world).clone());
    states.insert_resource(prepared.get::<Fleet>(world).clone());
    save::validate_states(&states, values, grid, count, true, is_complete)
}

fn apply_delta(world: &mut World, delta: IncomingDelta, show_receipts: bool) -> Result<(), String> {
    let IncomingDelta { mut meta, tiles } = delta;
    let rule_change=super::mode_sync::prepare_delta(world,&mut meta.states,meta.simulation_tick)?;
    let expedition=session::take_expedition_delta(&mut meta.states)?;
    let station_wire=crate::game::station_runtime::take_host_station(&mut meta.states)?;
    let upgrade_wire=crate::vehicles::upgrade_runtime::take_host(&mut meta.states)?;
    let station_before=crate::game::station_runtime::StationSave::capture(world);
    let geology_candidate=crate::economy::geology_income::take_state_blob(&mut meta.states)?;
    let sandbox=crate::game::sandbox::take_wire(&mut meta.states)?;
    crate::game::sandbox::validate_delta(world,&sandbox,meta.simulation_tick)?;
    let floor=meta.accounting.last_seq();
    let research = crate::economy::research::take_replica(
        &mut meta.states,
        world
            .get_resource::<FrozenCampaignProfile>()
            .map(|p| p.settings()),
        world.get_resource::<crate::economy::research::ResearchState>(),
    )?;
    let prepared = Replication::prepare_changes(world, &meta.states)?;
    let ledger = prepared.get::<Ledger>(world);
    let values = rule_change.as_ref().map_or_else(||world.resource::<Balancing>(),|p|p.values());
    let grid = world.resource::<PlanetGrid>();
    let volume = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("Volumendelta in Flächenrunde.")?;
    if meta.simulation_tick < volume.simulation_tick {
        return Err("Veralteter Simulationstick im Volumendelta.".into());
    }
    let mut completed = volume.excavation.completed_count() as u32;
    for (hex, f) in &meta.fields {
        if f.completed && !volume.excavation.is_complete(*hex) {
            completed = completed.checked_add(1).ok_or("Feldabschluss überläuft.")?;
        }
        let paid = meta
            .accounting
            .fields()
            .binary_search_by_key(hex, |(h, _)| *h)
            .ok()
            .map(|i| &meta.accounting.fields()[i].1)
            .or_else(|| volume.accounting.fields().get(hex));
        if let Some(p) = paid {
            if p.initial_mm_cells != f.initial_mm_cells
                || p.paid_mm_cells != f.removed_mm_cells
                || p.reference_cell_area_m2.to_bits() != f.reference_cell_area_m2.to_bits()
                || p.completed != f.completed
            {
                return Err("Abtrag und Teamabrechnung widersprechen sich.".into());
            }
        } else if f.completed || f.removed_mm_cells != [0; 8] {
            return Err("Volumenfeld ohne zugehörigen Buchungsstand.".into());
        }
    }
    if meta
        .accounting
        .fields()
        .iter()
        .any(|(hex, _)| meta.fields.binary_search_by_key(hex, |(h, _)| *h).is_err())
    {
        return Err("Buchungsdelta ohne zugehörige Feldbilanz.".into());
    }
    validate_core_changes_with_values(world, &prepared, values, completed, |h| {
        meta.fields
            .binary_search_by_key(&h, |(hex, _)| *hex)
            .map_or_else(
                |_| volume.excavation.is_complete(h),
                |i| meta.fields[i].1.completed,
            )
    })?;
    meta.accounting.validate_wallet(ledger, values)?;
    // Candidate extension is detached and checked before any E97 sparse
    // checkpoint mutation. A missing sidecar is permitted only with unchanged
    // receipt sequence when already active (quiet/heat-only/typed delta).
    let current_geology=volume.geology_income.as_ref();
    let config=world.get_resource::<FrozenCampaignProfile>().map(|p|p.settings());
    let next_research=research.as_ref().map(|(state,_)|state).or_else(||world.get_resource::<crate::economy::research::ResearchState>());
    let staged_geology=if let Some(candidate)=geology_candidate{
        let config=config.ok_or("E128 delta sidecar requires actual frozen campaign")?;
        let research=next_research.ok_or("E128 delta sidecar requires actual research")?;
        let (direct,auto,_)=meta.accounting.income_totals();
        candidate.validate_update(current_geology,config,research,&volume.profile,&volume.accounting,
            meta.accounting.fields(),meta.accounting.last_seq(),direct,auto,meta.accounting.last_receipt())?;
        Some(candidate)
    }else if let Some(old)=current_geology{
        if Some(old.last_seq())!=meta.accounting.last_seq(){return Err("E128 active sidecar missing from changed receipt".into());}
        let(direct,auto,_)=meta.accounting.income_totals();
        old.validate_booking(config,next_research,&volume.profile,meta.accounting.last_seq(),direct,auto,meta.accounting.last_receipt())?;
        Some(old.clone())
    }else{
        if config.is_some(){crate::economy::geology_income::validate_absence_update(&volume.profile,&volume.accounting,&meta.accounting)?;}
        None
    };
    let receipt = if show_receipts && meta.accounting.last_seq() > volume.accounting.last_seq() {
        meta.accounting.last_receipt().cloned()
    } else {
        None
    };
    let account = volume
        .accounting
        .stage_update(meta.accounting, ledger, grid.len())?;
    let tiles: Vec<_> = tiles
        .into_iter()
        .map(|(k, b)| (PatchKey::from(k), b))
        .collect();
    // E97's touched-field checkpoint is itself atomic: any bad mask,
    // residual, ledger sum or reopened completed field rolls back all tiles.
    let (staged_expedition,staged_station,staged_upgrades)=world.resource_scope(|world, mut ice: Mut<IceWorld>| {
        let grid = world.resource::<PlanetGrid>();
        let v = ice.volume_mut().ok_or("Volumenrunde fehlt.")?;
        let baseline = v.strata.baseline(grid, &v.relief);
        let checkpoint=v.excavation.stage_replica_update(grid,&baseline,&v.rules,&tiles,&meta.fields)?;
        drop(baseline);
        let fields=meta.fields.iter().map(|(h,_)|*h).collect::<Vec<_>>();
        let gas=prepared.states.get_resource::<crate::supply::gas::GasNetwork>();
        let extension=match session::prepare_expedition_delta_with_values(world,v,grid,gas,expedition,floor,&fields,
            rule_change.as_ref().map_or_else(||world.resource::<Balancing>(),|p|p.values())){
            Ok(p)=>p,
            Err(e)=>{
                v.excavation.rollback_replica_update(checkpoint);
                return Err(e);
            }
        };
        // A station update must be validated against candidate registry,
        // actual candidate volume terrain and confirmed prospective rules/
        // research inside the very same reversible E199/E97 checkpoint.
        let (station,upgrades)=match (||->Result<_,String>{
            let station=crate::game::station_runtime::prepare_host_station(station_wire,
                world.get_resource::<FrozenCampaignProfile>(),research.as_ref().map(|(r,_)|r).or_else(||world.get_resource::<crate::economy::research::ResearchState>()),
                Some(v),grid,rule_change.as_ref().map_or_else(||world.resource::<Balancing>(),|p|p.values()),&prepared.states,Some(world))?;
            if station.is_some(){crate::game::station_runtime::validate_station_successor(station_before.as_ref(),station.as_ref())?;}
            let paid=station.as_ref().map_or_else(||station_before.as_ref().is_some_and(|s|s.workshop.stage>=crate::models::base_workshop::StationStage::Workshop),|s|s.paid_workshop());
            let upgrades=upgrade_wire.map(|wire|crate::vehicles::upgrade_runtime::prepare_host_upgrades(wire,
                world.get_resource::<FrozenCampaignProfile>(),research.as_ref().map(|(r,_)|r).or_else(||world.get_resource::<crate::economy::research::ResearchState>()),prepared.get::<Fleet>(world),
                rule_change.as_ref().map_or_else(||world.resource::<Balancing>(),|p|p.values()),paid)).transpose()?;
            if upgrades.is_some(){crate::vehicles::upgrade_runtime::validate_live_successor(world,upgrades.as_ref(),prepared.get::<Fleet>(world))?;}
            Ok((station,upgrades))
        })(){Ok(p)=>p,Err(e)=>{v.excavation.rollback_replica_update(checkpoint);return Err(e);}};
        v.excavation.commit_replica_update(checkpoint);
        v.accounting.install_update(account);
        v.geology_income=staged_geology;
        v.simulation_tick = meta.simulation_tick;
        v.mark_received(
            tiles.iter().map(|(k, _)| *k),
            meta.fields.iter().map(|(h, _)| *h),
        );
        Ok::<_, String>((extension,station,upgrades))
    })?;
    Replication::install_changes(world, prepared);
    session::install_expedition_delta(world,staged_expedition);
    super::mode_sync::install_delta(world,rule_change);
    crate::game::sandbox::install_guest_delta(world,sandbox);
    if let Some((state, feedback)) = research {
        world.insert_resource(state);
        world.insert_resource(feedback);
    }
    crate::game::station_runtime::install_prepared_station(world,staged_station,false);
    crate::vehicles::upgrade_runtime::install_prepared(world,staged_upgrades,false);
    if let Some(receipt) = receipt {
        world.resource_mut::<TickVolume>().receipt = Some(receipt);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn staging_credit_requires_all_pages_and_hard_deadline_never_extends() {
        let id = TransferId { epoch: 1, seq: 4 };
        let now = Instant::now();
        let mut host = HostDepth::default();
        host.pending = Some(Pending {
            id,
            body: Outgoing::Snapshot {
                bytes: Some(vec![7; PAGE_BYTES + 1]),
                next_page: 1,
                total_pages: 2,
            },
            touched: now,
            began: now,
            staging_since: None,
        });
        assert!(host.answer(GuestFrame::Staging(id)).is_err());
        assert!(host.answer(GuestFrame::Complete(id)).is_err());
        assert!(host.answer(GuestFrame::Page { id, index: 2 }).is_err());
        assert!(matches!(
            host.answer(GuestFrame::Page { id, index: 1 }).unwrap(),
            Some(HostFrame::Page(_))
        ));
        host.answer(GuestFrame::Staging(id)).unwrap();
        let when = host.pending.as_ref().unwrap().staging_since.unwrap();
        host.answer(GuestFrame::Staging(id)).unwrap();
        assert_eq!(host.pending.as_ref().unwrap().staging_since, Some(when));
        assert!(matches!(
            &host.pending.as_ref().unwrap().body,
            Outgoing::Snapshot { bytes: None, .. }
        ));
        // Fixed staging deadline, independent of last page's idle timeout.
        host.pending.as_mut().unwrap().touched = now - HOST_TIMEOUT - Duration::from_secs(1);
        assert!(!host.timed_out());
        host.pending.as_mut().unwrap().staging_since =
            Some(now - STAGING_HARD_TIMEOUT - Duration::from_secs(1));
        assert!(host.timed_out());
        assert!(host.answer(GuestFrame::Staging(id)).is_err());
        assert!(host.answer(GuestFrame::Complete(id)).is_err());
        assert!(!host.ready);
    }
    #[test]
    fn bounded_snapshot_pages_and_exact_repair() {
        let id = TransferId { epoch: 3, seq: 7 };
        let bytes = vec![42; PAGE_BYTES + 13];
        let first = page(id, &bytes, 0).unwrap();
        let mut incoming = IncomingSnapshot::new(&SnapshotOffer {
            id,
            total_len: bytes.len() as u32,
            digest: checksum(&bytes),
            first: first.clone(),
        })
        .unwrap();
        incoming.add(first).unwrap();
        let mut corrupt = page(id, &bytes, 1).unwrap();
        corrupt.bytes[0] ^= 1;
        assert!(incoming.add(corrupt).is_err());
        assert_eq!(incoming.next_index(), 1);
        assert!(page(id, &bytes, 2).is_err());
        incoming.add(page(id, &bytes, 1).unwrap()).unwrap();
        assert!(incoming.complete());
        assert_eq!(incoming.bytes, bytes);
    }
    #[test]
    fn tile_manifest_requests_only_missing_key_and_rejects_bad_revision() {
        let id = TransferId { epoch: 1, seq: 5 };
        let k1 = Key {
            hex: 4,
            x: -1,
            y: 0,
        };
        let k2 = Key { hex: 4, x: 0, y: 0 };
        let tiles = BTreeMap::from([(k1, vec![1, 0]), (k2, vec![1, 2, 3])]);
        let fields = vec![(
            HexId(4),
            FieldLedger {
                initial_mm_cells: [1; 8],
                removed_mm_cells: [0; 8],
                reference_cell_area_m2: 0.000625,
                valid_count: 1,
                completed: false,
            },
        )];
        let meta = DeltaMeta {
            id,
            simulation_tick: 12,
            fields,
            accounting: crate::economy::volume::VolumeAccounting::default().update(&[]),
            states: vec![],
            manifest: tiles
                .iter()
                .map(|(&key, b)| TileDescriptor {
                    key,
                    len: b.len() as u32,
                    digest: checksum(b),
                })
                .collect(),
        };
        let digest = checksum(&postcard::to_stdvec(&meta).unwrap());
        let mut incoming = IncomingDelta::new(meta, digest).unwrap();
        incoming
            .add(&encode_tiles(id, &tiles, &[k1]).unwrap())
            .unwrap();
        assert_eq!(incoming.missing(), vec![k2]);
        let wrong = TransferId { epoch: 1, seq: 4 };
        assert!(
            incoming
                .add(&encode_tiles(wrong, &tiles, &[k2]).unwrap())
                .is_err()
        );
        assert_eq!(incoming.missing(), vec![k2]);
        let mut damaged = encode_tiles(id, &tiles, &[k2]).unwrap();
        *damaged.last_mut().unwrap() ^= 1;
        assert!(incoming.add(&damaged).is_err());
        assert_eq!(incoming.missing(), vec![k2]);
        incoming
            .add(&encode_tiles(id, &tiles, &[k2]).unwrap())
            .unwrap();
        assert!(incoming.complete());
        assert_eq!(incoming.tiles, tiles);
    }

    fn stage_app() -> App {
        let mut a = App::new();
        a.add_plugins((
            MinimalPlugins,
            bevy::state::app::StatesPlugin,
            SessionPlugin,
            crate::net::sync::SyncPlugin,
        ))
        .init_resource::<crate::input::Toasts>()
        .replicate::<Ledger>("konto")
        .replicate::<Inventory>("bestand")
        .replicate::<Fleet>("flotte");
        a
    }
    fn actual_snapshot(seed: u64) -> (Vec<u8>, VolumeSave, Vec<u8>) {
        use crate::{
            balancing::strata::{ToolFamily, WorldSeed},
            planet::excavation::VolumeHit,
            tools::thermal::ThermalHit,
        };
        let mut host = stage_app();
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        let profile = strata
            .unwrap()
            .freeze(WorldSeed(seed), &values.welt)
            .unwrap();
        begin_volume_session(
            host.world_mut(),
            Role::Host,
            PlayerId::HOST,
            values,
            profile,
        )
        .unwrap();
        host.world_mut().run_schedule(StateTransition);
        host.world_mut()
            .resource_mut::<Inventory>()
            .tools
            .insert("atem".into());
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            let spawn = crate::game::home_base::spawn_for(host.world(), id);
            host.world_mut().resource_mut::<Players>().join(id, spawn);
        }
        let dir = {
            let base = host.world().resource::<HomeBase>();
            crate::tools::use_tool::travel(base.anchor, base.forward, 24., 100.)
        };
        let thermal = ThermalHit {
            family: ToolFamily::Flame,
            energy_uj: 317,
        };
        let hit = VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center: dir,
                    radius_m: 0.07,
                },
                max_area_m2: None,
                thermal: Some(thermal),
            },
            thermal,
        };
        host.world_mut()
            .resource_scope(|w, mut ice: Mut<IceWorld>| {
                w.resource_scope(|w, mut ledger: Mut<Ledger>| {
                    ice.volume_mut()
                        .unwrap()
                        .process(
                            w.resource::<PlanetGrid>(),
                            w.resource::<Balancing>(),
                            &mut ledger,
                            &[hit],
                        )
                        .unwrap();
                })
            });
        let w = host.world();
        let v = w.resource::<IceWorld>().volume().unwrap();
        assert!(v.removed_m3() > 0.);
        let saved = VolumeSave::from_excavation(
            &v.profile,
            &v.excavation,
            &v.accounting,
            v.simulation_tick,
        )
        .unwrap();
        let ledger = postcard::to_stdvec(w.resource::<Ledger>()).unwrap();
        let bytes = format_v4::encode_payload(&SaveSnapshot {
            balancing: w.resource::<Balancing>().clone(),
            states: Replication::encode_all(w),
            world: SavedWorld::Volume(saved.clone()),
        })
        .unwrap();
        (bytes, saved, ledger)
    }
    #[test]
    fn e156_e158_actual_host_snapshot_keeps_mode_and_rejects_bad_identity(){
        use crate::{balancing::{freeplay::{FreeplayDraft,Edit},strata::WorldSeed},session::mode::{ModeRecord,WorldMode,ModePreview,Rules}};
        let mut host=stage_app();let mut draft=FreeplayDraft::standard(WorldSeed(199)).unwrap();
        draft.edit_batch(draft.revision(),&[Edit::number("welt.radius_m",100.),Edit::number("welt.hex_ziel_m2",500.)]).unwrap();
        let candidate=draft.freeze();
        let frozen=FreeplayDraft::from_frozen_copy(candidate.balancing(),candidate.volume(),candidate.campaign()).unwrap().freeze();
        assert!(frozen.expedition().is_none());
        session::LocalRoundPlan::prepare_mode(frozen.clone(),WorldMode::Freeplay,crate::test_world::for_world(host.world())).unwrap()
            .install(host.world_mut(),Role::Host).unwrap();
        host.world_mut().run_schedule(StateTransition);
        host.world_mut().resource_mut::<Inventory>().tools.insert("atem".into());
        for id in [PlayerId::HOST,PlayerId::GUEST]{
            let spawn=crate::game::home_base::spawn_for(host.world(),id);
            host.world_mut().resource_mut::<Players>().join(id,spawn);
        }
        let mode=host.world().resource::<ModeRecord>().clone();
        assert!(!mode.prospectively_eligible());
        let states=Replication::encode_all(host.world());
        let mut outgoing=HostDepth::default();outgoing.start_snapshot(host.world_mut(),states,1).unwrap();
        let Outgoing::Snapshot{bytes:Some(raw),..}=&outgoing.pending.as_ref().unwrap().body else{panic!("actual snapshot missing")};
        let snapshot=format_v4::decode_payload(raw).unwrap();
        assert!(session::mode::mode_blob(&snapshot.states).unwrap().is_some());
        let mut guest=stage_app();
        let prepared=prepare_volume_snapshot(guest.world(),snapshot.clone(),None).unwrap();
        assert_eq!(prepared.mode.as_ref(),Some(&mode));
        install_volume_snapshot(guest.world_mut(),prepared);
        assert_eq!(guest.world().resource::<ModeRecord>(),&mode);
        let mut bad=snapshot.clone();
        let tag=bad.states.iter().find(|b|b.key=="__world_mode_v1").unwrap().clone();bad.states.push(tag);
        assert!(prepare_volume_snapshot(guest.world(),bad,None).is_err());
        let rules=Rules{seed:frozen.seed(),balancing:frozen.balancing(),volume:Some(frozen.volume()),campaign:frozen.campaign()};
        let preview=ModePreview::inspect(WorldMode::Freeplay,rules,crate::test_world::for_world(guest.world())).unwrap();
        let foreign=ModeRecord::create(&preview,rules,crate::test_world::for_world(guest.world())).unwrap();
        assert!(mode.restore_rejoin(&foreign.encode_snapshot().unwrap(),rules,crate::test_world::for_world(guest.world())).is_err());
        assert_eq!(guest.world().resource::<ModeRecord>(),&mode);
    }
    #[test]
    fn e129_e130_actual_depth_station_snapshot_and_atomic_bad_route_rejection(){
        use crate::{game::station_runtime::{self,StationRuntimePlugin,StationView,StationSave},models::base_workshop::{StationStage,WorkshopState},automation::robots::Robots,supply::{gas::GasNetwork,placement::Buildings,solar::PowerNetwork},economy::{ledger::LedgerPlugin,research::{ResearchState,ResearchNode,ResearchTrack,ResearchRequest,PurchaseStatus}},balancing::{campaign::CampaignSettings,strata::{WorldSeed,ToolFamily}},tools::thermal::ThermalHit,planet::excavation::VolumeHit};
        fn station_app()->App{
            let mut a=App::new();
            a.add_plugins((MinimalPlugins,bevy::state::app::StatesPlugin,SessionPlugin,crate::net::sync::SyncPlugin,LedgerPlugin,StationRuntimePlugin))
                .init_resource::<crate::input::Toasts>()
                .replicate::<Inventory>("bestand").replicate::<Fleet>("flotte").replicate::<Robots>("roboter")
                .replicate::<GasNetwork>("gas").replicate::<Buildings>("bauten").replicate::<PowerNetwork>("strom")
                .add_systems(crate::session::RoundSetup,crate::supply::gas::place_fields.after(crate::game::home_base::setup_base));
            a
        }
        let cfg=CampaignSettings::parse_fragment(include_str!("../../assets/campaign-profiles/standard.toml")).unwrap();
        let (mut values,strata)=Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        values.wirtschaft.startgeld=20_000.+values.werkzeuge["atem"].preis;
        let profile=strata.unwrap().freeze(WorldSeed(42),&values.welt).unwrap();
        let mut host=station_app();
        session::begin_campaign_volume_session(host.world_mut(),Role::Host,PlayerId::HOST,values,profile,cfg).unwrap();
        host.world_mut().run_schedule(StateTransition);
        host.world_mut().resource_mut::<Inventory>().tools.insert("atem".into());
        for id in [PlayerId::HOST,PlayerId::GUEST]{let pose=crate::game::home_base::spawn_for(host.world(),id);host.world_mut().resource_mut::<Players>().join(id,pose);}
        host.world_mut().resource_scope(|w,mut r:Mut<ResearchState>|w.resource_scope(|w,mut l:Mut<Ledger>|{
            let proof=r.purchase(&mut l,Role::Host,w.resource::<Players>(),ResearchRequest{order:OrderId{player:PlayerId::HOST,seq:1},target:ResearchNode::new(ResearchTrack::Engineering,1)});assert_eq!(proof.status,PurchaseStatus::Purchased);
        }));
        station_runtime::install_stations(host.world_mut(),None).unwrap();station_runtime::refresh(host.world_mut());
        assert_eq!(host.world().resource::<WorkshopState>().stage(),StationStage::Base);
        let before_money=host.world().resource::<Ledger>().money;
        let states=Replication::encode_all(host.world());let mut out=HostDepth::default();out.start_snapshot(host.world_mut(),states,1).unwrap();
        let Outgoing::Snapshot{bytes:Some(raw),..}=&out.pending.as_ref().unwrap().body else{panic!("actual snapshot missing")};
        let snapshot=format_v4::decode_payload(raw).unwrap();
        assert!(snapshot.states.iter().any(|b|b.key=="__station_host_v1"));assert!(!snapshot.states.iter().any(|b|b.key=="station_view"));
        let mut guest=station_app();
        let staged=prepare_volume_snapshot(guest.world(),snapshot.clone(),None).unwrap();install_volume_snapshot(guest.world_mut(),staged);guest.world_mut().run_schedule(StateTransition);
        assert_eq!(StationSave::capture(guest.world()),StationSave::capture(host.world()));
        assert_eq!(guest.world().resource::<StationView>(),host.world().resource::<StationView>());
        assert!(!guest.world().resource::<StationView>().workshop_enabled());
        let mut duplicate=snapshot.clone();duplicate.states.push(snapshot.states.iter().find(|b|b.key=="__station_host_v1").unwrap().clone());
        assert!(prepare_volume_snapshot(guest.world(),duplicate,None).is_err());
        // Genuine typed host action after actual research/quote: missing art
        // means no debit, then a different real E97 melt creates depth tiles.
        host.world_mut().resource_mut::<TickActions>().0.push(Action{player:PlayerId::GUEST,seq:1,kind:ActionKind::WorkshopPurchase{target:StationStage::Workshop}});
        station_runtime::apply_commands(host.world_mut());station_runtime::refresh(host.world_mut());
        assert_eq!(host.world().resource::<Ledger>().money,before_money);
        let base=host.world().resource::<HomeBase>();let radius=host.world().resource::<PlanetGrid>().radius();
        let dir=crate::tools::use_tool::travel(base.anchor,base.forward,24.,radius);let thermal=ThermalHit{family:ToolFamily::Flame,energy_uj:100_000};
        let hit=VolumeHit{thermal,surface:SurfaceHit{cause:Cause::Player(PlayerId::HOST),shape:HitShape::Disc{center:dir,radius_m:0.2},max_area_m2:None,thermal:Some(thermal)}};
        host.world_mut().resource_scope(|w,mut ice:Mut<IceWorld>|w.resource_scope(|w,mut l:Mut<Ledger>|ice.volume_mut().unwrap().process(w.resource::<PlanetGrid>(),w.resource::<Balancing>(),&mut l,&[hit]))).unwrap();
        assert!(host.world().resource::<IceWorld>().volume().unwrap().removed_m3()>0.);
        station_runtime::refresh(host.world_mut());let states=Replication::encode_all(host.world());
        let HostFrame::Delta(offer)=out.start_delta(host.world_mut(),states,2).unwrap() else{panic!("actual depth delta missing")};
        let Outgoing::Delta(tiles)=&out.pending.as_ref().unwrap().body else{panic!("actual depth tiles missing")};
        let old_view=guest.world().resource::<StationView>().clone();let old_ledger=postcard::to_stdvec(guest.world().resource::<Ledger>()).unwrap();
        let mut bad=offer.meta.clone();let slot=bad.states.iter_mut().find(|b|b.key=="__station_host_v1").unwrap();
        let mut forged:station_runtime::StationWire=postcard::from_bytes(&slot.data).unwrap();forged.view.workshop_route_ready=true;slot.data=postcard::to_stdvec(&forged).unwrap();
        assert!(apply_delta(guest.world_mut(),IncomingDelta{meta:bad,tiles:tiles.clone()},true).is_err());
        assert_eq!(guest.world().resource::<IceWorld>().volume().unwrap().removed_m3(),0.);
        assert_eq!(postcard::to_stdvec(guest.world().resource::<Ledger>()).unwrap(),old_ledger);
        assert_eq!(*guest.world().resource::<StationView>(),old_view);
        apply_delta(guest.world_mut(),IncomingDelta{meta:offer.meta,tiles:tiles.clone()},true).unwrap();
        assert_eq!(guest.world().resource::<IceWorld>().volume().unwrap().removed_m3(),host.world().resource::<IceWorld>().volume().unwrap().removed_m3());
        assert_eq!(guest.world().resource::<StationView>(),host.world().resource::<StationView>());
        assert!(guest.world().resource::<HomeBase>().station_collision().shapes.is_empty());
    }
    #[test]
    fn e199_e163_live_host_snapshot_sparse_delta_and_real_receipt_rollback() {
        use crate::{
            balancing::{freeplay::FreeplayDraft,strata::{ToolFamily,WorldSeed},campaign::ExpeditionSettings},
            planet::{discovery_runtime,discoveries::{DiscoveryFamily,DiscoveryJournal,DiscoveryLayout},excavation::VolumeHit},
            session::mode::WorldMode,stats::achievements::{AchievementState,AchievementThresholds},
            supply::gas::GasNetwork,tools::thermal::ThermalHit,
        };
        let ctx=crate::test_world::Context::default(); // RAM only, no user saves
        let mut host=stage_app();
        host.insert_resource(ctx.clone()).replicate::<GasNetwork>("gas");
        let frozen=FreeplayDraft::standard(WorldSeed(42)).unwrap().freeze();
        let config=frozen.expedition().unwrap().clone();
        session::LocalRoundPlan::prepare_mode(frozen,WorldMode::Freeplay,&ctx).unwrap().install(host.world_mut(),Role::Host).unwrap();
        host.world_mut().run_schedule(StateTransition);
        host.world_mut().resource_mut::<Inventory>().tools.insert("atem".into());
        for id in [PlayerId::HOST,PlayerId::GUEST] {
            let spawn=crate::game::home_base::spawn_for(host.world(),id);
            host.world_mut().resource_mut::<Players>().join(id,spawn);
        }
        let site=host.world().resource::<DiscoveryLayout>().sites().find(|s|s.id.family==DiscoveryFamily::Fossil).unwrap().clone();
        let states=Replication::encode_all(host.world());
        let mut outgoing=HostDepth::default();
        outgoing.start_snapshot(host.world_mut(),states,1).unwrap();
        let Outgoing::Snapshot{bytes:Some(raw),..}=&outgoing.pending.as_ref().unwrap().body else{panic!("actual snapshot missing")};
        let snapshot=format_v4::decode_payload(raw).unwrap();
        let mut guest=stage_app();
        guest.insert_resource(ctx.clone()).replicate::<GasNetwork>("gas");
        let prepared=prepare_volume_snapshot(guest.world(),snapshot.clone(),None).unwrap();
        install_volume_snapshot(guest.world_mut(),prepared);
        guest.world_mut().run_schedule(StateTransition);
        assert_eq!(guest.world().resource::<ExpeditionSettings>(),&config);
        assert_eq!(guest.world().resource::<DiscoveryJournal>().snapshot(),host.world().resource::<DiscoveryJournal>().snapshot());
        assert!(guest.world().get_resource::<AchievementThresholds>().is_none());
        let mut bad=snapshot.clone();
        let extra=bad.states.iter().find(|b|b.key=="__expedition_v1").unwrap().clone();
        bad.states.push(extra);
        assert!(prepare_volume_snapshot(guest.world(),bad,None).is_err());
        // A real E161 revision and E199 discovery share this same upcoming
        // confirmed E97 tick. Malformed expedition must roll back both.
        let old_mode=guest.world().resource::<session::mode::ModeRecord>().clone();
        let old_price=guest.world().resource::<Balancing>().werkzeuge["feuerzeug"].preis;
        let change=crate::menu::freeplay_rules::prepare_future(host.world(),&[crate::balancing::freeplay::Edit::number("werkzeuge.feuerzeug.preis",2.)]).unwrap().confirm(host.world()).unwrap();
        session::rules::queue_confirmed(host.world_mut(),&change).unwrap();
        session::rules::apply_confirmed(host.world_mut());
        let thermal=ThermalHit{family:ToolFamily::Plasma,energy_uj:8_000_000_000};
        let hit=VolumeHit{thermal,surface:SurfaceHit{cause:Cause::Player(PlayerId::HOST),
            shape:HitShape::Disc{center:site.direction,radius_m:site.footprint_ref_m+0.2},max_area_m2:None,thermal:Some(thermal)}};
        let (report,receipt)=host.world_mut().resource_scope(|w,mut ice:Mut<IceWorld>|{
            w.resource_scope(|w,mut ledger:Mut<Ledger>|ice.volume_mut().unwrap().process(
                w.resource::<PlanetGrid>(),w.resource::<Balancing>(),&mut ledger,&[hit]))
        }).unwrap();
        let receipt=receipt.expect("actual E97/E101 discovery receipt");
        host.world_mut().resource_scope(|w,mut journal:Mut<DiscoveryJournal>|{
            let added=journal.observe_confirmed(Role::Host,w.resource::<DiscoveryLayout>(),
                w.resource::<IceWorld>().volume().unwrap(),w.resource::<PlanetGrid>(),&report,&receipt).unwrap();
            assert!(added.iter().any(|e|e.id==site.id));
        });
        let states=Replication::encode_all(host.world());
        let HostFrame::Delta(offer)=outgoing.start_delta(host.world_mut(),states,2).unwrap() else{panic!("actual delta missing")};
        let Outgoing::Delta(tiles)=&outgoing.pending.as_ref().unwrap().body else{panic!("actual tiles missing")};
        let original=guest.world().resource::<IceWorld>().volume().unwrap();
        assert_eq!(original.removed_m3(),0.);
        let original_wallet=guest.world().resource::<Ledger>().clone();
        let original_journal=guest.world().resource::<DiscoveryJournal>().snapshot();
        let mut malformed=offer.meta.clone();
        malformed.states.retain(|b|b.key!="__expedition_delta_v1");
        assert!(apply_delta(guest.world_mut(),IncomingDelta{meta:malformed,tiles:tiles.clone()},true).is_err());
        let original=guest.world().resource::<IceWorld>().volume().unwrap();
        assert_eq!(original.removed_m3(),0.);
        assert!(original.accounting.last_seq().is_none());
        assert_eq!(postcard::to_stdvec(guest.world().resource::<Ledger>()).unwrap(),postcard::to_stdvec(&original_wallet).unwrap());
        assert_eq!(guest.world().resource::<DiscoveryJournal>().snapshot(),original_journal);
        assert_eq!(guest.world().resource::<session::mode::ModeRecord>(),&old_mode);
        assert_eq!(guest.world().resource::<Balancing>().werkzeuge["feuerzeug"].preis,old_price);
        apply_delta(guest.world_mut(),IncomingDelta{meta:offer.meta,tiles:tiles.clone()},true).unwrap();
        assert_eq!(guest.world().resource::<session::mode::ModeRecord>(),host.world().resource::<session::mode::ModeRecord>());
        assert_eq!(guest.world().resource::<Balancing>().werkzeuge["feuerzeug"].preis,2.);
        let expected=discovery_runtime::capture(host.world()).unwrap().unwrap();
        assert_eq!(discovery_runtime::capture(guest.world()).unwrap(),Some(expected.clone()));
        assert_eq!(guest.world().resource::<IceWorld>().volume().unwrap().accounting.last_seq(),Some(receipt.seq));
        assert!(guest.world().resource::<discovery_runtime::NewDiscoveries>().0.is_empty());
        // Official campaign eligibility, in RAM only; full new host snapshot
        // carries the actual initialized award archive, never guest-local TOML.
        let mut official=stage_app();
        official.insert_resource(ctx.clone()).replicate::<GasNetwork>("gas");
        let frozen=FreeplayDraft::standard(WorldSeed(42)).unwrap().freeze();
        session::LocalRoundPlan::prepare_mode(frozen,WorldMode::Campaign,&ctx).unwrap().install(official.world_mut(),Role::Host).unwrap();
        official.world_mut().run_schedule(StateTransition);
        official.world_mut().resource_mut::<Inventory>().tools.insert("atem".into());
        for id in [PlayerId::HOST,PlayerId::GUEST] {
            let spawn=crate::game::home_base::spawn_for(official.world(),id);
            official.world_mut().resource_mut::<Players>().join(id,spawn);
        }
        assert_eq!(official.world().resource::<AchievementThresholds>(),&config.achievements);
        let earned=official.world().resource::<AchievementState>().snapshot().unwrap().clone();
        let states=Replication::encode_all(official.world());
        let mut outgoing=HostDepth::default();
        outgoing.start_snapshot(official.world_mut(),states,1).unwrap();
        let Outgoing::Snapshot{bytes:Some(raw),..}=&outgoing.pending.as_ref().unwrap().body else{panic!("actual campaign snapshot missing")};
        let prepared=prepare_volume_snapshot(guest.world(),format_v4::decode_payload(raw).unwrap(),None).unwrap();
        install_volume_snapshot(guest.world_mut(),prepared);
        assert_eq!(guest.world().resource::<AchievementState>().snapshot(),Some(&earned));
        assert!(guest.world().resource::<AchievementState>().live_awards().is_empty());
    }
    #[test]
    fn e128_geology_actual_snapshot_sparse_delta_and_same_receipt_no_double_pay(){
        use crate::{balancing::{campaign::CampaignSettings,strata::{WorldSeed,ToolFamily}},economy::{research::*,geology_income},planet::excavation::VolumeHit,tools::thermal::ThermalHit};
        let mut host=stage_app();let mut guest=stage_app();
        let(mut values,strata)=Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();values.welt.radius_m=100.;values.welt.hex_ziel_m2=25.;values.wirtschaft.startgeld=1000.;
        let profile=strata.unwrap().freeze(WorldSeed(77),&values.welt).unwrap();let config=CampaignSettings::parse_fragment(include_str!("../../assets/campaign-profiles/playtest_kompakt.toml")).unwrap();
        session::begin_campaign_volume_session(host.world_mut(),Role::Host,PlayerId::HOST,values.clone(),profile,config.clone()).unwrap();host.world_mut().run_schedule(StateTransition);
        host.world_mut().resource_mut::<Inventory>().tools.insert("atem".into());for id in [PlayerId::HOST,PlayerId::GUEST]{let spawn=crate::game::home_base::spawn_for(host.world(),id);host.world_mut().resource_mut::<Players>().join(id,spawn);}
        host.world_mut().resource_mut::<Ledger>().money=values.wirtschaft.startgeld;
        let mut sender=crate::net::systems::StateSender::default();let states=sender.snapshot(host.world());let mut outgoing=HostDepth::default();
        let HostFrame::Snapshot(offer)=outgoing.start_snapshot(host.world_mut(),states,1).unwrap() else{panic!("actual snapshot")};
        let Outgoing::Snapshot{bytes:Some(raw),..}=&outgoing.pending.as_ref().unwrap().body else{panic!("actual bytes")};
        let prepared=prepare_volume_snapshot(guest.world(),format_v4::decode_payload(raw).unwrap(),None).unwrap();install_volume_snapshot(guest.world_mut(),prepared);guest.world_mut().run_schedule(StateTransition);
        assert!(guest.world().resource::<IceWorld>().volume().unwrap().geology_income.is_none());
        let original_money=postcard::to_stdvec(guest.world().resource::<Ledger>()).unwrap();
        host.world_mut().increment_change_tick();
        host.world_mut().resource_scope(|w,mut r:Mut<ResearchState>|w.resource_scope(|w,mut l:Mut<Ledger>|assert_eq!(r.purchase(&mut l,Role::Host,w.resource::<Players>(),ResearchRequest{order:OrderId{player:PlayerId::HOST,seq:1},target:ResearchNode::new(ResearchTrack::Geology,1)}).status,PurchaseStatus::Purchased)));
        let cut=|host:&mut App,m:f64,cause|{host.world_mut().increment_change_tick();let dir={let home=host.world().resource::<HomeBase>();crate::tools::use_tool::travel(home.anchor,home.forward,m,100.)};let thermal=ThermalHit{family:ToolFamily::Flame,energy_uj:317};let hit=VolumeHit{surface:SurfaceHit{cause,shape:HitShape::Disc{center:dir,radius_m:0.07},max_area_m2:None,thermal:Some(thermal)},thermal};
            host.world_mut().resource_scope(|w,mut ice:Mut<IceWorld>|w.resource_scope(|w,mut ledger:Mut<Ledger>|{let(_,r)=ice.volume_mut().unwrap().process_with_research(w.resource::<PlanetGrid>(),w.resource::<Balancing>(),&mut ledger,&[hit],Some(&config),Some(w.resource::<ResearchState>())).unwrap();assert!(r.is_some());}));};
        cut(&mut host,24.,Cause::Player(PlayerId::GUEST));
        let states=sender.changes(host.world());let HostFrame::Delta(delta)=outgoing.start_delta(host.world_mut(),states,2).unwrap() else{panic!("actual sparse delta")};
        let Outgoing::Delta(tiles)=&outgoing.pending.as_ref().unwrap().body else{panic!("actual tiles")};let tiles=tiles.clone();
        assert!(delta.meta.states.iter().any(|b|b.key==geology_income::KEY));
        assert_eq!(offer.id.epoch,delta.meta.id.epoch);
        let mut bad=delta.meta.clone();bad.states.retain(|b|b.key!=geology_income::KEY);
        assert!(apply_delta(guest.world_mut(),IncomingDelta{meta:bad,tiles:tiles.clone()},true).is_err());
        assert!(guest.world().resource::<IceWorld>().volume().unwrap().geology_income.is_none());
        assert_eq!(guest.world().resource::<IceWorld>().volume().unwrap().removed_m3(),0.);
        assert_eq!(postcard::to_stdvec(guest.world().resource::<Ledger>()).unwrap(),original_money);
        assert_eq!(guest.world().resource::<ResearchState>().rank(ResearchTrack::Geology),0);
        apply_delta(guest.world_mut(),IncomingDelta{meta:delta.meta.clone(),tiles:tiles.clone()},true).unwrap();
        let audit=host.world().resource::<IceWorld>().volume().unwrap().geology_income.clone().unwrap();assert!(audit.total_premium().unwrap()>0.);
        let v=guest.world().resource::<IceWorld>().volume().unwrap();assert_eq!(v.geology_income.as_ref(),Some(&audit));assert_eq!(v.accounting,host.world().resource::<IceWorld>().volume().unwrap().accounting);
        assert_eq!(guest.world().resource::<ResearchState>().rank(ResearchTrack::Geology),1);
        let actual_money=postcard::to_stdvec(host.world().resource::<Ledger>()).unwrap();
        assert_eq!(postcard::to_stdvec(guest.world().resource::<Ledger>()).unwrap(),actual_money);
        apply_delta(guest.world_mut(),IncomingDelta{meta:delta.meta,tiles},true).unwrap();
        assert_eq!(postcard::to_stdvec(guest.world().resource::<Ledger>()).unwrap(),actual_money);
        assert_eq!(guest.world().resource::<IceWorld>().volume().unwrap().geology_income.as_ref(),Some(&audit));
        // A quiet/heat-free absolute delta does not resend sidecar. A later
        // Dev-only actual receipt must update its high-water but not payout
        // any additional geology royalty; missing changed sidecar rejected.
        let states=sender.changes(host.world());let HostFrame::Delta(quiet)=outgoing.start_delta(host.world_mut(),states,3).unwrap() else{panic!()};let Outgoing::Delta(tiles)=&outgoing.pending.as_ref().unwrap().body else{panic!()};
        assert!(!quiet.meta.states.iter().any(|b|b.key==geology_income::KEY));apply_delta(guest.world_mut(),IncomingDelta{meta:quiet.meta,tiles:tiles.clone()},true).unwrap();
        cut(&mut host,25.,Cause::Dev);let states=sender.changes(host.world());let HostFrame::Delta(delta)=outgoing.start_delta(host.world_mut(),states,4).unwrap() else{panic!()};let Outgoing::Delta(tiles)=&outgoing.pending.as_ref().unwrap().body else{panic!()};let tiles=tiles.clone();
        let mut bad=delta.meta.clone();bad.states.retain(|b|b.key!=geology_income::KEY);assert!(apply_delta(guest.world_mut(),IncomingDelta{meta:bad,tiles:tiles.clone()},true).is_err());
        apply_delta(guest.world_mut(),IncomingDelta{meta:delta.meta,tiles},true).unwrap();
        let v=guest.world().resource::<IceWorld>().volume().unwrap();assert_eq!(v.geology_income.as_ref().unwrap().total_premium().unwrap().to_bits(),audit.total_premium().unwrap().to_bits());
        let states=sender.snapshot(host.world());outgoing.start_snapshot(host.world_mut(),states,5).unwrap();let Outgoing::Snapshot{bytes:Some(raw),..}=&outgoing.pending.as_ref().unwrap().body else{panic!()};let prepared=prepare_volume_snapshot(guest.world(),format_v4::decode_payload(raw).unwrap(),None).unwrap();
        assert_eq!(prepared.volume.geology_income.as_ref(),v.geology_income.as_ref());geology_income::preserve_successor(v.geology_income.as_ref(),prepared.volume.geology_income.as_ref()).unwrap();
        assert!(geology_income::preserve_successor(v.geology_income.as_ref(),None).is_err());
        println!("E128 actual HostDepth/guest transaction sidecar rank1, no duplicate wallet, Dev highwater, full rejoin payload {} B",raw.len());
    }

    #[test]
    fn e114_optional_volume_snapshot_profile_validated_without_legacy_registration_change() {
        let (bytes, _, _) = actual_snapshot(77);
        let mut snapshot = format_v4::decode_payload(&bytes).unwrap();
        let a = stage_app();
        let settings = crate::balancing::campaign::CampaignSettings::parse_fragment(include_str!(
            "../../assets/campaign-profiles/playtest_kompakt.toml"
        ))
        .unwrap();
        let frozen = FrozenCampaignProfile::freeze(settings).unwrap();
        let mut detached = World::new();
        detached.insert_resource(frozen.clone());
        session::append_campaign_snapshot(&detached, &mut snapshot.states).unwrap();
        // Historical strict registered state validation fails explicitly with
        // new campaign metadata; a legacy peer cannot silently default it.
        assert!(Replication::prepare_all(a.world(), &snapshot.states).is_err());
        let encoded = format_v4::encode_payload(&snapshot).unwrap();
        let decoded = format_v4::decode_payload(&encoded).unwrap();
        let checked = prepare_volume_snapshot(a.world(), decoded, None).unwrap();
        assert_eq!(checked.campaign, Some(frozen));
        for invalid in ["__campaign_profile_v99", "__campaign_profile_v1"] {
            let mut damaged = format_v4::decode_payload(&encoded).unwrap();
            damaged.states.push(StateBlob {
                key: invalid.into(),
                data: vec![0],
            });
            assert!(prepare_volume_snapshot(a.world(), damaged, None).is_err());
        }
        let mut invalid = format_v4::decode_payload(&encoded).unwrap();
        let blob = invalid
            .states
            .iter_mut()
            .find(|b| b.key == "__campaign_profile_v1")
            .unwrap();
        blob.data[0] = 0;
        assert!(prepare_volume_snapshot(a.world(), invalid, None).is_err());
        assert!(a.world().get_resource::<FrozenCampaignProfile>().is_none());
    }
    fn offer(depth: &mut GuestDepth, w: &mut World, id: TransferId, bytes: &[u8]) {
        assert!(bytes.len() <= PAGE_BYTES);
        let frame = HostFrame::Snapshot(SnapshotOffer {
            id,
            total_len: bytes.len() as u32,
            digest: checksum(bytes),
            first: page(id, bytes, 0).unwrap(),
        });
        let rx = depth.receive(w, frame, bytes.len()).unwrap();
        assert!(matches!(rx.request,Some(GuestFrame::Staging(got)) if got==id));
        assert!(!rx.resumed && !depth.ready && depth.last.is_none());
    }
    fn await_stage(depth: &mut GuestDepth, w: &mut World) -> Result<TransferId, String> {
        let start = Instant::now();
        loop {
            if let Some(id) = depth.stage_snapshot(w)? {
                return Ok(id);
            }
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "background validation test timed out"
            );
            thread::sleep(Duration::from_millis(1));
        }
    }
    #[test]
    fn e161_interactive_join_requires_exact_current_offer_before_world_install(){
        use crate::session::mode::{ModeRecord,ModePreview,WorldMode,Rules};
        use super::super::mode_sync::{InteractiveJoinReview,JoinOffer,JoinAccepted};
        let (raw,_,ledger)=actual_snapshot(77);
        let mut snapshot=format_v4::decode_payload(&raw).unwrap();
        let SavedWorld::Volume(v)=&snapshot.world else{panic!("actual volume missing")};
        let facts=Rules{seed:v.profile.seed,balancing:&snapshot.balancing,volume:Some(&v.profile),campaign:None};
        let ctx=crate::test_world::Context::default();
        let preview=ModePreview::inspect(WorldMode::Freeplay,facts,&ctx).unwrap();
        let record=ModeRecord::create(&preview,facts,&ctx).unwrap();
        snapshot.states.push(StateBlob{key:"__world_mode_v1".into(),data:record.encode_for_snapshot(facts,&ctx).unwrap()});
        let raw=format_v4::encode_payload(&snapshot).unwrap();
        let mut a=stage_app();a.insert_resource(ctx).insert_resource(InteractiveJoinReview);
        let w=a.world_mut();let old_epoch=w.resource::<SnapshotEpoch>().0;
        let mut depth=GuestDepth::default();let id=TransferId{epoch:3,seq:7};
        offer(&mut depth,w,id,&raw);
        fn await_offer(depth:&mut GuestDepth,w:&mut World)->u64{
            let start=Instant::now();loop{
                assert_eq!(depth.stage_snapshot(w).unwrap(),None);
                if let Some(o)=w.get_resource::<JoinOffer>(){return o.token;}
                assert!(start.elapsed()<Duration::from_secs(8));thread::sleep(Duration::from_millis(1));
            }
        }
        let initial=await_offer(&mut depth,w);
        assert!(depth.has_staging()&&depth.last.is_none());assert_eq!(*w.resource::<Role>(),Role::Solo);
        assert_eq!(w.resource::<SnapshotEpoch>().0,old_epoch);assert!(w.get_resource::<ModeRecord>().is_none());
        let review=w.resource::<JoinOffer>();assert_eq!(review.review.head,Some(record.revision_head()));assert!(!review.review.eligible);
        // A newer authenticated offer invalidates even a just-clicked old
        // approval. No stale confirmation can install the new object.
        w.insert_resource(JoinAccepted(initial));let newer=TransferId{epoch:4,seq:8};offer(&mut depth,w,newer,&raw);
        assert!(w.get_resource::<JoinAccepted>().is_none()&&w.get_resource::<JoinOffer>().is_none());
        let token=await_offer(&mut depth,w);assert_ne!(token,initial);
        w.insert_resource(JoinAccepted(initial));assert_eq!(depth.stage_snapshot(w).unwrap(),None);
        assert_eq!(*w.resource::<Role>(),Role::Solo);assert!(depth.last.is_none());
        w.insert_resource(JoinAccepted(token));assert_eq!(depth.stage_snapshot(w).unwrap(),Some(newer));
        assert_eq!(w.resource::<ModeRecord>(),&record);assert_eq!(*w.resource::<Role>(),Role::Guest);
        assert_eq!(postcard::to_stdvec(w.resource::<Ledger>()).unwrap(),ledger);
        assert!(w.get_resource::<JoinOffer>().is_none()&&w.get_resource::<JoinAccepted>().is_none());
    }
    #[test]
    fn real_snapshot_worker_ack_install_only_after_exact_result_then_ready() {
        let (bytes, saved, ledger) = actual_snapshot(77);
        let mut a = stage_app();
        let w = a.world_mut();
        let epoch = w.resource::<SnapshotEpoch>().0;
        let mut depth = GuestDepth::default();
        let id = TransferId { epoch: 3, seq: 7 };
        offer(&mut depth, w, id, &bytes);
        // First call starts, never installs even if the worker has already
        // completed. Subsequent polling is separate and preserves the old ECS.
        assert_eq!(depth.stage_snapshot(w).unwrap(), None);
        assert!(depth.has_staging() && depth.last.is_none());
        assert_eq!(w.resource::<SnapshotEpoch>().0, epoch);
        assert_eq!(*w.resource::<Role>(), Role::Solo);
        assert_eq!(await_stage(&mut depth, w).unwrap(), id);
        assert!(!depth.has_staging() && !depth.ready);
        assert_eq!(depth.last, Some(id));
        assert_eq!(*w.resource::<Role>(), Role::Guest);
        let v = w.resource::<IceWorld>().volume().unwrap();
        let installed = VolumeSave::from_excavation(
            &v.profile,
            &v.excavation,
            &v.accounting,
            v.simulation_tick,
        )
        .unwrap();
        assert_eq!(installed, saved);
        assert_eq!(postcard::to_stdvec(w.resource::<Ledger>()).unwrap(), ledger);
        let tick = w.resource::<TickVolume>();
        assert!(tick.deltas.is_empty() && tick.contacts.is_empty() && tick.receipt.is_none());
        let rx = depth.receive(w, HostFrame::Ready(id), 16).unwrap();
        assert!(rx.resumed && depth.ready);
    }
    #[test]
    fn checksum_correct_but_semantically_invalid_async_snapshot_never_installs() {
        let mut a = stage_app();
        let w = a.world_mut();
        let epoch = w.resource::<SnapshotEpoch>().0;
        let mut depth = GuestDepth::default();
        let id = TransferId { epoch: 2, seq: 1 };
        let invalid = vec![0x55; 24];
        offer(&mut depth, w, id, &invalid);
        assert_eq!(depth.stage_snapshot(w).unwrap(), None);
        assert!(await_stage(&mut depth, w).is_err());
        assert!(depth.last.is_none() && !depth.ready && !depth.has_staging());
        assert_eq!(w.resource::<SnapshotEpoch>().0, epoch);
        assert_eq!(*w.resource::<Role>(), Role::Solo);
        assert!(w.resource_mut::<SnapshotWorkers>().idle());
    }
    #[test]
    fn stale_local_epoch_cancels_real_validation_and_a_new_offer_cannot_reuse_it() {
        let (old, _, _) = actual_snapshot(77);
        let (new, saved, ledger) = actual_snapshot(88);
        let mut a = stage_app();
        let w = a.world_mut();
        let mut depth = GuestDepth::default();
        let id = TransferId { epoch: 1, seq: 5 };
        offer(&mut depth, w, id, &old);
        assert_eq!(depth.stage_snapshot(w).unwrap(), None);
        let old_token = depth.stage_lease.as_ref().unwrap().cancel.clone();
        let epoch = w.resource::<SnapshotEpoch>().0.wrapping_add(1);
        w.resource_mut::<SnapshotEpoch>().0 = epoch;
        assert!(depth.stage_snapshot(w).is_err());
        assert!(old_token.load(Ordering::Acquire));
        assert!(depth.last.is_none());
        assert_eq!(*w.resource::<Role>(), Role::Solo);
        assert_eq!(w.resource::<SnapshotEpoch>().0, epoch);
        let id2 = TransferId { epoch: 2, seq: 8 };
        offer(&mut depth, w, id2, &new);
        assert_eq!(depth.stage_snapshot(w).unwrap(), None); // old is drained or new starts, never installs old
        assert_eq!(await_stage(&mut depth, w).unwrap(), id2);
        let v = w.resource::<IceWorld>().volume().unwrap();
        assert_eq!(v.profile.seed.0, 88);
        assert_eq!(
            VolumeSave::from_excavation(
                &v.profile,
                &v.excavation,
                &v.accounting,
                v.simulation_tick
            )
            .unwrap(),
            saved
        );
        assert_eq!(postcard::to_stdvec(w.resource::<Ledger>()).unwrap(), ledger);
    }
    #[test]
    fn cancellation_keeps_single_worker_slot_until_abandoned_job_really_exits() {
        // Use an explicit bounded latch to distinguish is_finished from a
        // blocking join without race-dependent wall-clock assumptions.
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let cancel = Arc::new(AtomicBool::new(false));
        let handle = thread::spawn(move || {
            let _ = rx.recv_timeout(Duration::from_secs(3));
            Err::<PreparedVolumeSnapshot, String>("canceled fixture".into())
        });
        let mut slot = SnapshotWorkers {
            serial: 1,
            running: Some(RunningStage {
                serial: 1,
                cancel: cancel.clone(),
                handle,
            }),
        };
        let lease = StageLease {
            serial: 1,
            id: TransferId { epoch: 1, seq: 1 },
            guard: StageGuard {
                epoch: 0,
                state: GameState::Menu,
                role: Role::Solo,
                player: PlayerId::HOST,
            },
            since: Instant::now(),
            cancel: cancel.clone(),
            polls: 0,
            max_poll_ms: 0.,
        };
        drop(lease);
        assert!(cancel.load(Ordering::Acquire));
        assert!(!slot.idle());
        tx.send(()).unwrap();
        let start = Instant::now();
        while !slot.idle() {
            assert!(start.elapsed() < Duration::from_secs(2));
            thread::sleep(Duration::from_millis(1));
        }
        assert!(slot.running.is_none());
    }
}
