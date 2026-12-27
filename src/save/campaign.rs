//! Explicit E114 campaign envelope. The individual planet bodies are the
//! existing V4 codec, including its legacy adapter and complete accounting.
//! V5 on disk is NOT the network protocol and never changes the default slot.
use super::{
    PendingFile, Prepared, SaveSnapshot, VERSION as ROUND_VERSION, check_cancel, decode_payload,
    depth::{self, Envelope},
    format_v4, kind, prepare_cancellable, prepare_cancellable_profile, stage_sections, versions,
};
use crate::{
    economy::research::ResearchState,
    session::{FrozenCampaignProfile, Role, RoundInfo, SnapshotEpoch},
    test_world::{self, Context},
    victory::timelapse::{HistoryArchive, MAX_HISTORY_BYTES},
};
use bevy::prelude::*;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

pub(super) const VERSION: u32 = 5;
const MAGIC: &[u8; 4] = b"CP01";
const MAGIC_PROFILE: &[u8; 4] = b"CP02";
const META_HEADER: usize = 12;
const RESEARCH_META_MAGIC: &[u8; 4] = b"RCP1";
const MAX_PROFILE_META_BYTES: usize = 2 * FrozenCampaignProfile::MAX_BYTES + 8;
// CP02 outer envelope is unchanged. The nested HCP1 tag extends its old
// profile-only FCP1 or RCP1 data with per-planet history. No new V4 fields.
const HISTORY_META_MAGIC: &[u8; 4] = b"HCP1";
const HISTORY_META_HEADER: usize = 12;
const HEADER: usize = 40;
const ENTRY: usize = 20;
const MAX_PLANETS: usize = 256;

