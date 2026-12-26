//! Protocol 5 volume transfer. Full baselines and absolute sparse updates are
//! distinct generations. At most one immutable logical transfer is in flight;
//! newer host changes coalesce in VolumeRound's independent network dirty sets.
//! The guest requests bounded pages/precise missing tile keys and never
//! evaluates heat or books income locally.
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
}
impl HostDepth {
    pub fn reset(&mut self) {
        self.pending = None;
        self.phase = Phase::Baseline;
        self.ready = false;
        self.bytes = 0;
        self.started = None;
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
        states: Vec<StateBlob>,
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
        clear_dirty(world);
        Ok(HostFrame::Snapshot(offer))
    }
    /// Serialize only dirty absolute tiles and affected field/account rows.
    /// No complete map at each tick. A finished field implicitly clears its
    /// previous tiles, which need not be transmitted one by one.
    pub fn start_delta(
        &mut self,
        world: &mut World,
        states: Vec<StateBlob>,
        seq: u64,
    ) -> Result<HostFrame, String> {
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
#[derive(Default)]
pub(crate) struct GuestDepth {
    epoch: Option<u64>,
    last: Option<TransferId>,
    incoming: Option<Incoming>,
    staging: Option<IncomingSnapshot>,
    requested: Option<Instant>,
    retries: u8,
    bad_chunks: u8,
    pub ready: bool,
    started: Option<Instant>,
    received: usize,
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
        self.requested = None;
        self.retries = 0;
        self.bad_chunks = 0;
        self.ready = false;
    }
    pub fn active(&self) -> bool {
        self.epoch.is_some()
    }
    pub fn has_staging(&self) -> bool {
        self.staging.is_some()
    }
    /// Run on the next receive invocation, after the Staging credit was
    /// queued to the independent transport. No guest control or partial
    /// gameplay until this semantic validation actually completes.
    pub fn stage_snapshot(&mut self, world: &mut World) -> Result<Option<TransferId>, String> {
        let Some(s) = self.staging.take() else {
            return Ok(None);
        };
        let id = s.id;
        let started = Instant::now();
        apply_snapshot(world, format_v4::decode_payload(&s.bytes)?)?;
        self.last = Some(id);
        info!(
            "Koop-Volumen-Snapshot vollständig und atomar übernommen ({:.3}s Validierung)",
            started.elapsed().as_secs_f64()
        );
        Ok(Some(id))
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
                    self.staging = Some(s);
                    self.requested = None;
                    self.retries = 0;
                    out.request = Some(GuestFrame::Staging(id));
                    return Ok(out);
                }
                Incoming::Delta(d) => {
                    let id = d.meta.id;
                    apply_delta(world, d, self.ready)?;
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
pub(crate) fn apply_snapshot(world: &mut World, snapshot: SaveSnapshot) -> Result<(), String> {
    let SaveSnapshot {
        balancing: values,
        states: blobs,
        world: stored,
    } = snapshot;
    let SavedWorld::Volume(saved) = stored else {
        return Err("Volumensnapshot ohne Volumenprofil.".into());
    };
    values.validate()?;
    let mut states = Replication::prepare_all(world, &blobs)?;
    let seed = states.resource::<RoundInfo>().seed;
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
    let baseline = volume.strata.baseline(&grid, &volume.relief);
    volume.excavation = saved.stage_excavation(&grid, &baseline, &volume.rules)?;
    drop(baseline);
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
    volume.simulation_tick = saved.simulation_tick;
    let keys = volume.excavation.depth().changed_keys().collect::<Vec<_>>();
    let fields = volume
        .excavation
        .field_ledgers()
        .map(|(h, _)| h)
        .collect::<Vec<_>>();
    volume.mark_received(keys, fields);
    let same = *world.resource::<State<GameState>>().get() == GameState::Playing
        && *world.resource::<Role>() == Role::Guest
        && world.resource::<LocalPlayer>().0 == PlayerId::GUEST
        && world.resource::<RoundInfo>().seed == seed
        && postcard::to_stdvec(world.resource::<Balancing>()).ok()
            == postcard::to_stdvec(&values).ok()
        && world
            .resource::<IceWorld>()
            .volume()
            .is_some_and(|v| v.profile == volume.profile);
    if !same {
        session::begin_session_with_geometry(
            world,
            Role::Guest,
            PlayerId::GUEST,
            values.clone(),
            seed,
            grid,
        );
    }
    let grid = world.resource::<PlanetGrid>();
    let mut ice = IceWorld::new(grid, values.welt.abschluss_prozent);
    ice.install_volume(volume);
    world.insert_resource(ice);
    Replication::install_prepared(world, &mut states);
    let mut tick = world.resource_mut::<TickVolume>();
    tick.deltas.clear();
    tick.contacts.clear();
    tick.receipt = None;
    let mut epoch = world.resource_mut::<SnapshotEpoch>();
    epoch.0 = epoch.0.wrapping_add(1);
    Ok(())
}

pub(crate) fn validate_core_changes(
    world: &World,
    prepared: &PreparedChanges,
    count: u32,
    is_complete: impl Fn(HexId) -> bool,
) -> Result<(), String> {
    let values = world.resource::<Balancing>();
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
    let IncomingDelta { meta, tiles } = delta;
    let prepared = Replication::prepare_changes(world, &meta.states)?;
    let ledger = prepared.get::<Ledger>(world);
    let values = world.resource::<Balancing>();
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
    validate_core_changes(world, &prepared, completed, |h| {
        meta.fields
            .binary_search_by_key(&h, |(hex, _)| *hex)
            .map_or_else(
                |_| volume.excavation.is_complete(h),
                |i| meta.fields[i].1.completed,
            )
    })?;
    meta.accounting.validate_wallet(ledger, values)?;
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
    world.resource_scope(|world, mut ice: Mut<IceWorld>| {
        let grid = world.resource::<PlanetGrid>();
        let v = ice.volume_mut().ok_or("Volumenrunde fehlt.")?;
        let baseline = v.strata.baseline(grid, &v.relief);
        v.excavation
            .install_replica_update(grid, &baseline, &v.rules, &tiles, &meta.fields)?;
        drop(baseline);
        v.accounting.install_update(account);
        v.simulation_tick = meta.simulation_tick;
        v.mark_received(
            tiles.iter().map(|(k, _)| *k),
            meta.fields.iter().map(|(h, _)| *h),
        );
        Ok::<(), String>(())
    })?;
    Replication::install_changes(world, prepared);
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
}
