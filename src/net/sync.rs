//! Snapshot, Deltas und Wiedereinstieg.
//!
//! Host: empfängt vor `begin_tick`, sendet in `SimSet::Output`. Ein neuer Gast
//! bekommt am Ende des Ticks einen Snapshot, danach lückenlos nummerierte Deltas.
//! Gast: wartet im Menü (`Update`) auf den Snapshot, spielt im Spiel nach
//! `begin_tick` alle Deltas der Reihe nach ab. Fehlt eines, verwirft er alles
//! bis zu einem frischen Snapshot.

use super::{
    systems::StateSender,
    transport::{Transport, TransportEvent},
};
use crate::{
    balancing::{self, Balancing},
    game::round::spawn_pose,
    input::Toasts,
    planet::{grid::PlanetGrid, ice::IceWorld},
    save::{self, SaveNotice},
    session::{types::*, *},
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::VecDeque,
    hash::{BuildHasher, Hasher, RandomState},
    path::PathBuf,
};

/// Ohne Änderungen kommt trotzdem jede Sekunde ein leeres Delta.
const HEARTBEAT_TICKS: u32 = 30;
/// Mindestabstand zweier Snapshots an denselben Gast.
const SNAPSHOT_PAUSE_TICKS: u32 = 30;
const MAX_GUEST_MESSAGE: usize = 64 << 10;
const MAX_GUEST_MESSAGES: usize = 1024;
/// Einzelaufträge des Gasts pro Tick. Dauerzustände zählen nicht, dort bleibt
/// nur der neueste.
const MAX_GUEST_ORDERS: usize = 32;
const MAX_KEY_LEN: usize = 64;

/// Lokaler Verbindungsstand für die Oberfläche.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub enum NetStatus {
    #[default]
    Offline,
    /// Host wartet auf den Gast
    Waiting,
    Connecting,
    Connected,
    Lost(String),
}

/// Aufträge aus dem Menü (E12) an die Verbindung (E11).
#[derive(Resource, Default)]
pub struct NetRequests(pub Vec<NetRequest>);

#[derive(Clone, Debug, PartialEq)]
pub enum NetRequest {
    Host {
        port: u16,
    },
    Join {
        address: String,
        code: String,
    },
    NewInvite,
    Save {
        path: Option<PathBuf>,
        exit_after: bool,
    },
    Load {
        path: Option<PathBuf>,
        port: Option<u16>,
    },
    /// Verbindung schließen und zurück ins Menü
    Leave,
}

/// Anzeigewerte des Hosts für das Menü.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct HostInfo {
    pub port: Option<u16>,
    pub code: Option<String>,
}

// ------------------------------------------------------------- Nachrichten

#[derive(Serialize, Deserialize)]
enum HostMessage {
    Snapshot(Box<GameSnapshot>),
    Delta(WorldDelta),
}

#[derive(Serialize, Deserialize)]
enum GuestMessage {
    Actions(Vec<Action>),
    Resync,
}

/// Die Protokollnummer steht unkodiert vorn, damit auch eine Gegenseite mit
/// anderem Aufbau sie versteht.
fn encode<T: Serialize>(message: &T) -> Vec<u8> {
    postcard::to_extend(message, PROTOCOL.to_le_bytes().to_vec())
        .expect("Nachricht nicht serialisierbar")
}

fn decode<T: DeserializeOwned>(data: &[u8]) -> Result<T, String> {
    let (version, body) = data
        .split_first_chunk::<4>()
        .ok_or("Unverständliche Nachricht der Gegenseite")?;
    check_protocol(u32::from_le_bytes(*version))?;
    postcard::from_bytes(body).map_err(|e| {
        format!("Unverständliche Nachricht ({e}). Haben beide dieselbe Version des Spiels?")
    })
}

fn check_protocol(theirs: u32) -> Result<(), String> {
    if theirs == PROTOCOL {
        return Ok(());
    }
    Err(format!(
        "Die Spielversionen passen nicht zusammen (Protokoll {theirs}, hier {PROTOCOL}). \
         Bitte bei beiden dieselbe Version starten."
    ))
}