/// Stable independent identity; never derived from seed, geometry or filename.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CampaignId(pub [u8; 16]);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlanetId(pub u64);
#[derive(Clone, Debug)]
pub struct CampaignSummary {
    pub id: CampaignId,
    pub active: PlanetId,
    pub planets: Vec<PlanetId>,
}
#[derive(Clone, Copy, Debug, Resource)]
pub(super) struct ActivePlanet {
    pub id: CampaignId,
    pub planet: PlanetId,
    pub epoch: u64,
}
struct Planet {
    id: PlanetId,
    body: Vec<u8>,
}
struct Archive {
    id: CampaignId,
    active: PlanetId,
    next: u64,
    planets: Vec<Planet>,
    frozen_profile: Option<FrozenCampaignProfile>,
    research: Option<ResearchState>,
    histories: BTreeMap<PlanetId, Vec<u8>>,
}
impl Archive {
    fn new(body: Vec<u8>) -> Result<Self, String> {
        let mut id = [0; 16];
        getrandom::fill(&mut id).map_err(|e| format!("Kampagnen-ID: {e}"))?;
        if id == [0; 16] {
            return Err("Ungültige Kampagnen-ID.".into());
        }
        Ok(Self {
            id: CampaignId(id),
            active: PlanetId(1),
            next: 2,
            frozen_profile: None,
            research: None,
            histories: BTreeMap::new(),
            planets: vec![Planet {
                id: PlanetId(1),
                body,
            }],
        })
    }
    fn body(&self, id: PlanetId) -> Result<&[u8], String> {
        self.planets
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.body.as_slice())
            .ok_or("Planet gehört nicht zu dieser Kampagne.".into())
    }
    fn checked_snapshot(&self, id: PlanetId) -> Result<SaveSnapshot, String> {
        let snapshot = format_v4::decode_payload(self.body(id)?)?;
        if self.frozen_profile.is_some()
            && !matches!(&snapshot.world, format_v4::SavedWorld::Volume(_))
        {
            return Err("Eingefrorene Kampagnenprofile benoetigen einen Volumenplaneten.".into());
        }
        Ok(snapshot)
    }
    fn summary(&self) -> CampaignSummary {
        CampaignSummary {
            id: self.id,
            active: self.active,
            planets: self.planets.iter().map(|p| p.id).collect(),
        }
    }
    fn push(&mut self, body: Vec<u8>) -> Result<PlanetId, String> {
        if self.planets.len() >= MAX_PLANETS {
            return Err("Kampagnenlimit erreicht.".into());
        }
        let id = PlanetId(self.next);
        self.next = self.next.checked_add(1).ok_or("Planet-ID erschöpft.")?;
        self.planets.push(Planet { id, body });
        Ok(id)
    }
    fn profile_metadata(&self) -> Result<Option<Vec<u8>>, String> {
        Ok(match (&self.frozen_profile, &self.research) {
            (None, None) => None,
            (Some(p), None) => Some(p.encode()?), // exact historical CP02/FCP1
            (Some(p), Some(r)) => {
                ResearchState::restore(p.settings(), r.snapshot())?;
                let profile = p.encode()?;
                let research = r.encode_snapshot()?;
                let mut bytes = Vec::with_capacity(8 + profile.len() + research.len());
                bytes.extend_from_slice(RESEARCH_META_MAGIC);
                bytes.extend_from_slice(&(profile.len() as u32).to_le_bytes());
                bytes.extend(profile);
                bytes.extend(research);
                Some(bytes)
            }
            (None, Some(_)) => return Err("Forschungsstand ohne eingefrorenes Profil".into()),
        })
    }
    fn history_budget(&self, selected: PlanetId) -> Result<usize, String> {
        self.body(selected)?;
        let profile_len = self.profile_metadata()?.map_or(0, |p| p.len());
        let base = HEADER + META_HEADER + HISTORY_META_HEADER + profile_len + ENTRY;
        let body_bytes = self
            .planets
            .iter()
            .try_fold(base, |n, p| n.checked_add(ENTRY)?.checked_add(p.body.len()));
        self.histories
            .iter()
            .filter(|(id, _)| **id != selected)
            .try_fold(
                body_bytes.ok_or("Kampagnengroesse uebergelaufen")?,
                |n, (_, b)| n.checked_add(ENTRY)?.checked_add(b.len()),
            )
            .and_then(|n| depth::MAX_SAVE_PAYLOAD.checked_sub(n))
            .map(|n| n.min(MAX_HISTORY_BYTES))
            .ok_or("Kein Platz fuer bestaetigten Verlauf im 256-MiB-Kampagnenlimit.".into())
    }
    fn metadata(&self) -> Result<Option<Vec<u8>>, String> {
        let profile = self.profile_metadata()?;
        if self.histories.is_empty() {
            return Ok(profile);
        }
        if self.histories.len() > self.planets.len() {
            return Err("Zu viele Zeitrafferabschnitte".into());
        }
        let p = profile.as_deref().unwrap_or(&[]);
        let len = self
            .histories
            .values()
            .try_fold(HISTORY_META_HEADER + p.len(), |n, b| {
                n.checked_add(ENTRY)?.checked_add(b.len())
            })
            .filter(|&n| n <= depth::MAX_SAVE_PAYLOAD)
            .ok_or("Zeitraffermetadaten zu gross")?;
        let mut b = Vec::new();
        b.try_reserve_exact(len)
            .map_err(|_| "Zu wenig Speicher fuer Kampagnenverlauf")?;
        b.extend_from_slice(HISTORY_META_MAGIC);
        b.extend_from_slice(&(p.len() as u32).to_le_bytes());
        b.extend_from_slice(&(self.histories.len() as u32).to_le_bytes());
        b.extend_from_slice(p);
        for (id, history) in &self.histories {
            self.body(*id)?;
            if history.len() > MAX_HISTORY_BYTES {
                return Err("Zeitraffer zu gross".into());
            }
            b.extend_from_slice(&id.0.to_le_bytes());
            b.extend_from_slice(&(history.len() as u32).to_le_bytes());
            b.extend_from_slice(&depth::checksum(history).to_le_bytes());
            b.extend_from_slice(history);
        }
        Ok(Some(b))
    }
    fn encode(&self) -> Result<Vec<u8>, String> {
        self.body(self.active)?;
        let meta = self.metadata()?;
        let initial = HEADER + meta.as_ref().map_or(0, |p| META_HEADER + p.len());
        let len = self
            .planets
            .iter()
            .try_fold(initial, |n, p| {
                n.checked_add(ENTRY)?.checked_add(p.body.len())
            })
            .filter(|&n| n <= depth::MAX_SAVE_PAYLOAD)
            .ok_or("Kampagne überschreitet das 256-MiB-Dateilimit.")?;
        let mut b = Vec::new();
        b.try_reserve_exact(len)
            .map_err(|_| "Zu wenig Speicher für Kampagne.")?;
        b.extend_from_slice(if meta.is_some() { MAGIC_PROFILE } else { MAGIC });
        b.extend_from_slice(&self.id.0);
        b.extend_from_slice(&self.active.0.to_le_bytes());
        b.extend_from_slice(&self.next.to_le_bytes());
        b.extend_from_slice(&(self.planets.len() as u32).to_le_bytes());
        if let Some(meta) = meta {
            b.extend_from_slice(&(meta.len() as u32).to_le_bytes());
            b.extend_from_slice(&depth::checksum(&meta).to_le_bytes());
            b.extend_from_slice(&meta);
        }
        for p in &self.planets {
            b.extend_from_slice(&p.id.0.to_le_bytes());
            b.extend_from_slice(&(p.body.len() as u32).to_le_bytes());
            b.extend_from_slice(&depth::checksum(&p.body).to_le_bytes());
            b.extend_from_slice(&p.body);
        }
        Ok(b)
    }
    fn decode(mut b: &[u8]) -> Result<Self, String> {
        if b.len() > depth::MAX_SAVE_PAYLOAD {
            return Err("Kampagne zu groß.".into());
        }
        let h = take(&mut b, HEADER)?;
        if &h[..4] != MAGIC && &h[..4] != MAGIC_PROFILE {
            return Err("Unbekanntes Kampagnenformat.".into());
        }
        let id = CampaignId(h[4..20].try_into().unwrap());
        let active = PlanetId(u64::from_le_bytes(h[20..28].try_into().unwrap()));
        let next = u64::from_le_bytes(h[28..36].try_into().unwrap());
        let count = u32::from_le_bytes(h[36..40].try_into().unwrap()) as usize;
        if id.0 == [0; 16] || count == 0 || count > MAX_PLANETS || count > b.len() / ENTRY {
            return Err("Ungültiger Kampagnenkopf.".into());
        }
        let mut histories = BTreeMap::new();
        let (frozen_profile, research) = if &h[..4] == MAGIC_PROFILE {
            let mh = take(&mut b, META_HEADER)?;
            let n = u32::from_le_bytes(mh[..4].try_into().unwrap()) as usize;
            if n > depth::MAX_SAVE_PAYLOAD {
                return Err("Kampagnenmetadaten zu gross.".into());
            }
            let raw = take(&mut b, n)?;
            if depth::checksum(raw) != u64::from_le_bytes(mh[4..].try_into().unwrap()) {
                return Err("Beschaedigte Kampagnenmetadaten.".into());
            }
            if raw.starts_with(HISTORY_META_MAGIC) {
                let mut data = &raw[4..];
                let profile_len =
                    u32::from_le_bytes(take(&mut data, 4)?.try_into().unwrap()) as usize;
                let history_count =
                    u32::from_le_bytes(take(&mut data, 4)?.try_into().unwrap()) as usize;
                if profile_len > MAX_PROFILE_META_BYTES
                    || history_count == 0
                    || history_count > count
                {
                    return Err("Ungueltige Zeitraffermetadatenlaenge.".into());
                }
                let profile = take(&mut data, profile_len)?;
                let decoded = if profile.is_empty() {
                    (None, None)
                } else {
                    decode_profile(profile)?
                };
                let mut last = 0;
                for _ in 0..history_count {
                    let e = take(&mut data, ENTRY)?;
                    let id = PlanetId(u64::from_le_bytes(e[..8].try_into().unwrap()));
                    let n = u32::from_le_bytes(e[8..12].try_into().unwrap()) as usize;
                    let hash = u64::from_le_bytes(e[12..].try_into().unwrap());
                    if id.0 <= last || id.0 >= next || n > MAX_HISTORY_BYTES {
                        return Err("Ungueltige Zeitraffer-Planet-ID/Laenge.".into());
                    }
                    last = id.0;
                    let raw_history = take(&mut data, n)?;
                    if depth::checksum(raw_history) != hash {
                        return Err("Beschaedigter Zeitraffer.".into());
                    }
                    HistoryArchive::decode(raw_history)?;
                    let mut owned = Vec::new();
                    owned
                        .try_reserve_exact(n)
                        .map_err(|_| "Zu wenig Speicher fuer Zeitraffer")?;
                    owned.extend_from_slice(raw_history);
                    histories.insert(id, owned);
                }
                if !data.is_empty() {
                    return Err("Unerwartete Zeitraffer-Restbytes.".into());
                }
                decoded
            } else {
                decode_profile(raw)?
            }
        } else {
            (None, None)
        };
        let mut planets = Vec::with_capacity(count);
        let mut last = 0;
        for _ in 0..count {
            let e = take(&mut b, ENTRY)?;
            let id = PlanetId(u64::from_le_bytes(e[..8].try_into().unwrap()));
            let len = u32::from_le_bytes(e[8..12].try_into().unwrap()) as usize;
            let hash = u64::from_le_bytes(e[12..].try_into().unwrap());
            if id.0 <= last || id.0 >= next || len < 16 {
                return Err("Ungültige oder doppelte Planet-ID/Rundendaten.".into());
            }
            last = id.0;
            let body = take(&mut b, len)?;
            if &body[..4] != b"SV41" || depth::checksum(body) != hash {
                return Err("Beschädigter Planet in Kampagne.".into());
            }
            // Bounds are checked before copying. The ordinary V4 decoder and
            // exact semantic validator run before a planet can be installed.
            let mut owned = Vec::new();
            owned
                .try_reserve_exact(len)
                .map_err(|_| "Zu wenig Speicher für Planeten.")?;
            owned.extend_from_slice(body);
            planets.push(Planet { id, body: owned });
        }
        if !b.is_empty() {
            return Err("Unerwartete Kampagnen-Restbytes.".into());
        }
        let a = Self {
            id,
            active,
            next,
            planets,
            frozen_profile,
            research,
            histories,
        };
        a.body(active)?;
        for id in a.histories.keys() {
            a.body(*id)?;
        }
        Ok(a)
    }
}
fn decode_profile(
    raw: &[u8],
) -> Result<(Option<FrozenCampaignProfile>, Option<ResearchState>), String> {
    if raw.len() > MAX_PROFILE_META_BYTES {
        return Err("Kampagnenprofil-Metadaten zu gross.".into());
    }
    if raw.starts_with(RESEARCH_META_MAGIC) {
        let mut data = &raw[4..];
        let n = u32::from_le_bytes(take(&mut data, 4)?.try_into().unwrap()) as usize;
        if n > FrozenCampaignProfile::MAX_BYTES {
            return Err("Kampagnenprofil-Metadaten zu gross".into());
        }
        let profile = FrozenCampaignProfile::decode(take(&mut data, n)?)?;
        let research = ResearchState::decode_snapshot(profile.settings(), data)?;
        Ok((Some(profile), Some(research)))
    } else {
        Ok((Some(FrozenCampaignProfile::decode(raw)?), None))
    }
}
fn take<'a>(b: &mut &'a [u8], n: usize) -> Result<&'a [u8], String> {
    if n > b.len() {
        return Err("Unvollständige Kampagnendaten.".into());
    }
    let (a, rest) = b.split_at(n);
    *b = rest;
    Ok(a)
}

