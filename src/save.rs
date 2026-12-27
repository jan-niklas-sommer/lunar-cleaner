//! Lokaler, versionierter Spielstand. Nur Solo und Host schreiben; eine
//! gespeicherte Runde enthält keine Verbindung, Einladung oder Tunneladresse.
use crate::{
    balancing::{Balancing, strata::WorldProfile},
    economy::{ledger::Ledger, volume::VolumeAccounting},
    planet::{
        depth_store::{DepthStore, PatchCheckpoint},
        grid::PlanetGrid,
        ice::IceWorld,
        volume_round::VolumeRound,
    },
    session::{self, GameState, Players, Replication, Role, RoundInfo, types::*},
    shop::Inventory,
    vehicles::fleet::{Driver, Fleet},
    victory::timelapse::{HistoryArchive, HistoryRecorder, HistoryRuntime},
};
use bevy::prelude::*;
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};

pub(crate) mod campaign;
pub(crate) mod presets;
pub(crate) mod depth;
pub(crate) mod format_v4;
mod legacy;
use depth::{Envelope, SaveKind};
#[cfg(test)]
use depth::{SAVE_HEADER_BYTES as HEADER_BYTES, SAVE_MAGIC as MAGIC, checksum};
use format_v4::{DepthFieldV1, SaveSnapshot, SavedWorld, VolumeSave};
const VERSION: u32 = 4;
#[cfg(test)]
const SUPPORTED: &[u32] = &[1, 2, 3, VERSION];
const LOADABLE: &[u32] = &[1, 2, 3, VERSION, campaign::VERSION];
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

/// Sichtbare Rückmeldung in Menü und CLI (kein NetStatus).
#[derive(Resource, Default)]
pub struct SaveNotice(pub Option<String>);

fn kind(ctx: &crate::test_world::Context) -> SaveKind {
    if ctx.is_isolated() {
        SaveKind::Isolated
    } else {
        SaveKind::Official
    }
}
fn versions(kind: SaveKind) -> &'static [u32] {
    if kind == SaveKind::Isolated {
        &[VERSION, campaign::VERSION]
    } else {
        LOADABLE
    }
}

fn default_slot_filename(campaign: bool) -> &'static str {
    if campaign {
        "spielstand.campaign.eis"
    } else {
        "spielstand.eis"
    }
}
pub fn default_path() -> Result<PathBuf, String> {
    path_for_context(crate::test_world::active(),default_slot_filename(session::campaign_requested()))
}
fn path_for_context(ctx:&crate::test_world::Context,filename:&str)->Result<PathBuf,String>{
    if let Some(slot)=ctx.default_slot(){
        return Ok(slot.with_file_name(filename));
    }
    let dir = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
            })
    };
    dir.map(|dir| dir.join("Eisplanet").join(filename))
        .ok_or("Das persönliche Speicherverzeichnis ist nicht verfügbar.".into())
}

/// New explicit worlds have their own stable mode-prefixed file, not the
/// historical default slot. Only host/solo may capture it.
pub fn default_path_for_world(world:&World)->Result<PathBuf,String>{
    path_for_active_mode(crate::test_world::for_world(world),world.get_resource::<session::mode::ModeRecord>(),world.contains_resource::<session::FrozenCampaignProfile>())
}
pub(crate) fn path_for_active_mode(ctx:&crate::test_world::Context,record:Option<&session::mode::ModeRecord>,campaign:bool)->Result<PathBuf,String>{
    if let Some(record)=record{
        let suffix=if campaign{".campaign.eis"}else{".eis"};
        return path_for_context(ctx,&format!("{}{suffix}",record.slot_stem()))
    }
    path_for_context(ctx,default_slot_filename(session::campaign_requested()))
}
pub(crate) fn path_for_world_or_default(world:&World,path:Option<PathBuf>)->Result<PathBuf,String>{
    match path{None=>default_path_for_world(world),Some(p)=>path_or_default(Some(p))}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct ModeSlot{pub mode:session::mode::WorldMode,pub id:session::mode::WorldId,pub campaign_container:bool}
impl ModeSlot{
    pub fn path(self,ctx:&crate::test_world::Context)->Result<PathBuf,String>{
        let suffix=if self.campaign_container{".campaign.eis"}else{".eis"};
        path_for_context(ctx,&format!("{}-{}{suffix}",self.mode.key(),self.id.hex()))
    }
    fn parse(name:&str)->Option<Self>{
        let (mode,rest)=name.split_once('-')?;
        let mode=match mode{"campaign"=>session::mode::WorldMode::Campaign,"freeplay"=>session::mode::WorldMode::Freeplay,"sandbox"=>session::mode::WorldMode::Sandbox,_=>return None};
        let (hex,campaign_container)=if let Some(h)=rest.strip_suffix(".campaign.eis"){(h,true)}else{(rest.strip_suffix(".eis")?,false)};
        if hex.len()!=32||!hex.as_bytes().iter().all(|c|c.is_ascii_digit()||matches!(c,b'a'..=b'f')){return None}
        let mut bytes=[0u8;16];for(i,pair)in hex.as_bytes().chunks_exact(2).enumerate(){bytes[i]=u8::from_str_radix(std::str::from_utf8(pair).ok()?,16).ok()?}
        Some(Self{mode,id:session::mode::WorldId::checked(bytes).ok()?,campaign_container})
    }
}
/// Bounded, metadata-only list of exact owned filenames. Loading always
/// checks the complete envelope, rules, registry and actual mode identity.
pub fn mode_slots(ctx:&crate::test_world::Context)->Result<Vec<ModeSlot>,String>{
    let base=path_for_context(ctx,default_slot_filename(false))?;
    let dir=base.parent().ok_or("save directory unavailable")?;
    let items=match fs::read_dir(dir){Ok(items)=>items,Err(e)if e.kind()==std::io::ErrorKind::NotFound=>return Ok(Vec::new()),Err(e)=>return Err(e.to_string())};
    let mut list=Vec::new();
    for entry in items.take(4096){
        let Ok(entry)=entry else{continue};
        if !entry.file_type().is_ok_and(|t|t.is_file()){continue}
        let Some(slot)=entry.file_name().to_str().and_then(ModeSlot::parse)else{continue};
        if slot.mode==session::mode::WorldMode::Sandbox && !ctx.is_isolated(){continue}
        if ctx.is_isolated() && slot.mode!=session::mode::WorldMode::Sandbox{continue}
        if ctx.check_save_path(&entry.path(),false).is_err(){continue}
        let changed=entry.metadata().ok().and_then(|m|m.modified().ok());
        list.push((changed,slot));
    }
    list.sort_by(|(a,x),(b,y)|b.cmp(a).then_with(||x.id.hex().cmp(&y.id.hex())));
    Ok(list.into_iter().take(64).map(|(_,slot)|slot).collect())
}

pub fn path_or_default(path: Option<PathBuf>) -> Result<PathBuf, String> {
    match path {
        None => default_path(),
        Some(path) if path.as_os_str().is_empty() => Err("Der Spielstandpfad ist leer.".into()),
        Some(path) => Ok(path),
    }
}

/// Tests use a single buffer; production writes header and body directly.
#[cfg(test)]
fn encode(snapshot: &SaveSnapshot) -> Result<Vec<u8>, String> {
    let body = format_v4::encode_payload(snapshot)?;
    let header = Envelope::for_payload(VERSION, &body)?.header();
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(header.len() + body.len())
        .map_err(|_| "Zu wenig Speicher für Spielstand.")?;
    bytes.extend_from_slice(&header);
    bytes.extend_from_slice(&body);
    Ok(bytes)
}

#[cfg(test)]
fn decode(bytes: &[u8]) -> Result<SaveSnapshot, String> {
    let (header, data) = bytes
        .split_first_chunk::<HEADER_BYTES>()
        .ok_or("Keine gültige Eisplanet-Spielstanddatei.")?;
    let spec = Envelope::parse(header, bytes.len() as u64, SUPPORTED)?;
    if checksum(data) != spec.digest {
        return Err("Spielstand beschädigt (Prüfsumme falsch).".into());
    }
    decode_payload(spec.version, data)
}

fn decode_payload(version: u32, data: &[u8]) -> Result<SaveSnapshot, String> {
    // Legacy schemas carry their historical network number (1/2/3). V4
    // uses no network state at all. Never convert paid m² into new volume.
    let mut snapshot = match version {
        1 => legacy::migrate(data)?,
        2 => legacy::migrate_v2(data)?,
        3 => legacy::migrate_v3(data)?,
        VERSION => format_v4::decode_payload(data)?,
        _ => return Err(format!("Inkompatible Spielstandversion {version}.")),
    };
    // Only formats 1/2 are permitted to lack these new persistent states.
    // V3/V4 missing or duplicate state is still invalid.
    if version < 3 {
        use crate::game::home_base::{HomeBase, REPLICA_KEY};
        for blob in [
            StateBlob {
                key: REPLICA_KEY.into(),
                data: postcard::to_stdvec(&HomeBase::default()).map_err(|e| e.to_string())?,
            },
            StateBlob {
                key: "jetpacks".into(),
                data: postcard::to_stdvec(&crate::player::jetpack::Jetpacks::default())
                    .map_err(|e| e.to_string())?,
            },
        ] {
            if snapshot.states.iter().any(|old| old.key == blob.key) {
                return Err("Altes Spielstandformat enthält unerwarteten neuen Zustand.".into());
            }
            snapshot.states.push(blob);
        }
    }
    Ok(snapshot)
}

#[cfg(test)]
fn capture(world: &World) -> Result<SaveSnapshot, String> {
    if *world.resource::<Role>() == Role::Guest
        || *world.resource::<State<GameState>>().get() != GameState::Playing
    {
        return Err("Nur der Host oder Solo-Spieler kann eine laufende Runde speichern.".into());
    }
    let ice = world.resource::<IceWorld>();
    let balancing = world.resource::<Balancing>().clone();
    let mut states = Replication::encode_persistent(world);
    session::mode::append_active(world,&mut states)?;
        session::append_expedition(world,&mut states)?;
        crate::game::station_runtime::append_saved_station(world,&mut states)?;
        crate::economy::geology_income::append_state_blob(world,&mut states)?;
        crate::vehicles::upgrade_runtime::append_saved(world,&mut states)?;
    if let Some(volume) = ice.volume() {
        let saved = VolumeSave::from_excavation(
            &volume.profile,
            &volume.excavation,
            &volume.accounting,
            volume.simulation_tick,
        )?;
        Ok(SaveSnapshot {
            balancing,
            states,
            world: SavedWorld::Volume(saved),
        })
    } else {
        Ok(SaveSnapshot::surface(balancing, ice.encode(), states))
    }
}

fn check_cancel(cancel: Option<&AtomicBool>) -> Result<(), String> {
    if cancel.is_some_and(|token| token.load(Ordering::Acquire)) {
        return Err("Speichervorgang abgebrochen.".into());
    }
    Ok(())
}

/// One authoritative tick-edge capture. The registry must encode ordinary
/// persistent resources against the live World here; no live World, resource
/// reference, generator cache or transport leaves this function. Volume
/// roots use E94's existing shallow COW checkpoints. Host edits after capture
/// copy changed Arc branches, leaving these exact roots immutable.
struct CapturedRound {
    balancing: Balancing,
    states: Vec<StateBlob>,
    world: CapturedWorld,
}
enum CapturedWorld {
    Surface(Vec<u8>),
    Volume {
        profile: WorldProfile,
        fields: Vec<DepthFieldV1>,
        patches: Vec<PatchCheckpoint>,
        accounting: VolumeAccounting,
        simulation_tick: u64,
    },
}
impl CapturedRound {
    fn capture(world: &World) -> Result<Self, String> {
        if *world.resource::<Role>() == Role::Guest
            || *world.resource::<State<GameState>>().get() != GameState::Playing
        {
            return Err(
                "Nur der Host oder Solo-Spieler kann eine laufende Runde speichern.".into(),
            );
        }
        let ice = world.resource::<IceWorld>();
        let balancing = world.resource::<Balancing>().clone();
        let mut states = Replication::encode_persistent(world);
        session::mode::append_active(world,&mut states)?;
        session::append_expedition(world,&mut states)?;
        crate::game::station_runtime::append_saved_station(world,&mut states)?;
        crate::economy::geology_income::append_state_blob(world,&mut states)?;
        crate::vehicles::upgrade_runtime::append_saved(world,&mut states)?;
        let stored = if let Some(volume) = ice.volume() {
            let depth = volume.excavation.depth();
            // DPT1 uses an 8-byte batch header plus a 28-byte record
            // header and at least one payload byte per changed key. This
            // lower bound cannot reject a valid file from the existing
            // encoder and avoids an unbounded pre-encode checkpoint list.
            const MAX_CAPTURE_PATCHES: usize = (depth::MAX_SAVE_PAYLOAD - 8) / 29;
            let keys = depth.changed_keys();
            let count = keys.size_hint().0;
            if count > MAX_CAPTURE_PATCHES {
                return Err("Zu viele Tiefenkacheln für Spielstand.".into());
            }
            let mut patches = Vec::new();
            patches
                .try_reserve_exact(count)
                .map_err(|_| "Zu wenig Speicher für Tiefenkachel-Snapshot.")?;
            for key in keys {
                if patches.len() >= MAX_CAPTURE_PATCHES {
                    return Err("Zu viele Tiefenkacheln für Spielstand.".into());
                }
                patches.push(depth.checkpoint_patch(key));
            }
            let fields = volume
                .excavation
                .field_ledgers()
                .map(|(hex, field)| DepthFieldV1 {
                    hex,
                    initial_mm_cells: field.initial_mm_cells,
                    removed_mm_cells: field.removed_mm_cells,
                    reference_cell_area_m2: field.reference_cell_area_m2,
                    valid_count: field.valid_count,
                    completed: field.completed,
                })
                .collect();
            CapturedWorld::Volume {
                profile: volume.profile.clone(),
                fields,
                patches,
                accounting: volume.accounting.clone(),
                simulation_tick: volume.simulation_tick,
            }
        } else {
            // Historical area state is already a bounded canonical byte copy.
            CapturedWorld::Surface(ice.encode())
        };
        Ok(Self {
            balancing,
            states,
            world: stored,
        })
    }

    fn materialize(self, cancel: Option<&AtomicBool>) -> Result<SaveSnapshot, String> {
        check_cancel(cancel)?;
        let world = match self.world {
            CapturedWorld::Surface(ice) => SavedWorld::SurfaceLegacy { ice },
            CapturedWorld::Volume {
                profile,
                fields,
                patches,
                accounting,
                simulation_tick,
            } => {
                let mut store = DepthStore::new();
                for patch in patches {
                    check_cancel(cancel)?;
                    store.restore_patch(patch);
                }
                // Canonical existing encoder, including bounded DPT1 and exact
                // structural checks. No change to on-disk bytes or schema.
                let saved =
                    VolumeSave::from_store(profile, fields, &store, accounting, simulation_tick)?;
                SavedWorld::Volume(saved)
            }
        };
        check_cancel(cancel)?;
        Ok(SaveSnapshot {
            balancing: self.balancing,
            states: self.states,
            world,
        })
    }
}

/// A durable but unpublished sibling file. A worker cannot publish it: only
/// its owner may rename after a final current-round and path validation. On
/// any failure/cancel/drop the previous target remains untouched.
struct PendingFile {
    target: PathBuf,
    temporary: Option<PathBuf>,
}
impl Drop for PendingFile {
    fn drop(&mut self) {
        if let Some(path) = self.temporary.take() {
            let _ = fs::remove_file(path);
        }
    }
}
impl PendingFile {
    fn publish(mut self) -> Result<PathBuf, String> {
        let temporary = self
            .temporary
            .as_ref()
            .expect("only a fully staged file can publish");
        fs::rename(temporary, &self.target)
            .map_err(|e| format!("Speichern fehlgeschlagen: {e}"))?;
        self.temporary = None;
        Ok(self.target.clone())
    }
}
fn stage_sections(
    path: &Path,
    sections: &[&[u8]],
    recheck: impl Fn() -> Result<(), String>,
    cancel: Option<&AtomicBool>,
) -> Result<PendingFile, String> {
    check_cancel(cancel)?;
    recheck()?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path.file_name().ok_or("Ungültiger Spielstandpfad.")?;
    fs::create_dir_all(parent).map_err(|e| format!("Speicherordner: {e}"))?;
    // In particular, revalidate E234 containment after creating ancestors;
    // never create a sibling temporary beside an unapproved target.
    check_cancel(cancel)?;
    recheck()?;
    let mut name = name.to_os_string();
    name.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        TEMP_ID.fetch_add(1, Ordering::Relaxed)
    ));
    let temporary = parent.join(name);
    // Declare the guard before the handle so Windows closes the file first
    // even during unwinding. Do not remove any pre-existing temp on open error.
    let mut staged = PendingFile {
        target: path.to_path_buf(),
        temporary: None,
    };
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|e| format!("Temporäre Spielstanddatei: {e}"))?;
    staged.temporary = Some(temporary);
    let written = (|| {
        for section in sections {
            for chunk in section.chunks(1 << 20) {
                check_cancel(cancel)?;
                file.write_all(chunk)
                    .map_err(|e| format!("Speichern fehlgeschlagen: {e}"))?;
            }
        }
        check_cancel(cancel)?;
        file.sync_all()
            .map_err(|e| format!("Speichern fehlgeschlagen: {e}"))?;
        check_cancel(cancel)
    })();
    drop(file);
    written?;
    Ok(staged)
}

#[cfg(test)]
fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    stage_sections(path, &[bytes], || Ok(()), None)?
        .publish()
        .map(|_| ())
}

