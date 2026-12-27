//! E162: explicitly marked local sandbox worlds. All commands are typed,
//! host-accepted game actions, never a remote developer console. This module
//! owns only the sandbox permission/preview policy; ordinary game owners
//! still own purchases, actual terrain, movement, saves and thermal receipts.
use crate::{
    automation::robots::Robots,
    balancing::Balancing,
    economy::{
        ledger::Ledger,
        research::{ResearchState, all_nodes},
    },
    game::home_base::HomeBase,
    input::{CameraMode, InputMode},
    net::sync::{NetRequests, NetStatus},
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        surface_query::{DepthSurface, support_radius},
        volume_round::VolumeRound,
        weather::{SandboxWeatherPreset, WeatherField},
    },
    player::{controller::LocalBody, jetpack::Jetpacks, locomotion::WalkInputs},
    session::{
        self, FrozenCampaignProfile, GameState, LocalPlayer, Players, ReplicateAppExt, Role,
        RoundInfo, SimSet, SnapshotEpoch, TickActions, TickHits,
        mode::{ModeRecord, Origin, WorldId, WorldMode},
        types::*,
    },
    shop::Inventory,
    supply::placement::{Buildings, surface_distance},
    test_world::{self, Context, Mode as TestMode},
    tools::{thermal, use_tool::travel},
    vehicles::{
        fleet::{Fleet, VehicleKind},
        terrain_contact::{ContactSurface, VolumeContact},
    },
};
use bevy::{ecs::system::SystemParam, math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const WIRE_PREFIX: &str = "__sandbox_";
pub const REPLICA_KEY: &str = "__sandbox_v1";
const MAX_WIRE_BYTES: usize = 1024;
const SCHEMA: u8 = 1;
const MAX_WEATHER_SECONDS: u16 = 60;
const MELT_COOLDOWN_TICKS: u64 = 30;
const VEHICLE_LIMIT: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Permission {
    Vehicle,
    Teleport,
    Weather,
    Daylight,
    Melt,
}
impl Permission {
    pub const ALL: [Self; 5] = [
        Self::Vehicle,
        Self::Teleport,
        Self::Weather,
        Self::Daylight,
        Self::Melt,
    ];
    fn index(self) -> usize {
        match self {
            Self::Vehicle => 0,
            Self::Teleport => 1,
            Self::Weather => 2,
            Self::Daylight => 3,
            Self::Melt => 4,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestRights([bool; 5]);
impl GuestRights {
    pub fn allows(self, p: Permission) -> bool {
        self.0[p.index()]
    }
    fn set(&mut self, p: Permission, value: bool) {
        self.0[p.index()] = value
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DayPhase {
    Midnight,
    Dawn,
    Noon,
    Dusk,
}
impl DayPhase {
    pub fn phase(self) -> f64 {
        match self {
            Self::Midnight => 0.,
            Self::Dawn => 0.25,
            Self::Noon => 0.5,
            Self::Dusk => 0.75,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SampleSize {
    Small,
    Large,
}
impl SampleSize {
    fn radius_m(self) -> f64 {
        match self {
            Self::Small => 0.65,
            Self::Large => 1.25,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeatherChoice {
    Auto,
    Clear,
    Snow,
    Sleet,
    Fog,
    Storm,
}
impl WeatherChoice {
    fn preset(self) -> Option<SandboxWeatherPreset> {
        Some(match self {
            Self::Auto => return None,
            Self::Clear => SandboxWeatherPreset::Clear,
            Self::Snow => SandboxWeatherPreset::Snow,
            Self::Sleet => SandboxWeatherPreset::Sleet,
            Self::Fog => SandboxWeatherPreset::Fog,
            Self::Storm => SandboxWeatherPreset::Storm,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Request {
    PermitGuest {
        permission: Permission,
        allowed: bool,
    },
    PlaceVehicle {
        kind: VehicleKind,
    },
    Teleport {
        field: HexId,
    },
    Weather {
        choice: WeatherChoice,
    },
    Daylight {
        phase: Option<DayPhase>,
    },
    Melt {
        size: SampleSize,
    },
    Reset,
}
impl Request {
    fn permission(self) -> Option<Permission> {
        Some(match self {
            Self::PermitGuest { .. } | Self::Reset => return None,
            Self::PlaceVehicle { .. } => Permission::Vehicle,
            Self::Teleport { .. } => Permission::Teleport,
            Self::Weather { .. } => Permission::Weather,
            Self::Daylight { .. } => Permission::Daylight,
            Self::Melt { .. } => Permission::Melt,
        })
    }
}
/// Append only to the existing ActionKind, never expose as general console.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Command {
    pub world_id: WorldId,
    pub rights_revision: u64,
    pub request: Request,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WeatherRecord {
    pub preset: SandboxWeatherPreset,
    pub anchor: DVec3,
    pub start_tick: u64,
    pub end_tick: u64,
}
impl WeatherRecord {
    pub fn validate(self, current_tick: u64) -> Result<(), String> {
        if !self.anchor.is_finite()
            || (self.anchor.length_squared() - 1.).abs() > 1e-8
            || self.start_tick > current_tick.saturating_add(1)
            || self.end_tick <= self.start_tick
            || self.end_tick - self.start_tick
                > u64::from(MAX_WEATHER_SECONDS) * (session::TICK_HZ as u64)
        {
            return Err("invalid bounded sandbox weather selection".into());
        }
        Ok(())
    }
    pub fn active(self, tick: u64) -> bool {
        (self.start_tick..self.end_tick).contains(&tick)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayRecord {
    pub phase: DayPhase,
    pub tick: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReceiptKind {
    Permissions,
    VehicleQueued,
    Teleport,
    Weather,
    Daylight,
    MeltQueued,
    ResetQueued,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rejection {
    NotPermitted,
    Stale,
    Busy,
    InvalidTarget,
    Unsupported,
    Obstructed,
    Limit,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    pub seq: u32,
    pub kind: Result<ReceiptKind, Rejection>,
    pub tick: u64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    schema: u8,
    pub world_id: WorldId,
    pub rights_revision: u64,
    pub guest: GuestRights,
    pub weather: Option<WeatherRecord>,
    pub daylight: Option<DayRecord>,
    pub host_receipt: Option<Receipt>,
    pub guest_receipt: Option<Receipt>,
}
impl Snapshot {
    fn new(world_id: WorldId) -> Self {
        Self {
            schema: SCHEMA,
            world_id,
            rights_revision: 0,
            guest: GuestRights::default(),
            weather: None,
            daylight: None,
            host_receipt: None,
            guest_receipt: None,
        }
    }
    pub fn validate(&self, id: WorldId, tick: u64) -> Result<(), String> {
        if self.schema != SCHEMA || self.world_id != id {
            return Err("sandbox state identity/version mismatch".into());
        }
        if let Some(record) = self.weather {
            record.validate(tick)?;
        }
        if self
            .daylight
            .is_some_and(|s| s.tick > tick.saturating_add(1))
            || [self.host_receipt, self.guest_receipt]
                .into_iter()
                .flatten()
                .any(|r| r.seq == 0 || r.tick > tick.saturating_add(1))
        {
            return Err("sandbox state refers to unconfirmed future tick".into());
        }
        Ok(())
    }
    pub fn receipt(&self, player: PlayerId) -> Option<Receipt> {
        if player == PlayerId::HOST {
            self.host_receipt
        } else if player == PlayerId::GUEST {
            self.guest_receipt
        } else {
            None
        }
    }
    fn record(&mut self, order: OrderId, tick: u64, outcome: Result<ReceiptKind, Rejection>) {
        let slot = if order.player == PlayerId::HOST {
            &mut self.host_receipt
        } else if order.player == PlayerId::GUEST {
            &mut self.guest_receipt
        } else {
            return;
        };
        if slot.is_none_or(|r| r.seq < order.seq) {
            *slot = Some(Receipt {
                seq: order.seq,
                kind: outcome,
                tick,
            });
        }
    }
}
/// Fixed, small serializable transient snapshot; no save/account/wallet/server
/// addresses, no arbitrary coordinates in commands. Normal worlds use None.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SandboxReplica(pub Option<Snapshot>);
impl SandboxReplica {
    pub fn validate_for(&self, mode: Option<&ModeRecord>, tick: u64) -> Result<(), String> {
        let genuine = mode.filter(|r| is_sandbox_mode(r));
        match (&self.0, genuine) {
            (None, None) => Ok(()),
            (Some(s), Some(m)) => s.validate(m.id(), tick),
            (None, Some(_)) => {
                Err("confirmed sandbox missing its authoritative transient state".into())
            }
            _ => Err("sandbox state received in a non-sandbox world".into()),
        }
    }
}
/// Only an actual leased, explicitly Sandbox-origin mode can carry these
/// transient privileges. Reviews/demos and older mode fixtures are not E162.
pub fn creation_available(ctx:&Context)->bool{real_lease(ctx)}
pub(crate) fn validate_context(mode: Option<&ModeRecord>, ctx: &Context) -> Result<(), String> {
    if mode.is_some_and(is_sandbox_mode) && !real_lease(ctx) {
        #[cfg(not(test))]
        return Err("sandbox requires a real leased E234 context".into());
    }
    Ok(())
}
pub(crate) fn append_host(world: &World, blobs: &mut Vec<StateBlob>, tick: u64) -> Result<Option<Snapshot>, String> {
    if blobs.iter().any(|b| b.key.starts_with(WIRE_PREFIX)) {
        return Err("duplicate sandbox metadata".into());
    }
    let mode=world.get_resource::<ModeRecord>();
    validate_context(mode,test_world::for_world(world))?;
    let snapshot=world.get_resource::<SandboxReplica>().and_then(|r|r.0.as_ref());
    let replica=SandboxReplica(snapshot.cloned());
    validate_wire(&replica,mode,test_world::for_world(world),tick)?;
    append_wire(snapshot,blobs)?;
    Ok(snapshot.cloned())
}
fn append_wire(snapshot:Option<&Snapshot>,blobs:&mut Vec<StateBlob>)->Result<(),String>{
    if blobs.iter().any(|b|b.key.starts_with(WIRE_PREFIX)){return Err("duplicate sandbox metadata".into())}
    if let Some(s)=snapshot{
        let data=postcard::to_stdvec(s).map_err(|e|e.to_string())?;
        if data.len()>MAX_WIRE_BYTES{return Err("sandbox metadata too large".into())}
        blobs.push(StateBlob{key:REPLICA_KEY.into(),data});
    }
    Ok(())
}
pub(crate) fn take_wire(blobs: &mut Vec<StateBlob>) -> Result<SandboxReplica,String> {
    let mut found=blobs.iter().filter(|b|b.key.starts_with(WIRE_PREFIX));
    let Some(blob)=found.next() else{return Ok(SandboxReplica::default())};
    if found.next().is_some()||blob.key!=REPLICA_KEY||blob.data.len()>MAX_WIRE_BYTES {
        return Err("invalid/duplicate sandbox metadata".into());
    }
    let (state,tail)=postcard::take_from_bytes::<Snapshot>(&blob.data).map_err(|e|e.to_string())?;
    if !tail.is_empty(){return Err("trailing sandbox metadata".into())}
    blobs.retain(|b|b.key!=REPLICA_KEY);
    Ok(SandboxReplica(Some(state)))
}
pub(crate) fn validate_wire(replica:&SandboxReplica,mode:Option<&ModeRecord>,ctx:&Context,tick:u64)->Result<(),String>{
    validate_context(mode,ctx)?;
    // Older detached test fixtures intentionally have no E162 runtime lease.
    // They exercise E156 mode encoding, not granting sandbox privileges.
    #[cfg(test)]
    if !real_lease(ctx)&&replica.0.is_none(){return Ok(())}
    if replica.0.is_some()&&!real_lease(ctx){return Err("sandbox privileges outside actual E234 lease".into())}
    replica.validate_for(mode,tick)
}
pub(crate) fn validate_delta(world:&World,next:&SandboxReplica,tick:u64)->Result<(),String>{
    validate_wire(next,world.get_resource::<ModeRecord>(),test_world::for_world(world),tick)?;
    if let (Some(old),Some(new))=(world.get_resource::<SandboxReplica>().and_then(|r|r.0.as_ref()),next.0.as_ref()){
        if new.rights_revision<old.rights_revision || (new.rights_revision==old.rights_revision&&new.guest!=old.guest)
            || old.host_receipt.is_some_and(|a|new.host_receipt.is_none_or(|b|a.seq>b.seq))
            || old.guest_receipt.is_some_and(|a|new.guest_receipt.is_none_or(|b|a.seq>b.seq)){
            return Err("stale sandbox authority delta".into());
        }
    }
    Ok(())
}
pub(crate) fn install_guest_delta(world:&mut World,replica:SandboxReplica){
    if world.contains_resource::<Authority>(){
        if world.get_resource::<SandboxReplica>()!=Some(&replica){world.insert_resource(replica);}
        sync_ledger_policy(world);
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallKind {
    Fresh,
    Loaded,
    Guest,
}
#[derive(Clone, Copy, Debug)]
struct Access {
    leased: bool,
}
impl Access {
    fn actual(world: &World) -> Self {
        Self {
            leased: real_lease(test_world::for_world(world)),
        }
    }
}
fn real_lease(ctx: &Context) -> bool {
    let active = test_world::active();
    active.mode() == TestMode::Sandbox
        && ctx.mode() == TestMode::Sandbox
        && ctx.root().is_some()
        && ctx.data_root().is_some()
        && ctx.root() == active.root()
        && ctx.data_root() == active.data_root()
}
fn is_sandbox_mode(mode: &ModeRecord) -> bool {
    mode.mode() == WorldMode::Sandbox
        && mode.origin() == Origin::Sandbox
        && mode.locks().is_locked()
        && !mode.prospectively_eligible()
}
#[derive(Resource, Clone, Debug)]
struct Binding {
    world_id: WorldId,
    epoch: u64,
    role: Role,
}
fn bound(world: &World, access: Access) -> Option<Binding> {
    let ctx = test_world::for_world(world);
    if !access.leased
        || ctx.mode() != TestMode::Sandbox
        || test_world::official_progress_allowed(world)
    {
        return None;
    }
    let b = world.get_resource::<Binding>()?.clone();
    let rec = world.get_resource::<ModeRecord>()?;
    let role = world.get_resource::<Role>().copied()?;
    if !is_sandbox_mode(rec)
        || b.world_id != rec.id()
        || b.role != role
        || b.epoch != world.get_resource::<SnapshotEpoch>()?.0
    {
        return None;
    }
    if world
        .get_resource::<State<GameState>>()
        .is_none_or(|s| *s.get() != GameState::Playing)
    {
        return None;
    }
    Some(b)
}
/// Only this owner can mint true; Ledger keeps a transient nonserialized
/// copy and never treats infinite money or invalid nominal prices as valid.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BudgetPolicy(bool);
impl BudgetPolicy {
    pub(crate) fn unlimited(self) -> bool {
        self.0
    }
}
pub(crate) fn budget_policy(world: &World) -> BudgetPolicy {
    budget_policy_checked(world, Access::actual(world))
}
fn budget_policy_checked(world: &World, access: Access) -> BudgetPolicy {
    BudgetPolicy(bound(world, access).is_some())
}
pub fn active(world: &World) -> bool {
    bound(world, Access::actual(world)).is_some()
}
/// Optional local shop capability display. Existing host action filtering is
/// authoritative; a stale local button or direct guest packet cannot bypass it.
pub fn local_vehicle_purchase_permitted(world: &World) -> bool {
    if !active(world) || world.get_resource::<Role>() != Some(&Role::Guest) {
        return true;
    }
    world
        .get_resource::<SandboxReplica>()
        .and_then(|r| r.0.as_ref())
        .is_some_and(|s| s.guest.allows(Permission::Vehicle))
}
#[derive(Resource, Default)]
struct Authority {
    last: BTreeMap<PlayerId, u32>,
    last_melt: Option<u64>,
    guest_connected: bool,
}
#[derive(Resource, Clone, Copy, Debug)]
pub struct ResetIntent {
    pub world_id: WorldId,
    pub epoch: u64,
    pub role: Role,
}
#[derive(Resource, Clone, Copy)]
pub struct ResetCapability;
/// Called by central session owner after the actual validated ModeRecord,
/// frozen WorldProfile, existing inventory/research and guest state install.
/// Non-sandbox round is strict no-op except removing previous transient rights.
pub fn install_round(world: &mut World, kind: InstallKind) -> Result<(), String> {
    // Existing detached save/terrain/core fixtures intentionally do not own
    // SandboxPlugin. They must not be changed into E162 sessions merely
    // because they exercise an older isolated ModeRecord.
    if !world.contains_resource::<Authority>() {
        return Ok(());
    }
    let access = Access::actual(world);
    // Test harnesses that use marked E234 fixtures without bootstrapping a
    // real process lease remain explicitly disabled. Dedicated E162 tests
    // call the private checked entry with their genuine fixture context.
    #[cfg(test)]
    if !access.leased {
        clear_round(world);
        return Ok(());
    }
    install_checked(world, kind, access)
}
fn install_checked(world: &mut World, kind: InstallKind, access: Access) -> Result<(), String> {
    // Reset local authority on every genuine round/epoch. Guest receives its
    // authoritative replica before this call, do not overwrite that snapshot.
    world.remove_resource::<Binding>();
    world.remove_resource::<ResetIntent>();
    world.remove_resource::<ResetCapability>();
    world.insert_resource(Authority::default());
    world.insert_resource(LocalQueue::default());
    if let Some(mut l) = world.get_resource_mut::<Ledger>() {
        l.set_sandbox_policy(BudgetPolicy(false));
    }
    let Some(mode) = world
        .get_resource::<ModeRecord>()
        .cloned()
        .filter(is_sandbox_mode)
    else {
        world.insert_resource(SandboxReplica::default());
        if let Some(mut l) = world.get_resource_mut::<Ledger>() {
            l.set_sandbox_policy(BudgetPolicy(false));
        }
        return Ok(());
    };
    let ctx = test_world::for_world(world);
    if !access.leased
        || ctx.mode() != TestMode::Sandbox
        || test_world::official_progress_allowed(world)
    {
        return Err("sandbox mode without actual leased E234 context".into());
    }
    let rules = session::mode::active_rules(world).ok_or("missing actual sandbox frozen rules")?;
    mode.encode_for_snapshot(rules, ctx)?;
    let role = world
        .get_resource::<Role>()
        .copied()
        .ok_or("sandbox role missing")?;
    if (kind == InstallKind::Guest) != (role == Role::Guest) {
        return Err("sandbox install role mismatch".into());
    }
    let epoch = world.resource::<SnapshotEpoch>().0;
    let tick = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("sandbox requires volume")?
        .simulation_tick;
    if kind == InstallKind::Guest {
        world
            .get_resource::<SandboxReplica>()
            .ok_or("missing sandbox host replica")?
            .validate_for(Some(&mode), tick)?;
    } else {
        // Prepare real typed owner states before any writes. These are
        // explicitly unlocked in sandbox, not fake purchase events or refunds.
        let values = world.resource::<Balancing>().clone();
        let mut inventory = world.resource::<Inventory>().clone();
        inventory.tools.extend(values.werkzeuge.keys().cloned());
        inventory
            .tools
            .extend(crate::ui::ice_scanner::KEYS.into_iter().map(str::to_owned));
        let mut jetpacks = world.resource::<Jetpacks>().clone();
        jetpacks.unlocked = true;
        for player in world.resource::<Players>().0.iter().filter(|p| p.connected) {
            jetpacks.player_mut(player.id, &values.jetpack);
        }
        jetpacks.validate(&values.jetpack)?;
        let research = world
            .get_resource::<FrozenCampaignProfile>()
            .map(|f| {
                let config = f.settings();
                let state = match world.get_resource::<ResearchState>() {
                    Some(existing) if kind==InstallKind::Loaded => ResearchState::restore(config,existing.snapshot())?,
                    _=>ResearchState::from_frozen(config)?,
                };
                let mut snapshot = state.snapshot();
                for node in all_nodes() {
                    snapshot.levels[node.track.index()] =
                        snapshot.levels[node.track.index()].max(node.level);
                }
                ResearchState::restore(config, snapshot)
            })
            .transpose()?;
        world.insert_resource(inventory);
        world.insert_resource(jetpacks);
        if let Some(research) = research {
            world.insert_resource(research);
        }
        world.insert_resource(SandboxReplica(Some(Snapshot::new(mode.id()))));
    }
    world.insert_resource(Binding {
        world_id: mode.id(),
        epoch,
        role,
    });
    // Host reset always creates a fresh transport and invite, never an
    // implicit world-ID replacement on an existing guest connection.
    if matches!(role,Role::Solo|Role::Host) {world.insert_resource(ResetCapability);}
    if let Some(mut l) = world.get_resource_mut::<Ledger>() {
        l.set_sandbox_policy(BudgetPolicy(true));
    }
    Ok(())
}
pub fn clear_round(world: &mut World) {
    if !world.contains_resource::<Authority>() {return;}
    world.remove_resource::<Binding>();
    world.remove_resource::<ResetIntent>();
    world.remove_resource::<ResetCapability>();
    world.insert_resource(Authority::default());
    world.insert_resource(LocalQueue::default());
    world.insert_resource(SandboxReplica::default());
    if let Some(mut l) = world.get_resource_mut::<Ledger>() {
        l.set_sandbox_policy(BudgetPolicy(false));
    }
}
pub fn forget_guest(world: &mut World) {
    if let Some(mut a) = world.get_resource_mut::<Authority>() {
        a.last.remove(&PlayerId::GUEST);
        a.guest_connected = false;
    }
    if let Some(mut r) = world.get_resource_mut::<SandboxReplica>()
        && let Some(s) = r.0.as_mut()
    {
        if s.guest != GuestRights::default() {
            if let Some(next) = s.rights_revision.checked_add(1) {
                s.rights_revision = next;
            }
            s.guest = GuestRights::default();
        }
        s.guest_receipt = None;
    }
}
/// Apply on normal host input/Fix path and guest receipt replacement. Only
/// write when policy changes; transient field never affects serialized bytes.
pub fn sync_ledger_policy(world: &mut World) {
    let policy = budget_policy(world);
    if world
        .get_resource::<Ledger>()
        .is_some_and(|l| l.sandbox_unlimited() != policy.unlimited())
    {
        world.resource_mut::<Ledger>().set_sandbox_policy(policy);
    }
}

#[derive(Resource, Default)]
struct LocalQueue(Vec<Command>);
pub fn command(world: &World, request: Request) -> Result<Command, String> {
    let b = bound(world, Access::actual(world)).ok_or("not an active marked sandbox")?;
    let status = world
        .get_resource::<NetStatus>()
        .ok_or("network state unavailable")?;
    if world
        .get_resource::<NetRequests>()
        .is_none_or(|r| !r.0.is_empty())
        || !match b.role {
            Role::Solo => *status == NetStatus::Offline,
            Role::Host => matches!(status, NetStatus::Waiting | NetStatus::Connected),
            Role::Guest => *status == NetStatus::Connected,
        }
    {
        return Err("sandbox role/connection not ready".into());
    }
    let snapshot = world
        .resource::<SandboxReplica>()
        .0
        .as_ref()
        .ok_or("sandbox authority unavailable")?;
    if snapshot.world_id != b.world_id {
        return Err("sandbox state identity mismatch".into());
    }
    if b.role == Role::Guest
        && request
            .permission()
            .is_none_or(|p| !snapshot.guest.allows(p))
    {
        return Err("guest sandbox permission not granted".into());
    }
    Ok(Command {
        world_id: b.world_id,
        rights_revision: snapshot.rights_revision,
        request,
    })
}
pub fn queue_local(world: &mut World, command: Command) -> Result<(), String> {
    let fresh = crate::game::sandbox::command(world, command.request)?;
    if fresh != command {
        return Err("sandbox request no longer current".into());
    }
    if world.resource::<Role>() == &Role::Solo
        && world.get_resource::<InputMode>() == Some(&InputMode::Menu)
    {
        let mut q = world.resource_mut::<LocalQueue>();
        if q.0.len() >= 8 {
            return Err("sandbox local input queue full".into());
        }
        q.0.push(command);
    } else {
        world
            .resource_mut::<session::Outbox>()
            .push(ActionKind::Sandbox { command });
    }
    Ok(())
}
fn flush_local(world: &mut World) {
    if world.get_resource::<Role>() != Some(&Role::Solo)
        || world.get_resource::<InputMode>() == Some(&InputMode::Menu)
    {
        return;
    }
    let queued = std::mem::take(&mut world.resource_mut::<LocalQueue>().0);
    for cmd in queued {
        if command(world, cmd.request).is_ok_and(|c| c == cmd) {
            world
                .resource_mut::<session::Outbox>()
                .push(ActionKind::Sandbox { command: cmd });
        }
    }
}
fn valid_authority(world: &World, a: Access) -> Option<Binding> {
    let b = bound(world, a)?;
    if b.role == Role::Guest
        || world.get_resource::<LocalPlayer>()?.0 != PlayerId::HOST
        || world
            .get_resource::<NetRequests>()
            .is_none_or(|r| !r.0.is_empty())
    {
        return None;
    }
    let status = world.get_resource::<NetStatus>()?;
    let permitted = match b.role {
        Role::Solo => {
            *status == NetStatus::Offline
                && world.get_resource::<InputMode>() != Some(&InputMode::Menu)
        }
        Role::Host => matches!(status, NetStatus::Connected | NetStatus::Waiting),
        Role::Guest => false,
    };
    permitted.then_some(b)
}
fn safe_target(
    world: &World,
    actor: PlayerId,
    dir: DVec3,
    clearance: f64,
) -> Result<DVec3, Rejection> {
    let grid = world.resource::<PlanetGrid>();
    let ice = world.resource::<IceWorld>();
    let volume = ice.volume().ok_or(Rejection::InvalidTarget)?;
    let dir = dir
        .try_normalize()
        .filter(|d| d.is_finite())
        .ok_or(Rejection::InvalidTarget)?;
    let values = world.resource::<Balancing>();
    if world
        .resource::<HomeBase>()
        .reserves_surface(dir, clearance)
    {
        return Err(Rejection::Obstructed);
    }
    let sample = VolumeContact::new(grid, Some(ice))
        .ok_or(Rejection::InvalidTarget)?
        .sample(dir)
        .ok_or(Rejection::InvalidTarget)?;
    if sample
        .water_radius_m
        .is_some_and(|wet| wet - sample.terrain_radius_m > 0.04)
    {
        return Err(Rejection::Obstructed);
    }
    let terrain = DepthSurface::new(grid, volume);
    let pos = dir
        * support_radius(&terrain, dir, values.homebase.collision_radius_m)
            .map_err(|_| Rejection::Obstructed)?;
    let r = grid.radius();
    let near = |p: DVec3, margin: f64| {
        p.try_normalize()
            .is_none_or(|p| surface_distance(p, dir, r) < margin)
    };
    if world
        .resource::<Fleet>()
        .all
        .values()
        .any(|v| near(v.pos, v.kind.hull_radius_m() + clearance))
        || world
            .resource::<Buildings>()
            .all
            .values()
            .any(|b| near(b.pos, 6. + clearance))
        || world
            .resource::<Robots>()
            .all
            .values()
            .any(|b| near(b.pos, 6. + clearance))
        || world
            .resource::<Players>()
            .0
            .iter()
            .any(|p| p.id != actor && p.connected && p.pose.pos.distance(pos) < clearance)
    {
        return Err(Rejection::Obstructed);
    }
    Ok(pos)
}
fn teleport(world: &mut World, actor: PlayerId, field: HexId) -> Result<(), Rejection> {
    let p = world
        .resource::<Players>()
        .get(actor)
        .filter(|p| p.connected)
        .ok_or(Rejection::NotPermitted)?;
    if p.vehicle.is_some() {
        return Err(Rejection::Obstructed);
    }
    let grid = world.resource::<PlanetGrid>();
    if field.0 as usize >= grid.len() {
        return Err(Rejection::InvalidTarget);
    }
    let dir = grid.center(field);
    let pos = safe_target(world, actor, dir, 2.)?;
    let pose = PlayerPose {
        pos,
        look: dir.any_orthonormal_vector(),
    };
    let mut players = world.resource_mut::<Players>();
    let p = players.get_mut(actor).ok_or(Rejection::NotPermitted)?;
    p.pose = pose;
    p.motion.reset();
    p.using_tool = false;
    p.aim = pose.look;
    p.aim_from = pos;
    world.resource_mut::<WalkInputs>().remove(actor);
    world.resource_mut::<Jetpacks>().stop_player(actor);
    if world.resource::<LocalPlayer>().0 == actor {
        let epoch = world.resource::<SnapshotEpoch>().0;
        if let Some(mut local) = world.get_resource_mut::<LocalBody>() {
            local.review_snap(pose, epoch);
        }
        if let Some(mut camera) = world.get_resource_mut::<CameraMode>() {
            *camera = CameraMode::Walk;
        }
    }
    Ok(())
}
fn queue_melt(world: &mut World, actor: PlayerId, size: SampleSize) -> Result<(), Rejection> {
    let p = world
        .resource::<Players>()
        .get(actor)
        .filter(|p| p.connected && p.vehicle.is_none())
        .ok_or(Rejection::Obstructed)?;
    let grid = world.resource::<PlanetGrid>();
    let center = travel(
        p.pose.pos.try_normalize().ok_or(Rejection::InvalidTarget)?,
        p.pose.look,
        2.5,
        grid.radius(),
    );
    let radius = size.radius_m();
    // Reject near station, other players and occupied terrain. Environmental
    // test pulses never target another player, vehicle or building.
    safe_target(world, actor, center, radius + 2.)?;
    let area = std::f64::consts::PI * radius * radius;
    let profile = &world
        .resource::<IceWorld>()
        .volume()
        .ok_or(Rejection::InvalidTarget)?
        .profile;
    // Existing frozen fictional environmental thermal offer. One local
    // breath-profile test area; no arbitrary heat numbers, projectile
    // behavior, damage or extra money path.
    let hit = thermal::hand_profile(profile, "atem")
        .and_then(|p| p.for_area(area))
        .map_err(|_| Rejection::InvalidTarget)?;
    world.resource_mut::<TickHits>().0.push(SurfaceHit {
        cause: Cause::Dev,
        shape: HitShape::Disc {
            center,
            radius_m: radius,
        },
        max_area_m2: Some(area),
        thermal: Some(hit),
    });
    Ok(())
}
fn run_request(
    world: &mut World,
    b: &Binding,
    a: &mut Authority,
    s: &mut Snapshot,
    order: OrderId,
    request: Request,
    tick: u64,
    replacement: &mut Option<Action>,
    teleported: &mut BTreeSet<PlayerId>,
) -> Result<ReceiptKind, Rejection> {
    match request {
        Request::PermitGuest {
            permission,
            allowed,
        } => {
            if order.player != PlayerId::HOST {
                return Err(Rejection::NotPermitted);
            }
            if allowed
                && !world
                    .resource::<Players>()
                    .get(PlayerId::GUEST)
                    .is_some_and(|p| p.connected)
            {
                return Err(Rejection::NotPermitted);
            }
            if s.guest.allows(permission) != allowed {
                s.rights_revision = s.rights_revision.checked_add(1).ok_or(Rejection::Limit)?;
                s.guest.set(permission, allowed);
            }
            Ok(ReceiptKind::Permissions)
        }
        Request::PlaceVehicle { kind } => {
            if world.resource::<Fleet>().all.len() >= VEHICLE_LIMIT {
                return Err(Rejection::Limit);
            }
            let p = world
                .resource::<Players>()
                .get(order.player)
                .filter(|p| p.connected && p.vehicle.is_none())
                .ok_or(Rejection::Obstructed)?;
            // Actual standard vehicle owner performs free parking, contact,
            // fleet id and zero-debit order. Retain the original authenticated
            // Action actor/sequence; no fresh synthetic order or duplicate.
            *replacement = Some(Action {
                player: order.player,
                seq: order.seq,
                kind: ActionKind::Buy {
                    item: ItemKey {
                        category: Category::Fahrzeug,
                        key: kind.key().to_owned(),
                    },
                    at: p.pose.pos,
                },
            });
            Ok(ReceiptKind::VehicleQueued)
        }
        Request::Teleport { field } => {
            teleport(world, order.player, field)?;
            teleported.insert(order.player);
            Ok(ReceiptKind::Teleport)
        }
        Request::Weather { choice } => {
            if world.get_resource::<FrozenCampaignProfile>().is_none() {
                return Err(Rejection::Unsupported);
            }
            let record = if let Some(preset) = choice.preset() {
                let anchor = world
                    .resource::<Players>()
                    .get(order.player)
                    .and_then(|p| p.pose.pos.try_normalize())
                    .filter(|p| p.is_finite())
                    .ok_or(Rejection::InvalidTarget)?;
                let start = tick.checked_add(1).ok_or(Rejection::Limit)?;
                let end = start
                    .checked_add(u64::from(MAX_WEATHER_SECONDS) * (session::TICK_HZ as u64))
                    .ok_or(Rejection::Limit)?;
                let r = WeatherRecord {
                    preset,
                    anchor,
                    start_tick: start,
                    end_tick: end,
                };
                let volume = world
                    .resource::<IceWorld>()
                    .volume()
                    .ok_or(Rejection::InvalidTarget)?;
                WeatherField::sandbox_override(&volume.profile, anchor, start, preset)
                    .map_err(|_| Rejection::Unsupported)?;
                Some(r)
            } else {
                None
            };
            s.weather = record;
            #[cfg(any(test, all(debug_assertions, feature = "dev-tools")))]
            world.remove_resource::<crate::planet::weather::developer::Override>();
            Ok(ReceiptKind::Weather)
        }
        Request::Daylight { phase } => {
            let f = world
                .get_resource::<FrozenCampaignProfile>()
                .ok_or(Rejection::Unsupported)?;
            let home = world.resource::<HomeBase>();
            let record = phase.map(|phase| DayRecord {
                phase,
                tick: tick.saturating_add(1),
            });
            if let Some(r) = record {
                crate::planet::daylight::sandbox_day_settings(
                    &f.settings().tag_nacht,
                    home.anchor,
                    r.tick,
                    r.phase.phase(),
                )
                .map_err(|_| Rejection::Unsupported)?;
            }
            s.daylight = record;
            Ok(ReceiptKind::Daylight)
        }
        Request::Melt { size } => {
            if a.last_melt
                .is_some_and(|last| tick.saturating_sub(last) < MELT_COOLDOWN_TICKS)
            {
                return Err(Rejection::Busy);
            }
            queue_melt(world, order.player, size)?;
            a.last_melt = Some(tick);
            Ok(ReceiptKind::MeltQueued)
        }
        Request::Reset => {
            if order.player != PlayerId::HOST || !world.contains_resource::<ResetCapability>() {
                return Err(Rejection::Unsupported);
            }
            if world.contains_resource::<ResetIntent>() {
                return Err(Rejection::Busy);
            }
            world.insert_resource(ResetIntent {
                world_id: b.world_id,
                epoch: b.epoch,
                role: b.role,
            });
            Ok(ReceiptKind::ResetQueued)
        }
    }
}
pub fn prepare_actions(world: &mut World) {
    let access = Access::actual(world);
    prepare_checked(world, access);
}
fn prepare_checked(world: &mut World, access: Access) {
    let policy = budget_policy_checked(world, access);
    if world
        .get_resource::<Ledger>()
        .is_some_and(|l| l.sandbox_unlimited() != policy.unlimited())
    {
        world.resource_mut::<Ledger>().set_sandbox_policy(policy);
    }
    let Some(b) = valid_authority(world, access) else {
        if let Some(mut actions) = world.get_resource_mut::<TickActions>() {
            actions
                .0
                .retain(|a| !matches!(a.kind, ActionKind::Sandbox { .. }));
        }
        return;
    };
    let tick = world
        .resource::<IceWorld>()
        .volume()
        .map_or(0, |v| v.simulation_tick);
    let connected = world
        .resource::<Players>()
        .get(PlayerId::GUEST)
        .is_some_and(|p| p.connected);
    let previously = world.resource::<Authority>().guest_connected;
    if previously && !connected {
        forget_guest(world);
    }
    world.resource_mut::<Authority>().guest_connected = connected;
    let mut source = std::mem::take(&mut world.resource_mut::<TickActions>().0);
    let mut keep = Vec::with_capacity(source.len());
    let mut teleported = BTreeSet::new();
    let Some(mut snap) = world.resource::<SandboxReplica>().0.clone() else {
        // Fail closed on missing authenticated sandbox state, never apply
        // arbitrary guest/admin operations from a normal input queue.
        source.retain(|a| !matches!(a.kind, ActionKind::Sandbox { .. }));
        world.resource_mut::<TickActions>().0 = source;
        return;
    };
    if snap.validate(b.world_id, tick).is_err() {
        clear_round(world);
        return;
    }
    let initial = snap.clone();
    world.resource_scope(|w,mut auth:Mut<Authority>|{
        for action in source{
            let ActionKind::Sandbox{command}=action.kind else{
                // Host can explicitly forbid new guest vehicle placement;
                // ordinary shop buys cannot silently bypass this right.
                if action.player==PlayerId::GUEST&&matches!(&action.kind,ActionKind::Buy{item,..} if item.category==Category::Fahrzeug)
                    &&!snap.guest.allows(Permission::Vehicle){
                    if let Some(mut feedback)=w.get_resource_mut::<crate::shop::PurchaseFeedback>(){
                        feedback.record(&action,&Err::<(),_>("Sandbox host has not permitted guest vehicle placement"));
                    }
                }else{keep.push(action);}
                continue
            };
            let order=action.order();
            if !matches!(order.player,PlayerId::HOST|PlayerId::GUEST)||order.seq==0
                ||!w.resource::<Players>().get(order.player).is_some_and(|p|p.connected){continue}
            if auth.last.get(&order.player).is_some_and(|s|*s>=order.seq){continue}
            auth.last.insert(order.player,order.seq);
            let mut replacement=None;
            let result=if command.world_id!=b.world_id||command.rights_revision!=snap.rights_revision{
                Err(Rejection::Stale)
            }else if order.player==PlayerId::GUEST&&command.request.permission().is_none_or(|p|!snap.guest.allows(p)){
                Err(Rejection::NotPermitted)
            }else{
                run_request(w,&b,&mut auth,&mut snap,order,command.request,tick,&mut replacement,&mut teleported)
            };
            if let Some(replacement)=replacement{keep.push(replacement);}
            snap.record(order,tick,result);
        }
    });
    if !teleported.is_empty() {
        keep.retain(|a| {
            !(teleported.contains(&a.player)
                && matches!(
                    a.kind,
                    ActionKind::Walk(_)
                        | ActionKind::Jump
                        | ActionKind::JetpackHeld(_)
                        | ActionKind::UseTool { .. }
                        | ActionKind::Pose(_)
                ))
        });
    }
    if snap != initial {
        world.insert_resource(SandboxReplica(Some(snap)));
    }
    world.resource_mut::<TickActions>().0 = keep;
}
/// Reading effective shared state for genuine weather/daylight **consumers**
/// also revalidates the actual process lease and mode. Never trust a mere
/// rendering preference, stale Resource, or guest-local test toggle.
#[derive(SystemParam)]
pub(crate) struct Gate<'w> {
    binding: Option<Res<'w, Binding>>,
    context: Option<Res<'w, Context>>,
    record: Option<Res<'w, ModeRecord>>,
    replica: Option<Res<'w, SandboxReplica>>,
    role: Option<Res<'w, Role>>,
    epoch: Option<Res<'w, SnapshotEpoch>>,
}
impl Gate<'_> {
    pub fn snapshot(&self, round: &VolumeRound) -> Option<&Snapshot> {
        let ctx = self.context.as_deref()?;
        if !real_lease(ctx) {
            return None;
        }
        let b = self.binding.as_deref()?;
        let record = self.record.as_deref()?;
        if !is_sandbox_mode(record)
            || record.id() != b.world_id
            || Some(b.role) != self.role.as_deref().copied()
            || b.epoch != self.epoch.as_deref()?.0
        {
            return None;
        }
        let s = self.replica.as_deref()?.0.as_ref()?;
        s.validate(b.world_id, round.simulation_tick).ok()?;
        Some(s)
    }
    pub fn weather(&self, round: &VolumeRound) -> Option<WeatherRecord> {
        self.snapshot(round)?
            .weather
            .filter(|r| r.active(round.simulation_tick))
    }
    pub fn day(&self, round: &VolumeRound) -> Option<DayRecord> {
        self.snapshot(round)?
            .daylight
            .filter(|r| r.tick <= round.simulation_tick)
    }
}
/// After guest receives both actual player pose and sandbox receipt for
/// own teleport, existing predicted local body may snap to that real pose.
/// Never derive teleport coordinates from the transient receipt itself.
#[derive(Resource, Default)]
struct GuestSnap {
    scope: Option<(WorldId, u64)>,
    floor: u32,
}
fn guest_local_pose(world: &mut World) {
    let Some(b) = bound(world, Access::actual(world)).filter(|b| b.role == Role::Guest) else {
        return;
    };
    let scope = (b.world_id, b.epoch);
    let actor = world.resource::<LocalPlayer>().0;
    let record = world
        .resource::<SandboxReplica>()
        .0
        .as_ref()
        .and_then(|s| s.receipt(actor));
    let mut local = world.resource_mut::<GuestSnap>();
    if local.scope != Some(scope) {
        local.scope = Some(scope);
        local.floor = record.map_or(0, |r| r.seq);
        return;
    }
    let Some(receipt) = record.filter(|r| r.seq > local.floor) else {
        return;
    };
    local.floor = receipt.seq;
    if receipt.kind != Ok(ReceiptKind::Teleport) {
        return;
    }
    let Some(pose) = world.resource::<Players>().get(actor).map(|p| p.pose) else {
        return;
    };
    if let Some(mut local) = world.get_resource_mut::<LocalBody>() {
        local.review_snap(pose, b.epoch);
    }
    if let Some(mut camera) = world.get_resource_mut::<CameraMode>() {
        *camera = CameraMode::Walk;
    }
}
pub struct SandboxPlugin;
impl Plugin for SandboxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SandboxReplica>()
            .init_resource::<Authority>()
            .init_resource::<GuestSnap>()
            .init_resource::<LocalQueue>()
            .add_systems(
                FixedUpdate,
                flush_local
                    .before(session::begin_tick)
                    .in_set(SimSet::Input),
            )
            .add_systems(
                FixedUpdate,
                prepare_actions
                    .after(SimSet::Input)
                    .before(SimSet::Movement)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(Update, (sync_ledger_policy, guest_local_pose).chain());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::strata::WorldSeed,
        economy::ledger::BuyError,
        save::presets::{self, PresetKind},
        session::{LocalRoundPlan, SessionPlugin},
        vehicles::fleet::FleetPlugin,
    };
    const TEST: Access = Access { leased: true };
    fn fixture(
        role: Role,
        kind: PresetKind,
    ) -> (crate::test_world::fixture::Fixture, App, Vec<u8>) {
        fixture_seed(role,kind,162)
    }
    fn fixture_seed(
        role:Role,
        kind:PresetKind,
        seed:u64,
    )->(crate::test_world::fixture::Fixture,App,Vec<u8>){
        let f = crate::test_world::fixture::Fixture::new(TestMode::Sandbox);
        let ctx = f.context();
        let mut a = App::new();
        a.add_plugins((
            MinimalPlugins,
            bevy::state::app::StatesPlugin,
            SessionPlugin,
            FleetPlugin,
        ))
        .insert_resource(ctx.clone())
        .replicate::<Ledger>("konto")
        .replicate::<Inventory>("bestand")
        .replicate::<Buildings>("bauten")
        .replicate::<Robots>("roboter")
        .init_resource::<SandboxReplica>()
        .init_resource::<NetRequests>()
        .insert_resource(if role == Role::Host {
            NetStatus::Connected
        } else {
            NetStatus::Offline
        })
        .insert_resource(InputMode::Play)
        .init_resource::<crate::input::Toasts>()
        .init_resource::<crate::shop::PurchaseFeedback>()
        .init_resource::<CameraMode>()
        .init_resource::<LocalBody>();
        let frozen = presets::build(kind, WorldSeed(seed)).unwrap().freeze();
        LocalRoundPlan::prepare_mode(frozen, WorldMode::Sandbox, &ctx)
            .unwrap()
            .install(a.world_mut(), role)
            .unwrap();
        a.world_mut().run_schedule(StateTransition);
        let spawn = crate::game::home_base::spawn_for(a.world(), PlayerId::HOST);
        a.world_mut()
            .resource_mut::<Players>()
            .join(PlayerId::HOST, spawn);
        if role == Role::Host {
            let opposite = -spawn.pos.normalize();
            let radius = a.world().resource::<PlanetGrid>().radius();
            a.world_mut().resource_mut::<Players>().join(
                PlayerId::GUEST,
                PlayerPose {
                    pos: opposite * radius,
                    look: opposite.any_orthonormal_vector(),
                },
            );
        }
        let bytes = postcard::to_stdvec(a.world().resource::<Ledger>()).unwrap();
        install_checked(a.world_mut(), InstallKind::Fresh, TEST).unwrap();
        (f, a, bytes)
    }
    fn issue(w: &mut World, id: PlayerId, seq: u32, request: Request) -> Receipt {
        let r = w.resource::<SandboxReplica>().0.as_ref().unwrap();
        let cmd = Command {
            world_id: r.world_id,
            rights_revision: r.rights_revision,
            request,
        };
        w.resource_mut::<TickActions>().0 = vec![Action {
            player: id,
            seq,
            kind: ActionKind::Sandbox { command: cmd },
        }];
        prepare_checked(w, TEST);
        w.resource::<SandboxReplica>()
            .0
            .as_ref()
            .unwrap()
            .receipt(id)
            .unwrap()
    }
    fn suitable(w: &World, id: PlayerId) -> HexId {
        w.resource::<PlanetGrid>()
            .ids()
            .find(|&h| safe_target(w, id, w.resource::<PlanetGrid>().center(h), 2.).is_ok())
            .expect("real safe field")
    }
    #[test]
    fn e162_same_seed_actual_campaign_discards_sandbox_rights_budget_and_unlocks(){
        // Same seed does NOT grant identity, achievements or sandbox rights.
        // Transition in the actual game ECS, no access/write to normal saves.
        let (_f,mut a,_)=fixture_seed(Role::Host,PresetKind::TinyWorld,42);
        let w=a.world_mut();
        let sandbox_id=w.resource::<ModeRecord>().id();
        assert_eq!(issue(w,PlayerId::HOST,1,Request::PermitGuest{permission:Permission::Vehicle,allowed:true}).kind,Ok(ReceiptKind::Permissions));
        assert!(w.resource::<Ledger>().sandbox_unlimited());
        assert!(w.resource::<Jetpacks>().unlocked);
        let prior=w.resource::<SandboxReplica>().clone();
        assert!(prior.0.as_ref().unwrap().guest.allows(Permission::Vehicle));
        // The real campaign E199 preflight requires the persisted gas registry.
        // Keep the actual registry/placement gate; this fixture previously only
        // created tiny sandbox worlds without expedition or gas reservations.
        let ctx=Context::default();
        a.insert_resource(ctx.clone())
            .replicate::<crate::supply::gas::GasNetwork>("gas");
        let w=a.world_mut();
        let plan=LocalRoundPlan::prepare_standard_mode(42,WorldMode::Campaign,&ctx).unwrap();
        plan.install(w,Role::Solo).unwrap();
        w.run_schedule(StateTransition);
        w.insert_resource(NetStatus::Offline);
        let normal=w.resource::<ModeRecord>().clone();
        assert_eq!(w.resource::<RoundInfo>().seed,42);
        assert_ne!(normal.id(),sandbox_id);
        assert_eq!(normal.mode(),WorldMode::Campaign);
        assert_eq!(normal.origin(),Origin::OfficialCampaign);
        assert!(normal.prospectively_eligible());
        assert!(test_world::official_progress_allowed(w));
        assert!(!w.resource::<Ledger>().sandbox_unlimited());
        assert!(!w.resource::<Jetpacks>().unlocked);
        assert!(!all_nodes().all(|n|w.resource::<ResearchState>().owns(n)));
        assert!(w.resource::<SandboxReplica>().0.is_none());
        assert!(!w.contains_resource::<ResetCapability>());
        assert!(!active(w));
        assert!(!crate::menu::sandbox::available(w));
        assert!(command(w,Request::Reset).is_err());
        assert!(prior.validate_for(Some(&normal),0).is_err());
        let mut blobs=Vec::new();
        assert!(append_host(w,&mut blobs,0).unwrap().is_none()&&blobs.is_empty());
        w.resource_mut::<Ledger>().money=0.;
        let order=OrderId{player:PlayerId::HOST,seq:1};
        assert_eq!(w.resource_mut::<Ledger>().buy(order,100.),Err(BuyError::NotEnoughMoney));
        crate::shop::assert_e162_shop_copy(w,false,false);
    }
    #[test]
    fn e162_actual_sandbox_catalogue_free_and_guest_permission_both_locales(){
        let (_f,mut a,_)=fixture(Role::Host,PresetKind::TinyWorld);
        let w=a.world_mut();
        let initial=w.resource::<SandboxReplica>().clone();
        assert_eq!(issue(w,PlayerId::HOST,1,Request::PermitGuest{permission:Permission::Vehicle,allowed:true}).kind,Ok(ReceiptKind::Permissions));
        let granted=w.resource::<SandboxReplica>().clone();
        // Install the genuine host-produced state for the local guest view.
        // No forged right or fake balance policy is introduced to the shop.
        w.insert_resource(Role::Guest);
        w.insert_resource(LocalPlayer(PlayerId::GUEST));
        w.insert_resource(initial);
        install_checked(w,InstallKind::Guest,TEST).unwrap();
        w.resource_mut::<Ledger>().money=0.;
        crate::shop::assert_e162_shop_copy(w,true,false);
        w.insert_resource(granted);
        crate::shop::assert_e162_shop_copy(w,true,true);
        // Same actual catalogue and zero wallet; leaving sandbox immediately
        // restores normal payable prices and insufficient-funds affordance.
        clear_round(w);
        crate::shop::assert_e162_shop_copy(w,false,false);
    }
    #[test]
    fn e162_optional_wire_codec_actual_mode_identity_no_normal_bytes(){
        let (_f,mut a,_)=fixture(Role::Host,PresetKind::TinyWorld);
        let w=a.world_mut();
        let seed=w.resource::<RoundInfo>().seed;
        let mode=w.resource::<ModeRecord>().clone();
        let snap=w.resource::<SandboxReplica>().0.clone().unwrap();
        let mut ordinary=vec![StateBlob{key:"konto".into(),data:vec![1,2]}];
        let before=ordinary.clone();
        append_wire(None,&mut ordinary).unwrap();
        assert_eq!(ordinary,before);
        append_wire(Some(&snap),&mut ordinary).unwrap();
        let forged=ordinary.last().unwrap().clone();
        assert!(append_wire(Some(&snap),&mut ordinary).is_err());
        let verified=take_wire(&mut ordinary).unwrap();
        assert_eq!(ordinary,before);
        assert_eq!(verified.0.as_ref(),Some(&snap));
        verified.validate_for(Some(&mode),0).unwrap();
        assert!(verified.validate_for(None,0).is_err());
        assert!(SandboxReplica::default().validate_for(Some(&mode),0).is_err());
        let mut duplicate=vec![forged.clone(),forged.clone()];
        assert!(take_wire(&mut duplicate).is_err());
        let mut trailing=vec![forged.clone()];trailing[0].data.push(0);
        assert!(take_wire(&mut trailing).is_err());
        let mut unknown=vec![forged];unknown[0].key="__sandbox_v2".into();
        assert!(take_wire(&mut unknown).is_err());
        let next=mode.reset(session::mode::active_rules(w).unwrap(),test_world::for_world(w)).unwrap();
        assert_ne!(next.id(),mode.id());assert_eq!(next.parent(),Some(mode.id()));
        assert_eq!(next.lineage_root(),mode.lineage_root());assert!(!next.prospectively_eligible());
        assert!(verified.validate_for(Some(&next),0).is_err());
        assert_eq!(w.resource::<RoundInfo>().seed,seed);
        assert!(w.contains_resource::<ResetCapability>(),"host reset uses a new invitation, not an in-place guest swap");
        forget_guest(w);
        assert_eq!(w.resource::<SandboxReplica>().0.as_ref().unwrap().guest,GuestRights::default());
    }
    #[test]
    fn e162_actual_marked_mode_zero_debit_once_and_normal_ledger_bytes_unchanged() {
        let (_f, mut a, before) = fixture(Role::Solo, PresetKind::TinyWorld);
        let w = a.world_mut();
        let current = postcard::to_stdvec(w.resource::<Ledger>()).unwrap();
        assert_eq!(
            current, before,
            "sandbox budget policy must not add wire/save bytes or fake money"
        );
        assert!(w.resource::<Ledger>().sandbox_unlimited());
        assert!(!w.resource::<ModeRecord>().prospectively_eligible());
        assert!(!test_world::official_progress_allowed(w));
        let inventory = w.resource::<Inventory>();
        assert!(
            w.resource::<Balancing>()
                .werkzeuge
                .keys()
                .all(|k| inventory.tools.contains(k))
        );
        assert_eq!(crate::ui::ice_scanner::level(inventory), 5);
        assert!(w.resource::<Jetpacks>().unlocked);
        assert!(all_nodes().all(|n| w.resource::<ResearchState>().owns(n)));
        let o = OrderId {
            player: PlayerId::HOST,
            seq: 123,
        };
        let m = w.resource::<Ledger>().money;
        assert!(w.resource_mut::<Ledger>().buy(o, 1_000_000_000.).is_ok());
        assert_eq!(w.resource::<Ledger>().money, m);
        assert_eq!(
            w.resource_mut::<Ledger>().buy(o, 1.),
            Err(BuyError::Duplicate)
        );
        for p in [f64::INFINITY, f64::NAN, -1.] {
            assert_eq!(
                w.resource_mut::<Ledger>().buy(
                    OrderId {
                        player: PlayerId::HOST,
                        seq: 124
                    },
                    p
                ),
                Err(BuyError::InvalidPrice)
            );
        }
        let encoded = postcard::to_stdvec(w.resource::<Ledger>()).unwrap();
        let saved: Ledger = postcard::from_bytes(&encoded).unwrap();
        assert!(!saved.sandbox_unlimited());
        assert_eq!(encoded, before);
        clear_round(w);
        assert!(!w.resource::<Ledger>().sandbox_unlimited());
        assert_eq!(
            w.resource_mut::<Ledger>().buy(
                OrderId {
                    player: PlayerId::HOST,
                    seq: 125
                },
                1e9
            ),
            Err(BuyError::NotEnoughMoney)
        );
        assert!(w.resource::<SandboxReplica>().0.is_none());
        assert!(
            !active(w),
            "normal process without a lease cannot access sandbox even in fixture"
        );
    }
    #[test]
    fn e162_real_host_guest_permission_teleport_and_actual_vehicle_buy() {
        let (_f, mut a, _) = fixture(Role::Host, PresetKind::TinyWorld);
        let w = a.world_mut();
        let target = suitable(w, PlayerId::GUEST);
        let old = w.resource::<Players>().get(PlayerId::GUEST).unwrap().pose;
        let denied = issue(w, PlayerId::GUEST, 1, Request::Teleport { field: target });
        assert_eq!(denied.kind, Err(Rejection::NotPermitted));
        assert_eq!(
            w.resource::<Players>().get(PlayerId::GUEST).unwrap().pose,
            old
        );
        let grant = issue(
            w,
            PlayerId::HOST,
            1,
            Request::PermitGuest {
                permission: Permission::Teleport,
                allowed: true,
            },
        );
        assert_eq!(grant.kind, Ok(ReceiptKind::Permissions));
        let r = issue(w, PlayerId::GUEST, 2, Request::Teleport { field: target });
        assert_eq!(r.kind, Ok(ReceiptKind::Teleport));
        let at = w.resource::<Players>().get(PlayerId::GUEST).unwrap().pose;
        assert_ne!(at, old);
        assert_eq!(w.resource::<PlanetGrid>().hex_at(at.pos), target);
        assert_eq!(
            issue(
                w,
                PlayerId::HOST,
                2,
                Request::PermitGuest {
                    permission: Permission::Vehicle,
                    allowed: true
                }
            )
            .kind,
            Ok(ReceiptKind::Permissions)
        );
        assert_eq!(
            issue(
                w,
                PlayerId::GUEST,
                3,
                Request::PlaceVehicle {
                    kind: VehicleKind::GKlasse
                }
            )
            .kind,
            Ok(ReceiptKind::VehicleQueued)
        );
        let pending = std::mem::take(&mut w.resource_mut::<TickActions>().0);
        assert!(
            matches!(pending.as_slice(),[Action{player:PlayerId::GUEST,seq:3,kind:ActionKind::Buy{item,..}}] if item.category==Category::Fahrzeug&&item.key==VehicleKind::GKlasse.key())
        );
        // The real existing action producer/owner and actual terrain contact,
        // not an artificial Fleet insertion or synthetic wallet receipt.
        let money = w.resource::<Ledger>().money;
        w.resource_mut::<session::Inbox>().0.extend(pending);
        w.run_schedule(FixedUpdate);
        let r = w
            .resource::<crate::shop::PurchaseFeedback>()
            .0
            .get(&PlayerId::GUEST)
            .expect("actual owner receipt");
        assert_eq!(r.seq, 3, "same authenticated order retained");
        assert!(
            r.reason.is_none(),
            "actual safe parking/buy failed: {:?}",
            r.reason
        );
        assert_eq!(w.resource::<Fleet>().all.len(), 1);
        assert_eq!(w.resource::<Ledger>().money, money);
        let revision = w
            .resource::<SandboxReplica>()
            .0
            .as_ref()
            .unwrap()
            .rights_revision;
        forget_guest(w);
        let s = w.resource::<SandboxReplica>().0.as_ref().unwrap();
        assert!(
            s.rights_revision > revision
                && !s.guest.allows(Permission::Teleport)
                && !s.guest.allows(Permission::Vehicle)
        );
        assert!(s.guest_receipt.is_none());
        // A new connection cannot reuse the old host-granted permissions.
        assert_eq!(
            issue(w, PlayerId::GUEST, 1, Request::Teleport { field: target }).kind,
            Err(Rejection::NotPermitted)
        );
    }
    #[test]
    fn e162_actual_shared_weather_daytime_and_environmental_melt_on_volume() {
        let (_f, mut a, _) = fixture(Role::Solo, PresetKind::OnlyBreath);
        let w = a.world_mut();
        let field = {
            let grid = w.resource::<PlanetGrid>();
            let round = w.resource::<IceWorld>().volume().unwrap();
            grid.ids()
                .find(|&h| {
                    let dir = grid.center(h);
                    let center = travel(dir, dir.any_orthonormal_vector(), 2.5, grid.radius());
                    safe_target(w, PlayerId::HOST, dir, 2.).is_ok()
                        && safe_target(w, PlayerId::HOST, center, SampleSize::Small.radius_m() + 2.)
                            .is_ok()
                        && round
                            .sample(grid, center)
                            .is_ok_and(|s| s.remaining_m > 0.001)
                })
                .expect("actual exposed-safe adjacent ice terrain")
        };
        assert_eq!(
            issue(w, PlayerId::HOST, 1, Request::Teleport { field }).kind,
            Ok(ReceiptKind::Teleport)
        );
        assert_eq!(
            issue(
                w,
                PlayerId::HOST,
                2,
                Request::Weather {
                    choice: WeatherChoice::Snow
                }
            )
            .kind,
            Ok(ReceiptKind::Weather)
        );
        assert_eq!(
            issue(
                w,
                PlayerId::HOST,
                3,
                Request::Daylight {
                    phase: Some(DayPhase::Noon)
                }
            )
            .kind,
            Ok(ReceiptKind::Daylight)
        );
        let initial = w.resource::<IceWorld>().volume().unwrap().simulation_tick;
        let state = w.resource::<SandboxReplica>().0.as_ref().unwrap().clone();
        let bytes = postcard::to_stdvec(&state).unwrap();
        let decoded: Snapshot = postcard::from_bytes(&bytes).unwrap();
        decoded.validate(state.world_id, initial).unwrap();
        assert_eq!(decoded, state);
        let wr = state.weather.unwrap();
        let day = state.daylight.unwrap();
        assert_eq!(wr.start_tick, initial + 1);
        assert_eq!(day.tick, initial + 1);
        let profile = &w.resource::<IceWorld>().volume().unwrap().profile;
        let first =
            WeatherField::sandbox_override(profile, wr.anchor, wr.start_tick, wr.preset).unwrap();
        let second = WeatherField::sandbox_override(
            profile,
            decoded.weather.unwrap().anchor,
            wr.start_tick,
            wr.preset,
        )
        .unwrap();
        let sample_pos = w
            .resource::<Players>()
            .get(PlayerId::HOST)
            .unwrap()
            .pose
            .pos;
        let round = w.resource::<IceWorld>().volume().unwrap();
        let grid = w.resource::<PlanetGrid>();
        assert_eq!(
            first
                .sample_at(round, grid, sample_pos)
                .unwrap()
                .cloud_cover,
            second
                .sample_at(round, grid, sample_pos)
                .unwrap()
                .cloud_cover
        );
        let home = w.resource::<HomeBase>();
        let base = &w.resource::<FrozenCampaignProfile>().settings().tag_nacht;
        let derived = crate::planet::daylight::sandbox_day_settings(
            base,
            home.anchor,
            day.tick,
            day.phase.phase(),
        )
        .unwrap();
        let instant = crate::planet::daylight::DaylightCycle::from_settings(&derived, home.anchor)
            .unwrap()
            .instant(day.tick);
        assert!((instant.phase - 0.5).abs() < 1e-10);
        assert_eq!(
            w.resource::<IceWorld>().volume().unwrap().simulation_tick,
            initial,
            "weather/daylight are not clock mutations"
        );
        let melt = issue(
            w,
            PlayerId::HOST,
            4,
            Request::Melt {
                size: SampleSize::Small,
            },
        );
        assert_eq!(melt.kind, Ok(ReceiptKind::MeltQueued));
        let hits = std::mem::take(&mut w.resource_mut::<TickHits>().0)
            .into_iter()
            .map(|surface| {
                let thermal = surface.thermal.unwrap();
                crate::planet::excavation::VolumeHit { surface, thermal }
            })
            .collect::<Vec<_>>();
        assert_eq!(hits.len(), 1);
        assert!(matches!(hits[0].surface.cause, Cause::Dev));
        assert_eq!(
            issue(
                w,
                PlayerId::HOST,
                5,
                Request::Melt {
                    size: SampleSize::Large
                }
            )
            .kind,
            Err(Rejection::Busy)
        );
        let before = w.resource::<IceWorld>().volume().unwrap().removed_m3();
        w.resource_scope(|w, mut ice: Mut<IceWorld>| {
            w.resource_scope(|w, mut ledger: Mut<Ledger>| {
                ice.volume_mut()
                    .unwrap()
                    .process(
                        w.resource::<PlanetGrid>(),
                        w.resource::<Balancing>(),
                        &mut ledger,
                        &hits,
                    )
                    .unwrap();
            })
        });
        assert!(w.resource::<IceWorld>().volume().unwrap().removed_m3() > before);
        assert!(wr.active(w.resource::<IceWorld>().volume().unwrap().simulation_tick));
        // The selected real ice surface and actual E97 offer prove visible
        // geometric thaw/receipt data, not a fabricated guaranteed payout.
        assert!(!w.resource::<ModeRecord>().prospectively_eligible());
    }
}