/// Explicit new-slot convention; an existing V1-V4 file with this suffix is
/// NOT overwritten by the V5 writer. The normal .eis path remains unchanged.
pub(super) fn requested(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|s| s.to_ascii_lowercase().ends_with(".campaign.eis"))
}
fn previous_path(path: &Path) -> Result<PathBuf, String> {
    let mut name = path
        .file_name()
        .ok_or("Ungültiger Kampagnenpfad.")?
        .to_owned();
    name.push(".previous.eis");
    Ok(path.with_file_name(name))
}
fn existing_head(path: &Path, ctx: &Context) -> Result<Option<Envelope>, String> {
    ctx.check_save_path(path, false)?;
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    if !meta.is_file() {
        return Err("Keine reguläre Kampagnendatei.".into());
    }
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    depth::preview_envelope_for(&mut f, meta.len(), versions(kind(ctx)), kind(ctx)).map(Some)
}
pub(super) fn reject_downgrade(path: &Path, ctx: &Context) -> Result<(), String> {
    // Preserve historical V4 writer behaviour, even if a non-campaign target
    // contains invalid old bytes. Only explicitly versioned campaigns differ.
    if let Ok(mut f) = File::open(path) {
        let mut h = [0; 12];
        if f.read_exact(&mut h).is_ok()
            && &h[..8] == kind(ctx).magic()
            && u32::from_le_bytes(h[8..].try_into().unwrap()) >= VERSION
        {
            return Err(
                "Kampagne nicht als Einzelplanet überschreiben; .campaign.eis verwenden.".into(),
            );
        }
    }
    Ok(())
}
fn read(path: &Path, ctx: &Context) -> Result<(Envelope, Vec<u8>), String> {
    ctx.check_save_path(path, false)?;
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let meta = f.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("Keine reguläre Kampagnendatei.".into());
    }
    depth::read_envelope_for(&mut f, meta.len(), versions(kind(ctx)), kind(ctx))
}
fn frozen_identity(snapshot: &SaveSnapshot) -> Result<(u64, u64, u64, Vec<u8>,Option<Vec<u8>>), String> {
    let round = snapshot
        .states
        .iter()
        .find(|s| s.key == "runde")
        .ok_or("Kampagnenplanet ohne Rundendaten.")?;
    let info: RoundInfo = postcard::from_bytes(&round.data).map_err(|e| e.to_string())?;
    let profile = match &snapshot.world {
        format_v4::SavedWorld::Volume(v) => {
            postcard::to_stdvec(&v.profile).map_err(|e| e.to_string())?
        }
        _ => Vec::new(),
    };
    Ok((
        info.seed,
        f64::from(snapshot.balancing.welt.radius_m).to_bits(),
        snapshot.balancing.welt.hex_ziel_m2.to_bits(),
        profile,
        crate::session::mode::mode_blob(&snapshot.states)?.map(<[u8]>::to_vec),
    ))
}