/// The complete owned input to one save worker. The registry is just the
/// existing copyable callback table (same contract as E112 guest staging).
/// It is inserted into a new local World solely for exact validation.
pub(crate) struct SaveWork {
    captured: CapturedRound,
    campaign: Option<campaign::ActivePlanet>,
    frozen_profile: Option<session::FrozenCampaignProfile>,
    research: Option<crate::economy::research::ResearchState>,
    history: Option<HistoryArchive>,
    registry: Replication,
    path: PathBuf,
    ctx: crate::test_world::Context,
}
pub(crate) struct StagedSave {
    file: PendingFile,
    campaign: Option<campaign::PendingCampaign>,
    ctx: crate::test_world::Context,
}
impl SaveWork {
    pub(crate) fn capture(world: &World, path: &Path) -> Result<Self, String> {
        let ctx = crate::test_world::for_world(world).clone();
        if path.file_name().is_none() {
            return Err("Ungültiger Spielstandpfad.".into());
        }
        ctx.check_save_path(path, true)?;
        // Freeze a normal relative CLI target against the current working
        // directory without relaxing E234's original absolute-path check.
        let path = if path.is_absolute() {
            path.to_owned()
        } else {
            std::env::current_dir()
                .map_err(|e| format!("Speicherordner: {e}"))?
                .join(path)
        };
        ctx.check_save_path(&path, true)?;
        if let Some(slot)=path.file_name().and_then(|n|n.to_str()).and_then(ModeSlot::parse){
            let record=world.get_resource::<session::mode::ModeRecord>().ok_or("mode slot requires confirmed mode record")?;
            if record.id()!=slot.id||record.mode()!=slot.mode||slot.campaign_container!=world.contains_resource::<session::FrozenCampaignProfile>(){
                return Err("cannot write a different world into a named mode slot".into())
            }
        }
        let frozen_profile = world
            .get_resource::<session::FrozenCampaignProfile>()
            .cloned();
        if frozen_profile.is_some() && !campaign::requested(&path) {
            return Err("Eingefrorene Kampagnen nur in explizite .campaign.eis-Datei speichern; kein Profilverlust im V4-Einzelstand.".into());
        }
        let research = match (
            &frozen_profile,
            world.get_resource::<crate::economy::research::ResearchState>(),
        ) {
            (None, None) => None,
            (Some(p), Some(r)) => Some(crate::economy::research::ResearchState::restore(
                p.settings(),
                r.snapshot(),
            )?),
            _ => {
                return Err(
                    "Kampagnenprofil und Forschungsstand muessen gemeinsam vorliegen".into(),
                );
            }
        };
        let link = campaign::linked(world);
        let history = if campaign::requested(&path) {
            HistoryRuntime::capture(world)?
        } else {
            // A linked multi-planet/history campaign must never be silently
            // downgraded to an ordinary V4 file. Standalone V4 remains the
            // exact historical codec; loading it visibly marks a baseline.
            if link.is_some()
                && world.get_resource::<HistoryRuntime>().is_some_and(|h| {
                    h.archive(world.resource::<session::SnapshotEpoch>().0)
                        .is_some()
                })
            {
                return Err("Kampagnenverlauf nur in .campaign.eis-Datei speichern.".into());
            }
            None
        };
        let captured = CapturedRound::capture(world)?;
        Ok(Self {
            captured,
            campaign: link,
            frozen_profile,
            research,
            history,
            registry: world.resource::<Replication>().clone(),
            path,
            ctx,
        })
    }
    pub(crate) fn stage(self, cancel: Option<&AtomicBool>) -> Result<StagedSave, String> {
        let Self {
            captured,
            campaign: link,
            frozen_profile,
            research,
            history,
            registry,
            path,
            ctx,
        } = self;
        check_cancel(cancel)?;
        let snapshot = captured.materialize(cancel)?;
        let body = format_v4::encode_payload(&snapshot)?;
        check_cancel(cancel)?;
        let mut registry_only = World::new();
        registry_only.insert_resource(registry);
        registry_only.insert_resource(ctx.clone());
        if campaign::requested(&path) {
            let (file, pending) = campaign::stage_round(
                &path,
                &ctx,
                &registry_only,
                snapshot,
                body,
                link,
                frozen_profile,
                research,
                history,
                cancel,
            )?;
            return Ok(StagedSave {
                file,
                ctx,
                campaign: Some(pending),
            });
        }
        ctx.check_save_path(&path, true)?;
        campaign::reject_downgrade(&path, &ctx)?;
        let header = Envelope::for_payload(VERSION, &body)?.header_kind(kind(&ctx));
        // Exact same semantic validation as load; validates original encoded
        // state before any write, including independent generator field sums.
        // The sanitized Prepared value is discarded, never installed or encoded.
        let new_mode=session::mode::mode_blob(&snapshot.states)?.map(<[u8]>::to_vec);
        let new_expedition=session::expedition_identity(&snapshot.states)?;
        let new_station=crate::game::station_runtime::saved_station_blob(&snapshot.states)?.map(<[u8]>::to_vec);
        let new_upgrades=crate::vehicles::upgrade_runtime::saved_blob(&snapshot.states)?.map(<[u8]>::to_vec);
        let prepared=prepare_cancellable(&registry_only, snapshot, cancel)?;
        check_cancel(cancel)?;
        if path.exists(){
            // Mode-aware replacement: existing historical files without a
            // mode tag remain as before; an explicit mode can only replace
            // itself. Never downgrade a new mode to a legacy save.
            let mut existing=File::open(&path).map_err(|e|e.to_string())?;
            let len=existing.metadata().map_err(|e|e.to_string())?.len();
            let (h,raw)=depth::read_envelope_for(&mut existing,len,versions(kind(&ctx)),kind(&ctx))?;
            let prior=decode_payload(h.version,&raw)?;
            if session::expedition_identity(&prior.states)? != new_expedition {
                return Err("expedition profile may not be changed or discarded in existing world slot".into());
            }
            let mode_changed=session::mode::mode_blob(&prior.states)?!=new_mode.as_deref();
            let station_changed=crate::game::station_runtime::saved_station_blob(&prior.states)?!=new_station.as_deref();
            let upgrades_changed=crate::vehicles::upgrade_runtime::saved_blob(&prior.states)?!=new_upgrades.as_deref();
            if mode_changed||station_changed||upgrades_changed{
                let old=prepare_cancellable(&registry_only,prior,cancel)?;
                if mode_changed{validate_mode_successor(&old,&prepared,None,&ctx)?;}
                validate_persisted_station_successor(&old,&prepared)?;
                validate_persisted_upgrade_successor(&old,&prepared)?;
            }
        }
        let file = stage_sections(
            &path,
            &[&header, &body],
            || ctx.check_save_path(&path, true),
            cancel,
        )?;
        Ok(StagedSave {
            file,
            ctx,
            campaign: None,
        })
    }
}
impl StagedSave {
    /// Call only after the coordinator checked the live save generation and
    /// cancellation token. The worker never calls this or owns the live World.
    pub(crate) fn commit(self) -> Result<PathBuf, String> {
        self.ctx.check_save_path(&self.file.target, true)?;
        if let Some(campaign) = self.campaign {
            return campaign.publish(self.file, &self.ctx);
        }
        campaign::reject_downgrade(&self.file.target, &self.ctx)?;
        self.file.publish()
    }
}

/// Explicit synchronous API for local CPU/review fixtures. Both this and the
/// ordinary background game save share the byte/validation/publication path.
pub fn save(world: &World, path: &Path) -> Result<(), String> {
    SaveWork::capture(world, path)?
        .stage(None)?
        .commit()
        .map(|_| ())
}

/// Vollständig geprüfter Spielstand; noch nicht in die laufende App übernommen.
pub struct Prepared {
    values: Balancing,
    grid: PlanetGrid,
    ice: IceWorld,
    volume: Option<VolumeRound>,
    states: World,
    seed: u64,
    campaign: Option<campaign::ActivePlanet>,
    frozen_profile: Option<session::FrozenCampaignProfile>,
    research: Option<crate::economy::research::ResearchState>,
    history: Option<HistoryRecorder>,
    mode: Option<session::mode::ModeRecord>,
    expedition: Option<session::PreparedExpedition>,
    station:Option<crate::game::station_runtime::PreparedStation>,
    upgrades:Option<crate::vehicles::upgrade_runtime::PreparedUpgrades>,
}

fn prepare(world: &World, snapshot: SaveSnapshot) -> Result<Prepared, String> {
    prepare_cancellable(world, snapshot, None)
}
fn prepare_cancellable(
    world: &World,
    snapshot: SaveSnapshot,
    cancel: Option<&AtomicBool>,
) -> Result<Prepared, String> {
    prepare_cancellable_profile(world,snapshot,cancel,None,None)
}
fn prepare_cancellable_profile(
    world:&World,snapshot:SaveSnapshot,cancel:Option<&AtomicBool>,
    frozen:Option<&session::FrozenCampaignProfile>,
    confirmed_research:Option<&crate::economy::research::ResearchState>,
)->Result<Prepared,String>{
    check_cancel(cancel)?;
    let SaveSnapshot {
        balancing: values,
        states: mut blobs,
        world: stored,
    } = snapshot;
    let mode_bytes=session::mode::take_mode_blob(&mut blobs)?;
    let expedition_archive=session::take_expedition(&mut blobs)?;
    let station_saved=crate::game::station_runtime::take_saved_station(&mut blobs)?;
    let geology=crate::economy::geology_income::take_state_blob(&mut blobs)?;
    let upgrade_bundle=crate::vehicles::upgrade_runtime::take_saved(&mut blobs)?;
    values
        .validate()
        .map_err(|e| format!("Ungültige Rundenwerte: {e}"))?;
    let mut states = Replication::prepare_persistent(world, &blobs)?;
    check_cancel(cancel)?;
    let seed = states.resource::<RoundInfo>().seed;
    let mode=session::mode::validate_mode_blob(mode_bytes.as_deref(),session::mode::Rules{
        seed:crate::balancing::strata::WorldSeed(seed),balancing:&values,
        volume:match &stored{SavedWorld::Volume(v)=>Some(&v.profile),_=>None},campaign:frozen,
    },crate::test_world::for_world(world))?;
    crate::game::sandbox::validate_context(mode.as_ref(),crate::test_world::for_world(world))?;
    if let Some(record)=mode.as_ref(){
        let SavedWorld::Volume(v)=&stored else{return Err("world mode requires actual volume".into())};
        record.validate_revision_tick(v.simulation_tick)?;
    }
    let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
    // A real volume world's starter-zone generator is bound to the saved base
    // anchor. Unlike V1/V2 area worlds it may never repair a missing base with
    // a newly derived one: this would change the already cut columns.
    if matches!(&stored, SavedWorld::Volume(_))
        && !states
            .resource::<crate::game::home_base::HomeBase>()
            .initialized
    {
        return Err("Volumen-Spielstand enthält keinen eingefrorenen Stationsanker.".into());
    }
    crate::game::home_base::HomeBase::prepare_loaded(&mut states, &values, &grid)?;
    crate::player::jetpack::prepare_loaded(&mut states, &values)?;
    let base = states
        .resource::<crate::game::home_base::HomeBase>()
        .clone();
    let mut ice = IceWorld::new(&grid, values.welt.abschluss_prozent);
    let volume = match stored {
        SavedWorld::SurfaceLegacy { ice: bytes } => {
            if geology.is_some(){return Err("E128 geology audit requires the actual volume campaign".into());}
            ice.decode(&grid, &bytes)
                .map_err(|e| format!("Ungültiger Eisstand: {e}"))?;
            validate_states(&states, &values, &grid, ice.completed_count(), false, |h| {
                ice.is_complete(h)
            })?;
            None
        }
        SavedWorld::Volume(saved) => {
            // Every component is detached; no active IceWorld, state blob,
            // session or transport is replaced until all checks succeed.
            if saved.profile.seed.0 != seed || saved.profile.radius_m != grid.radius() {
                return Err("Volumenprofil passt nicht zur gespeicherten Runde.".into());
            }
            let mut volume = VolumeRound::new(saved.profile.clone(), &grid, &base)?;
            volume.excavation =
                saved.stage_generated_excavation_cancellable(&grid, &volume, cancel)?;
            check_cancel(cancel)?;
            saved.validate_accounting(states.resource::<Ledger>(), &values, grid.len())?;
            validate_states(
                &states,
                &values,
                &grid,
                volume.excavation.completed_count() as u32,
                true,
                |h| volume.excavation.is_complete(h),
            )?;
            volume.accounting = saved.accounting;
            volume.geology_income=crate::economy::geology_income::validate_detached(geology,frozen.map(|p|p.settings()),confirmed_research,&volume.profile,&volume.accounting)?;
            volume.simulation_tick = saved.simulation_tick;
            // Fresh snapshot redraws all touched patches/field closures. Never
            // replay historical heat or rewards into TickVolume/TickThaw.
            volume
                .render_dirty
                .extend(volume.excavation.depth().changed_keys());
            volume
                .render_dirty_fields
                .extend(volume.excavation.field_ledgers().map(|(hex, _)| hex));
            Some(volume)
        }
    };
    check_cancel(cancel)?;
    let expedition=session::prepare_expedition(expedition_archive,mode.as_ref(),crate::test_world::for_world(world),
        volume.as_ref(),&grid,&states,&values)?;
    let station=crate::game::station_runtime::prepare_saved_station(station_saved,frozen,confirmed_research,
        volume.as_ref(),&grid,&values,&states,None)?;
    let upgrades=crate::vehicles::upgrade_runtime::prepare_upgrades(upgrade_bundle,frozen,confirmed_research,states.resource::<Fleet>(),&values,station.as_ref().is_some_and(|s|s.paid_workshop()))?;
    check_cancel(cancel)?;
    // Einladungen gehören nicht ins Savegame. Beim Wiederaufnehmen ist der Gast
    // erst nach einem neuen Beitritt online. Alte Tastendrücke sind keine Aufträge.
    for player in &mut states.resource_mut::<Players>().0 {
        player.connected = player.id == PlayerId::HOST;
        player.using_tool = false;
        if let Some(volume) = &volume {
            // A valid trench pose may be *below* reference radius and a valid
            // jump/flight pose above terrain. Preserve either; drop old input
            // velocity and ground only if the saved feet actually penetrated
            // the authoritative radial surface. The E98 movement path resumes
            // signed terrain/deck support on the next live tick.
            let was_grounded = player.motion.grounded;
            player.motion.reset();
            if player.vehicle.is_none() {
                let direction = player.pose.pos.normalize();
                let outer = volume
                    .outer_radius(&grid, direction)
                    .filter(|r| r.is_finite() && *r > 0.)
                    .ok_or("Ungültiger Spieler-Bodenpunkt im Volumen-Spielstand.")?;
                if player.pose.pos.length() < outer - 1e-7 {
                    player.pose.pos = direction * outer;
                    player.motion.grounded = true;
                } else {
                    player.motion.grounded =
                        was_grounded || (player.pose.pos.length() - outer).abs() < 1e-7;
                }
            }
        } else {
            base.reset_player(player);
        }
    }
    for vehicle in states.resource_mut::<Fleet>().all.values_mut() {
        if matches!(vehicle.driver, Some(Driver::Player(_))) {
            vehicle.intent = DriveIntent {
                fly: vehicle.flying,
                ..default()
            };
            vehicle.working = false;
        }
    }
    check_cancel(cancel)?;
    Ok(Prepared {
        values,
        grid,
        ice,
        volume,
        states,
        seed,
        campaign: None,
        frozen_profile: None,
        research: None,
        history: None,
        mode,
        expedition,
        station,
        upgrades,
    })
}

/// Replacing a mode-aware V4 or CP02 planet retains its exact lineage, frozen
/// geometry/profile and proven previous balance. A new head is admitted only
/// through the same safe forward E159 rules as the live authenticated guest.
fn validate_persisted_station_successor(old:&Prepared,next:&Prepared)->Result<(),String>{
    let old_state=old.station.as_ref().and_then(|s|s.snapshot());
    crate::game::station_runtime::validate_station_successor(old_state.as_ref(),next.station.as_ref())
}
fn validate_persisted_upgrade_successor(old:&Prepared,next:&Prepared)->Result<(),String>{
    crate::vehicles::upgrade_runtime::validate_successor(old.upgrades.as_ref().map(|p|&p.power),old.upgrades.as_ref().map(|p|&p.paint),next.upgrades.as_ref(),next.states.resource::<Fleet>())
}
fn validate_mode_successor(old:&Prepared,next:&Prepared,frozen:Option<&session::FrozenCampaignProfile>,ctx:&crate::test_world::Context)->Result<(),String>{
    let (Some(before),Some(after))=(old.mode.as_ref(),next.mode.as_ref()) else{return Err("world mode/identity mismatch: save to its own world slot".into());};
    let rules=session::mode::Rules{seed:crate::balancing::strata::WorldSeed(next.seed),balancing:&next.values,volume:next.volume.as_ref().map(|v|&v.profile),campaign:frozen};
    let incoming=before.restore_rejoin(&after.encode_snapshot()?,rules,ctx)?;
    if &incoming!=after{return Err("persisted world mode changes its validated identity".into());}
    if before.revision_head()==after.revision_head(){
        if !session::rules::same_values(&old.values,&next.values)?{return Err("same save rule head has different balancing".into());}
        return Ok(());
    }
    let (Some(old_volume),Some(new_volume))=(old.volume.as_ref(),next.volume.as_ref())else{return Err("rule revision requires real volume save".into());};
    if old.seed!=next.seed||old_volume.profile!=new_volume.profile||old_volume.simulation_tick>new_volume.simulation_tick
        || after.revision_head().effective_tick<=old_volume.simulation_tick
        || old.expedition.as_ref().map(|p|&p.settings)!=next.expedition.as_ref().map(|p|&p.settings){return Err("changed frozen or past save rule identity".into());}
    before.validate_revision_tick(old_volume.simulation_tick)?;
    after.validate_revision_tick(new_volume.simulation_tick)?;
    session::rules::validate_transition(session::mode::Rules{seed:old_volume.profile.seed,balancing:&old.values,volume:Some(&old_volume.profile),campaign:frozen},&next.values,old.expedition.as_ref().map(|p|&p.settings),after.revision_head().revision>before.revision_head().revision.saturating_add(1))
}