// ------------------------------------------------------------ Reihenfolge

#[derive(Debug, PartialEq)]
enum Verdict {
    Apply,
    /// Schon enthalten, oder ein Snapshot ist unterwegs
    Ignore,
    /// Es fehlt etwas: genau einmal je Lücke
    Gap,
}

/// Lückenerkennung beim Gast. `None` = wartet auf einen Snapshot.
#[derive(Default)]
struct SeqTracker(Option<u64>);

impl SeqTracker {
    fn snapshot(&mut self, seq: u64) {
        self.0 = Some(seq);
    }

    fn delta(&mut self, seq: u64) -> Verdict {
        match self.0 {
            Some(last) if seq == last.wrapping_add(1) => {
                self.0 = Some(seq);
                Verdict::Apply
            }
            Some(last) if seq > last => {
                self.0 = None;
                Verdict::Gap
            }
            _ => Verdict::Ignore,
        }
    }
}

/// Nimmt eine Action des Gasts in die Inbox auf. Absender ist immer der Gast,
/// egal was er behauptet. Wiederholte Nummern und Überzähliges fallen weg.
fn accept_action(inbox: &mut Vec<Action>, last_seq: &mut u32, mut action: Action) -> bool {
    let key = match &action.kind {
        ActionKind::SelectTool(key) => key.as_str(),
        ActionKind::Buy { item, .. } => item.key.as_str(),
        _ => "",
    };
    if action.seq <= *last_seq || key.len() > MAX_KEY_LEN {
        return false;
    }
    action.player = PlayerId::GUEST;
    if action.kind.is_continuous() {
        let kind = std::mem::discriminant(&action.kind);
        inbox.retain(|old| std::mem::discriminant(&old.kind) != kind);
    } else if inbox.iter().filter(|a| !a.kind.is_continuous()).count() >= MAX_GUEST_ORDERS {
        return false;
    }
    *last_seq = action.seq;
    inbox.push(action);
    true
}

/// Lässt das Fahrzeug eines verschwundenen Gasts anhalten und gibt den Sitz frei.
/// Nummer 0 vergibt `begin_tick` nie, sie kollidiert also mit keinem Auftrag.
fn release_guest(inbox: &mut Vec<Action>) {
    inbox.clear();
    inbox.extend(
        [
            ActionKind::Drive(DriveIntent::default()),
            ActionKind::ExitVehicle,
        ]
        .map(|kind| Action {
            player: PlayerId::GUEST,
            seq: 0,
            kind,
        }),
    );
}

// -------------------------------------------------------------- Verbindung

#[derive(Resource, Default)]
struct NetLink {
    transport: Option<Transport>,
    /// Abgeholt, aber noch nicht verarbeitet
    events: VecDeque<TransportEvent>,
    host: HostLink,
    guest: GuestLink,
}

#[derive(Default)]
struct HostLink {
    guest_present: bool,
    wants_snapshot: bool,
    /// Ticks, bis wieder ein Snapshot erlaubt ist
    snapshot_pause: u32,
    /// Letzte vergebene Deltanummer
    seq: u64,
    /// Letzte Eingabenummer des Gasts
    guest_seq: u32,
    idle_ticks: u32,
    states: StateSender,
}

#[derive(Default)]
struct GuestLink {
    connected: bool,
    /// Mindestens ein Snapshot dieser Verbindung ist eingespielt
    ready: bool,
    order: SeqTracker,
}

impl NetLink {
    fn replace(&mut self, transport: Option<Transport>) {
        if let Some(mut old) = self.transport.take() {
            old.close();
        }
        *self = Self {
            transport,
            ..default()
        };
    }

    fn poll(&mut self) {
        if let Some(transport) = &mut self.transport {
            self.events.extend(transport.poll());
        }
    }

    fn is_host(&self) -> bool {
        self.transport.as_ref().is_some_and(Transport::is_host)
    }

    fn is_guest(&self) -> bool {
        self.transport.as_ref().is_some_and(|t| !t.is_host())
    }