/// The worker can stage the primary and previous generation but only the
/// coordinator that owns the current round may publish, exactly as with V4.
pub(super) struct PendingCampaign {
    path: PathBuf,
    expected: Option<Envelope>,
    backup: Option<(PendingFile, Option<Envelope>)>,
}
impl PendingCampaign {
    pub(super) fn publish(self, main: PendingFile, ctx: &Context) -> Result<PathBuf, String> {
        ctx.check_save_path(&self.path, true)?;
        if existing_head(&self.path, ctx)? != self.expected {
            return Err("Kampagne inzwischen verändert; erneut laden.".into());
        }
        // Never delete/rename away the live primary first. Either rename
        // failure leaves it intact; the backup is published before primary.
        if let Some((b, expected)) = self.backup {
            ctx.check_save_path(&b.target, true)?;
            if existing_head(&b.target, ctx)? != expected {
                return Err("Sicherung inzwischen verändert.".into());
            }
            b.publish()?;
        }
        main.publish()
    }
}
fn stage(
    path: &Path,
    ctx: &Context,
    a: &Archive,
    old: Option<(Envelope, Vec<u8>)>,
    cancel: Option<&AtomicBool>,
) -> Result<(PendingFile, PendingCampaign), String> {
    check_cancel(cancel)?;
    let data = a.encode()?;
    let header = Envelope::for_payload(VERSION, &data)?.header_kind(kind(ctx));
    let main = stage_sections(
        path,
        &[&header, &data],
        || ctx.check_save_path(path, true),
        cancel,
    )?;
    let expected = old.as_ref().map(|(h, _)| *h);
    let backup = if let Some((old_header, bytes)) = old {
        let backup_path = previous_path(path)?;
        // Never overwrite some unrelated save already using the deterministic
        // backup filename. A previous generated backup must have the same ID.
        let prior_backup = existing_head(&backup_path, ctx)?;
        if let Some(head) = prior_backup {
            let mut f = File::open(&backup_path).map_err(|e| e.to_string())?;
            let mut prefix = [0; depth::SAVE_HEADER_BYTES + 20];
            f.read_exact(&mut prefix).map_err(|e| e.to_string())?;
            if head.version != VERSION
                || prefix[..depth::SAVE_HEADER_BYTES] != head.header_kind(kind(ctx))
                || (&prefix[depth::SAVE_HEADER_BYTES..depth::SAVE_HEADER_BYTES + 4] != MAGIC
                    && &prefix[depth::SAVE_HEADER_BYTES..depth::SAVE_HEADER_BYTES + 4]
                        != MAGIC_PROFILE)
                || prefix[depth::SAVE_HEADER_BYTES + 4..] != a.id.0
            {
                return Err(
                    "Sicherungsdateiname ist durch einen anderen Spielstand belegt.".into(),
                );
            }
        }
        let h = old_header.header_kind(kind(ctx));
        Some((
            stage_sections(
                &backup_path,
                &[&h, &bytes],
                || ctx.check_save_path(&backup_path, true),
                cancel,
            )?,
            prior_backup,
        ))
    } else {
        None
    };
    check_cancel(cancel)?;
    Ok((
        main,
        PendingCampaign {
            path: path.to_owned(),
            expected,
            backup,
        },
    ))
}
pub(super) fn stage_round(
    path: &Path,
    ctx: &Context,
    registry: &World,
    snapshot: SaveSnapshot,
    body: Vec<u8>,
    active: Option<ActivePlanet>,
    frozen_profile: Option<FrozenCampaignProfile>,
    research: Option<ResearchState>,
    history: Option<HistoryArchive>,
    cancel: Option<&AtomicBool>,
) -> Result<(PendingFile, PendingCampaign), String> {
    if frozen_profile.is_some() && !matches!(&snapshot.world, format_v4::SavedWorld::Volume(_)) {
        return Err("Eingefrorene Kampagne braucht eine Volumenrunde.".into());
    }
    let identity = frozen_identity(&snapshot)?;
    let prepared = prepare_cancellable_profile(registry, snapshot, cancel,frozen_profile.as_ref(),research.as_ref())?;
    let current_history = history.map(|h| prepared.validate_history(h)).transpose()?;
    let old = existing_head(path, ctx)?
        .map(|_| read(path, ctx))
        .transpose()?;
    let mut a = if let Some((h, bytes)) = &old {
        if h.version != VERSION {
            return Err(
                "Einzelspielstand zunächst ausdrücklich in neue Kampagnendatei migrieren.".into(),
            );
        }
        let mut a = Archive::decode(bytes)?;
        if a.frozen_profile != frozen_profile {
            return Err("Kampagnenprofil passt nicht zur gespeicherten eingefrorenen Kampagne; keine automatische Migration.".into());
        }
        let planet = if let Some(link) = active {
            if link.id != a.id {
                return Err("Geladene Runde gehört zu einer anderen Kampagne.".into());
            }
            link.planet
        } else {
            if a.planets.len() != 1 {
                return Err("Mehrplanetenkampagne zuerst gezielt laden.".into());
            }
            a.active
        };
        let prior = a.checked_snapshot(planet)?;
        if crate::session::expedition_identity(&prior.states)?
            != prepared.expedition.as_ref().map(|p|p.settings.clone()) {
            return Err("expedition profile may not be changed or dropped in existing campaign planet".into());
        }
        let prior_identity=frozen_identity(&prior)?;
        let same_generation=prior_identity.0==identity.0&&prior_identity.1==identity.1&&prior_identity.2==identity.2&&prior_identity.3==identity.3;
        let mode_same=if prior_identity.4==identity.4{true}else{
            let old=prepare_cancellable_profile(registry,prior.clone(),cancel,a.frozen_profile.as_ref(),a.research.as_ref())?;
            super::validate_mode_successor(&old,&prepared,frozen_profile.as_ref(),ctx)?;
            true
        };
        if !same_generation||!mode_same {
            return Err("Seed, Raster oder Weltprofil des Planeten stimmen nicht überein.".into());
        }
        // Pay-state never disappears or changes immutable layout on overwrite.
        let station_active=crate::game::station_runtime::saved_station_blob(&prior.states)?.is_some()||prepared.station.is_some();
        let geology_active=prior.states.iter().any(|b|b.key==crate::economy::geology_income::KEY||b.key==crate::economy::geology_income::NATURAL_KEY)
            ||prepared.volume.as_ref().and_then(|v|v.geology_income.as_ref()).is_some();
        let natural_active=prior.states.iter().any(|b|b.key==crate::planet::reaction_runtime::NATURAL_SOURCE_KEY)||prepared.natural.is_some();
        if station_active||geology_active||natural_active{
            let old=prepare_cancellable_profile(registry,prior.clone(),cancel,a.frozen_profile.as_ref(),a.research.as_ref())?;
            if station_active{super::validate_persisted_station_successor(&old,&prepared)?;}
            if natural_active{super::validate_persisted_natural_successor(&old,&prepared)?;}
            if geology_active{crate::economy::geology_income::preserve_successor(old.volume.as_ref().and_then(|v|v.geology_income.as_ref()),prepared.volume.as_ref().and_then(|v|v.geology_income.as_ref()))?;}
        }
        // Backup is a complete validated previous generation, not corrupted
        // bytes copied solely because their header happens to parse.
        let prev_active = if planet == a.active {
            prior
        } else {
            a.checked_snapshot(a.active)?
        };
        let previous = prepare_cancellable_profile(registry, prev_active, cancel,a.frozen_profile.as_ref(),a.research.as_ref())?;
        if let Some(raw) = a.histories.get(&a.active) {
            previous.validate_history(HistoryArchive::decode(raw)?)?;
        }
        if let Some(raw) = a.histories.get(&planet) {
            let old_history = HistoryArchive::decode(raw)?;
            if !current_history
                .as_ref()
                .is_some_and(|new| new.extends_observations(&old_history))
            {
                return Err("Vorheriger bestaetigter Zeitraffer wuerde verloren gehen; Kampagne zuerst laden.".into());
            }
        }
        a.planets.iter_mut().find(|p| p.id == planet).unwrap().body = body;
        a.active = planet;
        a.research = research;
        a
    } else {
        let mut a = Archive::new(body)?;
        a.frozen_profile = frozen_profile;
        a.research = research;
        a
    };
    if let Some(history) = current_history {
        let budget = a.history_budget(a.active)?;
        let bytes = history.encode_bounded(budget)?;
        a.histories.insert(a.active, bytes);
    }
    stage(path, ctx, &a, old, cancel)
}

