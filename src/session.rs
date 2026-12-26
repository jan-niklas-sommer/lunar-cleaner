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

pub mod types;

use bevy::{
    ecs::{change_detection::Tick, schedule::ScheduleLabel},
    prelude::*,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use types::*;

use crate::{
    balancing::Balancing,
    planet::{grid::PlanetGrid, ice::IceWorld},
};

pub const TICK_HZ: f64 = 30.0;
pub const PROTOCOL: u32 = 4;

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

/// Eingaben des lokalen Spielers bis zum nächsten Tick.
#[derive(Resource, Default)]
pub struct Outbox(Vec<ActionKind>);

impl Outbox {
    /// Dauerzustände ersetzen ihren Vorgänger, Aufträge werden angehängt.
    pub fn push(&mut self, kind: ActionKind) {
        if kind.is_continuous()
            && let Some(old) = self
                .0
                .iter_mut()
                .find(|old| std::mem::discriminant(*old) == std::mem::discriminant(&kind))
        {
            *old = kind;
        } else {
            self.0.push(kind);
        }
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

#[derive(Resource,Default)]
pub struct TickVolume { pub deltas:Vec<crate::planet::excavation::VolumeDelta>, pub receipt:Option<crate::economy::volume::VolumeReceipt>, pub contacts:Vec<crate::planet::excavation::VolumeContactSample> }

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
        self.states.get_resource::<T>().unwrap_or_else(|| current.resource::<T>())
    }
}

impl Replication {
    pub(crate) fn prepare_changes(world: &World, blobs: &[StateBlob]) -> Result<PreparedChanges, String> {
        let registered = &world.resource::<Self>().0;
        if blobs.len() > registered.len() {
            return Err("Zu viele Zustände im Delta.".into());
        }
        let mut keys = Vec::new();
        let mut states = World::new();
        for blob in blobs {
            let state = registered.iter().find(|state| state.key == blob.key)
                .ok_or_else(|| format!("Unbekannter Zustand {}", blob.key))?;
            if keys.contains(&state.key) { return Err(format!("Doppelter Zustand {}", blob.key)); }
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
    world:&mut World, role:Role, player:PlayerId, balancing:Balancing,
    profile:crate::balancing::strata::WorldProfile,
)->Result<(),String> {
    let grid=PlanetGrid::new(balancing.welt.radius_m as f64,balancing.welt.hex_ziel_m2);
    let home=crate::game::home_base::HomeBase::preview(&grid,&balancing.homebase);
    // Stage before mutating existing resources. For a fresh round the canonical
    // HomeBase anchor is verified again after RoundSetup.
    let mut volume=crate::planet::volume_round::VolumeRound::new(profile.clone(),&grid,&home)?;
    let _=volume.strata.baseline(&grid,&volume.relief)
        .initial_field(grid.hex_at(home.anchor));
    begin_session_with_geometry(world,role,player,balancing,profile.seed.0,grid);
    let actual=world.resource::<crate::game::home_base::HomeBase>();
    if actual.anchor!=home.anchor {
        volume=crate::planet::volume_round::VolumeRound::new(profile,world.resource::<PlanetGrid>(),actual)?;
    }
    install_prepared_volume(world,volume);
    crate::supply::gas::prepare_new_volume_fields(world);
    Ok(())
}
pub fn install_prepared_volume(world:&mut World, volume:crate::planet::volume_round::VolumeRound) {
    world.resource_mut::<IceWorld>().install_volume(volume);
}
pub fn volume_requested()->bool {
    std::env::args().any(|a|a=="--volume") || std::env::var("EISPLANET_VOLUME").is_ok_and(|v|v=="1")
}
pub fn begin_new_solo(world:&mut World,seed:u64)->Result<(),String>{
    let (b,s)=Balancing::load_bundle(crate::balancing::PATH)?;
    if volume_requested(){
        let s=s.ok_or("Volumenmodus benötigt [eisschichten] in balancing.toml")?;
        let p=s.freeze(crate::balancing::strata::WorldSeed(seed),&b.welt)?;
        begin_volume_session(world,Role::Solo,PlayerId::HOST,b,p)
    }else{
        begin_session(world,Role::Solo,PlayerId::HOST,b,seed);Ok(())
    }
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
    if let Some(mut volume)=volume { volume.deltas.clear(); volume.receipt=None; volume.contacts.clear(); }
    let own = outbox.0.drain(..).map(|kind| {
        seq.0 += 1;
        Action {
            player: local.0,
            seq: seq.0,
            kind,
        }
    });
    if *role == Role::Guest {
        to_host.0.extend(own);
    } else {
        actions.0.extend(own);
        actions.0.append(&mut inbox.0);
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