    fn send<T: Serialize>(&self, message: &T) {
        if let Some(transport) = &self.transport {
            transport.send(encode(message));
        }
    }

    fn host_info(&self) -> HostInfo {
        self.transport
            .as_ref()
            .filter(|t| t.is_host())
            .map(|t| HostInfo {
                port: t.local_port(),
                code: t.invite_code(),
            })
            .unwrap_or_default()
    }
}

fn set_status(world: &mut World, status: NetStatus) {
    world.resource_mut::<NetStatus>().set_if_neq(status);
}

fn toast(world: &mut World, text: impl Into<String>) {
    world.resource_mut::<Toasts>().0.push(text.into());
}

fn is_playing(world: &World) -> bool {
    *world.resource::<State<GameState>>().get() == GameState::Playing
}

fn to_menu(world: &mut World) {
    let playing = is_playing(world);
    let mut next = world.resource_mut::<NextState<GameState>>();
    if playing {
        next.set(GameState::Menu);
    } else {
        // Eine eben begonnene Runde zurücknehmen
        next.reset();
    }
    world.insert_resource(Role::Solo);
}

// ------------------------------------------------------ Aufträge vom Menü

fn handle_requests(world: &mut World) {
    if world.resource::<NetRequests>().0.is_empty() {
        return;
    }
    let requests = std::mem::take(&mut world.resource_mut::<NetRequests>().0);
    world.resource_scope(|world, mut link: Mut<NetLink>| {
        for request in requests {
            match request {
                NetRequest::Host { port } => {
                    // Erst schließen, sonst blockiert der eigene alte Port.
                    link.replace(None);
                    match start_host(port) {
                        Ok((transport, values)) => {
                            link.replace(Some(transport));
                            let seed = RandomState::new().build_hasher().finish();
                            begin_session(world, Role::Host, PlayerId::HOST, values, seed);
                            set_status(world, NetStatus::Waiting);
                        }
                        Err(reason) => set_status(world, NetStatus::Lost(reason)),
                    }
                }
                NetRequest::Join { address, code } => {
                    if link.host.guest_present {
                        guest_left(world, &mut link.host, "Der Host tritt woanders bei");
                    }
                    link.replace(None);
                    link.replace(Some(Transport::join(&address, &code)));
                    set_status(world, NetStatus::Connecting);
                }
                NetRequest::Save { path, exit_after } => {
                    let result = save::path_or_default(path).and_then(|path| {
                        save::save(world, &path)?;
                        Ok(format!("Spielstand gespeichert: {}", path.display()))
                    });
                    let successful = result.is_ok();
                    save_result(world, result);
                    if successful && exit_after {
                        world.write_message(AppExit::Success);
                    }
                }
                NetRequest::Load { path, port } => {
                    let result = load_saved_round(world, &mut link, path, port);
                    save_result(world, result);
                }
                NetRequest::NewInvite => {
                    if let Some(transport) = &mut link.transport {
                        transport.new_invite();
                    }
                }
                NetRequest::Leave => {
                    link.replace(None);
                    to_menu(world);
                    set_status(world, NetStatus::Offline);
                }
            }
        }
        let info = link.host_info();
        world.resource_mut::<HostInfo>().set_if_neq(info);
    });
}

fn save_result(world: &mut World, result: Result<String, String>) {
    let text = match result {
        Ok(info) => {
            info!("{info}");
            info
        }
        Err(error) => {
            warn!("{error}");
            error
        }
    };
    world.resource_mut::<SaveNotice>().0 = Some(text);
}

