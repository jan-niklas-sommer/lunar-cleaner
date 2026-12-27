//! Snapshot, Deltas und Wiedereinstieg.
//!
//! Host: empfängt vor `begin_tick`, sendet in `SimSet::Output`. Ein neuer Gast
//! bekommt am Ende des Ticks einen Snapshot, danach lückenlos nummerierte Deltas.
//! Gast: wartet im Menü (`Update`) auf den Snapshot, spielt im Spiel nach
//! `begin_tick` alle Deltas der Reihe nach ab. Fehlt eines, verwirft er alles
//! bis zu einem frischen Snapshot.

use super::{
    depth_sync::{self, GuestDepth, GuestFrame, HostDepth, HostFrame},
    systems::StateSender,
    transport::{Transport, TransportEvent},
};
use crate::{
    balancing::{self, Balancing},
    game::home_base,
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

#[path = "sync/pose.rs"]
pub(super) mod pose;
#[path = "sync/save_worker.rs"]
mod save_worker;
use pose::{PoseFrame, PoseId};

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
    HostMode { port:u16, id:crate::session::mode::WorldId },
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

/// Native menu prepares and validates the whole candidate before the
/// existing host transport is rebound. The queued ID prevents stale clicks
/// from consuming a different profile. This is purely local, never wire data.
#[derive(Resource)]
struct PendingModeHost{ id:crate::session::mode::WorldId, plan:LocalRoundPlan }
pub(crate) fn queue_mode_host(world:&mut World,port:u16,plan:LocalRoundPlan)->Result<(),String>{
    let id=plan.mode_id().ok_or("missing validated explicit host mode")?;
    if *world.resource::<State<GameState>>().get()!=GameState::Menu||world.contains_resource::<PendingModeHost>()||
        !matches!(world.resource::<NextState<GameState>>(),NextState::Unchanged){
        return Err("finish the current round or mode selection first".into())
    }
    world.insert_resource(PendingModeHost{id,plan});
    world.resource_mut::<NetRequests>().0.push(NetRequest::HostMode{port,id});
    Ok(())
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
    Volume(HostFrame),
    Pose(PoseFrame),
}

#[derive(Serialize, Deserialize)]
enum GuestMessage {
    Actions(Vec<Action>),
    Resync,
    Volume(GuestFrame),
    PoseAck(PoseId),
}

/// Die Protokollnummer steht unkodiert vorn, damit auch eine Gegenseite mit
/// anderem Aufbau sie versteht.
fn encode<T: Serialize>(message: &T) -> Vec<u8> {
    postcard::to_extend(
        message,
        crate::test_world::network_protocol(PROTOCOL)
            .to_le_bytes()
            .to_vec(),
    )
    .expect("Nachricht nicht serialisierbar")
}

fn decode<T: DeserializeOwned>(data: &[u8]) -> Result<T, String> {
    let (version, body) = data
        .split_first_chunk::<4>()
        .ok_or("Unverständliche Nachricht der Gegenseite")?;
    check_protocol(u32::from_le_bytes(*version))?;
    let (message, tail) = postcard::take_from_bytes(body).map_err(|e| {
        format!("Unverständliche Nachricht ({e}). Haben beide dieselbe Version des Spiels?")
    })?;
    if !tail.is_empty() {
        return Err("Überzählige Daten in der Netznachricht.".into());
    }
    Ok(message)
}

fn check_protocol(theirs: u32) -> Result<(), String> {
    let expected = crate::test_world::network_protocol(PROTOCOL);
    if theirs == expected {
        return Ok(());
    }
    Err(format!(
        "Die Spielversionen passen nicht zusammen (Protokoll {theirs}, hier {expected}). \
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
    depth: HostDepth,
}

#[derive(Default)]
struct GuestLink {
    connected: bool,
    /// Mindestens ein Snapshot dieser Verbindung ist eingespielt
    ready: bool,
    order: SeqTracker,
    depth: GuestDepth,
    resync_failures: u8,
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

    fn send_depth(&mut self, frame: HostFrame) {
        let bytes = encode(&HostMessage::Volume(frame));
        self.host.depth.bytes = self.host.depth.bytes.saturating_add(bytes.len());
        if let Some(transport) = &self.transport {
            transport.send(bytes);
        }
    }

    fn send_pose(&mut self, frame: PoseFrame) {
        let id = frame.id;
        let bytes = encode(&HostMessage::Pose(frame));
        if bytes.len() > pose::MAX_POSE_BYTES {
            warn!("Positionsstrom überschreitet das Byte-Limit.");
            self.host.depth.pose_ack(id);
            return;
        }
        if let Some(transport) = &self.transport {
            transport.send(bytes);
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
    crate::game::sandbox::clear_round(world);
    world.remove_resource::<crate::session::mode::ModeRecord>();
    super::mode_sync::clear_join_offer(world);
    crate::session::rules::clear_pending(world);
    world.insert_resource(Role::Solo);
}

// ------------------------------------------------------ Aufträge vom Menü

/// A second real listener is staged before touching the current connection.
/// The old port remains bound, guaranteeing a distinct port. A distinct
/// random invite is also mandatory; no old code/auto-retry can open the new
/// world. Transport owns the ordinary loopback handshake and close.
fn prebind_sandbox_reset(old:&Transport)->Result<Transport,String>{
    if !old.is_host(){return Err("sandbox reset requires the actual host listener".into())}
    let old_port=old.local_port().ok_or("sandbox host port unavailable")?;
    let old_code=old.invite_code();
    let mut fresh=Transport::host(0)?;
    if fresh.local_port().is_none_or(|p|p==old_port){
        return Err("sandbox reset did not get a fresh listener".into())
    }
    for _ in 0..4{
        if fresh.invite_code().is_some_and(|c|Some(&c)!=old_code.as_ref()){return Ok(fresh)}
        fresh.new_invite();
    }
    Err("sandbox reset could not generate a fresh invitation".into())
}
fn reset_sandbox(world:&mut World,intent:crate::game::sandbox::ResetIntent)->Result<String,String>{
    // Exact active lease, identity, epoch, mode, role and original frozen
    // profile are checked before allocations. The old listener remains usable
    // if validation or the new listener bind fails.
    let plan=LocalRoundPlan::prepare_sandbox_reset(world,intent)?;
    let replacement={
        let link=world.resource::<NetLink>();
        match intent.role{
            Role::Solo if link.transport.is_none()=>None,
            Role::Host=>Some(prebind_sandbox_reset(link.transport.as_ref().ok_or("sandbox host listener unavailable")?)?),
            _=>return Err("sandbox reset requires a confirmed local owner".into()),
        }
    };
    save_worker::cancel(world);
    // Publish the prepared real world. This is exclusive: old transport
    // messages cannot enter the new simulation before replace clears all
    // connection queues; the session reset also rejects old world commands.
    plan.install(world,intent.role)?;
    world.resource_scope(|world,mut link:Mut<NetLink>|{
        link.replace(replacement); // real close of the old peer/listener
        let info=link.host_info();
        world.resource_mut::<HostInfo>().set_if_neq(info);
    });
    let host=intent.role==Role::Host;
    set_status(world,if host{NetStatus::Waiting}else{NetStatus::Offline});
    crate::ui::session::sandbox_reset_presentation(world,host);
    Ok(if host{
        "Neue Sandbox-Welt bereit. Gast getrennt; neue Einladung verwenden. Vorheriger Spielstand bleibt erhalten.".into()
    }else{
        "Neue Sandbox-Welt bereit. Vorheriger Spielstand bleibt erhalten.".into()
    })
}

fn handle_requests(world: &mut World) {
    if let Some(intent)=world.remove_resource::<crate::game::sandbox::ResetIntent>(){
        if world.resource::<NetRequests>().0.is_empty() {
            let result=reset_sandbox(world,intent);
            save_result(world,result);
            return;
        }
        toast(world,"Sandbox reset cancelled: another session action is pending.");
    }
    if world.resource::<NetRequests>().0.is_empty() {
        return;
    }
    let requests = std::mem::take(&mut world.resource_mut::<NetRequests>().0);
    world.resource_scope(|world, mut link: Mut<NetLink>| {
        for request in requests {
            match request {
                NetRequest::Host { port } => {
                    world.remove_resource::<PendingModeHost>();
                    save_worker::cancel(world);
                    // Validate the frozen profile before replacing any round.
                    // A host port already owned by this connection is released
                    // before bind, exactly as with the old area mode.
                    let seed = RandomState::new().build_hasher().finish();
                    let prepared = LocalRoundPlan::prepare(seed);
                    let result = prepared.and_then(|plan| {
                        link.replace(None);
                        let transport = Transport::host(port)?;
                        plan.install(world, Role::Host)?;
                        link.replace(Some(transport));
                        Ok(())
                    });
                    match result {
                        Ok(()) => set_status(world, NetStatus::Waiting),
                        Err(reason) => set_status(world, NetStatus::Lost(reason)),
                    }
                }
                NetRequest::HostMode{port,id}=>{
                    let result=(||->Result<(),String>{
                        if *world.resource::<State<GameState>>().get()!=GameState::Menu||
                            !matches!(world.resource::<NextState<GameState>>(),NextState::Unchanged){
                            return Err("native world mode start requires main menu".into())
                        }
                        let pending=world.remove_resource::<PendingModeHost>().ok_or("no validated host plan")?;
                        if pending.id!=id{return Err("stale host mode selection".into())}
                        save_worker::cancel(world);
                        link.replace(None);
                        let transport=Transport::host(port)?;
                        pending.plan.install(world,Role::Host)?;
                        link.replace(Some(transport));Ok(())
                    })();
                    match result{Ok(())=>set_status(world,NetStatus::Waiting),Err(reason)=>set_status(world,NetStatus::Lost(reason))}
                }
                NetRequest::Join { address, code } => {
                    world.remove_resource::<PendingModeHost>();
                    save_worker::cancel(world);
                    if link.host.guest_present {
                        guest_left(world, &mut link.host, "Der Host tritt woanders bei");
                    }
                    super::mode_sync::clear_join_offer(world);
                    link.replace(None);
                    link.replace(Some(Transport::join(&address, &code)));
                    link.guest.depth.remember_current_round(world);
                    set_status(world, NetStatus::Connecting);
                }
                NetRequest::Save { path, exit_after } => {
                    let result = save_worker::begin(world, path, exit_after);
                    save_result(world, result);
                }
                NetRequest::Load { path, port } => {
                    world.remove_resource::<PendingModeHost>();
                    save_worker::cancel(world);
                    let result = load_saved_round(world, &mut link, path, port);
                    save_result(world, result);
                }
                NetRequest::NewInvite => {
                    if let Some(transport) = &mut link.transport {
                        transport.new_invite();
                    }
                }
                NetRequest::Leave => {
                    world.remove_resource::<PendingModeHost>();
                    save_worker::cancel(world);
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

// -------------------------------------------------------------------- Host

fn host_receive(world: &mut World) {
    if !world.resource::<NetLink>().is_host() {
        return;
    }
    world.resource_scope(|world, mut link: Mut<NetLink>| {
        link.poll();
        let mut messages = 0;
        let mut credits = 2;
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
                        guest_message(world, &mut link, &data, &mut credits);
                    }
                }
            }
        }
        let info = link.host_info();
        world.resource_mut::<HostInfo>().set_if_neq(info);
    });
}

fn reset_guest_pose(world: &mut World) {
    // SurfaceLegacy keeps its exact old reset law; volume rejoin grounds
    // feet on the currently excavated radial surface, not reference radius.
    let radius = world
        .resource::<Players>()
        .get(PlayerId::GUEST)
        .and_then(|p| {
            world.resource::<IceWorld>().volume()?.outer_radius(
                world.resource::<PlanetGrid>(),
                p.pose.pos.normalize_or(bevy::math::DVec3::Y),
            )
        });
    if let Some(radius) = radius {
        let base = world.resource::<crate::game::home_base::HomeBase>().clone();
        if let Some(mut players) = world.get_resource_mut::<Players>()
            && let Some(p) = players.get_mut(PlayerId::GUEST)
        {
            base.reset_player_on_terrain(p, radius);
        }
    } else {
        home_base::reset_player(world, PlayerId::GUEST);
    }
}

fn stop_guest_input(world: &mut World) {
    world
        .resource_mut::<Inbox>()
        .0
        .retain(|a| a.player != PlayerId::GUEST || a.seq == 0);
    if let Some(p) = world.resource_mut::<Players>().get_mut(PlayerId::GUEST) {
        p.using_tool = false;
    }
    world
        .resource_mut::<crate::player::locomotion::WalkInputs>()
        .remove(PlayerId::GUEST);
    world
        .resource_mut::<crate::player::jetpack::Jetpacks>()
        .stop_player(PlayerId::GUEST);
    world.resource_mut::<Inbox>().0.push(Action {
        player: PlayerId::GUEST,
        seq: 0,
        kind: ActionKind::Drive(DriveIntent::default()),
    });
}

fn guest_joined(world: &mut World, host: &mut HostLink) {
    crate::game::sandbox::forget_guest(world);
    crate::vehicles::recovery::forget_player(world,PlayerId::GUEST);
    let spawn = home_base::spawn_for(world, PlayerId::GUEST);
    world.resource_mut::<Players>().join(PlayerId::GUEST, spawn);
    reset_guest_pose(world);
    world
        .resource_mut::<crate::player::jetpack::Jetpacks>()
        .stop_player(PlayerId::GUEST);
    world
        .resource_mut::<crate::player::locomotion::WalkInputs>()
        .remove(PlayerId::GUEST);
    if let Some(mut f) = world.get_resource_mut::<crate::shop::PurchaseFeedback>() {
        f.0.remove(&PlayerId::GUEST);
    }
    if let Some(mut state) = world.get_resource_mut::<crate::economy::research::ResearchState>() {
        state.forget_player_orders(PlayerId::GUEST);
    }
    if let Some(mut f) = world.get_resource_mut::<crate::economy::research::ResearchFeedback>() {
        f.forget_player(PlayerId::GUEST);
    }
    crate::automation::dispatch::forget_player(world,PlayerId::GUEST);
    crate::game::station_runtime::forget_player(world,PlayerId::GUEST);
    if let Some(mut f)=world.get_resource_mut::<crate::vehicles::upgrade_runtime::VehicleUpgradeFeedback>(){f.forget_player_orders(PlayerId::GUEST);}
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
    host.depth.reset();
    host.guest_present = true;
    host.wants_snapshot = true;
    host.snapshot_pause = 0;
    set_status(world, NetStatus::Connected);
    toast(world, "Mitspieler ist beigetreten");
}

fn guest_left(world: &mut World, host: &mut HostLink, reason: &str) {
    crate::game::sandbox::forget_guest(world);
    crate::vehicles::recovery::forget_player(world,PlayerId::GUEST);
    host.guest_present = false;
    host.wants_snapshot = false;
    host.depth.reset();
    depth_sync::clear_dirty(world);
    release_guest(&mut world.resource_mut::<Inbox>().0);
    if let Some(guest) = world.resource_mut::<Players>().get_mut(PlayerId::GUEST) {
        guest.connected = false;
        guest.using_tool = false;
    }
    reset_guest_pose(world);
    world
        .resource_mut::<crate::player::jetpack::Jetpacks>()
        .stop_player(PlayerId::GUEST);
    world
        .resource_mut::<crate::player::locomotion::WalkInputs>()
        .remove(PlayerId::GUEST);
    if let Some(mut f) = world.get_resource_mut::<crate::shop::PurchaseFeedback>() {
        f.0.remove(&PlayerId::GUEST);
    }
    if let Some(mut state) = world.get_resource_mut::<crate::economy::research::ResearchState>() {
        state.forget_player_orders(PlayerId::GUEST);
    }
    if let Some(mut f) = world.get_resource_mut::<crate::economy::research::ResearchFeedback>() {
        f.forget_player(PlayerId::GUEST);
    }
    crate::automation::dispatch::forget_player(world,PlayerId::GUEST);
    crate::game::station_runtime::forget_player(world,PlayerId::GUEST);
    if let Some(mut f)=world.get_resource_mut::<crate::vehicles::upgrade_runtime::VehicleUpgradeFeedback>(){f.forget_player_orders(PlayerId::GUEST);}
    if let Some(mut pings) = world.get_resource_mut::<crate::game::pings::Pings>() {
        pings.0.remove(&PlayerId::GUEST);
    }
    set_status(world, NetStatus::Waiting);
    toast(world, format!("Mitspieler getrennt: {reason}"));
}

fn guest_message(world: &mut World, link: &mut NetLink, data: &[u8], credits: &mut u8) {
    let volume = world.resource::<IceWorld>().volume().is_some();
    match decode(data) {
        Ok(GuestMessage::Resync) => {
            link.host.wants_snapshot = true;
            if volume {
                link.host.depth.reset();
                stop_guest_input(world);
            }
        }
        Ok(GuestMessage::Actions(actions))
            if link.host.guest_present && (!volume || link.host.depth.ready) =>
        {
            let inbox = &mut world.resource_mut::<Inbox>().0;
            for action in actions {
                accept_action(inbox, &mut link.host.guest_seq, action);
            }
        }
        Ok(GuestMessage::PoseAck(id)) if volume && link.host.guest_present => {
            // Independent, exact one-frame credit; never advances terrain
            // ACK, input highwater, or any transport generation.
            link.host.depth.pose_ack(id);
        }
        Ok(GuestMessage::Volume(frame)) if volume && link.host.guest_present && *credits > 0 => {
            *credits -= 1;
            match link.host.depth.answer(frame) {
                Ok(Some(frame)) => link.send_depth(frame),
                Ok(None) => {}
                Err(reason) => debug!("Volumen-Nachforderung verworfen: {reason}"),
            }
        }
        Ok(_) => {}
        Err(reason) => debug!("Nachricht des Gasts verworfen: {reason}"),
    }
}

fn host_send_volume(world: &mut World, link: &mut NetLink) {
    if link.host.depth.timed_out() || depth_sync::backlog_over_limit(world) {
        link.host.wants_snapshot = true;
        link.host.depth.reset();
        stop_guest_input(world);
        depth_sync::clear_dirty(world);
    }
    let host = &mut link.host;
    if host.wants_snapshot {
        if host.snapshot_pause > 0 {
            // No delta can be sent against the superseded generation.
            depth_sync::clear_dirty(world);
            return;
        }
        host.snapshot_pause = SNAPSHOT_PAUSE_TICKS;
        host.wants_snapshot = false;
        host.idle_ticks = 0;
        let states = host.states.snapshot(world);
        match host.depth.start_snapshot(world, states, host.seq) {
            Ok(frame) => link.send_depth(frame),
            Err(error) => {
                warn!("Volumen-Snapshot nicht sendbar: {error}");
                link.send_depth(HostFrame::Error(error));
                guest_left(
                    world,
                    &mut link.host,
                    "Volumen-Snapshot überschreitet das Limit oder ist ungültig",
                );
            }
        }
        return;
    }
    if host.depth.pending() {
        if let Some(frame) = host.depth.next_pose(world) {
            link.send_pose(frame);
        }
        return;
    }
    let dirty = world
        .resource::<IceWorld>()
        .volume()
        .is_some_and(|v| !v.net_dirty.is_empty() || !v.net_dirty_fields.is_empty());
    let catchup = host.depth.needs_catchup();
    let states = if catchup {
        host.states.snapshot(world)
    } else {
        host.states
            .changes_with_pose_refresh(world, host.depth.pose_refresh_needed())
    };
    host.idle_ticks += 1;
    if !dirty && states.is_empty() && !catchup && !host.depth.rule_revision_changed(world) && !host.depth.station_changed(world) && !host.depth.sandbox_changed(world) && !host.depth.upgrades_changed(world) && host.idle_ticks < HEARTBEAT_TICKS {
        return;
    }
    host.idle_ticks = 0;
    let Some(seq) = host.seq.checked_add(1) else {
        link.send_depth(HostFrame::Error("Delta-Sequenz überläuft.".into()));
        guest_left(world, &mut link.host, "Delta-Sequenz überläuft");
        return;
    };
    match host.depth.start_delta(world, states, seq) {
        Ok(frame) => {
            host.seq = seq;
            host.depth.pose_atomic_captured();
            link.send_depth(frame);
        }
        Err(error) => {
            // A backlog can grow while a page is in flight. Its absolute
            // latest state is folded into one new baseline, never discarded.
            warn!("Volumendelta wird durch neuen Snapshot ersetzt: {error}");
            host.wants_snapshot = true;
            host.depth.reset();
            stop_guest_input(world);
        }
    }
}

/// Ende des Ticks: Snapshot und Delta enthalten damit immer ganze Ticks.
fn host_send(world: &mut World) {
    if !world.resource::<NetLink>().host.guest_present {
        if *world.resource::<Role>() != Role::Guest {
            depth_sync::clear_dirty(world);
        }
        return;
    }
    world.resource_scope(|world, mut link: Mut<NetLink>| {
        let host = &mut link.host;
        host.snapshot_pause = host.snapshot_pause.saturating_sub(1);
        if world.resource::<IceWorld>().volume().is_some() {
            host_send_volume(world, &mut link);
            return;
        }
        if host.wants_snapshot {
            // Bis zum Snapshot würde der Gast Deltas ohnehin verwerfen.
            if host.snapshot_pause > 0 {
                return;
            }
            host.wants_snapshot = false;
            host.snapshot_pause = SNAPSHOT_PAUSE_TICKS;
            host.idle_ticks = 0;
            let snapshot = GameSnapshot {
                protocol: crate::test_world::network_protocol(PROTOCOL),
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
                // Drain connection events first, especially a disconnect or
                // newer snapshot offer, before committing any completed job.
                // Pending asynchronous validation must not block Update/ticks
                // or delay receiving transport events on this live connection.
                if link.guest.depth.has_staging() {
                    match link.guest.depth.stage_snapshot(world) {
                        Ok(Some(id)) => link.send(&GuestMessage::Volume(GuestFrame::Complete(id))),
                        Ok(None) => {}
                        Err(reason) => {
                            warn!("Volumen-Snapshot: {reason}");
                            if let Err(reason) = request_volume_resync(world, &mut link, reason) {
                                link.replace(None);
                                host_lost(world, reason);
                            }
                        }
                    }
                    return;
                }
                match link.guest.depth.retry() {
                    Ok(Some(frame)) => link.send(&GuestMessage::Volume(frame)),
                    Ok(None) => {}
                    Err(reason) => {
                        warn!("{reason}");
                        if let Err(reason) = request_volume_resync(world, &mut link, reason) {
                            link.replace(None);
                            host_lost(world, reason);
                        }
                    }
                }
                return;
            };
            let already_staging = link.guest.depth.has_staging();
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
            // Return once when the checksum-complete snapshot sends Staging.
            // Later frames continue draining events while the worker runs.
            if !already_staging && link.guest.depth.has_staging() {
                return;
            }
        }
    });
}

/// Die Welt bleibt sichtbar, aber niemand arbeitet mehr sichtbar weiter.
fn host_lost(world: &mut World, reason: String) {
    super::mode_sync::clear_join_offer(world);
    if let Some(mut pings) = world.get_resource_mut::<crate::game::pings::Pings>() {
        pings.0.clear();
    }
    if *world.resource::<Role>() == Role::Guest {
        crate::game::sandbox::clear_round(world);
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
            if link.guest.depth.active() {
                return Err("Moduswechsel innerhalb derselben Verbindung.".into());
            }
            let seq = snapshot.seq;
            apply_snapshot(world, *snapshot)?;
            link.guest.order.snapshot(seq);
            link.guest.ready = true;
            info!("Koop-Snapshot {seq} erfolgreich uebernommen");
            set_status(world, NetStatus::Connected);
        }
        HostMessage::Delta(delta) => {
            if link.guest.depth.active() {
                return Err("Flächendelta in Volumenverbindung.".into());
            }
            let complete = match link.guest.order.delta(delta.seq) {
                Verdict::Ignore => return Ok(()),
                Verdict::Gap => false,
                Verdict::Apply => apply_delta(world, delta)
                    .inspect_err(|e| warn!("Delta nicht anwendbar: {e}"))
                    .is_ok(),
            };
            if !complete {
                link.guest.order = SeqTracker::default();
                link.guest.ready = false;
                link.send(&GuestMessage::Resync);
            }
        }
        HostMessage::Pose(frame) => {
            // A pose cannot establish a volume connection or bypass the
            // actual Ready gate. Bad optional data changes no state.
            match link.guest.depth.receive_pose(world, frame, data.len()) {
                Ok(Some(id)) => link.send(&GuestMessage::PoseAck(id)),
                Ok(None) => {}
                Err(reason) => debug!("Positionsstrom verworfen: {reason}"),
            }
        }
        HostMessage::Volume(frame) => {
            if link.guest.order.0.is_some() {
                return Err("Moduswechsel innerhalb derselben Verbindung.".into());
            }
            let baseline = matches!(&frame, HostFrame::Snapshot(_));
            let fatal = matches!(&frame, HostFrame::Error(_));
            match link.guest.depth.receive(world, frame, data.len()) {
                Ok(rx) => {
                    if baseline && !link.guest.depth.ready {
                        link.guest.ready = false;
                        set_status(world, NetStatus::Connecting);
                    }
                    if let Some(request) = rx.request {
                        link.send(&GuestMessage::Volume(request));
                    }
                    if rx.resumed {
                        link.guest.resync_failures = 0;
                        link.guest.ready = true;
                        set_status(world, NetStatus::Connected);
                    }
                }
                Err(reason) if fatal => return Err(reason),
                Err(reason) => {
                    // A broken logical update is never partly installed.
                    // Bad known pages/tiles are repaired inside GuestDepth;
                    // a semantic mismatch or sequence gap needs a new epoch.
                    warn!("Volumen-Synchronisation: {reason}");
                    request_volume_resync(world, link, reason)?;
                }
            }
        }
    }
    Ok(())
}

fn request_volume_resync(
    world: &mut World,
    link: &mut NetLink,
    reason: String,
) -> Result<(), String> {
    link.guest.resync_failures = link.guest.resync_failures.saturating_add(1);
    if link.guest.resync_failures > 3 {
        return Err(format!("Volumensynchronisation fehlgeschlagen: {reason}"));
    }
    link.guest.ready = false;
    link.guest.depth.reset();
    super::mode_sync::clear_join_offer(world);
    set_status(world, NetStatus::Connecting);
    link.send(&GuestMessage::Resync);
    Ok(())
}

fn apply_delta(world: &mut World, delta: WorldDelta) -> Result<(), String> {
    let prepared = Replication::prepare_changes(world, &delta.states)?;
    let ice = world.resource::<IceWorld>();
    let grid = world.resource::<PlanetGrid>();
    let direction = |v: bevy::math::DVec3| v.is_finite() && v.length_squared() > 0.0;
    let width = |v: f64| v.is_finite() && v >= 0.0 && v <= grid.radius() * std::f64::consts::TAU;
    for hit in &delta.hits {
        let valid = match hit.shape {
            HitShape::Disc { center, radius_m } => direction(center) && width(radius_m),
            HitShape::Lane { from, to, width_m } => {
                direction(from) && direction(to) && width(width_m)
            }
            HitShape::Cone {
                apex,
                to,
                end_width_m,
            } => direction(apex) && direction(to) && width(end_width_m),
        };
        if !valid || hit.max_area_m2.is_some_and(|x| !x.is_finite() || x < 0.0) {
            return Err("Ungültige Flächen-Trefferform.".into());
        }
    }
    let mut closures = std::collections::BTreeSet::new();
    for d in &delta.thaw {
        if d.hex.0 as usize >= grid.len()
            || ![d.hex_thawed_m2, d.direct_m2, d.auto_m2]
                .into_iter()
                .all(|n| n.is_finite() && n >= 0.0)
            || d.hex_thawed_m2 > grid.area_m2(d.hex) + 1e-8
        {
            return Err("Ungültige Flächenbilanz.".into());
        }
        if d.completed && !ice.is_complete(d.hex) {
            closures.insert(d.hex);
        }
    }
    let count = ice
        .completed_count()
        .checked_add(closures.len() as u32)
        .ok_or("Feldzähler überläuft.")?;
    depth_sync::validate_core_changes(world, &prepared, count, |h| {
        ice.is_complete(h) || closures.contains(&h)
    })?;
    world.resource_scope(|world, mut ice: Mut<IceWorld>| {
        if !delta.hits.is_empty() || !delta.thaw.is_empty() {
            ice.replay(world.resource::<PlanetGrid>(), &delta.hits, &delta.thaw);
        }
    });
    world.resource_mut::<TickHits>().0.extend(delta.hits);
    world.resource_mut::<TickThaw>().0.extend(delta.thaw);
    Replication::install_changes(world, prepared);
    Ok(())
}

fn apply_snapshot(world: &mut World, snapshot: GameSnapshot) -> Result<(), String> {
    check_protocol(snapshot.protocol)?;
    snapshot
        .balancing
        .validate()
        .map_err(|e| format!("Ungültige Rundenwerte des Hosts: {e}"))?;
    if snapshot.you != PlayerId::GUEST {
        return Err("Unerwartete Rollenzuweisung vom Host.".into());
    }
    let mut states = Replication::prepare_all(world, &snapshot.states)?;
    let info = states.resource::<RoundInfo>().clone();
    let values = &snapshot.balancing;
    let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
    let mut ice = IceWorld::new(&grid, values.welt.abschluss_prozent);
    ice.decode(&grid, &snapshot.ice)?;
    states
        .resource::<crate::game::home_base::HomeBase>()
        .validate(&grid, &values.homebase)?;
    states
        .resource::<crate::player::jetpack::Jetpacks>()
        .validate(&values.jetpack)?;
    save::validate_states(&states, values, &grid, ice.completed_count(), false, |h| {
        ice.is_complete(h)
    })?;
    let resumed = same_round(world, &snapshot, &info);
    if !resumed {
        begin_session_with_geometry(
            world,
            Role::Guest,
            snapshot.you,
            snapshot.balancing,
            info.seed,
            grid,
        );
    }
    world.insert_resource(ice);
    Replication::install_prepared(world, &mut states);
    if let Some(mut epoch) = world.get_resource_mut::<SnapshotEpoch>() {
        epoch.0 = epoch.0.wrapping_add(1);
    }
    Ok(())
}

/// Läuft hier schon genau diese Runde? Dann bleiben Kamera und Pose stehen.
fn same_round(world: &World, snapshot: &GameSnapshot, info: &RoundInfo) -> bool {
    is_playing(world)
        && *world.resource::<Role>() == Role::Guest
        && world.resource::<LocalPlayer>().0 == snapshot.you
        && world.resource::<RoundInfo>().seed == info.seed
        && world.resource::<IceWorld>().volume().is_none()
        && world.get_resource::<FrozenCampaignProfile>().is_none()
        && world.get_resource::<crate::session::mode::ModeRecord>().is_none()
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
            .init_resource::<depth_sync::SnapshotWorkers>()
            .init_resource::<SaveNotice>()
            .init_resource::<save_worker::SaveWorker>()
            .add_systems(
                Update,
                (
                    handle_requests,
                    guest_receive_in_menu,
                    depth_sync::reap_abandoned_snapshot_jobs,
                    save_worker::poll,
                )
                    .chain(),
            )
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
            .add_systems(FixedUpdate, (host_send.after(crate::game::station_runtime::refresh), guest_send).in_set(SimSet::Output));
    }
}

#[cfg(test)]
#[path = "ordinary_pair_test.rs"]
mod ordinary_pair_test;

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
    #[test]
    fn e162_reset_transport_prebind_disconnect_and_explicit_new_invitation(){
        use std::{thread,time::{Duration,Instant}};
        fn wait_event(t:&mut Transport,mut pred:impl FnMut(&TransportEvent)->bool){
            let start=Instant::now();
            loop{
                if t.poll().iter().any(&mut pred){return}
                assert!(start.elapsed()<Duration::from_secs(8),"real reset transport event timeout");
                thread::sleep(Duration::from_millis(5));
            }
        }
        let mut old=Transport::host(0).unwrap();
        let old_port=old.local_port().unwrap();
        let old_code=old.invite_code().unwrap();
        let mut peer=Transport::join(&format!("127.0.0.1:{old_port}"),&old_code);
        wait_event(&mut old,|e|matches!(e,TransportEvent::Connected));
        wait_event(&mut peer,|e|matches!(e,TransportEvent::Connected));
        let fresh=prebind_sandbox_reset(&old).unwrap();
        let fresh_port=fresh.local_port().unwrap();
        let fresh_code=fresh.invite_code().unwrap();
        assert_ne!(fresh_port,old_port);
        assert_ne!(fresh_code,old_code);
        assert!(old.is_connected()&&peer.is_connected(),"preflight must not disconnect the current guest");
        assert!(!fresh.is_connected());
        let mut link=NetLink::default();
        link.replace(Some(old));
        link.host.guest_present=true;
        link.host.guest_seq=84;
        link.events.push_back(TransportEvent::Message(vec![1]));
        link.replace(Some(fresh));
        assert!(!link.host.guest_present&&!link.host.depth.ready);
        assert_eq!(link.host.guest_seq,0);assert!(link.events.is_empty());
        wait_event(&mut peer,|e|matches!(e,TransportEvent::Disconnected{..}));
        let t=link.transport.as_mut().unwrap();
        let address=format!("127.0.0.1:{fresh_port}");
        let mut wrong=Transport::join(&address,&old_code);
        wait_event(&mut wrong,|e|matches!(e,TransportEvent::Error(_)));
        assert!(!t.is_connected(),"old invitation did not open the new listener");
        let mut accepted=Transport::join(&address,&fresh_code);
        wait_event(t,|e|matches!(e,TransportEvent::Connected));
        wait_event(&mut accepted,|e|matches!(e,TransportEvent::Connected));
        assert!(t.is_connected()&&accepted.is_connected());
        // The socket only permits the normal subsequent E161 snapshot
        // review. No old ready flag or auto-accepted world identity exists.
        assert!(!link.host.depth.ready);
    }
    // Real localhost WebSocket, actual E102/E97/E101 volume world and
    // production sync entry points. CPU-only (not a physical two-PC test).
    fn volume_net_app() -> App {
        use crate::{economy::ledger::Ledger, shop::Inventory, vehicles::fleet::Fleet};
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::state::app::StatesPlugin,
            SessionPlugin,
            SyncPlugin,
        ))
        .init_resource::<Toasts>()
        .replicate::<Ledger>("konto")
        .replicate::<Inventory>("bestand")
        .replicate::<Fleet>("flotte");
        app
    }
    fn volume_fingerprint(world: &World) -> crate::save::format_v4::VolumeSave {
        let v = world.resource::<IceWorld>().volume().unwrap();
        crate::save::format_v4::VolumeSave::from_excavation(
            &v.profile,
            &v.excavation,
            &v.accounting,
            v.simulation_tick,
        )
        .unwrap()
    }
    fn volume_heat(app: &mut App, dir: bevy::math::DVec3, energy: u64) {
        // This fixture calls the same authoritative heat stage directly,
        // outside FixedUpdate; explicitly advance Bevy's change tick so
        // StateSender sees the resulting Ledger change just as in gameplay.
        app.world_mut().increment_change_tick();
        use crate::{
            balancing::strata::ToolFamily, economy::ledger::Ledger, planet::excavation::VolumeHit,
            tools::thermal::ThermalHit,
        };
        let thermal = ThermalHit {
            family: ToolFamily::Flame,
            energy_uj: energy,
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
        app.world_mut()
            .resource_scope(|world, mut ice: Mut<IceWorld>| {
                world.resource_scope(|world, mut ledger: Mut<Ledger>| {
                    ice.volume_mut()
                        .unwrap()
                        .process(
                            world.resource::<PlanetGrid>(),
                            world.resource::<Balancing>(),
                            &mut ledger,
                            &[hit],
                        )
                        .unwrap();
                });
            });
    }
    fn guest_app(address: String, code: String, local_radius: f32) -> App {
        let mut guest = volume_net_app();
        let mut local = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        local.welt.radius_m = local_radius;
        local.welt.hex_ziel_m2 = 12.;
        // Prove the host really overrides divergent locally loaded settings.
        guest.world_mut().insert_resource(local);
        guest
            .world_mut()
            .resource_mut::<NetRequests>()
            .0
            .push(NetRequest::Join { address, code });
        handle_requests(guest.world_mut());
        guest
    }
    fn network_pump(host: &mut App, guest: &mut App) {
        host_receive(host.world_mut());
        host_send(host.world_mut());
        let menu = !is_playing(guest.world());
        guest_receive(guest.world_mut(), menu);
        guest.world_mut().run_schedule(StateTransition);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    fn await_network(
        host: &mut App,
        guest: &mut App,
        mut predicate: impl FnMut(&App, &App) -> bool,
    ) {
        let start = std::time::Instant::now();
        while !predicate(host, guest) {
            assert!(
                start.elapsed() < std::time::Duration::from_secs(12),
                "Koop timeout; host={:?}, guest={:?}",
                host.world().resource::<NetStatus>(),
                guest.world().resource::<NetStatus>()
            );
            network_pump(host, guest);
        }
    }
    fn same_volume(host: &App, guest: &App, dir: bevy::math::DVec3) {
        use crate::economy::ledger::Ledger;
        let h = host.world();
        let g = guest.world();
        assert_eq!(volume_fingerprint(h), volume_fingerprint(g));
        let hv = h.resource::<IceWorld>().volume().unwrap();
        let gv = g.resource::<IceWorld>().volume().unwrap();
        assert_eq!(
            hv.outer_radius(h.resource::<PlanetGrid>(), dir),
            gv.outer_radius(g.resource::<PlanetGrid>(), dir)
        );
        assert_eq!(
            postcard::to_stdvec(h.resource::<Ledger>()).unwrap(),
            postcard::to_stdvec(g.resource::<Ledger>()).unwrap()
        );
        assert_eq!(
            g.resource::<PlanetGrid>().radius(),
            h.resource::<PlanetGrid>().radius()
        );
        assert_eq!(*g.resource::<Role>(), Role::Guest);
    }

    #[test]
    fn e128_real_localhost_exact_race_receipts_and_rejoin() {
        use crate::{
            balancing::{campaign::CampaignSettings, strata::WorldSeed},
            economy::{ledger::Ledger, research::*},
        };
        let mut host = volume_net_app();
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        values.wirtschaft.startgeld = 1000.;
        let profile = strata.unwrap().freeze(WorldSeed(77), &values.welt).unwrap();
        let compact = CampaignSettings::parse_fragment(include_str!(
            "../../assets/campaign-profiles/playtest_kompakt.toml"
        ))
        .unwrap();
        let local = FrozenCampaignProfile::freeze(
            CampaignSettings::parse_fragment(include_str!(
                "../../assets/campaign-profiles/standard.toml"
            ))
            .unwrap(),
        )
        .unwrap();
        begin_campaign_volume_session(
            host.world_mut(),
            Role::Host,
            PlayerId::HOST,
            values,
            profile,
            compact,
        )
        .unwrap();
        host.world_mut().run_schedule(StateTransition);
        host.world_mut()
            .resource_mut::<crate::shop::Inventory>()
            .tools
            .insert("atem".into());
        host.world_mut().resource_mut::<Ledger>().money = 1000.;
        let spawn = home_base::spawn_for(host.world(), PlayerId::HOST);
        host.world_mut()
            .resource_mut::<Players>()
            .join(PlayerId::HOST, spawn);
        let transport = Transport::host(0).unwrap();
        let address = format!("127.0.0.1:{}", transport.local_port().unwrap());
        let code = transport.invite_code().unwrap();
        host.world_mut()
            .resource_mut::<NetLink>()
            .replace(Some(transport));
        let connect = || {
            let mut g = guest_app(address.clone(), code.clone(), 74.);
            g.insert_resource(local.clone());
            g
        };
        let mut guest = connect();
        await_network(&mut host, &mut guest, |h, g| {
            h.world().resource::<NetLink>().host.depth.ready
                && g.world().resource::<NetLink>().guest.ready
        });
        let h_epoch = host.world().resource::<SnapshotEpoch>().0;
        let g_epoch = guest.world().resource::<SnapshotEpoch>().0;
        let node = ResearchNode::new(ResearchTrack::Thermodynamics, 1);
        let price = host
            .world()
            .resource::<ResearchState>()
            .quote(host.world().resource::<Ledger>(), node)
            .price
            .unwrap();
        let send = |a: &mut App, target, epoch, token| {
            a.world_mut().write_message(ResearchPurchaseIntent {
                target,
                epoch,
                token,
            });
            a.world_mut().run_schedule(Update);
        };
        send(&mut host, node, h_epoch, 11);
        send(&mut guest, node, g_epoch, 22);
        // Force both real local intents into the same authority Systems tick.
        // Guest FixedUpdate sends its numbered Action; wait for its actual
        // WebSocket arrival without advancing the authority simulation.
        guest.world_mut().run_schedule(FixedUpdate);
        let start = std::time::Instant::now();
        while !host
            .world()
            .resource::<Inbox>()
            .0
            .iter()
            .any(|a| matches!(a.kind,ActionKind::ResearchPurchase{target} if target==node))
        {
            host_receive(host.world_mut());
            assert!(start.elapsed() < std::time::Duration::from_secs(5));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(
            guest.world().resource::<Ledger>().money,
            1000.,
            "guest click cannot prepay"
        );
        host.world_mut().run_schedule(FixedUpdate);
        host.world_mut().run_schedule(Update);
        assert_eq!(host.world().resource::<ResearchState>().rank(node.track), 1);
        assert_eq!(host.world().resource::<Ledger>().money, 1000. - price);
        let first = *host
            .world()
            .resource::<ResearchPurchaseOutcomes>()
            .get(11, h_epoch)
            .unwrap();
        assert_eq!(first.status, PurchaseStatus::Purchased);
        await_network(&mut host, &mut guest, |h, g| {
            h.world().resource::<NetLink>().host.depth.ready
                && g.world().resource::<ResearchState>().owns(node)
        });
        guest.world_mut().run_schedule(Update);
        let second = *guest
            .world()
            .resource::<ResearchPurchaseOutcomes>()
            .get(22, g_epoch)
            .unwrap();
        assert_eq!(second.status, PurchaseStatus::AlreadyOwned);
        assert_eq!(second.request.order.player, PlayerId::GUEST);
        assert_eq!(guest.world().resource::<Ledger>().money, 1000. - price);
        // Inject a byte-identical repeated authenticated guest order (the
        // network highwater gate rejects). Then request an actual fresh,
        // invalid typed rank via the same UI and observe the precise receipt.
        guest
            .world()
            .resource::<NetLink>()
            .send(&GuestMessage::Actions(vec![Action {
                player: PlayerId::HOST,
                seq: second.request.order.seq,
                kind: ActionKind::ResearchPurchase { target: node },
            }]));
        let invalid = ResearchNode::new(ResearchTrack::Thermodynamics, 99);
        send(&mut guest, invalid, g_epoch, 23);
        guest.world_mut().run_schedule(FixedUpdate);
        let start = std::time::Instant::now();
        while !host
            .world()
            .resource::<Inbox>()
            .0
            .iter()
            .any(|a| matches!(a.kind,ActionKind::ResearchPurchase{target} if target==invalid))
        {
            host_receive(host.world_mut());
            assert!(start.elapsed() < std::time::Duration::from_secs(5));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(
            !host
                .world()
                .resource::<Inbox>()
                .0
                .iter()
                .any(|a| matches!(a.kind,ActionKind::ResearchPurchase{target} if target==node))
        );
        host.world_mut().run_schedule(FixedUpdate);
        let start = std::time::Instant::now();
        loop {
            network_pump(&mut host, &mut guest);
            guest.world_mut().run_schedule(Update);
            if guest
                .world()
                .resource::<ResearchPurchaseOutcomes>()
                .get(23, g_epoch)
                .is_some()
            {
                break;
            }
            assert!(start.elapsed() < std::time::Duration::from_secs(12));
        }
        assert_eq!(
            guest
                .world()
                .resource::<ResearchPurchaseOutcomes>()
                .get(23, g_epoch)
                .unwrap()
                .status,
            PurchaseStatus::InvalidTarget
        );
        assert_eq!(host.world().resource::<Ledger>().money, 1000. - price);
        // Real disconnect plus new local guest with divergent profile: all
        // levels survive, latest receipt and connection orders do not replay.
        guest.world_mut().resource_mut::<NetLink>().replace(None);
        let start = std::time::Instant::now();
        while host.world().resource::<NetLink>().host.guest_present {
            host_receive(host.world_mut());
            host_send(host.world_mut());
            assert!(start.elapsed() < std::time::Duration::from_secs(5));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        drop(guest);
        let mut again = connect();
        await_network(&mut host, &mut again, |h, g| {
            h.world().resource::<NetLink>().host.depth.ready
                && g.world().resource::<NetLink>().guest.ready
        });
        assert_eq!(
            again.world().resource::<ResearchState>().snapshot(),
            host.world().resource::<ResearchState>().snapshot()
        );
        assert_eq!(again.world().resource::<Ledger>().money, 1000. - price);
        let epoch = again.world().resource::<SnapshotEpoch>().0;
        assert!(
            again
                .world()
                .resource::<ResearchPurchaseOutcomes>()
                .get(22, epoch)
                .is_none()
        );
        // Fresh connection starts sequence at 1 but must not be rejected by
        // the previous connection's highwater; rank 2 is a new real purchase.
        let next = ResearchNode::new(node.track, 2);
        let p2 = host
            .world()
            .resource::<ResearchState>()
            .quote(host.world().resource::<Ledger>(), next)
            .price
            .unwrap();
        send(&mut again, next, epoch, 24);
        again.world_mut().run_schedule(FixedUpdate);
        let start = std::time::Instant::now();
        loop {
            host.world_mut().run_schedule(FixedUpdate);
            again.world_mut().run_schedule(FixedUpdate);
            again.world_mut().run_schedule(Update);
            if again
                .world()
                .resource::<ResearchPurchaseOutcomes>()
                .get(24, epoch)
                .is_some()
            {
                break;
            }
            assert!(start.elapsed() < std::time::Duration::from_secs(12));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(
            again
                .world()
                .resource::<ResearchPurchaseOutcomes>()
                .get(24, epoch)
                .unwrap()
                .status,
            PurchaseStatus::Purchased
        );
        assert_eq!(again.world().resource::<Ledger>().money, 1000. - price - p2);
        println!(
            "E128 real localhost same-tick purchase charged {price} once; duplicate ignored, typed invalid rejected, rejoin rank 2 charged {p2}"
        );
    }

    #[test]
    fn e114_localhost_frozen_campaign_overrides_divergent_guest_and_rejoin() {
        use crate::balancing::{campaign::CampaignSettings, strata::WorldSeed};
        let mut host = volume_net_app();
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        let profile = strata.unwrap().freeze(WorldSeed(77), &values.welt).unwrap();
        let compact = CampaignSettings::parse_fragment(include_str!(
            "../../assets/campaign-profiles/playtest_kompakt.toml"
        ))
        .unwrap();
        let local = FrozenCampaignProfile::freeze(
            CampaignSettings::parse_fragment(include_str!(
                "../../assets/campaign-profiles/standard.toml"
            ))
            .unwrap(),
        )
        .unwrap();
        let remote = FrozenCampaignProfile::freeze(compact.clone()).unwrap();
        assert_ne!(local, remote);
        // Observe what real RoundSetup receives, not a local fallback read.
        #[derive(Resource, Default)]
        struct SetupSeen(Option<FrozenCampaignProfile>);
        fn seen(mut seen: ResMut<SetupSeen>, p: Option<Res<FrozenCampaignProfile>>) {
            seen.0 = p.as_deref().cloned();
        }
        host.init_resource::<SetupSeen>()
            .add_systems(RoundSetup, seen);
        begin_campaign_volume_session(
            host.world_mut(),
            Role::Host,
            PlayerId::HOST,
            values,
            profile,
            compact,
        )
        .unwrap();
        host.world_mut().run_schedule(StateTransition);
        assert_eq!(
            host.world().resource::<SetupSeen>().0.as_ref(),
            Some(&remote)
        );
        host.world_mut()
            .resource_mut::<crate::shop::Inventory>()
            .tools
            .insert("atem".into());
        let spawn = home_base::spawn_for(host.world(), PlayerId::HOST);
        host.world_mut()
            .resource_mut::<Players>()
            .join(PlayerId::HOST, spawn);
        let dir = {
            let base = host.world().resource::<crate::game::home_base::HomeBase>();
            crate::tools::use_tool::travel(base.anchor, base.forward, 24., 100.)
        };
        volume_heat(&mut host, dir, 317);
        let transport = Transport::host(0).unwrap();
        let address = format!("127.0.0.1:{}", transport.local_port().unwrap());
        let code = transport.invite_code().unwrap();
        host.world_mut()
            .resource_mut::<NetLink>()
            .replace(Some(transport));
        let connect = |radius| {
            let mut guest = guest_app(address.clone(), code.clone(), radius);
            guest.insert_resource(local.clone());
            guest
                .init_resource::<SetupSeen>()
                .add_systems(RoundSetup, seen);
            guest
        };
        let mut guest = connect(74.);
        await_network(&mut host, &mut guest, |_, g| {
            g.world().resource::<NetLink>().guest.ready
        });
        same_volume(&host, &guest, dir);
        assert_eq!(guest.world().resource::<FrozenCampaignProfile>(), &remote);
        assert_eq!(
            guest.world().resource::<SetupSeen>().0.as_ref(),
            Some(&remote)
        );
        let epoch = guest.world().resource::<SnapshotEpoch>().0;
        let prior = volume_fingerprint(host.world());
        volume_heat(&mut host, dir, 317);
        let truth = volume_fingerprint(host.world());
        assert_ne!(
            truth, prior,
            "real delta required for frozen profile regression"
        );
        await_network(&mut host, &mut guest, |_, g| {
            volume_fingerprint(g.world()) == truth
        });
        assert_eq!(guest.world().resource::<SnapshotEpoch>().0, epoch);
        assert_eq!(guest.world().resource::<FrozenCampaignProfile>(), &remote);
        guest.world_mut().resource_mut::<NetLink>().replace(None);
        let started = std::time::Instant::now();
        while host.world().resource::<NetLink>().host.guest_present {
            host_receive(host.world_mut());
            host_send(host.world_mut());
            assert!(started.elapsed() < std::time::Duration::from_secs(5));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        drop(guest);
        let mut again = connect(99.);
        await_network(&mut host, &mut again, |_, g| {
            g.world().resource::<NetLink>().guest.ready
        });
        same_volume(&host, &again, dir);
        assert_eq!(again.world().resource::<FrozenCampaignProfile>(), &remote);
        assert_eq!(
            again.world().resource::<SetupSeen>().0.as_ref(),
            Some(&remote)
        );
        println!(
            "E114 real localhost: selected host profile installed before RoundSetup, exact delta and fresh divergent local guest rejoin"
        );
    }

    #[test]
    fn e103_localhost_volume_repair_delayed_delta_partnerwechsel_and_rejoin() {
        use crate::{
            balancing::strata::WorldSeed, game::home_base::HomeBase, shop::Inventory,
            tools::use_tool::travel,
        };
        let mut host = volume_net_app();
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        let profile = strata.unwrap().freeze(WorldSeed(77), &values.welt).unwrap();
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
        let spawn = home_base::spawn_for(host.world(), PlayerId::HOST);
        host.world_mut()
            .resource_mut::<Players>()
            .join(PlayerId::HOST, spawn);
        let dir = {
            let base = host.world().resource::<HomeBase>();
            travel(base.anchor, base.forward, 24., 100.)
        };
        volume_heat(&mut host, dir, 317);
        volume_heat(&mut host, dir, 1);
        let terrain = host
            .world()
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .outer_radius(host.world().resource::<PlanetGrid>(), dir)
            .unwrap();
        assert!(terrain < 100., "fixture has genuine signed trench");
        let transport = Transport::host(0).unwrap();
        let address = format!("127.0.0.1:{}", transport.local_port().unwrap());
        let code = transport.invite_code().unwrap();
        host.world_mut()
            .resource_mut::<NetLink>()
            .replace(Some(transport));

        let now = std::time::Instant::now();
        let mut guest = guest_app(address.clone(), code.clone(), 74.);
        // At least one real host cut after snapshot was offered: catchup
        // must include it before the guest becomes controllable.
        await_network(&mut host, &mut guest, |h, _| {
            h.world().resource::<NetLink>().host.depth.pending()
        });
        volume_heat(&mut host, dir, 11);
        await_network(&mut host, &mut guest, |_, g| {
            g.world().resource::<NetLink>().guest.ready
        });
        let initial_ms = now.elapsed().as_millis();
        let initial_bytes = host.world().resource::<NetLink>().host.depth.bytes;
        same_volume(&host, &guest, dir);
        assert!(initial_bytes > 0);

        // A new cut is offered on the actual socket, but its inline tile
        // credit is deliberately omitted. The guest must request only
        // that announced tile and leave ALL live state unchanged.
        let before = volume_fingerprint(guest.world());
        volume_heat(&mut host, dir, 180);
        let mut delayed = None;
        let start = std::time::Instant::now();
        while delayed.is_none() {
            assert!(
                start.elapsed() < std::time::Duration::from_secs(5),
                "no real network delta"
            );
            host_receive(host.world_mut());
            host_send(host.world_mut());
            guest
                .world_mut()
                .resource_scope(|world, mut link: Mut<NetLink>| {
                    link.poll();
                    while let Some(event) = link.events.pop_front() {
                        if let TransportEvent::Message(data) = event {
                            let decoded = decode::<HostMessage>(&data).unwrap();
                            if let HostMessage::Volume(HostFrame::Delta(mut offer)) = decoded {
                                let n = offer.omit_inline_tiles();
                                if n > 0 {
                                    delayed = Some(data.clone());
                                    let omitted =
                                        encode(&HostMessage::Volume(HostFrame::Delta(offer)));
                                    host_message(world, &mut link, &omitted).unwrap();
                                    break;
                                }
                            }
                            host_message(world, &mut link, &data).unwrap();
                        }
                    }
                });
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(
            volume_fingerprint(guest.world()),
            before,
            "partial delta installed"
        );
        let delayed = delayed.unwrap();
        // Keep firing while the guest waits for repair. Host retains the
        // exact previous revision and coalesces later absolute changes.
        volume_heat(&mut host, dir, 102);
        volume_heat(&mut host, dir, 1);
        let expected = volume_fingerprint(host.world());
        await_network(&mut host, &mut guest, |_, g| {
            volume_fingerprint(g.world()) == expected
        });
        same_volume(&host, &guest, dir);
        let repaired_bytes = host.world().resource::<NetLink>().host.depth.bytes - initial_bytes;
        // An older packet, even pristine, must not rebook or rollback.
        let current = volume_fingerprint(guest.world());
        guest
            .world_mut()
            .resource_scope(|world, mut link: Mut<NetLink>| {
                host_message(world, &mut link, &delayed).unwrap()
            });
        assert_eq!(volume_fingerprint(guest.world()), current);

        // Actual held-tool guest action reaches the authoritative inbox with
        // sender identity rewritten. Simulate the resulting held state
        // before closing the socket; no stale tool hold may survive rejoin.
        guest
            .world()
            .resource::<NetLink>()
            .send(&GuestMessage::Actions(vec![Action {
                player: PlayerId::HOST,
                seq: 27,
                kind: ActionKind::UseTool {
                    active: true,
                    from: dir * terrain,
                    aim: -dir,
                },
            }]));
        let wait = std::time::Instant::now();
        loop {
            host_receive(host.world_mut());
            if host
                .world()
                .resource::<Inbox>()
                .0
                .iter()
                .any(|a| a.seq == 27 && a.player == PlayerId::GUEST)
            {
                break;
            }
            assert!(wait.elapsed() < std::time::Duration::from_secs(5));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        {
            let outer = host
                .world()
                .resource::<IceWorld>()
                .volume()
                .unwrap()
                .outer_radius(host.world().resource::<PlanetGrid>(), dir)
                .unwrap();
            let mut players = host.world_mut().resource_mut::<Players>();
            let p = players.get_mut(PlayerId::GUEST).unwrap();
            p.pose.pos = dir * outer;
            p.using_tool = true;
        }
        guest.world_mut().resource_mut::<NetLink>().replace(None);
        let wait = std::time::Instant::now();
        while host.world().resource::<NetLink>().host.guest_present {
            host_receive(host.world_mut());
            host_send(host.world_mut());
            assert!(wait.elapsed() < std::time::Duration::from_secs(5));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(
            !host
                .world()
                .resource::<Players>()
                .get(PlayerId::GUEST)
                .unwrap()
                .using_tool
        );
        // Host continues while disconnected. A different guest app must
        // load the same authoritative frozen profile and signed trench.
        volume_heat(&mut host, dir, 321);
        volume_heat(&mut host, dir, 1);
        let now = std::time::Instant::now();
        let mut replacement = guest_app(address, code, 120.);
        await_network(&mut host, &mut replacement, |_, g| {
            g.world().resource::<NetLink>().guest.ready
        });
        let rejoin_ms = now.elapsed().as_millis();
        let rejoin_bytes = host.world().resource::<NetLink>().host.depth.bytes;
        same_volume(&host, &replacement, dir);
        let h = host
            .world()
            .resource::<Players>()
            .get(PlayerId::GUEST)
            .unwrap();
        let g = replacement
            .world()
            .resource::<Players>()
            .get(PlayerId::GUEST)
            .unwrap();
        assert_eq!(h.pose, g.pose);
        assert!(g.pose.pos.length() < 100.);
        assert!(!g.using_tool);
        let previous = volume_fingerprint(replacement.world());
        // Stale epoch from first partner cannot affect the replacement.
        replacement
            .world_mut()
            .resource_scope(|world, mut link: Mut<NetLink>| {
                host_message(world, &mut link, &delayed).unwrap()
            });
        assert_eq!(volume_fingerprint(replacement.world()), previous);
        println!(
            "E103 LOCALHOST initial {initial_ms}ms/{initial_bytes} bytes; repaired delayed delta {repaired_bytes} bytes; replacement {rejoin_ms}ms/{rejoin_bytes} bytes. Exact profile/patches/residual/ledger/radial height."
        );
    }
    // E228 independent CPU-save regression. Real existing host/guest transport
    // and E97/E101 progression, with a test-only latch to hold the detached
    // worker while the live host advances. No measured latency/FPS claim.
    fn e228_host_round(app: &mut App, seed: u64) -> bevy::math::DVec3 {
        use crate::{
            balancing::strata::WorldSeed, game::home_base::HomeBase, shop::Inventory,
            tools::use_tool::travel,
        };
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        let profile = strata
            .unwrap()
            .freeze(WorldSeed(seed), &values.welt)
            .unwrap();
        begin_volume_session(app.world_mut(), Role::Host, PlayerId::HOST, values, profile).unwrap();
        app.world_mut().run_schedule(StateTransition);
        app.world_mut()
            .resource_mut::<Inventory>()
            .tools
            .insert("atem".into());
        let spawn = home_base::spawn_for(app.world(), PlayerId::HOST);
        app.world_mut()
            .resource_mut::<Players>()
            .join(PlayerId::HOST, spawn);
        let base = app.world().resource::<HomeBase>();
        travel(base.anchor, base.forward, 24., 100.)
    }
    fn e228_save_request(app: &mut App, path: &std::path::Path, exit_after: bool) {
        app.world_mut()
            .resource_mut::<NetRequests>()
            .0
            .push(NetRequest::Save {
                path: Some(path.to_owned()),
                exit_after,
            });
        handle_requests(app.world_mut());
    }
    fn e228_wait(mut pred: impl FnMut() -> bool) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !pred() {
            assert!(
                std::time::Instant::now() < until,
                "E228 bounded worker wait"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    fn e228_drain(app: &mut App) {
        e228_wait(|| {
            save_worker::poll(app.world_mut());
            !app.world().resource::<save_worker::SaveWorker>().active()
        });
    }
    fn e228_pending(app: &App) -> bool {
        app.world().resource::<save_worker::SaveWorker>().active()
    }
    fn e228_notice(app: &App) -> &str {
        app.world()
            .resource::<SaveNotice>()
            .0
            .as_deref()
            .unwrap_or("")
    }
    fn e228_temps(dir: &std::path::Path) -> usize {
        std::fs::read_dir(dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "tmp"))
            .count()
    }
    #[test]
    fn e228_worker_saves_exact_captured_tick_while_real_localhost_delta_and_heat_advance() {
        use crate::{
            economy::ledger::Ledger,
            save::{
                depth::{Envelope, SaveKind},
                format_v4::{self, SaveSnapshot, SavedWorld},
            },
        };
        let f = crate::test_world::fixture::Fixture::new(crate::test_world::Mode::Review);
        // Normal test save is in the unique fixture-owned outer directory,
        // never the user's profile or the marked test root.
        let path = f.dir.join("host-owned.eis");
        let mut host = volume_net_app();
        let dir = e228_host_round(&mut host, 77);
        volume_heat(&mut host, dir, 317);
        volume_heat(&mut host, dir, 1);
        save::save(host.world(), &path).unwrap();
        let old = std::fs::read(&path).unwrap();
        let transport = Transport::host(0).unwrap();
        let address = format!("127.0.0.1:{}", transport.local_port().unwrap());
        let code = transport.invite_code().unwrap();
        host.world_mut()
            .resource_mut::<NetLink>()
            .replace(Some(transport));
        let mut guest = guest_app(address, code, 74.);
        await_network(&mut host, &mut guest, |h, g| {
            let h = h.world().resource::<NetLink>();
            h.host.depth.ready
                && !h.host.depth.pending()
                && g.world().resource::<NetLink>().guest.ready
        });
        same_volume(&host, &guest, dir);
        let epoch = guest.world().resource::<SnapshotEpoch>().0;
        let old_seq = host.world().resource::<NetLink>().host.seq;
        // Real next terrain delta is sent but guest hasn't acknowledged it.
        volume_heat(&mut host, dir, 180);
        host_receive(host.world_mut());
        host_send(host.world_mut());
        let link = host.world().resource::<NetLink>();
        assert!(link.host.depth.ready && link.host.depth.pending() && link.host.seq > old_seq);
        let captured = volume_fingerprint(host.world());
        let captured_ledger = postcard::to_stdvec(host.world().resource::<Ledger>()).unwrap();
        let snapshot = SaveSnapshot {
            balancing: host.world().resource::<Balancing>().clone(),
            states: Replication::encode_persistent(host.world()),
            world: SavedWorld::Volume(captured.clone()),
        };
        let body = format_v4::encode_payload(&snapshot).unwrap();
        let mut exact = Envelope::for_payload(4, &body)
            .unwrap()
            .header_kind(SaveKind::Official)
            .to_vec();
        exact.extend_from_slice(&body);
        let gate = host
            .world_mut()
            .resource_mut::<save_worker::SaveWorker>()
            .gate(false, false);
        e228_save_request(&mut host, &path, false);
        assert!(e228_pending(&host));
        assert!(e228_notice(&host).contains("Hintergrund"));
        e228_wait(|| gate.reached());
        assert!(
            !host
                .world()
                .resource::<save_worker::SaveWorker>()
                .finished()
        );
        assert_eq!(std::fs::read(&path).unwrap(), old);
        // Mutate the very same COW patch and wallet via genuine authoritative
        // heat after capture, while the actual earlier delta is outstanding.
        volume_heat(&mut host, dir, 321);
        volume_heat(&mut host, dir, 1);
        let later = volume_fingerprint(host.world());
        assert!(later.simulation_tick > captured.simulation_tick);
        assert_ne!(later.tiles, captured.tiles);
        assert_ne!(
            postcard::to_stdvec(host.world().resource::<Ledger>()).unwrap(),
            captured_ledger
        );
        await_network(&mut host, &mut guest, |h, g| {
            let link = h.world().resource::<NetLink>();
            let tick = g
                .world()
                .resource::<IceWorld>()
                .volume()
                .unwrap()
                .simulation_tick;
            link.host.depth.ready && !link.host.depth.pending() && tick == later.simulation_tick
        });
        same_volume(&host, &guest, dir);
        assert_eq!(
            guest.world().resource::<SnapshotEpoch>().0,
            epoch,
            "no fallback snapshot"
        );
        save_worker::poll(host.world_mut());
        assert!(e228_pending(&host) && host.should_exit().is_none());
        assert_eq!(
            std::fs::read(&path).unwrap(),
            old,
            "worker must not publish early"
        );
        gate.release();
        e228_drain(&mut host);
        assert!(e228_notice(&host).starts_with("Spielstand gespeichert:"));
        assert_eq!(
            std::fs::read(&path).unwrap(),
            exact,
            "byte-for-byte existing V4 encoder at captured tick"
        );
        assert_eq!(e228_temps(&f.dir), 0);
        assert_eq!(volume_fingerprint(host.world()), later);
        assert_eq!(volume_fingerprint(guest.world()), later);
        let mut restored = volume_net_app();
        save::load(restored.world(), &path)
            .unwrap()
            .install(restored.world_mut(), Role::Solo);
        restored.world_mut().run_schedule(StateTransition);
        assert_eq!(volume_fingerprint(restored.world()), captured);
        assert_eq!(
            postcard::to_stdvec(restored.world().resource::<Ledger>()).unwrap(),
            captured_ledger
        );
        println!(
            "E228 CPU localhost: actual pending delta; captured tick {} exact {} bytes; host and guest continued to tick {} without replacement snapshot",
            captured.simulation_tick,
            exact.len(),
            later.simulation_tick
        );
    }
    #[test]
    fn e228_worker_guards_invalid_and_cancelled_saves_retaining_one_slot_and_exit_intent() {
        use crate::{
            economy::ledger::Ledger,
            save::depth::TEST_SAVE_MAGIC,
            test_world::{Mode, fixture::Fixture},
        };
        let f = Fixture::new(Mode::Review);
        let path = f.root.join("previous.eis");
        let next = f.root.join("next.eis");
        let abroad = f.dir.join("outside.eis");
        let mut host = volume_net_app();
        host.insert_resource(f.context());
        let dir = e228_host_round(&mut host, 77);
        volume_heat(&mut host, dir, 317);
        save::save(host.world(), &path).unwrap();
        let old = std::fs::read(&path).unwrap();
        assert_eq!(&old[..8], TEST_SAVE_MAGIC);
        host.insert_resource(Role::Guest);
        e228_save_request(&mut host, &path, true);
        assert!(!e228_pending(&host));
        host.insert_resource(Role::Host);
        e228_save_request(&mut host, &abroad, true);
        assert!(!e228_pending(&host) && !abroad.exists());
        assert_eq!(std::fs::read(&path).unwrap(), old);
        let ledger = host.world().resource::<Ledger>().clone();
        host.world_mut().resource_mut::<Ledger>().money = f64::NAN;
        e228_save_request(&mut host, &path, true);
        e228_drain(&mut host);
        assert!(!e228_notice(&host).starts_with("Spielstand gespeichert:"));
        assert!(host.should_exit().is_none());
        assert_eq!(std::fs::read(&path).unwrap(), old);
        assert_eq!(e228_temps(&f.root), 0);
        host.insert_resource(ledger);
        let gate = host
            .world_mut()
            .resource_mut::<save_worker::SaveWorker>()
            .gate(true, true);
        volume_heat(&mut host, dir, 321);
        e228_save_request(&mut host, &path, true);
        e228_wait(|| gate.reached());
        let generation = host
            .world()
            .resource::<save_worker::SaveWorker>()
            .generation();
        assert_eq!(
            e228_temps(&f.root),
            1,
            "actual flushed sibling, not published"
        );
        assert_eq!(std::fs::read(&path).unwrap(), old);
        // Explicit real menu Leave cancels, even when the worker is in an
        // uninterruptible phase (represented only here by a bounded latch).
        host.world_mut()
            .resource_mut::<NetRequests>()
            .0
            .push(NetRequest::Leave);
        handle_requests(host.world_mut());
        host.world_mut().run_schedule(StateTransition);
        assert_eq!(
            *host.world().resource::<State<GameState>>().get(),
            GameState::Menu
        );
        let _ = e228_host_round(&mut host, 88);
        save_worker::poll(host.world_mut());
        assert!(e228_pending(&host));
        assert!(
            !host
                .world()
                .resource::<save_worker::SaveWorker>()
                .finished()
        );
        e228_save_request(&mut host, &next, false);
        assert_eq!(
            host.world()
                .resource::<save_worker::SaveWorker>()
                .generation(),
            generation
        );
        assert!(e228_notice(&host).contains("läuft noch"));
        assert!(!next.exists());
        gate.release();
        e228_drain(&mut host);
        assert_eq!(e228_temps(&f.root), 0);
        assert_eq!(std::fs::read(&path).unwrap(), old);
        assert!(host.should_exit().is_none());
        // New generation may write only after real reap. Valid current save
        // with exit_after produces the original AppExit contract, not sooner.
        e228_save_request(&mut host, &next, true);
        e228_drain(&mut host);
        assert!(e228_notice(&host).starts_with("Spielstand gespeichert:"));
        assert_eq!(&std::fs::read(&next).unwrap()[..8], TEST_SAVE_MAGIC);
        assert!(matches!(host.should_exit(), Some(AppExit::Success)));
        assert_eq!(std::fs::read(&path).unwrap(), old);
    }
    #[test]
    fn e228_stale_finished_result_and_changed_e234_target_never_publish() {
        use crate::test_world::{Mode, fixture::Fixture};
        let f = Fixture::new(Mode::Review);
        let official = f.dir.join("actual-official.eis");
        let marked = f.root.join("explicit-test.eis");
        let mut host = volume_net_app();
        let dir = e228_host_round(&mut host, 77);
        volume_heat(&mut host, dir, 317);
        save::save(host.world(), &official).unwrap();
        let official_bytes = std::fs::read(&official).unwrap();
        host.insert_resource(f.context());
        save::save(host.world(), &marked).unwrap();
        let old = std::fs::read(&marked).unwrap();
        let gate = host
            .world_mut()
            .resource_mut::<save_worker::SaveWorker>()
            .gate(true, false);
        volume_heat(&mut host, dir, 321);
        e228_save_request(&mut host, &marked, true);
        e228_wait(|| gate.reached());
        gate.release();
        e228_wait(|| {
            host.world()
                .resource::<save_worker::SaveWorker>()
                .finished()
        });
        // No explicit Leave hook: direct session/snapshot epoch replacement
        // before poll must discard an already finished successful result.
        let new_epoch = host.world().resource::<SnapshotEpoch>().0.wrapping_add(1);
        host.world_mut().resource_mut::<SnapshotEpoch>().0 = new_epoch;
        e228_drain(&mut host);
        assert_eq!(std::fs::read(&marked).unwrap(), old);
        assert_eq!(e228_temps(&f.root), 0);
        assert!(host.should_exit().is_none());
        // A path that was valid at capture and at fsync can become forbidden
        // before publication. Simulate an actual copied official V4, not a
        // malicious path outside the fixture. The final E234 recheck rejects.
        let gate = host
            .world_mut()
            .resource_mut::<save_worker::SaveWorker>()
            .gate(true, false);
        e228_save_request(&mut host, &marked, true);
        e228_wait(|| gate.reached());
        std::fs::copy(&official, &marked).unwrap();
        gate.release();
        e228_drain(&mut host);
        assert_eq!(std::fs::read(&marked).unwrap(), official_bytes);
        assert_eq!(std::fs::read(&official).unwrap(), official_bytes);
        assert_eq!(e228_temps(&f.root), 0);
        assert!(host.should_exit().is_none());
        assert!(!e228_notice(&host).starts_with("Spielstand gespeichert:"));
    }
    // E228: genuine localhost socket transport, independently withheld actual
    // immutable delta while the separate pose lane keeps both actors current.
    // Actual host locomotion and shared vehicle kinematics in a controlled
    // shallow fixture, not a native input/visual or throughput benchmark.
    #[test]
    fn e228_pose_stream_advances_during_withheld_terrain_ack_and_reconciles_exactly() {
        use crate::{
            economy::ledger::Ledger,
            vehicles::{
                drive::drive_surface,
                fleet::{Driver, Fleet, Vehicle, VehicleKind},
            },
        };
        use bevy::{ecs::system::RunSystemOnce, math::DVec3};
        let mut host = volume_net_app();
        let dir = e228_host_round(&mut host, 77);
        volume_heat(&mut host, dir, 317);
        volume_heat(&mut host, dir, 1);
        let radius = host.world().resource::<PlanetGrid>().radius();
        let outer = host
            .world()
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .outer_radius(host.world().resource::<PlanetGrid>(), dir)
            .unwrap();
        let pos = dir * (outer + 2.);
        let vehicle = Vehicle {
            id: VehicleId(0),
            kind: VehicleKind::Hovercraft,
            pos,
            last_pos: pos,
            forward: dir.any_orthonormal_vector(),
            speed: 0.,
            breite_stufe: 1,
            tempo_stufe: 2,
            driver: Some(Driver::Helper),
            intent: DriveIntent {
                throttle: 1.,
                ..default()
            },
            energy: 7.,
            working: false,
            flying: false,
        };
        {
            let mut f = host.world_mut().resource_mut::<Fleet>();
            f.next = 1;
            f.all.insert(vehicle.id, vehicle);
        }
        let transport = Transport::host(0).unwrap();
        let address = format!("127.0.0.1:{}", transport.local_port().unwrap());
        let code = transport.invite_code().unwrap();
        host.world_mut()
            .resource_mut::<NetLink>()
            .replace(Some(transport));
        let mut guest = guest_app(address.clone(), code.clone(), 74.);
        fn settled(h: &App, g: &App) -> bool {
            let l = h.world().resource::<NetLink>();
            l.host.depth.ready
                && !l.host.depth.pending()
                && g.world().resource::<NetLink>().guest.ready
        }
        await_network(&mut host, &mut guest, settled);
        let epoch = guest.world().resource::<SnapshotEpoch>().0;
        // Explicit fixture placement on real untouched outer ground away from
        // the bench and the small heat trench. Subsequent motion is entirely
        // actual host locomotion, not a series of fabricated positions.
        let lateral = dir.any_orthonormal_vector();
        for (id, m) in [(PlayerId::HOST, 3.), (PlayerId::GUEST, -3.)] {
            let at = crate::tools::use_tool::travel(dir, lateral, m, radius);
            let floor = host
                .world()
                .resource::<IceWorld>()
                .volume()
                .unwrap()
                .outer_radius(host.world().resource::<PlanetGrid>(), at)
                .unwrap();
            let mut players = host.world_mut().resource_mut::<Players>();
            let p = players.get_mut(id).unwrap();
            p.pose = PlayerPose {
                pos: at * floor,
                look: at.any_orthonormal_vector(),
            };
            p.motion.reset();
        }
        // Actual guest input goes through the current connection highwater.
        // Host's normal begin_tick/locomotion will consume it while the
        // terrain transfer is pending; held movement is not sent as a pose.
        let look = host
            .world()
            .resource::<Players>()
            .get(PlayerId::GUEST)
            .unwrap()
            .pose
            .look;
        guest
            .world()
            .resource::<NetLink>()
            .send(&GuestMessage::Actions(vec![Action {
                player: PlayerId::GUEST,
                seq: 1,
                kind: ActionKind::Walk(WalkIntent {
                    look,
                    forward: 1.,
                    enabled: true,
                    ..default()
                }),
            }]));
        e228_wait(|| {
            host_receive(host.world_mut());
            host.world().resource::<NetLink>().host.guest_seq == 1
        });
        fn advance(host: &mut App, dir: DVec3, radius: f64, outer: f64) {
            // Genuine foot simulation, plus existing shared surface driving
            // helper on a fixture-owned hovercraft (no fake ownership/payout).
            let look = host
                .world()
                .resource::<Players>()
                .get(PlayerId::HOST)
                .unwrap()
                .pose
                .look;
            host.world_mut()
                .resource_mut::<Outbox>()
                .push(ActionKind::Walk(WalkIntent {
                    look,
                    forward: 1.,
                    enabled: true,
                    ..default()
                }));
            host.world_mut().run_system_once(begin_tick).unwrap();
            host.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f64(1. / TICK_HZ));
            host.world_mut()
                .run_system_once(crate::player::locomotion::host_step)
                .unwrap();
            host.world_mut().resource_scope(|w, mut fleet: Mut<Fleet>| {
                let v = fleet.all.get_mut(&VehicleId(0)).unwrap();
                v.last_pos = v.pos;
                let speed = v.max_speed(w.resource::<Balancing>());
                drive_surface(v, radius, speed, outer + 2. - radius, 1. / TICK_HZ);
            });
            let tick = host
                .world()
                .resource::<IceWorld>()
                .volume()
                .unwrap()
                .simulation_tick;
            let heat = crate::tools::use_tool::travel(
                dir,
                dir.any_orthonormal_vector(),
                0.3 * tick as f64,
                radius,
            );
            // Exact small-disc E97 heat at fresh nearby material ensures
            // this is a real dirty-tile/paid-volume transfer, not a pure
            // pose-only heartbeat accidentally held by the test adapter.
            volume_heat(host, heat, 10_000);
        }
        // The normal sender streams whole typed Players/Fleet every second
        // atomic send. Find one real offer carrying both to exercise the
        // harder late-delta case instead of artificially forcing a test blob.
        let mut held = None;
        for _ in 0..4 {
            advance(&mut host, dir, radius, outer);
            host_receive(host.world_mut());
            host_send(host.world_mut());
            let mut received = None;
            e228_wait(|| {
                guest
                    .world_mut()
                    .resource_scope(|w, mut link: Mut<NetLink>| {
                        link.poll();
                        while let Some(event) = link.events.pop_front() {
                            if let TransportEvent::Message(data) = event {
                                if let HostMessage::Volume(HostFrame::Delta(offer)) =
                                    decode::<HostMessage>(&data).unwrap()
                                {
                                    received = Some((offer.has_pose_states_and_tiles(), data));
                                    break;
                                }
                                host_message(w, &mut link, &data).unwrap();
                            }
                        }
                    });
                received.is_some()
            });
            let (exact, data) = received.unwrap();
            if exact {
                held = Some(data);
                break;
            }
            guest
                .world_mut()
                .resource_scope(|w, mut link: Mut<NetLink>| {
                    host_message(w, &mut link, &data).unwrap()
                });
            await_network(&mut host, &mut guest, settled);
        }
        let delta = held.expect("actual pending delta with pose-bearing typed resources");
        assert!(host.world().resource::<NetLink>().host.depth.pending());
        let captured = volume_fingerprint(host.world());
        let captured_wallet = postcard::to_stdvec(host.world().resource::<Ledger>()).unwrap();
        let atomic_players = host.world().resource::<Players>().clone();
        let atomic_fleet = host.world().resource::<Fleet>().clone();
        let before_volume = volume_fingerprint(guest.world());
        let before_wallet = postcard::to_stdvec(guest.world().resource::<Ledger>()).unwrap();
        assert_ne!(
            before_volume.tiles, captured.tiles,
            "must withhold a genuine terrain change"
        );
        assert_ne!(
            before_wallet, captured_wallet,
            "must withhold a genuine paid receipt"
        );
        let prior_players = guest.world().resource::<Players>().clone();
        let prior_fleet = guest.world().resource::<Fleet>().clone();
        // Withhold the actual real socket DeltaOffer from guest processing,
        // which also withholds its ACK. Later Pose goes through that SAME
        // live socket. Only the test adapter routes around the held record.
        // A new actual guest action is admitted even during that blocked
        // immutable transfer; pose credits do not alter action highwater.
        guest
            .world()
            .resource::<NetLink>()
            .send(&GuestMessage::Actions(vec![Action {
                player: PlayerId::GUEST,
                seq: 2,
                kind: ActionKind::Walk(WalkIntent {
                    look,
                    forward: 1.,
                    enabled: true,
                    ..default()
                }),
            }]));
        e228_wait(|| {
            host_receive(host.world_mut());
            host.world().resource::<NetLink>().host.guest_seq == 2
        });
        assert!(host.world().resource::<NetLink>().host.depth.pending());
        for _ in 0..3 {
            advance(&mut host, dir, radius, outer);
        }
        host_send(host.world_mut());
        let latest_players = host.world().resource::<Players>().clone();
        let latest_fleet = host.world().resource::<Fleet>().clone();
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            assert_ne!(
                latest_players.get(id).unwrap().pose,
                atomic_players.get(id).unwrap().pose,
                "real locomotion while ACK pending"
            );
        }
        assert_ne!(
            latest_players.get(PlayerId::HOST).unwrap().pose,
            prior_players.get(PlayerId::HOST).unwrap().pose
        );
        assert_ne!(
            latest_players.get(PlayerId::GUEST).unwrap().pose,
            prior_players.get(PlayerId::GUEST).unwrap().pose
        );
        assert_ne!(
            latest_fleet.all[&VehicleId(0)].pos,
            prior_fleet.all[&VehicleId(0)].pos
        );
        let mut actual_pose = None;
        e228_wait(|| {
            guest
                .world_mut()
                .resource_scope(|w, mut link: Mut<NetLink>| {
                    link.poll();
                    while let Some(event) = link.events.pop_front() {
                        if let TransportEvent::Message(data) = event {
                            if matches!(decode::<HostMessage>(&data).unwrap(), HostMessage::Pose(_))
                            {
                                actual_pose = Some(data.clone());
                            }
                            host_message(w, &mut link, &data).unwrap();
                        }
                    }
                });
            actual_pose.is_some()
        });
        let actual_pose = actual_pose.unwrap();
        assert!(actual_pose.len() <= pose::MAX_POSE_BYTES);
        let g = guest.world();
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            let l = latest_players.get(id).unwrap();
            let got = g.resource::<Players>().get(id).unwrap();
            assert_eq!((got.pose, got.motion), (l.pose, l.motion));
            assert_eq!(got.tool, prior_players.get(id).unwrap().tool);
            assert_eq!(got.vehicle, prior_players.get(id).unwrap().vehicle);
        }
        assert_eq!(
            g.resource::<Fleet>().all[&VehicleId(0)].pos,
            latest_fleet.all[&VehicleId(0)].pos
        );
        assert_eq!(
            g.resource::<Fleet>().all[&VehicleId(0)].energy,
            prior_fleet.all[&VehicleId(0)].energy
        );
        assert_eq!(
            g.resource::<Fleet>().all[&VehicleId(0)].driver,
            prior_fleet.all[&VehicleId(0)].driver
        );
        assert_eq!(volume_fingerprint(g), before_volume);
        assert_eq!(
            postcard::to_stdvec(g.resource::<Ledger>()).unwrap(),
            before_wallet
        );
        assert!(host.world().resource::<NetLink>().host.depth.pending());
        // Now install the original immutable older actual atomic offer. It
        // advances the exact field/receipt wallet but NEVER rolls either
        // actor back to its older pose with the same confirmed identity.
        guest
            .world_mut()
            .resource_scope(|w, mut link: Mut<NetLink>| {
                host_message(w, &mut link, &delta).unwrap()
            });
        let g = guest.world();
        assert_eq!(volume_fingerprint(g), captured);
        assert_eq!(
            postcard::to_stdvec(g.resource::<Ledger>()).unwrap(),
            captured_wallet
        );
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            let l = latest_players.get(id).unwrap();
            let got = g.resource::<Players>().get(id).unwrap();
            assert_eq!((got.pose, got.motion), (l.pose, l.motion));
        }
        assert_eq!(
            g.resource::<Fleet>().all[&VehicleId(0)].pos,
            latest_fleet.all[&VehicleId(0)].pos
        );
        // Return the authoritative motion EXACTLY to the already serialized
        // state of the earlier delta. A normal byte-equality optimization
        // would omit both resources and leave the guest at the wrong pose.
        host.world_mut().insert_resource(atomic_players.clone());
        host.world_mut().insert_resource(atomic_fleet.clone());
        let latest_volume = volume_fingerprint(host.world());
        assert_ne!(
            latest_volume.tiles, captured.tiles,
            "later authoritative heat while ACK pending"
        );
        assert_ne!(
            postcard::to_stdvec(host.world().resource::<Ledger>()).unwrap(),
            captured_wallet
        );
        await_network(&mut host, &mut guest, |h, g| {
            settled(h, g)
                && g.world()
                    .resource::<IceWorld>()
                    .volume()
                    .unwrap()
                    .simulation_tick
                    == latest_volume.simulation_tick
        });
        same_volume(&host, &guest, dir);
        assert_eq!(
            postcard::to_stdvec(guest.world().resource::<Players>()).unwrap(),
            postcard::to_stdvec(&atomic_players).unwrap()
        );
        assert_eq!(
            postcard::to_stdvec(guest.world().resource::<Fleet>()).unwrap(),
            postcard::to_stdvec(&atomic_fleet).unwrap()
        );
        assert_eq!(
            guest.world().resource::<SnapshotEpoch>().0,
            epoch,
            "no fallback snapshot"
        );
        guest
            .world_mut()
            .resource_scope(|w, mut link: Mut<NetLink>| {
                host_message(w, &mut link, &actual_pose).unwrap()
            });
        assert_eq!(
            postcard::to_stdvec(guest.world().resource::<Players>()).unwrap(),
            postcard::to_stdvec(&atomic_players).unwrap(),
            "stale actual frame re-applied"
        );
        // Fresh real connection to the same host changes the volume epoch;
        // an old frame must not create/modify any rejoined actor or wallet.
        guest.world_mut().resource_mut::<NetLink>().replace(None);
        e228_wait(|| {
            host_receive(host.world_mut());
            !host.world().resource::<NetLink>().host.guest_present
        });
        let mut replacement = guest_app(address, code, 120.);
        await_network(&mut host, &mut replacement, settled);
        let players = postcard::to_stdvec(replacement.world().resource::<Players>()).unwrap();
        let fleet = postcard::to_stdvec(replacement.world().resource::<Fleet>()).unwrap();
        let baseline = volume_fingerprint(replacement.world());
        replacement
            .world_mut()
            .resource_scope(|w, mut link: Mut<NetLink>| {
                host_message(w, &mut link, &actual_pose).unwrap()
            });
        assert_eq!(
            postcard::to_stdvec(replacement.world().resource::<Players>()).unwrap(),
            players
        );
        assert_eq!(
            postcard::to_stdvec(replacement.world().resource::<Fleet>()).unwrap(),
            fleet
        );
        assert_eq!(volume_fingerprint(replacement.world()), baseline);
        println!(
            "E228 actual localhost pose frame {} bytes, guest remained at committed terrain tick {} while player/vehicle motion advanced; late commit {} and next exact convergence {}, fresh rejoin old packet ignored",
            actual_pose.len(),
            before_volume.simulation_tick,
            captured.simulation_tick,
            latest_volume.simulation_tick
        );
    }
}

#[cfg(test)]
#[path = "sync/e112_test.rs"]
mod e112_test;
