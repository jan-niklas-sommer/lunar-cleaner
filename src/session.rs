//! Rundenablauf: Rollen, Warteschlangen, Tick-Reihenfolge und Replikation.
//!
//! So hängt sich ein System ein:
//! - Bedienung und Darstellung in `Update` (dort `Outbox::push`).
//! - Spiellogik in `FixedUpdate` (30 Hz) im passenden [`SimSet`]. Movement bis
//!   AfterThaw laufen nur bei Solo/Host, Input und Output auch beim Gast.
//! - Gemeinsamer Zustand ist eine Ressource mit `app.replicate::<T>("name")`.
//!   Beim Gast wird sie überschrieben, `is_changed()` meldet das überall gleich.
//!   Nur bei echter Änderung mutabel zugreifen, sonst wird unnötig gesendet.
//! - Vor jeder Runde setzt `begin_session` alle replizierten Ressourcen auf
//!   Default und führt [`RoundSetup`] aus (alle Rollen).

pub mod mode;
pub mod rules;
pub mod types;

// Optional, explicitly frozen expedition metadata in the established V4 state channel.
use crate::balancing::campaign::ExpeditionSettings;
use crate::planet::discovery_runtime::{self, DiscoveryStateDto, PreparedDiscovery};
use crate::planet::discoveries::{DiscoveryJournal, DiscoverySnapshot};
use crate::stats::achievements::{AchievementSnapshot, AchievementThresholds, AchievementState};

use bevy::{
    ecs::{change_detection::Tick, schedule::ScheduleLabel},
    prelude::*,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::{BTreeMap, BTreeSet};
use types::*;

use crate::{
    balancing::Balancing,
    planet::{grid::PlanetGrid, ice::IceWorld},
};

pub const TICK_HZ: f64 = 30.0;
pub const PROTOCOL: u32 = 8; // E128/E129/E162 optional authenticated sidecars and discrete actions; older peers fail before snapshot.

#[derive(States, Default, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GameState {
    #[default]
    Menu,
    Playing,
}

#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    #[default]
    Solo,
    Host,
    Guest,
}

/// Eigene Spielerkennung.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct LocalPlayer(pub PlayerId);

/// Lokale Generation: Darstellung und Ton wiederholen nach Snapshot/Laden keine alten Events.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct SnapshotEpoch(pub u64);

/// Reihenfolge eines Ticks.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SimSet {
    /// Eingaben sammeln; Gast empfängt Deltas (alle Rollen)
    Input,
    /// Spieler und Fahrzeuge bewegen
    Movement,
    /// Käufe, Bauten, Versorgung, Automatisierung
    Systems,
    /// Werkzeuge und Maschinen legen `SurfaceHit` in [`TickHits`]
    Tools,
    /// Eisfläche verarbeitet alle Treffer gemeinsam zu [`TickThaw`]
    Thaw,
    /// Vergütung
    Ledger,
    /// Folgen des Auftauens: Gasfunde, Sieg
    AfterThaw,
    /// Senden, Meldungen sammeln (alle Rollen)
    Output,
}

/// Läuft in `begin_session`, nachdem Raster, Eis und Zustände neu angelegt sind.
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct RoundSetup;

/// Local click identity while an ordinary Action is still queued. This is
/// NOT another network order id: begin_tick assigns the existing Action.seq
/// in normal queue order. The scope prevents reusing an old click or retry
/// when the world/connection/player changes (guest sequence resets on join).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct LocalPurchaseToken {
    epoch: u64,
    player: PlayerId,
    role: u8,
    serial: u64,
}
impl LocalPurchaseToken {
    pub(crate) fn matches(self, epoch: u64, player: PlayerId, role: Role) -> bool {
        self.epoch == epoch && self.player == player && self.role == Self::role_tag(role)
    }
    fn role_tag(role: Role) -> u8 {
        match role {
            Role::Solo => 0,
            Role::Host => 1,
            Role::Guest => 2,
        }
    }
}
struct QueuedAction {
    kind: ActionKind,
    purchase: Option<LocalPurchaseToken>,
}
/// Local inputs while waiting for the next tick. Tracked purchases get the
/// same numbering as all other input; nothing here is replicated or saved.
#[derive(Resource, Default)]
pub struct Outbox {
    queue: Vec<QueuedAction>,
    tracked: BTreeMap<LocalPurchaseToken, Option<Action>>,
    retries: BTreeSet<LocalPurchaseToken>,
    serial: u64,
}
impl Outbox {
    /// Dauerzustände ersetzen ihren Vorgänger, Aufträge werden angehängt.
    pub fn push(&mut self, kind: ActionKind) {
        if kind.is_continuous()
            && let Some(old) = self
                .queue
                .iter_mut()
                .find(|old| std::mem::discriminant(&old.kind) == std::mem::discriminant(&kind))
        {
            old.kind = kind;
        } else {
            self.queue.push(QueuedAction {
                kind,
                purchase: None,
            });
        }
    }
    /// Shop click -> concrete ordinary Action, numbered only by begin_tick.
    /// At most one UI request is normally open; the small bound prevents an
    /// orphaned presentation client from accumulating an unbounded mapping.
    pub(crate) fn push_purchase(
        &mut self,
        kind: ActionKind,
        epoch: u64,
        player: PlayerId,
        role: Role,
    ) -> Option<LocalPurchaseToken> {
        if !matches!(
            &kind,
            ActionKind::Buy { .. }
                | ActionKind::Upgrade { .. }
                | ActionKind::ResearchPurchase { .. }
                | ActionKind::VehicleCustomization { .. }
        ) || self.tracked.len() >= 32
        {
            return None;
        }
        self.serial = self.serial.checked_add(1)?;
        let token = LocalPurchaseToken {
            epoch,
            player,
            role: LocalPurchaseToken::role_tag(role),
            serial: self.serial,
        };
        self.tracked.insert(token, None);
        self.queue.push(QueuedAction {
            kind,
            purchase: Some(token),
        });
        Some(token)
    }
    pub(crate) fn purchase_action(&self, token: LocalPurchaseToken) -> Option<&Action> {
        self.tracked.get(&token).and_then(Option::as_ref)
    }
    pub(crate) fn knows_purchase(&self, token: LocalPurchaseToken) -> bool {
        self.tracked.contains_key(&token)
    }
    /// No new Action/seq and no local Host retry: guest transport already
    /// rejects all repeated/non-increasing Action.seq in one connection.
    /// This does not promise that retry will recover a missing result; a
    /// subsequent input may have advanced the host's high-water mark.
    pub(crate) fn retry_purchase(
        &mut self,
        token: LocalPurchaseToken,
        epoch: u64,
        player: PlayerId,
        role: Role,
    ) -> bool {
        if role != Role::Guest
            || !token.matches(epoch, player, role)
            || self.purchase_action(token).is_none()
        {
            return false;
        }
        self.retries.insert(token)
    }
    pub(crate) fn finish_purchase(&mut self, token: LocalPurchaseToken) {
        self.tracked.remove(&token);
        self.retries.remove(&token);
        self.queue.retain(|q| q.purchase != Some(token));
    }
    fn discard_old_purchases(
        &mut self,
        epoch: u64,
        player: PlayerId,
        role: Role,
    ) -> BTreeSet<OrderId> {
        let stale = self
            .tracked
            .iter()
            .filter(|(token, _)| !token.matches(epoch, player, role))
            .filter_map(|(_, action)| action.as_ref().map(Action::order))
            .collect();
        self.tracked
            .retain(|token, _| token.matches(epoch, player, role));
        self.retries
            .retain(|token| token.matches(epoch, player, role));
        self.queue.retain(|q| {
            q.purchase.is_none_or(|token| {
                token.matches(epoch, player, role) && self.tracked.contains_key(&token)
            })
        });
        stale
    }
}

/// Vom Netz beim Host eingegangene Actions. Der Absender ist bereits geprüft.
#[derive(Resource, Default)]
pub struct Inbox(pub Vec<Action>);

/// Nummerierte Actions des lokalen Spielers, die der Gast noch senden muss.
#[derive(Resource, Default)]
pub struct ToHost(pub Vec<Action>);

/// Actions dieses Ticks (Host/Solo).
#[derive(Resource, Default)]
pub struct TickActions(pub Vec<Action>);