fn load_saved_round(
    world: &mut World,
    link: &mut NetLink,
    path: Option<PathBuf>,
    port: Option<u16>,
) -> Result<String, String> {
    // Ein laufendes Spiel bleibt stets unangetastet. Laden ist bewusst
    // im Hauptmenü verfügbar (vorher kann die Runde gespeichert werden).
    if is_playing(world)
        || *world.resource::<Role>() == Role::Guest
        || !matches!(
            world.resource::<NextState<GameState>>(),
            NextState::Unchanged
        )
    {
        return Err("Zum Laden zuerst ins Hauptmenü zurückkehren.".into());
    }
    let path = save::path_or_default(path)?;
    let prepared = save::load(world, &path)?;
    // Erst Datei UND Port vollständig prüfen. Dann Verbindung und Runde ersetzen.
    let transport = port.map(Transport::host).transpose()?;
    let role = if transport.is_some() {
        Role::Host
    } else {
        Role::Solo
    };
    link.replace(transport);
    prepared.install(world, role);
    set_status(
        world,
        if role == Role::Host {
            NetStatus::Waiting
        } else {
            NetStatus::Offline
        },
    );
    let text = format!("Spielstand geladen: {}", path.display());
    toast(world, text.clone());
    Ok(text)
}

fn start_host(port: u16) -> Result<(Transport, Balancing), String> {
    // Wie `Balancing::load`, aber ein Tippfehler in der Datei beendet das Spiel nicht.
    let text = std::fs::read_to_string(balancing::PATH)
        .map_err(|e| format!("{} konnte nicht gelesen werden: {e}", balancing::PATH))?;
    let values =
        Balancing::parse(&text).map_err(|e| format!("Fehler in {}: {e}", balancing::PATH))?;
    Ok((Transport::host(port)?, values))
}

// -------------------------------------------------------------------- Host

fn host_receive(world: &mut World) {
    if !world.resource::<NetLink>().is_host() {
        return;
    }
    world.resource_scope(|world, mut link: Mut<NetLink>| {
        link.poll();
        let mut messages = 0;
        while let Some(event) = link.events.pop_front() {
            match event {
                TransportEvent::Connected => guest_joined(world, &mut link.host),
                TransportEvent::Disconnected { reason } => {
                    guest_left(world, &mut link.host, &reason);
                }
                TransportEvent::Error(text) => toast(world, text),
                TransportEvent::Message(data) => {
                    messages += 1;
                    if messages <= MAX_GUEST_MESSAGES && data.len() <= MAX_GUEST_MESSAGE {
                        guest_message(world, &mut link.host, &data);
                    }
                }
            }
        }
        let info = link.host_info();
        world.resource_mut::<HostInfo>().set_if_neq(info);
    });
}

fn guest_joined(world: &mut World, host: &mut HostLink) {
    let spawn = spawn_pose(world.resource::<PlanetGrid>(), PlayerId::GUEST);
    world.resource_mut::<Players>().join(PlayerId::GUEST, spawn);
    let radius = world.resource::<PlanetGrid>().radius();
    if let Some(p) = world.resource_mut::<Players>().get_mut(PlayerId::GUEST) {
        p.reset_motion(radius);
    }
    world
        .resource_mut::<crate::player::locomotion::WalkInputs>()
        .remove(PlayerId::GUEST);
    if let Some(mut f) = world.get_resource_mut::<crate::shop::PurchaseFeedback>() {
        f.0.remove(&PlayerId::GUEST);
    }
    // Alte Gast-Aufträge dürfen nicht nach dem Neustart erneut abgerechnet werden.
    // Die synthetische Sitzfreigabe (seq 0) bleibt für den nächsten Tick erhalten.
    world
        .resource_mut::<Inbox>()
        .0
        .retain(|a| a.player != PlayerId::GUEST || a.seq == 0);
    world
        .resource_mut::<crate::economy::ledger::Ledger>()
        .forget_orders(PlayerId::GUEST);
    // (die Eingabenummern des Gasts beginnen wieder bei 1)
    host.guest_seq = 0;
    host.guest_present = true;
    host.wants_snapshot = true;
    host.snapshot_pause = 0;
    set_status(world, NetStatus::Connected);
    toast(world, "Mitspieler ist beigetreten");
}