pub(crate) fn validate_states(
    states: &World,
    values: &Balancing,
    grid: &PlanetGrid,
    completed_count: u32,
    volume_mode: bool,
    is_complete: impl Fn(HexId) -> bool,
) -> Result<(), String> {
    let ledger = states.resource::<Ledger>();
    let number = |n: f64| n.is_finite() && n >= 0.0;
    if !number(ledger.money)
        || !number(ledger.earned)
        || ledger.completed != completed_count
        || ledger.last_bonus.is_some_and(|(hex, bonus)| {
            hex.0 as usize >= grid.len() || !is_complete(hex) || !number(bonus)
        })
    {
        return Err("Kontostand oder Feldabrechnung im Spielstand ist ungültig.".into());
    }
    let players = states.resource::<Players>();
    let fleet = states.resource::<Fleet>();
    let inventory = states.resource::<Inventory>();
    if !inventory.tools.contains("atem")
        || !inventory.tools.iter().all(|tool| {
            values.werkzeuge.contains_key(tool)
                || (volume_mode && crate::ui::ice_scanner::key_level(tool).is_some())
        })
        || (volume_mode && !crate::ui::ice_scanner::valid_keys(&inventory.tools))
    {
        return Err("Werkzeugbestand im Spielstand ist ungültig.".into());
    }
    let mut ids = std::collections::BTreeSet::new();
    for player in &players.0 {
        if !matches!(player.id, PlayerId::HOST | PlayerId::GUEST)
            || !ids.insert(player.id)
            || !player.pose.pos.is_finite()
            || player.pose.pos.length_squared() <= 0.0
            || !player.pose.look.is_finite()
            || !player.aim_from.is_finite()
            || !player.aim.is_finite()
            || !player.motion.velocity.is_finite()
            || !player.motion.vertical_m_s.is_finite()
            || !player.motion.land_speed_m_s.is_finite()
            || !inventory.tools.contains(&player.tool)
            || !values.werkzeuge.contains_key(&player.tool)
            || player.vehicle.is_some_and(|id| {
                fleet
                    .all
                    .get(&id)
                    .is_none_or(|v| v.driver != Some(Driver::Player(player.id)))
            })
        {
            return Err("Spielerzustand im Spielstand ist ungültig.".into());
        }
    }
    if !ids.contains(&PlayerId::HOST) {
        return Err("Im Spielstand fehlt der Host.".into());
    }
    for (&id, vehicle) in &fleet.all {
        if vehicle.id != id
            || id.0 >= fleet.next
            || !vehicle.pos.is_finite()
            || vehicle.pos.length_squared() <= 0.0
            || !vehicle.last_pos.is_finite()
            || !vehicle.forward.is_finite()
            || !vehicle.speed.is_finite()
            || vehicle.breite_stufe > 3
            || vehicle.tempo_stufe > 3
            || !number(vehicle.energy)
            || [
                vehicle.intent.throttle,
                vehicle.intent.steer,
                vehicle.intent.climb,
            ]
            .into_iter()
            .any(|axis| !axis.is_finite())
            || matches!(vehicle.driver, Some(Driver::Player(id)) if players.get(id).is_none_or(|p| p.vehicle != Some(vehicle.id)))
        {
            return Err("Fahrzeugbestand im Spielstand ist ungültig.".into());
        }
    }
    Ok(())
}

const MENU_SAVE_PREVIEW: &str = "Spielstand vorhanden. Wird erst beim Laden geprüft.";

/// A menu preview is merely evidence that a plausible save envelope exists.
/// It has no World parameter and never reads or decodes the payload; even a
/// near-complete E90 world can immediately display its Continue button.
/// The explicit Load action independently reopens and fully validates the
/// current file (including exact generated volume fields) before installation.
pub fn preview_header(path: &Path) -> Result<Option<String>, String> {
    preview_header_with_context(path, crate::test_world::active())
}
pub(crate) fn preview_header_with_context(
    path: &Path,
    ctx: &crate::test_world::Context,
) -> Result<Option<String>, String> {
    ctx.check_save_path(path, false)?;
    // Avoid trying to open a directory, named pipe or another non-file path.
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Spielstanddatei: {error}")),
    };
    if !metadata.is_file() {
        return Err("Spielstand ist keine reguläre Datei.".into());
    }
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Spielstand konnte nicht gelesen werden: {error}")),
    };
    // Check the opened file's length rather than trusting earlier path metadata.
    // A replacement or mutation after this inexpensive preview does not grant
    // permission to install anything; Load validates the file again from zero.
    let metadata = file
        .metadata()
        .map_err(|e| format!("Spielstanddatei: {e}"))?;
    if !metadata.is_file() {
        return Err("Spielstand ist keine reguläre Datei.".into());
    }
    let k = kind(ctx);
    depth::preview_envelope_for(&mut file, metadata.len(), versions(k), k)?;
    Ok(Some(MENU_SAVE_PREVIEW.into()))
}
pub fn load(world: &World, path: &Path) -> Result<Prepared, String> {
    let ctx = crate::test_world::for_world(world);
    ctx.check_save_path(path, false)?;
    let k = kind(ctx);
    let mut file =
        File::open(path).map_err(|e| format!("Spielstand konnte nicht gelesen werden: {e}"))?;
    let len = file
        .metadata()
        .map_err(|e| format!("Spielstanddatei: {e}"))?
        .len();
    let (header, payload) = depth::read_envelope_for(&mut file, len, versions(k), k)?;
    let prepared=if header.version==campaign::VERSION{
        campaign::prepare_loaded(world,&payload,None)?
    }else{prepare(world,decode_payload(header.version,&payload)?)?};
    if let Some(slot)=path.file_name().and_then(|n|n.to_str()).and_then(ModeSlot::parse){
        let mode=prepared.mode.as_ref().ok_or("named mode slot has no verified mode identity")?;
        if mode.id()!=slot.id||mode.mode()!=slot.mode||slot.campaign_container!=(header.version==campaign::VERSION){
            return Err("world slot filename and validated mode identity differ".into())
        }
    }
    Ok(prepared)
}