pub(super) fn prepare_loaded(
    world: &World,
    bytes: &[u8],
    selected: Option<PlanetId>,
) -> Result<Prepared, String> {
    let a = Archive::decode(bytes)?;
    let planet = selected.unwrap_or(a.active);
    let mut p = prepare_cancellable_profile(world,a.checked_snapshot(planet)?,None,a.frozen_profile.as_ref(),a.research.as_ref())?;
    p.frozen_profile = a.frozen_profile.clone();
    p.research = a.research.clone().or(a
        .frozen_profile
        .as_ref()
        .map(|p| ResearchState::from_frozen(p.settings()))
        .transpose()?);
    if let Some(raw) = a.histories.get(&planet) {
        p.attach_history(HistoryArchive::decode(raw)?)?;
    }
    p.campaign = Some(ActivePlanet {
        id: a.id,
        planet,
        epoch: 0,
    });
    Ok(p)
}

/// Local campaign metadata; the frontend can select a stable ID without
/// inventing a second simulation, net registration or cross-planet economy.
#[allow(dead_code)] // E138/E156 frontend consumes these explicit APIs.
pub fn summary(world: &World, path: &Path) -> Result<CampaignSummary, String> {
    let (h, b) = read(path, test_world::for_world(world))?;
    if h.version != VERSION {
        return Err("Kein Kampagnen-Spielstand.".into());
    }
    Ok(Archive::decode(&b)?.summary())
}
#[allow(dead_code)]
pub fn load_planet(world: &World, path: &Path, id: PlanetId) -> Result<Prepared, String> {
    let (h, b) = read(path, test_world::for_world(world))?;
    if h.version != VERSION {
        return Err("Kein Kampagnen-Spielstand.".into());
    }
    prepare_loaded(world, &b, Some(id))
}
/// Import one *exact existing* historical round from another explicit file.
/// The original is never touched. Existing campaign requires matching ID;
/// each import receives a distinct ID even with equal world seed.
#[allow(dead_code)]
pub fn import_planet(
    world: &World,
    source: &Path,
    destination: &Path,
    expected: Option<CampaignId>,
) -> Result<PlanetId, String> {
    if world.get_resource::<Role>() == Some(&Role::Guest) {
        return Err("Nur Solo/Host darf eine Kampagne ändern.".into());
    }
    let ctx = test_world::for_world(world);
    if !requested(destination) {
        return Err("Neuer Kampagnenpfad muss .campaign.eis enden.".into());
    }
    let (h, b) = read(source, ctx)?;
    if h.version == VERSION {
        return Err("Einzelplanet als Importquelle erforderlich.".into());
    }
    let snapshot = decode_payload(h.version, &b)?;
    let body = if h.version == ROUND_VERSION {
        b
    } else {
        format_v4::encode_payload(&snapshot)?
    };
    prepare_cancellable(world, snapshot, None)?;
    let old = existing_head(destination, ctx)?
        .map(|_| read(destination, ctx))
        .transpose()?;
    let (a, id) = if let Some((h, b)) = &old {
        if h.version != VERSION {
            return Err("Ziel ist kein Kampagnen-Spielstand.".into());
        }
        let mut a = Archive::decode(b)?;
        if a.frozen_profile.is_some() {
            return Err("Historischen Einzelplaneten nicht automatisch einem eingefrorenen Kampagnenprofil zuweisen.".into());
        }
        if expected != Some(a.id) {
            return Err("Kampagnen-ID nicht bestätigt.".into());
        }
        prepare_cancellable(world, a.checked_snapshot(a.active)?, None)?;
        let id = a.push(body)?;
        (a, id)
    } else {
        if expected.is_some() {
            return Err("Kampagne fehlt.".into());
        }
        (Archive::new(body)?, PlanetId(1))
    };
    let (file, pending) = stage(destination, ctx, &a, old, None)?;
    pending.publish(file, ctx)?;
    Ok(id)
}
/// Recovery is explicit: load the validated last complete generation, never
/// silently rewrite a damaged original or mix in its incomplete progress.
#[allow(dead_code)]
pub fn recover_previous(world: &World, path: &Path) -> Result<Prepared, String> {
    let (h, b) = read(&previous_path(path)?, test_world::for_world(world))?;
    if h.version != VERSION {
        return Err("Keine vorherige Kampagnengeneration.".into());
    }
    prepare_loaded(world, &b, None)
}
pub(super) fn linked(world: &World) -> Option<ActivePlanet> {
    let epoch = world.get_resource::<SnapshotEpoch>()?.0;
    world
        .get_resource::<ActivePlanet>()
        .copied()
        .filter(|l| l.epoch == epoch)
}