fn guest_left(world: &mut World, host: &mut HostLink, reason: &str) {
    host.guest_present = false;
    host.wants_snapshot = false;
    release_guest(&mut world.resource_mut::<Inbox>().0);
    let radius = world.resource::<PlanetGrid>().radius();
    if let Some(guest) = world.resource_mut::<Players>().get_mut(PlayerId::GUEST) {
        guest.connected = false;
        guest.using_tool = false;
        guest.reset_motion(radius);
    }
    world
        .resource_mut::<crate::player::locomotion::WalkInputs>()
        .remove(PlayerId::GUEST);
    if let Some(mut f) = world.get_resource_mut::<crate::shop::PurchaseFeedback>() {
        f.0.remove(&PlayerId::GUEST);
    }
    if let Some(mut pings) = world.get_resource_mut::<crate::game::pings::Pings>() {
        pings.0.remove(&PlayerId::GUEST);
    }
    set_status(world, NetStatus::Waiting);
    toast(world, format!("Mitspieler getrennt: {reason}"));
}

fn guest_message(world: &mut World, host: &mut HostLink, data: &[u8]) {
    // Unverständliches verwerfen. Bei falscher Version meldet sich der Gast
    // selbst ab, sobald er den Snapshot sieht.
    match decode(data) {
        Ok(GuestMessage::Resync) => host.wants_snapshot = true,
        Ok(GuestMessage::Actions(actions)) => {
            let inbox = &mut world.resource_mut::<Inbox>().0;
            for action in actions {
                accept_action(inbox, &mut host.guest_seq, action);
            }
        }
        Err(reason) => debug!("Nachricht des Gasts verworfen: {reason}"),
    }
}

/// Ende des Ticks: Snapshot und Delta enthalten damit immer ganze Ticks.
fn host_send(world: &mut World) {
    if !world.resource::<NetLink>().host.guest_present {
        return;
    }
    world.resource_scope(|world, mut link: Mut<NetLink>| {
        let host = &mut link.host;
        host.snapshot_pause = host.snapshot_pause.saturating_sub(1);
        if host.wants_snapshot {
            // Bis zum Snapshot würde der Gast Deltas ohnehin verwerfen.
            if host.snapshot_pause > 0 {
                return;
            }
            host.wants_snapshot = false;
            host.snapshot_pause = SNAPSHOT_PAUSE_TICKS;
            host.idle_ticks = 0;
            let snapshot = GameSnapshot {
                protocol: PROTOCOL,
                seq: host.seq,
                you: PlayerId::GUEST,
                balancing: world.resource::<Balancing>().clone(),
                ice: world.resource::<IceWorld>().encode(),
                states: host.states.snapshot(world),
            };
            link.send(&HostMessage::Snapshot(Box::new(snapshot)));
            return;
        }
        let states = host.states.changes(world);
        let hits = world.resource::<TickHits>().0.clone();
        let thaw = world.resource::<TickThaw>().0.clone();
        host.idle_ticks += 1;
        if states.is_empty()
            && hits.is_empty()
            && thaw.is_empty()
            && host.idle_ticks < HEARTBEAT_TICKS
        {
            return;
        }
        host.idle_ticks = 0;
        host.seq += 1;
        let delta = WorldDelta {
            seq: host.seq,
            hits,
            thaw,
            states,
        };
        link.send(&HostMessage::Delta(delta));
    });
}

// -------------------------------------------------------------------- Gast

/// Im Menü: verbinden und auf den ersten Snapshot warten. Was danach schon
/// eingetroffen ist, bleibt für den ersten Tick liegen.
fn guest_receive_in_menu(world: &mut World) {
    if world.resource::<NetLink>().is_guest() && !is_playing(world) {
        guest_receive(world, true);
    }
}

fn guest_receive_in_tick(world: &mut World) {
    if world.resource::<NetLink>().is_guest() {
        guest_receive(world, false);
    }
}