/// Erst nach erfolgreichem Laden (und optional erfolgreichem Host-Port) aufrufen.
/// Der neue Session-/Netzstart ist von den gespeicherten Zuständen getrennt.
impl Prepared {
    // The same detached, semantically verified world is the only way a
    // campaign archive can be attached. Never accept a history merely because
    // its checksum, seed or file name matches.
    fn history_recorder(&self, archive: HistoryArchive) -> Result<HistoryRecorder, String> {
        let volume = self
            .volume
            .as_ref()
            .ok_or("Zeitraffer ohne Volumenspielstand")?;
        HistoryRecorder::resume(archive, &self.grid, volume)
    }
    pub(super) fn validate_history(
        &self,
        archive: HistoryArchive,
    ) -> Result<HistoryArchive, String> {
        Ok(self.history_recorder(archive)?.snapshot())
    }
    pub(super) fn attach_history(&mut self, archive: HistoryArchive) -> Result<(), String> {
        self.history = Some(self.history_recorder(archive)?);
        Ok(())
    }
    pub fn install(mut self, world: &mut World, role: Role) {
        session::begin_session_with_research_geometry(
            world,
            role,
            PlayerId::HOST,
            self.values,
            self.seed,
            self.grid,
            self.frozen_profile.take(),
            self.research.take(),
        );
        // RoundSetup nutzt frisch angelegte Ressourcen; danach den Save-Stand übernehmen.
        world.insert_resource(self.ice);
        Replication::install_persistent(world, &mut self.states);
        if let Some(volume) = self.volume.take() {
            session::install_prepared_volume(world, volume);
        }
        if let Some(mode)=self.mode.take(){world.insert_resource(mode);}
        if let Some(mut epoch) = world.get_resource_mut::<session::SnapshotEpoch>() {
            epoch.0 = epoch.0.wrapping_add(1);
        }
        session::install_expedition(world,self.expedition.take())
            .expect("exact expedition prepared and validated before save publication");
        crate::game::station_runtime::install_prepared_station(world,self.station.take(),true);
        crate::game::sandbox::install_round(world,crate::game::sandbox::InstallKind::Loaded)
            .expect("sandbox context validated before save publication");
        crate::vehicles::upgrade_runtime::install_prepared(world,self.upgrades.take(),true);
        let history_epoch = world.resource::<session::SnapshotEpoch>().0;
        if world.contains_resource::<HistoryRuntime>() || self.history.is_some() {
            world.insert_resource(HistoryRuntime::loaded(
                history_epoch,
                if role == Role::Guest {
                    None
                } else {
                    self.history.take()
                },
            ));
        }
        world.remove_resource::<campaign::ActivePlanet>();
        if let Some(mut link) = self.campaign {
            link.epoch = world.resource::<session::SnapshotEpoch>().0;
            world.insert_resource(link);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        input::Toasts,
        net::sync::{HostInfo, NetRequest, NetRequests, NetStatus, SyncPlugin},
        session::{ReplicateAppExt, SessionPlugin},
        vehicles::fleet::{Vehicle, VehicleKind},
    };
    use bevy::{math::DVec3, state::app::StatesPlugin};

    fn test_app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, SessionPlugin, SyncPlugin))
            .init_resource::<Toasts>()
            .replicate::<Ledger>("konto")
            .replicate::<Inventory>("bestand")
            .replicate::<Fleet>("flotte")
            .replicate_transient::<crate::game::pings::Pings>("pings");
        app
    }

    fn request(app: &mut App, request: NetRequest) {
        app.world_mut()
            .resource_mut::<NetRequests>()
            .0
            .push(request);
        app.world_mut().run_schedule(Update);
        app.world_mut().run_schedule(StateTransition);
    }

    fn make_round(app: &mut App) {
        let mut values = Balancing::parse(include_str!("../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 4.;
        values.welt.hex_ziel_m2 = 12.;
        let world = app.world_mut();
        session::begin_session(world, Role::Solo, PlayerId::HOST, values, 42);
        world.run_schedule(StateTransition);

        let hex = HexId(0);
        let center = world.resource::<PlanetGrid>().center(hex);
        let spawn = PlayerPose {
            pos: center * 4.,
            look: DVec3::Y,
        };
        world.resource_mut::<Players>().join(PlayerId::HOST, spawn);
        world.resource_mut::<Players>().join(PlayerId::GUEST, spawn);
        world
            .resource_mut::<Inventory>()
            .tools
            .extend(["atem".into(), "feuerstock".into()]);
        let next_hex = world.resource::<PlanetGrid>().neighbors(hex)[0];
        let patch = world.resource::<PlanetGrid>().center(next_hex);
        world.resource_scope(|world, mut ice: Mut<IceWorld>| {
            let grid = world.resource::<PlanetGrid>();
            ice.replay(
                grid,
                &[],
                &[ThawDelta {
                    hex,
                    cause: Cause::Dev,
                    direct_m2: grid.area_m2(hex),
                    auto_m2: 0.,
                    completed: true,
                    hex_thawed_m2: grid.area_m2(hex),
                }],
            );
            let delta = ice.apply(
                grid,
                &[SurfaceHit {
                    cause: Cause::Player(PlayerId::HOST),
                    shape: HitShape::Disc {
                        center: patch,
                        radius_m: 0.1,
                    },
                    thermal: None,
                    max_area_m2: None,
                }],
            );
            assert!(!delta.is_empty());
        });
        let mut ledger = world.resource_mut::<Ledger>();
        ledger.money = 123.45;
        ledger.earned = 300.;
        ledger.completed = 1;
        ledger.last_bonus = Some((hex, 100.));
        let id = VehicleId(0);
        let mut fleet = world.resource_mut::<Fleet>();
        fleet.next = 1;
        fleet.all.insert(
            id,
            Vehicle {
                id,
                kind: VehicleKind::Unimog,
                pos: spawn.pos,
                last_pos: spawn.pos,
                forward: DVec3::Y,
                speed: 0.,
                breite_stufe: 1,
                tempo_stufe: 2,
                driver: None,
                intent: default(),
                energy: 7.,
                working: false,
                flying: false,
            },
        );
    }

    struct TestFile(PathBuf);
    impl TestFile {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!(
                "eisplanet-save-test-{}-{}.eis",
                std::process::id(),
                TEMP_ID.fetch_add(1, Ordering::Relaxed)
            )))
        }
    }
    impl Drop for TestFile {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    #[test]
    fn e156_e158_actual_mode_save_reopen_stable_identity_and_no_overwrite(){
        use crate::{balancing::{freeplay::{FreeplayDraft,Edit},strata::WorldSeed},session::mode::{ModeRecord,WorldMode}};
        let fixture=crate::test_world::fixture::Fixture::new(crate::test_world::Mode::Sandbox);
        let ctx=fixture.context();
        let mut a=test_app();a.insert_resource(ctx.clone());
        let mut draft=FreeplayDraft::standard(WorldSeed(0x9898)).unwrap();
        draft.edit_batch(draft.revision(),&[Edit::number("welt.radius_m",100.),Edit::number("welt.hex_ziel_m2",500.)]).unwrap();
        let candidate=draft.freeze();
        let frozen=FreeplayDraft::from_frozen_copy(candidate.balancing(),candidate.volume(),candidate.campaign()).unwrap().freeze();
        assert!(frozen.expedition().is_none());
        let plan=session::LocalRoundPlan::prepare_mode(frozen.clone(),WorldMode::Sandbox,&ctx).unwrap();
        plan.install(a.world_mut(),Role::Solo).unwrap();a.world_mut().run_schedule(StateTransition);
        a.world_mut().resource_mut::<Inventory>().tools.insert("atem".into());
        let spawn=crate::game::home_base::spawn_for(a.world(),PlayerId::HOST);
        a.world_mut().resource_mut::<Players>().join(PlayerId::HOST,spawn);
        let record=a.world().resource::<ModeRecord>().clone();
        assert_eq!(record.mode(),WorldMode::Sandbox);assert!(!record.prospectively_eligible());
        assert_eq!(a.world().resource::<IceWorld>().volume().unwrap().profile,*frozen.volume());
        let slot=default_path_for_world(a.world()).unwrap();
        assert!(slot.file_name().unwrap().to_string_lossy().starts_with("sandbox-"));
        assert_ne!(slot,ctx.default_slot().unwrap());
        save(a.world(),&slot).unwrap();
        assert!(mode_slots(&ctx).unwrap().iter().any(|s|s.id==record.id()));
        let mut b=test_app();b.insert_resource(ctx.clone());
        load(b.world(),&slot).unwrap().install(b.world_mut(),Role::Solo);
        b.world_mut().run_schedule(StateTransition);
        assert_eq!(b.world().resource::<ModeRecord>(),&record);
        assert_eq!(b.world().resource::<IceWorld>().volume().unwrap().profile,*frozen.volume());
        assert_eq!(default_path_for_world(b.world()).unwrap(),slot);
        save(b.world(),&slot).unwrap();
        let old=fs::read(&slot).unwrap();
        let other=session::LocalRoundPlan::prepare_mode(frozen,WorldMode::Sandbox,&ctx).unwrap();
        other.install(b.world_mut(),Role::Solo).unwrap();b.world_mut().run_schedule(StateTransition);
        b.world_mut().resource_mut::<Inventory>().tools.insert("atem".into());
        let spawn=crate::game::home_base::spawn_for(b.world(),PlayerId::HOST);
        b.world_mut().resource_mut::<Players>().join(PlayerId::HOST,spawn);
        assert_ne!(b.world().resource::<ModeRecord>().id(),record.id());
        assert!(save(b.world(),&slot).is_err());assert_eq!(fs::read(&slot).unwrap(),old);
    }
    #[test]
    fn e161_real_v4_and_cp02_same_slot_revision_and_old_revision_rejected(){
        use crate::{balancing::{freeplay::{FreeplayDraft,Edit},strata::WorldSeed},session::mode::{ModeRecord,WorldMode}};
        for with_campaign in [false,true]{
            let fixture=crate::test_world::fixture::Fixture::new(crate::test_world::Mode::Sandbox);
            let ctx=fixture.context();let mut a=test_app();a.insert_resource(ctx.clone());
            let bundle=Balancing::parse_campaign_bundle(include_str!("../assets/balancing.toml")).unwrap();
            let campaign=with_campaign.then(||session::FrozenCampaignProfile::freeze(bundle.require_campaign().unwrap().clone()).unwrap());
            let mut values=bundle.values;values.welt.radius_m=100.;values.welt.hex_ziel_m2=500.;
            let volume=bundle.strata.as_ref().unwrap().freeze(WorldSeed(0x161),&values.welt).unwrap();
            let frozen=FreeplayDraft::from_frozen_copy(&values,&volume,campaign.as_ref()).unwrap().freeze();
            session::LocalRoundPlan::prepare_mode(frozen,WorldMode::Sandbox,&ctx).unwrap().install(a.world_mut(),Role::Solo).unwrap();
            a.world_mut().run_schedule(StateTransition);
            a.world_mut().resource_mut::<Inventory>().tools.insert("atem".into());
            let spawn=crate::game::home_base::spawn_for(a.world(),PlayerId::HOST);a.world_mut().resource_mut::<Players>().join(PlayerId::HOST,spawn);
            let slot=default_path_for_world(a.world()).unwrap();let old=a.world().resource::<ModeRecord>().clone();save(a.world(),&slot).unwrap();
            let mut prior=test_app();prior.insert_resource(ctx.clone());load(prior.world(),&slot).unwrap().install(prior.world_mut(),Role::Solo);prior.world_mut().run_schedule(StateTransition);
            let proposal=crate::menu::freeplay_rules::prepare_future(a.world(),&[Edit::number("werkzeuge.feuerzeug.preis",2.)]).unwrap().confirm(a.world()).unwrap();
            session::rules::queue_confirmed(a.world_mut(),&proposal).unwrap();session::rules::apply_confirmed(a.world_mut());
            a.world_mut().resource_scope(|w,mut i:Mut<IceWorld>|w.resource_scope(|w,mut l:Mut<Ledger>|i.volume_mut().unwrap().process(w.resource::<PlanetGrid>(),w.resource::<Balancing>(),&mut l,&[]))).unwrap();
            let current=a.world().resource::<ModeRecord>().clone();assert_eq!(current.id(),old.id());assert_eq!(current.revision_head().revision,1);
            save(a.world(),&slot).unwrap();let preserved=fs::read(&slot).unwrap();
            assert!(save(prior.world(),&slot).is_err());assert_eq!(fs::read(&slot).unwrap(),preserved);
            let mut restored=test_app();restored.insert_resource(ctx.clone());load(restored.world(),&slot).unwrap().install(restored.world_mut(),Role::Solo);restored.world_mut().run_schedule(StateTransition);
            assert_eq!(restored.world().resource::<ModeRecord>(),&current);assert_eq!(restored.world().resource::<Balancing>().werkzeuge["feuerzeug"].preis,2.);
            assert_eq!(restored.world().resource::<IceWorld>().volume().unwrap().profile,volume);
            assert_eq!(default_path_for_world(restored.world()).unwrap(),slot);
        }
    }
    #[test]
    fn e199_e163_actual_explicit_world_save_restore_and_no_legacy_upgrade() {
        use crate::{balancing::{campaign::ExpeditionSettings,freeplay::FreeplayDraft,strata::WorldSeed},
            planet::discovery_runtime, session::mode::WorldMode, stats::achievements::{AchievementState,AchievementThresholds},
            supply::gas::GasNetwork};
        let fixture=crate::test_world::fixture::Fixture::new(crate::test_world::Mode::Sandbox);
        let ctx=fixture.context();
        let mut a=test_app();
        a.insert_resource(ctx.clone()).replicate::<GasNetwork>("gas");
        let frozen=FreeplayDraft::standard(WorldSeed(42)).unwrap().freeze();
        let expected=frozen.expedition().unwrap().clone();
        session::LocalRoundPlan::prepare_mode(frozen,WorldMode::Sandbox,&ctx).unwrap().install(a.world_mut(),Role::Solo).unwrap();
        a.world_mut().run_schedule(StateTransition);
        a.world_mut().resource_mut::<Inventory>().tools.insert("atem".into());
        let spawn=crate::game::home_base::spawn_for(a.world(),PlayerId::HOST);
        a.world_mut().resource_mut::<Players>().join(PlayerId::HOST,spawn);
        let discovery=discovery_runtime::capture(a.world()).unwrap().unwrap();
        assert_eq!(a.world().resource::<ExpeditionSettings>(),&expected);
        assert!(a.world().get_resource::<AchievementThresholds>().is_none());
        assert_eq!(a.world().get_resource::<AchievementState>().and_then(AchievementState::snapshot),None);
        let path=default_path_for_world(a.world()).unwrap();
        save(a.world(),&path).unwrap();
        let mut b=test_app();
        b.insert_resource(ctx.clone()).replicate::<GasNetwork>("gas");
        load(b.world(),&path).unwrap().install(b.world_mut(),Role::Solo);
        b.world_mut().run_schedule(StateTransition);
        assert_eq!(b.world().resource::<ExpeditionSettings>(),&expected);
        assert_eq!(discovery_runtime::capture(b.world()).unwrap(),Some(discovery));
        assert!(b.world().get_resource::<AchievementThresholds>().is_none());
        let mut old=capture(b.world()).unwrap();
        old.states.retain(|b|!b.key.starts_with("__expedition_"));
        let frozen=b.world().get_resource::<session::FrozenCampaignProfile>().cloned();
        let research=b.world().get_resource::<crate::economy::research::ResearchState>().cloned();
        let mut historical=prepare_cancellable_profile(b.world(),old,None,frozen.as_ref(),research.as_ref()).unwrap();
        historical.frozen_profile=frozen;
        historical.research=research;
        assert!(historical.expedition.is_none());
        // Loading old explicit mode without the config never reads current stock
        // or silently creates progress; existing active save cannot lose it.
        historical.install(b.world_mut(),Role::Solo);
        b.world_mut().run_schedule(StateTransition);
        assert!(b.world().get_resource::<ExpeditionSettings>().is_none());
        assert!(discovery_runtime::capture(b.world()).unwrap().is_none());
        // This is the same mode/profile with an old absent expedition tag.
        // The new writer must not erase the existing frozen expedition.
        let bytes=fs::read(&path).unwrap();
        assert!(save(b.world(),&path).is_err());
        assert_eq!(fs::read(&path).unwrap(),bytes);
    }
    #[test]
    fn e156_explicit_mode_slots_parse_exact_namespace_only(){
        for name in ["campaign-00000000000000000000000000000000.campaign.eis","freeplay-../x.eis","freeplay-1234.eis","sandbox-0123456789abcdef0123456789abcdef.eis.previous.eis"]{
            assert!(ModeSlot::parse(name).is_none());
        }
        let slot=ModeSlot::parse("freeplay-0123456789abcdef0123456789abcdef.campaign.eis").unwrap();
        assert_eq!(slot.mode,session::mode::WorldMode::Freeplay);assert!(slot.campaign_container);
    }
    #[test]
    fn e114_default_slots_are_distinct_and_normal_filename_unchanged() {
        assert_eq!(default_slot_filename(false), "spielstand.eis");
        assert_eq!(default_slot_filename(true), "spielstand.campaign.eis");
        assert!(!campaign::requested(std::path::Path::new(
            default_slot_filename(false)
        )));
        assert!(campaign::requested(std::path::Path::new(
            default_slot_filename(true)
        )));
    }

    #[test]
    fn e114_frozen_campaign_real_volume_two_saves_no_v4_profile_loss() {
        use crate::balancing::{
            campaign::CampaignSettings,
            strata::{ToolFamily, WorldSeed},
        };
        use crate::planet::excavation::VolumeHit;
        use crate::session::{
            FrozenCampaignProfile,
            types::{Cause, HitShape, PlayerId, SurfaceHit},
        };
        use crate::tools::thermal::ThermalHit;
        let f = crate::test_world::fixture::Fixture::new(crate::test_world::Mode::Review);
        let path = f.root.join("frozen.campaign.eis");
        let backup = f.root.join("frozen.campaign.eis.previous.eis");
        let plain = f.root.join("must-not-lose-profile.eis");
        let mut a = test_app();
        a.insert_resource(f.context());
        a.insert_resource(crate::preferences::Preferences {
            master: 0.31,
            ..default()
        });
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        let profile = strata.unwrap().freeze(WorldSeed(77), &values.welt).unwrap();
        let compact = CampaignSettings::parse_fragment(include_str!(
            "../assets/campaign-profiles/playtest_kompakt.toml"
        ))
        .unwrap();
        let expected = FrozenCampaignProfile::freeze(compact.clone()).unwrap();
        session::begin_campaign_volume_session(
            a.world_mut(),
            Role::Solo,
            PlayerId::HOST,
            values.clone(),
            profile.clone(),
            compact,
        )
        .unwrap();
        a.world_mut().run_schedule(StateTransition);
        a.world_mut()
            .resource_mut::<Inventory>()
            .tools
            .insert("atem".into());
        let spawn = crate::game::home_base::spawn_for(a.world(), PlayerId::HOST);
        a.world_mut()
            .resource_mut::<session::Players>()
            .join(PlayerId::HOST, spawn);
        let dir = {
            let base = a.world().resource::<crate::game::home_base::HomeBase>();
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
                thermal: Some(thermal),
                max_area_m2: None,
            },
            thermal,
        };
        a.world_mut().resource_scope(|w, mut ice: Mut<IceWorld>| {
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
        let record = |w: &World| {
            let v = w.resource::<IceWorld>().volume().unwrap();
            (
                VolumeSave::from_excavation(
                    &v.profile,
                    &v.excavation,
                    &v.accounting,
                    v.simulation_tick,
                )
                .unwrap(),
                postcard::to_stdvec(w.resource::<Ledger>()).unwrap(),
            )
        };
        let truth = record(a.world());
        assert!(a.world().resource::<Ledger>().earned > 0.);
        assert_eq!(a.world().resource::<FrozenCampaignProfile>(), &expected);
        assert!(
            !Replication::encode_persistent(a.world())
                .iter()
                .any(|b| b.key.starts_with("__campaign_profile_"))
        );
        assert!(save(a.world(), &plain).is_err());
        assert!(!plain.exists());
        save(a.world(), &path).unwrap();
        let first = fs::read(&path).unwrap();
        assert_eq!(
            &first[depth::SAVE_HEADER_BYTES..depth::SAVE_HEADER_BYTES + 4],
            b"CP02"
        );
        // Loading never consults the current local campaign profile.
        let different = CampaignSettings::parse_fragment(include_str!(
            "../assets/campaign-profiles/standard.toml"
        ))
        .unwrap();
        let other = FrozenCampaignProfile::freeze(different).unwrap();
        assert_ne!(other, expected);
        a.world_mut().insert_resource(other.clone());
        assert!(save(a.world(), &path).is_err());
        assert_eq!(fs::read(&path).unwrap(), first);
        for _ in 0..2 {
            let p = load(a.world(), &path).unwrap();
            p.install(a.world_mut(), Role::Solo);
            a.world_mut().run_schedule(StateTransition);
            assert_eq!(a.world().resource::<FrozenCampaignProfile>(), &expected);
            assert_eq!(record(a.world()), truth);
            assert_eq!(
                a.world()
                    .resource::<crate::preferences::Preferences>()
                    .master,
                0.31
            );
            save(a.world(), &path).unwrap();
        }
        let healthy = fs::read(&path).unwrap();
        let old_backup = fs::read(&backup).unwrap();
        let canceled = SaveWork::capture(a.world(), &path)
            .unwrap()
            .stage(None)
            .unwrap();
        drop(canceled);
        assert_eq!(fs::read(&path).unwrap(), healthy);
        assert_eq!(fs::read(&backup).unwrap(), old_backup);
        let recovered = campaign::recover_previous(a.world(), &path).unwrap();
        recovered.install(a.world_mut(), Role::Solo);
        assert_eq!(a.world().resource::<FrozenCampaignProfile>(), &expected);
        assert_eq!(record(a.world()), truth);
        // A test-only copy of the exact same historical volume without
        // campaign metadata is byte-identical in the normal V4 codec.
        let ordinary = f.root.join("ordinary-v4.eis");
        let body = |w: &World| {
            format_v4::encode_payload(
                &CapturedRound::capture(w)
                    .unwrap()
                    .materialize(None)
                    .unwrap(),
            )
            .unwrap()
        };
        let same_typed_body = body(a.world());
        let detached = a
            .world_mut()
            .remove_resource::<FrozenCampaignProfile>()
            .unwrap();
        a.world_mut()
            .remove_resource::<crate::economy::research::ResearchState>()
            .unwrap();
        assert_eq!(body(a.world()), same_typed_body);
        save(a.world(), &ordinary).unwrap();
        let ordinary_bytes = fs::read(&ordinary).unwrap();
        a.world_mut().insert_resource(detached);
        load(a.world(), &ordinary)
            .unwrap()
            .install(a.world_mut(), Role::Solo);
        a.world_mut().run_schedule(StateTransition);
        assert!(a.world().get_resource::<FrozenCampaignProfile>().is_none());
        assert_eq!(record(a.world()), truth);
        // Existing explicit V4->CP01 import remains available; it cannot
        // silently assign a new typed profile to historical content.
        let historical = f.root.join("historical.campaign.eis");
        campaign::import_planet(a.world(), &ordinary, &historical, None).unwrap();
        assert_eq!(fs::read(&ordinary).unwrap(), ordinary_bytes);
        assert_eq!(
            &fs::read(&historical).unwrap()[depth::SAVE_HEADER_BYTES..depth::SAVE_HEADER_BYTES + 4],
            b"CP01"
        );
        load(a.world(), &historical)
            .unwrap()
            .install(a.world_mut(), Role::Solo);
        assert!(a.world().get_resource::<FrozenCampaignProfile>().is_none());

        // The ordinary historic constructor actively clears the resource.
        session::begin_volume_session(a.world_mut(), Role::Solo, PlayerId::HOST, values, profile)
            .unwrap();
        assert!(a.world().get_resource::<FrozenCampaignProfile>().is_none());
        println!(
            "E114 CP02 real volume two marked roundtrips and recovery: same exact frozen profile, terrain and ledger"
        );
    }

    #[test]
    fn e125_live_actual_fixed_receipts_campaign_resume_legacy_and_budget() {
        use crate::{
            balancing::{
                campaign::CampaignSettings,
                strata::{ToolFamily, WorldSeed},
            },
            session::{SimSet, SnapshotEpoch, TickHits, TickVolume},
            tools::thermal::ThermalHit,
            victory::timelapse::{HistoryPlugin, MilestoneKind, Playback},
        };
        let f = crate::test_world::fixture::Fixture::new(crate::test_world::Mode::Review);
        let path = f.root.join("live-history.campaign.eis");
        let old_path = f.root.join("legacy-v4.eis");
        let mut a = test_app();
        #[derive(Resource, Default)]
        struct Offers(Vec<SurfaceHit>);
        fn produce(offers: Res<Offers>, mut hits: ResMut<TickHits>) {
            hits.0.extend_from_slice(&offers.0);
        }
        a.insert_resource(f.context())
            .init_resource::<Offers>()
            .add_plugins((HistoryPlugin, crate::planet::ice::IcePlugin))
            .add_systems(FixedUpdate, produce.in_set(SimSet::Tools));
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        let profile = strata.unwrap().freeze(WorldSeed(77), &values.welt).unwrap();
        let campaign = CampaignSettings::parse_fragment(include_str!(
            "../assets/campaign-profiles/playtest_kompakt.toml"
        ))
        .unwrap();
        session::begin_campaign_volume_session(
            a.world_mut(),
            Role::Host,
            PlayerId::HOST,
            values.clone(),
            profile.clone(),
            campaign,
        )
        .unwrap();
        a.world_mut().run_schedule(StateTransition);
        a.world_mut()
            .resource_mut::<Inventory>()
            .tools
            .insert("atem".into());
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            let spawn = crate::game::home_base::spawn_for(a.world(), id);
            a.world_mut().resource_mut::<Players>().join(id, spawn);
        }
        let first = HexId(0);
        let one = a.world().resource::<PlanetGrid>().center(first);
        let two = a
            .world()
            .resource::<PlanetGrid>()
            .center(a.world().resource::<PlanetGrid>().hex_at(-one));
        let offer = |dir, player, radius_m, energy_uj| SurfaceHit {
            cause: Cause::Player(player),
            shape: HitShape::Disc {
                center: dir,
                radius_m,
            },
            max_area_m2: None,
            thermal: Some(ThermalHit {
                family: ToolFamily::Plasma,
                energy_uj,
            }),
        };
        let archive = |w: &World| {
            w.resource::<HistoryRuntime>()
                .archive(w.resource::<SnapshotEpoch>().0)
                .unwrap()
                .clone()
        };
        let cut = |a: &mut App, offers: Vec<SurfaceHit>| {
            a.world_mut().resource_mut::<Offers>().0 = offers;
            a.world_mut().run_schedule(FixedUpdate);
            a.world_mut().resource_mut::<Offers>().0.clear();
        };
        cut(
            &mut a,
            vec![offer(one, PlayerId::HOST, 0.08, 1_000_000_000_000)],
        );
        let first_archive = archive(a.world());
        assert_eq!(first_archive.first_tick(), 0);
        assert!(!first_archive.observed_baseline());
        let first_tick = first_archive.latest_tick();
        assert_eq!(first_archive.frame_count(), 1);
        assert!(a.world().resource::<TickVolume>().receipt.is_some());
        cut(&mut a, vec![]);
        cut(
            &mut a,
            vec![
                offer(one, PlayerId::HOST, 0.16, 1_000_000_000_000),
                offer(two, PlayerId::GUEST, 0.12, 1_000_000_000_000),
            ],
        );
        let before = archive(a.world());
        let money = a.world().resource::<Ledger>().money;
        assert!(
            before
                .milestones()
                .iter()
                .any(|m| m.kind == MilestoneKind::FirstParallelFronts)
        );
        save(a.world(), &path).unwrap();
        let raw = fs::read(&path).unwrap();
        let off = depth::SAVE_HEADER_BYTES;
        assert_eq!(&raw[off..off + 4], b"CP02");
        assert_eq!(&raw[off + 40 + 12..off + 40 + 16], b"HCP1");
        assert!(raw.len() <= depth::SAVE_HEADER_BYTES + depth::MAX_SAVE_PAYLOAD);
        // Real historical V4 body has no history or profile markers. Keep it
        // in a separate marked fixture, and never write any personal file.
        let body = format_v4::encode_payload(
            &CapturedRound::capture(a.world())
                .unwrap()
                .materialize(None)
                .unwrap(),
        )
        .unwrap();
        let header = Envelope::for_payload(VERSION, &body)
            .unwrap()
            .header_kind(kind(crate::test_world::for_world(a.world())));
        let mut old = header.to_vec();
        old.extend_from_slice(&body);
        fs::write(&old_path, &old).unwrap();
        load(a.world(), &path)
            .unwrap()
            .install(a.world_mut(), Role::Host);
        a.world_mut().run_schedule(StateTransition);
        assert_eq!(archive(a.world()), before);
        assert_eq!(a.world().resource::<Ledger>().money, money);
        assert_eq!(
            archive(a.world()).fields_at(first_tick),
            first_archive.fields_at(first_tick)
        );
        cut(
            &mut a,
            vec![offer(one, PlayerId::HOST, 0.22, 1_000_000_000_000)],
        );
        let after = archive(a.world());
        assert!(after.latest_tick() > before.latest_tick());
        assert!(after.frame_count() > before.frame_count());
        let live_money = a.world().resource::<Ledger>().money;
        let live_tick = a
            .world()
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .simulation_tick;
        let mut replay = Playback::new(after.clone()).unwrap();
        assert!(replay.jump(MilestoneKind::FirstRecordedThaw));
        replay.set_speed(600.).unwrap();
        replay.play();
        replay.advance(10.).unwrap();
        assert_eq!(replay.tick(), live_tick);
        assert_eq!(a.world().resource::<Ledger>().money, live_money);
        assert_eq!(
            a.world()
                .resource::<IceWorld>()
                .volume()
                .unwrap()
                .simulation_tick,
            live_tick
        );
        save(a.world(), &path).unwrap();
        let newest = fs::read(&path).unwrap();
        let previous = campaign::recover_previous(a.world(), &path).unwrap();
        previous.install(a.world_mut(), Role::Host);
        assert_eq!(archive(a.world()), before);
        assert!(
            save(a.world(), &path).is_err(),
            "don't lose existing later observations"
        );
        assert_eq!(fs::read(&path).unwrap(), newest);
        load(a.world(), &old_path)
            .unwrap()
            .install(a.world_mut(), Role::Host);
        a.world_mut().run_schedule(StateTransition);
        cut(&mut a, vec![]);
        let observed = archive(a.world());
        assert!(observed.observed_baseline());
        assert_eq!(observed.first_tick(), before.latest_tick());
        assert_eq!(
            observed.fields_at(observed.first_tick()),
            before.fields_at(before.latest_tick())
        );
        assert_eq!(fs::read(&old_path).unwrap(), old);
        // The guest may have synchronized terrain but no authoritative
        // local timeline. No fake baseline and no guest receipt duplication.
        a.world_mut().insert_resource(Role::Guest);
        assert!(HistoryRuntime::capture(a.world()).is_err());
        eprintln!(
            "E125 real CP02 HCP1 save {} B, first={first_tick}, parallel={}, resumed={live_tick}, exact V4 baseline={}",
            raw.len(),
            before.latest_tick(),
            observed.first_tick()
        );
    }

    #[test]
    fn e128_geology_cp02_actual_paid_sidecar_save_load_and_missing_rejected(){
        use crate::{balancing::{campaign::CampaignSettings,strata::{WorldSeed,ToolFamily}},economy::{research::*,geology_income},planet::excavation::VolumeHit,tools::thermal::ThermalHit};
        let f=crate::test_world::fixture::Fixture::new(crate::test_world::Mode::Review);
        let path=f.root.join("geology.campaign.eis");let mut app=test_app();app.insert_resource(f.context());
        let(mut values,strata)=Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();values.welt.radius_m=100.;values.welt.hex_ziel_m2=25.;values.wirtschaft.startgeld=1000.;
        let profile=strata.unwrap().freeze(WorldSeed(77),&values.welt).unwrap();
        let config=CampaignSettings::parse_fragment(include_str!("../assets/campaign-profiles/playtest_kompakt.toml")).unwrap();
        session::begin_campaign_volume_session(app.world_mut(),Role::Solo,PlayerId::HOST,values.clone(),profile,config.clone()).unwrap();app.world_mut().run_schedule(StateTransition);
        app.world_mut().resource_mut::<Inventory>().tools.insert("atem".into());
        let spawn=crate::game::home_base::spawn_for(app.world(),PlayerId::HOST);app.world_mut().resource_mut::<Players>().join(PlayerId::HOST,spawn);
        app.world_mut().resource_mut::<Ledger>().money=values.wirtschaft.startgeld;
        app.world_mut().resource_scope(|w,mut r:Mut<ResearchState>|w.resource_scope(|w,mut l:Mut<Ledger>|assert_eq!(r.purchase(&mut l,Role::Solo,w.resource::<Players>(),ResearchRequest{order:OrderId{player:PlayerId::HOST,seq:1},target:ResearchNode::new(ResearchTrack::Geology,1)}).status,PurchaseStatus::Purchased)));
        let dir={let base=app.world().resource::<crate::game::home_base::HomeBase>();crate::tools::use_tool::travel(base.anchor,base.forward,24.,100.)};
        let thermal=ThermalHit{family:ToolFamily::Flame,energy_uj:317};let hit=VolumeHit{surface:SurfaceHit{cause:Cause::Player(PlayerId::HOST),shape:HitShape::Disc{center:dir,radius_m:0.07},max_area_m2:None,thermal:Some(thermal)},thermal};
        app.world_mut().resource_scope(|w,mut ice:Mut<IceWorld>|w.resource_scope(|w,mut ledger:Mut<Ledger>|{
            let(_,receipt)=ice.volume_mut().unwrap().process_with_research(w.resource::<PlanetGrid>(),w.resource::<Balancing>(),&mut ledger,&[hit],Some(&config),Some(w.resource::<ResearchState>())).unwrap();assert!(receipt.unwrap().direct_money>0.);
        }));
        let v=app.world().resource::<IceWorld>().volume().unwrap();let audit=v.geology_income.clone().unwrap();assert!(audit.total_premium().unwrap()>0.);
        let money=postcard::to_stdvec(app.world().resource::<Ledger>()).unwrap();let mass=v.removed_m3().to_bits();
        let mut malformed=capture(app.world()).unwrap();assert_eq!(malformed.states.iter().filter(|b|b.key==geology_income::KEY).count(),1);
        malformed.states.retain(|b|b.key!=geology_income::KEY);
        assert!(prepare_cancellable_profile(app.world(),malformed,None,app.world().get_resource::<session::FrozenCampaignProfile>(),app.world().get_resource::<ResearchState>()).is_err());
        save(app.world(),&path).unwrap();let raw=fs::read(&path).unwrap();
        let mut restored=test_app();restored.insert_resource(f.context());load(restored.world(),&path).unwrap().install(restored.world_mut(),Role::Solo);restored.world_mut().run_schedule(StateTransition);
        let v=restored.world().resource::<IceWorld>().volume().unwrap();assert_eq!(v.geology_income.as_ref(),Some(&audit));assert_eq!(v.removed_m3().to_bits(),mass);
        assert_eq!(postcard::to_stdvec(restored.world().resource::<Ledger>()).unwrap(),money);
        assert_eq!(restored.world().resource::<ResearchState>().rank(ResearchTrack::Geology),1);
        v.accounting.validate(restored.world().resource::<Ledger>(),restored.world().resource::<PlanetGrid>().len()).unwrap();
        audit.validate_snapshot(&config,restored.world().resource::<ResearchState>(),&v.profile,&v.accounting).unwrap();
        assert_eq!(fs::read(&path).unwrap(),raw);
        println!("E128 real CP02 active geology premium={:.9} persisted sidecar {} bytes",audit.total_premium().unwrap(),audit.encode().unwrap().len());
    }

    #[test]
    fn e128_cp02_real_purchase_save_recovery_and_normal_reset() {
        use crate::{
            balancing::{campaign::CampaignSettings, strata::WorldSeed},
            economy::research::*,
            session::{FrozenCampaignProfile, SnapshotEpoch},
        };
        let f = crate::test_world::fixture::Fixture::new(crate::test_world::Mode::Review);
        let path = f.root.join("research.campaign.eis");
        let mut app = test_app();
        app.insert_resource(f.context());
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        values.wirtschaft.startgeld = 1000.;
        let profile = strata.unwrap().freeze(WorldSeed(77), &values.welt).unwrap();
        let config = CampaignSettings::parse_fragment(include_str!(
            "../assets/campaign-profiles/playtest_kompakt.toml"
        ))
        .unwrap();
        session::begin_campaign_volume_session(
            app.world_mut(),
            Role::Solo,
            PlayerId::HOST,
            values.clone(),
            profile.clone(),
            config,
        )
        .unwrap();
        app.world_mut().run_schedule(StateTransition);
        app.world_mut()
            .resource_mut::<Inventory>()
            .tools
            .insert("atem".into());
        app.world_mut().resource_mut::<Ledger>().money = 1000.;
        let spawn = crate::game::home_base::spawn_for(app.world(), PlayerId::HOST);
        app.world_mut()
            .resource_mut::<Players>()
            .join(PlayerId::HOST, spawn);
        let node = ResearchNode::new(ResearchTrack::Geology, 1);
        let buy = |a: &mut App, target, token| {
            let epoch = a.world().resource::<SnapshotEpoch>().0;
            a.world_mut().write_message(ResearchPurchaseIntent {
                target,
                epoch,
                token,
            });
            a.world_mut().run_schedule(Update);
            a.world_mut().run_schedule(FixedUpdate);
            a.world_mut().run_schedule(Update);
            *a.world()
                .resource::<ResearchPurchaseOutcomes>()
                .get(token, epoch)
                .unwrap()
        };
        let first = buy(&mut app, node, 7);
        assert_eq!(first.status, PurchaseStatus::Purchased);
        let s1 = app.world().resource::<ResearchState>().snapshot();
        let money1 = app.world().resource::<Ledger>().money;
        save(app.world(), &path).unwrap();
        let raw = fs::read(&path).unwrap();
        assert_eq!(
            &raw[depth::SAVE_HEADER_BYTES..depth::SAVE_HEADER_BYTES + 4],
            b"CP02"
        );
        assert_eq!(
            &raw[depth::SAVE_HEADER_BYTES + 40 + 12..depth::SAVE_HEADER_BYTES + 40 + 16],
            b"RCP1"
        );
        let node2 = ResearchNode::new(node.track, 2);
        assert_eq!(buy(&mut app, node2, 8).status, PurchaseStatus::Purchased);
        let s2 = app.world().resource::<ResearchState>().snapshot();
        let money2 = app.world().resource::<Ledger>().money;
        save(app.world(), &path).unwrap();
        load(app.world(), &path)
            .unwrap()
            .install(app.world_mut(), Role::Solo);
        app.world_mut().run_schedule(StateTransition);
        assert_eq!(app.world().resource::<ResearchState>().snapshot(), s2);
        assert_eq!(app.world().resource::<Ledger>().money, money2);
        let epoch = app.world().resource::<SnapshotEpoch>().0;
        assert!(
            app.world()
                .resource::<ResearchPurchaseOutcomes>()
                .get(8, epoch)
                .is_none()
        );
        assert_eq!(buy(&mut app, node2, 9).status, PurchaseStatus::AlreadyOwned);
        assert_eq!(app.world().resource::<Ledger>().money, money2);
        campaign::recover_previous(app.world(), &path)
            .unwrap()
            .install(app.world_mut(), Role::Solo);
        assert_eq!(app.world().resource::<ResearchState>().snapshot(), s1);
        assert_eq!(app.world().resource::<Ledger>().money, money1);
        session::begin_volume_session(app.world_mut(), Role::Solo, PlayerId::HOST, values, profile)
            .unwrap();
        assert!(
            app.world()
                .get_resource::<FrozenCampaignProfile>()
                .is_none()
        );
        assert!(app.world().get_resource::<ResearchState>().is_none());
        assert!(
            app.world()
                .resource::<ResearchPurchaseOutcomes>()
                .get(7, app.world().resource::<SnapshotEpoch>().0)
                .is_none()
        );
        println!(
            "E128 actual CP02 staged save: Geology 1/2 exact paid levels, repeat no charge, previous generation and normal mode reset."
        );
    }

    #[test]
    fn e114_marked_campaign_two_planets_backup_cancel_and_recover() {
        let f = crate::test_world::fixture::Fixture::new(crate::test_world::Mode::Review);
        let ctx = f.context();
        let path = f.root.join("archive.campaign.eis");
        let backup = f.root.join("archive.campaign.eis.previous.eis");
        let source = f.root.join("source.eis");
        let restored = f.root.join("restored.campaign.eis");
        let mut a = test_app();
        make_round(&mut a);
        a.insert_resource(ctx.clone());
        a.insert_resource(crate::preferences::Preferences {
            master: 0.31,
            ..default()
        });
        save(a.world(), &source).unwrap(); // existing V4 fixture, exact inner payload
        let source_bytes = fs::read(&source).unwrap();
        assert_eq!(
            campaign::import_planet(a.world(), &source, &path, None).unwrap(),
            campaign::PlanetId(1)
        );
        assert_eq!(&fs::read(&path).unwrap()[..8], depth::TEST_SAVE_MAGIC);
        let info = campaign::summary(a.world(), &path).unwrap();
        assert!(preview_header_with_context(&path, &ctx).unwrap().is_some());
        // Importing the same seed is intentionally another stable planet ID.
        assert_eq!(
            campaign::import_planet(a.world(), &source, &path, Some(info.id)).unwrap(),
            campaign::PlanetId(2)
        );
        let p = campaign::load_planet(a.world(), &path, campaign::PlanetId(2)).unwrap();
        p.install(a.world_mut(), Role::Solo);
        a.world_mut().run_schedule(StateTransition);
        assert_eq!(
            a.world()
                .resource::<crate::preferences::Preferences>()
                .master,
            0.31
        );
        a.world_mut().resource_mut::<Ledger>().money = 222.22;
        save(a.world(), &path).unwrap();
        assert_eq!(
            campaign::summary(a.world(), &path).unwrap().planets,
            [campaign::PlanetId(1), campaign::PlanetId(2)]
        );
        assert_eq!(
            campaign::summary(a.world(), &path).unwrap().active,
            campaign::PlanetId(2)
        );
        assert_eq!(
            load(a.world(), &path)
                .unwrap()
                .states
                .resource::<Ledger>()
                .money,
            222.22
        );
        assert_eq!(
            campaign::load_planet(a.world(), &path, campaign::PlanetId(1))
                .unwrap()
                .states
                .resource::<Ledger>()
                .money,
            123.45
        );
        let old = fs::read(&path).unwrap();
        let old_backup = fs::read(&backup).unwrap();
        assert!(
            SaveWork::capture(a.world(), &path)
                .unwrap()
                .stage(Some(&AtomicBool::new(true)))
                .is_err()
        );
        let staged = SaveWork::capture(a.world(), &path)
            .unwrap()
            .stage(None)
            .unwrap();
        drop(staged); // canceled worker never publishes either file
        assert_eq!(fs::read(&path).unwrap(), old);
        assert_eq!(fs::read(&backup).unwrap(), old_backup);
        // Official world must not accept our marked campaign.
        let normal = test_app();
        assert!(load(normal.world(), &path).is_err());
        // A pre-existing unrelated file at the deterministic backup name
        // may never be overwritten by an ordinary campaign save.
        fs::write(&backup, &source_bytes).unwrap();
        assert!(save(a.world(), &path).is_err());
        assert_eq!(fs::read(&backup).unwrap(), source_bytes);
        assert_eq!(fs::read(&path).unwrap(), old);
        fs::write(&backup, &old_backup).unwrap();
        // Recreate a corrupt/truncated primary just in this synthetic test.
        let mut corrupt = old.clone();
        let end = corrupt.len() - 1;
        corrupt[end] ^= 0x80;
        fs::write(&path, &corrupt).unwrap();
        assert!(load(a.world(), &path).is_err());
        assert!(save(a.world(), &path).is_err());
        assert_eq!(fs::read(&path).unwrap(), corrupt);
        assert_eq!(
            campaign::recover_previous(a.world(), &path)
                .unwrap()
                .states
                .resource::<Ledger>()
                .money,
            123.45
        );
        campaign::restore_previous_as(a.world(), &path, &restored).unwrap();
        let recovered = campaign::summary(a.world(), &restored).unwrap();
        assert_eq!(recovered.id, info.id);
        assert_eq!(
            recovered.planets,
            [campaign::PlanetId(1), campaign::PlanetId(2)]
        );
        assert_eq!(fs::read(&source).unwrap(), source_bytes);
        assert!(campaign::restore_previous_as(a.world(), &path, &restored).is_err());
    }
    #[test]
    fn e234_actual_save_load_isolated_and_regular_state_never_cross() {
        let f = crate::test_world::fixture::Fixture::new(crate::test_world::Mode::Review);
        let ctx = f.context();
        let official = f.dir.join("official.eis");
        let isolated = f.root.join("explicit-fixture.eis");
        let copied = f.dir.join("copied-test.eis");
        let mut normal = test_app();
        make_round(&mut normal);
        save(normal.world(), &official).unwrap();
        let original = fs::read(&official).unwrap();
        assert_eq!(&original[..8], depth::SAVE_MAGIC);
        assert!(preview_header(&official).unwrap().is_some());
        let mut test = test_app();
        make_round(&mut test);
        test.insert_resource(ctx.clone());
        test.world_mut().resource_mut::<Ledger>().money = 777777.;
        assert!(!crate::test_world::official_progress_allowed(test.world()));
        assert!(save(test.world(), &official).is_err());
        assert!(load(test.world(), &official).is_err());
        let copy_official = f.root.join("official-copy.eis");
        fs::copy(&official, &copy_official).unwrap();
        assert!(save(test.world(), &copy_official).is_err());
        assert_eq!(fs::read(&copy_official).unwrap(), original);
        save(test.world(), &isolated).unwrap();
        assert_eq!(&fs::read(&isolated).unwrap()[..8], depth::TEST_SAVE_MAGIC);
        assert!(
            preview_header_with_context(&isolated, &ctx)
                .unwrap()
                .is_some()
        );
        assert!(load(normal.world(), &isolated).is_err());
        fs::copy(&isolated, &copied).unwrap();
        assert!(preview_header(&copied).is_err());
        assert!(load(normal.world(), &copied).is_err());
        assert!(save(normal.world(), &copied).is_err());
        assert_eq!(normal.world().resource::<Ledger>().money, 123.45);
        assert_eq!(fs::read(&official).unwrap(), original);
        let mut reload = test_app();
        reload.insert_resource(ctx);
        let prepared = load(reload.world(), &isolated).unwrap();
        prepared.install(reload.world_mut(), Role::Solo);
        assert_eq!(reload.world().resource::<Ledger>().money, 777777.);
        assert!(crate::test_world::official_progress_allowed(normal.world()));
    }

    #[test]
    fn host_roundtrip_und_neue_einladung() {
        let file = TestFile::new();
        let mut app = test_app();
        make_round(&mut app);
        app.world_mut()
            .resource_mut::<crate::game::pings::Pings>()
            .0
            .insert(
                PlayerId::HOST,
                crate::game::pings::Ping {
                    direction: DVec3::Y,
                    seconds: 10,
                },
            );
        let original = capture(app.world()).unwrap();
        assert!(!original.states.iter().any(|blob| blob.key == "pings"));
        let bonus = app
            .world()
            .resource::<Ledger>()
            .next_bonus(&original.balancing);
        request(
            &mut app,
            NetRequest::Save {
                path: Some(file.0.clone()),
                exit_after: false,
            },
        );
        // Save is now the actual asynchronous menu request, not the direct
        // fixture API. Wait for its current generation's success, not a temp.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !file.0.exists() {
            assert!(
                std::time::Instant::now() < until,
                "{:?}",
                app.world().resource::<SaveNotice>().0
            );
            app.world_mut().run_schedule(Update);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(
            app.world()
                .resource::<SaveNotice>()
                .0
                .as_ref()
                .is_some_and(|s| s.starts_with("Spielstand gespeichert:"))
        );
        request(&mut app, NetRequest::Leave);
        // Neustart der App mit abweichenden konfigurierten Werten.
        let mut app = test_app();
        let mut values = original.balancing.clone();
        values.welt.radius_m = 99.;
        app.insert_resource(values);
        request(
            &mut app,
            NetRequest::Load {
                path: Some(file.0.clone()),
                port: Some(0),
            },
        );
        let world = app.world();
        assert_eq!(*world.resource::<Role>(), Role::Host);
        assert_eq!(
            *world.resource::<State<GameState>>().get(),
            GameState::Playing
        );
        assert_eq!(*world.resource::<NetStatus>(), NetStatus::Waiting);
        assert!(world.resource::<HostInfo>().port.is_some());
        assert_eq!(
            world.resource::<HostInfo>().code.as_ref().map(String::len),
            Some(8)
        );
        assert_eq!(world.resource::<PlanetGrid>().radius(), 4.);
        assert_eq!(world.resource::<RoundInfo>().seed, 42);
        assert!(world.resource::<crate::game::pings::Pings>().0.is_empty());
        assert_eq!(
            world.resource::<IceWorld>().encode().as_slice(),
            original.surface_ice().unwrap()
        );
        assert_eq!(world.resource::<Ledger>().money, 123.45);
        assert_eq!(world.resource::<Ledger>().earned, 300.);
        assert_eq!(world.resource::<Ledger>().completed, 1);
        assert_eq!(
            world
                .resource::<Ledger>()
                .next_bonus(world.resource::<Balancing>()),
            bonus
        );
        assert!(world.resource::<Inventory>().tools.contains("feuerstock"));
        let vehicle = &world.resource::<Fleet>().all[&VehicleId(0)];
        assert_eq!(vehicle.energy, 7.);
        assert_eq!(vehicle.breite_stufe, 1);
        assert!(
            !world
                .resource::<Players>()
                .get(PlayerId::GUEST)
                .unwrap()
                .connected
        );
        // Das Netz benutzt denselben Replikationszustand für den frischen Gast.
        let replicated = Replication::prepare_all(world, &Replication::encode_all(world)).unwrap();
        assert_eq!(replicated.resource::<Ledger>().money, 123.45);
        assert_eq!(replicated.resource::<Fleet>().all[&VehicleId(0)].energy, 7.);
        request(&mut app, NetRequest::Leave);
    }

    #[test]
    fn menu_preview_is_unvalidated_and_actual_load_remains_atomic() {
        let file = TestFile::new();
        assert_eq!(preview_header(&file.0).unwrap(), None);
        assert!(preview_header(&std::env::temp_dir()).is_err());
        let mut app = test_app();
        make_round(&mut app);
        let original = capture(app.world()).unwrap();
        let valid = encode(&original).unwrap();
        atomic_write(&file.0, &valid).unwrap();
        for _ in 0..3 {
            assert_eq!(
                preview_header(&file.0).unwrap().as_deref(),
                Some(MENU_SAVE_PREVIEW)
            );
        }
        // Header-detectable errors are refused immediately by the menu, not
        // merely offered as an unverified Continue button.
        let mut incompatible = valid.clone();
        incompatible[8..12].copy_from_slice(&(campaign::VERSION + 1).to_le_bytes());
        atomic_write(&file.0, &incompatible).unwrap();
        assert!(preview_header(&file.0).is_err());
        atomic_write(&file.0, &valid[..HEADER_BYTES - 1]).unwrap();
        assert!(preview_header(&file.0).is_err());
        // Plausible header but broken checksum: preview must never claim it
        // is valid. Actual load still rejects it and preserves live state.
        let mut corrupt = valid.clone();
        corrupt[HEADER_BYTES] ^= 0x80;
        atomic_write(&file.0, &corrupt).unwrap();
        assert_eq!(
            preview_header(&file.0).unwrap().as_deref(),
            Some(MENU_SAVE_PREVIEW)
        );
        assert!(load(app.world(), &file.0).is_err());
        let still = capture(app.world()).unwrap();
        assert_eq!(still.states, original.states);
        assert_eq!(still.surface_ice(), original.surface_ice());
        request(&mut app, NetRequest::Leave);
        // A plausible envelope with correct checksum but missing persistent
        // state also previews only. The real Host Load request must perform
        // semantic validation before binding or mutating the session.
        let mut missing_state = original.clone();
        missing_state.states.pop();
        let semantically_bad = encode(&missing_state).unwrap();
        assert!(decode(&semantically_bad).is_ok());
        atomic_write(&file.0, &semantically_bad).unwrap();
        assert_eq!(
            preview_header(&file.0).unwrap().as_deref(),
            Some(MENU_SAVE_PREVIEW)
        );
        request(
            &mut app,
            NetRequest::Load {
                path: Some(file.0.clone()),
                port: Some(0),
            },
        );
        assert_eq!(
            *app.world().resource::<State<GameState>>().get(),
            GameState::Menu
        );
        assert_eq!(app.world().resource::<Ledger>().money, 123.45);
        assert!(app.world().resource::<HostInfo>().port.is_none());
        assert!(
            app.world()
                .resource::<SaveNotice>()
                .0
                .as_ref()
                .is_some_and(|s| s.contains("Zustände"))
        );
        // Also verify that the same available action works for a real save.
        // The file is opened anew; the earlier preview is not a trusted permit.
        atomic_write(&file.0, &valid).unwrap();
        request(
            &mut app,
            NetRequest::Load {
                path: Some(file.0.clone()),
                port: None,
            },
        );
        assert_eq!(
            *app.world().resource::<State<GameState>>().get(),
            GameState::Playing
        );
        let restored = capture(app.world()).unwrap();
        assert_eq!(restored.surface_ice(), original.surface_ice());
        assert_eq!(app.world().resource::<Ledger>().money, 123.45);
    }

    #[test]
    fn beschaedigung_und_inkompatibilitaet_veraendern_laufende_runde_nicht() {
        let file = TestFile::new();
        let mut app = test_app();
        make_round(&mut app);
        let original = capture(app.world()).unwrap();
        let mut bytes = encode(&original).unwrap();
        bytes[HEADER_BYTES] ^= 0x80;
        assert!(decode(&bytes).is_err());
        atomic_write(&file.0, &bytes).unwrap();
        assert!(load(app.world(), &file.0).is_err());
        request(
            &mut app,
            NetRequest::Load {
                path: Some(file.0.clone()),
                port: None,
            },
        );
        let now = capture(app.world()).unwrap();
        assert_eq!(now.surface_ice(), original.surface_ice());
        assert_eq!(now.states, original.states);
        let mut bad = original.clone();
        bad.states.pop();
        assert!(prepare(app.world(), bad).is_err());
        let mut bad = original.clone();
        bad.world = SavedWorld::SurfaceLegacy { ice: Vec::new() };
        assert!(prepare(app.world(), bad).is_err());
        let mut incompatible = encode(&original).unwrap();
        incompatible[8..12].copy_from_slice(&(campaign::VERSION + 1).to_le_bytes());
        assert!(decode(&incompatible).is_err());
        // Auch im Hauptmenü darf ein fehlerhafter Load keinen Teilstand einsetzen.
        request(&mut app, NetRequest::Leave);
        request(
            &mut app,
            NetRequest::Load {
                path: Some(file.0.clone()),
                port: None,
            },
        );
        assert_eq!(
            *app.world().resource::<State<GameState>>().get(),
            GameState::Menu
        );
        assert_eq!(app.world().resource::<Ledger>().money, 123.45);
    }

    #[test]
    fn version_eins_migriert_ohne_neue_weltwerte() {
        let mut app = test_app();
        make_round(&mut app);
        let before = capture(app.world()).unwrap();
        let data = legacy::encode_legacy(&before);
        let mut bytes = Vec::new();
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&(data.len() as u64).to_le_bytes());
        bytes.extend_from_slice(&checksum(&data).to_le_bytes());
        bytes.extend_from_slice(&data);
        let migrated = decode(&bytes).unwrap();
        assert_eq!(
            migrated.world.mode(),
            crate::balancing::strata::WorldMode::SurfaceLegacy
        );
        assert_eq!(
            migrated.balancing.welt.radius_m,
            before.balancing.welt.radius_m
        );
        assert_eq!(
            migrated.balancing.werkzeuge["feuerstock"].intervall_s,
            Some(crate::balancing::LEGACY_STRIKE_INTERVAL_S)
        );
        let p = prepare(app.world(), migrated).unwrap();
        assert_eq!(p.states.resource::<Ledger>().money, 123.45);
        assert_eq!(p.ice.encode().as_slice(), before.surface_ice().unwrap());
    }

    #[test]
    fn version_zwei_erhaelt_welt_werte_eis_und_konto() {
        let mut app = test_app();
        make_round(&mut app);
        let before = capture(app.world()).unwrap();
        let old_speed = before.balancing.fahrzeuge["g_klasse"].tempo_m_pro_s;
        let data = legacy::encode_v2(&before);
        let mut bytes = Vec::new();
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&2u32.to_le_bytes());
        bytes.extend_from_slice(&(data.len() as u64).to_le_bytes());
        bytes.extend_from_slice(&checksum(&data).to_le_bytes());
        bytes.extend_from_slice(&data);
        let migrated = decode(&bytes).unwrap();
        assert_eq!(
            migrated.world.mode(),
            crate::balancing::strata::WorldMode::SurfaceLegacy
        );
        assert_eq!(migrated.balancing.welt.radius_m, 4.);
        assert_eq!(migrated.balancing.welt.hex_ziel_m2, 12.);
        assert_eq!(
            migrated.balancing.fahrzeuge["g_klasse"].tempo_m_pro_s,
            old_speed
        );
        let p = prepare(app.world(), migrated).unwrap();
        assert_eq!(p.states.resource::<Ledger>().money, 123.45);
        assert_eq!(p.ice.encode().as_slice(), before.surface_ice().unwrap());
    }

    #[test]
    fn echte_v1_v2_v3_fixtures_bleiben_flaechenwelten_nach_v4_resave() {
        // Match the real game's persistent registry, not a subset that would
        // accept only newly simulated historical DTOs. The four binaries are
        // immutable original save files from earlier isolated game runs.
        fn full_registry() -> App {
            let mut app = test_app();
            app.replicate::<crate::projectiles::Projectiles>("projektile")
                .replicate::<crate::automation::robots::Robots>("roboter")
                .replicate::<crate::automation::drivers::Helpers>("helfer")
                .replicate::<crate::supply::placement::Buildings>("bauten")
                .replicate::<crate::supply::gas::GasNetwork>("gas")
                .replicate::<crate::supply::solar::PowerNetwork>("strom")
                .replicate::<crate::victory::Victory>("sieg");
            app
        }
        let fixtures: [(&str, &[u8]); 4] = [
            ("v1", include_bytes!("../tests/fixtures/e102/legacy-v1.eis")),
            (
                "v2-old",
                include_bytes!("../tests/fixtures/e102/legacy-v2-radius1000.eis"),
            ),
            (
                "v2-new",
                include_bytes!("../tests/fixtures/e102/legacy-v2-radius2000.eis"),
            ),
            ("v3", include_bytes!("../tests/fixtures/e102/legacy-v3.eis")),
        ];
        for (name, bytes) in fixtures {
            let original_file = TestFile::new();
            let new_file = TestFile::new();
            atomic_write(&original_file.0, bytes).unwrap();
            let mut app = full_registry();
            let mut local = Balancing::parse(include_str!("../assets/balancing.toml")).unwrap();
            local.welt.radius_m = 777.; // deliberately not either historical radius
            app.insert_resource(local);
            let migrated = decode(bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(
                migrated.world.mode(),
                crate::balancing::strata::WorldMode::SurfaceLegacy
            );
            let prepared =
                load(app.world(), &original_file.0).unwrap_or_else(|e| panic!("{name}: {e}"));
            let mask = prepared.ice.encode();
            let exact_values = postcard::to_stdvec(&prepared.values).unwrap();
            let ledger = prepared.states.resource::<Ledger>().clone();
            let inventory = prepared.states.resource::<Inventory>().clone();
            if name == "v2-old" {
                assert_eq!(prepared.grid.radius(), 1000.);
                assert_eq!(prepared.grid.len(), 642);
                assert!((ledger.money - 18076.95).abs() < 0.01);
            }
            if name == "v2-new" {
                assert_eq!(prepared.grid.radius(), 2000.);
                assert_eq!(prepared.grid.len(), 4842);
                assert!((ledger.money - 9459.03).abs() < 0.01);
            }
            let radius = prepared.grid.radius();
            let hexes = prepared.grid.len();
            let seed = prepared.seed;
            prepared.install(app.world_mut(), Role::Solo);
            app.world_mut().run_schedule(StateTransition);
            assert_eq!(
                *app.world().resource::<State<GameState>>().get(),
                GameState::Playing
            );
            save(app.world(), &new_file.0).unwrap_or_else(|e| panic!("resave {name}: {e}"));
            let v4 = fs::read(&new_file.0).unwrap();
            assert_eq!(u32::from_le_bytes(v4[8..12].try_into().unwrap()), 4);
            assert_eq!(
                decode(&v4).unwrap().world.mode(),
                crate::balancing::strata::WorldMode::SurfaceLegacy
            );
            let loaded = load(app.world(), &new_file.0).unwrap();
            let after = loaded.states.resource::<Ledger>();
            assert_eq!(
                (after.money, after.earned, after.completed, after.last_bonus),
                (
                    ledger.money,
                    ledger.earned,
                    ledger.completed,
                    ledger.last_bonus
                ),
                "{name}: keine neue Zahlung"
            );
            assert_eq!(loaded.ice.encode(), mask, "{name}: mask");
            assert_eq!(
                postcard::to_stdvec(&loaded.values).unwrap(),
                exact_values,
                "{name}: balancing"
            );
            assert_eq!(
                (loaded.grid.radius(), loaded.grid.len(), loaded.seed),
                (radius, hexes, seed)
            );
            assert_eq!(loaded.states.resource::<Inventory>().tools, inventory.tools);
            assert_eq!(fs::read(&original_file.0).unwrap(), bytes);
            // Real historical binary -> explicit campaign, not an area→volume
            // conversion or regenerated template. Repeat normal save/load.
            let mut slot = TestFile::new();
            slot.0.set_extension("campaign.eis");
            let backup = TestFile(slot.0.with_file_name(format!(
                "{}.previous.eis",
                slot.0.file_name().unwrap().to_string_lossy()
            )));
            campaign::import_planet(app.world(), &original_file.0, &slot.0, None).unwrap();
            for _ in 0..2 {
                let p = load(app.world(), &slot.0).unwrap();
                assert_eq!(
                    (p.grid.radius(), p.grid.len(), p.seed),
                    (radius, hexes, seed)
                );
                assert_eq!(p.ice.encode(), mask);
                assert_eq!(
                    p.states.resource::<Ledger>().money.to_bits(),
                    ledger.money.to_bits()
                );
                p.install(app.world_mut(), Role::Solo);
                app.world_mut().run_schedule(StateTransition);
                save(app.world(), &slot.0).unwrap();
            }
            assert!(backup.0.is_file());
            assert_eq!(fs::read(&original_file.0).unwrap(), bytes);
            println!(
                "{name} -> V4 surface: {radius} m {hexes} fields, {:.5} money, {} complete, {} bytes",
                ledger.money,
                ledger.completed,
                v4.len()
            );
        }
    }

    #[test]
    fn v4_scanner_unlocks_survive_and_gapped_legacy_inventory_is_rejected() {
        use crate::{
            balancing::strata::WorldSeed, game::home_base::HomeBase, ui::ice_scanner as scan,
        };
        let mut app = test_app();
        let (mut values, settings) =
            Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
        let mut settings = settings.unwrap();
        values.welt.radius_m = 12.0;
        values.welt.hex_ziel_m2 = 100.0;
        settings.relief.start_korridor_radius_m = 1.0;
        settings.relief.start_uebergang_m = 2.0;
        let profile = settings.freeze(WorldSeed(77), &values.welt).unwrap();
        session::begin_volume_session(
            app.world_mut(),
            Role::Solo,
            PlayerId::HOST,
            values.clone(),
            profile,
        )
        .unwrap();
        app.world_mut().run_schedule(StateTransition);
        let direction = app.world().resource::<HomeBase>().anchor;
        let grid = app.world().resource::<PlanetGrid>();
        let outer = app
            .world()
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .outer_radius(grid, direction)
            .unwrap();
        app.world_mut().resource_mut::<Players>().join(
            PlayerId::HOST,
            PlayerPose {
                pos: direction * outer,
                look: -direction,
            },
        );
        // Controlled persistence fixture only; actual guest buy/price/ledger
        // is independently exercised via apply_tool_actions in shop tests.
        app.world_mut().resource_mut::<Inventory>().tools.extend([
            "atem".into(),
            "scanner_2".into(),
            "scanner_3".into(),
        ]);
        let snapshot = capture(app.world()).unwrap();
        let loaded = prepare(app.world(), snapshot.clone()).unwrap();
        assert_eq!(scan::level(loaded.states.resource::<Inventory>()), 3);
        let mut gap = snapshot;
        let inventory = gap
            .states
            .iter_mut()
            .find(|blob| blob.key == "bestand")
            .unwrap();
        let mut stock: Inventory = postcard::from_bytes(&inventory.data).unwrap();
        stock.tools.remove("scanner_2");
        inventory.data = postcard::to_stdvec(&stock).unwrap();
        assert!(prepare(app.world(), gap).is_err());
        assert_eq!(scan::level(app.world().resource::<Inventory>()), 3);

        let mut legacy = test_app();
        make_round(&mut legacy);
        let mut snapshot = capture(legacy.world()).unwrap();
        let inventory = snapshot
            .states
            .iter_mut()
            .find(|blob| blob.key == "bestand")
            .unwrap();
        let mut stock: Inventory = postcard::from_bytes(&inventory.data).unwrap();
        stock.tools.insert("scanner_2".into());
        inventory.data = postcard::to_stdvec(&stock).unwrap();
        assert!(prepare(legacy.world(), snapshot).is_err());
    }

    #[test]
    fn v4_echter_volumengraben_restwaerme_bonus_und_ladezyklus() {
        use crate::{
            balancing::strata::{ToolFamily, WorldSeed},
            game::home_base::HomeBase,
            planet::excavation::VolumeHit,
            tools::{thermal::ThermalHit, use_tool::travel},
        };
        let file = TestFile::new();
        let resave = TestFile::new();
        let mut app = test_app();
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
        // Small actual generator world for headless deterministic test, not
        // a different physical integration rule or pre-filled fake ledger.
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        let profile = strata.unwrap().freeze(WorldSeed(77), &values.welt).unwrap();
        session::begin_volume_session(
            app.world_mut(),
            Role::Solo,
            PlayerId::HOST,
            values.clone(),
            profile.clone(),
        )
        .unwrap();
        app.world_mut().run_schedule(StateTransition);
        app.world_mut()
            .resource_mut::<Inventory>()
            .tools
            .insert("atem".into());
        let (partial, other, other_radius, partial_hex) = {
            let home = app.world().resource::<HomeBase>();
            let grid = app.world().resource::<PlanetGrid>();
            let partial = travel(home.anchor, home.forward, 24., grid.radius());
            let candidate = travel(home.anchor, home.right(), 25., grid.radius());
            let hex = grid.hex_at(candidate);
            let other = grid.center(hex);
            let radius = grid
                .corners(hex)
                .iter()
                .map(|d| other.angle_between(*d) * grid.radius())
                .fold(0., f64::max)
                + 0.25;
            (partial, other, radius, grid.hex_at(partial))
        };
        fn hit(dir: DVec3, radius_m: f64, family: ToolFamily, energy_uj: u64) -> VolumeHit {
            let thermal = ThermalHit { family, energy_uj };
            VolumeHit {
                surface: SurfaceHit {
                    cause: Cause::Player(PlayerId::HOST),
                    shape: HitShape::Disc {
                        center: dir,
                        radius_m,
                    },
                    max_area_m2: None,
                    thermal: Some(thermal),
                },
                thermal,
            }
        }
        fn process(app: &mut App, hit: VolumeHit) {
            app.world_mut()
                .resource_scope(|world, mut ice: Mut<IceWorld>| {
                    world.resource_scope(|world, mut ledger: Mut<Ledger>| {
                        let grid = world.resource::<PlanetGrid>();
                        let values = world.resource::<Balancing>();
                        ice.volume_mut()
                            .unwrap()
                            .process(grid, values, &mut ledger, &[hit])
                            .unwrap();
                    });
                });
        }
        // Real cut on open ice in the starter cap. Followed by residual-only
        // heat and then an actual broad closure in a different nearby field.
        process(&mut app, hit(partial, 0.07, ToolFamily::Flame, 317));
        process(&mut app, hit(partial, 0.07, ToolFamily::Flame, 1));
        process(
            &mut app,
            hit(other, other_radius, ToolFamily::Plasma, 500_000_000),
        );
        let outer = {
            let volume = app.world().resource::<IceWorld>().volume().unwrap();
            let grid = app.world().resource::<PlanetGrid>();
            assert!(
                volume
                    .excavation
                    .depth()
                    .changed_keys_in_hex(partial_hex)
                    .count()
                    > 0
            );
            assert!(!volume.excavation.is_complete(partial_hex));
            assert!(volume.removed_m3() > 0.);
            let mut residual = false;
            for key in volume.excavation.depth().changed_keys_in_hex(partial_hex) {
                volume
                    .excavation
                    .depth()
                    .visit_changed_regions(key, |_, cell| residual |= cell.residual_heat_uj > 0);
            }
            assert!(residual, "fixture must retain sub-mm effective heat");
            volume.outer_radius(grid, partial).unwrap()
        };
        assert!(
            outer < 100.,
            "actual trench must be below reference sphere: {outer}"
        );
        let foot = partial * outer;
        let airborne = partial * (outer + 1.5);
        {
            let mut players = app.world_mut().resource_mut::<Players>();
            players.join(
                PlayerId::HOST,
                PlayerPose {
                    pos: foot,
                    look: partial.any_orthonormal_vector(),
                },
            );
            players.join(
                PlayerId::GUEST,
                PlayerPose {
                    pos: airborne,
                    look: partial.any_orthonormal_vector(),
                },
            );
            players.get_mut(PlayerId::HOST).unwrap().using_tool = true;
            players.get_mut(PlayerId::GUEST).unwrap().motion.grounded = false;
        }
        let original = capture(app.world()).unwrap();
        let SavedWorld::Volume(before) = &original.world else {
            panic!("mode")
        };
        let ledger = app.world().resource::<Ledger>().clone();
        assert!(
            ledger.completed > 0 && ledger.last_bonus.is_some() && ledger.earned > 0.,
            "actual E101 closure required"
        );
        assert_eq!(before.simulation_tick, 3);
        // An impossible wallet must be rejected before the active world changes.
        let mut corrupt = original.clone();
        let blob = corrupt
            .states
            .iter_mut()
            .find(|b| b.key == "konto")
            .unwrap();
        let mut fake: Ledger = postcard::from_bytes(&blob.data).unwrap();
        fake.money += 100_000.;
        blob.data = postcard::to_stdvec(&fake).unwrap();
        assert!(prepare(app.world(), corrupt).is_err());
        assert_eq!(app.world().resource::<Ledger>().money, ledger.money);
        let SavedWorld::Volume(unchanged) = capture(app.world()).unwrap().world else {
            panic!()
        };
        assert_eq!(&unchanged, before);
        save(app.world(), &file.0).unwrap();
        // New process-like app with deliberately different local settings.
        let mut next = test_app();
        let mut local = values;
        local.welt.radius_m = 777.;
        next.insert_resource(local);
        let prepared = load(next.world(), &file.0).unwrap();
        assert_eq!(prepared.grid.radius(), 100.);
        assert_eq!(
            prepared
                .states
                .resource::<Players>()
                .get(PlayerId::HOST)
                .unwrap()
                .pose
                .pos,
            foot
        );
        assert_eq!(
            prepared
                .states
                .resource::<Players>()
                .get(PlayerId::GUEST)
                .unwrap()
                .pose
                .pos,
            airborne
        );
        assert!(
            !prepared
                .states
                .resource::<Players>()
                .get(PlayerId::GUEST)
                .unwrap()
                .connected
        );
        assert!(
            !prepared
                .states
                .resource::<Players>()
                .get(PlayerId::HOST)
                .unwrap()
                .using_tool
        );
        prepared.install(next.world_mut(), Role::Solo);
        next.world_mut().run_schedule(StateTransition);
        let after = capture(next.world()).unwrap();
        let SavedWorld::Volume(after) = after.world else {
            panic!("volume lost")
        };
        assert_eq!(
            &after, before,
            "exact profile, sparse tile bytes incl. heat, fields, accounting and tick"
        );
        let actual = next.world().resource::<Ledger>();
        assert_eq!(
            (
                actual.money,
                actual.earned,
                actual.completed,
                actual.last_bonus
            ),
            (
                ledger.money,
                ledger.earned,
                ledger.completed,
                ledger.last_bonus
            )
        );
        assert!(
            next.world()
                .resource::<crate::session::TickThaw>()
                .0
                .is_empty()
        );
        save(next.world(), &resave.0).unwrap();
        let again = load(next.world(), &resave.0).unwrap();
        let v = again.volume.unwrap();
        assert_eq!(v.accounting, before.accounting);
        assert_eq!(v.simulation_tick, before.simulation_tick);
        println!(
            "V4 volume R100: {} field ledgers, {} tile bytes, {} completed, {:.8} money, seq {:?}, {} save bytes",
            before.fields.len(),
            before.tiles.len(),
            ledger.completed,
            ledger.money,
            before.accounting.last_seq(),
            fs::metadata(&file.0).unwrap().len()
        );
    }

    #[test]
    fn gast_darf_gueltigen_spielstand_nicht_ersetzen() {
        let file = TestFile::new();
        let mut app = test_app();
        make_round(&mut app);
        save(app.world(), &file.0).unwrap();
        let old = fs::read(&file.0).unwrap();
        app.insert_resource(Role::Guest);
        request(
            &mut app,
            NetRequest::Save {
                path: Some(file.0.clone()),
                exit_after: false,
            },
        );
        assert_eq!(fs::read(&file.0).unwrap(), old);
        app.insert_resource(Role::Solo);
        app.world_mut().resource_mut::<Ledger>().money = 5.;
        save(app.world(), &file.0).unwrap();
        let newer = fs::read(&file.0).unwrap();
        assert_ne!(newer, old);
        app.world_mut().resource_mut::<Ledger>().money = f64::NAN;
        assert!(save(app.world(), &file.0).is_err());
        assert_eq!(fs::read(&file.0).unwrap(), newer);
        assert_eq!(
            load(app.world(), &file.0)
                .unwrap()
                .states
                .resource::<Ledger>()
                .money,
            5.
        );
    }

    // E228: an explicit synthetic historical *normal-format* fixture. This
    // entire module is unit-test-only; no CLI, game save, profile or dispatcher
    // can use the normal-envelope exporter below.
    mod golden_v4 {
        use super::*;
        use crate::{
            automation::{
                drivers::Helpers,
                robots::{Robots, RobotsPlugin},
            },
            balancing::{
                catalog,
                strata::{ToolFamily, WorldSeed},
            },
            economy::ledger::LedgerPlugin,
            game::{
                home_base::HomeBase,
                pings::{Ping, Pings},
            },
            planet::ice::IcePlugin,
            projectiles::Projectiles,
            session::{Inbox, Outbox, SimSet, TickHits, TickThaw, TickVolume},
            shop::{PurchaseFeedback, ShopPlugin, point_ahead},
            supply::{
                gas::{GasNetwork, GasPlugin},
                placement::Buildings,
                solar::PowerNetwork,
            },
            tools::{thermal::ThermalHit, use_tool::travel},
            vehicles::fleet::FleetPlugin,
            victory::Victory,
        };
        use serde::{Deserialize, Serialize};
        use std::{collections::BTreeMap, io::ErrorKind};

        const SEED: u64 = 77;
        const RADIUS: f64 = 100.;
        const HEX_GOAL: f64 = 25.;
        const FILE: &str = "golden-v4.eis";
        const PROOF: &str = "golden-v4-proof.toml";
        const EXPORT: &str = "EISPLANET_REVIEW_E228_GOLDEN_EXPORT";

        #[derive(Resource, Default)]
        struct FixtureHeat(Option<SurfaceHit>);
        fn offer_fixture_heat(mut source: ResMut<FixtureHeat>, mut hits: ResMut<TickHits>) {
            if let Some(hit) = source.0.take() {
                hits.0.push(hit);
            }
        }
        // Full current permanent registry in actual main registration order;
        // headless systems necessary for genuine purchases, heat and gas
        // finds. No startup renderer, real socket, preferences or default save.
        fn app() -> App {
            let mut a = App::new();
            a.add_plugins((
                MinimalPlugins,
                StatesPlugin,
                SessionPlugin,
                IcePlugin,
                LedgerPlugin,
            ))
            .init_resource::<Toasts>()
            .replicate::<Projectiles>("projektile")
            .add_plugins(ShopPlugin)
            .replicate::<Victory>("sieg")
            .replicate::<Buildings>("bauten")
            .add_plugins(GasPlugin)
            .replicate::<PowerNetwork>("strom")
            .add_plugins(FleetPlugin)
            .add_plugins(RobotsPlugin)
            .replicate::<Helpers>("helfer")
            .replicate_transient::<Pings>("pings")
            .init_resource::<FixtureHeat>()
            .add_systems(FixedUpdate, offer_fixture_heat.in_set(SimSet::Tools));
            a
        }
        fn hit(w: &mut World, dir: DVec3, radius_m: f64, family: ToolFamily, energy_uj: u64) {
            // Accelerated deterministic *synthetic setup*, not gameplay-rate
            // balance evidence. Actual IcePlugin -> E97 -> E101 -> GasPlugin
            // processes physical columns, cumulative receipts and income.
            w.resource_mut::<FixtureHeat>().0 = Some(SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center: dir,
                    radius_m,
                },
                max_area_m2: None,
                thermal: Some(ThermalHit { family, energy_uj }),
            });
            w.run_schedule(FixedUpdate);
            assert!(w.resource::<FixtureHeat>().0.is_none());
        }
        fn tick_action(w: &mut World, kind: ActionKind) {
            w.resource_mut::<Outbox>().push(kind);
            w.run_schedule(FixedUpdate);
        }
        fn ask_buy(w: &World, player: PlayerId, category: Category, key: &str) -> ActionKind {
            let p = w
                .resource::<Players>()
                .get(player)
                .expect("synthetic player");
            ActionKind::Buy {
                item: ItemKey {
                    category,
                    key: key.into(),
                },
                at: point_ahead(
                    &p.pose,
                    w.resource::<PlanetGrid>().radius(),
                    w.resource::<Balancing>().bewegung.interaktion_m,
                ),
            }
        }
        fn check_purchase(w: &World, player: PlayerId) {
            let receipt = &w.resource::<PurchaseFeedback>().0[&player];
            assert!(
                receipt.reason.is_none(),
                "actual purchase rejected: {receipt:?}"
            );
        }
        fn spent(profile: &WorldProfile, values: &Balancing) -> f64 {
            // All prices from stored/frozen values, not today's TOML
            values.werkzeuge["feuerstock"].preis
                + values.fahrzeuge["g_klasse"].preis
                + catalog::upgrade_price(values, "g_klasse", UpgradePath::Tempo, 0).unwrap()
                + values.automatisierung.kleiner_roboter.preis
                + profile.strata.scanner_preise[0]
        }
        fn fixture(ctx: &crate::test_world::Context) -> App {
            let mut a = app();
            a.insert_resource(ctx.clone());
            let (mut values, strata) =
                Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
            // Explicit small synthetic world, identical generator/ledger/format.
            values.welt.radius_m = RADIUS as f32;
            values.welt.hex_ziel_m2 = HEX_GOAL;
            let profile = strata
                .unwrap()
                .freeze(WorldSeed(SEED), &values.welt)
                .unwrap();
            let w = a.world_mut();
            session::begin_volume_session(w, Role::Host, PlayerId::HOST, values, profile.clone())
                .unwrap();
            w.run_schedule(StateTransition);
            assert_eq!(w.resource::<PlanetGrid>().radius(), RADIUS);
            assert!(!crate::test_world::official_progress_allowed(w));
            let (root, forward, right, partial, partial_hex, mut cuts, host_pose, guest_pose) = {
                let base = w.resource::<HomeBase>();
                let grid = w.resource::<PlanetGrid>();
                let volume = w.resource::<IceWorld>().volume().unwrap();
                let root = base.anchor;
                let forward = base.forward;
                let right = base.right();
                let partial = travel(root, forward, 24., RADIUS);
                let partial_hex = grid.hex_at(partial);
                let partial_center = grid.center(partial_hex);
                let partial_radius = grid
                    .corners(partial_hex)
                    .iter()
                    .map(|dir| partial_center.angle_between(*dir) * RADIUS)
                    .fold(0., f64::max);
                let pose = |dir: DVec3, look: DVec3| PlayerPose {
                    pos: dir * volume.outer_radius(grid, dir).unwrap(),
                    look: crate::vehicles::fleet::tangent(look, dir),
                };
                let host_pose = pose(travel(root, -forward, 26., RADIUS), -forward);
                let guest_pose = pose(travel(root, -right, 26., RADIUS), -right);
                // Close naturally generated starter-cap fields, but never
                // touch the tiny trench and leave both parking sectors clear.
                let cuts = grid
                    .ids()
                    .filter_map(|hex| {
                        let center = grid.center(hex);
                        let r = grid
                            .corners(hex)
                            .iter()
                            .map(|dir| center.angle_between(*dir) * RADIUS)
                            .fold(0., f64::max)
                            + 0.25;
                        let d = root.angle_between(center) * RADIUS;
                        (hex != partial_hex
                            && d >= 17.
                            && d + r <= 39.
                            && center.angle_between(partial_center) * RADIUS
                                > r + partial_radius + 0.25
                            && center.angle_between(host_pose.pos) * RADIUS > r + 7.
                            && center.angle_between(guest_pose.pos) * RADIUS > r + 5.)
                            .then_some((hex, center, r))
                    })
                    .collect::<Vec<_>>();
                (
                    root,
                    forward,
                    right,
                    partial,
                    partial_hex,
                    cuts,
                    host_pose,
                    guest_pose,
                )
            };
            w.resource_mut::<Players>().join(PlayerId::HOST, host_pose);
            w.resource_mut::<Players>()
                .join(PlayerId::GUEST, guest_pose);
            let need = spent(&profile, w.resource::<Balancing>());
            let initial = w.resource::<Ledger>().money;
            assert_eq!(
                initial,
                (w.resource::<Balancing>().wirtschaft.startgeld
                    - w.resource::<Balancing>().werkzeuge["atem"].preis)
                    .max(0.)
            );
            // Prioritize the existing tested complete-field direction, then
            // stable HexId order. Bounded actual setup; never change wallet.
            let first = w
                .resource::<PlanetGrid>()
                .hex_at(travel(root, right, 25., RADIUS));
            cuts.sort_by_key(|(hex, _, _)| (*hex != first, *hex));
            for (hex, center, r) in cuts.into_iter().take(24) {
                if w.resource::<IceWorld>()
                    .volume()
                    .unwrap()
                    .excavation
                    .is_complete(hex)
                {
                    continue;
                }
                hit(w, center, r, ToolFamily::Plasma, 500_000_000);
                if w.resource::<Ledger>().money >= need + 10. {
                    break;
                }
            }
            assert!(
                w.resource::<Ledger>().money >= need + 10.,
                "real synthetic setup insufficient: {:.8} / {need}",
                w.resource::<Ledger>().money
            );
            // Known E102 sub-mm residual heat scenario on untouched cap.
            hit(w, partial, 0.07, ToolFamily::Flame, 317);
            hit(w, partial, 0.07, ToolFamily::Flame, 1);
            {
                let volume = w.resource::<IceWorld>().volume().unwrap();
                assert!(!volume.excavation.is_complete(partial_hex));
                let mut residual = false;
                for key in volume.excavation.depth().changed_keys_in_hex(partial_hex) {
                    volume
                        .excavation
                        .depth()
                        .visit_changed_regions(key, |_, cell| {
                            residual |= cell.residual_heat_uj > 0
                        });
                }
                assert!(
                    residual,
                    "historical fixture must retain sub-mm effective heat"
                );
                assert!(
                    volume
                        .outer_radius(
                            w.resource::<PlanetGrid>(),
                            travel(root, forward, 24., RADIUS)
                        )
                        .unwrap()
                        < RADIUS
                );
            }
            for (category, key) in [
                (Category::Werkzeug, "feuerstock"),
                (Category::Ausruestung, "scanner_2"),
                (Category::Fahrzeug, "g_klasse"),
            ] {
                let action = ask_buy(w, PlayerId::HOST, category, key);
                tick_action(w, action);
                check_purchase(w, PlayerId::HOST);
            }
            let id = VehicleId(0);
            tick_action(
                w,
                ActionKind::Upgrade {
                    vehicle: id,
                    path: UpgradePath::Tempo,
                },
            );
            check_purchase(w, PlayerId::HOST);
            tick_action(w, ActionKind::EnterVehicle(id));
            assert_eq!(
                w.resource::<Players>().get(PlayerId::HOST).unwrap().vehicle,
                Some(id)
            );
            // Real host authority receives a second player's ordinary numbered
            // order from Inbox, not a fictional network transport or free bot.
            let robot = ask_buy(w, PlayerId::GUEST, Category::Roboter, "kleiner_roboter");
            w.resource_mut::<Inbox>().0.push(Action {
                player: PlayerId::GUEST,
                seq: 1,
                kind: robot,
            });
            w.run_schedule(FixedUpdate);
            check_purchase(w, PlayerId::GUEST);
            let p = w.resource::<Players>().get(PlayerId::GUEST).unwrap().pose;
            w.resource_mut::<Inbox>().0.push(Action {
                player: PlayerId::GUEST,
                seq: 2,
                kind: ActionKind::UseTool {
                    active: true,
                    from: p.pos + p.pos.normalize() * 1.7,
                    aim: p.look,
                },
            });
            tick_action(
                w,
                ActionKind::Drive(DriveIntent {
                    throttle: 0.5,
                    ..default()
                }),
            );
            assert!(
                w.resource::<Players>()
                    .get(PlayerId::GUEST)
                    .unwrap()
                    .using_tool
            );
            assert_eq!(w.resource::<Fleet>().all[&id].intent.throttle, 0.5);
            // Transient markers/receipts are intentionally non-empty and must
            // not be present in the historical persistent artifact.
            w.resource_mut::<Pings>().0.insert(
                PlayerId::GUEST,
                Ping {
                    direction: partial,
                    seconds: 10,
                },
            );
            assert!(!w.resource::<PurchaseFeedback>().0.is_empty());
            let ledger = w.resource::<Ledger>();
            assert!(ledger.completed > 0 && ledger.last_bonus.is_some() && ledger.earned > 0.);
            assert!((ledger.money - (initial + ledger.earned - need)).abs() < 1e-7);
            a
        }

        // File hash is the existing complete-file FNV-1a checksum, corruption
        // detection only. The coordinator additionally records the observed
        // SHA-256 in the committed provenance; no new dependency/crypto claim.
        fn fingerprint(bytes: &[u8]) -> String {
            format!("{:016x}", checksum(bytes))
        }
        fn bits(v: f64) -> String {
            format!("{:016x}", v.to_bits())
        }
        #[derive(Debug, PartialEq, Serialize, Deserialize)]
        struct GoldenProof {
            envelope_version: u32,
            bytes: usize,
            file_fnv: String,
            payload_fnv: String,
            profile_fnv: String,
            seed: u64,
            radius_m: f64,
            grid_fields: usize,
            simulation_tick: u64,
            receipt_seq: u64,
            fields: usize,
            completed: u32,
            changed_patches: usize,
            residual_regions: usize,
            tile_bytes: usize,
            tile_fnv: String,
            removed_m3_bits: String,
            money_bits: String,
            earned_bits: String,
            bonus_hex: u32,
            bonus_money_bits: String,
            accounting_fnv: String,
            state_fnv: BTreeMap<String, String>,
        }
        fn inspect(bytes: &[u8], snapshot: &SaveSnapshot, prepared: &Prepared) -> GoldenProof {
            assert_eq!(&bytes[..8], MAGIC);
            assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 4);
            let SavedWorld::Volume(v) = &snapshot.world else {
                panic!("fixture lost volume world")
            };
            let restored = prepared.volume.as_ref().unwrap();
            let grid = &prepared.grid;
            assert_eq!(v.profile.seed.0, SEED);
            assert_eq!(grid.radius(), RADIUS);
            assert_eq!(prepared.seed, SEED);
            assert_eq!(restored.accounting, v.accounting);
            assert_eq!(restored.simulation_tick, v.simulation_tick);
            assert!(restored.removed_m3() > 0.);
            let mut residual_regions = 0;
            let mut changed_patches = 0;
            for key in restored.excavation.depth().changed_keys() {
                changed_patches += 1;
                restored
                    .excavation
                    .depth()
                    .visit_changed_regions(key, |_, cell| {
                        if cell.residual_heat_uj > 0 {
                            residual_regions += 1;
                        }
                    });
            }
            assert!(
                changed_patches > 0
                    && residual_regions > 0
                    && !v.fields.is_empty()
                    && !v.tiles.is_empty()
            );
            let ledger = prepared.states.resource::<Ledger>();
            let bonus = ledger.last_bonus.expect("genuine completed field bonus");
            assert!(ledger.completed > 0 && ledger.earned > 0. && ledger.money > 0.);
            let paid = spent(&v.profile, &prepared.values);
            let initial = (prepared.values.wirtschaft.startgeld
                - prepared.values.werkzeuge["atem"].preis)
                .max(0.);
            assert!((ledger.money - (initial + ledger.earned - paid)).abs() < 1e-7);
            let fleet = prepared.states.resource::<Fleet>();
            let car = &fleet.all[&VehicleId(0)];
            assert_eq!(fleet.all.len(), 1);
            assert_eq!(fleet.next, 1);
            assert_eq!(car.kind, VehicleKind::GKlasse);
            assert_eq!(car.tempo_stufe, 1);
            assert_eq!(car.driver, Some(Driver::Player(PlayerId::HOST)));
            assert_eq!(car.intent, DriveIntent::default());
            assert!(!car.working);
            let robots = prepared.states.resource::<Robots>();
            assert_eq!(robots.next, 1);
            assert_eq!(robots.all.len(), 1);
            assert_eq!(robots.all[&RobotId(0)].key, "kleiner_roboter");
            assert!(
                prepared
                    .states
                    .resource::<Inventory>()
                    .tools
                    .iter()
                    .map(String::as_str)
                    .eq(["atem", "feuerstock", "scanner_2"])
            );
            let players = prepared.states.resource::<Players>();
            assert_eq!(players.0.len(), 2);
            let host = players.get(PlayerId::HOST).unwrap();
            let guest = players.get(PlayerId::GUEST).unwrap();
            assert!(host.connected && !guest.connected && !host.using_tool && !guest.using_tool);
            assert_eq!(host.vehicle, Some(VehicleId(0)));
            assert_eq!(host.pose.pos, car.pos);
            assert!(guest.vehicle.is_none());
            assert!(prepared.states.resource::<HomeBase>().initialized);
            assert!(!prepared.states.resource::<GasNetwork>().fields.is_empty());
            // Raw bytes contain the intentionally active pre-load player and
            // vehicle; the canonical Prepared loader drops stale input/online
            // status without destroying inventory, seating or paid terrain.
            let blob = |key: &str| {
                snapshot
                    .states
                    .iter()
                    .find(|b| b.key == key)
                    .unwrap()
                    .data
                    .as_slice()
            };
            let raw_players: Players = postcard::from_bytes(blob("spieler")).unwrap();
            let raw_fleet: Fleet = postcard::from_bytes(blob("flotte")).unwrap();
            assert!(raw_players.get(PlayerId::GUEST).unwrap().using_tool);
            assert!(raw_players.get(PlayerId::GUEST).unwrap().connected);
            assert_eq!(raw_fleet.all[&VehicleId(0)].intent.throttle, 0.5);
            let state_fnv = snapshot
                .states
                .iter()
                .map(|b| (b.key.clone(), fingerprint(&b.data)))
                .collect::<BTreeMap<_, _>>();
            assert_eq!(state_fnv.len(), 14);
            for key in [
                "runde",
                "spieler",
                "jetpacks",
                crate::game::home_base::REPLICA_KEY,
                "konto",
                "projektile",
                "bestand",
                "sieg",
                "bauten",
                "gas",
                "strom",
                "flotte",
                "roboter",
                "helfer",
            ] {
                assert!(
                    state_fnv.contains_key(key),
                    "missing V4 persistent key {key}"
                );
            }
            for key in [
                "pings",
                "kauf_resultat",
                "gasfluss",
                "solarfluss",
                "strassenantrieb",
            ] {
                assert!(!state_fnv.contains_key(key));
            }
            GoldenProof {
                envelope_version: 4,
                bytes: bytes.len(),
                file_fnv: fingerprint(bytes),
                payload_fnv: fingerprint(&bytes[HEADER_BYTES..]),
                profile_fnv: fingerprint(&postcard::to_stdvec(&v.profile).unwrap()),
                seed: prepared.seed,
                radius_m: grid.radius(),
                grid_fields: grid.len(),
                simulation_tick: v.simulation_tick,
                receipt_seq: v.accounting.last_seq().unwrap(),
                fields: v.fields.len(),
                completed: ledger.completed,
                changed_patches,
                residual_regions,
                tile_bytes: v.tiles.len(),
                tile_fnv: fingerprint(&v.tiles),
                removed_m3_bits: bits(restored.removed_m3()),
                money_bits: bits(ledger.money),
                earned_bits: bits(ledger.earned),
                bonus_hex: bonus.0.0,
                bonus_money_bits: bits(bonus.1),
                accounting_fnv: fingerprint(&postcard::to_stdvec(&v.accounting).unwrap()),
                state_fnv,
            }
        }

        fn new_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
            let mut f = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(path)
                .map_err(|e| format!("Golden artifact must not exist: {e}"))?;
            f.write_all(bytes)
                .and_then(|_| f.sync_all())
                .map_err(|e| format!("Golden artifact incomplete; discard this isolated run: {e}"))
        }
        fn fresh_root(ctx: &crate::test_world::Context) -> PathBuf {
            assert_eq!(ctx.mode(), crate::test_world::Mode::Review);
            let root = ctx.root().expect("marked review root").to_path_buf();
            let profile = ctx.data_root().expect("isolated review profile");
            assert_eq!(
                profile.canonicalize().unwrap(),
                root.join("profile").canonicalize().unwrap()
            );
            // Bootstrap has safely acquired its E234 lease/claim. Require a
            // dedicated empty review root/profile with no other artifacts.
            let names = |dir: &Path| {
                fs::read_dir(dir)
                    .unwrap()
                    .map(|e| e.unwrap().file_name().into_string().unwrap())
                    .collect::<std::collections::BTreeSet<_>>()
            };
            assert_eq!(
                names(&root),
                std::collections::BTreeSet::from([
                    crate::test_world::ROOT_MARKER.to_owned(),
                    "profile".to_owned()
                ])
            );
            assert_eq!(
                names(profile),
                [
                    ".eisplanet-test-profile".into(),
                    ".eisplanet-test-lock".into()
                ]
                .into_iter()
                .collect()
            );
            root
        }
        #[test]
        #[ignore = "manual one-time immutable E228 fixture export; requires E234 review marker and explicit export env"]
        fn e228_export_golden_v4_once() {
            assert_eq!(
                std::env::var(EXPORT).ok().as_deref(),
                Some("1"),
                "explicit export opt-in required"
            );
            assert!(std::env::var_os(crate::test_world::ROOT_ENV).is_some());
            let ctx = crate::test_world::bootstrap().expect("valid E234 review root/profile/lease");
            let root = fresh_root(&ctx);
            let out = root.join(FILE);
            let proof_path = root.join(PROOF);
            ctx.check_save_path(&out, true)
                .expect("fresh bounded E234 artifact path");
            let a = fixture(&ctx);
            let w = a.world();
            let snapshot = CapturedRound::capture(w)
                .unwrap()
                .materialize(None)
                .unwrap();
            // Test-only normal canonical envelope directly over canonical V4
            // payload. Never convert/relabel a test-world save or call the
            // production normal save writer inside the marked review root.
            let bytes = encode(&snapshot).unwrap();
            let decoded = decode(&bytes).unwrap();
            let validated = prepare(w, decoded.clone()).unwrap();
            assert_eq!(encode(&decoded).unwrap(), bytes);
            let proof = inspect(&bytes, &decoded, &validated);
            let text = toml::to_string_pretty(&proof).unwrap();
            ctx.check_save_path(&out, true).unwrap();
            assert!(fs::symlink_metadata(&out).is_err_and(|e| e.kind() == ErrorKind::NotFound));
            assert!(
                fs::symlink_metadata(&proof_path).is_err_and(|e| e.kind() == ErrorKind::NotFound)
            );
            // Both paths are fixed inside the validated fresh root; create_new
            // guarantees nothing existing can be overwritten. Proof is emitted
            // only after the actual durable canonical byte file exists.
            new_file(&out, &bytes).unwrap();
            new_file(&proof_path, text.as_bytes()).unwrap();
            println!(
                "E228_GOLDEN_V4_EXPORT actual canonical bytes={} FNV={}\n{}",
                bytes.len(),
                proof.file_fnv,
                text
            );
        }

        #[test]
        fn e228_golden_v4_frozen_fixture_loads_without_rebooking() {
            // Runtime path intentionally fails if the checked-in artifact or
            // proof is absent; the exporter can still be compiled/run first.
            // The final ordinary test never regenerates the historical file.
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/e228");
            let path = dir.join(FILE);
            let len = fs::metadata(&path)
                .expect("missing immutable E228 V4 fixture")
                .len();
            assert!(len <= depth::MAX_SAVE_PAYLOAD as u64 + HEADER_BYTES as u64);
            let bytes = fs::read(&path).unwrap();
            let proof: GoldenProof = toml::from_str(
                &fs::read_to_string(dir.join(PROOF)).expect("missing immutable E228 V4 proof"),
            )
            .unwrap();
            assert_eq!(bytes.len(), proof.bytes);
            assert_eq!(fingerprint(&bytes), proof.file_fnv);
            let decoded = decode(&bytes).unwrap();
            assert_eq!(
                encode(&decoded).unwrap(),
                bytes,
                "canonical current normal V4 decode/reencode"
            );
            let mut a = app();
            // Explicit repository fixture path only, never any normal user's
            // profile/default slot. This actual normal-format load validates
            // envelope, checksum, state registry and generated fields.
            a.insert_resource(crate::test_world::Context::default());
            let mut different = Balancing::parse(include_str!("../assets/balancing.toml")).unwrap();
            different.welt.radius_m = 777.;
            a.insert_resource(different);
            let p = load(a.world(), &path).unwrap();
            assert_eq!(inspect(&bytes, &decoded, &p), proof);
            let SavedWorld::Volume(before) = &decoded.world else {
                panic!()
            };
            p.install(a.world_mut(), Role::Solo);
            a.world_mut().run_schedule(StateTransition);
            let w = a.world();
            let after = CapturedRound::capture(w)
                .unwrap()
                .materialize(None)
                .unwrap();
            let SavedWorld::Volume(after_depth) = &after.world else {
                panic!()
            };
            assert_eq!(
                after_depth, before,
                "exact profile, sparse depth, residual heat, field totals, accounting, tick"
            );
            for blob in &decoded.states {
                if blob.key != "spieler" && blob.key != "flotte" {
                    assert_eq!(
                        after.states.iter().find(|b| b.key == blob.key),
                        Some(blob),
                        "persisted resource changed: {}",
                        blob.key
                    );
                }
            }
            assert!(w.resource::<Pings>().0.is_empty());
            assert!(w.resource::<PurchaseFeedback>().0.is_empty());
            assert!(w.resource::<TickThaw>().0.is_empty());
            assert!(w.resource::<TickHits>().0.is_empty());
            let tick = w.resource::<TickVolume>();
            assert!(tick.receipt.is_none() && tick.deltas.is_empty() && tick.contacts.is_empty());
            assert_eq!(
                w.resource::<Ledger>().money.to_bits(),
                u64::from_str_radix(&proof.money_bits, 16).unwrap()
            );
            // Next ordinary empty authoritative tick cannot rebill historical
            // excavation, unlocks, vehicles or bonuses.
            a.world_mut().run_schedule(FixedUpdate);
            let w = a.world();
            assert_eq!(
                w.resource::<Ledger>().money.to_bits(),
                u64::from_str_radix(&proof.money_bits, 16).unwrap()
            );
            assert_eq!(
                w.resource::<Ledger>().earned.to_bits(),
                u64::from_str_radix(&proof.earned_bits, 16).unwrap()
            );
            assert_eq!(w.resource::<Ledger>().completed, proof.completed);
            assert!(w.resource::<TickVolume>().receipt.is_none());
            assert_eq!(
                w.resource::<IceWorld>().volume().unwrap().accounting,
                before.accounting
            );
            assert_eq!(
                fs::read(&path).unwrap(),
                bytes,
                "immutable fixture never written"
            );
            let mut slot = TestFile::new();
            slot.0.set_extension("campaign.eis");
            let _backup = TestFile(slot.0.with_file_name(format!(
                "{}.previous.eis",
                slot.0.file_name().unwrap().to_string_lossy()
            )));
            campaign::import_planet(a.world(), &path, &slot.0, None).unwrap();
            for _ in 0..2 {
                let p = load(a.world(), &slot.0).unwrap();
                assert_eq!(p.seed, proof.seed);
                assert_eq!(
                    p.states.resource::<Ledger>().money.to_bits(),
                    u64::from_str_radix(&proof.money_bits, 16).unwrap()
                );
                assert_eq!(&p.volume.as_ref().unwrap().accounting, &before.accounting);
                p.install(a.world_mut(), Role::Solo);
                a.world_mut().run_schedule(StateTransition);
                save(a.world(), &slot.0).unwrap();
                let after = CapturedRound::capture(a.world())
                    .unwrap()
                    .materialize(None)
                    .unwrap();
                let SavedWorld::Volume(v) = after.world else {
                    panic!("lost volume")
                };
                assert_eq!(&v.accounting, &before.accounting);
                assert_eq!(&v.tiles, &before.tiles);
            }
            assert_eq!(fs::read(&path).unwrap(), bytes);
            let w = a.world();
            println!(
                "E228_GOLDEN_V4_LOAD actual bytes={} FNV={} fields={} completed={} residual_regions={} money={:.9} earned={:.9}",
                proof.bytes,
                proof.file_fnv,
                proof.fields,
                proof.completed,
                proof.residual_regions,
                w.resource::<Ledger>().money,
                w.resource::<Ledger>().earned
            );
        }
    }
}