/// Treffer dieses Ticks. Beim Gast: die empfangenen Treffer.
#[derive(Resource, Default)]
pub struct TickHits(pub Vec<SurfaceHit>);

/// Tatsächliche Änderungen dieses Ticks. Beim Gast: die empfangenen.
/// Nur im selben Tick gültig, daher in `FixedUpdate`/`SimSet::Output` lesen.
#[derive(Resource, Default)]
pub struct TickThaw(pub Vec<ThawDelta>);

#[derive(Resource, Default)]
pub struct TickVolume {
    pub deltas: Vec<crate::planet::excavation::VolumeDelta>,
    pub receipt: Option<crate::economy::volume::VolumeReceipt>,
    pub contacts: Vec<crate::planet::excavation::VolumeContactSample>,
}

#[derive(Resource, Default)]
pub struct NextSeq(u32);

/// Kennwerte der Runde.
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct RoundInfo {
    /// Zufallsstart der Welterzeugung
    pub seed: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerState {
    pub id: PlayerId,
    pub connected: bool,
    pub pose: PlayerPose,
    /// TOML-Schlüssel des gewählten Werkzeugs
    pub tool: String,
    pub using_tool: bool,
    /// Auge und Zielrichtung des letzten Werkzeugeinsatzes
    pub aim_from: DVec3,
    pub aim: DVec3,
    pub vehicle: Option<VehicleId>,
    pub motion: MotionState,
}

impl PlayerState {
    /// Verbindungen, Sitzwechsel und Spielstand-Neustart löschen alle Flugimpulse.
    pub fn reset_motion(&mut self, radius: f64) {
        self.motion.reset();
        if self.vehicle.is_none() {
            self.pose.pos = self.pose.pos.normalize_or(DVec3::Y) * radius;
        }
    }
}

use bevy::math::DVec3;

/// Beide Spieler. Repliziert.
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Players(pub Vec<PlayerState>);

impl Players {
    pub fn get(&self, id: PlayerId) -> Option<&PlayerState> {
        self.0.iter().find(|p| p.id == id)
    }
    pub fn get_mut(&mut self, id: PlayerId) -> Option<&mut PlayerState> {
        self.0.iter_mut().find(|p| p.id == id)
    }
    /// Legt den Spieler am Startplatz an oder verbindet ihn wieder.
    pub fn join(&mut self, id: PlayerId, spawn: PlayerPose) {
        if let Some(player) = self.get_mut(id) {
            player.connected = true;
            player.using_tool = false;
            return;
        }
        self.0.push(PlayerState {
            id,
            connected: true,
            pose: spawn,
            tool: "atem".into(),
            using_tool: false,
            aim_from: spawn.pos,
            aim: spawn.look,
            vehicle: None,
            motion: MotionState::default(),
        });
    }
}

pub fn is_authority(role: Res<Role>) -> bool {
    *role != Role::Guest
}

/// Nur im lokalen Pausenmenü steht die Solo-Simulation. Koop-Host läuft weiter.
fn simulation_advances(role: Res<Role>, mode: Option<Res<crate::input::InputMode>>) -> bool {
    *role != Role::Guest
        && !(*role == Role::Solo && mode.is_some_and(|m| *m == crate::input::InputMode::Menu))
}

/// Eine bei [`ReplicateAppExt::replicate`] angemeldete Ressource.
#[derive(Clone, Copy)]
pub struct ReplicatedState {
    pub key: &'static str,
    /// Kurzlebige Zustände (z.B. Pings) laufen über das Netz, nicht in Dateien.
    pub persist: bool,
    pub changed_at: fn(&World) -> Tick,
    pub encode: fn(&World) -> Vec<u8>,
    pub apply: fn(&mut World, &[u8]) -> Result<(), String>,
    reset: fn(&mut World),
    transfer: fn(&mut World, &mut World),
}

#[derive(Resource, Default, Clone)]
pub struct Replication(pub Vec<ReplicatedState>);

/// A partially updated resource set, decoded without modifying the live round.
pub(crate) struct PreparedChanges {
    keys: Vec<&'static str>,
    pub(crate) states: World,
}
impl PreparedChanges {
    /// A resource omitted by the delta retains its current value.
    pub(crate) fn get<'a, T: Resource>(&'a self, current: &'a World) -> &'a T {
        self.states
            .get_resource::<T>()
            .unwrap_or_else(|| current.resource::<T>())
    }
}

impl Replication {
    pub(crate) fn prepare_changes(
        world: &World,
        blobs: &[StateBlob],
    ) -> Result<PreparedChanges, String> {
        let registered = &world.resource::<Self>().0;
        if blobs.len() > registered.len() {
            return Err("Zu viele Zustände im Delta.".into());
        }
        let mut keys = Vec::new();
        let mut states = World::new();
        for blob in blobs {
            let state = registered
                .iter()
                .find(|state| state.key == blob.key)
                .ok_or_else(|| format!("Unbekannter Zustand {}", blob.key))?;
            if keys.contains(&state.key) {
                return Err(format!("Doppelter Zustand {}", blob.key));
            }
            (state.apply)(&mut states, &blob.data)
                .map_err(|error| format!("Ungültiger Zustand {}: {error}", blob.key))?;
            keys.push(state.key);
        }
        Ok(PreparedChanges { keys, states })
    }

    /// The caller has already checked cross-resource and terrain invariants.
    pub(crate) fn install_changes(world: &mut World, mut prepared: PreparedChanges) {
        let registered = world.resource::<Self>().0.clone();
        for state in registered {
            if prepared.keys.contains(&state.key) {
                (state.transfer)(&mut prepared.states, world);
            }
        }
    }

    pub fn encode_all(world: &World) -> Vec<StateBlob> {
        world
            .resource::<Self>()
            .0
            .iter()
            .map(|s| StateBlob {
                key: s.key.into(),
                data: (s.encode)(world),
            })
            .collect()
    }

    pub fn encode_persistent(world: &World) -> Vec<StateBlob> {
        world
            .resource::<Self>()
            .0
            .iter()
            .filter(|s| s.persist)
            .map(|s| StateBlob {
                key: s.key.into(),
                data: (s.encode)(world),
            })
            .collect()
    }

    /// Prüft den kompletten Zustand in einer getrennten World. Kein Fehler
    /// kann die laufende Runde verändern; jeder angemeldete Zustand genau einmal.
    pub fn prepare_all(world: &World, blobs: &[StateBlob]) -> Result<World, String> {
        Self::prepare_filtered(world, blobs, false)
    }
    pub fn prepare_persistent(world: &World, blobs: &[StateBlob]) -> Result<World, String> {
        Self::prepare_filtered(world, blobs, true)
    }
    fn prepare_filtered(
        world: &World,
        blobs: &[StateBlob],
        persistent: bool,
    ) -> Result<World, String> {
        let registered: Vec<_> = world
            .resource::<Self>()
            .0
            .iter()
            .filter(|s| !persistent || s.persist)
            .collect();
        if blobs.len() != registered.len() {
            return Err("Der Spielstand hat nicht alle registrierten Zustände.".into());
        }
        let mut keys = std::collections::BTreeSet::new();
        let mut staging = World::new();
        for blob in blobs {
            if !keys.insert(blob.key.as_str()) {
                return Err(format!("Doppelter Zustand {}", blob.key));
            }
            let state = registered
                .iter()
                .find(|state| state.key == blob.key)
                .ok_or_else(|| format!("Unbekannter Zustand {}", blob.key))?;
            (state.apply)(&mut staging, &blob.data)
                .map_err(|error| format!("Ungültiger Zustand {}: {error}", blob.key))?;
        }
        Ok(staging)
    }

    /// Übernimmt nur bereits vollständig geprüfte Zustände.
    pub fn install_prepared(world: &mut World, staging: &mut World) {
        let registered = world.resource::<Self>().0.clone();
        for state in registered {
            (state.transfer)(staging, world);
        }
    }

    pub fn install_persistent(world: &mut World, staging: &mut World) {
        for state in world
            .resource::<Self>()
            .0
            .clone()
            .into_iter()
            .filter(|s| s.persist)
        {
            (state.transfer)(staging, world);
        }
    }

    pub fn apply(world: &mut World, blobs: &[StateBlob]) -> Result<(), String> {
        let prepared = Self::prepare_changes(world, blobs)?;
        Self::install_changes(world, prepared);
        Ok(())
    }
}

pub trait ReplicateAppExt {
    /// Meldet einen gemeinsamen Zustand für Snapshot und Delta an.
    fn replicate<T>(&mut self, key: &'static str) -> &mut Self
    where
        T: Resource<Mutability = bevy::ecs::component::Mutable>
            + Default
            + Serialize
            + DeserializeOwned;
    fn replicate_transient<T>(&mut self, key: &'static str) -> &mut Self
    where
        T: Resource<Mutability = bevy::ecs::component::Mutable>
            + Default
            + Serialize
            + DeserializeOwned;
}

impl ReplicateAppExt for App {
    fn replicate<T>(&mut self, key: &'static str) -> &mut Self
    where
        T: Resource<Mutability = bevy::ecs::component::Mutable>
            + Default
            + Serialize
            + DeserializeOwned,
    {
        self.init_resource::<T>().init_resource::<Replication>();
        let mut replication = self.world_mut().resource_mut::<Replication>();
        assert!(
            replication.0.iter().all(|s| s.key != key),
            "{key} doppelt angemeldet"
        );
        replication.0.push(ReplicatedState {
            key,
            persist: true,
            changed_at: |world| world.resource_ref::<T>().last_changed(),
            encode: |world| {
                postcard::to_stdvec(world.resource::<T>()).expect("Zustand nicht serialisierbar")
            },
            apply: |world, data| {
                let (value, tail) =
                    postcard::take_from_bytes::<T>(data).map_err(|e| e.to_string())?;
                if !tail.is_empty() {
                    return Err("Überzählige Daten".into());
                }
                world.insert_resource(value);
                Ok(())
            },
            reset: |world| *world.resource_mut::<T>() = T::default(),
            transfer: |staging, world| {
                world.insert_resource(staging.remove_resource::<T>().expect("Zustand vorgeprüft"));
            },
        });
        self
    }
    fn replicate_transient<T>(&mut self, key: &'static str) -> &mut Self
    where
        T: Resource<Mutability = bevy::ecs::component::Mutable>
            + Default
            + Serialize
            + DeserializeOwned,
    {
        self.replicate::<T>(key);
        self.world_mut()
            .resource_mut::<Replication>()
            .0
            .last_mut()
            .unwrap()
            .persist = false;
        self
    }
}

/// Validated, immutable optional campaign settings. This resource is only
/// present for an explicitly selected campaign and is installed BEFORE
/// RoundSetup. It is not a ReplicatedState (normal saves/deltas stay exact).
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct FrozenCampaignProfile(crate::balancing::campaign::CampaignSettings);
impl FrozenCampaignProfile {
    const MAGIC: &'static [u8; 4] = b"FCP1";
    pub(crate) const MAX_BYTES: usize = 64 * 1024;
    pub fn freeze(settings: crate::balancing::campaign::CampaignSettings) -> Result<Self, String> {
        settings.validate()?;
        let frozen = Self(settings);
        frozen.encode()?;
        Ok(frozen)
    }
    pub fn settings(&self) -> &crate::balancing::campaign::CampaignSettings {
        &self.0
    }
    pub(crate) fn encode(&self) -> Result<Vec<u8>, String> {
        self.0.validate()?;
        let body = postcard::to_stdvec(&self.0).map_err(|e| format!("Kampagnenprofil: {e}"))?;
        if body.len() > Self::MAX_BYTES - 4 {
            return Err("Kampagnenprofil ist zu gross.".into());
        }
        let mut bytes = Vec::with_capacity(body.len() + 4);
        bytes.extend_from_slice(Self::MAGIC);
        bytes.extend(body);
        Ok(bytes)
    }
    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > Self::MAX_BYTES || !bytes.starts_with(Self::MAGIC) {
            return Err("Inkompatible Kampagnenprofil-Version oder Groesse.".into());
        }
        let (settings, tail) =
            postcard::take_from_bytes::<crate::balancing::campaign::CampaignSettings>(&bytes[4..])
                .map_err(|e| format!("Kampagnenprofil: {e}"))?;
        if !tail.is_empty() {
            return Err("Ueberzaehlige Kampagnenprofil-Daten.".into());
        }
        Self::freeze(settings)
    }
}
const CAMPAIGN_WIRE_PREFIX: &str = "__campaign_profile_";
const CAMPAIGN_WIRE_KEY: &str = "__campaign_profile_v1";
/// This optional versioned blob belongs EXCLUSIVELY to the validated volume
/// network snapshot. Old clients reject the extra state at their exact
/// registered-state-count/unknown-key gate; no silent defaults.
pub(crate) fn append_campaign_snapshot(
    world: &World,
    blobs: &mut Vec<StateBlob>,
) -> Result<(), String> {
    if blobs
        .iter()
        .any(|b| b.key.starts_with(CAMPAIGN_WIRE_PREFIX))
    {
        return Err("Doppelte Kampagnenprofil-Snapshot-Metadaten.".into());
    }
    if let Some(profile) = world.get_resource::<FrozenCampaignProfile>() {
        blobs.push(StateBlob {
            key: CAMPAIGN_WIRE_KEY.into(),
            data: profile.encode()?,
        });
    }
    Ok(())
}
pub(crate) fn take_campaign_snapshot(
    blobs: &mut Vec<StateBlob>,
) -> Result<Option<FrozenCampaignProfile>, String> {
    let ids = blobs
        .iter()
        .enumerate()
        .filter(|(_, b)| b.key.starts_with(CAMPAIGN_WIRE_PREFIX))
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    match ids.as_slice() {
        [] => Ok(None),
        [i] if blobs[*i].key == CAMPAIGN_WIRE_KEY => {
            let p = FrozenCampaignProfile::decode(&blobs[*i].data)?;
            blobs.remove(*i);
            Ok(Some(p))
        }
        _ => Err("Inkompatibles oder doppeltes Kampagnenprofil im Snapshot.".into()),
    }
}

/// Beginnt eine neue Runde. Der Gast übergibt die Werte aus dem Snapshot und
/// spielt danach Eis und Zustände darüber.
pub fn begin_session(
    world: &mut World,
    role: Role,
    player: PlayerId,
    balancing: Balancing,
    seed: u64,
) {
    let grid = PlanetGrid::new(balancing.welt.radius_m as f64, balancing.welt.hex_ziel_m2);
    begin_session_with_geometry(world, role, player, balancing, seed, grid);
}

/// Start mit bereits geprüftem Raster, etwa beim Laden eines lokalen Spielstands.
pub fn begin_session_with_geometry(
    world: &mut World,
    role: Role,
    player: PlayerId,
    balancing: Balancing,
    seed: u64,
    grid: PlanetGrid,
) {
    begin_session_with_campaign_geometry(world, role, player, balancing, seed, grid, None);
}

/// Shared detached-load/new-world/install path. Only a previously validated
/// typed value can reach this point; absence actively clears a former profile.
pub(crate) fn begin_session_with_campaign_geometry(
    world: &mut World,
    role: Role,
    player: PlayerId,
    balancing: Balancing,
    seed: u64,
    grid: PlanetGrid,
    campaign: Option<FrozenCampaignProfile>,
) {
    let research = campaign.as_ref().map(|p| {
        crate::economy::research::ResearchState::from_frozen(p.settings())
            .expect("validated campaign research")
    });
    begin_session_with_research_geometry(
        world, role, player, balancing, seed, grid, campaign, research,
    );
}
const EXPEDITION_PREFIX: &str = "__expedition_";
const EXPEDITION_KEY: &str = "__expedition_v1";
const EXPEDITION_DELTA_KEY: &str = "__expedition_delta_v1";
const MAX_EXPEDITION_BYTES: usize = 2 << 20;
const MAX_EXPEDITION_DELTA_BYTES: usize = 512 << 10;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ExpeditionArchive {
    settings: ExpeditionSettings,
    discovery: DiscoveryStateDto,
    achievement: Option<Vec<u8>>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct ExpeditionDelta {
    journal: DiscoverySnapshot,
    achievement: Option<Vec<u8>>,
}
pub(crate) struct PreparedExpedition {
    pub(crate) settings: ExpeditionSettings,
    pub(crate) discovery: PreparedDiscovery,
    pub(crate) journal: DiscoverySnapshot,
    pub(crate) achievement: Option<AchievementSnapshot>,
}
fn remove_expedition(world: &mut World) {
    world.remove_resource::<ExpeditionSettings>();
    world.remove_resource::<AchievementThresholds>();
    if world.contains_resource::<AchievementState>() {
        world.insert_resource(AchievementState::default());
    }
    world.remove_resource::<discovery_runtime::DiscoveryRuntime>();
    world.remove_resource::<crate::planet::discoveries::DiscoveryLayout>();
    world.remove_resource::<DiscoveryJournal>();
    if world.contains_resource::<discovery_runtime::NewDiscoveries>() {
        world.insert_resource(discovery_runtime::NewDiscoveries::default());
    }
}
fn expedition_eligible(
    settings: &ExpeditionSettings,
    radius: f64,
    mode: &mode::ModeRecord,
    ctx: &crate::test_world::Context,
) -> Result<bool, String> {
    Ok(!ctx.is_isolated() && mode.prospectively_eligible()
        && settings.is_official_stock(radius)?)
}
fn take_tag<T: DeserializeOwned>(
    blobs: &mut Vec<StateBlob>, key: &str, limit: usize,
) -> Result<Option<T>, String> {
    let ids = blobs.iter().enumerate().filter(|(_, b)| b.key.starts_with(EXPEDITION_PREFIX))
        .map(|(i, _)| i).collect::<Vec<_>>();
    match ids.as_slice() {
        [] => Ok(None),
        [i] if blobs[*i].key == key && blobs[*i].data.len() <= limit => {
            let (value, rest) = postcard::take_from_bytes(&blobs[*i].data).map_err(|e| e.to_string())?;
            if !rest.is_empty() { return Err("E199 invalid trailing expedition bytes".into()); }
            blobs.remove(*i);
            Ok(Some(value))
        }
        _ => Err("E199 unknown, oversized, mixed or duplicate expedition section".into()),
    }
}
fn append_tag<T: Serialize>(blobs: &mut Vec<StateBlob>, key: &str, value: &T, limit: usize) -> Result<(), String> {
    if blobs.iter().any(|b| b.key.starts_with(EXPEDITION_PREFIX)) {
        return Err("E199 duplicate expedition metadata".into());
    }
    let data = postcard::to_stdvec(value).map_err(|e| e.to_string())?;
    if data.len() > limit { return Err("E199 expedition section exceeds wire budget".into()); }
    blobs.push(StateBlob { key: key.into(), data });
    Ok(())
}
fn capture_expedition(world: &World) -> Result<Option<ExpeditionArchive>, String> {
    let discovered = discovery_runtime::capture(world)?;
    let Some(settings) = world.get_resource::<ExpeditionSettings>() else {
        if discovered.is_some() || world.contains_resource::<AchievementThresholds>() {
            return Err("E199 active state without frozen expedition config".into());
        }
        return Ok(None);
    };
    let discovery = discovered.ok_or("E199 missing active discovery archive")?;
    let round = world.resource::<IceWorld>().volume().ok_or("E199 no active volume")?;
    let mode = world.get_resource::<mode::ModeRecord>().ok_or("E199 explicit world mode missing")?;
    let radius = round.profile.radius_m;
    if settings.validated_canonical(radius)? != *settings || discovery.config != settings.discovery {
        return Err("E199 frozen config changed".into());
    }
    let eligible = expedition_eligible(settings, radius, mode, crate::test_world::for_world(world))?;
    let achievement = capture_achievement(world,settings,mode,round.accounting.last_seq(),eligible)?;
    Ok(Some(ExpeditionArchive { settings: settings.clone(), discovery, achievement }))
}
fn capture_achievement(world:&World,settings:&ExpeditionSettings,mode:&mode::ModeRecord,floor:Option<u64>,eligible:bool)->Result<Option<Vec<u8>>,String>{
    let actual_state = world.get_resource::<AchievementState>();
    let threshold = world.get_resource::<AchievementThresholds>().copied();
    Ok(if eligible {
        if threshold != Some(settings.achievements) {
            return Err("E163 frozen achievement thresholds missing".into());
        }
        let state = actual_state.ok_or("E163 missing state")?;
        if state.epoch() != Some(world.resource::<SnapshotEpoch>().0) {
            return Err("E163 stale achievement epoch".into());
        }
        let data = state.snapshot().ok_or("E163 missing committed archive")?.encode()?;
        AchievementSnapshot::decode(&data, mode, settings.achievements, floor)?;
        Some(data)
    } else {
        if threshold.is_some() || actual_state.and_then(AchievementState::snapshot).is_some() {
            return Err("E163 achievement archive in ineligible world".into());
        }
        None
    })
}
pub(crate) fn append_expedition(world: &World, blobs: &mut Vec<StateBlob>) -> Result<(), String> {
    if blobs.iter().any(|b|b.key.starts_with(EXPEDITION_PREFIX)){return Err("E199 duplicate expedition metadata".into());}
    if let Some(archive) = capture_expedition(world)? {
        append_tag(blobs, EXPEDITION_KEY, &archive, MAX_EXPEDITION_BYTES)?;
    }
    Ok(())
}
pub(crate) fn take_expedition(blobs: &mut Vec<StateBlob>) -> Result<Option<ExpeditionArchive>, String> {
    take_tag(blobs, EXPEDITION_KEY, MAX_EXPEDITION_BYTES)
}
pub(crate) fn expedition_identity(blobs: &[StateBlob]) -> Result<Option<ExpeditionSettings>, String> {
    let mut tags=blobs.iter().filter(|b|b.key.starts_with(EXPEDITION_PREFIX));
    let Some(tag)=tags.next() else{return Ok(None)};
    if tags.next().is_some()||tag.key!=EXPEDITION_KEY||tag.data.len()>MAX_EXPEDITION_BYTES{
        return Err("E199 invalid expedition identity section".into());
    }
    let (a,tail)=postcard::take_from_bytes::<ExpeditionArchive>(&tag.data).map_err(|e|e.to_string())?;
    if !tail.is_empty(){return Err("E199 trailing expedition identity bytes".into());}
    Ok(Some(a.settings))
}
pub(crate) fn prepare_expedition(
    archive: Option<ExpeditionArchive>, mode: Option<&mode::ModeRecord>, ctx: &crate::test_world::Context,
    volume: Option<&crate::planet::volume_round::VolumeRound>, grid: &PlanetGrid,
    states: &World, values: &Balancing,
) -> Result<Option<PreparedExpedition>, String> {
    let Some(a) = archive else { return Ok(None); }; // exact legacy absence
    let round = volume.ok_or("E199 expedition requires volume")?;
    let mode = mode.ok_or("E199 expedition requires explicit mode")?;
    if a.settings.validated_canonical(grid.radius())? != a.settings || a.discovery.config != a.settings.discovery {
        return Err("E199 incompatible or noncanonical frozen discovery settings".into());
    }
    let home = states.get_resource::<crate::game::home_base::HomeBase>().ok_or("E199 missing frozen HomeBase")?;
    let gas = states.get_resource::<crate::supply::gas::GasNetwork>().ok_or("E199 missing frozen gas fields")?;
    let discovery = discovery_runtime::restore_before_publish(&a.discovery, round, grid, home, gas, values)?;
    let eligible = expedition_eligible(&a.settings, grid.radius(), mode, ctx)?;
    let achievement = match (eligible, a.achievement) {
        (true, Some(b)) => Some(AchievementSnapshot::decode(&b,mode,a.settings.achievements,round.accounting.last_seq())?),
        (false, None) => None,
        _ => return Err("E163 missing or ineligible achievement section".into()),
    };
    Ok(Some(PreparedExpedition { settings: a.settings, discovery, journal: a.discovery.journal, achievement }))
}
pub(crate) fn install_expedition(world: &mut World, prepared: Option<PreparedExpedition>) -> Result<(), String> {
    remove_expedition(world);
    let Some(p) = prepared else { return Ok(()); };
    let state = p.achievement.map(|snapshot| {
        let mode = world.resource::<mode::ModeRecord>();
        let mut state = AchievementState::default();
        state.install_confirmed(snapshot, mode, crate::test_world::for_world(world), p.settings.achievements,
            world.resource::<IceWorld>().volume().unwrap().accounting.last_seq(),
            world.resource::<SnapshotEpoch>().0, *world.resource::<Role>())?;
        Ok::<_, String>(state)
    }).transpose()?;
    discovery_runtime::install_prepared(world,p.discovery)?;
    if let Some(state) = state {
        world.insert_resource(p.settings.achievements);
        world.insert_resource(state);
    }
    world.insert_resource(p.settings);
    Ok(())
}
pub(crate) fn append_expedition_delta(world: &World, blobs: &mut Vec<StateBlob>) -> Result<(), String> {
    if blobs.iter().any(|b|b.key.starts_with(EXPEDITION_PREFIX)){return Err("E199 duplicate expedition metadata".into());}
    let journal=discovery_runtime::capture_journal(world)?;
    match (world.get_resource::<ExpeditionSettings>(),journal) {
        (None,None)=>Ok(()),
        (Some(settings),Some(journal))=>{
            let mode=world.get_resource::<mode::ModeRecord>().ok_or("E199 no mode")?;
            let floor=world.resource::<IceWorld>().volume().ok_or("E199 no volume")?.accounting.last_seq();
            // The threshold marker is a validated stock-eligibility certificate
            // from the exact initial/loaded session, not a local TOML lookup.
            let eligible=world.contains_resource::<AchievementThresholds>();
            let achievement=capture_achievement(world,settings,mode,floor,eligible)?;
            append_tag(blobs,EXPEDITION_DELTA_KEY,&ExpeditionDelta{journal,achievement},MAX_EXPEDITION_DELTA_BYTES)
        }
        _=>Err("E199 incomplete expedition delta".into()),
    }
}
pub(crate) fn take_expedition_delta(blobs: &mut Vec<StateBlob>) -> Result<Option<ExpeditionDelta>, String> {
    take_tag(blobs, EXPEDITION_DELTA_KEY, MAX_EXPEDITION_DELTA_BYTES)
}
pub(crate) fn prepare_expedition_delta(
    world: &World, round: &crate::planet::volume_round::VolumeRound, grid: &PlanetGrid,
    gas: Option<&crate::supply::gas::GasNetwork>, delta: Option<ExpeditionDelta>,
    floor: Option<u64>, fields:&[HexId],
) -> Result<Option<(DiscoveryJournal, Option<AchievementState>)>, String> {
    prepare_expedition_delta_with_values(world,round,grid,gas,delta,floor,fields,world.resource::<Balancing>())
}
pub(crate) fn prepare_expedition_delta_with_values(
    world:&World,round:&crate::planet::volume_round::VolumeRound,grid:&PlanetGrid,
    gas:Option<&crate::supply::gas::GasNetwork>,delta:Option<ExpeditionDelta>,floor:Option<u64>,fields:&[HexId],values:&Balancing,
)->Result<Option<(DiscoveryJournal,Option<AchievementState>)>,String>{
    let settings = world.get_resource::<ExpeditionSettings>();
    let (settings, delta) = match (settings, delta) {
        (None,None) => return Ok(None),
        (Some(s),Some(d)) => (s,d),
        _ => return Err("E199 delta cannot add or remove expedition".into()),
    };
    let mode = world.get_resource::<mode::ModeRecord>().ok_or("E199 missing mode")?;
    let journal=discovery_runtime::prepare_guest_delta_at(world,round,grid,gas,values,delta.journal,floor,fields)?;
    let ctx=crate::test_world::for_world(world);
    let eligible=world.contains_resource::<AchievementThresholds>();
    let state = match (eligible, delta.achievement) {
        (true,Some(b)) => {
            let mut state = world.get_resource::<AchievementState>().ok_or("E163 no guest baseline")?.clone();
            let next=AchievementSnapshot::decode(&b,mode,settings.achievements,floor)?;
            let previous=state.snapshot().ok_or("E163 no guest archive")?.unlock_floor();
            let notices=next.awards().iter().filter(|r| r.serial>previous).copied().collect::<Vec<_>>();
            state.apply_guest_live(next,&notices,mode,ctx,settings.achievements,floor,world.resource::<SnapshotEpoch>().0)?;
            Some(state)
        }
        (false,None) => None,
        _ => return Err("E163 invalid guest award section".into()),
    };
    Ok(Some((journal,state)))
}
pub(crate) fn install_expedition_delta(world: &mut World, prepared: Option<(DiscoveryJournal, Option<AchievementState>)>) {
    if let Some((journal,state)) = prepared {
        // Already checked against the exact staged terrain and receipt before
        // committing them; the following ECS replacements are infallible.
        world.insert_resource(journal);
        world.insert_resource(discovery_runtime::NewDiscoveries::default());
        if let Some(state) = state { world.insert_resource(state); }
    }
}

pub(crate) fn begin_session_with_research_geometry(
    world: &mut World,
    role: Role,
    player: PlayerId,
    balancing: Balancing,
    seed: u64,
    grid: PlanetGrid,
    campaign: Option<FrozenCampaignProfile>,
    research: Option<crate::economy::research::ResearchState>,
) {
    crate::game::sandbox::clear_round(world);
    rules::clear_pending(world);
    remove_expedition(world);
    world.remove_resource::<mode::ModeRecord>();
    world.remove_resource::<FrozenCampaignProfile>();
    world.remove_resource::<crate::economy::research::ResearchState>();
    world.insert_resource(crate::economy::research::ResearchFeedback::default());
    world.insert_resource(crate::economy::research::ResearchPurchaseOutcomes::default());
    if let Some(profile) = campaign {
        world.insert_resource(profile);
    }
    if let Some(state) = research {
        world.insert_resource(state);
    }
    world.insert_resource(IceWorld::new(&grid, balancing.welt.abschluss_prozent));
    world.insert_resource(grid);
    world.insert_resource(balancing);
    world.insert_resource(role);
    world.insert_resource(LocalPlayer(player));
    world.insert_resource(Outbox::default());
    world.insert_resource(crate::player::locomotion::WalkInputs::default());
    if let Some(mut epoch) = world.get_resource_mut::<SnapshotEpoch>() {
        epoch.0 = epoch.0.wrapping_add(1);
    } else {
        world.insert_resource(SnapshotEpoch(1));
    }
    world.insert_resource(Inbox::default());
    world.insert_resource(ToHost::default());
    world.insert_resource(NextSeq::default());
    world.insert_resource(TickActions::default());
    world.insert_resource(TickHits::default());
    world.insert_resource(TickThaw::default());
    world.insert_resource(TickVolume::default());
    for state in world.resource::<Replication>().0.clone() {
        (state.reset)(world);
    }
    world.insert_resource(crate::input::InputMode::Play);
    world.insert_resource(RoundInfo { seed });
    world.run_schedule(RoundSetup);
    world
        .resource_mut::<NextState<GameState>>()
        .set(GameState::Playing);
}

/// Explicit experimental well-formed volume start; legacy callers and all old
/// save/test entry points continue through begin_session unchanged.
pub fn begin_volume_session(
    world: &mut World,
    role: Role,
    player: PlayerId,
    balancing: Balancing,
    profile: crate::balancing::strata::WorldProfile,
) -> Result<(), String> {
    begin_volume_session_inner(world, role, player, balancing, profile, None)
}

/// Explicit typed campaign constructor for host/solo. A joining guest can
/// only install the already validated host snapshot, never this local path.
pub fn begin_campaign_volume_session(
    world: &mut World,
    role: Role,
    player: PlayerId,
    balancing: Balancing,
    profile: crate::balancing::strata::WorldProfile,
    campaign: crate::balancing::campaign::CampaignSettings,
) -> Result<(), String> {
    if role == Role::Guest {
        return Err("Nur Solo/Host darf eine neue Kampagne einfrieren.".into());
    }
    let campaign = FrozenCampaignProfile::freeze(campaign)?;
    begin_volume_session_inner(world, role, player, balancing, profile, Some(campaign))
}
fn begin_volume_session_inner(
    world: &mut World,
    role: Role,
    player: PlayerId,
    balancing: Balancing,
    profile: crate::balancing::strata::WorldProfile,
    campaign: Option<FrozenCampaignProfile>,
) -> Result<(), String> {
    let grid = PlanetGrid::new(balancing.welt.radius_m as f64, balancing.welt.hex_ziel_m2);
    let home = crate::game::home_base::HomeBase::preview(&grid, &balancing.homebase);
    // Stage before mutating existing resources. For a fresh round the canonical
    // HomeBase anchor is verified again after RoundSetup.
    let mut volume = crate::planet::volume_round::VolumeRound::new(profile.clone(), &grid, &home)?;
    let _ = volume
        .strata
        .baseline(&grid, &volume.relief)
        .initial_field(grid.hex_at(home.anchor));
    begin_session_with_campaign_geometry(
        world,
        role,
        player,
        balancing,
        profile.seed.0,
        grid,
        campaign,
    );
    let actual = world.resource::<crate::game::home_base::HomeBase>();
    if actual.anchor != home.anchor {
        volume = crate::planet::volume_round::VolumeRound::new(
            profile,
            world.resource::<PlanetGrid>(),
            actual,
        )?;
    }
    install_prepared_volume(world, volume);
    crate::supply::gas::prepare_new_volume_fields(world);
    Ok(())
}
pub fn install_prepared_volume(
    world: &mut World,
    volume: crate::planet::volume_round::VolumeRound,
) {
    world.resource_mut::<IceWorld>().install_volume(volume);
}
pub(crate) fn campaign_requested() -> bool {
    std::env::args_os().any(|a| a == "--campaign" || a == "--campaign-profile")
        || std::env::var("EISPLANET_CAMPAIGN").is_ok_and(|v| v == "1")
        || std::env::var_os("EISPLANET_CAMPAIGN_PROFILE").is_some()
}
fn campaign_fragment() -> Result<Option<std::path::PathBuf>, String> {
    let args: Vec<_> = std::env::args_os().collect();
    let mut fragment = None;
    for (i, arg) in args.iter().enumerate() {
        if arg == "--campaign-profile" {
            let path = args
                .get(i + 1)
                .filter(|s| !s.is_empty() && !s.to_string_lossy().starts_with("--"))
                .ok_or("--campaign-profile verlangt einen lokalen Profilpfad.")?;
            if fragment
                .replace(std::path::PathBuf::from(path.as_os_str()))
                .is_some()
            {
                return Err("Kampagnenprofil-Option mehrfach angegeben.".into());
            }
        }
    }
    let from_env = std::env::var_os("EISPLANET_CAMPAIGN_PROFILE").map(std::path::PathBuf::from);
    if fragment
        .as_ref()
        .zip(from_env.as_ref())
        .is_some_and(|(a, b)| a != b)
    {
        return Err("Widerspruechliche Kampagnenprofil-Auswahl.".into());
    }
    let selected = fragment.or(from_env);
    if selected.as_ref().is_some_and(|p| p.as_os_str().is_empty()) {
        return Err("Leerer Kampagnenprofilpfad.".into());
    }
    Ok(selected)
}
pub fn volume_requested() -> bool {
    campaign_requested()
        || std::env::args().any(|a| a == "--volume")
        || std::env::var("EISPLANET_VOLUME").is_ok_and(|v| v == "1")
}
/// Prepared before a host port is rebound. Only a local new-world request
/// calls this; save and net load never consult local campaign TOML.
pub(crate) struct LocalRoundPlan {
    values: Balancing,
    seed: u64,
    volume: Option<crate::balancing::strata::WorldProfile>,
    campaign: Option<FrozenCampaignProfile>,
    mode: Option<mode::ModeRecord>,
    expedition: Option<PreparedFreshExpedition>,
}
impl LocalRoundPlan {
    pub(crate) fn prepare(seed: u64) -> Result<Self, String> {
        let mut bundle = Balancing::load_campaign_bundle(crate::balancing::PATH)?;
        let campaign = if campaign_requested() {
            if let Some(path) = campaign_fragment()? {
                bundle = bundle.with_campaign_profile(path)?;
            }
            Some(FrozenCampaignProfile::freeze(
                bundle.require_campaign()?.clone(),
            )?)
        } else {
            None
        };
        let volume = if volume_requested() {
            let strata = bundle
                .strata
                .ok_or("Volumenmodus benoetigt [eisschichten] in balancing.toml")?;
            Some(strata.freeze(
                crate::balancing::strata::WorldSeed(seed),
                &bundle.values.welt,
            )?)
        } else {
            None
        };
        Ok(Self {
            values: bundle.values,
            seed,
            volume,
            campaign,
            mode: None,
            expedition: None,
        })
    }
    /// The native mode selector supplies only an E157-frozen, validated candidate.
    /// Create and revalidate the irreversible identity before touching the world
    /// or replacing a host transport. Existing CLI and golden fixtures retain
    /// their old explicit paths and have no achievement-eligible mode tag.
    pub(crate) fn prepare_mode(
        candidate:crate::balancing::freeplay::FrozenFreeplayProfile,
        requested:mode::WorldMode,
        ctx:&crate::test_world::Context,
    )->Result<Self,String>{
        let rules=mode::Rules{seed:candidate.seed(),balancing:candidate.balancing(),volume:Some(candidate.volume()),campaign:candidate.campaign()};
        let preview=mode::ModePreview::inspect(requested,rules,ctx)?;
        let record=mode::ModeRecord::create(&preview,rules,ctx)?;
        crate::game::sandbox::validate_context(Some(&record),ctx)?;
        let seed=candidate.seed().0;
        let (values,volume,campaign,expedition)=candidate.into_parts_with_expedition();
        let expedition=expedition.map(|settings|prepare_fresh_expedition(&values,&volume,settings,&record,ctx)).transpose()?;
        Ok(Self{values,seed,volume:Some(volume),campaign,mode:Some(record),expedition})
    }
    /// Recreate the same genuinely isolated Solo/Host world under a new ID
    /// and irreversible lineage lock. Validation and all expensive placement
    /// happen before the old round or its save namespace is touched.
    pub(crate) fn prepare_sandbox_reset(world:&World,intent:crate::game::sandbox::ResetIntent)->Result<Self,String>{
        let ctx=crate::test_world::for_world(world);
        let old=world.get_resource::<mode::ModeRecord>().ok_or("no current sandbox mode")?;
        use crate::net::sync::NetStatus;
        let status=world.get_resource::<NetStatus>();
        let correct_lane=matches!((intent.role,status),
            (Role::Solo,Some(NetStatus::Offline))|(Role::Host,Some(NetStatus::Waiting|NetStatus::Connected)));
        if !crate::game::sandbox::active(world)||!correct_lane
            ||world.get_resource::<Role>()!=Some(&intent.role)
            ||world.get_resource::<LocalPlayer>().map(|p|p.0)!=Some(PlayerId::HOST)
            ||world.get_resource::<SnapshotEpoch>().map(|e|e.0)!=Some(intent.epoch)
            ||!matches!(world.get_resource::<NextState<GameState>>(),Some(NextState::Unchanged))
            ||old.id()!=intent.world_id{
            return Err("sandbox reset no longer matches the confirmed isolated Solo/Host round".into())
        }
        Self::prepare_sandbox_reset_profile(world,old,ctx)
    }
    // Shared substantive preparation, called only after the actual session
    // owner/lease/epoch gate above. It never writes to the live ECS.
    fn prepare_sandbox_reset_profile(world:&World,old:&mode::ModeRecord,ctx:&crate::test_world::Context)->Result<Self,String>{
        let rules=mode::active_rules(world).ok_or("sandbox rules missing")?;
        let seed=rules.seed.0;
        let values=rules.balancing.clone();
        let volume=rules.volume.cloned().ok_or("sandbox volume missing")?;
        let campaign=rules.campaign.cloned();
        let record=old.reset(rules,ctx)?;
        crate::game::sandbox::validate_context(Some(&record),ctx)?;
        let expedition=world.get_resource::<ExpeditionSettings>().cloned()
            .map(|settings|prepare_fresh_expedition(&values,&volume,settings,&record,ctx)).transpose()?;
        // The non-expedition path uses the same canonical generator as
        // normal LocalRoundPlan::install, without writing any live resource.
        if expedition.is_none(){
            let grid=PlanetGrid::new(volume.radius_m,volume.hex_ziel_m2);
            let base=crate::game::home_base::HomeBase::preview(&grid,&values.homebase);
            let _=crate::planet::volume_round::VolumeRound::new(volume.clone(),&grid,&base)?;
        }
        Ok(Self{values,seed,volume:Some(volume),campaign,mode:Some(record),expedition})
    }
    pub(crate) fn prepare_standard_mode(seed:u64,requested:mode::WorldMode,ctx:&crate::test_world::Context)->Result<Self,String>{
        let candidate=crate::balancing::freeplay::FreeplayDraft::standard(crate::balancing::strata::WorldSeed(seed))?.freeze();
        Self::prepare_mode(candidate,requested,ctx)
    }
    pub(crate) fn mode_id(&self)->Option<mode::WorldId>{self.mode.as_ref().map(mode::ModeRecord::id)}
    pub(crate) fn install(self, world: &mut World, role: Role) -> Result<(), String> {
        if role == Role::Guest {
            return Err("Gast muss den Host-Snapshot laden.".into());
        }
        let checked_mode=if let Some(record)=self.mode.as_ref(){
            let rules=mode::Rules{seed:crate::balancing::strata::WorldSeed(self.seed),balancing:&self.values,volume:self.volume.as_ref(),campaign:self.campaign.as_ref()};
            Some(mode::ModeRecord::restore_snapshot(&record.encode_snapshot()?,rules,crate::test_world::for_world(world))?)
        }else{None};
        crate::game::sandbox::validate_context(checked_mode.as_ref(),crate::test_world::for_world(world))?;
        if let Some(profile) = self.volume {
            if let Some(prepared) = self.expedition {
                let mode = checked_mode.ok_or("E199 expedition requires a validated mode")?;
                return begin_expedition_session(world,role,self.values,profile,self.campaign,mode,prepared);
            }
            begin_volume_session_inner(
                world,
                role,
                PlayerId::HOST,
                self.values,
                profile,
                self.campaign,
            )?;
            if let Some(record)=checked_mode{world.insert_resource(record);}
            crate::game::sandbox::install_round(world,crate::game::sandbox::InstallKind::Fresh)?;
            Ok(())
        } else {
            begin_session(world, role, PlayerId::HOST, self.values, self.seed);
            Ok(())
        }
    }
}
/// New mode-created world. Exact canonical base, gas and E199 layout are
/// preflighted in detached ECS **before** the new-world plan is queued or a
/// host port is rebound. Invalid seed/config/budget leaves old play untouched.
struct PreparedFreshExpedition {
    grid:PlanetGrid,
    home:crate::game::home_base::HomeBase,
    gas:crate::supply::gas::GasNetwork,
    ice:IceWorld,
    discovery:PreparedDiscovery,
    settings:ExpeditionSettings,
    eligible:bool,
}
fn prepare_fresh_expedition(values:&Balancing,profile:&crate::balancing::strata::WorldProfile,
    settings:ExpeditionSettings,mode:&mode::ModeRecord,ctx:&crate::test_world::Context
)->Result<PreparedFreshExpedition,String>{
    use bevy::ecs::system::RunSystemOnce;
    use crate::{game::home_base::HomeBase,supply::gas::GasNetwork};
    let grid=PlanetGrid::new(profile.radius_m,profile.hex_ziel_m2);
    let settings=settings.validated_canonical(grid.radius())?;
    let eligible=expedition_eligible(&settings,grid.radius(),mode,ctx)?;
    let seed=profile.seed.0;
    let mut detached = World::new();
    detached.insert_resource(grid.clone());
    detached.insert_resource(values.clone());
    detached.insert_resource(RoundInfo { seed });
    detached.init_resource::<HomeBase>();
    detached.init_resource::<GasNetwork>();
    detached.run_system_once(crate::game::home_base::setup_base).map_err(|e|e.to_string())?;
    detached.run_system_once(crate::supply::gas::place_fields).map_err(|e|e.to_string())?;
    let round = crate::planet::volume_round::VolumeRound::new(profile.clone(),&grid,detached.resource::<HomeBase>())?;
    let mut ice = IceWorld::new(&grid,values.welt.abschluss_prozent);
    ice.install_volume(round);
    detached.insert_resource(ice);
    crate::supply::gas::prepare_new_volume_fields(&mut detached);
    let prepared = discovery_runtime::prepare_new(settings.discovery.clone(),
        detached.resource::<IceWorld>().volume().unwrap(),&grid,detached.resource::<HomeBase>(),
        detached.resource::<GasNetwork>(), values)?;
    Ok(PreparedFreshExpedition{
        grid, home:detached.remove_resource::<HomeBase>().unwrap(),
        gas:detached.remove_resource::<GasNetwork>().unwrap(),
        ice:detached.remove_resource::<IceWorld>().unwrap(),
        discovery:prepared, settings, eligible,
    })
}
fn begin_expedition_session(
    world:&mut World,role:Role,values:Balancing,profile:crate::balancing::strata::WorldProfile,
    campaign:Option<FrozenCampaignProfile>,mode:mode::ModeRecord,prepared:PreparedFreshExpedition,
)->Result<(),String>{
    let PreparedFreshExpedition{grid,home,gas,ice,discovery,settings,eligible}=prepared;
    let ctx=crate::test_world::for_world(world).clone();
    if eligible!=expedition_eligible(&settings,grid.radius(),&mode,&ctx)?
        || ice.volume().is_none_or(|v|v.profile!=profile)
        || !world.resource::<Replication>().0.iter().any(|r|r.key=="gas"&&r.persist) {
        return Err("E199 preflight scope or registered gas changed".into());
    }
    let seed=profile.seed.0;
    let mut achievement = AchievementState::default();
    // Call the genuine award constructor pre-publication. The next local
    // session epoch is deterministic and any validation failure is harmless.
    let epoch = world.get_resource::<SnapshotEpoch>().map_or(1,|e|e.0.wrapping_add(1));
    if eligible {
        achievement.start_fresh(&mode,&ctx,settings.achievements,None,epoch,role)?;
    }
    begin_session_with_campaign_geometry(world,role,PlayerId::HOST,values,seed,grid,campaign);
    // RoundSetup uses the same deterministic setup_base and gas generator.
    // Install the exact staged resources, not a second random candidate.
    world.insert_resource(home);
    world.insert_resource(gas);
    world.insert_resource(ice);
    world.insert_resource(mode);
    discovery_runtime::install_prepared(world,discovery)?;
    if eligible {
        world.insert_resource(settings.achievements);
        world.insert_resource(achievement);
    }
    world.insert_resource(settings);
    crate::game::sandbox::install_round(world,crate::game::sandbox::InstallKind::Fresh)?;
    Ok(())
}

pub fn begin_new_solo(world: &mut World, seed: u64) -> Result<(), String> {
    LocalRoundPlan::prepare(seed)?.install(world, Role::Solo)
}

pub struct SessionPlugin;

impl Plugin for SessionPlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<GameState>()
            .init_schedule(RoundSetup)
            .insert_resource(Time::<Fixed>::from_hz(TICK_HZ))
            .init_resource::<Role>()
            .init_resource::<LocalPlayer>()
            .init_resource::<SnapshotEpoch>()
            .init_resource::<crate::player::locomotion::WalkInputs>()
            .init_resource::<Outbox>()
            .init_resource::<Inbox>()
            .init_resource::<ToHost>()
            .init_resource::<NextSeq>()
            .init_resource::<TickActions>()
            .init_resource::<TickHits>()
            .init_resource::<TickThaw>()
            .init_resource::<TickVolume>()
            .add_message::<crate::economy::research::ResearchPurchaseIntent>()
            .init_resource::<crate::economy::research::ResearchFeedback>()
            .init_resource::<crate::economy::research::ResearchPurchaseOutcomes>()
            .add_systems(Update, crate::economy::research::local_ui)
            .add_systems(
                FixedUpdate,
                crate::economy::research::apply_actions.in_set(SimSet::Systems),
            )
            .replicate::<RoundInfo>("runde")
            .replicate::<Players>("spieler")
            .replicate::<crate::player::jetpack::Jetpacks>("jetpacks")
            .replicate::<crate::game::home_base::HomeBase>(crate::game::home_base::REPLICA_KEY)
            .add_systems(RoundSetup, crate::game::home_base::setup_base)
            .configure_sets(
                FixedUpdate,
                (
                    SimSet::Input,
                    (
                        SimSet::Movement,
                        SimSet::Systems,
                        SimSet::Tools,
                        SimSet::Thaw,
                        SimSet::Ledger,
                        SimSet::AfterThaw,
                    )
                        .chain()
                        .run_if(simulation_advances),
                    SimSet::Output,
                )
                    .chain()
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(FixedUpdate, begin_tick.in_set(SimSet::Input))
            .add_systems(FixedUpdate, rules::apply_confirmed.after(SimSet::Input).before(SimSet::Movement)
                .run_if(simulation_advances).run_if(in_state(GameState::Playing)))
            .add_systems(
                FixedUpdate,
                crate::tools::thermal::campaign_melt_bonus
                    .after(SimSet::Tools)
                    .before(SimSet::Thaw)
                    .run_if(simulation_advances)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                FixedUpdate,
                discard_stale_purchase_transmissions
                    .after(SimSet::AfterThaw)
                    .before(SimSet::Output)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                FixedUpdate,
                (apply_player_actions, crate::player::locomotion::host_step)
                    .chain()
                    .in_set(SimSet::Movement),
            );
    }
}

/// Erster Schritt in `SimSet::Input`. Netzempfang läuft `.after(begin_tick)`
/// beim Gast und `.before(begin_tick)` beim Host.
pub fn begin_tick(
    role: Res<Role>,
    local: Res<LocalPlayer>,
    mut seq: ResMut<NextSeq>,
    epoch: Option<Res<SnapshotEpoch>>,
    mut outbox: ResMut<Outbox>,
    mut inbox: ResMut<Inbox>,
    mut to_host: ResMut<ToHost>,
    mut actions: ResMut<TickActions>,
    mut hits: ResMut<TickHits>,
    mut thaw: ResMut<TickThaw>,
    mut volume: Option<ResMut<TickVolume>>,
) {
    actions.0.clear();
    hits.0.clear();
    thaw.0.clear();
    if let Some(mut volume) = volume {
        volume.deltas.clear();
        volume.receipt = None;
        volume.contacts.clear();
    }
    let current_epoch = epoch.map_or(0, |e| e.0);
    let stale = outbox.discard_old_purchases(current_epoch, local.0, *role);
    if !stale.is_empty() {
        to_host.0.retain(|action| !stale.contains(&action.order()));
    }
    let mut own = Vec::new();
    // Same assigned guest retry can never consume a fresh sequence. Existing
    // queued/sent input order is preserved; retry precedes new local numbers
    // in this tick to give it the best chance before the host high-water mark.
    let retries = std::mem::take(&mut outbox.retries);
    if *role == Role::Guest {
        for token in retries {
            if let Some(action) = outbox.purchase_action(token) {
                own.push(action.clone());
            }
        }
    }
    for queued in std::mem::take(&mut outbox.queue) {
        seq.0 += 1;
        let action = Action {
            player: local.0,
            seq: seq.0,
            kind: queued.kind,
        };
        if let Some(token) = queued.purchase {
            // Exactly the Action that will enter TickActions/ToHost, not a
            // prediction from button order or the latest receipt's seq.
            if let Some(assignment) = outbox.tracked.get_mut(&token) {
                *assignment = Some(action.clone());
            }
        }
        own.push(action);
    }
    if *role == Role::Guest {
        to_host.0.extend(own);
    } else {
        actions.0.extend(own);
        actions.0.append(&mut inbox.0);
    }
}

/// A guest can install a snapshot between Input and Output of the same tick.
/// Do not send a numbered purchase from the previous scope over the new
/// connection's reset sequence/ledger. Ordinary inputs are untouched.
pub(crate) fn discard_stale_purchase_transmissions(
    role: Res<Role>,
    local: Res<LocalPlayer>,
    epoch: Res<SnapshotEpoch>,
    mut outbox: ResMut<Outbox>,
    mut to_host: ResMut<ToHost>,
) {
    let stale = outbox.discard_old_purchases(epoch.0, local.0, *role);
    if !stale.is_empty() {
        to_host.0.retain(|action| !stale.contains(&action.order()));
    }
}

/// Übernimmt Werkzeugwünsche. Position und Blick werden autoritativ bewegt.
/// Mitfahrer folgen ihrem Fahrzeug
/// (vehicles::fleet), Werkzeugwahl prüft der Shop.
fn apply_player_actions(actions: Res<TickActions>, mut players: ResMut<Players>) {
    for action in &actions.0 {
        let Some(old) = players.get(action.player) else {
            continue;
        };
        let mut new = old.clone();
        match action.kind {
            ActionKind::UseTool { active, from, aim } if from.is_finite() && aim.is_finite() => {
                new.using_tool = active && new.vehicle.is_none();
                new.aim_from = from;
                new.aim = aim;
            }
            _ => continue,
        }
        if *old != new {
            *players.get_mut(action.player).unwrap() = new;
        }
    }
}

#[cfg(test)]
mod sandbox_reset_tests{
    use super::*;
    #[test]
    fn e162_reset_actual_frozen_world_new_slot_keeps_saved_predecessor_bytes(){
        use crate::{balancing::strata::WorldSeed,economy::ledger::Ledger,shop::Inventory,vehicles::fleet::Fleet};
        let fixture=crate::test_world::fixture::Fixture::new(crate::test_world::Mode::Sandbox);
        let ctx=fixture.context();
        let mut a=App::new();
        a.add_plugins((MinimalPlugins,bevy::state::app::StatesPlugin,SessionPlugin,crate::net::sync::SyncPlugin))
            .insert_resource(ctx.clone()).init_resource::<crate::input::Toasts>()
            .replicate::<Ledger>("konto").replicate::<Inventory>("bestand").replicate::<Fleet>("flotte");
        let frozen=crate::save::presets::build(crate::save::presets::PresetKind::TinyWorld,WorldSeed(162)).unwrap().freeze();
        LocalRoundPlan::prepare_mode(frozen,mode::WorldMode::Sandbox,&ctx).unwrap().install(a.world_mut(),Role::Host).unwrap();
        a.world_mut().run_schedule(StateTransition);
        let w=a.world_mut();
        w.resource_mut::<Inventory>().tools.insert("atem".into());
        let spawn=crate::game::home_base::spawn_for(w,PlayerId::HOST);
        w.resource_mut::<Players>().join(PlayerId::HOST,spawn);
        let old=w.resource::<mode::ModeRecord>().clone();
        let epoch=w.resource::<SnapshotEpoch>().0;
        let old_profile=w.resource::<IceWorld>().volume().unwrap().profile.clone();
        let old_values=postcard::to_stdvec(w.resource::<Balancing>()).unwrap();
        let old_path=crate::save::default_path_for_world(w).unwrap();
        // Actual save container in the isolated test profile, never a user save.
        crate::save::save(w,&old_path).unwrap();
        let old_bytes=std::fs::read(&old_path).unwrap();
        w.insert_resource(crate::net::sync::NetStatus::Waiting);
        // No real process lease is active in this shared unit-test process.
        // Production must reject access; test the same deterministic plan
        // generation separately and the actual new-world publication.
        let intent=crate::game::sandbox::ResetIntent{world_id:old.id(),epoch,role:Role::Host};
        assert!(LocalRoundPlan::prepare_sandbox_reset(w,intent).is_err());
        let fresh=LocalRoundPlan::prepare_sandbox_reset_profile(w,&old,&ctx).unwrap();
        assert_ne!(fresh.mode_id(),Some(old.id()));
        assert_eq!(std::fs::read(&old_path).unwrap(),old_bytes);
        fresh.install(w,Role::Host).unwrap();
        w.run_schedule(StateTransition);
        let next=w.resource::<mode::ModeRecord>();
        assert_ne!(next.id(),old.id());
        assert_eq!(next.parent(),Some(old.id()));
        assert_eq!(next.lineage_root(),old.lineage_root());
        assert!(!next.prospectively_eligible());
        assert!(w.resource::<SnapshotEpoch>().0>epoch);
        assert_eq!(w.resource::<IceWorld>().volume().unwrap().profile,old_profile);
        assert_eq!(w.resource::<IceWorld>().volume().unwrap().simulation_tick,0);
        assert_eq!(postcard::to_stdvec(w.resource::<Balancing>()).unwrap(),old_values);
        assert_eq!(std::fs::read(&old_path).unwrap(),old_bytes);
        let new_path=crate::save::default_path_for_world(w).unwrap();
        assert_ne!(old_path,new_path);assert!(!new_path.exists());
    }
}