fn guest_receive(world: &mut World, in_menu: bool) {
    world.resource_scope(|world, mut link: Mut<NetLink>| {
        link.poll();
        loop {
            // Runde beginnt mit dem nächsten Bild
            if in_menu
                && !matches!(
                    world.resource::<NextState<GameState>>(),
                    NextState::Unchanged
                )
            {
                return;
            }
            let Some(event) = link.events.pop_front() else {
                return;
            };
            let result = match event {
                TransportEvent::Connected => {
                    link.guest.connected = true;
                    Ok(())
                }
                TransportEvent::Message(data) => host_message(world, &mut link, &data),
                TransportEvent::Disconnected { reason } => Err(reason),
                // Vor `Connected` ist der Beitritt damit gescheitert.
                TransportEvent::Error(text) if !link.guest.connected => Err(text),
                TransportEvent::Error(text) => {
                    toast(world, text);
                    Ok(())
                }
            };
            if let Err(reason) = result {
                link.replace(None);
                host_lost(world, reason);
                return;
            }
        }
    });
}

/// Die Welt bleibt sichtbar, aber niemand arbeitet mehr sichtbar weiter.
fn host_lost(world: &mut World, reason: String) {
    if let Some(mut pings) = world.get_resource_mut::<crate::game::pings::Pings>() {
        pings.0.clear();
    }
    if *world.resource::<Role>() == Role::Guest {
        for player in &mut world.resource_mut::<Players>().0 {
            player.using_tool = false;
            player.connected = false;
        }
    }
    set_status(world, NetStatus::Lost(reason));
}

/// `Err` beendet die Verbindung.
fn host_message(world: &mut World, link: &mut NetLink, data: &[u8]) -> Result<(), String> {
    match decode(data)? {
        HostMessage::Snapshot(snapshot) => {
            let seq = snapshot.seq;
            apply_snapshot(world, *snapshot)?;
            link.guest.order.snapshot(seq);
            link.guest.ready = true;
            info!("Koop-Snapshot {seq} erfolgreich uebernommen");
            set_status(world, NetStatus::Connected);
        }
        HostMessage::Delta(delta) => {
            let complete = match link.guest.order.delta(delta.seq) {
                Verdict::Ignore => return Ok(()),
                Verdict::Gap => false,
                Verdict::Apply => apply_delta(world, delta)
                    .inspect_err(|e| warn!("Delta nicht anwendbar: {e}"))
                    .is_ok(),
            };
            if !complete {
                link.guest.order = SeqTracker::default();
                link.send(&GuestMessage::Resync);
            }
        }
    }
    Ok(())
}

fn apply_delta(world: &mut World, delta: WorldDelta) -> Result<(), String> {
    world.resource_scope(|world, mut ice: Mut<IceWorld>| {
        if !delta.hits.is_empty() || !delta.thaw.is_empty() {
            ice.replay(world.resource::<PlanetGrid>(), &delta.hits, &delta.thaw);
        }
    });
    world.resource_mut::<TickHits>().0.extend(delta.hits);
    world.resource_mut::<TickThaw>().0.extend(delta.thaw);
    Replication::apply(world, &delta.states)
}

fn apply_snapshot(world: &mut World, snapshot: GameSnapshot) -> Result<(), String> {
    check_protocol(snapshot.protocol)?;
    snapshot
        .balancing
        .validate()
        .map_err(|e| format!("Ungültige Rundenwerte des Hosts: {e}"))?;
    let info: RoundInfo = snapshot
        .states
        .iter()
        .find(|state| state.key == "runde")
        .and_then(|state| postcard::from_bytes(&state.data).ok())
        .ok_or("Dem Spielstand des Hosts fehlen die Rundendaten")?;

    let resumed = same_round(world, &snapshot, &info);
    if !resumed {
        let values = snapshot.balancing;
        begin_session(world, Role::Guest, snapshot.you, values, info.seed);
    }
    let applied = world
        .resource_scope(|world, mut ice: Mut<IceWorld>| {
            ice.decode(world.resource::<PlanetGrid>(), &snapshot.ice)
        })
        .and_then(|()| Replication::apply(world, &snapshot.states))
        .map_err(|e| format!("Der Spielstand des Hosts ist nicht lesbar: {e}"));
    if applied.is_err() && !resumed {
        to_menu(world);
    }
    if applied.is_ok()
        && let Some(mut epoch) = world.get_resource_mut::<SnapshotEpoch>()
    {
        epoch.0 = epoch.0.wrapping_add(1);
    }
    applied
}