/// Copy the complete previous generation to a new explicit campaign path.
/// A broken primary stays available for forensic recovery and is never
/// overwritten automatically. Each copied planet is checked by the real
/// detached load validator, so no post-crash partial progress is published.
#[allow(dead_code)]
pub fn restore_previous_as(
    world: &World,
    primary: &Path,
    destination: &Path,
) -> Result<(), String> {
    if world.get_resource::<Role>() == Some(&Role::Guest) {
        return Err("Nur Solo/Host darf eine Kampagne ändern.".into());
    }
    let ctx = test_world::for_world(world);
    if !requested(destination) || existing_head(destination, ctx)?.is_some() {
        return Err("Wiederherstellung benötigt einen neuen .campaign.eis-Pfad.".into());
    }
    let (h, b) = read(&previous_path(primary)?, ctx)?;
    if h.version != VERSION {
        return Err("Keine vorherige Kampagnengeneration.".into());
    }
    let a = Archive::decode(&b)?;
    for planet in &a.planets {
        let p = prepare_cancellable_profile(world,a.checked_snapshot(planet.id)?,None,a.frozen_profile.as_ref(),a.research.as_ref())?;
        if let Some(raw) = a.histories.get(&planet.id) {
            p.validate_history(HistoryArchive::decode(raw)?)?;
        }
    }
    let (file, pending) = stage(destination, ctx, &a, None, None)?;
    pending.publish(file, ctx)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bytes(fill: u8) -> Vec<u8> {
        let mut b = b"SV41".to_vec();
        b.extend([fill; 20]);
        b
    }
    #[test]
    fn e114_container_roundtrips_ids_and_rejects_bad_nested_sections() {
        let mut a = Archive {
            id: CampaignId([7; 16]),
            active: PlanetId(1),
            next: 2,
            frozen_profile: None,
            research: None,
            histories: BTreeMap::new(),
            planets: vec![Planet {
                id: PlanetId(1),
                body: bytes(5),
            }],
        };
        assert_eq!(a.push(bytes(6)).unwrap(), PlanetId(2));
        let b = a.encode().unwrap();
        let recovered = Archive::decode(&b).unwrap();
        assert_eq!(recovered.summary().id, a.id);
        assert_eq!(recovered.summary().planets, [PlanetId(1), PlanetId(2)]);
        assert_eq!(recovered.body(PlanetId(2)).unwrap(), bytes(6));
        assert_eq!(recovered.encode().unwrap(), b);
        for n in 0..b.len() {
            assert!(
                Archive::decode(&b[..n]).is_err(),
                "accepted truncated prefix {n}"
            );
        }
        let mut corrupt = b.clone();
        let second = HEADER + ENTRY + bytes(5).len();
        corrupt[second..second + 8].copy_from_slice(&1u64.to_le_bytes());
        assert!(Archive::decode(&corrupt).is_err(), "duplicate ID");
        corrupt = b.clone();
        corrupt[20..28].copy_from_slice(&3u64.to_le_bytes());
        assert!(Archive::decode(&corrupt).is_err(), "absent selected planet");
        corrupt = b.clone();
        corrupt[36..40].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(Archive::decode(&corrupt).is_err(), "unbounded planet count");
        corrupt = b.clone();
        corrupt[HEADER + 8..HEADER + 12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(
            Archive::decode(&corrupt).is_err(),
            "unbounded section length"
        );
        corrupt = b.clone();
        *corrupt.last_mut().unwrap() ^= 0x80;
        assert!(Archive::decode(&corrupt).is_err(), "corrupt nested planet");
        corrupt = b.clone();
        corrupt.push(0);
        assert!(Archive::decode(&corrupt).is_err(), "trailing data");
    }
    #[test]
    fn e114_cp02_profile_section_exact_and_invalid_metadata_rejected() {
        let settings = crate::balancing::campaign::CampaignSettings::parse_fragment(include_str!(
            "../../assets/campaign-profiles/playtest_kompakt.toml"
        ))
        .unwrap();
        let frozen = FrozenCampaignProfile::freeze(settings).unwrap();
        let mut a = Archive::new(bytes(3)).unwrap();
        let old = a.encode().unwrap();
        assert_eq!(&old[..4], b"CP01");
        assert_eq!(Archive::decode(&old).unwrap().encode().unwrap(), old);
        a.frozen_profile = Some(frozen.clone());
        let b = a.encode().unwrap();
        assert_eq!(&b[..4], b"CP02");
        let decoded = Archive::decode(&b).unwrap();
        assert_eq!(decoded.frozen_profile, Some(frozen));
        assert_eq!(decoded.encode().unwrap(), b);
        assert_eq!(decoded.body(PlanetId(1)).unwrap(), bytes(3));
        for n in 0..b.len() {
            assert!(Archive::decode(&b[..n]).is_err());
        }
        let mut big = b.clone();
        big[HEADER..HEADER + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(Archive::decode(&big).is_err());
        let mut corrupt = b.clone();
        corrupt[HEADER + META_HEADER] ^= 1;
        assert!(Archive::decode(&corrupt).is_err());
        // Correct outer checksum but unsupported typed profile version.
        let mut unknown = b.clone();
        let len = u32::from_le_bytes(unknown[HEADER..HEADER + 4].try_into().unwrap()) as usize;
        unknown[HEADER + META_HEADER..HEADER + META_HEADER + 4].copy_from_slice(b"FCP9");
        let hash = depth::checksum(&unknown[HEADER + META_HEADER..HEADER + META_HEADER + len]);
        unknown[HEADER + 4..HEADER + 12].copy_from_slice(&hash.to_le_bytes());
        assert!(Archive::decode(&unknown).is_err());
    }
}