/// Läuft hier schon genau diese Runde? Dann bleiben Kamera und Pose stehen.
fn same_round(world: &World, snapshot: &GameSnapshot, info: &RoundInfo) -> bool {
    is_playing(world)
        && *world.resource::<Role>() == Role::Guest
        && world.resource::<LocalPlayer>().0 == snapshot.you
        && world.resource::<RoundInfo>().seed == info.seed
        && postcard::to_stdvec(world.resource::<Balancing>()).ok()
            == postcard::to_stdvec(&snapshot.balancing).ok()
}

fn guest_send(role: Res<Role>, link: Res<NetLink>, mut to_host: ResMut<ToHost>) {
    if *role != Role::Guest || to_host.0.is_empty() {
        return;
    }
    // Ohne Verbindung verfallen Eingaben, statt später nachgeholt zu werden.
    let actions = std::mem::take(&mut to_host.0);
    if link.guest.ready {
        link.send(&GuestMessage::Actions(actions));
    }
}

pub struct SyncPlugin;

impl Plugin for SyncPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NetStatus>()
            .init_resource::<NetRequests>()
            .init_resource::<HostInfo>()
            .init_resource::<NetLink>()
            .init_resource::<SaveNotice>()
            .add_systems(Update, (handle_requests, guest_receive_in_menu).chain())
            // `begin_tick` läuft in `SimSet::Input`: Der Host legt vorher in die
            // Inbox, der Gast füllt danach die frisch geleerten Treffer.
            .add_systems(
                FixedUpdate,
                (
                    host_receive.before(SimSet::Input),
                    guest_receive_in_tick
                        .after(SimSet::Input)
                        .before(SimSet::Movement),
                )
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(FixedUpdate, (host_send, guest_send).in_set(SimSet::Output));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(seq: u32, kind: ActionKind) -> Action {
        Action {
            player: PlayerId::HOST,
            seq,
            kind,
        }
    }

    #[test]
    fn luecke_verwirft_bis_zum_snapshot() {
        let mut order = SeqTracker::default();
        assert_eq!(order.delta(1), Verdict::Ignore);
        order.snapshot(4);
        assert_eq!(order.delta(4), Verdict::Ignore);
        assert_eq!(order.delta(5), Verdict::Apply);
        assert_eq!(order.delta(7), Verdict::Gap);
        assert_eq!(order.delta(8), Verdict::Ignore);
        order.snapshot(8);
        assert_eq!(order.delta(9), Verdict::Apply);
    }

    #[test]
    fn gast_kann_sich_nicht_als_host_ausgeben_oder_wiederholen() {
        let (mut inbox, mut last) = (Vec::new(), 0);
        let enter = ActionKind::EnterVehicle(VehicleId(1));
        assert!(accept_action(
            &mut inbox,
            &mut last,
            action(1, enter.clone())
        ));
        assert!(!accept_action(
            &mut inbox,
            &mut last,
            action(1, enter.clone())
        ));
        assert_eq!(inbox[0].player, PlayerId::GUEST);
        for seq in 2..200 {
            accept_action(&mut inbox, &mut last, action(seq, enter.clone()));
        }
        assert_eq!(inbox.len(), MAX_GUEST_ORDERS);
        for seq in 200..210 {
            let drive = ActionKind::Drive(DriveIntent::default());
            assert!(accept_action(&mut inbox, &mut last, action(seq, drive)));
        }
        assert_eq!(inbox.len(), MAX_GUEST_ORDERS + 1);
    }

    #[test]
    fn fremde_version_und_muell_ergeben_fehler() {
        let mut data = encode(&GuestMessage::Resync);
        assert!(matches!(decode(&data), Ok(GuestMessage::Resync)));
        data[0] ^= 1;
        assert!(decode::<GuestMessage>(&data).is_err());
        assert!(decode::<HostMessage>(&[1, 0]).is_err());
        let mut junk = PROTOCOL.to_le_bytes().to_vec();
        junk.extend([0xff; 40]);
        assert!(decode::<HostMessage>(&junk).is_err());
    }
}
